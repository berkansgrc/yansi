use pardus_cast_media::pipeline;
use pardus_cast_media::{is_mpegts_rtp, END_SESSION, MAX_PACKET};
use std::io;
use std::os::unix::{
    fs::{DirBuilderExt, PermissionsExt},
    net::UnixDatagram,
};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}
const HELP: &str = "Yansı — GStreamer medya oynatıcı\n\nKullanım: yansi-player [--socket MUTLAK_YOL] [--latency-ms 60] [--headless]\n          yansi-player --receiver DOSYA --interface WLAN [--name Yansi-Tahta] [--peer MAC]\n\nNormal masaüstü kullanıcısı olarak açın. --receiver verilirse ağ alıcısı için sudo çağrılır.\n--headless yalnızca görüntü/ses çözme testi yapar. Ctrl+C ile kapatın.\n";

struct Options {
    socket: Option<PathBuf>,
    latency: u32,
    headless: bool,
    receiver: Option<PathBuf>,
    args: Vec<String>,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Options> {
    let mut args = args;
    let mut options = Options {
        socket: None,
        latency: 60,
        headless: false,
        receiver: None,
        args: Vec::new(),
    };
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--headless" => options.headless = true,
            "--socket" => {
                let path = PathBuf::from(args.next().ok_or("--socket yolu gerekli")?);
                if !path.is_absolute() || options.socket.is_some() {
                    return Err("Mutlak ve tek bir soket yolu gerekli".into());
                }
                options.socket = Some(path);
            }
            "--latency-ms" => {
                options.latency = args.next().ok_or("Gecikme değeri gerekli")?.parse()?;
                if !(20..=500).contains(&options.latency) {
                    return Err("Gecikme 20–500 ms olmalı".into());
                }
            }
            "--receiver" => {
                if options.receiver.is_some() {
                    return Err("--receiver yinelenemez".into());
                }
                options.receiver = Some(args.next().ok_or("Alıcı yolu gerekli")?.into());
            }
            "--interface" | "--name" | "--peer" => {
                let value = args.next().ok_or("Alıcı seçeneği değeri eksik")?;
                if value.starts_with('-') {
                    return Err("Geçersiz alıcı seçeneği".into());
                }
                options.args.extend([flag, value]);
            }
            _ => return Err(format!("Bilinmeyen seçenek: {flag}").into()),
        }
    }
    if options.receiver.is_some() != options.args.iter().any(|a| a == "--interface")
        || (options.receiver.is_none() && !options.args.is_empty())
    {
        return Err("--receiver ve --interface birlikte kullanılmalı".into());
    }
    Ok(options)
}

struct SocketPath {
    path: PathBuf,
    dir: Option<PathBuf>,
}
impl SocketPath {
    fn bind(requested: Option<PathBuf>) -> Result<(Self, UnixDatagram)> {
        let (path, dir) = match requested {
            Some(path) => (path, None),
            None => {
                let base = std::env::var_os("XDG_RUNTIME_DIR")
                    .map(PathBuf::from)
                    .unwrap_or_else(std::env::temp_dir);
                let dir = base.join(format!("pardus-cast-{}", std::process::id()));
                std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
                (dir.join("media.sock"), Some(dir))
            }
        };
        let socket = match UnixDatagram::bind(&path) {
            Ok(socket) => socket,
            Err(e) => {
                if let Some(dir) = &dir {
                    let _ = std::fs::remove_dir(dir);
                }
                return Err(e.into());
            }
        };
        let guard = Self { path, dir };
        std::fs::set_permissions(&guard.path, std::fs::Permissions::from_mode(0o600))?;
        socket.set_read_timeout(Some(Duration::from_millis(50)))?;
        Ok((guard, socket))
    }
}
impl Drop for SocketPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        if let Some(dir) = &self.dir {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

fn launch_receiver(path: &Path, socket: &Path, args: &[String]) -> Result<Child> {
    let receiver = path.canonicalize()?;
    Ok(Command::new("sudo")
        .arg("--")
        .arg(receiver)
        .args(args)
        .arg("--media-socket")
        .arg(socket)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?)
}

fn run(options: Options) -> Result<()> {
    if unsafe { libc::geteuid() } == 0 && !options.headless {
        return Err("Oynatıcıyı normal masaüstü kullanıcısıyla çalıştırın; sudo yalnızca ağ alıcısı içindir.".into());
    }
    unsafe {
        libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
    }
    let (guard, socket) = SocketPath::bind(options.socket)?;
    let player = pipeline::Player::new(options.latency, options.headless)?;
    println!(
        "Medya oynatıcı hazır. Unix soketi: {}",
        guard.path.display()
    );
    let mut child = options
        .receiver
        .as_ref()
        .map(|path| launch_receiver(path, &guard.path, &options.args))
        .transpose()?;
    let result = (|| {
        let mut buffer = vec![0u8; MAX_PACKET + 1];
        let mut received = 0u64;
        loop {
            if STOP.load(Ordering::Relaxed) {
                break;
            }
            if !player.poll()? {
                break;
            }
            if let Some(child) = &mut child {
                if let Some(status) = child.try_wait()? {
                    if !status.success() {
                        return Err(format!("Ağ alıcısı başarısız: {status}").into());
                    }
                    break;
                }
            }
            match socket.recv(&mut buffer) {
                Ok(n) if &buffer[..n] == END_SESSION => break,
                Ok(0) => {} // receiver liveness probe
                Ok(n) if is_mpegts_rtp(&buffer[..n]) => {
                    player.push(&buffer[..n])?;
                    received += 1;
                }
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e.into()),
            }
        }
        if received > 0 {
            player.finish()?;
        }
        let (video, audio) = player.counts();
        println!(
            "Medya sonucu: RTP {received}, çözülen video tamponu {video}, ses tamponu {audio}."
        );
        if received > 0 && audio == 0 {
            eprintln!("Ses tamponu alınmadı; kaynak video-only yayın yapmış veya ses akışı doğrulanamamış olabilir.");
        }
        if received > 0 && video == 0 && !STOP.load(Ordering::Relaxed) {
            return Err("RTP alındı ancak görüntü çözülemedi.".into());
        }
        Ok(())
    })();
    // Remove the socket before waiting so the privileged receiver's next probe/send fails.
    drop(guard);
    if let Some(mut child) = child {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            if child.try_wait()?.is_some() {
                break;
            }
            if std::time::Instant::now() >= deadline {
                // sudo forwards terminal signals to the receiver; the socket also disappeared.
                unsafe {
                    libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    result
}

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] || args == ["-h"] {
        print!("{HELP}");
        return std::process::ExitCode::SUCCESS;
    }
    match parse(args.into_iter()).and_then(run) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Medya hatası: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
