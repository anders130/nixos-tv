//! The shell's socket: JSON lines out (hello, look, state), pointer presses
//! and readiness in. Writes never block: each shell has an outgoing buffer,
//! flushed when the socket can take more; a shell that falls too far behind
//! is dropped (it reconnects and gets the full state).

use serde::Deserialize;
use serde_json::Value;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

const BACKLOG: usize = 1 << 20;

pub fn default_path() -> PathBuf {
    if let Some(path) = std::env::var_os("TV_KEYBOARD_SOCKET") {
        return path.into();
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    Path::new(&runtime).join("tv-keyboard.sock")
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Request {
    Press {
        row: usize,
        col: usize,
    },
    /// The shell can (or no longer can) draw the keyboard.
    Ready {
        ready: bool,
    },
}

struct Client {
    stream: UnixStream,
    input: Vec<u8>,
    output: Vec<u8>,
    ready: bool,
}

impl Client {
    fn queue(&mut self, message: &Value) {
        self.output
            .extend_from_slice(message.to_string().as_bytes());
        self.output.push(b'\n');
    }

    /// Writes what the socket takes; false when the shell is gone or too slow.
    fn flush(&mut self) -> bool {
        while !self.output.is_empty() {
            match self.stream.write(&self.output) {
                Ok(0) => return false,
                Ok(n) => {
                    self.output.drain(..n);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return false,
            }
        }
        self.output.len() <= BACKLOG
    }
}

pub struct Server {
    listener: UnixListener,
    clients: Vec<Client>,
}

impl Server {
    pub fn bind(path: &Path) -> std::io::Result<Server> {
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path)?;
        listener.set_nonblocking(true)?;
        Ok(Server {
            listener,
            clients: Vec::new(),
        })
    }

    /// The sockets to poll, each with whether it has output waiting.
    pub fn fds(&self) -> Vec<(BorrowedFd<'_>, bool)> {
        std::iter::once((self.listener.as_fd(), false))
            .chain(
                self.clients
                    .iter()
                    .map(|c| (c.stream.as_fd(), !c.output.is_empty())),
            )
            .collect()
    }

    /// Whether a connected shell is ready to draw.
    pub fn ready(&self) -> bool {
        self.clients.iter().any(|c| c.ready)
    }

    /// Takes new shells and greets each with `greeting`.
    pub fn accept(&mut self, greeting: &[Value]) {
        while let Ok((stream, _)) = self.listener.accept() {
            if stream.set_nonblocking(true).is_err() {
                continue;
            }
            let mut client = Client {
                stream,
                input: Vec::new(),
                output: Vec::new(),
                ready: false,
            };
            greeting.iter().for_each(|m| client.queue(m));
            if client.flush() {
                self.clients.push(client);
            }
        }
    }

    /// Reads what the shells sent and writes what they are owed; drops the
    /// ones that left.
    pub fn read(&mut self) -> Vec<Request> {
        let mut requests = Vec::new();
        self.clients.retain_mut(|client| {
            let mut chunk = [0u8; 1024];
            loop {
                match client.stream.read(&mut chunk) {
                    Ok(0) => return false,
                    Ok(n) => client.input.extend_from_slice(&chunk[..n]),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => return false,
                }
            }
            while let Some(end) = client.input.iter().position(|&b| b == b'\n') {
                let raw: Vec<u8> = client.input.drain(..=end).collect();
                match serde_json::from_slice::<Request>(&raw) {
                    Ok(Request::Ready { ready }) => client.ready = ready,
                    Ok(request) => requests.push(request),
                    Err(e) => eprintln!("tv-keyboardd: ignoring a message from the shell: {e}"),
                }
            }
            client.flush()
        });
        requests
    }

    pub fn broadcast(&mut self, message: &Value) {
        self.clients.retain_mut(|client| {
            client.queue(message);
            client.flush()
        });
    }
}

/// `tv-keyboardd state`: prints the daemon's current state line.
pub fn print_state(path: &Path) -> Result<(), String> {
    let stream = UnixStream::connect(path).map_err(|e| format!("{}: {e}", path.display()))?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    let reader = std::io::BufReader::new(stream);
    for line in std::io::BufRead::lines(reader) {
        let line = line.map_err(|e| e.to_string())?;
        let message: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if message["type"] == "state" {
            println!("{line}");
            return Ok(());
        }
    }
    Err("the daemon sent no state".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{BufRead, BufReader};

    fn socket(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tv-keyboard-{name}-{}.sock", std::process::id()))
    }

    #[test]
    fn greets_broadcasts_and_reads_presses() {
        let path = socket("server");
        let mut server = Server::bind(&path).unwrap();
        let mut shell = UnixStream::connect(&path).unwrap();
        server.accept(&[json!({"type": "hello"})]);
        server.broadcast(&json!({"type": "state", "visible": true}));
        let mut reader = BufReader::new(shell.try_clone().unwrap());
        let mut first = String::new();
        reader.read_line(&mut first).unwrap();
        assert_eq!(first.trim(), r#"{"type":"hello"}"#);
        let mut second = String::new();
        reader.read_line(&mut second).unwrap();
        assert!(second.contains("visible"));
        assert!(!server.ready());
        shell
            .write_all(b"{\"type\":\"press\",\"row\":1,\"col\":2}\nnot json\n{\"type\":\"ready\",\"ready\":true}\n")
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(server.read(), vec![Request::Press { row: 1, col: 2 }]);
        assert!(server.ready());
        drop(reader);
        drop(shell);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(server.read().is_empty());
        assert_eq!(server.fds().len(), 1);
        assert!(!server.ready(), "a shell that left draws nothing");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_shell_that_does_not_read_never_blocks_and_is_dropped() {
        let path = socket("slow");
        let mut server = Server::bind(&path).unwrap();
        let _shell = UnixStream::connect(&path).unwrap();
        server.accept(&[]);
        let big = json!({"type": "state", "pad": "x".repeat(64 * 1024)});
        for _ in 0..64 {
            server.broadcast(&big);
        }
        assert_eq!(server.fds().len(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn print_state_skips_to_the_state_line() {
        let path = socket("print");
        let mut server = Server::bind(&path).unwrap();
        let printer = {
            let path = path.clone();
            std::thread::spawn(move || print_state(&path))
        };
        for _ in 0..100 {
            server.accept(&[json!({"type": "hello"}), json!({"type": "state"})]);
            if server.fds().len() > 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(printer.join().unwrap().is_ok());
        let _ = std::fs::remove_file(&path);
    }
}
