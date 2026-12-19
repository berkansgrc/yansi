//! Shared diagnostic report types. No hardware compatibility guarantee is implied.

pub mod control;
pub mod wifi;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pass,
    Fail,
    Unknown,
    Warning,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pass => "TAMAM",
            Self::Fail => "ENGEL",
            Self::Unknown => "BELİRSİZ",
            Self::Warning => "UYARI",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub id: String,
    pub title: String,
    pub required: bool,
    pub status: Status,
    pub detail: String,
    pub next_step: String,
}

impl Check {
    pub fn new(
        id: &str,
        title: &str,
        required: bool,
        status: Status,
        detail: impl Into<String>,
        next_step: &str,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            required,
            status,
            detail: detail.into(),
            next_step: next_step.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Assessment {
    Blocked,
    Incomplete,
    NeedsDeviceTest,
}

impl Assessment {
    pub fn exit_code(self) -> u8 {
        match self {
            Self::NeedsDeviceTest => 0,
            Self::Blocked => 1,
            Self::Incomplete => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Blocked => "Ön koşullarda engel bulundu",
            Self::Incomplete => "Ön koşullar henüz doğrulanamadı",
            Self::NeedsDeviceTest => "Ön koşullar görüldü; gerçek tablet testi gerekiyor",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub tool_version: String,
    pub platform: String,
    pub architecture: String,
    pub assessment: Assessment,
    pub checks: Vec<Check>,
    pub limitations: Vec<String>,
}

impl Report {
    pub fn new(platform: &str, architecture: &str, checks: Vec<Check>) -> Self {
        let required: Vec<_> = checks.iter().filter(|c| c.required).collect();
        let assessment = if required.iter().any(|c| c.status == Status::Fail) {
            Assessment::Blocked
        } else if required.is_empty() || required.iter().any(|c| c.status != Status::Pass) {
            Assessment::Incomplete
        } else {
            Assessment::NeedsDeviceTest
        };
        Self {
            schema_version: 1,
            tool_version: env!("CARGO_PKG_VERSION").into(),
            platform: platform.into(),
            architecture: architecture.into(),
            assessment,
            checks,
            limitations: vec![
                "Bu araç bağlantı kurmaz; Huawei modelinin Miracast desteğini ve uçtan uca yansıtmayı doğrulamaz.".into(),
                "Wi-Fi Direct modları, WFD API'si ve eklenti varlığı; sürücü kararlılığı, codec uyumu, donanımsal çözme veya ağ eşzamanlılığı garantisi değildir.".into(),
                "Komutların ham çıktısı, SSID, MAC/IP adresi ve makine adı rapora eklenmez. Ortam/aygıt açıklamaları paylaşılmadan önce gözden geçirilmelidir.".into(),
            ],
        }
    }

    pub fn to_text(&self) -> String {
        let mut text = format!(
            "Yansı — Uyumluluk Teşhisi v{}\nPlatform: {} / {}\nSonuç: {}\n",
            self.tool_version,
            self.platform,
            self.architecture,
            self.assessment.label()
        );
        for c in &self.checks {
            text.push_str(&format!(
                "\n[{}] {} ({})\n  {}\n",
                c.status.label(),
                c.title,
                if c.required {
                    "gerekli"
                } else {
                    "bilgi/isteğe bağlı"
                },
                c.detail
            ));
            if !c.next_step.is_empty() {
                text.push_str(&format!("  Sonraki adım: {}\n", c.next_step));
            }
        }
        text.push_str("\nSınırlar:\n");
        for limitation in &self.limitations {
            text.push_str(&format!("- {limitation}\n"));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(required: bool, status: Status) -> Check {
        Check::new("example", "Örnek", required, status, "", "")
    }

    #[test]
    fn optional_failure_does_not_block_and_success_never_claims_compatibility() {
        let report = Report::new(
            "linux",
            "x86_64",
            vec![check(true, Status::Pass), check(false, Status::Fail)],
        );
        assert_eq!(report.assessment, Assessment::NeedsDeviceTest);
        assert_eq!(report.assessment.exit_code(), 0);
    }

    #[test]
    fn unknown_or_empty_is_not_success_and_known_blocker_takes_precedence() {
        assert_eq!(
            Report::new("linux", "x86_64", vec![]).assessment,
            Assessment::Incomplete
        );
        assert_eq!(
            Report::new("linux", "x86_64", vec![check(true, Status::Unknown)]).assessment,
            Assessment::Incomplete
        );
        assert_eq!(
            Report::new(
                "linux",
                "x86_64",
                vec![check(true, Status::Unknown), check(true, Status::Fail)]
            )
            .assessment,
            Assessment::Blocked
        );
    }
}
