//! Minimal WFD 1.0 RTSP sink negotiation for a single UDP media session.
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

const MAX_MESSAGE: usize = 32 * 1024;
const VIDEO: &str = "00 00 01 02 00000021 00000000 00000000 00 0000 0000 00 none none";
const AUDIO: &str = "LPCM 00000003 00, AAC 00000001 00";

#[derive(Debug)]
struct Message {
    start: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Message {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn cseq(&self) -> io::Result<u32> {
        self.header("CSeq")
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| invalid("RTSP CSeq eksik veya geçersiz"))
    }

    fn parameter(&self, name: &str) -> Option<&str> {
        self.body
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim())
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn parse(buffer: &mut Vec<u8>) -> io::Result<Option<Message>> {
    let Some(end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") else {
        if buffer.len() >= MAX_MESSAGE {
            return Err(invalid("RTSP başlığı çok büyük"));
        }
        return Ok(None);
    };
    let head = std::str::from_utf8(&buffer[..end])
        .map_err(|_| invalid("RTSP başlığı ASCII/UTF-8 değil"))?;
    let mut lines = head.split("\r\n");
    let start = lines.next().unwrap_or_default().to_owned();
    let mut headers = Vec::new();
    for line in lines {
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| invalid("RTSP başlığı bozuk"))?;
        if headers
            .iter()
            .any(|(k, _): &(String, String)| k.eq_ignore_ascii_case(key))
        {
            return Err(invalid("Yinelenen RTSP başlığı"));
        }
        headers.push((key.to_owned(), value.trim().to_owned()));
    }
    let length = headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("Content-Length"))
        .map(|(_, value)| value.parse::<usize>())
        .transpose()
        .map_err(|_| invalid("Geçersiz RTSP uzunluğu"))?
        .unwrap_or(0);
    let body_start = end + 4;
    let total = body_start
        .checked_add(length)
        .filter(|&n| n <= MAX_MESSAGE)
        .ok_or_else(|| invalid("RTSP mesajı çok büyük"))?;
    if buffer.len() < total {
        return Ok(None);
    }
    let body = std::str::from_utf8(&buffer[body_start..total])
        .map_err(|_| invalid("RTSP gövdesi geçersiz"))?
        .to_owned();
    buffer.drain(..total);
    Ok(Some(Message {
        start,
        headers,
        body,
    }))
}

fn frame(start: &str, seq: u32, headers: &str, body: &str) -> String {
    let length = if body.is_empty() {
        String::new()
    } else {
        format!(
            "Content-Type: text/parameters\r\nContent-Length: {}\r\n",
            body.len()
        )
    };
    format!("{start}\r\nCSeq: {seq}\r\n{headers}{length}\r\n{body}")
}

fn capabilities(body: &str, port: u16, audio: &str) -> String {
    body.lines()
        .filter_map(|name| {
            let name = name.trim();
            let value = match name {
                "wfd_video_formats" => VIDEO.to_owned(),
                "wfd_audio_codecs" => audio.to_owned(),
                "wfd_client_rtp_ports" => format!("RTP/AVP/UDP;unicast {port} 0 mode=play"),
                "wfd_coupled_sink" => "00 none".into(),
                "wfd_connector_type" => "05".into(),
                "wfd_content_protection"
                | "wfd_display_edid"
                | "wfd_uibc_capability"
                | "wfd_3d_video_formats"
                | "wfd_standby_resume_capability" => "none".into(),
                _ => return None,
            };
            Some(format!("{name}: {value}\r\n"))
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
enum Phase {
    Options,
    Capabilities,
    Configuration,
    Setup,
    Play,
    Streaming,
    Finished,
}

struct Sink {
    phase: Phase,
    next_seq: u32,
    pending: Option<u32>,
    uri: Option<String>,
    session: Option<String>,
    port: u16,
    source: Ipv4Addr,
    playback: bool,
}

impl Sink {
    fn new(source: Ipv4Addr, port: u16) -> Self {
        Self {
            phase: Phase::Options,
            next_seq: 1,
            pending: None,
            uri: None,
            session: None,
            port,
            source,
            playback: false,
        }
    }

    fn request(&mut self, method: &str, uri: &str, headers: &str) -> String {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.pending = Some(seq);
        frame(&format!("{method} {uri} RTSP/1.0"), seq, headers, "")
    }

    fn handle(&mut self, msg: Message) -> io::Result<Vec<String>> {
        let seq = msg.cseq()?;
        let mut output = Vec::new();
        if msg.start.starts_with("RTSP/1.0 ") {
            if self.pending != Some(seq) || msg.start.split_whitespace().nth(1) != Some("200") {
                return Err(invalid(
                    "RTSP yanıtı beklenmedik veya kaynak isteği reddetti",
                ));
            }
            self.pending = None;
            match self.phase {
                Phase::Capabilities => {}
                Phase::Setup => {
                    let session = msg
                        .header("Session")
                        .and_then(|s| s.split(';').next())
                        .filter(|s| {
                            !s.is_empty()
                                && s.bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                        })
                        .ok_or_else(|| invalid("SETUP Session geçersiz"))?
                        .to_owned();
                    let transport = msg
                        .header("Transport")
                        .ok_or_else(|| invalid("SETUP Transport eksik"))?;
                    if !transport.starts_with("RTP/AVP/UDP;") && !transport.starts_with("RTP/AVP;")
                    {
                        return Err(invalid("Yalnızca UDP taşıması destekleniyor"));
                    }
                    self.session = Some(session.clone());
                    let uri = self
                        .uri
                        .clone()
                        .ok_or_else(|| invalid("Sunum URL'si eksik"))?;
                    self.phase = Phase::Play;
                    output.push(self.request("PLAY", &uri, &format!("Session: {session}\r\n")));
                }
                Phase::Play => self.phase = Phase::Streaming,
                Phase::Finished => {}
                _ => return Err(invalid("Beklenmedik RTSP yanıtı")),
            }
            return Ok(output);
        }
        let mut start = msg.start.split_whitespace();
        let method = start.next().unwrap_or_default();
        if start.next().is_none() || start.next() != Some("RTSP/1.0") || start.next().is_some() {
            return Err(invalid("Geçersiz RTSP istek satırı"));
        }
        let ok = |headers: &str, body: &str| frame("RTSP/1.0 200 OK", seq, headers, body);
        match method {
            "OPTIONS" if self.phase == Phase::Options => {
                output.push(ok(
                    "Public: org.wfa.wfd1.0, GET_PARAMETER, SET_PARAMETER\r\n",
                    "",
                ));
                self.phase = Phase::Capabilities;
                output.push(self.request("OPTIONS", "*", "Require: org.wfa.wfd1.0\r\n"));
            }
            "GET_PARAMETER" if msg.body.trim().is_empty() => {
                let session = self
                    .session
                    .as_ref()
                    .map(|s| format!("Session: {s}\r\n"))
                    .unwrap_or_default();
                output.push(ok(&session, ""));
            }
            "GET_PARAMETER" if self.phase == Phase::Capabilities && self.pending.is_none() => {
                output.push(ok(
                    "",
                    &capabilities(
                        &msg.body,
                        self.port,
                        if self.playback {
                            "AAC 00000001 00, LPCM 00000002 00"
                        } else {
                            AUDIO
                        },
                    ),
                ));
                self.phase = Phase::Configuration;
            }
            "SET_PARAMETER" => {
                match msg.parameter("wfd_trigger_method") {
                    Some("SETUP")
                        if self.phase == Phase::Configuration && self.pending.is_none() =>
                    {
                        let uri = self
                            .uri
                            .clone()
                            .ok_or_else(|| invalid("SETUP öncesinde sunum URL'si alınmadı"))?;
                        output.push(ok("", ""));
                        self.phase = Phase::Setup;
                        output.push(self.request(
                            "SETUP",
                            &uri,
                            &format!(
                                "Transport: RTP/AVP/UDP;unicast;client_port={}\r\n",
                                self.port
                            ),
                        ));
                    }
                    Some("TEARDOWN") => {
                        output.push(ok("", ""));
                        if let (Some(uri), Some(session)) = (self.uri.clone(), self.session.clone())
                        {
                            output.push(self.request(
                                "TEARDOWN",
                                &uri,
                                &format!("Session: {session}\r\n"),
                            ));
                        }
                        self.phase = Phase::Finished;
                    }
                    Some(_) => output.push(frame(
                        "RTSP/1.0 455 Method Not Valid in This State",
                        seq,
                        "",
                        "",
                    )),
                    None if self.phase == Phase::Configuration => {
                        if let Some(url) = msg.parameter("wfd_presentation_URL") {
                            // Use only the known connected source and the standard WFD stream path.
                            let first = url.split_whitespace().next().unwrap_or_default();
                            if !first.starts_with("rtsp://")
                                || !first.ends_with("/wfd1.0/streamid=0")
                            {
                                return Err(invalid("Desteklenmeyen sunum URL'si"));
                            }
                            let authority = first
                                .strip_prefix("rtsp://")
                                .unwrap_or_default()
                                .strip_suffix("/wfd1.0/streamid=0")
                                .unwrap_or_default();
                            let (host, port) = match authority.split_once(':') {
                                Some((host, port)) => (
                                    host,
                                    Some(
                                        port.parse::<u16>()
                                            .map_err(|_| invalid("Sunum URL portu geçersiz"))?,
                                    ),
                                ),
                                None => (authority, None),
                            };
                            if host != self.source.to_string() && host != "localhost" {
                                return Err(invalid("Sunum URL'si bağlantı kaynağıyla eşleşmiyor"));
                            }
                            self.uri = Some(match port {
                                Some(port) => {
                                    format!("rtsp://{}:{port}/wfd1.0/streamid=0", self.source)
                                }
                                None => format!("rtsp://{}/wfd1.0/streamid=0", self.source),
                            });
                        }
                        if msg
                            .parameter("wfd_content_protection")
                            .is_some_and(|p| p != "none")
                        {
                            return Err(invalid("Korumalı içerik bu prototipte desteklenmiyor"));
                        }
                        if self.playback
                            && msg.parameter("wfd_audio_codecs").is_some_and(|audio| {
                                let fields: Vec<_> = audio.split_whitespace().collect();
                                audio != "none"
                                    && !matches!(
                                        (fields.first(), fields.get(1)),
                                        (Some(&"AAC"), Some(&"00000001"))
                                            | (Some(&"LPCM"), Some(&"00000002"))
                                    )
                            })
                        {
                            return Err(invalid(
                                "Medya modu stereo AAC-LC veya 48 kHz 16-bit LPCM destekliyor",
                            ));
                        }
                        if let Some(ports) = msg.parameter("wfd_client_rtp_ports") {
                            let items: Vec<_> = ports.split_whitespace().collect();
                            if items
                                != [
                                    "RTP/AVP/UDP;unicast",
                                    &self.port.to_string(),
                                    "0",
                                    "mode=play",
                                ]
                            {
                                return Err(invalid("Kaynak farklı RTP taşıması/portu seçti"));
                            }
                        }
                        output.push(ok("", ""));
                    }
                    None if self.phase == Phase::Streaming => output.push(ok("", "")),
                    None => output.push(frame(
                        "RTSP/1.0 455 Method Not Valid in This State",
                        seq,
                        "",
                        "",
                    )),
                }
            }
            "TEARDOWN" => {
                output.push(ok("", ""));
                self.phase = Phase::Finished;
            }
            _ => output.push(frame("RTSP/1.0 405 Method Not Allowed", seq, "", "")),
        }
        Ok(output)
    }
}

/// Open RTSP towards the source and consume RTP packets for connection diagnostics.
/// The payload is not stored or decoded.
pub fn run(
    source: Ipv4Addr,
    source_port: u16,
    local: Ipv4Addr,
    stopped: impl Fn() -> bool,
) -> io::Result<u64> {
    run_with_media(source, source_port, local, stopped, false, |_| Ok(()))
}

/// Forward complete received RTP datagrams to a bounded local media consumer.
pub fn run_with_media(
    source: Ipv4Addr,
    source_port: u16,
    local: Ipv4Addr,
    stopped: impl Fn() -> bool,
    playback: bool,
    mut on_packet: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<u64> {
    let deadline = Instant::now() + Duration::from_secs(20);
    let address = SocketAddr::from((source, source_port));
    let mut tcp = loop {
        if stopped() {
            return Ok(0);
        }
        match TcpStream::connect_timeout(&address, Duration::from_secs(1)) {
            Ok(tcp) => break tcp,
            Err(e) if Instant::now() >= deadline => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(250)),
        }
    };
    // WFD RTP uses an even UDP port. Reserve it before advertising capabilities.
    let udp = (19000..19100)
        .step_by(2)
        .find_map(|port| UdpSocket::bind((local, port)).ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::AddrInUse, "RTP portu ayrılamadı"))?;
    udp.set_nonblocking(true)?;
    tcp.set_read_timeout(Some(Duration::from_millis(5)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut sink = Sink::new(source, udp.local_addr()?.port());
    sink.playback = playback;
    let mut buffer = Vec::new();
    let mut chunk = [0; 4096];
    let mut packet = [0; 65536];
    let mut received = 0u64;
    let mut last_activity = Instant::now();
    println!("RTSP TCP bağlantısı kuruldu. Miracast oturumu görüşülüyor.");
    while !stopped() && sink.phase != Phase::Finished {
        match tcp.read(&mut chunk) {
            Ok(0) if sink.phase == Phase::Streaming => break,
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Kaynak PLAY öncesinde kapattı",
                ))
            }
            Ok(n) => {
                buffer.extend_from_slice(&chunk[..n]);
                while let Some(msg) = parse(&mut buffer)? {
                    let old = sink.phase == Phase::Streaming;
                    for response in sink.handle(msg)? {
                        tcp.write_all(response.as_bytes())?;
                    }
                    if !old && sink.phase == Phase::Streaming {
                        println!("Miracast PLAY kabul edildi. RTP paketleri bekleniyor.");
                    }
                    last_activity = Instant::now();
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) => {}
            Err(e) => return Err(e),
        }
        for _ in 0..256 {
            match udp.recv_from(&mut packet) {
                Ok((n, peer))
                    if peer.ip() == source
                        && sink.phase == Phase::Streaming
                        && n >= 12
                        && packet[0] >> 6 == 2
                        && packet[1] & 0x7f == 33 =>
                {
                    on_packet(&packet[..n])?;
                    received += 1;
                    if received == 1 {
                        println!("İlk MPEG-TS/RTP paketi alındı. Bağlantı prototipi başarılı.");
                    }
                    last_activity = Instant::now();
                }
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
        if last_activity.elapsed() > Duration::from_secs(45) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "RTSP/RTP oturumu 45 saniye boyunca yanıt vermedi",
            ));
        }
    }
    if stopped() && sink.phase == Phase::Streaming {
        if let (Some(uri), Some(session)) = (sink.uri.clone(), sink.session.clone()) {
            let teardown = sink.request("TEARDOWN", &uri, &format!("Session: {session}\r\n"));
            let _ = tcp.write_all(teardown.as_bytes());
        }
    }
    Ok(received)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn message(s: &str) -> Message {
        parse(&mut s.as_bytes().to_vec()).unwrap().unwrap()
    }
    #[test]
    fn fragmented_and_coalesced_frames() {
        let mut b = b"OPTIONS * RTSP/1.0\r\nCSeq: 1\r\n".to_vec();
        assert!(parse(&mut b).unwrap().is_none());
        b.extend_from_slice(b"\r\nRTSP/1.0 200 OK\r\nCSeq: 2\r\n\r\n");
        assert_eq!(parse(&mut b).unwrap().unwrap().cseq().unwrap(), 1);
        assert_eq!(parse(&mut b).unwrap().unwrap().cseq().unwrap(), 2);
        assert!(b.is_empty());
    }
    #[test]
    fn full_connection_negotiation() {
        let mut sink = Sink::new(Ipv4Addr::new(192, 168, 49, 1), 19000);
        let out = sink
            .handle(message("OPTIONS * RTSP/1.0\r\nCSeq: 1\r\n\r\n"))
            .unwrap();
        assert!(out[1].starts_with("OPTIONS *"));
        sink.handle(message("RTSP/1.0 200 OK\r\nCSeq: 1\r\n\r\n"))
            .unwrap();
        let m3 = frame(
            "GET_PARAMETER rtsp://localhost/wfd1.0 RTSP/1.0",
            2,
            "",
            "wfd_client_rtp_ports\r\nwfd_video_formats\r\n",
        );
        assert!(sink.handle(message(&m3)).unwrap()[0].contains("19000 0 mode=play"));
        let m4 = frame("SET_PARAMETER rtsp://localhost/wfd1.0 RTSP/1.0", 3, "", "wfd_presentation_URL: rtsp://192.168.49.1/wfd1.0/streamid=0 none\r\nwfd_client_rtp_ports: RTP/AVP/UDP;unicast 19000 0 mode=play\r\n");
        sink.handle(message(&m4)).unwrap();
        let m5 = frame(
            "SET_PARAMETER rtsp://localhost/wfd1.0 RTSP/1.0",
            4,
            "",
            "wfd_trigger_method: SETUP\r\n",
        );
        assert!(sink.handle(message(&m5)).unwrap()[1].starts_with("SETUP rtsp://192.168.49.1"));
        assert!(sink.handle(message("RTSP/1.0 200 OK\r\nCSeq: 2\r\nSession: test;timeout=60\r\nTransport: RTP/AVP/UDP;unicast;client_port=19000\r\n\r\n")).unwrap()[0].contains("Session: test"));
        sink.handle(message("RTSP/1.0 200 OK\r\nCSeq: 3\r\n\r\n"))
            .unwrap();
        assert_eq!(sink.phase, Phase::Streaming);
    }
    #[test]
    fn rejects_unbounded_and_ambiguous_frames() {
        assert!(parse(
            &mut b"GET_PARAMETER * RTSP/1.0\r\nCSeq: 1\r\nContent-Length: 999999\r\n\r\n".to_vec()
        )
        .is_err());
        assert!(
            parse(&mut b"GET_PARAMETER * RTSP/1.0\r\nCSeq: 1\r\ncseq: 2\r\n\r\n".to_vec()).is_err()
        );
    }
    #[test]
    fn real_tcp_udp_loopback_receives_media() {
        use std::net::TcpListener;
        let localhost = Ipv4Addr::LOCALHOST;
        let listener = TcpListener::bind((localhost, 0)).unwrap();
        let source_port = listener.local_addr().unwrap().port();
        let source = std::thread::spawn(move || {
            let (mut tcp, _) = listener.accept().unwrap();
            tcp.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
            let mut buffer = Vec::new();
            fn read_message(tcp: &mut TcpStream, buffer: &mut Vec<u8>) -> Message {
                let mut chunk = [0; 4096];
                loop {
                    if let Some(msg) = parse(buffer).unwrap() {
                        return msg;
                    }
                    let n = tcp.read(&mut chunk).unwrap();
                    assert!(n > 0);
                    buffer.extend_from_slice(&chunk[..n]);
                }
            }
            let send = |tcp: &mut TcpStream, start: &str, seq, headers: &str, body: &str| {
                tcp.write_all(frame(start, seq, headers, body).as_bytes())
                    .unwrap();
            };
            let options = "OPTIONS * RTSP/1.0";
            let get = "GET_PARAMETER rtsp://localhost/wfd1.0 RTSP/1.0";
            let set = "SET_PARAMETER rtsp://localhost/wfd1.0 RTSP/1.0";
            send(&mut tcp, options, 1, "", "");
            assert!(read_message(&mut tcp, &mut buffer).start.contains("200"));
            let m2 = read_message(&mut tcp, &mut buffer);
            send(&mut tcp, "RTSP/1.0 200 OK", m2.cseq().unwrap(), "", "");
            send(
                &mut tcp,
                get,
                2,
                "",
                "wfd_client_rtp_ports\r\nwfd_video_formats\r\n",
            );
            let m3 = read_message(&mut tcp, &mut buffer);
            let port: u16 = m3
                .parameter("wfd_client_rtp_ports")
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap();
            send(&mut tcp, set, 3, "", &format!("wfd_presentation_URL: rtsp://127.0.0.1:{source_port}/wfd1.0/streamid=0 none\r\nwfd_client_rtp_ports: RTP/AVP/UDP;unicast {port} 0 mode=play\r\n"));
            assert!(read_message(&mut tcp, &mut buffer).start.contains("200"));
            send(&mut tcp, set, 4, "", "wfd_trigger_method: SETUP\r\n");
            assert!(read_message(&mut tcp, &mut buffer).start.contains("200"));
            let setup = read_message(&mut tcp, &mut buffer);
            assert!(setup.start.contains(&format!("127.0.0.1:{source_port}")));
            send(
                &mut tcp,
                "RTSP/1.0 200 OK",
                setup.cseq().unwrap(),
                &format!(
                    "Session: loopback\r\nTransport: RTP/AVP/UDP;unicast;client_port={port}\r\n"
                ),
                "",
            );
            let play = read_message(&mut tcp, &mut buffer);
            assert!(play.start.starts_with("PLAY "));
            send(&mut tcp, "RTSP/1.0 200 OK", play.cseq().unwrap(), "", "");
            let udp = UdpSocket::bind((localhost, 0)).unwrap();
            let mut packet = [0u8; 200];
            packet[0] = 0x80;
            packet[1] = 33;
            // Send until the sink has processed the PLAY response and drained its socket.
            for _ in 0..5 {
                udp.send_to(&packet, (localhost, port)).unwrap();
                std::thread::sleep(Duration::from_millis(100));
            }
            send(&mut tcp, set, 5, "", "wfd_trigger_method: TEARDOWN\r\n");
            assert!(read_message(&mut tcp, &mut buffer).start.contains("200"));
        });
        let count = run(localhost, source_port, localhost, || false).unwrap();
        source.join().unwrap();
        assert!(count > 0);
    }
    #[test]
    fn playback_negotiates_supported_audio_modes_only() {
        let mut sink = Sink::new(Ipv4Addr::new(192, 168, 49, 1), 19000);
        sink.playback = true;
        sink.phase = Phase::Capabilities;
        let request = frame(
            "GET_PARAMETER rtsp://localhost/wfd1.0 RTSP/1.0",
            1,
            "",
            "wfd_audio_codecs\r\n",
        );
        let response = sink.handle(message(&request)).unwrap().remove(0);
        assert!(response.contains("AAC 00000001 00, LPCM 00000002 00"));
        for audio in ["AAC 00000001 00", "LPCM 00000002 00", "none"] {
            let request = frame(
                "SET_PARAMETER rtsp://localhost/wfd1.0 RTSP/1.0",
                2,
                "",
                &format!("wfd_audio_codecs: {audio}\r\n"),
            );
            assert!(sink.handle(message(&request)).unwrap()[0].contains("200 OK"));
        }
        let unsupported = frame(
            "SET_PARAMETER rtsp://localhost/wfd1.0 RTSP/1.0",
            3,
            "",
            "wfd_audio_codecs: AC3 00000001 00\r\n",
        );
        assert!(sink.handle(message(&unsupported)).is_err());
    }
}
