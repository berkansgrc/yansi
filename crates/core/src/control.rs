//! Typed, local control protocol for the unprivileged desktop and network receiver.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ReceiverEvent {
    Starting,
    WifiConsent { interface: String },
    Concurrent { interface: String },
    AdapterSelected { interface: String },
    Ready { name: String },
    Request { peer: String, name: Option<String> },
    RequestDismissed,
    Pairing,
    GroupReady,
    IpReady,
    Receiving,
    Stopped,
    Error { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum ReceiverCommand {
    DisconnectWifi { interface: String },
    Accept { peer: String },
    Reject { peer: String },
    Stop,
}

#[cfg(unix)]
pub mod unix {
    use serde::{de::DeserializeOwned, Serialize};
    use std::io::{self, Read, Write};
    use std::os::unix::net::UnixStream;

    const MAX_LINE: usize = 4096;
    pub struct Channel {
        stream: UnixStream,
        buffer: Vec<u8>,
    }

    impl Channel {
        pub fn new(stream: UnixStream) -> io::Result<Self> {
            stream.set_nonblocking(true)?;
            Ok(Self {
                stream,
                buffer: Vec::new(),
            })
        }

        pub fn send(&mut self, message: &impl Serialize) -> io::Result<()> {
            let mut bytes = serde_json::to_vec(message).map_err(io::Error::other)?;
            if bytes.len() >= MAX_LINE {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Kontrol mesajı çok uzun",
                ));
            }
            bytes.push(b'\n');
            // Messages are small and sparse. A blocked or partially written control
            // connection is treated as failed, never allowed to block the GTK loop.
            self.stream.write_all(&bytes)
        }

        pub fn receive<T: DeserializeOwned>(&mut self) -> io::Result<(Vec<T>, bool)> {
            let mut messages = Vec::new();
            let mut eof = false;
            let mut bytes = [0u8; MAX_LINE];
            for _ in 0..8 {
                match self.stream.read(&mut bytes) {
                    Ok(0) => {
                        eof = true;
                        break;
                    }
                    Ok(n) => {
                        self.buffer.extend_from_slice(&bytes[..n]);
                        while let Some(end) = self.buffer.iter().position(|b| *b == b'\n') {
                            if end >= MAX_LINE {
                                return Err(io::Error::new(
                                    io::ErrorKind::InvalidData,
                                    "Kontrol mesajı çok uzun",
                                ));
                            }
                            messages.push(
                                serde_json::from_slice(&self.buffer[..end])
                                    .map_err(io::Error::other)?,
                            );
                            self.buffer.drain(..=end);
                        }
                        if self.buffer.len() >= MAX_LINE {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidData,
                                "Kontrol mesajı çok uzun",
                            ));
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            }
            if eof && !self.buffer.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Kontrol mesajı yarım kaldı",
                ));
            }
            Ok((messages, eof))
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::net::UnixStream;
    use unix::Channel;
    #[test]
    fn fragmented_commands_and_eof() {
        let (mut a, b) = UnixStream::pair().unwrap();
        let mut channel = Channel::new(b).unwrap();
        a.write_all(b"{\"command\":\"sto").unwrap();
        assert!(channel.receive::<ReceiverCommand>().unwrap().0.is_empty());
        a.write_all(b"p\"}\n").unwrap();
        assert_eq!(
            channel.receive::<ReceiverCommand>().unwrap().0,
            vec![ReceiverCommand::Stop]
        );
        drop(a);
        assert!(channel.receive::<ReceiverCommand>().unwrap().1);
    }
}
