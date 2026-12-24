# Pardus Yazılım Merkezi başvuru taslağı

Durum: Başvuru ertelendi. İlk gerçek cihaz deneyiminden sonra tamamlanacak.

Resmî başvuru formu: [Uygulama Öner](https://apps.pardus.org.tr/suggestapp)

| Form alanı | Hazır içerik |
|---|---|
| Uygulama adı | Yansı |
| Web sitesi | https://github.com/berkansgrc/yansi |
| Ad-soyad | Başvuru sahibinden alınacak |
| E-posta | Başvuru sahibinden alınacak |
| Gerekçe | Aşağıdaki metin |

## Öneri metni

Yansı, Pardus kullanan akıllı tahtalara Miracast üzerinden Android tablet ekranını kablosuz yansıtmayı hedefleyen bağımsız bir açık kaynak projesidir. Rust, GTK4, Wi-Fi Direct ve GStreamer kullanılarak geliştirilmiştir. Türkçe dokunmatik arayüz, uyumlu tek kartta eşzamanlı Wi-Fi ve Miracast bağlantısı, onaylı Wi-Fi kesintisi ve önceki ağa dönüş, bağlantı onayı, görüntü ve ses oynatma ve uyumluluk teşhisi sunar.

Proje, okul ortamında tablet ekranını tahtaya aktarırken kurulum ve bağlantı adımlarını basitleştirmeyi amaçlamaktadır. Kaynak kod MIT lisansıyla GitHub'da yayımlanmıştır. Pardus 23 ve 25 amd64 için `.deb` paketi, masaüstü simgesi, AppStream metaverisi ve kullanım belgeleri hazırlanmıştır. Paket kurulumu ve kaldırma testleri başarıyla tamamlanmıştır; gerçek donanımda uçtan uca saha testi sürmektedir.

Saha testi tamamlandıktan sonra Yansı'nın Pardus Yazılım Merkezi'nde incelenmesini ve uygun görülürse kullanıcılara sunulmasını talep ediyorum.

## İnceleme için bağlantılar

- [Kaynak kod](https://github.com/berkansgrc/yansi)
- [Deneysel 0.4.0 sürümü](https://github.com/berkansgrc/yansi/releases/tag/v0.4.0)
- [Kurulum paketi](https://github.com/berkansgrc/yansi/releases/download/v0.4.0/yansi_0.4.0-1_amd64.deb)
- [Logo](../packaging/assets/yansi.svg)
- [AppStream metaverisi](../packaging/assets/org.yansi.Cast.metainfo.xml)
- [Ana ekran önizlemesi](yansi-onizleme.png)
- [Bağlantı onayı önizlemesi](yansi-baglanti-onizleme.png)
- [Test sonuçları](DOGRULAMA.md)

Başvurudan önce gerçek tahtanın Wi-Fi adaptörü ve Android tablet modeline ait saha testi sonuçları bu belgelere eklenecektir. Başvuru sahibi iletişim bilgileri doğrudan formda paylaşılabilir.
