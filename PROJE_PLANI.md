# Pardus için Rust ile Kablosuz Ekran Alıcısı

## Amaç ve bilinen ortam

Android tabletin ekranını, tabletin kendi kablosuz projeksiyon menüsünden Pardus 25.2 kurulu akıllı tahtaya kablosuz yansıtmak. Tahtada geliştirilecek uygulamanın dili Rust olacak.

Bilinenler: ilk test cihazı bir Android tablet; hedef işletim sistemi Pardus 25.2; kullanıcı aynı tabletle tahtanın önceki Windows kurulumuna kablosuz yansıtma yapabiliyordu. Tabletin tam modeli, Android/EMUI/HarmonyOS sürümü, tahtanın modeli, Pardus'un ETAP varyantı olup olmadığı, Wi-Fi donanımı ve masaüstü oturumu henüz doğrulanmadı.

**Ana yaklaşım: tahtayı Miracast alıcısı yapmak.** Bu bir çalışma hipotezidir; önce gerçek cihazlarla doğrulanacak. Başlangıçta tablete uygulama yükleme gerektirmeyen kullanım hedeflenir. Miracast desteklenmiyorsa alternatif yaklaşım ayrı bir kapsam kararı olacaktır.

## Teknik dayanak ve belirsizlikler

- Android cihazların kablosuz ekran menüsü üreticiye göre Miracast veya Google Cast kullanabilir. Menü adından tek başına protokol çıkarılamaz. [ScreenBeam üretici açıklaması](https://commercial.screenbeam.com/en/support/why-cant-my-android-device-connect).
- Linux'ta alıcı yaklaşımı için MiracleCast incelenebilir. Proje alıcı rolünü ve P2P donanımı gereksinimini belgeliyor. Pardus forumunda da bu tabanı kullanan bir uyarlamanın çalıştığı bildirilmiş. Bu bir topluluk deneyimidir; Pardus 25.2 ve kullanıcının Android tablet modeli için doğrulama sayılmaz. [MiracleCast](https://github.com/albfan/miraclecast), [Pardus topluluk deneyimi](https://forum.pardus.org.tr/t/cozuldu-pardus-tahtaya-tablet-telefon-laptop-yansitma/33661).
- GNOME Network Displays'in belgelenen ana yönü Linux ekranını başka alıcıya göndermektir. Bizim ihtiyacımız tablet görüntüsünü almak olduğundan onu doğrudan çözüm olarak seçmiyoruz. [Proje belgesi](https://github.com/GNOME/gnome-network-displays/blob/master/README.md).

Windows'ta çalışmış olması donanım için olumlu işarettir; Linux sürücüsünün aynı yetenekleri sunduğunu kanıtlamaz. Normal bir Wi-Fi erişim noktası açmak da tek başına Miracast alıcısı oluşturmaz.

## İlk sürümün kapsamı

1. Tahtada Türkçe bir uygulama açılır ve `Pardus-Tahta-5A` gibi değiştirilebilir bir ad gösterilir.
2. Kullanıcı alıcıyı başlatır; tabletin kablosuz projeksiyon listesinde tahta görünür.
3. Kullanıcı tabletten tahtayı seçer. Tahtada bağlantı isteği için kabul/ret akışı hedeflenir; bunun gerçek protokol akışıyla uyumu prototipte doğrulanır.
4. Tablet ekranı tahtada tam ekran gösterilir; en-boy oranı korunur, dikey/yatay yön değişimi işlenir.
5. Kullanıcı yayını durdurabilir. Kopma veya hata sonrasında uygulama yeniden bağlantı bekleyebilir.
6. Uyumluluk doğrulandığında tablet sesi tahtanın seçili ses çıkışından oynatılır.

İlk görüntü prototipi sessiz olabilir; ilk kullanılabilir sürümde ses, test edilen Android tabletin desteklediği biçimlerle sınırlandırılır.

İlk sürüm dışında: birden fazla eşzamanlı yayın, tahtadan tablete dokunarak kontrol, ekran kaydı, internet üzerinden bağlantı, iOS/AirPlay, Google Cast alıcılığı ve korumalı içerik oynatımı. Kalemle görüntü üzerine çizim sonradan bağımsız bir tahta katmanı olarak değerlendirilebilir; tablete geri dokunma göndermek ayrı bir özelliktir.

## Bağlantı mimarisi

```mermaid
flowchart LR
    T[Android tablet: kablosuz projeksiyon] -->|Miracast / Wi-Fi Direct| W[Tahtanın Wi-Fi kartı]
    W --> N[Linux ağ bileşenleri]
    N <--> R[Rust: keşif ve oturum yönetimi]
    N --> M[GStreamer: medya alımı ve çözme]
    R <--> M
    R <--> U[Rust: Türkçe kullanıcı arayüzü]
    M --> E[Tahta ekranı ve hoparlörü]
```

Bu şema mantıksal bileşenleri gösterir. Medya paketlerinin uygulamada gereksiz kopyalanmadan doğrudan GStreamer tarafından alınması tercih edilir.

Miracast oturumunda Wi-Fi Direct keşfi, alıcı yeteneklerinin duyurulması, eşleşme, IP yapılandırması, RTSP oturum görüşmesi ve medya aktarımı birlikte çalışmalıdır. Yalnızca bir RTSP sunucusu veya video oynatıcı yazmak yeterli değildir. RTSP akışının rol ve mesaj sırası Miracast gereksinimlerine göre uygulanacaktır.

### Rust ve sistem bileşenleri

| Bileşen | Öneri | Sorumluluk |
|---|---|---|
| Uygulama çekirdeği | Rust | Oturum durumları, hata yönetimi, ayarlar |
| Asenkron işler | Tokio adayı | Zaman aşımı, ağ olayları; GUI döngüsüyle kontrollü iletişim |
| Linux servis iletişimi | zbus adayı | D-Bus üzerinden ağ servisleri ve dar kapsamlı yardımcı servis |
| Wi-Fi Direct | Mevcut wpa_supplicant / uygun ağ yöneticisi | Keşif, WFD duyurusu, grup oluşturma, bağlantı olayları |
| IP yapılandırması | Hedef sistemin uygun mevcut bileşeni | Grup rolüne göre DHCP/IP yönetimi ve temizleme |
| Miracast oturumu | Rust modülü | Yetenek görüşmesi, RTSP mesajları, canlılık kontrolü, kapanış |
| Görüntü ve ses | GStreamer'ın Rust bağları | Medya alımı, tamponlama, ayrıştırma, çözme ve oynatma |
| Arayüz | GTK4 / gtk-rs adayı | Dokunmatik kullanıma uygun Türkçe ekran |
| Paketleme | Debian `.deb` | Pardus 25.2 üzerinde kurulum, bağımlılıklar, kaldırma |
| Günlükler | tracing adayı | Kullanıcıya anlaşılır hata ve teknik teşhis |

Bu seçim, uygulama kodunu Rust ile yazmak anlamına gelir; Wi-Fi sürücüsünü, video çözücüyü ve masaüstü kütüphanelerini sıfırdan Rust ile yeniden yazmayı gerektirmez. Kesin crate sürümleri hedef Pardus sistemindeki GTK/GStreamer ve Rust araç zinciri uyumluluğuna göre sabitlenecek.

wpa_supplicant'ın belgelenmiş D-Bus API'sinde P2P arayüzleri ve WFD bilgisi bulunur. Hedefte kullanılabilirliği ve yetkiler yine test gerektirir. [API belgesi](https://w1.fi/wpa_supplicant/devel/dbus.html). GTK4 için Rust bağları ve GStreamer için Rust bağlama desteği mevcuttur. [gtk4-rs](https://github.com/gtk-rs/gtk4-rs), [GStreamer Rust](https://gstreamer.freedesktop.org/bindings/rust.html).

### Ağ yönetiminde temel karar

NetworkManager ve uygulama aynı Wi-Fi arayüzünü birbirinden habersiz yönetmemeli. İlk prototipte hedefin mevcut ağ düzeni incelenecek. Mümkünse mevcut servislerle birlikte çalışılacak; bu yol uygun değilse yalnızca alıcıya ayrılmış, Linux sürücüsü doğrulanmış ikinci bir USB Wi-Fi adaptörü değerlendirilecek.

MiracleCast fizibilite karşılaştırması için kullanılabilir; nihai ürünün zorunlu C tabanlı çekirdeği olarak kabul edilmiyor. Kod yeniden kullanımı kararı verilirse ilgili dosyaların lisansları ayrıca incelenecek.

Miracast için internet gerekmeyen yerel bağlantı hedeflenir. Aynı okul Wi-Fi ağına bağlı olma zorunluluğu getirilmez. Tahtanın mevcut Wi-Fi internet bağlantısıyla eşzamanlı çalışma yeteneği adaptör/sürücüye bağlıdır; garanti edilmez. Gerekirse tahtanın interneti Ethernet üzerinden sağlanabilir.

## Geliştirme aşamaları

Süreler bir geliştirici, erişilebilir gerçek cihazlar ve desteklenen donanım varsayımıyla tahmindir. Arızalı veya yetersiz sürücüleri geliştirme işi bu tahmine dahil değildir.

| Aşama | Tahmini süre | Somut çıktı ve bitiş koşulu |
|---|---|---|
| 0 — Donanım/protokol doğrulama | 2–4 iş günü | Android tablet modeli ve protokolü, Pardus oturumu, Wi-Fi P2P/WFD desteği; mümkünse referans alıcıyla bağlantı; devam/engel raporu |
| 1 — Rust teşhis ve ağ prototipi | 4–7 iş günü | Donanım raporu, kontrollü alıcı duyurusu, tablet listesinde görünme, P2P/IP bağlantısı, temiz kapanış |
| 2 — İlk görüntü | 7–12 iş günü | Rust oturum görüşmesi ve GStreamer üzerinden gerçek Android tablet ekranının alınması; kopma/yeniden bağlanma |
| 3 — Kullanılabilir uygulama | 5–8 iş günü | Türkçe arayüz, tam ekran, bağlantı yönetimi, yön değişimi, uygun ses biçimiyle oynatma |
| 4 — Pardus paketi ve pilot | 5–8 iş günü | `.deb`, kurulum/kaldırma, yetki sınırları, ders süresi testi, kullanım ve teşhis kılavuzu |

Toplam yaklaşık 23–39 iş günü, yani 5–8 çalışma haftasıdır. İlk görüntü prototipi yaklaşık 3–5 haftalık hedef olarak ele alınır. Faz 0 başarısız olursa bu takvimle devam edilmez; donanım/protokol engeli ve çözüm seçenekleri belgelenir.

### Faz 0 için toplanacak bilgiler

- Android tabletin tam model adı ve Android/EMUI/HarmonyOS sürümü; kablosuz projeksiyon menüsünün adı.
- Tahtanın model/faz bilgisi; `/etc/os-release` ve çekirdek sürümü.
- Wi-Fi kartı, sürücüsü, firmware'i ve anten durumu.
- `iw list` içinde P2P yetenekleri ve geçerli eşzamanlı arayüz kombinasyonları.
- `nmcli device` ve mevcut NetworkManager/wpa_supplicant düzeni.
- X11/Wayland oturumu, GPU, donanımsal video çözme ve ses çıkışı.
- Yetkili kurulum hesabına erişim ve okulun cihaz politikaları.

Bu incelemeler hedef tahtada yapılmalıdır. Mevcut geliştirme bilgisayarının sonuçları tahta uyumluluğu sayılmaz.

### Başlangıç iş listesi

1. Hedef cihaz raporu şemasını ve uyumluluk tablosunu oluştur.
2. Rust workspace ve `doctor` komutunu hazırla; ilk sürümü yalnızca teşhis yapsın.
3. Ağ olayları ve oturum durumlarını modelle: kapalı, hazır, eşleşiyor, bağlanıyor, yayın alıyor, kapanıyor, hata.
4. Hedef ağ servisiyle keşif/WFD duyurusu ve P2P yaşam döngüsünü doğrula.
5. Miracast mesaj akışını, zaman aşımlarını ve medya yetenek görüşmesini uygula.
6. GStreamer görüntü/ses yolunu gerçek tablet yayınına bağla.
7. Arayüz, paketleme ve pilot kabul testlerini tamamla.

## Başarı ölçütleri ve testler

Bunlar önceden verilmiş performans garantileri değil, hedef donanımda ölçülecek kabul ölçütleridir.

| Alan | Hedef / doğrulama |
|---|---|
| Keşif | Alıcı hazır olduktan sonra tablet araması başlatıldığında 15 saniye içinde görünme |
| İlk görüntü | Gerekli kullanıcı onayları tamamlandıktan sonra 10 saniye içinde görüntü |
| Görüntü | Önce 720p/30 fps; yeterli donanımda 1080p/30 fps; yalnızca desteklenen modları duyurma |
| Gecikme | Kontrollü yerel testte 720p'de tipik uçtan uca gecikme hedefi ≤250 ms; ölçüm koşulları ve yüksek gecikmeler raporlanır |
| Kararlılık | 40 dakika ders kullanımında uygulama çökmesi veya kendiliğinden oturum kopması olmaması |
| Tekrar bağlantı | 10 ardışık bağlan/kes döngüsünde uygulamayı yeniden başlatmadan yeniden kullanım |
| Ses | Konuşma/video örnekleriyle duyulabilir çıkış ve rahatsız etmeyen ses-görüntü uyumu |
| Hata toparlama | Tablet Wi-Fi kapatma, mesafe artışı, paket kaybı ve beklenmeyen çıkış sonrası yeniden hazır olma |
| Sistem | Kapanış/çökme sonrası arayüz, rota, DHCP ve geçici kuralların temizliği; mevcut ağ düzeninin geri gelmesi |
| Kurulum | Temiz Pardus 25.2 kurulumunda paket bağımlılıklarının doğru çözülmesi ve kaldırmanın doğrulanması |

Protokol ayrıştırıcıları için bozuk/kesik mesaj, sınır boyut, zaman aşımı ve durum geçişi testleri yazılacak. Gerçek cihaz testleri birincil Android tablette yapılacak; genelleştirilmiş destek iddiasından önce ek modellerle uyumluluk tablosu çıkarılacak. Derleme, biçimlendirme ve statik kontroller CI içinde çalıştırılacak; donanım testleri ayrıca yürütülecek.

## Güvenlik ve işletim

- Grafik arayüz normal kullanıcı hesabında çalışır. Ağ yapılandırması için zorunlu yetkiler dar bir servis/politika üzerinden verilir.
- Bağlantı kabul/ret ve öğretmenin yayını sonlandırabilmesi sağlanır. Tablette desteklenmeyen bir PIN akışı vaat edilmez.
- Medya servisleri yalnızca gerekli arayüz ve portlarda erişilebilir olur; güvenlik duvarı bütünüyle kapatılmaz.
- Ekran/ses kaydı varsayılan olarak yapılmaz; teknik günlüklerde sırlar ve gereksiz cihaz kimlikleri tutulmaz.
- Korunan medya yalnızca standart ve izinli oynatma yollarıyla ele alınır; HDCP gerektiren içerik ilk sürüm kapsamı dışındadır.

## Riskler ve karar noktaları

| Risk | Yaklaşım |
|---|---|
| Android tablette Miracast bulunmaması | Faz 0'da doğrula; gerekirse tablet uygulamasıyla MediaProjection + WebRTC seçeneğini ayrı planla. Android platform entegrasyonu gerekebileceği açıkça belirtilir. |
| Linux Wi-Fi sürücüsünde P2P/WFD eksikliği | Doğrulanmış uyumlu adaptör seç; yalnızca Wi-Fi bağlantısı sunan adaptörü yeterli sayma. |
| Mevcut internet bağlantısıyla çakışma | Eşzamanlı arayüz desteğini ölç; Ethernet veya ayrı adaptör seçeneğini değerlendir. |
| Üreticiye özgü protokol davranışı | Gerçek Android tablet ile erken test, açık uyumluluk tablosu, kontrollü yeniden deneme. |
| CPU veya video çözücü yetersizliği | Donanımsal çözmeyi doğrula; 720p ve ölçülmüş tamponlama ile başla. |
| Hedef GTK/GStreamer paketlerinin uyumsuzluğu | Bağımlılıkları Pardus 25.2 üzerinde seç ve sürümleri sabitle. |
| Eski örneklerden kod alma/lisans uyumsuzluğu | Referans incelemeyi kod aktarımından ayır; yeniden kullanım öncesi dosya lisanslarını kontrol et. |

## Planlanan depo düzeni

```text
Cargo.toml
crates/
  core/          # Oturum durumu ve ortak veri tipleri
  network/       # P2P, D-Bus, IP ve temizlik
  miracast/      # WFD/RTSP görüşmesi ve canlılık kontrolü
  media/         # GStreamer alım ve oynatma
  ui/            # Türkçe GTK arayüzü
  doctor/        # Teşhis komutu
packaging/       # Debian paketi, gerekli servis/politika dosyaları
docs/            # Kullanım, kurulum, uyumluluk ve ölçüm sonuçları
tests/           # Protokol ve bütünleşme senaryoları
```

Rust çalışma alanı, ortak rapor modeli, teşhis aracı ve bir bağlantı prototipi hazırdır. Prototip seçilen Wi-Fi kartını ayrı Linux ağ ad alanında yönetir, WFD duyurusu yapar, PBC eşleşmesi ve DHCP ile grup bağlantısı kurmayı hedefler. Rust RTSP görüşmesi ve RTP paket sayımı loopback kaynakla test edilmiştir. [Teşhis kılavuzu](docs/TESHIS.md) ve [alıcı denemesi](docs/ALICI.md) hedef tahtada kullanılacaktır. Gerçek Android tablet ve Pardus Wi-Fi donanımı doğrulanmadan donanım kabulü tamamlanmış sayılmaz. GStreamer görüntü/ses oynatıcı modülü ayrıca tamamlandı. H.264/AAC ve WFD LPCM sentetik RTP yayınları Linux GStreamer üzerinde çözüldü. [Medya kılavuzu](docs/MEDYA.md). GTK4 Türkçe dokunmatik arayüzü de tamamlandı. Kontrollü testte grafik bağlantı onayı ve gömülü medya gösterimi çalıştı. [Arayüz kılavuzu](docs/ARAYUZ.md). Yansı adıyla açık renkli arayüz, geometrik bozkurt logosu ve Debian kurulum paketi hazırlandı. [Görsel kimlik](docs/TASARIM.md) ve [kurulum kılavuzu](packaging/README.md). Gerçek cihaz pilotu sonraki aşamadır.
