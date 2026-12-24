//! Parse supported wireless interface modes without combining distinct radios.

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Radio {
    pub name: String,
    pub modes: Vec<String>,
    pub combinations_reported: bool,
    combinations: Vec<String>,
}

impl Radio {
    /// A limit such as #{ managed, P2P-GO } <= 1 is shared by both roles.
    /// Never combine limits belonging to different entries or physical radios.
    pub fn concurrent_channels(&self, discovery: bool) -> Option<u32> {
        self.combinations
            .iter()
            .filter_map(|s| channels(s, discovery))
            .max()
    }
    pub fn supports_p2p(&self) -> bool {
        self.modes.iter().any(|m| m == "P2P-client") && self.modes.iter().any(|m| m == "P2P-GO")
    }
}

pub fn iw_radios(text: &str) -> Vec<Radio> {
    let mut radios: Vec<Radio> = Vec::new();
    let mut in_modes = false;
    let mut combinations = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix("Wiphy ") {
            radios.push(Radio {
                name: name.into(),
                ..Radio::default()
            });
            in_modes = false;
            combinations = false;
            continue;
        }
        let Some(radio) = radios.last_mut() else {
            continue;
        };
        if trimmed == "Supported interface modes:" {
            in_modes = true;
        } else if in_modes {
            if let Some(mode) = trimmed.strip_prefix("* ") {
                radio.modes.push(mode.into());
            } else if !trimmed.is_empty() {
                in_modes = false;
            }
        }
        if trimmed == "valid interface combinations:" {
            radio.combinations_reported = true;
            combinations = true;
        } else if combinations {
            if let Some(line) = trimmed.strip_prefix("* ") {
                if line.starts_with("#{") {
                    radio.combinations.push(line.to_owned());
                } else {
                    combinations = false;
                }
            } else if trimmed.starts_with("#{")
                || trimmed.starts_with("total ")
                || trimmed.starts_with("#channels ")
            {
                if let Some(last) = radio.combinations.last_mut() {
                    last.push(' ');
                    last.push_str(trimmed);
                }
            } else {
                combinations = false;
            }
        }
    }
    radios
}

fn limit(s: &str) -> Option<u32> {
    s.trim_start()
        .strip_prefix("<=")?
        .split_whitespace()
        .next()?
        .trim_end_matches(',')
        .parse()
        .ok()
}

// The shared receiver negotiates group ownership, never a standalone AP.
fn channels(s: &str, discovery: bool) -> Option<u32> {
    let (groups, rest) = s.split_once("total")?;
    let (total, channels) = rest.split_once("#channels")?;
    if limit(total)? < 2 + u32::from(discovery) {
        return None;
    }
    let mut found = [false; 3];
    for group in groups.split("#{").skip(1) {
        let (roles, max) = group.split_once('}')?;
        let mut used = 0;
        for (i, role) in ["managed", "P2P-GO", "P2P-device"].iter().enumerate() {
            if roles.split(',').any(|s| s.trim() == *role) && (i != 2 || discovery) {
                found[i] = true;
                used += 1;
            }
        }
        if used > limit(max)? {
            return None;
        }
    }
    let count = limit(channels)?;
    (found[0] && found[1] && (!discovery || found[2]) && count > 0).then_some(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_limits_are_per_entry_and_per_radio() {
        let radios = iw_radios(
            "Wiphy phy0
 valid interface combinations:
 * #{ managed } <= 1, #{ AP, P2P-GO } <= 1,
   total <= 2, #channels <= 1
Wiphy phy1
 valid interface combinations:
 * #{ managed, P2P-GO } <= 1, total <= 2, #channels <= 2
 * #{ managed } <= 2, total <= 2, #channels <= 1
 * #{ P2P-GO } <= 2, total <= 2, #channels <= 1
Wiphy phy2
 valid interface combinations:
 * #{ managed } <= 1, #{ P2P-client, P2P-GO } <= 1,
   #{ P2P-device } <= 1, total <= 3, #channels <= 2",
        );
        assert_eq!(radios[0].concurrent_channels(false), Some(1));
        assert_eq!(radios[0].concurrent_channels(true), None);
        assert_eq!(radios[1].concurrent_channels(false), None);
        assert_eq!(radios[2].concurrent_channels(true), Some(2));
        assert_eq!(
            channels(
                "#{ managed } <= 1, #{ P2P-GO } <= 1, total <= 1, #channels <= 2",
                false
            ),
            None
        );
        assert_eq!(
            channels("#{ managed } <= 1, #{ P2P-GO } <= 1, total <= 2", false),
            None
        );
    }
}
