# Yansı 0.4.0 çevrimdışı kurulumu

Pardus 23/25 ve Debian 12/13 amd64 için tek dosya yeterlidir. Kurucu Yansı'yı ve bağımlılıklarını yerel bir APT deposundan kurar. Tahtada internet bağlantısı gerekmez. Grafik masaüstü, Bash, APT, temel sistem araçları ve yönetici hesabı gerekir. USB belleği çıkarmadan önce dosyanın tamamının kopyalandığından emin olun.

## Paketin kapsamı

Aynı dosya temiz kurulum ve eski Yansı sürümünden yükseltme için kullanılır. Yansı zaten açıksa önce yayını durdurun ve uygulamayı kapatın. Eski sürümü kaldırmanız gerekmez.

Kurulum paketinin içinde 0.4.0-1 uygulaması, Miracast alıcısı, GStreamer oynatıcı, teşhis aracı, güncelleyici ve bağımlılıklar bulunur. Pardus 23/25 ve Debian 12/13 için ayrı yerel depolar vardır. Kurucu /etc/os-release içindeki dağıtım kimliğini ve ana sürümü denetler. Farklı sistemlerde aynı dosya adı ve SHA-256 özetiyle yer alan paketler tek kopya saklanır. Her sistem yalnızca kendi dizinini ve paketlerini açar.

- **Uyumluluk** düğmesi internetsiz çalışır. Onaylı onarımlar sistem yetkileri gerektirebilir.
- **Otomatik onar** sonradan eksilen paketleri sistemin etkin depolarından ister. İnternet erişimi yoksa bu kurucuyu yeniden çalıştırarak içerdiği eksik paketleri tamamlayabilirsiniz.
- **Güncellemeleri denetle** yeni sürümleri GitHub üzerinden bulur. Bu işlem için internet gerekir. İnternetsiz tahtalarda bir sonraki çevrimdışı sürümü USB bellekle taşıyın.

## Tahtada kurulum

1. `Yansi-0.4.0-1-Pardus-Debian-amd64.run` dosyasını USB bellekten tahtanın masaüstüne kopyalayın. Kopyalama dahil yaklaşık 3 GB boş alan ayırın.
2. Dosyaya çift tıklayıp **Çalıştır** seçeneğini seçin. Metin düzenleyici açılıyorsa dosyaya sağ tıklayın. **Özellikler → İzinler** bölümünde dosyanın program olarak çalışmasına izin verin.
3. Yönetici parolasını girin. Zenity ve pkexec kuruluysa ilerleme penceresi açılır. Diğer masaüstlerinde kurucu işlemleri terminalde gösterir. İşlem sırasında tahtayı kapatmayın.
4. Kurulum tamamlandığında uygulama menüsünden **Yansı**’yı açın ve **Uyumluluk** düğmesine dokunun. Yeni bir yetkilendirme aracısı kurulduysa oturumu kapatıp açmak gerekebilir.

Çift tıklama kurum ayarlarıyla engellenmişse yetkili kişi dosyanın bulunduğu klasörde şu komutu kullanabilir.

```bash
bash ./Yansi-0.4.0-1-Pardus-Debian-amd64.run
```

Kurucu normal Yansı paketini kurar ve bağımlılık gereği bazı sistem paketlerini güncelleyebilir. Kurulu paketleri kaldırmayı veya eski sürüme dönmeyi gerektiren planları otomatik uygulamaz. Sürümleri sabitlenmiş veya farklı depolarla özelleştirilmiş tahtalarda kurulum durabilir. Kablosuz kart sürücüsü, donanıma özgü firmware ve tabletin Miracast desteği bu paketin kapsamı dışındadır.

## Doğrulama

Yalnız güvenilir kaynaktan gelen dosyayı çalıştırın. Ayrı SHA-256 dosyasıyla denetim için iki dosyanın olduğu klasörde `sha256sum -c Yansi-0.4.0-1-Pardus-Debian-amd64.run.sha256` çalıştırın. Dahili SHA-256 kontrolü seçilen arşivdeki kopyalama hatalarını yakalar. Yayıncının kimliğini doğrulamaz.

- `--verify` seçilen sürümün arşivini paket kurmadan denetler.
- `--check` yönetici yetkisiyle yerel bağımlılık çözümünü simüle eder.
- `--install` yönetici yetkisiyle doğrudan kurar.

Kurulumda APT yalnızca geçici dosya deposunu kullanır. Yerel depoya güven tanımı bu işlemle sınırlıdır. Sistemin depo ayarları kalıcı olarak değiştirilmez. Paketler ve geçici listeler çıkışta silinir.

## Üretim ve test

İnternete bağlı derleme makinesinde Docker, Linux amd64 çalıştırma desteği, Bash ve Python 3.11+ gerekir. Önce çevrimiçi Yansı paketini `dist/` altında hazırlayın. Proje kökünden `bash packaging/offline/build.sh` çalıştırın. Ara arşivler, çalıştırılabilir kurucu ve SHA-256 dosyası `dist/` altında oluşur. Mevcut arşivlerle yalnızca kurucuyu yenilemek için `python3 packaging/offline/assemble.py` kullanın.

Derleme her dağıtımın kendi imzalı depolarını kullanır. Hem minimal kurulum hem boş paket durumuyla bağımlılık çözülür. Depolar değiştiği için sonuç tarihe göre değişebilir. Üçüncü taraf paketlerin lisans metinleri kurulumdan sonra /usr/share/doc altındaki ilgili paket dizinlerinde bulunur.


Yeni kurucuyu ağ bağlantısı kapalı dört temiz konteynerde sınamak için proje kökünde `bash packaging/offline/test.sh` çalıştırın. Docker imajlarını edinmek için derleme makinesinde internet gerekebilir. Test, bozuk kopyayı reddetmeyi, ön denetimi, kurulumu, yeniden çalıştırmayı, sürümü, sertifikaları ve medya bileşenlerini kapsar.
