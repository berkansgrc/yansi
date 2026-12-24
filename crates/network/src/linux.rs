use crate::{adapter, desktop::Desktop, recovery};
use crate::{
    protocol::{event, source_port, Event},
    Options,
};
use pardus_cast_core::control::ReceiverEvent;
use pardus_cast_media::relay::Relay;
use std::fs::{self, DirBuilder, File};
use std::io::{self, Write};
use std::net::Ipv4Addr;
use std::os::fd::AsRawFd;
use std::os::unix::{
    fs::{DirBuilderExt, PermissionsExt},
    net::UnixDatagram,
    process::CommandExt,
};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const WFD_SINK: &str = "WFD_SUBELEM_SET 0 000600111c440032";
const GO_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 173, 1);
static STOPPED: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) {
    STOPPED.store(true, Ordering::Relaxed);
}
fn stopped() -> bool {
    STOPPED.load(Ordering::Relaxed)
}
fn should_stop(desktop: Option<&Desktop>) -> bool {
    stopped() || desktop.is_some_and(Desktop::stopped)
}
fn emit(desktop: Option<&Desktop>, event: ReceiverEvent) {
    if let Some(desktop) = desktop {
        desktop.emit(event);
    }
}
pub(super) fn error(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}

pub(super) fn command(program: &str, args: &[&str]) -> io::Result<String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()?;
    if !out.status.success() {
        return Err(error(format!(
            "{program} başarısız: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Helpers must not outlive a killed receiver and keep the radio in its namespace.
fn die_with_receiver(command: &mut Command) -> &mut Command {
    // prctl is async-signal-safe, as required between fork and exec.
    unsafe {
        command.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM as libc::c_ulong) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        })
    }
}

struct Process(Child);
impl Process {
    fn spawn(program: &str, args: &[&str]) -> io::Result<Self> {
        Ok(Self(
            die_with_receiver(
                Command::new(program)
                    .args(args)
                    .env("LC_ALL", "C")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null()),
            )
            .spawn()?,
        ))
    }
    fn running(&mut self) -> io::Result<()> {
        if self.0.try_wait()?.is_some() {
            return Err(error("Yardımcı süreç beklenmedik biçimde kapandı"));
        }
        Ok(())
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_some() {
            return;
        }
        // Allow wpa_supplicant/dnsmasq to release their own interfaces and sockets.
        unsafe {
            libc::kill(self.0.id() as libc::pid_t, libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if self.0.try_wait().ok().flatten().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Runtime(PathBuf);
impl Runtime {
    fn new() -> io::Result<Self> {
        let path = PathBuf::from(format!("/run/pardus-cast-{}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct NetworkNamespace {
    name: String,
    original: File,
    entered: bool,
}
impl NetworkNamespace {
    fn create(phy: &str) -> io::Result<Self> {
        let name = format!("pardus-cast-{}", std::process::id());
        let original = File::open("/proc/self/ns/net")?;
        command("ip", &["netns", "add", &name])?;
        let mut namespace = Self {
            name,
            original,
            entered: false,
        };
        command("iw", &["phy", phy, "set", "netns", "name", &namespace.name])?;
        let handle = File::open(format!("/run/netns/{}", namespace.name))?;
        // This program is single threaded before namespace entry.
        if unsafe { libc::setns(handle.as_raw_fd(), libc::CLONE_NEWNET) } != 0 {
            return Err(io::Error::last_os_error());
        }
        namespace.entered = true;
        command("ip", &["link", "set", "lo", "up"])?;
        Ok(namespace)
    }
}
impl Drop for NetworkNamespace {
    fn drop(&mut self) {
        if self.entered
            && unsafe { libc::setns(self.original.as_raw_fd(), libc::CLONE_NEWNET) } != 0
        {
            eprintln!("Ağ ad alanından çıkılamadı: {}", io::Error::last_os_error());
            return;
        }
        if let Err(e) = command("ip", &["netns", "delete", &self.name]) {
            eprintln!("Ağ ad alanı {} temizlenemedi: {e}", self.name);
        }
    }
}

struct Control(UnixDatagram);
impl Control {
    fn connect(local: &str, remote: &str) -> io::Result<Self> {
        let socket = UnixDatagram::bind(local)?;
        socket.connect(remote)?;
        socket.set_read_timeout(Some(Duration::from_secs(2)))?;
        Ok(Self(socket))
    }
    fn query(&self, request: &str) -> io::Result<String> {
        self.0.send(request.as_bytes())?;
        let mut result = [0; 8192];
        let n = self.0.recv(&mut result)?;
        Ok(String::from_utf8_lossy(&result[..n]).trim().into())
    }
    fn ok(&self, request: &str) -> io::Result<()> {
        if self.query(request)? != "OK" {
            return Err(error(format!(
                "wpa_supplicant komutu reddetti: {}",
                request.split_whitespace().next().unwrap_or_default()
            )));
        }
        Ok(())
    }
    fn next(&self) -> io::Result<Option<Event>> {
        let mut data = [0; 16384];
        match self.0.recv(&mut data) {
            Ok(n) => Ok(Some(event(&String::from_utf8_lossy(&data[..n])))),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }
}

fn approve(mac: &str, expected: Option<&str>) -> io::Result<bool> {
    if let Some(expected) = expected {
        return Ok(mac == expected);
    }
    println!("PBC bağlantı isteği: {mac}. Android tablette az önce tahtayı seçtiyseniz 20 saniye içinde 'e' yazıp Enter'a basın.");
    io::stdout().flush()?;
    let deadline = Instant::now() + Duration::from_secs(20);
    while !stopped() && Instant::now() < deadline {
        let mut fd = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        if unsafe { libc::poll(&mut fd, 1, 250) } > 0 {
            let mut line = String::new();
            return Ok(
                io::stdin().read_line(&mut line)? > 0 && line.trim().eq_ignore_ascii_case("e")
            );
        }
    }
    Ok(false)
}

fn wait_group(
    ctrl: &Control,
    monitor: &Control,
    supplicant: &mut Process,
    options: &Options,
    mut relay: Option<&mut Relay>,
    desktop: Option<&Desktop>,
) -> io::Result<Option<(String, bool, u16)>> {
    let mut pending = None;
    let mut deadline = Instant::now();
    ctrl.ok("P2P_FIND")?;
    println!(
        "Alıcı hazır: {}. Android tabletinizin kablosuz ekran menüsünde arayın.",
        options.name
    );
    emit(
        desktop,
        ReceiverEvent::Ready {
            name: options.name.clone(),
        },
    );
    while !should_stop(desktop) {
        supplicant.running()?;
        if let Some(relay) = relay.as_deref_mut() {
            relay.probe()?;
        }
        if pending.is_some() && Instant::now() >= deadline {
            let _ = ctrl.ok("P2P_CANCEL");
            return Err(error(
                "Wi-Fi Direct eşleşmesi zaman aşımına uğradı; yeniden deneyin.",
            ));
        }
        match monitor.next()? {
            Some(Event::Request(mac)) if pending.is_none() => {
                let peer_info = ctrl.query(&format!("P2P_PEER {mac}"))?;
                let name = peer_info
                    .lines()
                    .find_map(|line| line.strip_prefix("device_name="))
                    .map(|name| {
                        name.chars()
                            .filter(|c| !c.is_control())
                            .take(64)
                            .collect::<String>()
                    })
                    .filter(|name| !name.trim().is_empty());
                let approved = if let Some(desktop) = desktop {
                    if options
                        .peer
                        .as_ref()
                        .is_some_and(|expected| expected != &mac)
                    {
                        false
                    } else {
                        desktop.approve(&mac, name, stopped)
                    }
                } else {
                    approve(&mac, options.peer.as_deref())?
                };
                if approved {
                    let port = source_port(&peer_info).unwrap_or(7236);
                    emit(desktop, ReceiverEvent::Pairing);
                    ctrl.ok(&format!("P2P_CONNECT {mac} pbc go_intent=7"))?;
                    println!("P2P eşleşmesi başlatıldı.");
                    pending = Some(port);
                    deadline = Instant::now() + Duration::from_secs(60);
                } else {
                    let _ = ctrl.ok(&format!("P2P_REJECT {mac}"));
                }
            }
            Some(Event::Group { interface, owner }) if pending.is_some() => {
                return Ok(Some((interface, owner, pending.unwrap_or(7236))));
            }
            Some(Event::Group { .. }) => return Err(error("Onaylanmamış P2P grubu oluşturuldu.")),
            Some(Event::Failed | Event::Removed) if pending.is_some() => {
                return Err(error(
                    "Wi-Fi Direct eşleşmesi başarısız veya grup kaldırıldı.",
                ))
            }
            Some(Event::FindStopped) if pending.is_none() => ctrl.ok("P2P_FIND")?,
            _ => {}
        }
    }
    Ok(None)
}

fn ip_info(
    interface: &str,
    runtime: &Runtime,
    owner: bool,
    desktop: Option<&Desktop>,
) -> io::Result<(Ipv4Addr, Ipv4Addr, Option<Process>)> {
    command("ip", &["link", "set", "dev", interface, "up"])?;
    if owner {
        command("ip", &["addr", "add", "192.168.173.1/24", "dev", interface])?;
        let lease = runtime.path("leases");
        let mut dns = Process::spawn(
            "dnsmasq",
            &[
                "--keep-in-foreground",
                "--conf-file=/dev/null",
                "--port=0",
                "--no-resolv",
                "--bind-interfaces",
                &format!("--interface={interface}"),
                "--dhcp-range=192.168.173.2,192.168.173.20,255.255.255.0,5m",
                "--dhcp-option=3",
                "--dhcp-option=6",
                &format!("--dhcp-leasefile={lease}"),
                "--user=root",
            ],
        )?;
        let deadline = Instant::now() + Duration::from_secs(35);
        while !should_stop(desktop) && Instant::now() < deadline {
            dns.running()?;
            if let Ok(content) = fs::read_to_string(&lease) {
                let peers: Vec<Ipv4Addr> = content
                    .lines()
                    .filter_map(|l| l.split_whitespace().nth(2)?.parse().ok())
                    .collect();
                if peers.len() == 1 {
                    return Ok((GO_IP, peers[0], Some(dns)));
                }
                if peers.len() > 1 {
                    return Err(error("Birden fazla DHCP istemcisi görüldü."));
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        return Err(error("Grup sahibi DHCP adres ataması tamamlanmadı."));
    }
    let script = runtime.path("dhcp-hook");
    let lease = runtime.path("client-lease");
    // No default route or DNS update. The script records DHCP fields only.
    fs::write(&script, "#!/bin/sh\ncase \"$1\" in bound|renew) printf '%s\\n' \"$ip\" \"$subnet\" \"$serverid\" \"$router\" > \"$PARDUS_CAST_LEASE\" ;; esac\n")?;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700))?;
    let mut client = Process(
        die_with_receiver(
            Command::new("udhcpc")
                .args([
                    "-f", "-n", "-q", "-t", "8", "-T", "2", "-i", interface, "-s", &script,
                ])
                .env("PARDUS_CAST_LEASE", &lease)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .spawn()?,
    );
    let deadline = Instant::now() + Duration::from_secs(25);
    while !should_stop(desktop) && Instant::now() < deadline {
        if let Some(status) = client.0.try_wait()? {
            if !status.success() {
                return Err(error("DHCP istemcisi başarısız."));
            }
            let content = fs::read_to_string(&lease)?;
            let mut lines = content.lines();
            let local: Ipv4Addr = lines
                .next()
                .unwrap_or_default()
                .parse()
                .map_err(|_| error("DHCP IP geçersiz"))?;
            let mask: Ipv4Addr = lines
                .next()
                .unwrap_or_default()
                .parse()
                .map_err(|_| error("DHCP ağ maskesi geçersiz"))?;
            let server = lines.next().unwrap_or_default();
            let router = lines
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .next()
                .unwrap_or_default();
            let source: Ipv4Addr = server
                .parse()
                .or_else(|_| router.parse())
                .map_err(|_| error("DHCP kaynak IP'si geçersiz"))?;
            let bits = u32::from(mask);
            let prefix = bits.leading_ones();
            if prefix == 0
                || prefix >= 31
                || bits != u32::MAX << (32 - prefix)
                || local == source
                || (u32::from(local) & bits) != (u32::from(source) & bits)
                || local.is_unspecified()
                || source.is_unspecified()
                || source.is_multicast()
                || source.is_loopback()
            {
                return Err(error("DHCP adresi veya alt ağ doğrulanamadı."));
            }
            command(
                "ip",
                &[
                    "addr",
                    "add",
                    &format!("{local}/{prefix}"),
                    "dev",
                    interface,
                ],
            )?;
            return Ok((local, source, None));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(error("DHCP istemcisi zaman aşımına uğradı."))
}

pub fn run(options: Options) -> io::Result<()> {
    let desktop = options
        .ui_socket
        .as_deref()
        .map(Desktop::connect)
        .transpose()?;
    emit(desktop.as_ref(), ReceiverEvent::Starting);
    let result = run_inner(options, desktop.as_ref());
    emit(
        desktop.as_ref(),
        match &result {
            Ok(()) => ReceiverEvent::Stopped,
            Err(err)
                if err.kind() == io::ErrorKind::Interrupted && should_stop(desktop.as_ref()) =>
            {
                ReceiverEvent::Stopped
            }
            Err(error) => ReceiverEvent::Error {
                message: error.to_string().chars().take(1200).collect(),
            },
        },
    );
    if result
        .as_ref()
        .is_err_and(|err| err.kind() == io::ErrorKind::Interrupted)
        && should_stop(desktop.as_ref())
    {
        Ok(())
    } else {
        result
    }
}

fn run_inner(mut options: Options, desktop: Option<&Desktop>) -> io::Result<()> {
    if unsafe { libc::geteuid() } != 0 {
        return Err(error("Alıcı için yönetici kimlik doğrulaması gerekiyor."));
    }
    // Handle Ctrl+C and service stop with normal stack unwinding/cleanup.
    unsafe {
        libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
    }
    let _reservation = adapter::reserve()?;
    recovery::run();
    for tool in ["wpa_supplicant", "dnsmasq", "udhcpc"] {
        if !std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|dir| dir.join(tool).is_file()))
        {
            return Err(error(format!(
                "{tool} bulunamadı. Yansı paketini yeniden kurun."
            )));
        }
    }
    let mut adapter = adapter::select(
        &options.interface,
        || should_stop(desktop),
        |name| desktop.is_some_and(|ui| ui.allow_disconnect(name, stopped)),
    )?;
    options.interface = adapter.interface().into();
    emit(
        desktop,
        ReceiverEvent::AdapterSelected {
            interface: options.interface.clone(),
        },
    );
    let result = if should_stop(desktop) {
        Ok(())
    } else {
        run_session(options, adapter.phy(), desktop)
    };
    let restoration = adapter.restore();
    match (result, restoration) {
        (Err(session), Err(restore)) => Err(error(format!("{session}\n{restore}"))),
        (Err(session), Ok(())) => Err(session),
        (Ok(()), restored) => restored,
    }
}

fn run_session(options: Options, phy: &str, desktop: Option<&Desktop>) -> io::Result<()> {
    // Connect to the desktop socket before moving the radio to another network namespace.
    let mut relay = options
        .media_socket
        .as_deref()
        .map(Relay::connect)
        .transpose()?;
    let runtime = Runtime::new()?;
    let _namespace = NetworkNamespace::create(phy)?;
    let config = runtime.path("wpa.conf");
    let socket = runtime.path("global");
    let ctrl_dir = runtime.path("ctrl");
    fs::write(&config, format!("ctrl_interface={ctrl_dir}\nupdate_config=0\ndevice_name={}\ndevice_type=7-0050F204-1\nconfig_methods=push_button\np2p_go_intent=7\n", options.name))?;
    let mut supplicant = Process::spawn(
        "wpa_supplicant",
        &[
            "-Dnl80211",
            "-i",
            &options.interface,
            "-c",
            &config,
            "-g",
            &socket,
        ],
    )?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while !Path::new(&socket).exists() {
        if should_stop(desktop) {
            return Ok(());
        }
        supplicant.running()?;
        if Instant::now() >= deadline {
            return Err(error("wpa_supplicant kontrol soketi açılmadı."));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let ctrl = Control::connect(&runtime.path("command"), &socket)?;
    // The global socket can exist before the selected interface is initialized.
    while !ctrl
        .query("INTERFACES")?
        .lines()
        .any(|line| line.trim() == options.interface)
    {
        if should_stop(desktop) {
            return Ok(());
        }
        supplicant.running()?;
        if Instant::now() >= deadline {
            return Err(error("wpa_supplicant Wi-Fi arayüzünü hazırlayamadı."));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let monitor = Control::connect(&runtime.path("events"), &socket)?;
    monitor.ok("ATTACH")?;
    monitor
        .0
        .set_read_timeout(Some(Duration::from_millis(250)))?;
    ctrl.ok("SET wifi_display 1")?;
    ctrl.ok(WFD_SINK)?;
    let Some((group, owner, port)) = wait_group(
        &ctrl,
        &monitor,
        &mut supplicant,
        &options,
        relay.as_mut(),
        desktop,
    )?
    else {
        return Ok(());
    };
    println!(
        "Wi-Fi Direct grubu kuruldu. Rol: {}. IP yapılandırılıyor.",
        if owner { "GO" } else { "client" }
    );
    emit(desktop, ReceiverEvent::GroupReady);
    let result = (|| {
        let (local, source, _dhcp) = ip_info(&group, &runtime, owner, desktop)?;
        emit(desktop, ReceiverEvent::IpReady);
        println!("IP bağlantısı hazır. Miracast RTSP bağlantısı başlatılıyor.");
        let count = if let Some(relay) = relay.as_mut() {
            relay.probe()?;
            let mut announced = false;
            pardus_cast_miracast::run_with_media(
                source,
                port,
                local,
                || should_stop(desktop),
                true,
                |packet| {
                    if !announced {
                        emit(desktop, ReceiverEvent::Receiving);
                        announced = true;
                    }
                    relay.push(packet)
                },
            )?
        } else {
            pardus_cast_miracast::run(source, port, local, || should_stop(desktop))?
        };
        if let Some(relay) = relay.as_ref() {
            let (sent, dropped) = relay.stats();
            println!(
                "Medya oynatıcıya aktarılan RTP: {sent}; dolu kuyruk nedeniyle atlanan: {dropped}."
            );
        }
        println!("Oturum kapandı. Alınan MPEG-TS/RTP paketleri: {count}.");
        if count == 0 && !should_stop(desktop) {
            return Err(error("Oturum sırasında medya paketi alınmadı."));
        }
        Ok(())
    })();
    let _ = ctrl.ok(&format!("P2P_GROUP_REMOVE {group}"));
    let _ = ctrl.ok("P2P_STOP_FIND");
    let _ = ctrl.ok("SET wifi_display 0");
    if should_stop(desktop) {
        Ok(())
    } else {
        result
    }
}
