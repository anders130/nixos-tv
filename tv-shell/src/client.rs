//! The CLIs' side of the socket: send one request, wait for its reply.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use crate::protocol::{Event, Request, line};

const CONNECT_POLL: Duration = Duration::from_millis(100);

/// The daemon's reply to `request`. It may be restarting, so connecting is
/// retried for `connect_for`; the reply may take `limit`.
pub fn request(
    socket: &Path,
    request: &Request,
    connect_for: Duration,
    limit: Duration,
) -> Result<Event, String> {
    let mut stream = connect(socket, connect_for)?;
    stream
        .set_read_timeout(Some(limit))
        .map_err(|e| e.to_string())?;
    stream
        .write_all(line(request).as_bytes())
        .map_err(|e| format!("{}: {e}", socket.display()))?;
    for text in BufReader::new(stream).lines() {
        let text = text.map_err(|e| format!("no reply from the launcher daemon: {e}"))?;
        match serde_json::from_str::<Event>(&text) {
            Ok(
                Event::Hello { .. }
                | Event::State(_)
                | Event::Clock(_)
                | Event::Reload
                | Event::PowerMenu
                | Event::Wallpaper { .. }
                | Event::Settings(_),
            )
            | Err(_) => {}
            // Broadcast to every client; a reply only to `screensaver`.
            Ok(Event::Screensaver { .. }) if !matches!(request, Request::Screensaver { .. }) => {}
            Ok(reply) => return Ok(reply),
        }
    }
    Err("the launcher daemon closed the connection".into())
}

fn connect(socket: &Path, connect_for: Duration) -> Result<UnixStream, String> {
    let start = Instant::now();
    loop {
        match UnixStream::connect(socket) {
            Ok(stream) => return Ok(stream),
            Err(e) if start.elapsed() >= connect_for => {
                return Err(format!(
                    "cannot reach the launcher daemon at {}: {e}",
                    socket.display()
                ));
            }
            Err(_) => thread::sleep(CONNECT_POLL),
        }
    }
}
