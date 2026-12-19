# Yansı GTK4 arayüzü

`yansi` (Cargo ikilisi `pardus-cast`) normal masaüstü kullanıcı oturumunda çalışan Türkçe, dokunmatik arayüzdür. `gtk-runtime` özelliğiyle GTK4 ve ortak GStreamer Rust modülü derlenir. Ağ alıcısı ayrı süreç olarak `pkexec` aracılığıyla çalışır. Yerel, sürümlenebilir JSON olayları ve kontrol komutları bağlantı durumlarını, kabul/reddetmeyi ve durdurmayı taşır; medya ayrı Unix datagram soketi üzerinden gelir.

GStreamer video kareleri sınırlı tek kare posta kutusundan GTK Picture/GDK MemoryTexture'a aktarılır. Ayrı video penceresi gerekmez. Kullanım, yetki hazırlığı ve ekran görüntüleri: [arayüz kılavuzu](../../docs/ARAYUZ.md).
