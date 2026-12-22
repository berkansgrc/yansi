//! Only confirmed, allow-listed problems are eligible for a user-approved repair.
use crate::command::{Runner, State};
use pardus_cast_core::{Check, Report, Status};
use std::process::{Command, Stdio};

pub const PACKAGES: &[&str] = &[
    "iw",
    "rfkill",
    "iproute2",
    "network-manager",
    "wpasupplicant",
    "dnsmasq-base",
    "udhcpc",
    "gstreamer1.0-tools",
    "gstreamer1.0-plugins-base",
    "gstreamer1.0-plugins-good",
    "gstreamer1.0-plugins-bad",
    "gstreamer1.0-plugins-ugly",
    "gstreamer1.0-libav",
    "gstreamer1.0-pulseaudio",
    "pulseaudio-utils",
    "pciutils",
    "pkexec",
    "polkitd",
];
const QUERY: &str = "-f=${db:Status-Status}";

fn installed(host: &impl Runner, name: &str) -> Option<bool> {
    let response = host.run("dpkg-query", &["-W", QUERY, name]);
    match response.state {
        State::Success => match response.stdout.trim() {
            "installed" => Some(true),
            "config-files" | "not-installed" => Some(false),
            _ => None,
        },
        State::Nonzero
            if response.stderr.trim()
                == format!("dpkg-query: no packages found matching {name}") =>
        {
            Some(false)
        }
        _ => None,
    }
}

pub fn packages(host: &impl Runner, checks: &mut Vec<Check>) {
    let mut unknown = false;
    let mut missing = 0;
    for name in PACKAGES {
        match installed(host, name) {
            Some(true) => (),
            Some(false) => {
                missing += 1;
                let required = !matches!(
                    *name,
                    "pciutils" | "pulseaudio-utils" | "gstreamer1.0-pulseaudio"
                );
                checks.push(Check::new(
                    &format!("package:{name}"),
                    "Eksik paket",
                    required,
                    if required {
                        Status::Fail
                    } else {
                        Status::Warning
                    },
                    *name,
                    "Sistemin paket depolarından kurun. İnternet erişimi gerekebilir.",
                ));
            }
            None => unknown = true,
        }
    }
    if missing == 0 || unknown {
        checks.push(Check::new(
            "packages",
            "Sistem paketleri",
            false,
            if unknown {
                Status::Unknown
            } else {
                Status::Pass
            },
            if unknown {
                "Bazı paketlerin durumu okunamadı."
            } else {
                "Denetlenen ağ, medya ve teşhis paketleri kurulu."
            },
            "Paket yöneticisinin çalıştığını kontrol edin.",
        ));
    }
}

#[derive(Default, Debug, PartialEq, Eq, Clone)]
pub struct Plan {
    packages: Vec<&'static str>,
    network: bool,
    wifi: bool,
}
impl Plan {
    pub fn from_report(report: &Report) -> Self {
        let has = |id: &str, state| {
            report
                .checks
                .iter()
                .any(|c| c.id == id && c.status == state)
        };
        if report.platform != "linux"
            || report.architecture != "x86_64"
            || !has("distribution", Status::Pass)
        {
            return Self::default();
        }
        let packages = PACKAGES
            .iter()
            .copied()
            .filter(|name| {
                let id = format!("package:{name}");
                !has("package:pkexec", Status::Fail)
                    && !has("package:polkitd", Status::Fail)
                    && (has(&id, Status::Fail) || has(&id, Status::Warning))
            })
            .collect();
        Self {
            packages,
            network: has("network_manager", Status::Fail)
                && !has("package:network-manager", Status::Fail),
            wifi: has("wifi_disabled", Status::Fail),
        }
    }
    pub fn steps(&self) -> Vec<String> {
        let mut steps = vec![];
        if !self.packages.is_empty() {
            steps.push(format!(
                "Eksik paketleri kur (internet gerekebilir) · {}",
                self.packages.join(", ")
            ));
        }
        if self.network {
            steps.push(
                "Durdurulmuş NetworkManager hizmetini başlat. Kayıtlı ağlar bağlanabilir.".into(),
            );
        }
        if self.wifi {
            steps.push("Sistemin Wi-Fi ayarını aç. Kayıtlı ağlar bağlanabilir.".into());
        }
        steps
    }
    pub fn apply(&self, host: &impl Runner) -> Vec<String> {
        self.execute(host, |program, args| {
            Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
    }
    fn execute(
        &self,
        host: &impl Runner,
        mut run: impl FnMut(&str, &[&str]) -> bool,
    ) -> Vec<String> {
        let mut messages = vec![];
        let missing: Vec<_> = self
            .packages
            .iter()
            .copied()
            .filter(|p| installed(host, p) == Some(false))
            .collect();
        if !missing.is_empty() {
            let mut args = vec![
                "/usr/bin/apt-get",
                "--no-remove",
                "--no-upgrade",
                "--no-install-recommends",
                "-y",
                "-o",
                "Acquire::Retries=0",
                "-o",
                "Acquire::https::Timeout=15",
                "-o",
                "Acquire::http::Timeout=15",
                "install",
            ];
            args.extend(missing);
            if !run("/usr/bin/pkexec", &args) {
                messages.push(
                    "Paketler kurulamadı. Yönetici onayını ve depolara erişimi kontrol edin."
                        .into(),
                );
                return messages;
            }
        }
        if self.network
            && inactive(host)
            && !run("/usr/bin/systemctl", &["start", "NetworkManager.service"])
        {
            messages.push("Ağ hizmeti başlatılamadı. Yönetici yetkisini kontrol edin.".into());
        }
        if self.wifi
            && wifi_off(host)
            && !run("/usr/bin/nmcli", &["--wait", "10", "radio", "wifi", "on"])
        {
            messages.push("Wi-Fi açılamadı. Sistem ayarlarını kontrol edin.".into());
        }
        messages
    }
}

pub fn inactive(host: &impl Runner) -> bool {
    let s = host.run(
        "systemctl",
        &[
            "show",
            "-p",
            "ActiveState",
            "--value",
            "NetworkManager.service",
        ],
    );
    s.success() && s.stdout.trim() == "inactive"
}
pub fn wifi_off(host: &impl Runner) -> bool {
    let s = host.run("nmcli", &["radio", "wifi"]);
    s.success() && s.stdout.trim() == "disabled"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Output;
    struct Fake(bool);
    impl Runner for Fake {
        fn run(&self, program: &str, args: &[&str]) -> Output {
            let (state, stdout, stderr) = match (self.0, program) {
                (true, "dpkg-query") => (
                    State::Nonzero,
                    "",
                    format!("dpkg-query: no packages found matching {}", args[2]),
                ),
                (true, "systemctl") => (State::Success, "inactive", String::new()),
                (true, "nmcli") => (State::Success, "disabled", String::new()),
                _ => (State::Unavailable, "", String::new()),
            };
            Output {
                state,
                stdout: stdout.into(),
                stderr,
            }
        }
    }
    fn report() -> Report {
        Report::new(
            "linux",
            "x86_64",
            [
                "distribution",
                "package:iw",
                "package:arbitrary",
                "wifi_disabled",
                "network_manager",
            ]
            .into_iter()
            .map(|id| {
                Check::new(
                    id,
                    id,
                    true,
                    if id == "distribution" {
                        Status::Pass
                    } else {
                        Status::Fail
                    },
                    "",
                    "",
                )
            })
            .collect(),
        )
    }
    #[test]
    fn recheck_and_allowlist() {
        let plan = Plan::from_report(&report());
        assert_eq!(plan.packages, vec!["iw"]);
        assert_eq!(plan.steps().len(), 3);
        plan.execute(&Fake(false), |_, _| panic!("unknown state"));
        let mut calls = vec![];
        let errors = plan.execute(&Fake(true), |p, a| {
            calls.push(format!("{p} {}", a.join(" ")));
            true
        });
        assert!(errors.is_empty());
        assert!(calls[0].ends_with("install iw"));
        assert!(calls[0].contains("--no-remove"));
        assert_eq!(calls[1], "/usr/bin/systemctl start NetworkManager.service");
        assert_eq!(calls[2], "/usr/bin/nmcli --wait 10 radio wifi on");
    }
    #[test]
    fn denied_install_stops_and_other_platform_is_read_only() {
        let mut r = report();
        let errors = Plan::from_report(&r).execute(&Fake(true), |program, _| {
            assert_eq!(program, "/usr/bin/pkexec");
            false
        });
        assert_eq!(errors.len(), 1);
        r.architecture = "aarch64".into();
        assert!(Plan::from_report(&r).steps().is_empty());
    }
}
