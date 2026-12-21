use pardus_cast_doctor::{collect, command};

use collect::{collect, write_report, SystemHost};
use command::SystemRunner;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "Yansı — salt okunur uyumluluk teşhisi

Kullanım: yansi-doctor [--json] [--output DOSYA] [--timeout-ms SAYI]

  --json              Sürüm numaralı JSON raporu üret
  --output DOSYA      Aynı raporu yeni bir dosyaya da yaz (üzerine yazmaz)
  --timeout-ms SAYI   Her komut için sınır, 100–30000 ms (varsayılan: 3000)
  -h, --help          Yardım
  -V, --version       Sürüm

Normal masaüstü kullanıcısıyla çalıştırın; sudo gerekmez.
Ağ taraması/bağlantısı yapılmaz, servisler veya ağ ayarları değiştirilmez.
GStreamer incelemesi kendi eklenti önbelleğini güncelleyebilir.
Çıkış kodları: 0 ön koşullar görüldü (tablet testi gerekli), 1 engel,
2 kullanım/rapor yazma hatası, 3 doğrulanamayan ön koşullar.
";

#[derive(Debug, PartialEq, Eq)]
struct Options {
    json: bool,
    output: Option<PathBuf>,
    timeout_ms: u64,
}

fn options(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut args = args.peekable();
    let mut options = Options {
        json: false,
        output: None,
        timeout_ms: 3000,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => options.json = true,
            "--output" => {
                let path = args
                    .next()
                    .filter(|p| !p.starts_with('-') && !p.is_empty())
                    .ok_or("--output için dosya yolu gerekli.")?;
                if options.output.replace(path.into()).is_some() {
                    return Err("--output yalnızca bir kez kullanılabilir.".into());
                }
            }
            "--timeout-ms" => {
                options.timeout_ms = args
                    .next()
                    .ok_or("--timeout-ms için sayı gerekli.")?
                    .parse()
                    .map_err(|_| "Geçersiz zaman sınırı.")?;
                if !(100..=30000).contains(&options.timeout_ms) {
                    return Err("Zaman sınırı 100–30000 ms arasında olmalı.".into());
                }
            }
            _ => return Err(format!("Bilinmeyen seçenek: {arg}")),
        }
    }
    Ok(options)
}

fn run() -> Result<u8, String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(0);
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("yansi-doctor {}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }
    let options = options(args.into_iter())?;
    let host = SystemHost {
        runner: SystemRunner {
            timeout: Duration::from_millis(options.timeout_ms),
        },
    };
    let report = collect(&host, std::env::consts::OS, std::env::consts::ARCH);
    let rendered = if options.json {
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())? + "\n"
    } else {
        report.to_text()
    };
    if let Some(path) = options.output {
        write_report(&path, &rendered)
            .map_err(|e| format!("Rapor dosyası yazılamadı ({}): {e}", path.display()))?;
    }
    // Explicit write avoids panicking if the receiving end of a pipe closes.
    use std::io::Write;
    if let Err(error) = std::io::stdout().lock().write_all(rendered.as_bytes()) {
        if error.kind() != std::io::ErrorKind::BrokenPipe {
            return Err(format!("Rapor gösterilemedi: {error}"));
        }
    }
    Ok(report.assessment.exit_code())
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("Hata: {error}\nYardım: yansi-doctor --help");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_arguments_are_rejected_before_collecting_data() {
        for args in [
            vec!["--output"],
            vec!["--output", "--json"],
            vec!["--timeout-ms", "0"],
            vec!["--timeout-ms", "oops"],
            vec!["--timeout-ms", "30001"],
            vec!["--unknown"],
        ] {
            assert!(options(args.into_iter().map(String::from)).is_err());
        }
    }

    #[test]
    fn parses_export_options_and_bounded_timeout() {
        let options = options(
            ["--json", "--output", "report.json", "--timeout-ms", "500"]
                .into_iter()
                .map(String::from),
        )
        .unwrap();
        assert!(options.json);
        assert_eq!(options.output, Some(PathBuf::from("report.json")));
        assert_eq!(options.timeout_ms, 500);
    }
}
