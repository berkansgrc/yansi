use crate::command::{Output, Runner, State, SystemRunner};
use crate::parse::{has_dbus_string, iw_radios, os_field, safe_text};
use pardus_cast_core::{Check, Report, Status};
use std::path::Path;

pub trait Host: Runner {
    fn read(&self, path: &str) -> Option<String>;
    fn env(&self, key: &str) -> Option<String>;
    fn link_name(&self, path: &str) -> Option<String>;
}

pub struct SystemHost {
    pub runner: SystemRunner,
}

impl Runner for SystemHost {
    fn run(&self, program: &str, args: &[&str]) -> Output {
        self.runner.run(program, args)
    }
}

impl Host for SystemHost {
    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok()
    }

    fn link_name(&self, path: &str) -> Option<String> {
        std::fs::read_link(path)
            .ok()?
            .file_name()?
            .to_str()
            .map(safe_text)
    }
}

fn unknown(id: &str, title: &str, output: &Output, next: &str) -> Check {
    Check::new(id, title, true, Status::Unknown, output.reason(), next)
}

pub fn collect(host: &impl Host, platform: &str, arch: &str) -> Report {
    if platform != "linux" {
        return Report::new(platform, arch, vec![Check::new(
            "platform", "Linux hedef sistemi", true, Status::Fail,
            "Bu bilgisayar Linux değil. Linux komutları çalıştırılmadı; tahta uyumluluğu ölçülmedi.",
            "Aracı Pardus 23/25 veya Debian 12/13 yüklü tahtada normal masaüstü kullanıcısıyla çalıştırın.",
        )]);
    }
    let mut checks = vec![Check::new(
        "platform",
        "Linux hedef sistemi",
        true,
        Status::Pass,
        "Linux üzerinde çalışıyor.",
        "",
    )];
    distro(host, &mut checks);
    checks.push(Check::new(
        "architecture",
        "İşlemci mimarisi",
        true,
        if arch == "x86_64" {
            Status::Pass
        } else {
            Status::Fail
        },
        arch,
        "Yansı kurulum paketi 64 bit Intel veya AMD işlemci gerektirir.",
    ));
    crate::repair::packages(host, &mut checks);
    checks.push(Check::new(
        "kernel",
        "Çekirdek sürümü",
        false,
        if host.read("/proc/sys/kernel/osrelease").is_some() {
            Status::Pass
        } else {
            Status::Unknown
        },
        host.read("/proc/sys/kernel/osrelease")
            .map(|v| safe_text(v.trim()))
            .unwrap_or_else(|| "Çekirdek sürümü okunamadı.".into()),
        "",
    ));
    wifi(host, &mut checks);
    network_manager(host, &mut checks);
    supplicant(host, &mut checks);
    media(host, &mut checks);
    desktop(host, &mut checks);
    checks.push(Check::new(
        "tablet",
        "Android tablet ve uçtan uca doğrulama",
        false,
        Status::Unknown,
        "Tabletin tam modeli, yazılım sürümü ve Miracast desteği bu bilgisayardan belirlenemez.",
        "Tablet modelini ve Android sürümünü kaydedin. Miracast ile bağlantıyı deneyin.",
    ));
    Report::new(platform, arch, checks)
}

fn supported(id: &str, version: &str) -> bool {
    let mut parts = version.split('.');
    let major = parts.next().unwrap_or_default();
    parts.all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
        && include_str!("../../../packaging/offline/targets.tsv")
            .lines()
            .any(|line| {
                let mut fields = line.split_whitespace();
                fields.next() == Some(id) && fields.next() == Some(major)
            })
}

fn distro(host: &impl Host, checks: &mut Vec<Check>) {
    let text = host
        .read("/etc/os-release")
        .or_else(|| host.read("/usr/lib/os-release"));
    let Some(text) = text else {
        checks.push(Check::new(
            "distribution",
            "Pardus 23/25 veya Debian 12/13 hedefi",
            true,
            Status::Unknown,
            "os-release okunamadı.",
            "İşletim sistemi sürümünü tahtada doğrulayın.",
        ));
        return;
    };
    let id = os_field(&text, "ID").unwrap_or_default();
    let version = os_field(&text, "VERSION_ID").unwrap_or_default();
    let status = if supported(&id, &version) {
        Status::Pass
    } else {
        Status::Warning
    };
    checks.push(Check::new(
        "distribution", "Pardus 23/25 veya Debian 12/13 hedefi", true, status,
        format!("Dağıtım kimliği: {}; sürüm: {}.", if id.is_empty() { "bilinmiyor" } else { &id }, if version.is_empty() { "bilinmiyor" } else { &version }),
        if status == Status::Pass { "" } else { "Bu sürüm hedef Pardus 23/25 veya Debian 12/13 olarak doğrulanmadı. ETAP/dağıtım varyantını ve paket uyumunu ayrıca kontrol edin." },
    ));
}

fn wifi(host: &impl Host, checks: &mut Vec<Check>) {
    let mut p2p_names = Vec::new();
    let output = host.run("iw", &["list"]);
    if !output.success() {
        checks.push(unknown("wifi_p2p", "Wi-Fi Direct modları", &output, "iw paketini ve Wi-Fi sürücüsünü kontrol edin; komutun normal kullanıcıyla okunabildiğini doğrulayın."));
    } else {
        let radios = iw_radios(&output.stdout);
        let status = if radios.iter().any(|r| r.supports_p2p()) {
            Status::Pass
        } else if radios.is_empty() || radios.iter().any(|r| r.modes.is_empty()) {
            Status::Unknown
        } else {
            Status::Fail
        };
        let mut details = Vec::new();
        for radio in &radios {
            if radio.supports_p2p() {
                p2p_names.push(radio.name.clone());
            }
            // A wiphy name is used as a sysfs component only after validation.
            let valid_name = !radio.name.is_empty()
                && radio
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            let driver = if valid_name {
                host.link_name(&format!(
                    "/sys/class/ieee80211/{}/device/driver",
                    radio.name
                ))
            } else {
                None
            };
            details.push(format!(
                "{}: P2P-client={}, P2P-GO={}; sürücü={}; arayüz kombinasyonları={}",
                safe_text(&radio.name),
                radio.modes.iter().any(|m| m == "P2P-client"),
                radio.modes.iter().any(|m| m == "P2P-GO"),
                driver.unwrap_or_else(|| "okunamadı".into()),
                match radio.concurrent_channels(false) {
                    Some(1) => "istemci + P2P-GO aynı kanalda denenebilir",
                    Some(_) => "istemci + P2P-GO birlikte denenebilir",
                    None if radio.combinations_reported => "eşzamanlı kullanım doğrulanamadı",
                    None => "bildirilmemiş",
                }
            ));
            if valid_name {
                let base = format!("/sys/class/ieee80211/{}/device", radio.name);
                let vendor = host
                    .read(&format!("{base}/vendor"))
                    .or_else(|| host.read(&format!("{base}/../idVendor")));
                let product = host
                    .read(&format!("{base}/device"))
                    .or_else(|| host.read(&format!("{base}/../idProduct")));
                if let (Some(vendor), Some(product)) = (vendor, product) {
                    details.push(format!(
                        "Donanım kimliği: {}:{}",
                        safe_text(vendor.trim()),
                        safe_text(product.trim())
                    ));
                }
            }
        }
        checks.push(Check::new(
            "wifi_p2p", "Wi-Fi Direct modları", true, status,
            if details.is_empty() { "iw çıktısında okunabilir radyo/mod bilgisi bulunamadı; donanım yok kararı verilmedi.".into() } else { details.join("; ") },
            "Aynı adaptörde P2P-client ve P2P-GO aranır. WFD, gerçek bağlantı ve internetle eşzamanlı çalışma ayrıca test edilmelidir.",
        ));
    }
    let enabled = rfkill(host, checks, &p2p_names);
    if !p2p_names.is_empty() {
        let devices = host.run(
            "nmcli",
            &["-t", "-f", "DEVICE,TYPE,STATE", "device", "status"],
        );
        let mut busy = false;
        let mut idle = false;
        if devices.success() {
            for line in devices.stdout.lines() {
                let mut fields = line.split(':');
                let Some(name) = fields.next() else { continue };
                if fields.next() != Some("wifi")
                    || name.is_empty()
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
                {
                    continue;
                }
                let Some(phy) = host.link_name(&format!("/sys/class/net/{name}/phy80211")) else {
                    continue;
                };
                if !enabled.contains(&phy) {
                    continue;
                }
                match fields.next() {
                    Some("disconnected") => idle = true,
                    Some("unmanaged") => {
                        let link = host.run("iw", &["dev", name, "link"]);
                        idle |= link.success() && link.stdout.trim() == "Not connected.";
                    }
                    Some("connected") => busy = true,
                    _ => (),
                }
            }
        }
        checks.push(Check::new("wifi_idle","Wi-Fi Direct kartının durumu",!busy || idle,
            if idle {Status::Pass} else {Status::Unknown},
            if idle {"Bağlı görünmeyen bir kart bulundu. Alıcı başlamadan önce kart yeniden kontrol edilir."}
            else if busy {"Wi-Fi bağlı. Yansı önce bağlantıyı koruyarak yansıtmayı dener. Kesinti için ayrıca onay ister."}
            else {"Boş bir kart doğrulanamadı."},
            "Onay verirseniz Yansı oturum sonunda önceki ağa bağlanmayı dener. Kesintisiz erişim için ikinci bir adaptör kullanabilirsiniz."));
    }
}

fn rfkill(host: &impl Host, checks: &mut Vec<Check>, capable_names: &[String]) -> Vec<String> {
    let rfkill = host.run(
        "rfkill",
        &["--noheadings", "--raw", "--output", "TYPE,DEVICE,SOFT,HARD"],
    );
    let rows: Vec<_> = rfkill
        .stdout
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|r| {
            r.first() == Some(&"wlan")
                && r.len() == 4
                && capable_names.iter().any(|name| name == r[1])
        })
        .collect();
    let status = if !rfkill.success() || rows.is_empty() {
        Status::Unknown
    } else if rows
        .iter()
        .any(|r| r[2] == "unblocked" && r[3] == "unblocked")
    {
        Status::Pass
    } else if capable_names
        .iter()
        .all(|name| rows.iter().any(|r| r[1] == name))
        && rows.iter().all(|r| r[2] == "blocked" || r[3] == "blocked")
    {
        Status::Fail
    } else {
        Status::Unknown
    };
    if status == Status::Fail
        && rows
            .iter()
            .any(|r| r[2] == "blocked" && r[3] == "unblocked")
        && crate::repair::wifi_off(host)
    {
        checks.push(Check::new(
            "wifi_disabled",
            "Kablosuz ayarı",
            true,
            Status::Fail,
            "Wi-Fi yazılımla kapatılmış. Açmak için otomatik onarımı kullanabilirsiniz.",
            "Wi-Fi ayarını açın. Kayıtlı ağlar otomatik bağlanabilir.",
        ));
    }
    let hard = status == Status::Fail && rows.iter().all(|r| r[3] == "blocked");
    checks.push(Check::new(
        "rfkill",
        "P2P kartının kablosuz engelleme durumu",
        true,
        status,
        match status {
            Status::Pass => "P2P modları bildiren en az bir radyo engellenmemiş.",
            Status::Fail if hard => {
                "Fiziksel kablosuz anahtarı kapalı. Tahtanın Wi-Fi anahtarını kontrol edin."
            }
            Status::Fail => {
                "P2P destekli eşleşen radyoların tamamı yazılımsal veya donanımsal olarak engelli."
            }
            _ => "P2P kartıyla eşleşen WLAN engelleme bilgisi okunamadı veya çıktı tanınmadı.",
        },
        "Kartın donanım anahtarını ve sistemin Wi-Fi ayarını kontrol edin.",
    ));
    rows.into_iter()
        .filter(|r| rfkill.success() && r[2] == "unblocked" && r[3] == "unblocked")
        .map(|r| r[1].to_owned())
        .collect()
}

fn network_manager(host: &impl Host, checks: &mut Vec<Check>) {
    let output = host.run("nmcli", &["--terse", "--fields", "RUNNING", "general"]);
    let status = if output.success() && output.stdout.trim() == "running" {
        Status::Pass
    } else if crate::repair::inactive(host) {
        Status::Fail
    } else {
        Status::Unknown
    };
    checks.push(Check::new(
        "network_manager",
        "NetworkManager erişimi",
        true,
        status,
        match status {
            Status::Pass => "NetworkManager çalışıyor; P2P arayüz yönetimi henüz test edilmedi.",
            Status::Fail => "NetworkManager durmuş. Otomatik onarım hizmeti başlatabilir.",
            _ => output.reason(),
        },
        "Sistem ayarlarından ağ yönetimi hizmetini kontrol edin.",
    ));
}

fn supplicant(host: &impl Host, checks: &mut Vec<Check>) {
    const SERVICE: &str = "fi.w1.wpa_supplicant1";
    const OBJECT: &str = "/fi/w1/wpa_supplicant1";
    let get = |property| {
        host.run(
            "busctl",
            &[
                "--system",
                "--no-pager",
                "--auto-start=no",
                "get-property",
                SERVICE,
                OBJECT,
                SERVICE,
                property,
            ],
        )
    };
    let caps = get("Capabilities");
    let status = if caps.success() && caps.stdout.starts_with("as ") {
        if has_dbus_string(&caps.stdout, "p2p") {
            Status::Pass
        } else {
            Status::Fail
        }
    } else {
        Status::Unknown
    };
    checks.push(Check::new("supplicant_p2p", "wpa_supplicant P2P API", true, status,
        match status { Status::Pass => "Çalışan servisin Capabilities özelliğinde p2p bulundu.", Status::Fail => "Çalışan servis p2p yeteneğini bildirmiyor.", _ => "P2P API okunamadı; servis yokluğu, yetki veya teşhis aracı eksikliği olabilir." },
        "Çalışan wpa_supplicant servisinin D-Bus erişimini ve P2P desteğini kontrol edin. Servis otomatik başlatılmadı."));
    let wfd = get("WFDIEs");
    let status = if wfd.success() && wfd.stdout.starts_with("ay ") {
        Status::Pass
    } else if wfd.state == State::Nonzero
        && (wfd.stderr.contains("UnknownProperty") || wfd.stderr.contains("Unknown property"))
    {
        Status::Fail
    } else {
        Status::Unknown
    };
    checks.push(Check::new("supplicant_wfd", "Wi-Fi Display API", true, status,
        match status { Status::Pass => "WFDIEs özelliği okunabiliyor; boş dizi de API varlığını gösterir. WFD duyurusu yapılmadı.", Status::Fail => "Servis WFDIEs özelliğini sunmuyor.", _ => "WFDIEs özelliği okunamadı; WFD yok kararı verilemez." },
        "Duyuru yazma yetkisi ve gerçek WFD görüşmesi alıcı prototipinde ayrıca doğrulanacak."));
}

fn plugin(host: &impl Host, element: &str) -> Status {
    let output = host.run("gst-inspect-1.0", &[element]);
    if output.success() && output.stdout.contains("Factory Details:") {
        Status::Pass
    } else if output.state == State::Nonzero && output.stderr.contains("No such element or plugin")
    {
        Status::Fail
    } else {
        Status::Unknown
    }
}

fn media(host: &impl Host, checks: &mut Vec<Check>) {
    let output = host.run("gst-inspect-1.0", &["--version"]);
    if !output.success() {
        checks.push(unknown(
            "gstreamer",
            "GStreamer teşhis aracı",
            &output,
            "gstreamer1.0-tools ve gerekli çalışma zamanı eklentilerini kontrol edin.",
        ));
        return;
    }
    checks.push(Check::new(
        "gstreamer",
        "GStreamer teşhis aracı",
        true,
        Status::Pass,
        safe_text(output.stdout.lines().next().unwrap_or("Sürüm bilgisi boş.")),
        "",
    ));
    for (element, title) in [
        ("rtpmp2tdepay", "RTP / MPEG-TS alımı"),
        ("tsdemux", "MPEG-TS ayrıştırıcı"),
        ("h264parse", "H.264 ayrıştırıcı"),
        ("appsink", "Gömülü video çıkışı"),
        ("rtpjitterbuffer", "RTP gecikme tamponu"),
        ("aacparse", "AAC ses ayrıştırıcı"),
        ("dvdlpcmdec", "LPCM ses çözücü"),
        ("decodebin", "Otomatik çözücü seçimi"),
        ("videoconvert", "Video dönüştürücü"),
        ("audioconvert", "Ses dönüştürücü"),
        ("audioresample", "Ses örnekleme"),
        ("volume", "Ses düzeyi"),
    ] {
        let status = plugin(host, element);
        checks.push(Check::new(
            &format!("gst_{element}"),
            title,
            true,
            status,
            format!(
                "{element}: {}. Eklenti varlığı gerçek oynatmayı doğrulamaz.",
                status.label()
            ),
            "Eksik GStreamer paketlerini kurun. Paket kuruluysa Yansı’yı yeniden açın.",
        ));
    }
    let decoders = [
        "avdec_h264",
        "openh264dec",
        "vah264dec",
        "vaapih264dec",
        "v4l2slh264dec",
        "nvh264dec",
    ];
    let results: Vec<_> = decoders.iter().map(|d| (*d, plugin(host, d))).collect();
    let found: Vec<_> = results
        .iter()
        .filter(|(_, s)| *s == Status::Pass)
        .map(|(d, _)| *d)
        .collect();
    // This list isn't exhaustive: no known decoder found is not proof of no decoder.
    checks.push(Check::new("h264_decoder", "H.264 çözücü adayı", true,
        if found.is_empty() { Status::Unknown } else { Status::Pass },
        if found.is_empty() { "Kontrol edilen H.264 çözücülerinden biri doğrulanamadı; farklı çözücü/eksik eklenti olabilir.".into() }
        else { format!("Bulunan çözücüler: {}. Donanımsal hızlandırma veya akış çözme henüz test edilmedi.", found.join(", ")) },
        "Gerçek H.264 akışıyla profil/çözünürlük ve donanımsal çözme testi yapın."));
    let audio = plugin(host, "autoaudiosink");
    checks.push(Check::new(
        "gst_audio_sink",
        "Ses çıkış eklentisi",
        true,
        audio,
        format!(
            "autoaudiosink: {}. Ses codec görüşmesi ve duyulabilir çıkış ayrıca test edilmeli.",
            audio.label()
        ),
        "",
    ));
}

fn desktop(host: &impl Host, checks: &mut Vec<Check>) {
    let session = host.env("XDG_SESSION_TYPE").unwrap_or_default();
    let graphical = matches!(session.as_str(), "x11" | "wayland");
    checks.push(Check::new(
        "desktop",
        "Masaüstü oturumu",
        false,
        if graphical {
            Status::Pass
        } else {
            Status::Unknown
        },
        if graphical {
            format!(
                "{} oturumu bildiriliyor; pencere açılması test edilmedi.",
                session
            )
        } else {
            "X11/Wayland oturumu doğrulanamadı; SSH/TTY üzerinden çalışılıyor olabilir.".into()
        },
        "Nihai arayüzü tahtanın oturum açmış masaüstü kullanıcısıyla test edin.",
    ));
    let audio = host.run("pactl", &["info"]);
    checks.push(Check::new(
        "audio_server",
        "Kullanıcı ses sunucusu",
        false,
        if audio.success() {
            Status::Pass
        } else {
            Status::Unknown
        },
        if audio.success() {
            "PulseAudio uyumlu ses sunucusuna erişilebiliyor; PipeWire da bu API'yi sunabilir."
        } else {
            "Ses sunucusu doğrulanamadı; pactl eksikliği veya oturum erişimi sorun olabilir."
        },
        "Gerçek hoparlör çıkışını ve tablet sesiyle senkronizasyonu test edin.",
    ));
    let gpu = host.run("lspci", &["-nn"]);
    let count = gpu
        .stdout
        .lines()
        .filter(|l| {
            l.contains("VGA compatible controller")
                || l.contains("3D controller")
                || l.contains("Display controller")
        })
        .count();
    checks.push(Check::new(
        "gpu",
        "Grafik donanımı envanteri",
        false,
        if gpu.success() && count > 0 {
            Status::Pass
        } else {
            Status::Unknown
        },
        if gpu.success() && count > 0 {
            format!("{count} PCI grafik aygıtı görüldü; hızlandırma yeteneği belirlenmedi.")
        } else {
            "PCI grafik aygıtı doğrulanamadı; PCI dışı GPU veya eksik lspci olabilir.".into()
        },
        "Donanımsal video çözme ve performans gerçek yayınla ölçülecek.",
    ));
}

/// The report file is the only intentional persistent write; never overwrite.
pub fn write_report(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(contents.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pardus_cast_core::Assessment;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeHost {
        commands: HashMap<String, Output>,
        files: HashMap<String, String>,
    }

    impl FakeHost {
        fn set(&mut self, program: &str, args: &[&str], state: State, stdout: &str) {
            self.commands.insert(
                format!("{program} {}", args.join(" ")),
                Output {
                    state,
                    stdout: stdout.into(),
                    stderr: String::new(),
                },
            );
        }
    }

    impl Runner for FakeHost {
        fn run(&self, program: &str, args: &[&str]) -> Output {
            self.commands
                .get(&format!("{program} {}", args.join(" ")))
                .cloned()
                .unwrap_or(Output {
                    state: State::Missing,
                    stdout: String::new(),
                    stderr: String::new(),
                })
        }
    }

    impl Host for FakeHost {
        fn read(&self, path: &str) -> Option<String> {
            self.files.get(path).cloned()
        }
        fn env(&self, _: &str) -> Option<String> {
            None
        }
        fn link_name(&self, path: &str) -> Option<String> {
            self.files.get(path).cloned()
        }
    }

    fn linux_host() -> FakeHost {
        let mut host = FakeHost::default();
        host.files.insert(
            "/etc/os-release".into(),
            "ID=pardus\nVERSION_ID=25.2\n".into(),
        );
        host
    }

    fn healthy_host() -> FakeHost {
        let mut host = linux_host();
        host.set(
            "iw",
            &["list"],
            State::Success,
            include_str!("../tests/fixtures/iw-supported.txt"),
        );
        host.set(
            "rfkill",
            &["--noheadings", "--raw", "--output", "TYPE,DEVICE,SOFT,HARD"],
            State::Success,
            "wlan phy0 unblocked unblocked\n",
        );
        host.set(
            "nmcli",
            &["--terse", "--fields", "RUNNING", "general"],
            State::Success,
            "running\n",
        );
        host.files
            .insert("/sys/class/net/wlan0/phy80211".into(), "phy0".into());
        host.set(
            "nmcli",
            &["-t", "-f", "DEVICE,TYPE,STATE", "device", "status"],
            State::Success,
            "wlan0:wifi:disconnected",
        );
        for (property, value) in [
            ("Capabilities", "as 2 \"ap\" \"p2p\"\n"),
            ("WFDIEs", "ay 0\n"),
        ] {
            host.set(
                "busctl",
                &[
                    "--system",
                    "--no-pager",
                    "--auto-start=no",
                    "get-property",
                    "fi.w1.wpa_supplicant1",
                    "/fi/w1/wpa_supplicant1",
                    "fi.w1.wpa_supplicant1",
                    property,
                ],
                State::Success,
                value,
            );
        }
        host.set(
            "gst-inspect-1.0",
            &["--version"],
            State::Success,
            "gst-inspect-1.0 version 1.26.0\n",
        );
        for element in [
            "rtpmp2tdepay",
            "tsdemux",
            "h264parse",
            "autoaudiosink",
            "appsink",
            "rtpjitterbuffer",
            "aacparse",
            "dvdlpcmdec",
            "decodebin",
            "videoconvert",
            "audioconvert",
            "audioresample",
            "volume",
            "avdec_h264",
        ] {
            host.set(
                "gst-inspect-1.0",
                &[element],
                State::Success,
                "Factory Details:\n",
            );
        }
        host
    }

    #[test]
    fn all_prerequisites_present_still_requires_a_real_device_test() {
        let report = collect(&healthy_host(), "linux", "x86_64");
        assert_eq!(report.assessment, Assessment::NeedsDeviceTest);
        assert_eq!(
            report
                .checks
                .iter()
                .find(|c| c.id == "tablet")
                .unwrap()
                .status,
            Status::Unknown
        );
    }

    #[test]
    fn blocked_p2p_radio_is_not_masked_by_unrelated_unblocked_card() {
        let mut host = healthy_host();
        host.set(
            "rfkill",
            &["--noheadings", "--raw", "--output", "TYPE,DEVICE,SOFT,HARD"],
            State::Success,
            "wlan phy0 blocked unblocked\nwlan phy1 unblocked unblocked\n",
        );
        assert_eq!(
            collect(&host, "linux", "x86_64").assessment,
            Assessment::Blocked
        );
    }

    #[test]
    fn raw_command_errors_and_addresses_are_not_exported() {
        let mut host = healthy_host();
        host.commands.insert(
            "iw list".into(),
            Output {
                state: State::Nonzero,
                stdout: "SSID=secret-school MAC=00:11:22:33:44:55".into(),
                stderr: "private-machine-name permission denied".into(),
            },
        );
        let report = collect(&host, "linux", "x86_64");
        let json = serde_json::to_string(&report).unwrap();
        assert!(!json.contains("secret-school"));
        assert!(!json.contains("00:11:22:33:44:55"));
        assert!(!json.contains("private-machine-name"));
        assert_eq!(report.assessment, Assessment::Incomplete);
    }

    #[test]
    fn missing_commands_and_permission_errors_never_mean_no_wifi_support() {
        let mut host = linux_host();
        for state in [
            State::Missing,
            State::Nonzero,
            State::Timeout,
            State::Truncated,
        ] {
            host.set("iw", &["list"], state, "");
            let report = collect(&host, "linux", "x86_64");
            assert_eq!(report.assessment, Assessment::Incomplete);
            assert_eq!(
                report
                    .checks
                    .iter()
                    .find(|c| c.id == "wifi_p2p")
                    .unwrap()
                    .status,
                Status::Unknown
            );
        }
    }

    #[test]
    fn confirmed_adapter_without_p2p_is_a_blocker() {
        let mut host = linux_host();
        host.set(
            "iw",
            &["list"],
            State::Success,
            "Wiphy phy0\n Supported interface modes:\n  * managed\n Band 1:\n",
        );
        assert_eq!(
            collect(&host, "linux", "x86_64").assessment,
            Assessment::Blocked
        );
    }

    #[test]
    fn unsupported_host_does_not_execute_any_linux_commands() {
        struct NoCommands;
        impl Runner for NoCommands {
            fn run(&self, _: &str, _: &[&str]) -> Output {
                panic!("must not run");
            }
        }
        impl Host for NoCommands {
            fn read(&self, _: &str) -> Option<String> {
                panic!("must not read");
            }
            fn env(&self, _: &str) -> Option<String> {
                panic!("must not read");
            }
            fn link_name(&self, _: &str) -> Option<String> {
                panic!("must not read");
            }
        }
        assert_eq!(
            collect(&NoCommands, "macos", "aarch64").assessment,
            Assessment::Blocked
        );
    }

    #[test]
    fn p2p_support_on_a_complete_radio_wins_over_incomplete_other_radio() {
        let mut host = linux_host();
        host.set(
            "iw",
            &["list"],
            State::Success,
            &format!(
                "{}\nWiphy phy1\n",
                include_str!("../tests/fixtures/iw-supported.txt")
            ),
        );
        let report = collect(&host, "linux", "x86_64");
        assert_eq!(
            report
                .checks
                .iter()
                .find(|c| c.id == "wifi_p2p")
                .unwrap()
                .status,
            Status::Pass
        );
    }

    #[test]
    fn only_supported_distribution_pairs_allow_repairs() {
        for (id, version, eligible) in [
            ("debian", "12", true),
            ("debian", "12.15", true),
            ("debian", "13", true),
            ("debian", "13.1", true),
            ("pardus", "23.5", true),
            ("pardus", "25.2", true),
            ("debian", "23", false),
            ("pardus", "12", false),
            ("ubuntu", "12", false),
            ("debian", "13.testing", false),
            ("debian", "14", false),
            ("debian", "", false),
        ] {
            let mut h = healthy_host();
            h.files.insert(
                "/etc/os-release".into(),
                format!("ID={id}\nVERSION_ID=\"{version}\"\n"),
            );
            h.set("nmcli", &["radio", "wifi"], State::Success, "disabled");
            h.set(
                "rfkill",
                &["--noheadings", "--raw", "--output", "TYPE,DEVICE,SOFT,HARD"],
                State::Success,
                "wlan phy0 blocked unblocked",
            );
            let report = collect(&h, "linux", "x86_64");
            assert_eq!(
                crate::repair::Plan::from_report(&report).steps().len(),
                usize::from(eligible),
                "{id} {version}"
            );
        }
    }

    #[test]
    fn pardus_23_busy_radio_is_not_repaired() {
        let mut h = healthy_host();
        h.files.insert(
            "/etc/os-release".into(),
            "ID=pardus\nVERSION_ID=23.5".into(),
        );
        h.set(
            "nmcli",
            &["-t", "-f", "DEVICE,TYPE,STATE", "device", "status"],
            State::Success,
            "wlan0:wifi:connected",
        );
        let report = collect(&h, "linux", "x86_64");
        assert!(report
            .checks
            .iter()
            .any(|c| c.id == "distribution" && c.status == Status::Pass));
        assert!(report
            .checks
            .iter()
            .any(|c| c.id == "wifi_idle" && c.status == Status::Unknown && !c.required));
        assert!(crate::repair::Plan::from_report(&report).steps().is_empty());
    }

    #[test]
    fn idle_but_blocked_radio_does_not_mask_busy_radio() {
        let mut h = healthy_host();
        let radio = include_str!("../tests/fixtures/iw-supported.txt");
        h.set(
            "iw",
            &["list"],
            State::Success,
            &format!("{radio}\n{}", radio.replace("phy0", "phy1")),
        );
        h.set(
            "rfkill",
            &["--noheadings", "--raw", "--output", "TYPE,DEVICE,SOFT,HARD"],
            State::Success,
            "wlan phy0 blocked blocked\nwlan phy1 unblocked unblocked",
        );
        h.files
            .insert("/sys/class/net/wlan1/phy80211".into(), "phy1".into());
        h.set(
            "nmcli",
            &["-t", "-f", "DEVICE,TYPE,STATE", "device", "status"],
            State::Success,
            "wlan0:wifi:disconnected\nwlan1:wifi:connected",
        );
        let r = collect(&h, "linux", "x86_64");
        assert!(r
            .checks
            .iter()
            .any(|c| c.id == "wifi_idle" && c.status == Status::Unknown && !c.required));
    }
    #[test]
    fn only_soft_block_with_disabled_wifi_is_repairable() {
        let mut h = healthy_host();
        h.set("nmcli", &["radio", "wifi"], State::Success, "disabled");
        for (line, count) in [
            ("wlan phy0 blocked blocked", 0),
            ("wlan phy0 blocked unblocked", 1),
            ("wlan phy0 unblocked unblocked", 0),
        ] {
            h.set(
                "rfkill",
                &["--noheadings", "--raw", "--output", "TYPE,DEVICE,SOFT,HARD"],
                State::Success,
                line,
            );
            let r = collect(&h, "linux", "x86_64");
            assert_eq!(crate::repair::Plan::from_report(&r).steps().len(), count);
        }
    }
}
