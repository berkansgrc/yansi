//! Inspect, reserve, prepare and restore a single unused wireless radio.
use super::linux::{command, error};
use crate::protocol::valid_interface;
use pardus_cast_core::wifi::iw_radios;
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Only one receiver can own a radio at a time. /run is root-owned.
pub fn reserve() -> io::Result<File> {
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open("/run/yansi-receiver.lock")?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(error(
            "Başka bir Yansı alıcısı çalışıyor. Önce açık oturumu kapatın.",
        ));
    }
    Ok(file)
}

fn valid_phy(name: &str) -> bool {
    name.strip_prefix("phy")
        .is_some_and(|index| !index.is_empty() && index.bytes().all(|c| c.is_ascii_digit()))
}

pub(super) fn phy_name(interface: &str) -> io::Result<String> {
    fs::read_link(format!("/sys/class/net/{interface}/phy80211"))?
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .filter(|name| valid_phy(name))
        .ok_or_else(|| error("Wi-Fi fiziksel kartı doğrulanamadı"))
}

pub fn wifi_names() -> io::Result<Vec<String>> {
    let mut names: Vec<_> = fs::read_dir("/sys/class/net")?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| valid_interface(name) && phy_name(name).is_ok())
        .collect();
    names.sort();
    Ok(names)
}

fn nm_state(interface: &str) -> io::Result<u8> {
    command(
        "nmcli",
        &[
            "--wait",
            "5",
            "-g",
            "GENERAL.STATE",
            "device",
            "show",
            interface,
        ],
    )?
    .split_whitespace()
    .next()
    .and_then(|value| value.parse().ok())
    .ok_or_else(|| error("NetworkManager kart durumu okunamadı."))
}

fn set_managed(interface: &str, managed: bool) -> io::Result<()> {
    command(
        "nmcli",
        &[
            "--wait",
            "5",
            "device",
            "set",
            interface,
            "managed",
            if managed { "yes" } else { "no" },
        ],
    )?;
    Ok(())
}

fn set_link(interface: &str, up: bool) -> io::Result<()> {
    command(
        "ip",
        &[
            "link",
            "set",
            "dev",
            interface,
            if up { "up" } else { "down" },
        ],
    )?;
    Ok(())
}

/// A disconnected managed station can also have NM's P2P discovery device.
/// A group interface, AP, second station, or an unrecognized interface is never eligible.
fn radio_is_idle(text: &str, phy: &str, interface: &str, allow_discovery: bool) -> bool {
    let mut on_phy = false;
    let mut interfaces = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(index) = line.strip_prefix("phy#") {
            on_phy = phy == format!("phy{index}");
        } else if on_phy {
            if let Some(name) = line.strip_prefix("Interface ") {
                interfaces.push((Some(name), None));
            } else if line.starts_with("Unnamed/non-netdev interface") {
                interfaces.push((None, None));
            } else if let Some(kind) = line.strip_prefix("type ") {
                if let Some(last) = interfaces.last_mut() {
                    last.1 = Some(kind);
                }
            }
        }
    }
    let station = (Some(interface), Some("managed"));
    interfaces.iter().filter(|entry| **entry == station).count() == 1
        && interfaces
            .iter()
            .all(|entry| *entry == station || (allow_discovery && entry.1 == Some("P2P-device")))
}

fn link_snapshot(interface: &str, allow_link_local: bool) -> io::Result<bool> {
    let text = command("ip", &["-j", "addr", "show", "dev", interface])?;
    parse_link_snapshot(&text, allow_link_local)
}

fn parse_link_snapshot(text: &str, allow_link_local: bool) -> io::Result<bool> {
    let json: Value = serde_json::from_str(text).map_err(|_| error("IP envanteri okunamadı."))?;
    let entries = json
        .as_array()
        .filter(|entries| entries.len() == 1)
        .ok_or_else(|| error("Kartın IP durumu doğrulanamadı."))?;
    let addresses = entries[0]["addr_info"]
        .as_array()
        .ok_or_else(|| error("Kartın IP adresleri doğrulanamadı."))?;
    let unused = addresses.iter().all(|address| {
        allow_link_local && address["family"] == "inet6" && address["scope"] == "link"
    });
    if !unused {
        return Err(error(
            "Kartta IP adresi mevcut; aktif ağ bağlantısı korunuyor.",
        ));
    }
    let flags = entries[0]["flags"]
        .as_array()
        .ok_or_else(|| error("Kartın bağlantı durumu doğrulanamadı."))?;
    Ok(flags.iter().any(|flag| flag == "UP"))
}

fn disconnected(interface: &str) -> io::Result<()> {
    if command("iw", &["dev", interface, "link"])?.trim() != "Not connected." {
        return Err(error("Wi-Fi kartı bir ağa bağlı; bağlantıya dokunulmadı."));
    }
    Ok(())
}

fn valid_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

pub(super) fn current_uuid(interface: &str) -> io::Result<String> {
    let uuid = command(
        "nmcli",
        &["-g", "GENERAL.CON-UUID", "device", "show", interface],
    )?;
    if !valid_uuid(uuid.trim()) {
        return Err(error("Etkin Wi-Fi profili doğrulanamadı."));
    }
    Ok(uuid.trim().to_owned())
}

fn station_profile(interface: &str) -> io::Result<String> {
    let uuid = current_uuid(interface)?;
    let mode = command(
        "nmcli",
        &[
            "-g",
            "802-11-wireless.mode",
            "connection",
            "show",
            "uuid",
            &uuid,
        ],
    )?;
    if mode.trim() != "infrastructure"
        || Path::new(&format!("/sys/class/net/{interface}/master")).exists()
        || !command("iw", &["dev", interface, "link"])?
            .trim_start()
            .starts_with("Connected to ")
    {
        return Err(error(
            "Yalnızca normal Wi-Fi istemci bağlantıları geçici olarak ayrılabilir.",
        ));
    }
    Ok(uuid)
}

fn reconnect(interface: &str, uuid: &str) -> io::Result<()> {
    reconnect_with(
        uuid,
        || nm_state(interface),
        || current_uuid(interface),
        || {
            command(
                "nmcli",
                &[
                    "--wait",
                    "25",
                    "connection",
                    "up",
                    "uuid",
                    uuid,
                    "ifname",
                    interface,
                ],
            )
            .map(|_| ())
        },
    )
}

fn reconnect_with(
    uuid: &str,
    mut state: impl FnMut() -> io::Result<u8>,
    active: impl Fn() -> io::Result<String>,
    activate: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        match state()? {
            100 if active()? == uuid => return Ok(()),
            30 => {
                activate()?;
                if state()? == 100 && active()? == uuid {
                    return Ok(());
                }
                break;
            }
            10 | 20 | 40..=90 | 110 | 120 if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(200));
            }
            _ => break,
        }
    }
    Err(error("Önceki ağ doğrulanamadı. Mevcut bağlantı korundu."))
}

#[derive(PartialEq)]
struct Candidate {
    interface: String,
    phy: String,
    managed: bool,
    up: bool,
    profile: Option<String>,
}

impl Candidate {
    fn inspect(interface: &str) -> io::Result<Self> {
        let phy = phy_name(interface)?;
        let state = nm_state(interface)?;
        let managed =
            match state {
                10 => false,
                30 | 100 => true,
                _ => return Err(error(
                    "Kart boşta değil veya kablosuz bağlantıya hazır değil; aktif ağ korunuyor.",
                )),
            };
        let info = command("iw", &["phy", &phy, "info"])?;
        if !iw_radios(&info)
            .iter()
            .any(|radio| radio.name == phy && radio.supports_p2p())
        {
            return Err(error(
                "Kartın Wi-Fi Direct P2P-client ve P2P-GO desteği doğrulanamadı.",
            ));
        }
        let rfkill = command(
            "rfkill",
            &["--noheadings", "--raw", "--output", "TYPE,DEVICE,SOFT,HARD"],
        )?;
        if rfkill.lines().any(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            matches!(fields.as_slice(), ["wlan", name, soft, hard] if *name == phy && (*soft == "blocked" || *hard == "blocked"))
        }) {
            return Err(error("Wi-Fi kartı engelli. Kablosuz özelliğini sistem ayarından açın."));
        }
        if !radio_is_idle(&command("iw", &["dev"])?, &phy, interface, managed) {
            return Err(error(
                "Aynı fiziksel Wi-Fi kartında başka bir bağlantı veya arayüz var.",
            ));
        }
        let (profile, up) = if state == 100 {
            (Some(station_profile(interface)?), true)
        } else {
            disconnected(interface)?;
            (None, link_snapshot(interface, managed)?)
        };
        if !managed && Path::new(&format!("/run/wpa_supplicant/{interface}")).exists() {
            return Err(error(
                "Kart başka bir wpa_supplicant süreci tarafından yönetiliyor.",
            ));
        }
        Ok(Self {
            interface: interface.into(),
            phy,
            managed,
            profile,
            up,
        })
    }
}

/// The original settings survive a killed receiver here. /run is root-owned and
/// cleared on boot, and the kernel does not reuse a phy number until then.
const RECORDS: &str = "/run";
const RECORD_PREFIX: &str = "yansi-adapter-";

fn record_path(dir: &Path, phy: &str) -> PathBuf {
    dir.join(format!("{RECORD_PREFIX}{phy}"))
}

fn save_record(dir: &Path, original: &Candidate) -> io::Result<()> {
    let data = json!({
        "interface": original.interface,
        "managed": original.managed,
        "up": original.up,
        "profile": original.profile,
    });
    // Rename so an interrupted write never leaves a partial record.
    let staged = dir.join("yansi-adapter.tmp");
    use std::io::Write;
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&staged)?;
    file.write_all(data.to_string().as_bytes())?;
    fs::rename(&staged, record_path(dir, &original.phy))
}

fn load_records(dir: &Path) -> io::Result<Vec<Candidate>> {
    let mut records = Vec::new();
    for entry in fs::read_dir(dir)?.filter_map(Result::ok) {
        let name = entry.file_name();
        let Some(phy) = name
            .to_str()
            .and_then(|name| name.strip_prefix(RECORD_PREFIX))
            .filter(|phy| valid_phy(phy))
        else {
            continue;
        };
        let data: Value = serde_json::from_slice(&fs::read(entry.path())?).unwrap_or_default();
        match (
            data["interface"].as_str().filter(|s| valid_interface(s)),
            data["managed"].as_bool(),
            data["up"].as_bool(),
        ) {
            (Some(interface), Some(managed), Some(up)) => records.push(Candidate {
                interface: interface.into(),
                phy: phy.into(),
                profile: data["profile"]
                    .as_str()
                    .filter(|s| managed && valid_uuid(s))
                    .map(str::to_owned),
                managed,
                up,
            }),
            _ => fs::remove_file(entry.path())?,
        }
    }
    Ok(records)
}

/// Give back radios whose receiver was killed before it could restore them.
pub fn restore_interrupted() {
    let records = match load_records(Path::new(RECORDS)) {
        Ok(records) => records,
        Err(e) => {
            eprintln!("Önceki Wi-Fi ayarı okunamadı: {e}");
            return;
        }
    };
    for original in records {
        let mut adapter = PreparedAdapter {
            original,
            changed: true,
        };
        match adapter.restore() {
            Ok(()) => {
                println!("Wi-Fi kartı geri yüklendi: {}.", adapter.interface());
                // NM reports 20 (unavailable) until it has initialized the returned adapter.
                let deadline = Instant::now() + Duration::from_secs(5);
                while adapter.original.managed
                    && !nm_state(adapter.interface()).is_ok_and(|state| state >= 30)
                    && Instant::now() < deadline
                {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            Err(e) => {
                eprintln!("Wi-Fi kartı {} geri yüklenemedi: {e}", adapter.interface());
                // Do not retry in Drop. An unplugged adapter has nothing left to restore.
                adapter.changed = false;
                if !Path::new(&format!("/sys/class/ieee80211/{}", adapter.phy())).exists() {
                    adapter.forget();
                }
            }
        }
    }
}

pub struct PreparedAdapter {
    original: Candidate,
    changed: bool,
}

impl PreparedAdapter {
    pub fn interface(&self) -> &str {
        &self.original.interface
    }
    pub fn phy(&self) -> &str {
        &self.original.phy
    }

    /// Record the original settings before the first change to the adapter.
    fn mark_changed(&mut self) -> io::Result<()> {
        if !self.changed {
            save_record(Path::new(RECORDS), &self.original)?;
            self.changed = true;
        }
        Ok(())
    }

    fn forget(&self) {
        if let Err(e) = fs::remove_file(record_path(Path::new(RECORDS), self.phy())) {
            eprintln!("Wi-Fi kartı kaydı silinemedi: {e}");
        }
    }

    fn prepare(&mut self, stopped: &impl Fn() -> bool) -> io::Result<()> {
        let interface = self.interface().to_owned();
        // Recheck immediately before changing management, in case NM connected since discovery.
        if Candidate::inspect(&interface)? != self.original {
            return Err(error(
                "Wi-Fi kartı veya ağ değişti. Lütfen yeniden başlatın.",
            ));
        }
        if let Some(uuid) = self.original.profile.clone() {
            if nm_state(&interface)? != 100 || current_uuid(&interface)? != uuid || stopped() {
                return Err(error("Wi-Fi bağlantısı değişti veya işlem iptal edildi."));
            }
            self.mark_changed()?;
            command(
                "nmcli",
                &["--wait", "8", "device", "disconnect", &interface],
            )?;
            let idle = Candidate::inspect(&interface)?;
            if idle.phy != self.original.phy || !idle.managed || idle.profile.is_some() {
                return Err(error("Kart serbest bırakılamadı."));
            }
        }
        if self.original.managed {
            if nm_state(&interface)? != 30 {
                return Err(error("Kart başka bir bağlantı için kullanılmaya başladı."));
            }
            disconnected(&interface)?;
            self.mark_changed()?;
            set_managed(&interface, false)?;
        }
        // NM can take a moment to remove its control socket and P2P device.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let released = nm_state(&interface)? == 10
                && radio_is_idle(&command("iw", &["dev"])?, self.phy(), &interface, false)
                && !Path::new(&format!("/run/wpa_supplicant/{interface}")).exists();
            if released {
                break;
            }
            if Instant::now() >= deadline {
                return Err(error(
                    "Wi-Fi kartı ağ yöneticisinden ayrılamadı; ayarlar geri yükleniyor.",
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        disconnected(&interface)?;
        link_snapshot(&interface, self.original.managed)?;
        self.mark_changed()?;
        set_link(&interface, false)?;
        link_snapshot(&interface, false)?;
        Ok(())
    }

    /// Called after the receiver's namespace and supplicant have been dropped.
    pub fn restore(&mut self) -> io::Result<()> {
        if !self.changed {
            return Ok(());
        }
        let interface = self.restore_settings()?;
        let result = match &self.original.profile {
            Some(uuid) => reconnect(&interface, uuid).map_err(|_| error("Önceki Wi-Fi ağına otomatik bağlanılamadı. Ağ menüsünden bağlantıyı kontrol edin.")),
            None => Ok(()),
        };
        // Once NM owns the radio, never replay an old profile on a later session.
        self.changed = false;
        self.forget();
        result
    }

    fn restore_settings(&self) -> io::Result<String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let interface = loop {
            if phy_name(self.interface()).ok().as_deref() == Some(self.phy()) {
                break self.interface().to_owned();
            }
            let matching: Vec<_> = wifi_names()?
                .into_iter()
                .filter(|name| phy_name(name).ok().as_deref() == Some(self.phy()))
                .collect();
            if matching.len() == 1 {
                break matching[0].clone();
            }
            if Instant::now() >= deadline {
                return Err(error(
                    "Wi-Fi kartı sisteme geri dönmedi. Ağ ayarlarını kontrol edin.",
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        // NM may need a moment to rediscover the radio after namespace removal.
        let deadline = Instant::now() + Duration::from_secs(5);
        let state = loop {
            match nm_state(&interface) {
                Ok(state) => break state,
                Err(reason) if Instant::now() >= deadline => return Err(reason),
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        };
        // A managed card may already have been rediscovered and restored by NM.
        // Never interfere with a connection that appeared in the meantime.
        if state != 10 {
            if self.original.managed {
                return Ok(interface);
            }
            if state != 30
                || disconnected(&interface).is_err()
                || link_snapshot(&interface, true).is_err()
            {
                return Err(error("Wi-Fi kartı başka bir bağlantı için kullanılıyor; önceki yönetim ayarı geri yüklenemedi."));
            }
            set_managed(&interface, false)?;
        }
        // Resume the previous management policy even if restoring link flags fails.
        let link = set_link(&interface, self.original.up);
        let management = if self.original.managed {
            set_managed(&interface, true)
        } else {
            Ok(())
        };
        link.and(management)?;
        Ok(interface)
    }
}

impl Drop for PreparedAdapter {
    fn drop(&mut self) {
        if let Err(error) = self.restore() {
            eprintln!("Wi-Fi kartı geri yüklenemedi: {error}");
        }
    }
}

pub fn select(
    request: &str,
    stopped: impl Fn() -> bool,
    mut shared: impl FnMut(&str, &str, &str) -> io::Result<bool>,
    consent: impl Fn(&str) -> bool,
) -> io::Result<Option<PreparedAdapter>> {
    let names = if request == "auto" {
        wifi_names()?
    } else {
        vec![request.into()]
    };
    if names.is_empty() {
        return Err(error(
            "Wi-Fi kartı bulunamadı. Wi-Fi Direct destekli bir adaptör takın.",
        ));
    }
    let mut failures = Vec::new();
    let mut candidates = Vec::new();
    for name in names {
        if stopped() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Hazırlık durduruldu.",
            ));
        }
        match Candidate::inspect(&name) {
            Ok(candidate) => candidates.push(candidate),
            Err(reason) => failures.push(format!("{name}: {reason}")),
        }
    }
    // Prefer a radio already outside NetworkManager control.
    candidates.sort_by_key(|c| (c.profile.is_some(), c.managed));
    // Try every connected candidate without disconnecting anything. Do not
    // offer the destructive fallback before exhausting the safe alternatives.
    let mut busy = Vec::new();
    for candidate in candidates {
        if let Some(uuid) = &candidate.profile {
            if stopped() {
                return Ok(None);
            }
            if shared(&candidate.interface, &candidate.phy, uuid)? {
                return Ok(None);
            }
            busy.push(candidate);
            continue;
        }
        if stopped() {
            return Ok(None);
        }
        let mut adapter = PreparedAdapter {
            original: candidate,
            changed: false,
        };
        match adapter.prepare(&stopped) {
            Ok(()) => return Ok(Some(adapter)),
            Err(reason) => {
                adapter.restore()?;
                failures.push(format!("{}: {reason}", adapter.interface()));
            }
        }
    }
    if let Some(candidate) = busy.into_iter().next() {
        if Candidate::inspect(&candidate.interface)? != candidate {
            return Err(error("Wi-Fi bağlantısı değişti. Lütfen yeniden deneyin."));
        }
        if stopped() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Hazırlık durduruldu.",
            ));
        }
        if !consent(&candidate.interface) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Wi-Fi bağlantısı korunuyor. Geçici kesinti için Yansı arayüzünden onay verin.",
            ));
        }
        let mut adapter = PreparedAdapter {
            original: candidate,
            changed: false,
        };
        match adapter.prepare(&stopped) {
            Ok(()) => return Ok(Some(adapter)),
            Err(reason) => {
                adapter.restore()?;
                return Err(reason);
            }
        }
    }
    Err(error(format!(
        "Kullanılmayan uyumlu Wi-Fi kartı bulunamadı.\n{}",
        failures.join("\n")
    )))
}

#[cfg(test)]
mod tests {
    use super::{
        load_records, parse_link_snapshot, radio_is_idle, record_path, save_record, Candidate,
    };
    use std::fs;

    #[test]
    fn reconnect_verifies_original_profile_and_leaves_new_connections_alone() {
        let uuid = "01020304-1234-1234-1234-0123456789ab";
        assert!(super::valid_uuid(uuid));
        assert!(!super::valid_uuid("--invalid"));
        let mut states = [20, 30, 100].into_iter();
        let mut attempted = false;
        super::reconnect_with(
            uuid,
            || Ok(states.next().unwrap()),
            || Ok(uuid.into()),
            || {
                attempted = true;
                Ok(())
            },
        )
        .unwrap();
        assert!(attempted);
        super::reconnect_with(uuid, || Ok(100), || Ok(uuid.into()), || panic!()).unwrap();
        assert!(
            super::reconnect_with(uuid, || Ok(100), || Ok("other".into()), || panic!()).is_err()
        );
        assert!(super::reconnect_with(
            uuid,
            || Ok(30),
            || panic!(),
            || Err(super::error("unavailable"))
        )
        .is_err());
    }

    #[test]
    fn records_survive_and_damaged_ones_are_discarded() {
        let dir = std::env::temp_dir().join(format!("yansi-records-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let original = Candidate {
            interface: "wlan1".into(),
            phy: "phy3".into(),
            managed: true,
            up: false,
            profile: Some("01020304-1234-1234-1234-0123456789ab".into()),
        };
        save_record(&dir, &original).unwrap();
        fs::write(record_path(&dir, "phy4"), "{").unwrap();
        fs::write(
            record_path(&dir, "phy5"),
            r#"{"interface":"../x","managed":true,"up":true}"#,
        )
        .unwrap();
        fs::write(dir.join("yansi-adapter-other"), "keep").unwrap();
        let records = load_records(&dir).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].interface, "wlan1");
        assert_eq!(records[0].profile, original.profile);
        assert_eq!(records[0].phy, "phy3");
        assert!(records[0].managed && !records[0].up);
        assert!(!record_path(&dir, "phy4").exists());
        assert!(!record_path(&dir, "phy5").exists());
        assert!(dir.join("yansi-adapter-other").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_own_idle_station_and_managed_discovery_device_are_eligible() {
        let station = "phy#1\n Interface wlan1\n  type managed\n";
        let discovery = " Unnamed/non-netdev interface\n  type P2P-device\n";
        let group = " Interface p2p-wlan1-0\n  type P2P-GO\n";
        assert!(radio_is_idle(station, "phy1", "wlan1", false));
        assert!(radio_is_idle(
            &format!("{station}{discovery}"),
            "phy1",
            "wlan1",
            true
        ));
        assert!(!radio_is_idle(
            &format!("{station}{discovery}"),
            "phy1",
            "wlan1",
            false
        ));
        assert!(!radio_is_idle(
            &format!("{station}{group}"),
            "phy1",
            "wlan1",
            true
        ));
        assert!(!radio_is_idle(station, "phy2", "wlan1", true));
        assert!(radio_is_idle(
            &format!("{station}phy#2\n Interface wlan0\n  type managed\n"),
            "phy1",
            "wlan1",
            false
        ));
    }

    #[test]
    fn an_ip_address_is_never_cleared_to_make_a_radio_available() {
        let empty = r#"[{"flags":["UP","BROADCAST"],"addr_info":[]}]"#;
        assert!(parse_link_snapshot(empty, false).unwrap());
        let link_local = r#"[{"flags":["UP"],"addr_info":[{"family":"inet6","scope":"link"}]}]"#;
        assert!(parse_link_snapshot(link_local, true).is_ok());
        assert!(parse_link_snapshot(link_local, false).is_err());
        let active = r#"[{"flags":["UP"],"addr_info":[{"family":"inet","scope":"global"}]}]"#;
        assert!(parse_link_snapshot(active, true).is_err());
        assert!(parse_link_snapshot("[]", true).is_err());
        assert!(parse_link_snapshot("invalid", true).is_err());
    }
}
