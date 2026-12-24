//! Borrow the system supplicant's P2P control interface, never its station.
use super::*;
use crate::protocol::valid_interface;
use pardus_cast_core::wifi::iw_radios;
use serde_json::{json, Value};
use std::os::unix::fs::MetadataExt;

struct Station<'a> {
    interface: &'a str,
    phy: &'a str,
    uuid: &'a str,
    frequency: Option<u32>,
}

fn frequency(link: &str) -> io::Result<u32> {
    link.lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("freq:")?
                .trim()
                .parse::<u32>()
                .ok()
        })
        .filter(|f| (2400..=5900).contains(f))
        .ok_or_else(|| error("Wi-Fi kanalı doğrulanamadı."))
}

fn separate_group(flags: &str) -> bool {
    flags.lines().any(|f| {
        matches!(
            f.trim(),
            "P2P_CONCURRENT" | "P2P_DEDICATED_INTERFACE" | "P2P_MGMT_AND_NON_P2P"
        )
    })
}

impl Station<'_> {
    fn check(&self) -> io::Result<()> {
        if adapter::phy_name(self.interface)? != self.phy
            || adapter::current_uuid(self.interface)? != self.uuid
        {
            return Err(error("Etkin Wi-Fi ağı değişti."));
        }
        if let Some(frequency_mhz) = self.frequency {
            if frequency(&command("iw", &["dev", self.interface, "link"])?)? != frequency_mhz {
                return Err(error("Wi-Fi kanalı değişti."));
            }
        }
        Ok(())
    }
}

// Keep the state used to undo just our own operations. Never terminate the
// system daemon, flush its peers, or issue a wildcard group removal.
pub(super) struct Shared<'a> {
    ctrl: Control,
    station: Station<'a>,
    original_name: String,
    requested_name: &'a str,
    enable_display: bool,
    finding: bool,
    pending: Option<String>,
    negotiated: bool,
    group: Option<String>,
    record: PathBuf,
    socket_inode: u64,
    dedicated: bool,
}

impl<'a> Shared<'a> {
    fn save(&self) -> io::Result<()> {
        let index = self.group.as_ref().and_then(|group| ifindex(group).ok());
        let record = json!({"name":self.requested_name, "previous":self.original_name,
            "enable":self.enable_display,"phy":self.station.phy,"interface":self.station.interface,
            "group":self.group,"index":index,"inode":self.socket_inode,"dedicated":self.dedicated});
        let tmp = self.record.with_extension("tmp");
        fs::write(&tmp, record.to_string())?;
        fs::rename(tmp, &self.record)
    }
    fn start(
        interface: &'a str,
        phy: &'a str,
        uuid: &'a str,
        name: &'a str,
        runtime: &Runtime,
    ) -> io::Result<(Self, Control)> {
        let dedicated = format!("/run/wpa_supplicant/p2p-dev-{interface}");
        let discovery = Path::new(&dedicated).exists();
        let path = if discovery {
            dedicated
        } else {
            format!("/run/wpa_supplicant/{interface}")
        };
        let info = command("iw", &["phy", phy, "info"])?;
        let channels = iw_radios(&info)
            .iter()
            .find(|r| r.name == phy)
            .and_then(|r| r.concurrent_channels(discovery))
            .ok_or_else(|| error("Sürücü aynı anda Wi-Fi ve P2P grubu bildirmiyor."))?;
        let station = Station {
            interface,
            phy,
            uuid,
            frequency: if channels == 1 {
                Some(frequency(&command("iw", &["dev", interface, "link"])?)?)
            } else {
                None
            },
        };
        station.check()?;
        let ctrl = Control::connect(&runtime.path("shared"), &path)?;
        if ctrl.query("GET p2p_no_group_iface")? != "0"
            || !separate_group(&ctrl.query("DRIVER_FLAGS")?)
            || (!discovery
                && !ctrl
                    .query("STATUS")?
                    .lines()
                    .any(|s| s == "wpa_state=COMPLETED"))
        {
            return Err(error("Ayrı Wi-Fi Direct arayüzü doğrulanamadı."));
        }
        let enable_display = match ctrl.query("GET wifi_display")?.as_str() {
            "0" => true,
            "1" => false,
            _ => return Err(error("Wi-Fi Display desteklenmiyor.")),
        };
        if !ctrl.query("WFD_SUBELEM_GET all")?.is_empty() {
            return Err(error(
                "Wi-Fi Display başka bir uygulama tarafından kullanılıyor.",
            ));
        }
        let original_name = match ctrl.query("GET device_name")?.as_str() {
            "FAIL" => String::new(), // unset, restored as an empty value
            value if value.len() <= 32 && !value.chars().any(char::is_control) => value.into(),
            _ => return Err(error("Önceki cihaz adı okunamadı.")),
        };
        let monitor = Control::connect(&runtime.path("shared-events"), &path)?;
        monitor.ok("ATTACH")?;
        monitor
            .0
            .set_read_timeout(Some(Duration::from_millis(250)))?;
        let session = Self {
            ctrl,
            station,
            original_name,
            requested_name: name,
            enable_display,
            finding: false,
            pending: None,
            negotiated: false,
            group: None,
            record: runtime.0.join("shared.json"),
            socket_inode: fs::metadata(&path)?.ino(),
            dedicated: discovery,
        };
        session.save()?;
        if session.enable_display {
            session.ctrl.ok("SET wifi_display 1")?;
        }
        session.ctrl.ok(&format!("SET device_name {name}"))?;
        session.ctrl.ok(WFD_SINK)?;
        Ok((session, monitor))
    }
}

fn ifindex(group: &str) -> io::Result<u32> {
    fs::read_to_string(format!("/sys/class/net/{group}/ifindex"))?
        .trim()
        .parse()
        .map_err(|_| error("Grup numarası okunamadı."))
}

fn is_sink(value: &str) -> bool {
    WFD_SINK.strip_prefix("WFD_SUBELEM_SET 0 ") == Some(value)
}

// Only replay the cleanup while the original daemon and our advertisement
// still exist. Do not remove a replacement group with a recycled name.
pub(crate) fn recover(dir: &Path) -> io::Result<()> {
    let record = dir.join("shared.json");
    let meta = fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.uid() != 0 || meta.mode() & 0o077 != 0 || !record.is_file() {
        return Ok(());
    }
    let data: Value = serde_json::from_slice(&fs::read(&record)?)?;
    let field = |key: &str| {
        data[key]
            .as_str()
            .ok_or_else(|| error("Eksik kurtarma kaydı."))
    };
    let interface = field("interface")?;
    let phy = field("phy")?;
    let name = field("name")?;
    let previous = field("previous")?;
    if !valid_interface(interface)
        || adapter::phy_name(interface).as_deref().ok() != Some(phy)
        || [name, previous]
            .iter()
            .any(|v| v.len() > 32 || v.chars().any(char::is_control))
    {
        return Ok(());
    }
    let dedicated = data["dedicated"] == true;
    let prefix = if dedicated { "p2p-dev-" } else { "" };
    let path = format!("/run/wpa_supplicant/{prefix}{interface}");
    if !fs::metadata(&path).is_ok_and(|m| Some(m.ino()) == data["inode"].as_u64()) {
        return Ok(());
    }
    let ctrl = Control::connect(
        &dir.join(format!("restore-{}", std::process::id()))
            .to_string_lossy(),
        &path,
    )?;
    if ctrl.query("GET device_name")? != name || !is_sink(&ctrl.query("WFD_SUBELEM_GET 0")?) {
        return Ok(());
    }
    let group = data["group"]
        .as_str()
        .filter(|g| {
            valid_interface(g)
                && g.starts_with("p2p-")
                && *g != interface
                && ifindex(g).is_ok_and(|n| Some(u64::from(n)) == data["index"].as_u64())
        })
        .map(str::to_owned);
    let _cleanup = Shared {
        ctrl,
        station: Station {
            interface,
            phy,
            uuid: "",
            frequency: None,
        },
        requested_name: name,
        original_name: previous.to_owned(),
        enable_display: data["enable"] == true,
        finding: true,
        pending: None,
        negotiated: false,
        group,
        record,
        socket_inode: 0,
        dedicated,
    };
    Ok(())
}

impl Drop for Shared<'_> {
    fn drop(&mut self) {
        if self.pending.is_some() {
            let _ = self.ctrl.ok("P2P_CANCEL");
        }
        if let Some(group) = &self.group {
            if adapter::phy_name(group).as_deref().ok() == Some(self.station.phy)
                && self.ctrl.ok(&format!("P2P_GROUP_REMOVE {group}")).is_ok()
            {
                let until = Instant::now() + Duration::from_secs(2);
                while Instant::now() < until && adapter::phy_name(group).is_ok() {
                    std::thread::sleep(Duration::from_millis(80));
                }
            }
        }
        if self.finding {
            let _ = self.ctrl.ok("P2P_STOP_FIND");
        }
        if self
            .ctrl
            .query("WFD_SUBELEM_GET 0")
            .is_ok_and(|s| is_sink(&s))
        {
            let _ = self.ctrl.ok("WFD_SUBELEM_SET 0 ");
        }
        if self
            .ctrl
            .query("GET device_name")
            .is_ok_and(|s| s == self.requested_name)
        {
            let _ = self
                .ctrl
                .ok(&format!("SET device_name {}", self.original_name));
        }
        if self.enable_display
            && self
                .ctrl
                .query("WFD_SUBELEM_GET all")
                .is_ok_and(|s| s.is_empty())
        {
            let _ = self.ctrl.ok("SET wifi_display 0");
        }
    }
}

pub(super) enum Backend<'a, 's> {
    Exclusive(&'a mut Process),
    Shared(&'a mut Shared<'s>),
}

impl Backend<'_, '_> {
    pub(super) fn check(&mut self) -> io::Result<()> {
        match self {
            Self::Exclusive(p) => p.running(),
            Self::Shared(_) => Ok(()),
        }
    }
    pub(super) fn find(&mut self, ctrl: &Control) -> io::Result<()> {
        match self {
            Self::Exclusive(_) => ctrl.ok("P2P_FIND"),
            Self::Shared(session) => {
                ctrl.ok("P2P_FIND type=progressive")?;
                session.finding = true;
                Ok(())
            }
        }
    }
    pub(super) fn connect(&mut self, ctrl: &Control, mac: &str) -> io::Result<()> {
        match self {
            Self::Exclusive(_) => ctrl.ok(&format!("P2P_CONNECT {mac} pbc go_intent=7")),
            Self::Shared(session) => {
                session.station.check()?;
                let channel = session
                    .station
                    .frequency
                    .map(|f| format!(" freq={f}"))
                    .unwrap_or_default();
                ctrl.ok(&format!("P2P_CONNECT {mac} pbc go_intent=15{channel}"))?;
                session.pending = Some(mac.into());
                Ok(())
            }
        }
    }
    pub(super) fn negotiated(&mut self, peer: &str) -> io::Result<()> {
        if let Self::Shared(session) = self {
            if session.pending.as_deref() != Some(peer) {
                session.pending = None;
                return Err(error("Eşleşme başka bir cihaza ait."));
            }
            session.negotiated = true;
        }
        Ok(())
    }
    pub(super) fn group(&mut self, group: &str, owner: bool) -> io::Result<()> {
        if let Self::Shared(session) = self {
            session.pending = None;
            if !owner
                || !session.negotiated
                || !group.starts_with("p2p-")
                || group == session.station.interface
                || adapter::phy_name(group)? != session.station.phy
            {
                return Err(error("Ayrı Wi-Fi Direct grubu doğrulanamadı."));
            }
            session.group = Some(group.into());
            session.save()?;
            session.station.check()?;
        }
        Ok(())
    }
}

pub(super) fn attempt(
    options: &Options,
    interface: &str,
    phy: &str,
    uuid: &str,
    relay: &mut Option<Relay>,
    desktop: Option<&Desktop>,
) -> io::Result<bool> {
    let mut playing = false;
    let result = (|| {
        let runtime = Runtime::new()?;
        let (mut session, monitor) = Shared::start(interface, phy, uuid, &options.name, &runtime)?;
        emit(
            desktop,
            ReceiverEvent::Concurrent {
                interface: interface.to_owned(),
            },
        );
        // The guard keeps its own socket for cleanup, even on early return.
        let path = session.ctrl.0.peer_addr()?;
        let path = path
            .as_pathname()
            .and_then(Path::to_str)
            .ok_or_else(|| error("P2P soketi bulunamadı."))?;
        let ctrl = Control::connect(&runtime.path("commands"), path)?;
        let Some((group, _, port)) = wait_group(
            &ctrl,
            &monitor,
            Backend::Shared(&mut session),
            options,
            relay.as_mut(),
            desktop,
        )?
        else {
            return Ok(());
        };
        if should_stop(desktop) {
            return Ok(());
        }
        emit(desktop, ReceiverEvent::GroupReady);
        let _namespace = NetworkNamespace::create(Isolation::Group(&group))?;
        let (local, source, _dhcp) = ip_info("yansi0", &runtime, true, desktop)?;
        playing = true;
        play(local, source, port, relay, desktop)
    })();
    match result {
        Ok(()) => Ok(true),
        Err(_) if should_stop(desktop) => Ok(true),
        Err(e) if playing => Err(e),
        Err(e) => {
            eprintln!("Eşzamanlı Wi-Fi bağlantısı kurulamadı: {e}");
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn single_channel_needs_a_known_station_frequency() {
        assert_eq!(
            frequency("Connected to test\n\tfreq: 2437\n").unwrap(),
            2437
        );
        assert!(frequency("Not connected.").is_err());
        assert!(frequency("freq: 0").is_err());
        assert!(frequency("freq: 2412 other").is_err());
    }
    #[test]
    fn ordinary_p2p_is_not_concurrency() {
        assert!(!separate_group("P2P_CAPABLE\nAP\n"));
        assert!(separate_group("P2P_CONCURRENT\nP2P_CAPABLE\n"));
        assert!(separate_group("P2P_MGMT_AND_NON_P2P"));
        assert!(!is_sink(""));
        assert!(!is_sink("000600101c440032"));
        assert!(is_sink("000600111c440032"));
    }
    #[test]
    fn cleanup_preserves_external_changes() {
        let (a, b) = UnixDatagram::pair().unwrap();
        b.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mock = std::thread::spawn(move || {
            let mut buf = [0; 512];
            for (expected, reply) in [
                ("P2P_CANCEL", "OK"),
                ("P2P_STOP_FIND", "OK"),
                ("WFD_SUBELEM_GET 0", "000600101c440032"),
                ("GET device_name", "Other"),
                ("WFD_SUBELEM_GET all", "other"),
            ] {
                let n = b.recv(&mut buf).unwrap();
                assert_eq!(&buf[..n], expected.as_bytes());
                b.send(reply.as_bytes()).unwrap();
            }
        });
        a.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut session = Shared {
            ctrl: Control(a),
            station: Station {
                interface: "wlan0",
                phy: "phy0",
                uuid: "",
                frequency: None,
            },
            original_name: "old".into(),
            requested_name: "board",
            enable_display: true,
            finding: true,
            pending: Some("aa:bb:cc:dd:ee:ff".into()),
            negotiated: false,
            group: None,
            record: PathBuf::new(),
            socket_inode: 0,
            dedicated: false,
        };
        let mut backend = Backend::Shared(&mut session);
        backend.negotiated("aa:bb:cc:dd:ee:ff").unwrap();
        assert!(session.negotiated);
        drop(session);
        mock.join().unwrap();
    }
}
