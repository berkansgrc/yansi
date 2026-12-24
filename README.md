# Yansı

![Yansı — GTK4 arayüzü](docs/yansi-onizleme.png)

Yansı, Miracast destekli Android tabletlerin ekranını Pardus veya Debian kullanan akıllı tahtalara kablosuz yansıtmayı hedefleyen, Rust ile geliştirilmiş MIT lisanslı bir uygulamadır.

*Experimental wireless display receiver for Linux smartboards, powered by Rust, GTK4 and GStreamer.*

## Deneysel sürüm 0.4.0

- Türkçe, dokunmatik akıllı tahta arayüzü.
- Desteklenen kartlarda aynı anda okul Wi-Fi ağı ve Miracast. Gerekirse onaylı geçici kesinti ve önceki ağa dönüş.
- Bağlantı isteği onayı, görüntü ve ses çözme, tam ekran ve durdurma kontrolleri.
- GitHub üzerinden otomatik sürüm denetimi, indirme ve yönetici onaylı güncelleme.
- [Uyumluluk denetimi ve onaylı otomatik onarım](docs/TESHIS.md) ile eksik paketleri, kapalı Wi-Fi ayarını ve ağ hizmetini kontrol etme.

Çevrimdışı kurulum ve onaylı otomatik onarım Pardus 23/25 ve Debian 12/13 amd64 için hazırlanmıştır. Gerçek Android tablet ile akıllı tahta donanımında uçtan uca kablosuz bağlantı, görüntü ve ses saha testi henüz tamamlanmadı. Yansı, Wi-Fi Direct uyumlu fiziksel kart gerektirir.

## Tablet uyumluluğu

Android tabletin Miracast ile ekran paylaşabilmesi gerekir. Menü adı modele göre değişebilir. Yansı, yalnızca Google Cast kullanan cihazlardan yayın alamaz.

## Kurulum

**[Çevrimdışı kurucuyu indir (.run, amd64)](https://github.com/berkansgrc/yansi/releases/download/v0.4.0/Yansi-0.4.0-1-Pardus-Debian-amd64.run)**. İnternete erişemeyen tahtalarda yalnızca bu dosya yeterlidir. Kurucu dağıtımı ve sürümü otomatik belirler. [Kurulum kılavuzu](packaging/offline/README.md).

**[Yansı 0.4.0-1 (.deb, amd64)](https://github.com/berkansgrc/yansi/releases/download/v0.4.0/yansi_0.4.0-1_amd64.deb)** dosyasını [sürüm sayfasından](https://github.com/berkansgrc/yansi/releases/tag/v0.4.0) indirip sistemin paket kurucusuyla yükleyin. Kurucu uygun GLib paketini otomatik seçer. Eksik zorunlu bileşenleri sistemin depolarından indirmek için internet erişimi ve kurulum için yönetici onayı gerekir.

0.3.1 ve önceki sürümlerden geçişte yeni dosyayı bir kez kendiniz yükleyin. Sonraki güncellemelerde [Yansı’nın güncelleme düğmesini](docs/ARAYUZ.md#otomatik-güncellemeler) kullanabilirsiniz.

Terminalden kurmak isterseniz indirdiğiniz dosyanın bulunduğu dizinde çalıştırın.

```bash
sudo apt install ./yansi_0.4.0-1_amd64.deb
```

Uygulama menüsünden Yansı’yı açın, **Yansıtmayı başlat** düğmesine dokunun ve yönetici kimlik doğrulamasını tamamlayın.

Yansı boş karta öncelik verir. Tek kart ağa bağlıysa önce internet bağlantısını koruyarak yansıtmayı dener. **Wi-Fi ve yansıtma birlikte** yazısını gördüğünüzde tabletten tahtayı seçin. Eşzamanlı bağlantı kurulamazsa **Wi-Fi’ı kes** seçeneğiyle yalnızca bu oturum için izin verebilirsiniz. **Vazgeç** seçeneği veya 60 saniye yanıtsız bırakmak bağlantıyı korur. Kesinti sırasında internet erişimi durabilir. Yansı oturum bittiğinde veya başlatma başarısız olduğunda aynı kayıtlı ağa yeniden bağlanmayı dener. Ağ erişilemiyorsa ya da parola istenirse tahtanın ağ menüsünü kullanın.

Tabletin kablosuz projeksiyon menüsünden `Yansi-Tahta` adını seçip bağlantıyı onaylayın.

[Arayüz ve kullanım kılavuzu](docs/ARAYUZ.md) · [Kurulum ve paketleme](packaging/README.md) · [Donanım teşhis kılavuzu](docs/TESHIS.md) · [Test sonuçları](docs/DOGRULAMA.md)

## Çalışma alanı

```text
crates/core/       Ortak rapor ve değerlendirme modeli
crates/doctor/     Türkçe CLI, Linux kontrolleri ve testler
crates/network/    Wi-Fi Direct alıcı CLI ve DHCP
crates/miracast/   RTSP oturum görüşmesi ve RTP teşhisi
crates/media/      RTP aktarımı, GStreamer görüntü/ses oynatıcı
crates/ui/         Türkçe GTK4 dokunmatik arayüz
docs/             Teşhis kılavuzu ve mimari
packaging/        Debian kurulum paketi ve masaüstü simgesi
```

`core`, `doctor`, `network`, `miracast`, `media` ve `ui` derlenen Cargo paketleridir. Medya oynatıcısı için `gst-runtime` özelliğini etkinleştirin. GTK4 uygulaması için `gtk-runtime` özelliğini etkinleştirin.

## Derleme ve çalıştırma

Rust/Cargo 1.74 veya üstü gerekir. Bağımlılıklar `Cargo.lock` ile sabitlenmiştir. Araç zinciri kurulu değilse [resmi Rust kurulumunu](https://rust-lang.org/tools/install/) kullanın. İlk derleme bağımlılıkları indirmek için internet gerektirir; teşhis çalışması internet kullanmaz.

```bash
cargo build --release --locked -p pardus-cast-doctor
./target/release/pardus-cast-doctor
./target/release/pardus-cast-doctor --json --output tahta-raporu.json
```

Komutları **hedef tahtanın normal masaüstü kullanıcısıyla** çalıştırın. `sudo` gerekmez. macOS/Windows üzerinde çalıştırıldığında yalnızca hedefin Linux olmadığı raporlanır; bu, tahtanın sonucu değildir.

Rapor Türkçe metin veya sürümlenmiş JSON olarak üretilir. `--output` yeni bir dosyaya yazar, var olan dosyanın üzerine yazmaz. Terminal ve dosya içeriği aynıdır.

| Çıkış kodu | Anlamı |
|---|---|
| `0` | Ön koşullar görüldü; gerçek Android tablet bağlantısı henüz test edilmedi |
| `1` | Doğrulanmış bir ön koşul engeli var |
| `2` | Geçersiz seçenek veya rapor yazma/çıktı hatası |
| `3` | Gerekli kontrollerden en az biri doğrulanamadı |

`1` ve `3` durumunda da geçerli rapor üretilir. Özellikle `3`, "Wi-Fi Direct desteklenmiyor" anlamına gelmez; eksik komut veya erişim sorunu olabilir. Tüm ön koşullar olumlu olsa bile araç "Miracast uyumlu" garantisi vermez.

Eksik teşhis komutları, raporun yorumlanması ve sınırlar: [teşhis kılavuzu](docs/TESHIS.md).

## Doğrulama

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Testler Linux çıktı ayrıştırması, çoklu adaptör, aktif ağın korunması, WFD/P2P ön koşulları, yerel RTSP/RTP ve CLI davranışını kapsar. Gerçek cihaz doğrulaması ayrıca yapılır.

## Tahtaya bağımsız ikili dosya hazırlama

Normal Linux üzerinde `cargo build --release` ile çıkan dosya aynı mimarideki hedefe taşınabilir; sistem kütüphanesi uyumu kontrol edilmelidir. Statik x86_64 Linux sürümü için:

```bash
rustup target add x86_64-unknown-linux-musl
cargo build --release --locked -p pardus-cast-doctor --target x86_64-unknown-linux-musl
```

macOS'tan çapraz derleme sırasında sistem bağlayıcısı Linux hedefini desteklemiyorsa Rust'ın `rust-lld` bağlayıcısı kullanılabilir:

```bash
CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
  cargo build --release --locked -p pardus-cast-doctor --target x86_64-unknown-linux-musl
```

Çıktı: `target/x86_64-unknown-linux-musl/release/pardus-cast-doctor`. Tahtada önce `uname -m` ile `x86_64` mimarisini doğrulayın. ARM64 tahta için ayrı hedef derlemesi gerekir.

Alıcı için Linux derlemesi: `cargo build --release --locked -p pardus-cast-receiver`. Bağımlılık ve donanım hazırlığını [alıcı kılavuzunda](docs/ALICI.md) bulabilirsiniz.

GTK arayüzünü derlemek için `cargo build --release --locked -p pardus-cast-ui --features gtk-runtime`. Kullanım ve bağımlılıklar: [ARAYUZ.md](docs/ARAYUZ.md).

## Katkı ve lisans

Hata ve donanım uyumluluğu raporları için [GitHub Issues](https://github.com/berkansgrc/yansi/issues) kullanılabilir. Geliştirme adımları ve katkı rehberi [CONTRIBUTING.md](CONTRIBUTING.md) dosyasındadır.

Yansı [MIT lisansı](LICENSE) ile yayımlanır. Üçüncü taraf Rust bağımlılıklarının lisansları `packaging/third-party-notices.txt` dosyasında, çalışma zamanı bildirimleri `packaging/runtime-notices/` dizinindedir.
