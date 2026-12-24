# Android tablet → Pardus Miracast bağlantı prototipi

Bu kılavuz ağ bağlantısının tek başına denenmesini anlatır. Gerçek görüntü/ses oynatımı için [medya kılavuzuna](MEDYA.md) geçin.

## 1. Hazırlık

Önce teşhis aracını tahtada çalıştırın. `iw list` aynı Wi-Fi kartında P2P-client ve P2P-GO modlarını bildirmeli. Eşzamanlı bağlantı sistemdeki wpa_supplicant hizmetini kullanır. Kartın tamamının ayrıldığı yöntemde Yansı kendi wpa_supplicant sürecini açar ve radyoyu ayrı ağ ad alanına taşır.

Tahtanın internet bağlantısı için mevcut Ethernet veya başka fiziksel Wi-Fi kartını kullanın. Deneme için kullanılmayan Wi-Fi adaptörünün adını belirleyin:

```bash
uname -m
iw dev
nmcli device status
```

Pardus'ta yetkili hesapla gerekli çalışma zamanı araçlarını yükleyin:

```bash
sudo apt install iw iproute2 network-manager wpasupplicant dnsmasq-base udhcpc
```

Aracın x86_64 Linux ikili dosyası Rust kurulmadan çalışabilir. ARM64 hedefi için ayrı derleme gereklidir.

## 2. Otomatik kart hazırlığı

Yansı boş karta öncelik verir. Tek kart ağa bağlıysa önce internet bağlantısını koruyarak yansıtmayı dener. **Wi-Fi ve yansıtma birlikte** yazısını gördüğünüzde tabletten tahtayı seçin. Eşzamanlı bağlantı kurulamazsa **Wi-Fi’ı kes** seçeneğiyle yalnızca bu oturum için izin verebilirsiniz. **Vazgeç** seçeneği veya 60 saniye yanıtsız bırakmak bağlantıyı korur. Kesinti sırasında internet erişimi durabilir. Yansı oturum bittiğinde veya başlatma başarısız olduğunda aynı kayıtlı ağa yeniden bağlanmayı dener. Ağ erişilemiyorsa ya da parola istenirse tahtanın ağ menüsünü kullanın.

Kesinti onayı yalnızca grafik arayüzden verilir. Komut satırından çalıştırılan alıcı boş kart veya eşzamanlı bağlantı kullanabilir. Etkin ağı kesme izni vermez. NetworkManager tarafından yönetilen istemci bağlantısı, fiziksel kart ve profil kimliği onaydan sonra yeniden denetlenir. Erişim noktaları ve etkin P2P grupları kullanılmaz. Geçici kurtarma kaydında ağ profilinin UUID değeri saklanır. Parola saklanmaz. Başka bir bağlantı kurulmuşsa Yansı onu kesmez. Sürücü ağ ad alanına taşınmayı reddederse gerekçesi gösterilir.

### Tek kartla eşzamanlı kullanım

Yansı, aynı fiziksel kartın tek bir `iw` kombinasyonu içinde istemci (managed), P2P grup sahibi (P2P-GO) ve varsa P2P keşif arayüzünü çalıştırabildiğini denetler. Tek kanallı kartlarda okul ağının frekansı eşleşmede zorunlu tutulur. Sürücü ve tablet bu kanalda grup kurabilmelidir. Uyumluluk raporu bir olasılık gösterir. Gerçek eşleşmeyi garanti etmez.

Alıcı, /run/wpa_supplicant altında P2P veya istasyon kontrol soketini kullanır. Ayrı grup desteği, boş Wi-Fi Display duyurusu ve aynı ağ profili doğrulanmalıdır. Tahta grup sahibi olur. Yalnızca onaylanan cihazın eşleşmesiyle oluşan ayrı P2P grubuna IPVLAN L2 arayüzü eklenir. Sanal arayüz, DHCP ve medya soketleri Yansı ağ ad alanında çalışır. Okul ağı profili, DNS ve varsayılan rota değiştirilmez. Tek radyoda veri hızında düşüş veya gecikme olabilir.

Oturum sonunda Yansı kendi grubunu kaldırır ve geçici duyuru ayarlarını geri alır. Sistem hizmeti sonlandırılmaz. Beklenmedik kapanışta alıcıyı yeniden başlatın. Kurtarma kaydı aynı hizmeti, cihaz adını ve duyuruyu doğrular. Grup silmek için kart ve arayüz numarası da eşleşmelidir.

## 3. Alıcıyı başlatın

Yansı kurulum paketi yüklüyse:

```bash
sudo /usr/lib/yansi/yansi-receiver --interface auto --name Yansi-Tahta-5A
```

Alıcı hazır satırı çıktığında Android tabletin kablosuz ekran menüsünü açın ve **Yansi-Tahta-5A** adını arayın. Bağlantıyı seçtikten sonra terminalde gelen isteği `e` yazarak onaylayın. Wi-Fi Direct cihaz adresi kesin olarak biliniyorsa alternatif olarak `--peer AA:BB:CC:DD:EE:FF` ile sadece o cihazın PBC isteklerine izin verilebilir. Bu adres tabletin normal Wi-Fi adresinden farklı olabilir.

Başarı göstergeleri sırayla:

- Alıcı hazır
- P2P eşleşmesi başlatıldı
- Wi-Fi Direct grubu kuruldu
- IP bağlantısı hazır
- RTSP TCP bağlantısı kuruldu
- Miracast PLAY kabul edildi
- İlk MPEG-TS/RTP paketi alındı

Her satırın görülmesi ayrı bir aşamayı doğrular. İlk medya paketi ulaştığında bağlantı prototipi başarıyla çalışmıştır. Tablet modeline ve sürücüsüne göre bu aşamalardan biri başarısız olabilir. Terminalde çıkan hatayı ve son başarılı aşamayı kaydedin.

## 4. Kapatma ve geri alma

Ctrl+C ile kapatın veya tabletin bağlantısını kesin. Uygulama kendi P2P grubunu, yardımcı süreçlerini, geçici çalışma dizinini ve oluşturduğu ağ ad alanını temizler. Otomatik hazırlanan deneme kartı normal kapanışta geri yüklenir. Eski sürümde elle ayırdığınız bir kartı tekrar NetworkManager yönetimine vermek gerekirse, normal kapanıştan sonra:

```bash
sudo nmcli device set wlan1 managed yes
```

Kart sürücüsü tarafından yeniden adlandırılırsa `iw dev` ile güncel adını bulun. Alıcı zorla sonlandırılırsa (SIGKILL veya çökme) yardımcı süreçleri de kapanır, ancak kart ayrı ağ ad alanında kalabilir. Yansı’yı yeniden başlatın: alıcı açılırken yalnızca kendisine ait `pardus-cast-PID` ad alanlarını ve geçici dizinleri temizler, kartın `/run/yansi-adapter-phyN` dosyasında saklanan önceki yönetim ve bağlantı ayarını geri yükler. Bilgisayarı yeniden başlatmak da kartı geri getirir. Yansı yeniden açılana kadar kart sistemde görünmez.

Temizlik başarısız olursa hata terminale yazılır. `sudo ip netns list` ve `sudo ip netns pids pardus-cast-PID` ile **tam olarak denemeye ait** ad ve süreçleri belirleyin, bunları kapatın ve `sudo ip netns delete pardus-cast-PID` ile ad alanını kaldırın. `PID` örnek yer tutucudur; başka bir ad alanını silmeyin. Wi-Fi kartının geri döndüğünü `iw dev` ile doğrulayın.

## Protokol ve destek sınırları

- Wi-Fi Direct WFD birincil alıcı, PBC eşleşmesi ve tek grup; PIN, kalıcı grup davetleri ve MICE/Google Cast bu aşamada kapsam dışıdır.
- GO ve istemci rolleri için yerel DHCP; IP adresleri ve DHCP dosyaları ayrı ağ ad alanında tutulur. GO rolünde 192.168.173.0/24 kullanılır. Normal ağa köprü veya internet yönlendirmesi açılmaz.
- WFD 1.0 RTSP ve UDP MPEG-TS/RTP; H.264 640×480/720p30 adayları, LPCM/AAC yetenek görüşmesi. HDCP, RTCP ve düşen bağlantının otomatik yeniden kurulması sonraki aşamaya bırakılmıştır. GStreamer görüntü/ses çözme ayrı medya oynatıcısıyla kullanılabilir.
- Çalıştırılabilir dosya yönetici yetkisi ister; bu geliştirme prototipinde ekran arayüzü yoktur. Paketleme aşamasında yetki ayrımı yapılacak.
- Gerçek Android tablet ve gerçek Pardus Wi-Fi kartı henüz test edilmedi.

Kaynaklar: [wpa_supplicant kontrol arayüzü](https://w1.fi/wpa_supplicant/devel/ctrl_iface_page.html), [Linux Wireless P2P](https://wireless.docs.kernel.org/en/latest/en/developers/p2p/howto.html), [WFD RTSP teknik şartnamesi](https://raw.githubusercontent.com/wiki/albfan/miraclecast/files/Wi-Fi_Display_Technical_Specification_v2.1_0.pdf), [Debian udhcpc](https://manpages.debian.org/trixie/udhcpc/udhcpc.8.en.html), [dnsmasq-base](https://packages.debian.org/trixie/dnsmasq-base).
