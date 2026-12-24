# Yansı – Türkçe dokunmatik ekran

![GTK4 ana ekranı](yansi-onizleme.png)

Arayüz; Wi-Fi kartı ve tahta adı seçimi, alıcıyı başlatma, bağlantı isteğini kabul/ret, anlık bağlantı durumu, gömülü video görüntüsü, ses açma/kapatma ve tam ekran kontrolleri içerir.

## Pardus 23/25 ve Debian 12/13 üzerinde kullanma

Miracast destekli bir Android tablet kullanın. Menü adı cihazınıza göre değişebilir.

Linux x86_64 için `yansi_0.4.0-1_amd64.deb` dosyasını tahtaya kopyalayın ve bulunduğu dizinde çalıştırın:

```bash
sudo apt install ./yansi_0.4.0-1_amd64.deb
```

Tahtanın etkin masaüstü oturumunda grafik Polkit yetkilendirme aracısı çalışmalıdır. Grafik uygulamayı normal kullanıcıyla açın. Kurulum sonrası Rust derleyicisi gerekmez.

1. Uygulama menüsünden **Yansı**'yı açın.
2. Wi-Fi adaptörü için varsayılan **Otomatik** seçimini kullanın. **Yansıtmayı başlat** düğmesine dokunun ve yönetici kimlik doğrulamasını tamamlayın. Yansı boş fiziksel Wi-Fi kartlarını, P2P-client/P2P-GO desteğini, kablosuz engelleme durumunu ve mevcut bağlantıları denetler. Yansı boş karta öncelik verir. Tek kart ağa bağlıysa önce internet bağlantısını koruyarak yansıtmayı dener. **Wi-Fi ve yansıtma birlikte** yazısını gördüğünüzde tabletten tahtayı seçin. Eşzamanlı bağlantı kurulamazsa **Wi-Fi’ı kes** seçeneğiyle yalnızca bu oturum için izin verebilirsiniz. **Vazgeç** seçeneği veya 60 saniye yanıtsız bırakmak bağlantıyı korur. Kesinti sırasında internet erişimi durabilir. Yansı oturum bittiğinde veya başlatma başarısız olduğunda aynı kayıtlı ağa yeniden bağlanmayı dener. Ağ erişilemiyorsa ya da parola istenirse tahtanın ağ menüsünü kullanın.
3. Ekranda **Bağlantı bekleniyor** görülünce Android tabletin kablosuz ekran menüsünden `Yansi-Tahta` adını seçin. İsteği 20 saniye içinde **Kabul et** düğmesiyle onaylayın.
4. Görüntü ve ses arayüz içinde oynatılır. **Tam ekran** ayar panelini gizler; Escape ile geri dönebilirsiniz. **Sesi kapat/aç** uygulama sesini yönetir.
5. **Yayını durdur** veya uygulamayı kapatmak kablosuz oturumu sonlandırır. Yansı geçici olarak ayırdığı kartın önceki yönetim ve bağlantı ayarını geri yüklemeyi dener. Kesintisiz internet gerekiyorsa ikinci bir Wi-Fi Direct adaptörü kullanın.

Arayüz dışında kalan ağ ve donanım gereksinimleri için [teşhis](TESHIS.md) ve [medya](MEDYA.md) kılavuzlarına bakın. 60 ms ayarı RTP jitter ve TS demux tamponu konfigürasyonudur, ölçülmüş uçtan uca gecikme değildir.

Ağ alıcısını farklı dizine kurduysanız `yansi --receiver /mutlak/yol/ad` ile seçebilirsiniz. Donanım olmadan yalnızca ekran akışını incelemek için `--demo` kullanın; bu mod ağ bağlantısı veya medya yayını açmaz.

## Mimari

GTK arayüzü normal kullanıcıda medya pipeline'ını çalıştırır. RTP datagramları özel Unix soketinden alınıp GStreamer tarafından çözülür; RGBA kareleri bir karelik posta kutusundan GTK Picture bileşenine aktarılır. En-boy oranı korunur ve yeni kare eski kareyi değiştirir. Ses aynı GStreamer pipeline'ında oynatılır. Bağlantı ve kontrol mesajları ayrı Unix stream soketinde tipli JSON olarak taşınır.

Yetkili ağ sürecinin bağlantı olayları ekrandaki durumu yönetir. Gelen isteği kabul veya ret komutları istek adresiyle eşleştirilir. Grafik bağlantısının kapanması alıcının durması için de bir işarettir. Arayüz gerçek bir video karesi almadan "Yayında" durumuna geçmez.

## Geliştirme ve test

Pardus ve Debian tabanlı geliştirme ortamında GTK4 başlıkları için `libgtk-4-dev`, GStreamer için `libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev pkg-config` gereklidir.

```bash
cargo build --release --locked -p pardus-cast-ui --features gtk-runtime
cargo build --release --locked -p pardus-cast-receiver
cargo test --workspace --locked --features pardus-cast-ui/gtk-runtime
```

Gerçek Linux x86_64 GTK4 4.8 ve GStreamer 1.22 ortamında arayüz, yerel kontrol ve gerçek RTP'den gömülü RGBA kare elde etme yolu doğrulanmıştır. Ayrıca izole konteynerde normal kullanıcı, özel bir test Polkit kuralıyla yalnızca sentetik alıcıyı başlattı; GTK'dan isteği kabul edip sanal ekran ve ses çıkışında H.264/AAC yayını gördü. Tam ekran ve kapatma düğmeleri de denendi. Bu test kuralı Pardus için önerilen üretim politikası değildir ve paketlenmez.

Önceki arayüz sürümünde gerçekleştirilen medya testi:

![GTK içinde sentetik RTP test görüntüsü](arayuz-yayin-test.png)

Gerçek Android tablette ve hedef Wi-Fi sürücüsünde uçtan uca saha testi hâlâ gereklidir. Arayüz mevcut prototipin tek oturum kısıtını korur; yayın bittikten sonra yeniden başlatılabilir. Yansı .deb paketinde uygulama ve alıcı sabit bir konuma kurulur; Polkit eylemi yönetici kimlik doğrulaması ister.

Teknik kaynaklar: [GTK4 Rust bağları](https://github.com/gtk-rs/gtk4-rs), [GStreamer Rust bağları](https://gstreamer.freedesktop.org/bindings/rust.html).

## Uyumluluk ve otomatik onarım

Alıcı kapalıyken ana ekranın sağ altındaki **Uyumluluk** düğmesine dokunun. Kontroller arka planda çalışır. Önce engelleri ve belirsiz sonuçları inceleyin. Önerilen işlemler varsa pencerenin üstünde gösterilir. **Otomatik onar** düğmesine dokunmak listelenen değişiklikleri onaylar. Yönetici doğrulaması istenebilir. Onarım sonrasında Yansı kontrolleri tekrarlar. Fiziksel anahtarı açtıktan veya yeni kart taktıktan sonra **Yeniden tara** düğmesini kullanabilirsiniz.

İşlemler sistem genelinde etkili olabilir. Wi-Fi açıldığında veya NetworkManager başlatıldığında kayıtlı ağlara otomatik bağlantı kurulabilir. Yansı etkin bağlantıyı ayırma komutu vermez. [Denetim kapsamı](TESHIS.md)

## Otomatik güncellemeler

0.3.2 ile birlikte Yansı açılırken GitHub’daki `berkansgrc/yansi` deposunun son 30 yayınına bakar. Bu deneysel kanala ön sürümler de dahildir. Denetim altı saatte bir, hata halinde 30 dakika sonra yinelenir. Aktif alıcı oturumunda yeni denetim başlamaz. Daha önce başlayan bir indirme arka planda bitebilir. Demo modunda güncelleyici devre dışıdır.

1. Ana ekranda **Güncellemeleri denetle** ile elle de kontrol edebilirsiniz.
2. Yeni paket hazır olduğunda sağ alttaki **Güncelle** düğmesine dokunun. Yansı paketi tekrar denetler ve Pardus Paket Kurucu’yu açar. Kurucu bulunamazsa sistemin varsayılan Debian paket uygulaması kullanılır.
3. Kurulumu onaylayın. Başarıyla tamamlandığında Yansı’yı kapatıp yeniden açın. Kurulumu iptal ederseniz yeniden denetleyerek pakete dönebilirsiniz.

GitHub'a HTTPS üzerinden sürüm ve dosya istekleri gider. Yansı bu isteklere tablet adı, ekran içeriği veya teşhis raporu eklemez. İnternet yoksa yerel yansıtma kullanılabilir. İndirme için curl ve CA sertifikaları yeni .deb paketinin bağımlılıklarına eklendi.

Paketler kullanıcı önbelleğinde (`$XDG_CACHE_HOME/yansi/updates`, varsayılan olarak `~/.cache/yansi/updates`) tutulur. Yalnızca sürüm etiketiyle eşleşen sayısal sürüm ve paket revizyonuna sahip amd64 .deb dosyaları kabul edilir. 32 MiB sınırı uygulanır. SHA-256 değeri aynı GitHub yayınının dosya verisinden alınır. Bu kontrol aktarım bütünlüğü sağlar, bağımsız bir yayıncı imzası sağlamaz. Depo ve yayın hesabının güvenilirliği gereklidir.
