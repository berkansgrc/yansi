//! Unprivileged release discovery and staging. Installation belongs to the desktop package manager.
use serde_json::Value;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const API: &str = "https://api.github.com/repos/berkansgrc/yansi/releases?per_page=30";
const RELEASES: &str = "https://github.com/berkansgrc/yansi/releases/download";
const LIMIT: u64 = 32 * 1024 * 1024;
const NETWORK: &str = "GitHub’a ulaşılamadı";
const INVALID: &str = "Sürüm bilgisi doğrulanamadı";
const STORAGE: &str = "Paket kaydedilemedi";
const CORRUPT: &str = "Paket doğrulanamadı";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug)]
pub struct Package {
    pub version: String,
    pub path: PathBuf,
    digest: String,
}

// Yansı publishes only canonical MAJOR.MINOR.PATCH-REVISION packages.
fn key(s: &str) -> Option<[u32; 4]> {
    let (base, rev) = s.split_once('-')?;
    let mut parts = base.split('.');
    let mut nums = [0; 4];
    for (slot, text) in nums
        .iter_mut()
        .zip([parts.next()?, parts.next()?, parts.next()?, rev])
    {
        *slot = text.parse().ok()?;
        if slot.to_string() != text {
            return None;
        }
    }
    (parts.next().is_none() && nums[3] > 0).then_some(nums)
}

fn select(data: &[u8], current: &str) -> Result<Option<(String, String)>> {
    let entries: Vec<Value> = serde_json::from_slice(data).map_err(|_| INVALID)?;
    let mut best = key(current).ok_or(INVALID)?;
    let mut selected = None;
    let mut known = false;
    for entry in entries {
        if entry["draft"] != false {
            continue;
        }
        let Some(assets) = entry["assets"].as_array() else {
            continue;
        };
        for asset in assets {
            let Some(version) = asset["name"]
                .as_str()
                .and_then(|n| n.strip_prefix("yansi_"))
                .and_then(|n| n.strip_suffix("_amd64.deb"))
            else {
                continue;
            };
            let Some(k) = key(version) else { continue };
            if entry["tag_name"] != format!("v{}.{}.{}", k[0], k[1], k[2]) {
                continue;
            }
            known = true;
            if k > best {
                best = k;
                selected = Some((
                    version.to_owned(),
                    asset["digest"].as_str().unwrap_or_default().to_owned(),
                ));
            }
        }
    }
    if !known {
        return Err(INVALID);
    }
    selected
        .map(|(v, raw)| {
            let d = raw
                .strip_prefix("sha256:")
                .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or(INVALID)?;
            Ok((v, d.to_ascii_lowercase()))
        })
        .transpose()
}

fn fetch(url: &str, limit: u64) -> Result<Vec<u8>> {
    let mut child = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "4",
            "--connect-timeout",
            "5",
            "--max-time",
            "45",
            "--user-agent",
            "Yansi-Updater",
            url,
        ])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| NETWORK)?;
    let mut buf = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or(NETWORK)?
        .take(limit + 1)
        .read_to_end(&mut buf);
    let status = child.wait().map_err(|_| NETWORK)?;
    if read.is_err() || !status.success() || buf.len() as u64 > limit {
        return Err(NETWORK);
    }
    Ok(buf)
}

impl Package {
    pub fn verify(&self) -> Result<()> {
        let meta = fs::symlink_metadata(&self.path).map_err(|_| CORRUPT)?;
        if !meta.is_file() || meta.len() > LIMIT {
            return Err(CORRUPT);
        }
        let hash = Command::new("/usr/bin/sha256sum")
            .stdin(fs::File::open(&self.path).map_err(|_| CORRUPT)?)
            .output()
            .map_err(|_| CORRUPT)?;
        if !hash.status.success() || hash.stdout.get(..64) != Some(self.digest.as_bytes()) {
            return Err(CORRUPT);
        }
        let info = Command::new("/usr/bin/dpkg-deb")
            .args([
                "--show",
                r"--showformat=${Package} ${Version} ${Architecture}",
            ])
            .arg(&self.path)
            .output()
            .map_err(|_| CORRUPT)?;
        if !info.status.success()
            || info.stdout != format!("yansi {} amd64", self.version).as_bytes()
        {
            return Err(CORRUPT);
        }
        Ok(())
    }
}

fn prepare(current: &str, dir: &Path) -> Result<Option<Package>> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let Some((version, digest)) = select(&fetch(API, 2 * 1024 * 1024)?, current)? else {
        return Ok(None);
    };
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|_| STORAGE)?;
    let name = format!("yansi_{version}_amd64.deb");
    let path = dir.join(&name);
    let mut pkg = Package {
        version,
        path: path.clone(),
        digest,
    };
    if pkg.verify().is_ok() {
        return Ok(Some(pkg));
    }
    let base = pkg.version.split_once('-').ok_or(INVALID)?.0;
    let bytes = fetch(&format!("{RELEASES}/v{base}/{name}"), LIMIT)?;
    pkg.path = dir.join(format!(".{name}.{}.part", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&pkg.path)
        .map_err(|_| STORAGE)?;
    let result = file
        .write_all(&bytes)
        .map_err(|_| STORAGE)
        .and_then(|_| pkg.verify())
        .and_then(|_| fs::rename(&pkg.path, &path).map_err(|_| STORAGE));
    if result.is_err() {
        let _ = fs::remove_file(&pkg.path);
    }
    result?;
    pkg.path = path;
    Ok(Some(pkg))
}

pub fn check(cache: &Path) -> Result<Option<Package>> {
    let mut current = concat!(env!("CARGO_PKG_VERSION"), "-1").to_owned();
    if let Ok(out) = Command::new("/usr/bin/dpkg-query")
        .args(["-W", r"-f=${Version}", "yansi"])
        .output()
    {
        if out.status.success() {
            let installed = String::from_utf8(out.stdout).map_err(|_| INVALID)?;
            if key(&installed).ok_or(INVALID)? > key(&current).ok_or(INVALID)? {
                current = installed;
            }
        }
    }
    prepare(&current, &cache.join("yansi/updates"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn numeric_order_and_strict_names() {
        assert!(key("0.10.0-1") > key("0.9.9-20"));
        for bad in [
            "0.1.1",
            "01.2.3-1",
            "1.2.3-0",
            "../1.2.3-1",
            "1.2.3-1+1",
            "2.3.4.5-1",
        ] {
            assert_eq!(key(bad), None);
        }
    }
    #[test]
    fn choose_latest_published_amd64_revision() {
        let digest = format!("sha256:{}", "b".repeat(64));
        let data = json!([
            {"draft":true,"tag_name":"v9.0.0","assets":[{"name":"yansi_9.0.0-1_amd64.deb"}]},
            {"draft":false,"prerelease":true,"tag_name":"v0.3.2","assets":[
                {"name":"yansi_0.3.2-10_amd64.deb","digest":digest},
                {"name":"yansi_0.3.2-9_amd64.deb","digest":digest},
                {"name":"yansi_0.3.2-11_arm64.deb"},
                {"name":"yansi_0.4.0-1_amd64.deb"}]}])
        .to_string();
        assert_eq!(
            select(data.as_bytes(), "0.3.2-2").unwrap().unwrap().0,
            "0.3.2-10"
        );
        assert_eq!(select(data.as_bytes(), "0.3.2-10").unwrap(), None);
        assert_eq!(select(data.as_bytes(), "1.0.0-1").unwrap(), None);
        assert!(select(data.replace("sha256:", "bad:").as_bytes(), "0.3.1-1").is_err());
        assert!(select(b"[]", "0.3.1-1").is_err());
    }
    #[test]
    #[ignore = "requires GitHub connectivity and Debian utilities"]
    fn live_download() {
        let dir = std::env::temp_dir().join(format!("yansi-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let pkg = prepare("0.2.0-1", &dir).unwrap().unwrap();
        pkg.verify().unwrap();
        println!("verified {}", pkg.version);
        fs::write(&pkg.path, b"broken").unwrap();
        assert_eq!(pkg.verify(), Err(CORRUPT));
        fs::remove_dir_all(dir).unwrap();
    }
}
