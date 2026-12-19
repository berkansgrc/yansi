//! Inspect, reserve, prepare and restore a single unused wireless radio.
use super::linux::{command, error};
use crate::protocol::valid_interface;
use pardus_cast_core::wifi::iw_radios;
use serde_json::Value;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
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

fn phy_name(interface: &str) -> io::Result<String> {
    fs::read_link(format!("/sys/class/net/{interface}/phy80211"))?
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .filter(|name| {
            name.starts_with("phy")
                && name.len() > 3
                && name[3..].bytes().all(|c| c.is_ascii_digit())
        })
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

struct Candidate {
    interface: String,
    phy: String,
    managed: bool,
    up: bool,
}

impl Candidate {
    fn inspect(interface: &str) -> io::Result<Self> {
        let phy = phy_name(interface)?;
        let state = nm_state(interface)?;
        let managed =
            match state {
                10 => false,
                30 => true,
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
        disconnected(interface)?;
        let up = link_snapshot(interface, managed)?;
        if !managed && Path::new(&format!("/run/wpa_supplicant/{interface}")).exists() {
            return Err(error(
                "Kart başka bir wpa_supplicant süreci tarafından yönetiliyor.",
            ));
        }
        Ok(Self {
            interface: interface.into(),
            phy,
            managed,
            up,
        })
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

    fn prepare(&mut self) -> io::Result<()> {
        let interface = self.interface().to_owned();
        // Recheck immediately before changing management, in case NM connected since discovery.
        self.original = Candidate::inspect(&interface)?;
        if self.original.managed {
            if nm_state(&interface)? != 30 {
                return Err(error("Kart başka bir bağlantı için kullanılmaya başladı."));
            }
            disconnected(&interface)?;
            self.changed = true;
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
        self.changed = true;
        set_link(&interface, false)?;
        link_snapshot(&interface, false)?;
        Ok(())
    }

    /// Called after the receiver's namespace and supplicant have been dropped.
    pub fn restore(&mut self) -> io::Result<()> {
        if !self.changed {
            return Ok(());
        }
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
                self.changed = false;
                return Ok(());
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
        self.changed = false;
        Ok(())
    }
}

impl Drop for PreparedAdapter {
    fn drop(&mut self) {
        if let Err(error) = self.restore() {
            eprintln!("Wi-Fi kartı geri yüklenemedi: {error}");
        }
    }
}

pub fn select(request: &str, stopped: impl Fn() -> bool) -> io::Result<PreparedAdapter> {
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
    candidates.sort_by_key(|candidate| candidate.managed);
    for candidate in candidates {
        if stopped() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Hazırlık durduruldu.",
            ));
        }
        let mut adapter = PreparedAdapter {
            original: candidate,
            changed: false,
        };
        match adapter.prepare() {
            Ok(()) => return Ok(adapter),
            Err(reason) => {
                adapter.restore()?;
                failures.push(format!("{}: {reason}", adapter.interface()));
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
    use super::{parse_link_snapshot, radio_is_idle};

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
