//! Parse supported wireless interface modes without combining distinct radios.

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Radio {
    pub name: String,
    pub modes: Vec<String>,
    pub combinations_reported: bool,
}

impl Radio {
    pub fn supports_p2p(&self) -> bool {
        self.modes.iter().any(|m| m == "P2P-client") && self.modes.iter().any(|m| m == "P2P-GO")
    }
}

pub fn iw_radios(text: &str) -> Vec<Radio> {
    let mut radios: Vec<Radio> = Vec::new();
    let mut in_modes = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix("Wiphy ") {
            radios.push(Radio {
                name: name.into(),
                ..Radio::default()
            });
            in_modes = false;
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
        }
    }
    radios
}
