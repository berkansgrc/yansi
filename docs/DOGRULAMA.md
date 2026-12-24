# İlk sürüm doğrulaması

Yerel geliştirme ortamı: macOS ARM64. Rust araç zinciri sistem profilini değiştirmeden geçici bir dizine kuruldu. Kullanılan araç zinciri: Rust 1.100.1. Projenin beyan edilen minimum sürümü Rust 1.74; bağımlılıkların beyan edilen minimum sürümleri bu sınırın altında. Rust 1.74 işi CI tanımında mevcut; yerelde ayrıca çalıştırılmadı.

Tamamlanan kontroller:

- `cargo fmt --all -- --check`: geçti.
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`: geçti.
- `cargo test --workspace --locked --offline`: 20 test geçti (2 ortak model, 16 teşhis/ayrıştırma/komut, 2 CLI bütünleşme).
- `cargo build --release --locked --offline -p pardus-cast-doctor --target x86_64-unknown-linux-musl`: `rust-lld` ile geçti.

Testler; örnek Linux radyo çıktıları, eksik komut, izin/komut hatası, çoklu adaptör, radyo engelleme eşleştirmesi, ön koşul değerlendirmesi, ham çıktının dışa sızmaması, süre aşımı, JSON dışa aktarımı ve mevcut raporun korunmasını kapsıyor.

Linux x86_64 ikili dosyası çapraz derlendi; gerçek Linux üzerinde çalıştırılmadı. Linux toplama mantığı sahte Host/Runner verileriyle sınandı. macOS'taki CLI testleri Linux komutlarının çalıştırılmadığını doğruladı.

Henüz doğrulanmayanlar: Pardus 25.2 üzerinde gerçek komut çıktıları ve D-Bus erişimi, tahtanın Wi-Fi sürücüsü/firmware'i, tabletin protokol desteği, WFD duyurusu, bağlantı, görüntü/ses oynatma, gecikme ve ders süresi kararlılığı. Bunlar hedef tahtada ve sonraki alıcı prototipinde ölçülecek.

## Bağlantı prototipi doğrulaması

Rust 1.100.1 ile toplam 26 test geçti (20 önceki test, 2 P2P/WFD olay ayrıştırma, 4 RTSP testi). RTSP testlerinden biri gerçek TCP ve UDP loopback soketleriyle OPTIONS, GET/SET_PARAMETER, SETUP, PLAY, RTP ve TEARDOWN akışını sınar. Yerel macOS ağ sandbox’ı soket açmayı engellediği için test yerel soket erişimiyle çalıştırıldı ve geçti. macOS ve x86_64 Linux hedefleri için Clippy geçti. x86_64 Linux statik ikili derleme tamamlandı. Wi-Fi Direct keşfi, eşleşme, DHCP ve ağ ad alanının gerçek sürücüde davranışı laboratuvar testi bekliyor.

## GStreamer medya modülü doğrulaması

- Yerel macOS Rust çalışma alanında 30 test geçti. Linux x86_64 Debian 12 konteynerinde GStreamer 1.22 ile native Clippy hatasız tamamlandı ve 29 test geçti. Önceki teşhis aracının eksik yürütülebilir dosya testi x86_64 emülatörünün ENOENT yerine başarısız çıkış döndürmesi nedeniyle bu konteyner çalışmasında dışarıda bırakıldı; aynı test yerel macOS çalışmasında geçti.
- Optimize edilmiş x86_64 GStreamer oynatıcıyla üç saniyelik H.264/AAC yayınında 572 RTP paketi, 75 video tamponu ve 142 ses tamponu; WFD LPCM yayınında 1002 RTP paketi, 90 video tamponu ve 600 ses tamponu alındı/çözüldü. Bu sayılar sentetik giriş ve sanal test ortamına aittir; hedef tahtanın FPS/gecikme sonucu değildir.
- Oynatıcı dinamik Linux ikilisi olarak ve ağ alıcısı statik Linux ikilisi olarak üretildi. `dist/SHA256SUMS` teslim edilen üç yürütülebilir dosyanın SHA-256 özetini içerir.
- Aynı optimize edilmiş oynatıcı normal yetkisiz Linux kullanıcısıyla Xvfb sanal X11 ekranı ve PulseAudio sanal çıkışı üzerinde de her iki akışı tamamladı. AAC: 13 video/69 ses tamponu; WFD LPCM: 21 video/325 ses tamponu. Bu emüle edilmiş grafik ortamında kare sayısı düşüktür; gerçek ekran/hoparlör ve performans kabul testi beklemektedir.

## GTK4 arayüz doğrulaması

- macOS yerel çalışma alanında 33 Rust testi başarılı oldu. Linux x86_64 (GTK4 4.8.3 / GStreamer 1.22) konteynerinde 34 test başarılı oldu; önceki emülatöre özgü eksik komut testi ayrı macOS çalışmasında geçti. Yeni GTK durum makinesi, Unix kontrol mesajları, doğru cihaz adresini onaylama ve gerçek RTP'den RGBA çerçeve elde etme testleri başarılı. GTK/GStreamer özellikleri etkin Linux Clippy kontrolü başarılı.
- Sanal X11 ekranı üzerinde GTK arayüzü normal Linux kullanıcısıyla açıldı. İzole Polkit kuralıyla yalnızca sentetik test alıcısı çalıştırıldı; kullanıcı arayüzünden gelen istek kabul edildi, H.264/AAC görüntü ve ses tamponları oluştu, görüntü GTK Picture içinde gösterildi. Tam ekran görünümü ve durdurma ile tekrar hazır ekrana dönüş doğrulandı. [Ekran görüntüleri](ARAYUZ.md).
- GUI ve ağ alıcısı Linux x86_64 için ayrı derlendi. Gerçek Android tablet ve Pardus tahtası, fiziksel dokunmatik ekran, okul ortamındaki Polkit aracısı, donanım performansı ve uzun ders süresi kabul testi henüz doğrulanmadı.

## Yansı 0.2.0-1 (amd64)

- 33 Rust çalışma alanı testi başarılı. `cargo fmt --all -- --check` başarılı.
- GTK4 uygulaması Linux amd64 üzerinde derlendi. Açık renkli İnci arayüzü ile bağlantı isteği ekranı gerçek GTK demo çalıştırmasından kaydedildi.
- Resmî Pardus 25.2 amd64 konteynerinde imzalı depolarla paket kurulumu ve son paketin yeniden kurulumu tamamlandı. Minimal görüntüde eksik CA ve Perl bileşenleri tamamlandı; Perl nihai paket bağımlılığına eklendi.
- Kurulu uygulama normal kullanıcıyla Xvfb altında başarıyla çalıştırıldı. `rtpjitterbuffer`, `rtpmp2tdepay`, `tsdemux`, `h264parse`, `avdec_h264`, `avdec_aac` ve `autoaudiosink` eklentileri bulundu. Masaüstü girdisi ve `dpkg -V yansi` kontrolü başarılı.
- Pardus test ortamında `apt remove yansi` ile ikili dosyaların, simgenin, masaüstü girdisinin ve Polkit eyleminin kaldırıldığı doğrulandı.
- Debian 13 minimal konteynerinde kurulum ve kaldırma başarılı. Debian görüntüsünün doküman hariç tutma ayarı bazı sıkıştırılmış kılavuzları kurulumdan hariç tuttu; Pardus paket bütünlüğü doğrulandı.
- Gerçek Android tablet, akıllı tahta Wi-Fi adaptörü ve fiziksel görüntü/ses çıkışıyla saha testi bekliyor.

## Yansı 0.3.0 — otomatik Wi-Fi hazırlığı

- GTK ekranı varsayılan **Otomatik** kart seçimi ve **Yansıtmayı başlat** düğmesiyle Linux amd64 ortamında çalıştırıldı; demo bağlantı isteği görüldü.
- Rust çalışma alanında 33 test ve Linux alıcı ikilisinde 5 test başarılı. Yeni testler aynı fiziksel radyodaki aktif P2P grubunun reddedilmesini, farklı radyoların bağımsız değerlendirilmesini ve aktif IP adresinin korunduğunu doğrular.
- Debian 13 amd64 ortamında 0.3.0-1 paketi kuruldu. Fiziksel Wi-Fi olmayan sistemde otomatik alıcı anlaşılır hata döndürdü; terminal komutları olmadan kullanılacak grafik akışı hazırlandı.
- Gerçek Wi-Fi kartı ile NetworkManager ayırma, ağ ad alanına taşıma, geri yükleme ve Android tablet bağlantısı tahtada saha testi gerektirir.
- Resmî Pardus 25.2 amd64 ortamında Yansı 0.3.0-1 paketi imzalı depolar kullanılarak kuruldu ve `dpkg -V yansi` başarılı oldu. Otomatik seçim Wi-Fi olmayan ortamda anlaşılır hata verdi, gerekli GStreamer eklentileri bulundu ve paket başarıyla kaldırıldı.

## Yansı 0.3.0-2 — MIT açık kaynak paket revizyonu

- MIT lisansı, üçüncü taraf Rust lisansları, kaynak deposu bağlantısı ve AppStream mağaza verisi pakete eklendi; uygulamanın 0.3.0 ikilileri kullanıldı.
- `desktop-file-validate` ve `appstreamcli validate --no-net` başarılı. AppStream mevcut büyük harfli `org.yansi.Cast` kimliği için yalnızca biçim önerisi bildirdi.
- Resmî Pardus 25.2 amd64 ortamına 0.3.0-2 paketi imzalı depolarla kuruldu. `dpkg -V`, MIT lisansı ve AppStream dosyaları, komut sürümü ve uygulama yardım çıktısı doğrulandı. Kaldırma testi başarılı.
- Dosya bütünlüğü SHA-256 kontrol toplamıyla doğrulandı. GitHub Releases ön sürümünde aynı `.deb` ve kontrol toplamı yayımlanır.

## Yansı 0.3.0-3 — Pardus 23 ve 25

Pardus Paket Kurucu 0.7.1 ile aynı bağımlılık kontrolü (`apt.debfile.DebPackage.check()`) temiz amd64 konteynerlerinde çalıştırıldı. Grafik pencere etkileşimi bu testin kapsamında değildir.

| Ortam | 0.3.0-2 | 0.3.0-3 ile seçilen paket |
| --- | --- | --- |
| Pardus 23.5 | `libglib2.0-0t64 (>= 2.74)` hatası | `libglib2.0-0` (2.74.6) |
| Pardus 25.2 | Başarılı | `libglib2.0-0t64` (2.84.4) |

Testi tekrarlamak için GLib kurulu olmayan temiz bir Pardus 23 veya 25 amd64 test ortamında paket listelerini güncelleyin ve `python3-apt` kurun. Proje dizininde şu komutu çalıştırın.

```sh
python3 packaging/check-deb.py dist/yansi_0.3.0-3_amd64.deb
```

Ayrı Pardus 23.5 ve 25.2 amd64 konteynerlerinde aynı dosyayla kurulum (`apt-get install --no-install-recommends`), `apt-get check`, `dpkg -V yansi`, arayüz ve oynatıcı için `ldd -r`, `yansi --help`, `yansi-doctor --version` ve kaldırma başarılı oldu. GStreamer eklentileri `rtpjitterbuffer`, `rtpmp2tdepay`, `tsdemux`, `h264parse`, `avdec_h264`, `avdec_aac` ve `autoaudiosink` iki ortamda da bulundu.

## Yansı 0.3.1-1 — Android tablet yönergeleri

- Linux ARM64 üzerinde varsayılan 36 Rust testi geçti. Emüle edilen amd64 ortamında eksik komut testi `Missing` yerine `Nonzero` gördü. Bu ortamda diğer 35 test geçti.
- GTK demo arayüzünde ana ekran ve örnek bağlantı isteği Xvfb ile görüntülendi. İki önizleme bu çalıştırmadan alındı.
- Pardus 23.5 ve 25.2 amd64 konteynerlerinde 0.3.0-3 üzerinden yükseltme, paket bütünlüğü, dinamik bağlantılar, kaldırma ve yeniden kurulum doğrulandı. Fiziksel Miracast bağlantısı test edilmedi.

## Yansı 0.3.2-1 — Otomatik güncellemeler

- Sürüm ve revizyon sıralaması, taslakların ve uyumsuz mimarilerin elenmesi, hatalı SHA-256 alanı ve eski paketlerin reddi için birim testleri eklendi. Emüle amd64 ortamında 37 test geçti. Önceki emülatör sorunu nedeniyle eksik komut testi bu koşuda dışarıda bırakıldı.
- Canlı GitHub testinde 0.3.1-1 dosyası indirildi, özeti ve Debian üstverisi denetlendi. Dosya değiştirildikten sonra yeniden doğrulama başarısız oldu. Bu test ağ gerektirdiği için ayrı çalıştırılır.
- Pardus 23.5 ve 25.2 amd64 konteynerlerinde 0.3.1-1 üzerinden yükseltme, paket bütünlüğü, komut satırı sürümü ve yardım çıktıları kontrol edildi. Xvfb üzerinde GTK güncelleme düğmesi denendi. Gerçek tahtada yönetici onayı ve kablosuz yayın testi beklemektedir.

```sh
cargo test --locked -p pardus-cast-ui live_download -- --ignored --nocapture
```

## Yansı 0.3.3-1 — Uyumluluk ve onarım

- Linux amd64 emülasyonunda 43 varsayılan test geçti. GTK özellikleriyle Clippy ve biçim denetimi başarılı. Boş ama engelli kart, meşgul kart, fiziksel engel, yazılım engeli, yönetici reddi, bilinmeyen durum ve izinli paket listesi sınandı.
- Pardus 23.5 ve 25.2 amd64 konteynerlerinde 0.3.2-1 üzerinden yükseltme ve paket bütünlüğü doğrulandı. Üç isteğe bağlı paketin eksikliği saptandı. Onarımın APT komutu konteynerlerde doğrudan çalıştırıldı. Yeniden taramada üç uyarı da kalktı.
- Pardus 23.5 sanal ekranında Uyumluluk penceresi ve önerilen paket listesi görüntülendi. Fiziksel Wi-Fi donanımı, yönetici onay penceresi ve gerçek ağ hizmeti üzerinde onarım doğrulanmadı.

## Yansı 0.3.4 — Çökme sonrası Wi-Fi kurtarma

- Linux amd64 emülasyonunda 46 varsayılan test, Clippy ve biçim denetimi geçti. GTK özellikleri bu koşuda derlenmedi.
- Ubuntu 24.04 ARM64 sanal makinesinde `mac80211_hwsim` sanal Wi-Fi kartı kullanıldı. Hazır durumdaki alıcı SIGKILL ile kapatıldı. 0.3.3 yeniden açıldığında kartı bulamadı. Yeni kod kartı geri alıp yeniden hazır duruma geçti.
- NetworkManager tarafından yönetilen ve yönetilmeyen kart, SIGTERM’e yanıt vermeyen süreç, 0.3.3’ten kalan ad alanı, çıkarılmış kart kaydı ve art arda dört çökme sınandı. Son normal kapanıştan sonra kalıntı görülmedi ve yönetim durumu geri geldi.
- Tablet bağlıyken çökme ve gerçek Wi-Fi sürücüsü sınanmadı.

## Yansı 0.3.4-1 — Paket ve çevrimdışı kurucu

- Debian 12 amd64 emülasyonunda GTK ve GStreamer özellikleriyle Clippy ve 47 test geçti. Ağ gerektiren canlı indirme testi çalıştırılmadı.
- Pardus 23.5, Pardus 25.2, Debian 12 ve Debian 13 amd64 konteynerlerinde 0.3.3-1 üzerinden yükseltme, `apt-get check`, dinamik bağlantılar, dağıtım tanıma ve kaldırma doğrulandı.
- Ağ bağlantısı kapalı dört temiz konteynerde `packaging/offline/test.sh` başarılı oldu. Kesik dosyanın reddi, temiz kurulum, yeniden çalıştırma, paket bütünlüğü ve medya eklentileri sınandı.
- Debian imajları `/usr/share/doc` dosyalarını atladığı için ilk koşuda `dpkg -V` başarısız oldu. Test artık bu imaj ayarını kaldırarak paketin tamamını denetler.
- Fiziksel tahta, yönetici onay penceresi ve Miracast yayını sınanmadı.

## Yansı 0.3.5-1 — Geçici Wi-Fi kesintisi

- Debian 12 amd64 ortamında varsayılan yapılandırmada 48 test geçti. GTK ve GStreamer etkinleştirildiğinde sürüm derlemesinde 49 test geçti. Biçim denetimi ve Clippy de başarılı oldu.
- Yerel kontrol soketinde önceki onay, tablet kabulü, farklı kart adı ve durdurma komutu Wi-Fi kesintisine izin vermedi. Yalnızca sorulan kart için gelen ayrı onay kabul edildi.
- Alıcının test kopyasında sysfs ve çalışma dizini geçici klasörlere yönlendirildi. Ağ araçları benzetildi. İptalde ve beklerken profil değiştiğinde kesinti olmadı. Boş kartta onay istenmedi. Onaydan sonra ağ ad alanı oluşturma hatası verildiğinde aynı profil ve kart yeniden etkinleştirildi.
- Yarım kalmış oturum kaydıyla başlatılan alıcı önceki profili geri çağırdı. Grafik arayüzden onay verilmediği için bağlantıyı tekrar kesmedi.
- Saha denemesinde önce **Vazgeç** ile ağın korunduğunu doğrulayın. Sonra **Wi-Fi’ı kes** ile yayını açın. Tahtadan ve tabletten ayrı ayrı durdurmayı deneyin. Her iki denemede de tahta ağ menüsünden önceki ağa geri döndüğünü kontrol edin. Gerçek kart, okul ağı ve tablet üzerinde bu adımlar henüz sınanmadı.
- Ağ erişimi kapalı Pardus 23.5, Pardus 25.2, Debian 12 ve Debian 13 amd64 konteynerlerinde çevrimdışı kurulum ve yinelenen kurulum geçti. Eksik dosya reddi, depo ayarları, paket bütünlüğü ve medya eklentileri kontrol edildi.

## Yansı 0.4.0 — Tek kartta eşzamanlı bağlantı

- Sürücü çıktısı testlerinde rol sınırları, ortak kotalar, toplam arayüz sayısı, P2P keşif arayüzü, tek ve çift kanal denetlendi. Farklı kartların veya farklı kombinasyonların yetenekleri birleştirilmedi.
- Linux alıcısının test kopyasında sysfs ve çalışma dizini yalıtıldı. Unix soketinden wpa_supplicant olayları benzetildi. Durdurma, zorla kapatma ve yeniden başlatma, eşleşme, 2412 MHz kanal seçimi ve grup oluşturma sınandı. Ağ ad alanı oluşturma hatası sonrasında grup kaldırıldı, cihaz adı ve duyuru geri alındı, kesinti için ayrı onay istendi. Onay reddedilince Wi-Fi bağlantısını kesen komut çalıştırılmadı.
- Ayrı bir Linux ağ deneyinde sanal Ethernet çifti Wi-Fi Direct grubunu temsil etti. IPVLAN L2 uç noktası ayrı ağ ad alanında adres aldı. dnsmasq üzerinden DHCP teklifi ve onayı ile TCP veri aktarımı doğrulandı. Benzetilen okul ağında varsayılan rota korunurken 12 TCP bağlantı denemesi de başarılı oldu. Bu deney fiziksel kablosuz kartın radyo performansını ölçmez.
- Saha kontrolü için tek kartla okul ağına bağlıyken Yansıtmayı başlat seçeneğini kullanın. “Wi-Fi ve yansıtma birlikte” durumunda Android tabletten bağlanın. Yayın sırasında tahtada önbellekte olmayan bir sayfayı açın. Yayını durdurun ve aynı ağ profilinin korunduğunu kontrol edin. Geçici kesinti sorulursa önce Vazgeç ile bağlantının kesilmediğini doğrulayın. Fiziksel kart ve tabletle bu adımlar henüz sınanmadı.
- Debian 12 amd64 ortamında varsayılan 52 test ve GTK/GStreamer etkin sürüm derlemesinde 53 test geçti. Biçim denetimi ile Clippy başarılı oldu.
- Ağ erişimi kapalı Pardus 23.5, Pardus 25.2, Debian 12 ve Debian 13 amd64 konteynerlerinde eksik arşivin reddi, temiz kurulum, tekrar kurulum, paket bütünlüğü ve GStreamer eklenti testleri geçti.
