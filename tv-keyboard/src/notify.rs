//! systemd readiness and watchdog (`Type=notify`, `WatchdogSec=`), without
//! libsystemd: datagrams to `$NOTIFY_SOCKET`.

use std::os::unix::net::UnixDatagram;
use std::time::{Duration, Instant};

pub struct Notifier {
    socket: Option<(UnixDatagram, std::os::unix::net::SocketAddr)>,
    /// Half the watchdog timeout: how often to say we are alive.
    pub interval: Option<Duration>,
    last: Option<Instant>,
}

fn address(path: &str) -> Option<std::os::unix::net::SocketAddr> {
    use std::os::linux::net::SocketAddrExt;
    match path.strip_prefix('@') {
        Some(name) => std::os::unix::net::SocketAddr::from_abstract_name(name).ok(),
        None => std::os::unix::net::SocketAddr::from_pathname(path).ok(),
    }
}

/// The ping interval for `WATCHDOG_USEC` (meant for this process when
/// `WATCHDOG_PID` is unset or ours).
pub fn interval(usec: Option<&str>, pid: Option<&str>) -> Option<Duration> {
    if pid.is_some_and(|p| p != std::process::id().to_string()) {
        return None;
    }
    let usec: u64 = usec?.parse().ok().filter(|&u| u > 0)?;
    Some(Duration::from_micros(usec / 2))
}

impl Notifier {
    pub fn from_env() -> Notifier {
        let socket = std::env::var("NOTIFY_SOCKET").ok().and_then(|path| {
            let addr = address(&path)?;
            Some((UnixDatagram::unbound().ok()?, addr))
        });
        Notifier {
            socket,
            interval: interval(
                std::env::var("WATCHDOG_USEC").ok().as_deref(),
                std::env::var("WATCHDOG_PID").ok().as_deref(),
            ),
            last: None,
        }
    }

    fn send(&self, message: &str) {
        if let Some((socket, addr)) = &self.socket {
            let _ = socket.send_to_addr(message.as_bytes(), addr);
        }
    }

    pub fn ready(&self) {
        self.send("READY=1");
    }

    /// Pings the watchdog when due; returns when the next ping is due.
    pub fn alive(&mut self, now: Instant) -> Option<Instant> {
        let interval = self.interval?;
        if self.last.is_none_or(|last| now >= last + interval) {
            self.send("WATCHDOG=1");
            self.last = Some(now);
        }
        self.last.map(|last| last + interval)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watchdog_interval_is_half_the_timeout_for_this_process() {
        let me = std::process::id().to_string();
        assert_eq!(
            interval(Some("10000000"), None),
            Some(Duration::from_secs(5))
        );
        assert_eq!(
            interval(Some("10000000"), Some(&me)),
            Some(Duration::from_secs(5))
        );
        assert_eq!(interval(Some("10000000"), Some("1")), None);
        assert_eq!(interval(None, None), None);
        assert_eq!(interval(Some("0"), None), None);
    }

    #[test]
    fn sends_ready_and_pings() {
        let dir = std::env::temp_dir().join(format!("tv-keyboard-notify-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notify");
        let _ = std::fs::remove_file(&path);
        let receiver = UnixDatagram::bind(&path).unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut notifier = Notifier {
            socket: Some((
                UnixDatagram::unbound().unwrap(),
                address(path.to_str().unwrap()).unwrap(),
            )),
            interval: Some(Duration::from_secs(5)),
            last: None,
        };
        let mut buf = [0u8; 64];
        notifier.ready();
        let n = receiver.recv(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"READY=1");
        let now = Instant::now();
        assert_eq!(notifier.alive(now), Some(now + Duration::from_secs(5)));
        let n = receiver.recv(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"WATCHDOG=1");
        notifier.alive(now + Duration::from_secs(1));
        receiver.set_nonblocking(true).unwrap();
        assert!(receiver.recv(&mut buf).is_err(), "not due yet");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
