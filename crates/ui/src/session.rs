use pardus_cast_core::control::{unix::Channel, ReceiverCommand, ReceiverEvent};
use pardus_cast_media::{
    is_mpegts_rtp,
    pipeline::{FrameMailbox, Player, VideoFrame},
    END_SESSION, MAX_PACKET,
};
use std::io;
use std::os::unix::{
    fs::{DirBuilderExt, PermissionsExt},
    net::{UnixDatagram, UnixListener},
};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

struct Runtime(PathBuf);
impl Runtime {
    fn create() -> Result<Self> {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path = base.join(format!(
            "pc-{}-{}",
            std::process::id(),
            suffix % 1_000_000_000
        ));
        std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0.join("m"));
        let _ = std::fs::remove_file(self.0.join("c"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

pub struct Tick {
    pub events: Vec<ReceiverEvent>,
    pub frame: Option<VideoFrame>,
    pub ended: bool,
    pub video: u64,
    pub audio: u64,
}

pub struct Session {
    _runtime: Runtime,
    listener: UnixListener,
    media: UnixDatagram,
    channel: Option<Channel>,
    child: Child,
    player: Player,
    frames: FrameMailbox,
    buffer: Vec<u8>,
    media_ended: bool,
    stopping: bool,
    stop_started: Option<Instant>,
    terminal_event: bool,
    control_closed: bool,
}

impl Session {
    pub fn start(receiver: &Path, interface: &str, name: &str, latency: u32) -> Result<Self> {
        let receiver = receiver
            .canonicalize()
            .map_err(|_| "Ağ alıcısı bulunamadı. İki ikili dosyayı aynı dizine koyun.")?;
        let runtime = Runtime::create()?;
        let media_path = runtime.0.join("m");
        let control_path = runtime.0.join("c");
        let media = UnixDatagram::bind(&media_path)?;
        let listener = UnixListener::bind(&control_path)?;
        std::fs::set_permissions(&media_path, std::fs::Permissions::from_mode(0o600))?;
        std::fs::set_permissions(&control_path, std::fs::Permissions::from_mode(0o600))?;
        media.set_nonblocking(true)?;
        listener.set_nonblocking(true)?;
        let frames = FrameMailbox::default();
        let player = Player::new_embedded(latency, frames.clone())?;
        let child = Command::new("/usr/bin/pkexec")
            .arg(receiver)
            .arg("--interface")
            .arg(interface)
            .arg("--name")
            .arg(name)
            .arg("--media-socket")
            .arg(&media_path)
            .arg("--ui-socket")
            .arg(&control_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("Grafik yetkilendirme başlatılamadı (pkexec): {e}"))?;
        Ok(Self {
            _runtime: runtime,
            listener,
            media,
            channel: None,
            child,
            player,
            frames,
            buffer: vec![0; MAX_PACKET + 1],
            media_ended: false,
            stopping: false,
            stop_started: None,
            terminal_event: false,
            control_closed: false,
        })
    }

    pub fn command(&mut self, command: ReceiverCommand) -> Result<()> {
        if matches!(&command, ReceiverCommand::Stop) {
            if self.stopping {
                return Ok(());
            }
            self.stopping = true;
            self.stop_started = Some(Instant::now());
            if let Some(channel) = self.channel.as_mut() {
                if channel.send(&command).is_err() {
                    self.channel = None; // EOF also stops receiver
                }
            } else {
                let _ = self.child.kill(); // cancel pending graphical authentication
            }
            return Ok(());
        }
        self.channel
            .as_mut()
            .ok_or("Alıcı kontrol bağlantısı hazır değil")?
            .send(&command)?;
        Ok(())
    }

    pub fn abort(&mut self) {
        let _ = self.command(ReceiverCommand::Stop);
        // A broken control/decoder connection must not keep the radio running.
        if self.channel.take().is_some() {
            self.control_closed = true;
        }
    }

    pub fn set_muted(&self, muted: bool) {
        self.player.set_muted(muted);
    }

    pub fn poll(&mut self) -> Result<Tick> {
        let mut events = Vec::new();
        if self.channel.is_none() && !self.terminal_event && !self.control_closed {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    // Confirm the peer is the privileged receiver on Linux.
                    #[cfg(target_os = "linux")]
                    {
                        use std::os::fd::AsRawFd;
                        let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
                        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
                        let result = unsafe {
                            libc::getsockopt(
                                stream.as_raw_fd(),
                                libc::SOL_SOCKET,
                                libc::SO_PEERCRED,
                                &mut cred as *mut _ as *mut libc::c_void,
                                &mut len,
                            )
                        };
                        if result != 0 || cred.uid != 0 {
                            return Err("Alıcı kontrol soketinin yetkisi doğrulanamadı".into());
                        }
                    }
                    let mut channel = Channel::new(stream)?;
                    if self.stopping {
                        channel.send(&ReceiverCommand::Stop)?;
                    }
                    self.channel = Some(channel);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
        }
        if let Some(channel) = self.channel.as_mut() {
            let (received, eof) = channel.receive::<ReceiverEvent>()?;
            self.terminal_event |= received
                .iter()
                .any(|e| matches!(e, ReceiverEvent::Stopped | ReceiverEvent::Error { .. }));
            events.extend(received);
            if eof {
                self.channel = None;
                self.control_closed = true;
            }
        }
        if !self.stopping && !self.media_ended {
            if !self.player.poll()? {
                return Err("Medya akışı beklenmedik biçimde kapandı".into());
            }
            for _ in 0..128 {
                match self.media.recv(&mut self.buffer) {
                    Ok(n) if &self.buffer[..n] == END_SESSION => {
                        self.media_ended = true;
                        break;
                    }
                    Ok(n) if is_mpegts_rtp(&self.buffer[..n]) => {
                        self.player.push(&self.buffer[..n])?
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e.into()),
                }
            }
        }
        let mut ended = false;
        if let Some(status) = self.child.try_wait()? {
            ended = true;
            if !self.terminal_event {
                if self.stopping || status.success() {
                    events.push(ReceiverEvent::Stopped);
                } else {
                    events.push(ReceiverEvent::Error { message: format!("Ağ alıcısı başlatılamadı veya kapandı ({status}). Yetkilendirmeyi ve Wi-Fi adaptörünü kontrol edin.") });
                }
            }
        }
        if self.stopping
            && self
                .stop_started
                .is_some_and(|time| time.elapsed() > Duration::from_secs(12))
        {
            self.channel = None; // ensure the receiver sees disconnect even if stop command was lost
        }
        let (video, audio) = self.player.counts();
        Ok(Tick {
            events,
            frame: self.frames.take(),
            ended,
            video,
            audio,
        })
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(channel) = self.channel.as_mut() {
            let _ = channel.send(&ReceiverCommand::Stop);
        } else if !self.terminal_event && !self.stopping {
            let _ = self.child.kill();
        }
        // Closing the channel is a stop signal even if the explicit command cannot be delivered.
    }
}
