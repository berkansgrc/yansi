//! Parse only the control events and non-secret fields needed for P2P.
pub fn valid_interface(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 15
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        && s != "."
        && s != ".."
}

pub fn valid_mac(s: &str) -> bool {
    s.len() == 17
        && s.split(':').count() == 6
        && s.split(':')
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(any(target_os = "linux", test))]
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Request(String),
    Group { interface: String, owner: bool },
    Negotiated(String),
    Failed,
    Removed,
    FindStopped,
    Other,
}

#[cfg(any(target_os = "linux", test))]
pub fn event(raw: &str) -> Event {
    let raw = raw.trim();
    let raw = if raw.starts_with("IFNAME=") {
        raw.split_once(' ').map_or("", |(_, event)| event)
    } else {
        raw
    };
    let raw = if raw.starts_with('<') {
        raw.split_once('>').map_or("", |(_, event)| event)
    } else {
        raw
    };
    let mut words = raw.split_whitespace();
    match words.next().unwrap_or_default() {
        "P2P-PROV-DISC-PBC-REQ" | "P2P-GO-NEG-REQUEST" => {
            let kind = raw.split_whitespace().next().unwrap_or_default();
            let mac = words.next().unwrap_or_default();
            let pbc = kind == "P2P-PROV-DISC-PBC-REQ"
                || words.any(|w| {
                    matches!(
                        w,
                        "dev_passwd_id=4" | "dev_passwd_id=0x4" | "dev_passwd_id=0x0004"
                    )
                });
            if pbc && valid_mac(mac) {
                Event::Request(mac.to_ascii_lowercase())
            } else {
                Event::Other
            }
        }
        "P2P-GO-NEG-SUCCESS" => words
            .find_map(|s| s.strip_prefix("peer_dev="))
            .filter(|s| valid_mac(s))
            .map(|s| Event::Negotiated(s.to_ascii_lowercase()))
            .unwrap_or(Event::Other),
        "P2P-GROUP-STARTED" => {
            let interface = words.next().unwrap_or_default();
            let role = words.next().unwrap_or_default();
            if valid_interface(interface) && matches!(role, "GO" | "client") {
                Event::Group {
                    interface: interface.into(),
                    owner: role == "GO",
                }
            } else {
                Event::Other
            }
        }
        "P2P-GO-NEG-FAILURE" | "P2P-GROUP-FORMATION-FAILURE" | "WPS-TIMEOUT" | "WPS-FAIL" => {
            Event::Failed
        }
        "P2P-GROUP-REMOVED" | "CTRL-EVENT-TERMINATING" => Event::Removed,
        "P2P-FIND-STOPPED" => Event::FindStopped,
        _ => Event::Other,
    }
}

/// WFD device information subelement, type 0, length 6, then flags/RTSP port/throughput.
#[cfg(any(target_os = "linux", test))]
pub fn source_port(peer: &str) -> Option<u16> {
    let hex = peer
        .lines()
        .find_map(|line| line.strip_prefix("wfd_subelems="))?;
    if hex.len() % 2 != 0 || !hex.is_ascii() {
        return None;
    }
    let bytes: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
        .collect::<Result<_, _>>()
        .ok()?;
    let mut rest = bytes.as_slice();
    while rest.len() >= 3 {
        let len = u16::from_be_bytes([rest[1], rest[2]]) as usize;
        let data = rest.get(3..3 + len)?;
        if rest[0] == 0 && data.len() == 6 {
            let port = u16::from_be_bytes([data[2], data[3]]);
            return (port != 0).then_some(port);
        }
        rest = &rest[3 + len..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn events_extract_no_group_password() {
        assert_eq!(
            event("IFNAME=p2p-dev-wlan1 <3>P2P-GO-NEG-REQUEST aa:bb:cc:dd:ee:ff dev_passwd_id=4"),
            Event::Request("aa:bb:cc:dd:ee:ff".into())
        );
        assert_eq!(
            event("<3>P2P-GO-NEG-REQUEST aa:bb:cc:dd:ee:ff dev_passwd_id=1"),
            Event::Other
        );
        assert_eq!(event("IFNAME=wlan1 <3>P2P-GROUP-STARTED p2p-wlan1-0 GO ssid=\"DIRECT-X\" passphrase=\"secret\""), Event::Group { interface: "p2p-wlan1-0".into(), owner: true });
    }
    #[test]
    fn parses_wfd_tlv_and_invalid_fields() {
        assert_eq!(source_port("wfd_subelems=00000600101c440032"), Some(7236));
        assert_eq!(source_port("wfd_subelems=00000600101c"), None);
        assert!(!valid_interface("../etc"));
        assert!(!valid_mac("aa:bb:cc:dd:ee:zz"));
    }
}
