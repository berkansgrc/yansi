use gst::prelude::*;
use gst_video::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use gstreamer_video as gst_video;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc, Arc, Mutex,
};
use std::time::Duration;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Default)]
pub struct Counts {
    pub video: AtomicU64,
    pub audio: AtomicU64,
}

#[derive(Debug)]
pub struct VideoFrame {
    pub width: i32,
    pub height: i32,
    pub stride: usize,
    pub rgba: Vec<u8>,
}

/// A single replaceable frame: the streaming thread never waits for GTK or
/// accumulates decoded frames when the touch UI is busy.
#[derive(Clone, Default)]
pub struct FrameMailbox(Arc<Mutex<Option<VideoFrame>>>);
impl FrameMailbox {
    pub fn take(&self) -> Option<VideoFrame> {
        self.0.lock().ok()?.take()
    }
    fn publish(&self, frame: VideoFrame) {
        if let Ok(mut slot) = self.0.try_lock() {
            *slot = Some(frame);
        }
    }
}

#[derive(Clone)]
enum Output {
    Headless,
    Desktop,
    Embedded(FrameMailbox),
}

#[derive(Default)]
struct AudioControl {
    muted: AtomicBool,
    element: Mutex<Option<gst::Element>>,
}

fn configure_appsink(sink: &gst::Element, mailbox: FrameMailbox) -> Result<()> {
    let sink = sink
        .clone()
        .downcast::<gst_app::AppSink>()
        .map_err(|_| "Video appsink türü geçersiz")?;
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                let caps = sample.caps().ok_or(gst::FlowError::NotNegotiated)?;
                let info = gst_video::VideoInfo::from_caps(caps)
                    .map_err(|_| gst::FlowError::NotNegotiated)?;
                let buffer = sample.buffer().ok_or(gst::FlowError::Error)?;
                let frame = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info)
                    .map_err(|_| gst::FlowError::Error)?;
                let width = frame.width();
                let height = frame.height();
                if width == 0 || height == 0 || width > 4096 || height > 2160 {
                    return Err(gst::FlowError::NotNegotiated);
                }
                let stride =
                    usize::try_from(frame.plane_stride()[0]).map_err(|_| gst::FlowError::Error)?;
                let data = frame.plane_data(0).map_err(|_| gst::FlowError::Error)?;
                let size = stride
                    .checked_mul(height as usize)
                    .ok_or(gst::FlowError::Error)?;
                if stride < width as usize * 4 || data.len() < size {
                    return Err(gst::FlowError::Error);
                }
                mailbox.publish(VideoFrame {
                    width: width as i32,
                    height: height as i32,
                    stride,
                    rgba: data[..size].to_vec(),
                });
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    Ok(())
}

pub struct Player {
    pipeline: gst::Pipeline,
    appsrc: gst_app::AppSrc,
    bus: gst::Bus,
    errors: mpsc::Receiver<String>,
    counts: Arc<Counts>,
    audio: Arc<AudioControl>,
}

fn branch(
    pipeline: &gst::Pipeline,
    pad: &gst::Pad,
    video: bool,
    lpcm: bool,
    output: &Output,
    counts: Arc<Counts>,
    audio: &Arc<AudioControl>,
) -> Result<()> {
    let sink = if matches!(output, Output::Headless) {
        "fakesink sync=true async=false name=render"
    } else if video && matches!(output, Output::Embedded(_)) {
        "video/x-raw,format=RGBA ! appsink sync=true async=false max-buffers=1 drop=true name=render"
    } else if video {
        "autovideosink sync=true async-handling=true name=render"
    } else {
        "autoaudiosink sync=true async-handling=true name=render"
    };
    let chain = if video {
        format!("queue name=input max-size-time=1500000000 max-size-buffers=0 max-size-bytes=8388608 ! h264parse ! decodebin name=video-decoder ! queue leaky=downstream max-size-buffers=3 max-size-bytes=0 max-size-time=0 ! videoconvert ! {sink}")
    } else if lpcm {
        format!("queue name=input max-size-time=1500000000 max-size-buffers=0 max-size-bytes=4194304 ! dvdlpcmdec ! audioconvert ! audioresample ! volume name=audio-volume ! {sink}")
    } else {
        format!("queue name=input max-size-time=1500000000 max-size-buffers=0 max-size-bytes=4194304 ! aacparse ! decodebin ! audioconvert ! audioresample ! volume name=audio-volume ! {sink}")
    };
    let bin = gst::parse::bin_from_description(&chain, false)?;
    bin.set_property("async-handling", true);
    let input = bin
        .by_name("input")
        .ok_or("Medya giriş kuyruğu bulunamadı")?;
    let target = input
        .static_pad("sink")
        .ok_or("Medya giriş kuyruğu pad'i bulunamadı")?;
    let ghost = gst::GhostPad::builder_with_target(&target)?
        .name("sink")
        .build();
    bin.add_pad(&ghost)?;
    if let Some(decoder) = bin
        .by_name("video-decoder")
        .and_then(|d| d.downcast::<gst::Bin>().ok())
    {
        decoder.connect_element_added(|_, element| {
            if element
                .factory()
                .is_some_and(|factory| factory.name() == "avdec_h264")
            {
                element.set_property("max-threads", 2i32);
            }
        });
    }
    let render = bin
        .by_name("render")
        .ok_or("Medya çıkış elemanı bulunamadı")?;
    if video {
        if let Output::Embedded(mailbox) = output {
            configure_appsink(&render, mailbox.clone())?;
        }
    } else if let Some(volume) = bin.by_name("audio-volume") {
        let mut element = audio
            .element
            .lock()
            .map_err(|_| "Ses kontrolü kilidi bozuldu")?;
        volume.set_property("mute", audio.muted.load(Ordering::Relaxed));
        *element = Some(volume);
    }
    let render_pad = render
        .static_pad("sink")
        .ok_or("Medya çıkış pad'i bulunamadı")?;
    render_pad.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
        let counter = if video { &counts.video } else { &counts.audio };
        let n = counter.fetch_add(1, Ordering::Relaxed);
        if n == 0 {
            println!(
                "{}",
                if video {
                    "İlk video karesi çözüldü."
                } else {
                    "İlk ses tamponu çözüldü."
                }
            );
        }
        gst::PadProbeReturn::Ok
    });
    pipeline.add(&bin)?;
    let sink_pad = bin
        .static_pad("sink")
        .ok_or("Medya giriş pad'i bulunamadı")?;
    if let Err(e) = pad.link(&sink_pad) {
        let _ = pipeline.remove(&bin);
        return Err(format!(
            "{} -> {}: {e}",
            pad.query_caps(None),
            sink_pad.query_caps(None)
        )
        .into());
    }
    if let Err(e) = bin.sync_state_with_parent() {
        let _ = pad.unlink(&sink_pad);
        let _ = bin.set_state(gst::State::Null);
        let _ = pipeline.remove(&bin);
        return Err(e.into());
    }
    if !matches!(output, Output::Headless) {
        if let Ok(auto) = render.downcast::<gst::Bin>() {
            if auto
                .children()
                .iter()
                .any(|child| child.factory().is_some_and(|f| f.name() == "fakesink"))
            {
                let _ = pad.unlink(&sink_pad);
                let _ = bin.set_state(gst::State::Null);
                let _ = pipeline.remove(&bin);
                return Err("Masaüstünde gerçek video/ses çıkışı bulunamadı".into());
            }
        }
    }
    Ok(())
}

impl Player {
    pub fn new(latency_ms: u32, headless: bool) -> Result<Self> {
        Self::with_output(
            latency_ms,
            if headless {
                Output::Headless
            } else {
                Output::Desktop
            },
        )
    }

    pub fn new_embedded(latency_ms: u32, mailbox: FrameMailbox) -> Result<Self> {
        Self::with_output(latency_ms, Output::Embedded(mailbox))
    }

    fn with_output(latency_ms: u32, output: Output) -> Result<Self> {
        gst::init()?;
        let elements = [
            "appsrc",
            "rtpjitterbuffer",
            "rtpmp2tdepay",
            "tsdemux",
            "h264parse",
            "aacparse",
            "dvdlpcmdec",
            "decodebin",
            "videoconvert",
            "audioconvert",
            "audioresample",
            "volume",
        ];
        for name in elements {
            if gst::ElementFactory::find(name).is_none() {
                return Err(format!("GStreamer eklentisi eksik: {name}").into());
            }
        }
        let sinks: &[&str] = match &output {
            Output::Headless => &["fakesink"],
            Output::Desktop => &["autovideosink", "autoaudiosink"],
            Output::Embedded(_) => &["appsink", "autoaudiosink"],
        };
        for name in sinks {
            if gst::ElementFactory::find(name).is_none() {
                return Err(format!("GStreamer çıkış eklentisi eksik: {name}").into());
            }
        }
        let description = format!(
            "appsrc name=rtp is-live=true format=time do-timestamp=true block=false max-buffers=128 max-bytes=524288 leaky-type=downstream caps=\"application/x-rtp,media=(string)video,clock-rate=(int)90000,encoding-name=(string)MP2T,payload=(int)33\" ! rtpjitterbuffer latency={latency_ms} drop-on-latency=true ! rtpmp2tdepay name=depay ! tsdemux name=demux latency={latency_ms}"
        );
        let pipeline = gst::parse::launch(&description)?
            .downcast::<gst::Pipeline>()
            .map_err(|_| "GStreamer pipeline oluşturulamadı")?;
        let appsrc = pipeline
            .by_name("rtp")
            .ok_or("RTP appsrc bulunamadı")?
            .downcast::<gst_app::AppSrc>()
            .map_err(|_| "RTP appsrc türü geçersiz")?;
        let demux = pipeline.by_name("demux").ok_or("TS demuxer bulunamadı")?;
        let bus = pipeline.bus().ok_or("GStreamer bus bulunamadı")?;
        let counts = Arc::new(Counts::default());
        let (error_tx, errors) = mpsc::channel();
        let depay = pipeline.by_name("depay").ok_or("RTP depay bulunamadı")?;
        let depay_pad = depay
            .static_pad("src")
            .ok_or("RTP depay pad'i bulunamadı")?;
        let normalizer = std::sync::Mutex::new(crate::lpcm::Normalizer::default());
        let normalize_errors = error_tx.clone();
        depay_pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            if let Some(gst::PadProbeData::Buffer(buffer)) = info.data.as_mut() {
                let result = buffer
                    .make_mut()
                    .map_writable()
                    .map_err(|_| "TS tamponu yazılamadı")
                    .and_then(|mut map| {
                        normalizer
                            .lock()
                            .map_err(|_| "LPCM dönüştürücü kilidi bozuldu")?
                            .normalize(map.as_mut_slice())
                    });
                if let Err(error) = result {
                    let _ = normalize_errors.send(error.into());
                    return gst::PadProbeReturn::Drop;
                }
            }
            gst::PadProbeReturn::Ok
        });
        let weak = pipeline.downgrade();
        let branch_counts = counts.clone();
        let audio = Arc::new(AudioControl::default());
        let branch_audio = audio.clone();
        let video_linked = AtomicBool::new(false);
        let audio_linked = AtomicBool::new(false);
        demux.connect_pad_added(move |_, pad| {
            let Some(pipeline) = weak.upgrade() else {
                return;
            };
            let caps = pad.current_caps().unwrap_or_else(|| pad.query_caps(None));
            let Some(structure) = caps.structure(0) else {
                return;
            };
            let name = structure.name();
            let (video, linked) = if name == "video/x-h264" {
                (true, &video_linked)
            } else if name == "audio/x-private-ts-lpcm"
                || (name == "audio/mpeg"
                    && matches!(structure.get::<i32>("mpegversion"), Ok(2 | 4)))
            {
                (false, &audio_linked)
            } else {
                if name.starts_with("audio/") {
                    let _ = error_tx.send(format!("Desteklenmeyen TS ses biçimi: {name}"));
                }
                return;
            };
            if linked.swap(true, Ordering::AcqRel) {
                return;
            }
            if let Err(error) = branch(
                &pipeline,
                pad,
                video,
                name == "audio/x-private-ts-lpcm",
                &output,
                branch_counts.clone(),
                &branch_audio,
            ) {
                let _ = error_tx.send(format!("Medya dalı açılamadı: {error}"));
            }
        });
        let player = Self {
            pipeline,
            appsrc,
            bus,
            errors,
            counts,
            audio,
        };
        player.pipeline.set_state(gst::State::Playing)?;
        Ok(player)
    }

    pub fn push(&self, packet: &[u8]) -> Result<()> {
        self.appsrc
            .push_buffer(gst::Buffer::from_mut_slice(packet.to_vec()))?;
        Ok(())
    }

    /// Returns false on end of stream; any decoder or sink error is surfaced.
    pub fn poll(&self) -> Result<bool> {
        if let Ok(error) = self.errors.try_recv() {
            return Err(error.into());
        }
        while let Some(message) = self.bus.pop() {
            match message.view() {
                gst::MessageView::Error(error) => {
                    return Err(format!(
                        "GStreamer {}: {} ({:?})",
                        error.src().map(|s| s.path_string()).unwrap_or_default(),
                        error.error(),
                        error.debug()
                    )
                    .into());
                }
                gst::MessageView::Eos(_) => return Ok(false),
                gst::MessageView::Latency(_) => {
                    let _ = self.pipeline.recalculate_latency();
                }
                gst::MessageView::Warning(warning) => {
                    eprintln!("GStreamer uyarısı: {}", warning.error());
                }
                _ => {}
            }
        }
        Ok(true)
    }

    pub fn set_muted(&self, muted: bool) {
        if let Ok(element) = self.audio.element.lock() {
            self.audio.muted.store(muted, Ordering::Relaxed);
            if let Some(element) = element.as_ref() {
                element.set_property("mute", muted);
            }
        }
    }

    pub fn counts(&self) -> (u64, u64) {
        (
            self.counts.video.load(Ordering::Relaxed),
            self.counts.audio.load(Ordering::Relaxed),
        )
    }

    pub fn finish(&self) -> Result<()> {
        self.appsrc.end_of_stream()?;
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if !self.poll()? {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_player_delivers_rgba_frames_from_real_rtp() {
        gst::init().unwrap();
        let mailbox = FrameMailbox::default();
        let player = Player::new_embedded(40, mailbox.clone()).unwrap();
        let source = gst::parse::launch("videotestsrc is-live=true num-buffers=45 ! video/x-raw,width=320,height=180,framerate=30/1 ! x264enc tune=zerolatency speed-preset=ultrafast key-int-max=10 ! h264parse ! mpegtsmux alignment=7 ! rtpmp2tpay ! appsink name=out sync=false")
            .unwrap().downcast::<gst::Pipeline>().unwrap();
        let output = source
            .by_name("out")
            .unwrap()
            .downcast::<gst_app::AppSink>()
            .unwrap();
        source.set_state(gst::State::Playing).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut frame = None;
        while std::time::Instant::now() < deadline {
            if let Some(sample) = output.try_pull_sample(gst::ClockTime::from_mseconds(30)) {
                let map = sample.buffer().unwrap().map_readable().unwrap();
                player.push(map.as_slice()).unwrap();
            }
            assert!(player.poll().unwrap());
            if let Some(received) = mailbox.take() {
                frame = Some(received);
                break;
            }
        }
        source.set_state(gst::State::Null).unwrap();
        let frame = frame.expect("decoded GTK frame");
        assert_eq!((frame.width, frame.height), (320, 180));
        assert!(frame.stride >= 320 * 4);
        assert_eq!(frame.rgba.len(), frame.stride * 180);
        player.set_muted(true);
        player.set_muted(false);
    }
}
