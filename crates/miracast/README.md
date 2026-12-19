# Miracast RTSP bağlantı prototipi

Rust kütüphanesi WFD 1.0 M1–M7 görüşmesini (OPTIONS, GET/SET_PARAMETER, SETUP, PLAY) ve canlılık/TEARDOWN işlemlerini destekler. Bir UDP MPEG-TS/RTP oturumu için paket sayar. H.264 ve LPCM/AAC yetenekleri bağlantı testi için duyurulur. Görüntü ve ses çıkışı ayrı `pardus-cast-media` modülüyle entegre edilmiştir.

RTSP çerçeve ayrıştırması mesaj boyutunu sınırlar, CSeq eşleşmesini kontrol eder ve sunum URL'sini aynı kaynakla sınırlar. Simülasyon ve gerçek TCP/UDP loopback testleri mevcuttur.
