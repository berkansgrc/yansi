# Yansı — Pardus 23/25 ve Debian 12/13 kurulum paketi

## Kurulum

Pardus 23/25 ve Debian 12/13 için aynı amd64 dosyasını kullanın. Dosyayı çift tıklayıp sisteminizin paket kurucusunda **Yükle** düğmesine basın. APT, kurulu paketlerden veya etkin depolardan GLib 2.74 ve üzerini seçer. Pardus 23 ve Debian 12’de `libglib2.0-0`, Pardus 25 ve Debian 13’te `libglib2.0-0t64` kullanılır. Eksik paketler için internet bağlantısı gerekir. Bağımlılık hatası sürerse paket listelerini yenileyin ve sistem sürümüne uygun depoların etkin olduğunu kontrol edin.

[Sürüm sayfasındaki](https://github.com/berkansgrc/yansi/releases/tag/v0.4.0) `yansi_0.4.0-1_amd64.deb` dosyasını x86_64 mimarili tahtaya kopyalayın. Terminali tercih ederseniz dosyanın bulunduğu dizinden çalıştırın:

```bash
sudo apt install ./yansi_0.4.0-1_amd64.deb
```

Uygulama menüsünden **Yansı** uygulamasını açın veya normal masaüstü kullanıcısı olarak `yansi` komutunu çalıştırın. Donanımı kontrol etmek için `yansi-doctor`, ağ bağlantısı açmadan arayüzü denemek için `yansi --demo` komutunu kullanın. Kurulum paket yöneticisi aracılığıyla GTK, GStreamer, yazı tipi ve kablosuz ağ bağımlılıklarını kurar. Minimal Pardus kurulumunda NetworkManager’ın kurulum betiğinin ihtiyaç duyduğu Perl de bağımlılıklara eklenmiştir. Rust derleyicisi gerekmez.

Grafik paket kurucusu varsa dosyaya çift tıklayıp Kur seçeneğini kullanabilirsiniz. Yansı’da varsayılan **Otomatik** kart seçimini bırakın ve **Yansıtmayı başlat** düğmesine dokunun. Etkin masaüstü oturumunda yönetici kimlik doğrulaması gereklidir. Yansı boş karta öncelik verir. Tek kart ağa bağlıysa önce internet bağlantısını koruyarak yansıtmayı dener. **Wi-Fi ve yansıtma birlikte** yazısını gördüğünüzde tabletten tahtayı seçin. Eşzamanlı bağlantı kurulamazsa **Wi-Fi’ı kes** seçeneğiyle yalnızca bu oturum için izin verebilirsiniz. Yansı yayın sonunda aynı ağa yeniden bağlanmayı dener. Kurulu alıcı yolu `/usr/lib/yansi/yansi-receiver` olarak sabittir. [Türkçe kullanım kılavuzu](../docs/ARAYUZ.md).

## Kaldırma

Açık yayını durdurup uygulamayı kapatın:

```bash
sudo apt remove yansi
```

Yansı’nın hazırladığı Wi-Fi kartı normal kapanışta otomatik geri yüklenir. Eski sürüm kullanılarak elle ayrılan kartlar için alıcı kılavuzundaki geri alma komutlarını kullanabilirsiniz.

## Paketi yeniden üretme

Linux amd64 üzerinde Rust çalışma alanını derleyin. GTK arayüzü ve medya komutunu ilgili özelliklerle derleyin ve çalıştırılabilir dört dosyayı `dist/` dizinine uygun adlarla kopyalayın:

| Cargo ikili dosyası | `dist/` dosyası |
|---|---|
| `pardus-cast` | `yansi-linux-x86_64` |
| `pardus-cast-receiver` | `yansi-receiver-linux-x86_64` |
| `pardus-cast-player` | `yansi-player-linux-x86_64` |
| `pardus-cast-doctor` | `yansi-doctor-linux-x86_64` |

```bash
cargo build --release --locked -p pardus-cast-ui --features gtk-runtime -p pardus-cast-media --features gst-runtime -p pardus-cast-receiver -p pardus-cast-doctor
sh packaging/build-deb.sh
```

Paket sürümü çalışma alanındaki `Cargo.toml` sürümü ve `build-deb.sh` içindeki Debian paket revizyonundan türetilir. Betik Linux `dpkg-deb`, GNU temel araçları ve amd64 ELF dosyaları gerektirir. Paket içeriği geçici dizinde hazırlanır. Masaüstü girdisi, SVG, AppStream mağaza verisi, MIT lisansı, dar kapsamlı Polkit eylemi ve Türkçe kullanım belgeleri pakete eklenir. Bağımlılık lisans metinleri `third-party-notices.txt` dosyasında bulunur.

## İnternetsiz tahtalar

[Çevrimdışı kurucunun kullanımı ve hazırlanması](offline/README.md)
