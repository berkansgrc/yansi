use crate::{is_mpegts_rtp, END_SESSION};
use std::fs;
use std::io;
use std::os::unix::{fs::FileTypeExt, net::UnixDatagram};
use std::path::Path;
use std::time::{Duration, Instant};

/// Each write is an atomic datagram. Backpressure drops a packet instead of
/// blocking RTSP keepalives or building an unbounded live-video backlog.
pub struct Relay {
    socket: UnixDatagram,
    last_probe: Instant,
    sent: u64,
    dropped: u64,
}

impl Relay {
    pub fn connect(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() || !fs::symlink_metadata(path)?.file_type().is_socket() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Medya yolu mutlak bir Unix soketi olmalı",
            ));
        }
        let socket = UnixDatagram::unbound()?;
        socket.connect(path)?;
        socket.set_nonblocking(true)?;
        let mut relay = Self {
            socket,
            last_probe: Instant::now() - Duration::from_secs(2),
            sent: 0,
            dropped: 0,
        };
        relay.probe()?;
        Ok(relay)
    }

    pub fn probe(&mut self) -> io::Result<()> {
        if self.last_probe.elapsed() >= Duration::from_secs(1) {
            self.last_probe = Instant::now();
            match self.socket.send(&[]) {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    pub fn push(&mut self, packet: &[u8]) -> io::Result<()> {
        if !is_mpegts_rtp(packet) {
            return Ok(());
        }
        match self.socket.send(packet) {
            Ok(n) if n == packet.len() => self.sent += 1,
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "RTP datagramı eksik yazıldı",
                ))
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.dropped += 1,
            Err(e) => return Err(e),
        }
        Ok(())
    }

    pub fn stats(&self) -> (u64, u64) {
        (self.sent, self.dropped)
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        let _ = self.socket.send(END_SESSION);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forwards_complete_packets_and_session_end() {
        let dir = std::env::temp_dir().join(format!("pardus-cast-relay-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("media.sock");
        let socket = UnixDatagram::bind(&path).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut relay = Relay::connect(&path).unwrap();
        let mut receive = [0u8; 512];
        assert_eq!(socket.recv(&mut receive).unwrap(), 0);
        let mut packet = vec![0; 200];
        packet[0] = 0x80;
        packet[1] = 33;
        packet[12] = 0x47;
        relay.push(&packet).unwrap();
        let n = socket.recv(&mut receive).unwrap();
        assert_eq!(&receive[..n], packet);
        relay.push(b"invalid").unwrap();
        assert_eq!(relay.stats(), (1, 0));
        drop(relay);
        assert_eq!(socket.recv(&mut receive).unwrap(), 1);
        assert_eq!(receive[0], 0);
        drop(socket);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
