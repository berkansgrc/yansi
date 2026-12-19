# Wi-Fi Direct alıcı prototipi

`pardus-cast-receiver` Rust ile WFD alıcı duyurusu, PBC eşleşmesi, grup ve IPv4 yapılandırması yapar. Alıcı tek bir radyo ve oturum kullanır. Deneme kartı NetworkManager'dan ayrıldıktan sonra ayrı Linux ağ ad alanına alınır. wpa_supplicant kontrol soketi üzerinden yönetilir; GO rolünde dnsmasq, istemci rolünde udhcpc kullanılır.

IP bağlantısı ardından `pardus-cast-miracast` ile RTSP görüşmesi yapılır. Gerçek cihaz kabul testi: [alıcı kılavuzu](../../docs/ALICI.md).
