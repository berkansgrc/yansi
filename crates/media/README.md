# Rust GStreamer medya modülü

Media crate iki parçadan oluşur:

- Varsayılan kütüphane: RTP/MPEG-TS doğrulaması, yerel Unix datagram aktarımı ve WFD LPCM başlık uyarlaması.
- `gst-runtime` özelliği: GStreamer'ın resmî Rust bağlarıyla derlenen `pardus-cast-player`. Canlı RTP jitter tamponu, TS ayrıştırma, H.264 çözme, AAC-LC ve WFD stereo LPCM ses çözme. Video/ses tek GStreamer pipeline'ında ortak saate göre oynatılır.

Ağ alıcısı root yetkisiyle ayrı ağ ad alanında kalır. Medya oynatıcı normal masaüstü kullanıcısında çalışır. Devasa veya bozuk RTP paketleri, dolan IPC kuyruğu ve GStreamer hata mesajları kontrol edilir. Paketin başlığı ve TS senkron baytı doğrulanır, içerik kaydedilmez.

Kullanım, paketler ve test: [medya kılavuzu](../../docs/MEDYA.md).
