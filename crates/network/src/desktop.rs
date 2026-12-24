use pardus_cast_core::control::{unix::Channel, ReceiverCommand, ReceiverEvent};
use std::cell::RefCell;
use std::io;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub struct Desktop {
    channel: RefCell<Channel>,
    stopped: AtomicBool,
}
impl Desktop {
    pub fn connect(path: &Path) -> io::Result<Self> {
        Ok(Self {
            channel: RefCell::new(Channel::new(UnixStream::connect(path)?)?),
            stopped: AtomicBool::new(false),
        })
    }
    pub fn emit(&self, event: ReceiverEvent) {
        if self.channel.borrow_mut().send(&event).is_err() {
            self.stopped.store(true, Ordering::Relaxed);
        }
    }
    fn commands(&self) -> Vec<ReceiverCommand> {
        match self.channel.borrow_mut().receive::<ReceiverCommand>() {
            Ok((commands, eof)) => {
                if eof || commands.contains(&ReceiverCommand::Stop) {
                    self.stopped.store(true, Ordering::Relaxed);
                }
                commands
            }
            Err(_) => {
                self.stopped.store(true, Ordering::Relaxed);
                Vec::new()
            }
        }
    }
    pub fn stopped(&self) -> bool {
        let _ = self.commands();
        self.stopped.load(Ordering::Relaxed)
    }
    pub fn allow_disconnect(&self, interface: &str, interrupted: impl Fn() -> bool) -> bool {
        if self.stopped() || interrupted() {
            return false;
        }
        self.emit(ReceiverEvent::WifiConsent {
            interface: interface.into(),
        });
        let deadline = Instant::now() + Duration::from_secs(60);
        while !interrupted() && Instant::now() < deadline {
            let commands = self.commands();
            if self.stopped.load(Ordering::Relaxed) {
                return false;
            }
            if commands.iter().any(|c| matches!(c, ReceiverCommand::DisconnectWifi { interface: name } if name == interface)) {
                self.emit(ReceiverEvent::Starting);
                return true;
            }
            std::thread::sleep(Duration::from_millis(75));
        }
        self.stopped.store(true, Ordering::Relaxed);
        false
    }

    pub fn approve(
        &self,
        peer: &str,
        name: Option<String>,
        interrupted: impl Fn() -> bool,
    ) -> bool {
        // Discard any stale decisions from a previous request before issuing a new one.
        let _ = self.commands();
        if self.stopped.load(Ordering::Relaxed) {
            return false;
        }
        self.emit(ReceiverEvent::Request {
            peer: peer.into(),
            name,
        });
        let deadline = Instant::now() + Duration::from_secs(20);
        while !interrupted() && !self.stopped.load(Ordering::Relaxed) && Instant::now() < deadline {
            let commands = self.commands();
            if self.stopped.load(Ordering::Relaxed) {
                return false;
            }
            for command in commands {
                match command {
                    ReceiverCommand::Accept { peer: accepted } if accepted == peer => return true,
                    ReceiverCommand::Reject { peer: rejected } if rejected == peer => {
                        self.emit(ReceiverEvent::RequestDismissed);
                        return false;
                    }
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        self.emit(ReceiverEvent::RequestDismissed);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    #[test]
    fn wifi_disconnect_requires_explicit_matching_decision() {
        for decision in [
            ReceiverCommand::Accept {
                peer: "wlan0".into(),
            },
            ReceiverCommand::DisconnectWifi {
                interface: "wlan1".into(),
            },
            ReceiverCommand::Stop,
            ReceiverCommand::DisconnectWifi {
                interface: "wlan0".into(),
            },
        ] {
            let (a, b) = UnixStream::pair().unwrap();
            let desktop = Desktop {
                channel: RefCell::new(Channel::new(a).unwrap()),
                stopped: AtomicBool::new(false),
            };
            let allow = decision
                == (ReceiverCommand::DisconnectWifi {
                    interface: "wlan0".into(),
                });
            let mut channel = Channel::new(b).unwrap();
            channel
                .send(&ReceiverCommand::DisconnectWifi {
                    interface: "wlan0".into(),
                })
                .unwrap();
            let client = thread::spawn(move || {
                let until = Instant::now() + Duration::from_secs(2);
                loop {
                    let (events, _) = channel.receive::<ReceiverEvent>().unwrap();
                    if events.contains(&ReceiverEvent::WifiConsent {
                        interface: "wlan0".into(),
                    }) {
                        break;
                    }
                    assert!(Instant::now() < until);
                    thread::sleep(Duration::from_millis(5));
                }
                channel.send(&decision).unwrap();
                channel
            });
            let start = Instant::now();
            assert_eq!(
                desktop.allow_disconnect("wlan0", || start.elapsed() > Duration::from_millis(700)),
                allow
            );
            client.join().unwrap();
        }
    }

    #[test]
    fn approval_matches_requested_peer_and_stop_disconnects() {
        let (a, b) = UnixStream::pair().unwrap();
        let desktop = Desktop {
            channel: RefCell::new(Channel::new(a).unwrap()),
            stopped: AtomicBool::new(false),
        };
        let peer = "aa:bb:cc:dd:ee:ff";
        let client = thread::spawn(move || {
            let mut channel = Channel::new(b).unwrap();
            let until = Instant::now() + Duration::from_secs(2);
            loop {
                let (events, _) = channel.receive::<ReceiverEvent>().unwrap();
                if events.iter().any(
                    |event| matches!(event, ReceiverEvent::Request { peer: p, .. } if p == peer),
                ) {
                    break;
                }
                assert!(Instant::now() < until);
                thread::sleep(Duration::from_millis(10));
            }
            channel
                .send(&ReceiverCommand::Accept {
                    peer: "wrong".into(),
                })
                .unwrap();
            channel
                .send(&ReceiverCommand::Accept { peer: peer.into() })
                .unwrap();
            channel
        });
        assert!(desktop.approve(peer, None, || false));
        let mut channel = client.join().unwrap();
        channel.send(&ReceiverCommand::Stop).unwrap();
        assert!(desktop.stopped());
    }
}
