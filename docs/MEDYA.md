# Pardus üzerinde canlı görüntü ve ses

Yansı kurulum paketi GStreamer oynatıcısını `yansi-player`, yetkili Wi-Fi Direct/RTSP alıcısını `/usr/lib/yansi/yansi-receiver` olarak kurar. Bu kılavuz ayrı terminal üzerinden medya oynatmayı anlatır.

## Kurulum

Pardus'ta ağ ve medya çalışma zamanı paketlerini yükleyin:

```bash
sudo apt install iw iproute2 network-manager wpasupplicant dnsmasq-base udhcpc \
  gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-plugins-good \
  gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly gstreamer1.0-libav \
  gstreamer1.0-x gstreamer1.0-pulseaudio
```

Oynatıcı GStreamer 1.20+ ile derlenir. Linux ikilisi Debian 12 x86_64 ortamında GStreamer 1.22 çalışma zamanı ile derlendi; Pardus 25.2'de eklenti ve gerçek çıkış erişimi ayrıca doğrulanmalıdır. Tahtada Rust derleyicisi gerekmez. Tahta ARM64 ise hedefte veya ona uygun Linux geliştirme ortamında yeniden derleme gerekir.

## Kullanım

1. Wi-Fi Direct destekli ve okul ağı bağlantısı için kullanılmayan adaptörü seçin. [Alıcı kılavuzundaki](ALICI.md) hazırlık adımlarını uygulayın. Aşağıdaki örnekte adaptör `wlan1` olarak kabul edilmiştir.
2. Yansı kurulum paketini yükleyin.
3. **Normal masaüstü kullanıcısıyla** oynatıcıyı çalıştırın. Oynatıcı ağ alıcısı için sudo çağırır; istenirse yetkili şifreyi girin.

```bash
yansi-player \
  --receiver /usr/lib/yansi/yansi-receiver \
  --interface wlan1 --name Yansi-Tahta-5A
```

4. Android tabletin kablosuz ekran menüsünde tahtayı seçin ve terminalde gelen bağlantı isteği için `e` yazarak onaylayın.
5. RTSP PLAY sonrasında GStreamer görüntüyü ayrı pencereye, sesi mevcut masaüstü ses çıkışına verir. Tablet ses düzeyini ve tahtanın çıkış aygıtını kontrol edin. Çıkmak için Ctrl+C kullanın.

Öntanımlı jitter tamponu 60 ms. Kablosuz ağda takılma görülürse oynatıcıya örneğin `--latency-ms 100` ekleyin. Aynı değer TS demux gecikmesine de uygulanır. Bu ayar uçtan uca gecikme garantisi değildir; gerçek Android tablet, ağ ve donanım üzerinde ölçülecektir.

Ekran oturumu ve ses sunucusu normal kullanıcıya ait kalır. Yalnızca ağ alıcısı sudo ile çalışır. Grafiği root olarak başlatmaya çalışırsanız oynatıcı reddeder. `--headless` yalnızca test için gerçek ekran/ses çıkışı yerine fakesink kullanır.

İki ayrı terminal ile kullanmak isterseniz önce normal kullanıcı olarak `yansi-player` çalıştırın ve ekrana yazılan mutlak Unix soket yolunu alıcıya `--media-socket YOL` seçeneğiyle verin.

## Veri akışı

```mermaid
flowchart LR
  T[Android tablet RTP/MPEG-TS] --> R[Rust Wi-Fi Direct alıcısı]
  R -->|Unix datagram| A[Rust GStreamer appsrc]
  A --> J[RTP jitter tamponu]
  J --> D[MPEG-TS depay ve LPCM uyarlaması]
  D --> M[TS demux]
  M --> V[H.264 parse ve decodebin]
  M --> S[AAC/LPCM çözme]
  V --> E[Video çıkışı]
  S --> H[Ses çıkışı]
```

Ağ alıcısı geçerli RTP datagramını gönderen kaynağa göre süzer. Unix soketi, ağ trafiğini masaüstünün ağ ad alanına açmadan paket sınırlarını korur. Gönderim bloke olmaz; tampon dolarsa paket atlanır ve sayı raporlanır. Appsrc kuyruk kapasitesi sınırlıdır. GStreamer sıra ve zaman damgalarını kullanarak RTP gecikmesini düzeltir, MPEG-TS zaman damgalarından ses/görüntüyü ortak saate göre oynatır. H.264 çözme için decodebin, kurulu donanımsal/yazılım çözücüleri değerlendirir; libav çözücüsü kullanılırsa iş parçacığı sayısı başlangıç gecikmesini azaltmak için ikiyle sınırlandırılır.

WFD R1 stereo LPCM 48 kHz ve 16 bit için özel TS akış türü standart GStreamer TS demuxer'ın tanıyacağı HDMV LPCM gösterimine çevrilir. PMT CRC yeniden hesaplanır ve LPCM özel PES başlığı aynı uzunlukta değiştirilir. Örnekler ve PES zaman damgaları korunur. Tek TS paketine sığan WFD PMT ve PES özel başlığı desteklenir; farklı paketleme veya ses biçimleri gerçek cihaz testinde gerekirse genişletilecektir.

## Doğrulama

Ekranda önce `İlk video karesi çözüldü.`, ses için `İlk ses tamponu çözüldü.` satırları görünür. Kapanışta RTP, video ve ses tamponu sayıları raporlanır. Bunlar çözülmüş tampon sayılarıdır, ekrandaki kare/ses ölçümünün yerini tutmaz.

Linux GStreamer testleri için:

```bash
cargo test --workspace --locked --features pardus-cast-media/gst-runtime
cargo build --release --locked -p pardus-cast-media --features gst-runtime
cargo build --release --locked -p pardus-cast-receiver
```

Kaynak derleme için ek paketler: `libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev pkg-config`.

Sentetik H.264/AAC ve WFD LPCM RTP akışlarını gerçek GStreamer pipeline'ına gönderen [smoke.py](../crates/media/tests/smoke.py) testi vardır. Örnekler FFmpeg ile üretilir:

```bash
mkdir -p target/media-smoke
ffmpeg -v error -y -f lavfi -i testsrc2=size=320x240:rate=30 \
  -f lavfi -i sine=frequency=440:sample_rate=48000 -t 3 \
  -c:v libx264 -profile:v baseline -preset ultrafast -tune zerolatency \
  -g 15 -keyint_min 15 -sc_threshold 0 -pix_fmt yuv420p -c:a aac -ac 2 \
  -muxdelay 0 -muxpreload 0 -muxrate 2000000 -f mpegts target/media-smoke/aac.ts
ffmpeg -v error -y -f lavfi -i testsrc2=size=320x240:rate=30 \
  -f lavfi -i sine=frequency=440:sample_rate=48000 -t 3 \
  -c:v libx264 -profile:v baseline -preset ultrafast -tune zerolatency \
  -g 15 -keyint_min 15 -sc_threshold 0 -pix_fmt yuv420p -c:a pcm_bluray -ac 2 \
  -muxdelay 0 -muxpreload 0 -muxrate 3500000 -mpegts_m2ts_mode 1 \
  -f mpegts target/media-smoke/pcm.m2ts
python3 crates/media/tests/smoke.py target/release/pardus-cast-player \
  target/media-smoke/aac.ts --duration 3
python3 crates/media/tests/smoke.py target/release/pardus-cast-player \
  target/media-smoke/pcm.m2ts --wfd-lpcm --duration 3
```

WFD LPCM testinde üretilen HDMV LPCM taşıyıcısı WFD biçimine çevrilir; gerçek Rust normalizer ve GStreamer çözme yolu sınanır. Aynı test `--real-sinks` ile hazırlanmış normal kullanıcı X11/Wayland ve ses oturumunda otomatik ses/görüntü çıkışlarını kullanabilir. Bu seçenek fiziksel çıkış açar; sanal test ortamında Xvfb ve PulseAudio kullanılmıştır. Testler gerçek tablet veya tahtanın fiziksel görüntü/ses çıkışını ölçmez.

## Sınırlar

WFD R1 UDP/MPEG-TS, H.264, stereo AAC-LC ve stereo 48 kHz/16-bit LPCM desteklenir. HDCP, AC3, RTCP, otomatik yeniden bağlantı, tam ekran kontrol arayüzü ve diğer formatlar bu sürüm kapsamı dışındadır. Donanımsal H.264 çözme, uçtan uca gecikme, fiziksel hoparlör ve gerçek Android tablet/Pardus bağlantısı saha testi gerektirir.

Teknik kaynaklar: [GStreamer AppSrc Rust API](https://gstreamer.freedesktop.org/documentation/rust/stable/latest/docs/gstreamer_app/struct.AppSrc.html), [RTP jitterbuffer](https://origin.gstreamer.freedesktop.org/documentation/rtpmanager/rtpjitterbuffer.html), [MPEG-TS demux](https://gstreamer.freedesktop.org/documentation/mpegtsdemux/tsdemux.html), [LPCM decoder](https://gstreamer.freedesktop.org/documentation/dvdlpcmdec/index.html), [WFD teknik şartnamesi](https://raw.githubusercontent.com/wiki/albfan/miraclecast/files/Wi-Fi_Display_Technical_Specification_v2.1_0.pdf).
