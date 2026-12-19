# Yansı — görsel kimlik

Yansı adı Türkçedeki yansıma sözcüğünden türetilen kısa bir addır. Akıllı tahtanın tablet ekranını kablosuz göstermesini anlatır. Kablosuz Projeksiyon menüsündeki varsayılan cihaz adı `Yansi-Tahta` olarak kullanılır.

## İnci renk paleti

Sade, açık yüzeyler, ince kenarlıklar, hafif gölgeler ve geniş boşluklar Apple estetiğinden esinlenir. Yansı'nın yeşil vurgu rengi ve özgün bozkurt işareti görsel kimliği tamamlar.

| Renk | Kod | Kullanım |
|---|---|---|
| İnci grisi | `#F5F5F7` | Pencere arka planı |
| Beyaz | `#FFFFFF` | Ayar paneli, düğmeler |
| Sis yeşili | `#EAF2EF` | Yansıtma alanının yumuşak geçişi |
| Orman yeşili | `#2A6B5A` | Ana işlem ve simgeler |
| Kömür | `#202126` | Başlık ve metin |
| Gümüş grisi | `#696E76` | Yardımcı metin |
| Çam yeşili | `#245A4A` | Logo ana çizgileri |
| Pişmiş toprak | `#AB5C34` | Logo ayrıntıları |
| Açık kayısı | `#FFF2E4` | Onay bekleyen bağlantı |
| Koyu kırmızı | `#B03B39` | Hata ve durdurma |
| Gece yeşili | `#15211D` | Yayın sırasında görüntünün çevresi |

## Logo

![Yansı bozkurt logosu](../packaging/assets/yansi.svg)

Geometrik kurt başı simetrik ve düz çizgilerden oluşur. Çam yeşili yüz hatlarını, pişmiş toprak gözleri ve burnu vurgular. SVG aynı kaynak dosyadan hem GTK üst çubuğuna hem uygulama menüsüne eklenir.

## Akıllı tahta arayüzü

![Yansı GTK4 ekranı](yansi-onizleme.png)

[Bağlantı onayı ekranı](yansi-baglanti-onizleme.png)

- Üst çubukta logo, ad, bağlantı durumu ve yayın kontrolleri yer alır.
- Sol panelde varsayılan otomatik Wi-Fi kartı seçimi, cihaz adı, gecikme ayarı ve yansıtmayı başlatma düğmesi bulunur.
- Geniş orta alan boşta tablet ve tahta simgelerini, bağlantı sırasında büyük cihaz adını ve onay isteğini, yayında ise gerçek videoyu gösterir.
- Düğmeler en az 48 piksel yükseklik ve görünür odak halkası ile dokunmaya uygundur. Durum renklerinin yanında Türkçe metinler kullanılır.

Renk ve tipografi değerleri `crates/ui/src/style.css` dosyasında tanımlıdır.
