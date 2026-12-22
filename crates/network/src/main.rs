#[cfg(target_os = "linux")]
mod adapter;
#[cfg(target_os = "linux")]
mod desktop;
#[cfg(target_os = "linux")]
mod linux;
mod protocol;
#[cfg(target_os = "linux")]
mod recovery;

const HELP: &str = "Yansı — Miracast bağlantı prototipi\n\nKullanım: yansi-receiver [--interface auto|wlan1] [--name Yansi-Tahta-5A] [--peer AA:BB:CC:DD:EE:FF] [--media-socket YOL] [--ui-socket YOL]\n\nLinux'ta yönetici yetkisi gerekir. Auto seçeneği uygun, kullanılmayan Wi-Fi kartını bulur, geçici olarak hazırlar ve oturum sonunda geri verir.\n--peer verilmezse gelen PBC isteği terminalde onaylanır.\nBir oturum: Wi-Fi Direct, DHCP, RTSP ve RTP paket alımı. Ctrl+C ile sonlandırın.\n";

#[derive(Debug)]
struct Options {
    interface: String,
    name: String,
    peer: Option<String>,
    media_socket: Option<std::path::PathBuf>,
    ui_socket: Option<std::path::PathBuf>,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut interface = None;
    let mut name = "Yansi-Tahta".to_owned();
    let mut peer = None;
    let mut media_socket = None;
    let mut ui_socket = None;
    let mut pairs = args.chunks_exact(2);
    for pair in &mut pairs {
        match pair[0].as_str() {
            "--interface" if interface.is_none() && protocol::valid_interface(&pair[1]) => {
                interface = Some(pair[1].clone())
            }
            "--name"
                if !pair[1].is_empty()
                    && pair[1].len() <= 32
                    && pair[1]
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b" -_".contains(&b)) =>
            {
                name = pair[1].clone()
            }
            "--peer" if peer.is_none() && protocol::valid_mac(&pair[1]) => {
                peer = Some(pair[1].to_ascii_lowercase())
            }
            "--media-socket"
                if media_socket.is_none() && std::path::Path::new(&pair[1]).is_absolute() =>
            {
                media_socket = Some(pair[1].clone().into())
            }
            "--ui-socket"
                if ui_socket.is_none() && std::path::Path::new(&pair[1]).is_absolute() =>
            {
                ui_socket = Some(pair[1].clone().into())
            }
            _ => return Err(format!("Geçersiz seçenek veya değer: {}", pair[0])),
        }
    }
    if !pairs.remainder().is_empty() {
        return Err("Seçenek değeri eksik.".into());
    }
    Ok(Options {
        interface: interface.unwrap_or_else(|| "auto".into()),
        name,
        peer,
        media_socket,
        ui_socket,
    })
}

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] || args == ["-h"] {
        print!("{HELP}");
        return std::process::ExitCode::SUCCESS;
    }
    let result = parse(&args).and_then(run);
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Hata: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "linux")]
fn run(options: Options) -> Result<(), String> {
    linux::run(options).map_err(|e| e.to_string())
}

#[cfg(not(target_os = "linux"))]
fn run(options: Options) -> Result<(), String> {
    let _ = (
        options.interface,
        options.name,
        options.peer,
        options.media_socket,
        options.ui_socket,
    );
    Err("Alıcı yalnızca Linux üzerinde çalışır.".into())
}
