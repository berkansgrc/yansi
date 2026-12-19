# Yansı'ya katkı

Donanım uyumluluğu, Türkçe arayüz, Miracast protokolü ve medya oynatma üzerine katkılar kabul edilir.

## Geliştirme ortamı

Debian/Pardus tabanlı Linux'ta Rust ve aşağıdaki geliştirme paketleri gerekir:

```bash
sudo apt install pkg-config libgtk-4-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev
cargo build --locked -p pardus-cast-ui --features gtk-runtime
cargo build --locked -p pardus-cast-receiver
```

Ağ bağlantısı açmadan arayüz akışını incelemek için:

```bash
cargo run --locked -p pardus-cast-ui --features gtk-runtime -- --demo
```

## Değişiklikleri doğrulama

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked --features pardus-cast-ui/gtk-runtime
```

Donanım olmadan aktarma veya eşleşme başarısı iddia etmeyin. Saha testinde mevcut ağ bağlantılarını koruyun ve test için boş bir Wi-Fi Direct uyumlu kart kullanın. Bağlantının hangi aşamada kaldığını ve donanım/sürücü bilgilerini paylaşmanız hata ayıklamayı kolaylaştırır. `yansi-doctor` raporu, tablet modeli ve görünen hata mesajı ile [GitHub Issues](https://github.com/berkansgrc/yansi/issues) üzerinden bildirim açabilirsiniz. Ekran görüntülerinde ve günlüklerde kişisel bilgiler bulunuyorsa paylaşmadan önce kaldırın.

Katkılar projenin [MIT lisansı](LICENSE) kapsamında yayımlanır.
