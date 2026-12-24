//! Clean up what a killed receiver left behind. Call only while holding the receiver lock.
use super::adapter;
use super::linux::command;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// Matches only the `pardus-cast-PID` names created by the receiver itself.
fn is_ours(name: &str) -> bool {
    name.strip_prefix("pardus-cast-")
        .is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()))
}

fn leftovers(dir: &str) -> Vec<String> {
    // The directory does not exist until the first namespace is created.
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_ours(name))
        .collect()
}

fn pids(namespace: &str) -> io::Result<Vec<libc::pid_t>> {
    Ok(command("ip", &["netns", "pids", namespace])?
        .split_whitespace()
        .filter_map(|pid| pid.parse().ok())
        .filter(|pid| *pid > 1)
        .collect())
}

/// The radio returns to the system only after every process has left the namespace.
fn remove_namespace(name: &str) -> io::Result<()> {
    for signal in [libc::SIGTERM, libc::SIGKILL] {
        for pid in pids(name)? {
            unsafe { libc::kill(pid, signal) };
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while !pids(name)?.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let before = radio_count();
    command("ip", &["netns", "delete", name])?;
    // The kernel moves the radio back asynchronously. The namespace may also have had none.
    let deadline = Instant::now() + Duration::from_secs(2);
    while radio_count() <= before && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn radio_count() -> usize {
    fs::read_dir("/sys/class/ieee80211").map_or(0, Iterator::count)
}

/// Failures are reported but do not prevent using another adapter. A failed step is retried
/// on the next start.
pub fn run() {
    for name in leftovers("/run/netns") {
        match remove_namespace(&name) {
            Ok(()) => println!("Yarım kalan oturum temizlendi: {name}."),
            Err(e) => eprintln!("Yarım kalan oturum {name} temizlenemedi: {e}"),
        }
    }
    for name in leftovers("/run") {
        let dir = Path::new("/run").join(&name);
        if let Err(e) = super::linux::shared::recover(&dir) {
            eprintln!("Önceki Wi-Fi Direct oturumu temizlenemedi: {e}");
            continue;
        }
        if let Err(e) = fs::remove_dir_all(dir) {
            eprintln!("Geçici dizin {name} temizlenemedi: {e}");
        }
    }
    adapter::restore_interrupted();
}

#[cfg(test)]
mod tests {
    use super::is_ours;

    #[test]
    fn only_receiver_names_are_cleaned() {
        assert!(is_ours("pardus-cast-1234"));
        for other in [
            "pardus-cast-",
            "pardus-cast-12a",
            "pardus-cast-1/..",
            "my-pardus-cast-12",
            "vpn",
        ] {
            assert!(!is_ours(other), "{other}");
        }
    }
}
