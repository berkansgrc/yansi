//! Parsers deliberately avoid inferring a capability from unrelated text.

pub use pardus_cast_core::wifi::iw_radios;
#[cfg(test)]
use pardus_cast_core::wifi::Radio;

pub fn os_field(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.trim().split_once('=')?;
        if name != key {
            return None;
        }
        let value = value.trim();
        let value = if value.len() >= 2
            && ((value.starts_with('"') && value.ends_with('"'))
                || (value.starts_with('\'') && value.ends_with('\'')))
        {
            &value[1..value.len() - 1]
        } else {
            value
        };
        Some(safe_text(value))
    })
}

pub fn safe_text(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(180)
        .collect()
}

/// busctl's quoted tokens for a string array, not arbitrary substring matches.
pub fn has_dbus_string(text: &str, token: &str) -> bool {
    text.split('"')
        .enumerate()
        .any(|(i, part)| i % 2 == 1 && part == token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_realistic_radio_sections_and_ignores_combination_mentions() {
        let radios = iw_radios(include_str!("../tests/fixtures/iw-supported.txt"));
        assert_eq!(radios.len(), 1);
        assert!(radios[0].supports_p2p());
        assert!(radios[0].combinations_reported);
        let text = "Wiphy phy0\n Supported interface modes:\n  * managed\n valid interface combinations:\n  * #{ P2P-client, P2P-GO } <= 1\n";
        assert!(!iw_radios(text)[0].supports_p2p());
    }

    #[test]
    fn never_combines_capabilities_from_different_adapters() {
        let radios = iw_radios(include_str!("../tests/fixtures/iw-split.txt"));
        assert_eq!(radios.len(), 2);
        assert!(!radios.iter().any(Radio::supports_p2p));
    }

    #[test]
    fn handles_missing_or_empty_capabilities_conservatively() {
        assert!(iw_radios("").is_empty());
        assert!(iw_radios("Permission denied").is_empty());
        assert!(iw_radios("Wiphy phy0\n")[0].modes.is_empty());
    }

    #[test]
    fn os_release_is_data_not_shell_and_terminal_controls_are_removed() {
        let text = "ID=\"pardus\"\nVERSION_ID='25.2'\nPRETTY_NAME=\"$(touch /tmp/nope)\"\n";
        assert_eq!(os_field(text, "ID").as_deref(), Some("pardus"));
        assert_eq!(os_field(text, "VERSION_ID").as_deref(), Some("25.2"));
        assert_eq!(
            os_field(text, "PRETTY_NAME").as_deref(),
            Some("$(touch /tmp/nope)")
        );
        assert_eq!(safe_text("wayland\n\u{1b}"), "wayland");
        assert!(has_dbus_string("as 2 \"ap\" \"p2p\"", "p2p"));
        assert!(!has_dbus_string("as 1 \"not-p2p\"", "p2p"));
    }
}
