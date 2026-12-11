//! The app_id of the focused window, asked from sway over its IPC socket
//! (`$SWAYSOCK`). Used to hide the preview for apps whose toolkit reports
//! neither password fields nor its text reliably.

use serde_json::Value;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

const MAGIC: &[u8; 6] = b"i3-ipc";
const GET_TREE: u32 = 4;
const TIMEOUT: Duration = Duration::from_millis(500);

/// The app_id (or X11 class) of the focused window in a sway tree.
pub fn focused_app(node: &Value) -> Option<String> {
    if node.get("focused").and_then(Value::as_bool) == Some(true) {
        return node
            .get("app_id")
            .and_then(Value::as_str)
            .or_else(|| {
                node.pointer("/window_properties/class")
                    .and_then(Value::as_str)
            })
            .map(str::to_owned);
    }
    ["nodes", "floating_nodes"]
        .iter()
        .filter_map(|key| node.get(*key).and_then(Value::as_array))
        .flatten()
        .find_map(focused_app)
}

fn request(kind: u32) -> Result<Value, String> {
    let path = std::env::var_os("SWAYSOCK").ok_or("SWAYSOCK is not set")?;
    let mut stream = UnixStream::connect(&path).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(TIMEOUT))
        .map_err(|e| e.to_string())?;
    let mut message = MAGIC.to_vec();
    message.extend_from_slice(&0u32.to_le_bytes());
    message.extend_from_slice(&kind.to_le_bytes());
    stream.write_all(&message).map_err(|e| e.to_string())?;
    let mut header = [0u8; 14];
    stream.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[..6] != MAGIC {
        return Err("not an i3-ipc reply".into());
    }
    let length = u32::from_le_bytes(header[6..10].try_into().expect("4 bytes")) as usize;
    let mut payload = vec![0u8; length];
    stream.read_exact(&mut payload).map_err(|e| e.to_string())?;
    serde_json::from_slice(&payload).map_err(|e| e.to_string())
}

/// The focused window's app_id, if sway answers.
pub fn current() -> Option<String> {
    match request(GET_TREE) {
        Ok(tree) => focused_app(&tree),
        Err(e) => {
            eprintln!("tv-keyboardd: cannot ask sway for the focused app: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_the_focused_window() {
        let tree = json!({"nodes": [
            {"type": "output", "nodes": [
                {"type": "workspace", "nodes": [
                    {"app_id": "tv.launcher", "focused": false, "nodes": []},
                    {"app_id": "org.moonfin.linux", "focused": true, "nodes": []}
                ]}
            ]},
            {"type": "output", "nodes": [], "floating_nodes": [
                {"app_id": null, "focused": false, "window_properties": {"class": "X"}}
            ]}
        ]});
        assert_eq!(focused_app(&tree).as_deref(), Some("org.moonfin.linux"));
        let x11 = json!({"floating_nodes": [{"focused": true, "app_id": null, "window_properties": {"class": "Steam"}}]});
        assert_eq!(focused_app(&x11).as_deref(), Some("Steam"));
        assert_eq!(focused_app(&json!({"nodes": []})), None);
    }
}
