# Tahtada uyumluluk teşhisi

## Grafik arayüzden onarım

**Uyumluluk** düğmesi yerel denetimi başlatır. **Otomatik onar** düğmesi yalnızca uygulanabilir bir işlem varsa gösterilir. Bu özellik Pardus 23/25 ve Debian 12/13 amd64 içindir.

- Eksikliği doğrulanan ağ, medya ve teşhis paketlerini sabit bir listeden seçer. APT üzerinden kurulum için yönetici onayı ve depolara erişim gerekebilir. APT’ye paket kaldırma izni verilmez. Yetkilendirme araçları eksikse önce sistem yöneticisi bunları tamamlamalıdır.
- NetworkManager hizmeti durmuşsa başlatmayı dener. Çalışan hizmeti yeniden başlatmaz.
- Wi-Fi Direct kartında yazılım engeli görülür ve NetworkManager kablosuz ayarın kapalı olduğunu doğrularsa sistem Wi-Fi ayarını açmayı dener. Kayıtlı ağlara otomatik bağlantı kurulabilir.
- Fiziksel engel, eksik donanım, meşgul kart veya belirsiz sonuçlar için kullanıcıya öneri gösterir. Ağ profili silmez ve sürücü yüklemez.

İşlemlerden sonra Yansı yeniden tarar. Birden fazla sorun varsa ilk onarım başka bir sorunu görünür hale getirebilir. Ses ve görüntüyü gerçek tabletle sınamak gerekir.

## Salt okunur komut satırı

Yansı kurulum paketini yükledikten sonra tahtanın normal masaüstü oturumunda çalıştırın:

```bash
yansi-doctor
yansi-doctor --json --output tahta-raporu.json
```

Dosyayı yeni bir adla kaydedin; mevcut rapor korunur. Unix üzerinde dışa aktarılan rapor başlangıçta yalnızca sahibinin okuyup yazabileceği `0600` izinleriyle oluşturulur. Terminal yönlendirmesi (`>`) kullanılırsa dosya izinleri ve üzerine yazma davranışı kabuğa aittir.

Her komut için varsayılan zaman sınırı 3 saniyedir. Yavaş tahtada `--timeout-ms 10000` kullanılabilir. Bu sınır raporun toplam süresine değil, her komuta ayrı uygulanır. İlk GStreamer incelemesi eklenti taraması nedeniyle daha yavaş olabilir.

## Yapılan kontroller

| Kontrol | Salt okunur kaynak | Kararın sınırı |
|---|---|---|
| İşletim sistemi | `/etc/os-release`, gerekirse `/usr/lib/os-release` | `ID=pardus` için 23 ve 25, `ID=debian` için 12 ve 13 ana sürümleri tanınır. Diğer kimlikler ayrıca incelenir |
| Paketler | `dpkg-query` | Kurulu paket durumu dosya bütünlüğünü garanti etmez |
| Boş kart | `nmcli`, sysfs, `iw` | Uygun ve engellenmemiş fiziksel kart ile arayüz eşleştirilir. Son kontrolü alıcı yapar |
| Çekirdek | `/proc/sys/kernel/osrelease` | Sürücü kararlılığını göstermez |
| Wi-Fi Direct | `iw list` | Aynı radyoda `P2P-client` ve `P2P-GO` aranır; adaptörler arasında özellik birleştirilmez |
| Sürücü/donanım kimliği | `/sys/class/ieee80211/<phy>/device/` | Okunabildiği kadar raporlanır; firmware sürümü ve anten durumu bu ilk sürümde ölçülmez |
| Arayüz kombinasyonları | `iw list` | Sadece kombinasyon bilgisinin bulunduğu belirtilir; internetle eşzamanlı çalışma kararı verilmez |
| Kablosuz engelleme | `rfkill --noheadings --raw --output TYPE,DEVICE,SOFT,HARD` | P2P destekli radyonun adıyla eşleştirilir; ad eşleşmezse belirsiz kalır |
| Ağ yöneticisi | `nmcli --terse --fields RUNNING general` | Servisin erişilebilirliği; gerçek arayüz sahipliği testi değildir |
| P2P/WFD API | `busctl ... get-property` | `Capabilities` içindeki `p2p`, `WFDIEs` özelliğinin okunabilirliği |
| GStreamer | `gst-inspect-1.0` | RTP/TS/H.264 ayrıştırıcıları, video çıkışı ve bilinen H.264 çözücü adayları |
| Masaüstü | `XDG_SESSION_TYPE` | Oturumun bildirdiği X11/Wayland; pencere açılmaz |
| Ses | `pactl info`, `gst-inspect-1.0 autoaudiosink` | Ses API'si/eklenti erişimi; hoparlör, codec ve senkronizasyon testi yapılmaz |
| GPU | `lspci -nn` | Yalnızca PCI grafik aygıtı sayısı; donanımsal hızlandırma testi değildir |

Başarısız veya eksik `iw`, izin hatası, boş/tanınmayan çıktı "destek yok" diye yorumlanmaz. Okunabilir mod listeleri P2P modlarını içermiyorsa engel bildirilir. `WFDIEs` boş dizi olarak dönebilir; bu API'nin var olduğunu gösterir, etkin Miracast duyurusu yapıldığını göstermez.

Kontrol edilen H.264 çözücüler: `avdec_h264`, `openh264dec`, `vah264dec`, `vaapih264dec`, `v4l2slh264dec`, `nvh264dec`. Liste tüm olası çözücüleri kapsamaz. Hiçbiri bulunamadığında belirsiz sonuç verilir. Bulunan bir donanımsal çözücü eklentisi, donanımın gerçekten kullanılabildiği anlamına gelmez.

## Eksik araçlar

Gerekli yardımcı komutlar: `iw`, `rfkill`, `nmcli`, `busctl`, `gst-inspect-1.0`. Bilgilendirici kontroller için `pactl` ve `lspci` kullanılır. Hiçbiri otomatik kurulmaz.

Sistemin depolarında komutlarla ilgili paketleri incelemek için:

```bash
apt-cache policy iw rfkill network-manager systemd gstreamer1.0-tools pciutils pulseaudio-utils
apt-cache policy gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav
```

Eksik bileşenleri rapora göre yetkili hesapla kurun. NetworkManager veya wpa_supplicant'ı sırf teşhis için değiştirip yeniden başlatmayın; okulun mevcut ağ düzeni korunmalı. Normal kullanıcıyla okunamayan bir kontrolü çözmek için tüm aracı root olarak çalıştırmak gerekmez; ilgili erişim/paket durumu ayrı incelenebilir.

## Yan etkiler ve veri sınırı

Araç Wi-Fi taraması başlatmaz, bağlantı kurmaz, WFD duyurusu yazmaz, servis başlatıp durdurmaz ve güvenlik duvarına dokunmaz. D-Bus sorgularında servis otomatik başlatma kapalıdır. Harici komutlar kabuk üzerinden çalıştırılmaz; komut başına çıktı belleği sınırlanır ve süre aşımı olan süreç durdurulur.

GStreamer'ın standart inceleme komutu kendi kullanıcı eklenti önbelleğini oluşturabilir/güncelleyebilir. `--output` seçeneği belirtilirse rapor dosyası yazılır. Bunların dışında uygulama kalıcı yapılandırma yazmaz. Çalıştırılan sistem araçlarının kendi günlükleme davranışları işletim sistemine aittir.

SSID, MAC/IP adresi, bağlantı profili, kullanıcı/makine adı ve komutların ham hata çıktıları rapora eklenmez. Donanım/sürücü kimlikleri ile sürüm bilgileri paylaşılmadan önce gözden geçirilmelidir. Rapor internete gönderilmez.

## JSON sözleşmesi

`schema_version=1`; üst düzey alanlar `tool_version`, `platform`, `architecture`, `assessment`, `checks`, `limitations`.

- `assessment`: `blocked`, `incomplete` veya `needs_device_test`.
- Her kontrolde sabit bir `id`, Türkçe `title`, `required`, `status`, `detail`, `next_step` bulunur.
- `status`: `pass`, `fail`, `unknown`, `warning`.
- Gerekli kontrollerden biri `fail` ise `blocked`; aksi halde biri `unknown`/`warning` ise `incomplete`; tümü `pass` ise `needs_device_test`.
- Bilgilendirici kontroller sonucu engellemez. Hiç gerekli kontrol olmaması başarı sayılmaz.

Sonraki aşamaya geçmek için raporla birlikte Android tabletin tam modeli, yazılım sürümü ve kablosuz projeksiyon menü adı kaydedilmeli. Tabletin listesinde görünen Miracast alıcısını başlatmak için [arayüz kılavuzunu](ARAYUZ.md) kullanın.

## Teknik kaynaklar

- [wpa_supplicant D-Bus API](https://w1.fi/wpa_supplicant/devel/dbus.html): P2P arayüzleri, Capabilities ve WFDIEs.
- [NetworkManager rfkill açıklaması](https://networkmanager.dev/docs/rfkill/): donanım/yazılım engelleri.
- [rfkill kılavuzu](https://man.archlinux.org/man/rfkill.8.en): sütunlu salt okunur durum sorgusu.

## Bağlı Wi-Fi kartı

Denetim ve otomatik onarım etkin ağı kesmez. Bağlı bir kart bilgi olarak gösterilir. Yansıtmayı başlatınca alıcı kartı ve profili yeniden denetler. Yansı boş karta öncelik verir. Tek kart ağa bağlıysa önce internet bağlantısını koruyarak yansıtmayı dener. **Wi-Fi ve yansıtma birlikte** yazısını gördüğünüzde tabletten tahtayı seçin. Eşzamanlı bağlantı kurulamazsa **Wi-Fi’ı kes** seçeneğiyle yalnızca bu oturum için izin verebilirsiniz. **Vazgeç** seçeneği veya 60 saniye yanıtsız bırakmak bağlantıyı korur. Kesinti sırasında internet erişimi durabilir. Yansı oturum bittiğinde veya başlatma başarısız olduğunda aynı kayıtlı ağa yeniden bağlanmayı dener. Ağ erişilemiyorsa ya da parola istenirse tahtanın ağ menüsünü kullanın.
