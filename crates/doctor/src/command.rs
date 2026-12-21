//! Read-only command execution with a deadline and bounded output capture.

use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const OUTPUT_LIMIT: usize = 128 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Success,
    Nonzero,
    Missing,
    Timeout,
    Unavailable,
    Truncated,
}

#[derive(Debug, Clone)]
pub struct Output {
    pub state: State,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn success(&self) -> bool {
        self.state == State::Success
    }

    pub fn reason(&self) -> &'static str {
        match self.state {
            State::Success => "Komut tamamlandı.",
            State::Nonzero => {
                "Komut başarısız oldu; servis, yetki veya bileşen durumu doğrulanamadı."
            }
            State::Missing => "Teşhis komutu kurulu değil veya PATH içinde bulunamadı.",
            State::Timeout => "Komut zaman sınırını aştı ve durduruldu.",
            State::Unavailable => "Komut çalıştırılamadı veya çıktısı okunamadı.",
            State::Truncated => "Çıktı boyutu sınırı aşıldı; eksik çıktıdan karar verilmedi.",
        }
    }
}

pub trait Runner {
    fn run(&self, program: &str, args: &[&str]) -> Output;
}

pub struct SystemRunner {
    pub timeout: Duration,
}

fn capture(mut pipe: impl Read) -> io::Result<(String, bool)> {
    let mut kept = Vec::new();
    let mut buffer = [0u8; 8192];
    let mut truncated = false;
    loop {
        let size = pipe.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        let remaining = OUTPUT_LIMIT.saturating_sub(kept.len());
        kept.extend_from_slice(&buffer[..size.min(remaining)]);
        truncated |= size > remaining;
    }
    Ok((String::from_utf8_lossy(&kept).into_owned(), truncated))
}

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> Output {
        let empty = |state| Output {
            state,
            stdout: String::new(),
            stderr: String::new(),
        };
        // Some emulators report an absent executable as a child exit, not ENOENT.
        let absent = if program.contains('/') {
            matches!(std::path::Path::new(program).try_exists(), Ok(false))
        } else {
            ["/usr/sbin", "/usr/bin", "/sbin", "/bin"]
                .iter()
                .all(|dir| {
                    matches!(
                        std::path::Path::new(dir).join(program).try_exists(),
                        Ok(false)
                    )
                })
        };
        if absent {
            return empty(State::Missing);
        }
        // Never invoke a shell or request sudo. Locale is fixed for parsers.
        let mut child = match Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                return empty(if error.kind() == io::ErrorKind::NotFound {
                    State::Missing
                } else {
                    State::Unavailable
                })
            }
        };
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        // Drain both streams concurrently so a full pipe cannot deadlock the child.
        let out_reader = thread::spawn(move || capture(stdout));
        let err_reader = thread::spawn(move || capture(stderr));
        let started = Instant::now();
        let mut state = loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    break if status.success() {
                        State::Success
                    } else {
                        State::Nonzero
                    }
                }
                Ok(None) if started.elapsed() < self.timeout => {
                    thread::sleep(Duration::from_millis(20))
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break State::Timeout;
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break State::Unavailable;
                }
            }
        };
        // Do not wait forever for a helper's descendants to close inherited pipes.
        while (!out_reader.is_finished() || !err_reader.is_finished())
            && started.elapsed() < self.timeout
        {
            thread::sleep(Duration::from_millis(10));
        }
        if !out_reader.is_finished() || !err_reader.is_finished() {
            return empty(State::Timeout);
        }
        let out = out_reader.join().ok().and_then(Result::ok);
        let err = err_reader.join().ok().and_then(Result::ok);
        let (Some((stdout, out_cut)), Some((stderr, err_cut))) = (out, err) else {
            return empty(State::Unavailable);
        };
        if matches!(state, State::Success | State::Nonzero) && (out_cut || err_cut) {
            state = State::Truncated;
        }
        Output {
            state,
            stdout,
            stderr,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_limits_memory_without_stopping_pipe_drain() {
        let data = vec![b'x'; OUTPUT_LIMIT + 400];
        let (text, truncated) = capture(data.as_slice()).unwrap();
        assert!(truncated);
        assert_eq!(text.len(), OUTPUT_LIMIT);
    }

    #[test]
    fn missing_command_is_not_reported_as_unsupported_hardware() {
        let runner = SystemRunner {
            timeout: Duration::from_secs(1),
        };
        assert_eq!(
            runner.run("/pardus-cast/nonexistent-command", &[]).state,
            State::Missing
        );
    }

    #[cfg(unix)]
    #[test]
    fn stalled_command_is_killed_within_deadline() {
        let runner = SystemRunner {
            timeout: Duration::from_millis(100),
        };
        let start = Instant::now();
        assert_eq!(runner.run("/bin/sleep", &["3"]).state, State::Timeout);
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
