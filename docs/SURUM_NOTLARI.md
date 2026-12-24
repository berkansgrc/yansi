# Yansı 0.4.0 — Tek kartta Wi-Fi ve ekran yansıtma

Pardus 23, Pardus 25, Debian 12 ve Debian 13 için aynı amd64 kurucuyu kullanabilirsiniz.

- **[Çevrimdışı kurucu (.run)](https://github.com/berkansgrc/yansi/releases/download/v0.4.0/Yansi-0.4.0-1-Pardus-Debian-amd64.run)** · [SHA-256](https://github.com/berkansgrc/yansi/releases/download/v0.4.0/Yansi-0.4.0-1-Pardus-Debian-amd64.run.sha256)
- **[İnternet bağlantılı kurulum (.deb)](https://github.com/berkansgrc/yansi/releases/download/v0.4.0/yansi_0.4.0-1_amd64.deb)** · [SHA-256](https://github.com/berkansgrc/yansi/releases/download/v0.4.0/yansi_0.4.0-1_amd64.deb.sha256)

Yansı açıksa kapatın. Çevrimdışı kurucuya çift tıklayıp **Çalıştır** seçeneğini seçin ve yönetici onayı verin. Gerekirse dosyanın izinlerinden program olarak çalıştırmaya izin verin. Her sistem kendi paket dizinini kullanır.

Yansı boş karta öncelik verir. Tek kart ağa bağlıysa önce internet bağlantısını koruyarak yansıtmayı dener. **Wi-Fi ve yansıtma birlikte** yazısını gördüğünüzde tabletten tahtayı seçin. Eşzamanlı bağlantı kurulamazsa **Wi-Fi’ı kes** seçeneğiyle yalnızca bu oturum için izin verebilirsiniz. **Vazgeç** seçeneği veya 60 saniye yanıtsız bırakmak bağlantıyı korur. Kesinti sırasında internet erişimi durabilir. Yansı oturum bittiğinde veya başlatma başarısız olduğunda aynı kayıtlı ağa yeniden bağlanmayı dener. Ağ erişilemiyorsa ya da parola istenirse tahtanın ağ menüsünü kullanın.

Eşzamanlı kullanım için sürücü aynı kartta Wi-Fi istemcisi ve ayrı P2P grup sahibi rollerini desteklemeli. Ayrıca sistemin wpa_supplicant kontrol soketine erişim, IPVLAN desteği ve uyumlu bir radyo kanalı gerekir. Tek radyoda internet hızı düşebilir.

**Uyumluluk** düğmesiyle denetim yapın. Uygulanabilir işlemler varsa **Otomatik onar** düğmesi görünür. Önerilen işlemleri inceleyip onaylayın. Eksik paketlerin sonradan kurulması için sistem depolarına erişim gerekebilir. İnternet yoksa çevrimdışı kurucuyu yeniden çalıştırabilirsiniz.

Alıcı beklenmedik biçimde kapanırsa Yansı’yı yeniden başlatın. Yarım kalan oturum temizlenir ve Wi-Fi kartının önceki ayarı geri yüklenir.

Bu bir ön sürümdür. Gerçek donanımda Wi-Fi Direct bağlantısı ve Miracast yayını saha testi gerektirir.

[Çevrimdışı kurulum](https://github.com/berkansgrc/yansi/blob/main/packaging/offline/README.md) · [Onarım kapsamı](https://github.com/berkansgrc/yansi/blob/main/docs/TESHIS.md)
