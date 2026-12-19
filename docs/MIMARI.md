# İlk aşamanın mimarisi

`pardus-cast-core` işletim sisteminden bağımsız rapor türlerini ve ön koşul değerlendirmesini içerir. `pardus-cast-doctor` bunları Linux'tan toplanan kanıtlarla doldurur. Bu aşamanın tek çalıştırılabilir dosyası teşhis aracıdır.

`Host` sınırı dosya, ortam değişkeni, sembolik bağ ve komut erişimini soyutlar. Testler gerçek sisteme erişmeden Linux durumlarını taklit edebilir. `Runner` komut başına süreyi, bellekte tutulan çıktı miktarını, standart girdi/çıktıyı ve hata durumlarını yönetir. stdout/stderr eşzamanlı boşaltılır; bir akışın dolmasıyla diğerinin kilitlenmesi önlenir. Okuyucuların süreç alt yardımcıları nedeniyle kapanmaması halinde ana işleyiş süre sınırı sonunda geri döner.

Linux olmayan işletim sistemlerinde Linux kontrolleri çalıştırılmaz. Platform seçimi dışarıdan CLI parametresiyle değiştirilemez; Linux taklidi yalnızca birim testlerinde mümkündür.

Gerekli kontroller planlanan mevcut NetworkManager/wpa_supplicant yolunun ön koşullarıdır. Bu servislerin bulunmaması farklı bir Linux mimarisinin imkansız olduğu anlamına gelmez. Alternatif ağ yönetimi seçilirse değerlendirme politikası yeniden ele alınacaktır.

Protokol görüşmesi, medya alımı, GTK, Tokio ve D-Bus yazma yetkileri bu aşamada eklenmedi. Böylece teşhis aracı grafik geliştirme kütüphanelerine bağlı olmadan derlenebilir. Sonraki ağ prototipi `network` bileşeninde başlayacak; teşhis raporu bir oturum başlatma yetkisi veya donanım garantisi olarak kullanılmayacak.

## Bağlantı prototipi güncellemesi

`pardus-cast-receiver` ve `pardus-cast-miracast` ikinci aşamada eklendi. Önceki teşhis aracı ayrı kalmıştır. Alıcı, NetworkManager’dan ayrılan tek bir Wi-Fi radyosunu özel ağ ad alanında yönetir. wpa_supplicant Unix kontrol soketi P2P keşfi/eşleşme olaylarını, DHCP bileşeni yerel adreslemeyi, Rust RTSP kütüphanesi oturumu yönetir. UDP medya paketleri teşhis için sayılır. [Alıcı kılavuzu](ALICI.md).

## GStreamer medya oynatıcı güncellemesi

Medya aşamasında `pardus-cast-media` kütüphanesi ve `gst-runtime` özelliğiyle yerel GStreamer oynatıcı eklendi. Ağ alıcısı geçerli RTP datagramlarını kullanıcı oturumundaki Unix soketine iletir. Rust GStreamer pipeline tek zaman alanında H.264 video, AAC ve WFD LPCM ses dallarını dinamik kurar. Oynatıcı root gerektirmez. [Medya kılavuzu](MEDYA.md).

## GTK arayüz güncellemesi

`pardus-cast-ui` normal kullanıcı altında yerel medya pipeline ve GTK4 pencereyi yönetir. Ağ alıcısı grafik yetkilendirmeyle açılır; tipli kontrol mesajları ve medya ayrı Unix soketlerinden geçer. GStreamer RGBA kareleri tek karelik posta kutusundan GDK MemoryTexture olarak sunulur. [Arayüz kılavuzu](ARAYUZ.md).
