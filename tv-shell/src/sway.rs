//! The bit of sway IPC the launcher needs: run a command, the app windows
//! and the workspace the screen shows. Message framing: `i3-ipc`, payload
//! length and type (native endian u32), then the JSON payload. Plus a peek
//! at the backstage output (`grim`), where apps come up out of sight.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::process;

pub const LAUNCHER_APP_ID: &str = "tv.launcher";
const MAGIC: &[u8; 6] = b"i3-ipc";
const RUN_COMMAND: u32 = 0;
const GET_OUTPUTS: u32 = 3;
const GET_TREE: u32 = 4;
const TIMEOUT: Duration = Duration::from_secs(2);
const GRAB_LIMIT: Duration = Duration::from_secs(2);
/// A backstage pixel brighter than this counts as drawn (0..255).
const LIT: u8 = 16;

/// An app window: its container's size, whether it is fullscreen and the
/// workspace it is on. (Sway's `geometry` keeps the size the window first
/// asked for, so it says nothing about what the app has drawn since.)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: i64,
    pub pid: u32,
    pub size: (i64, i64),
    pub fullscreen: bool,
    pub workspace: String,
}

/// What the launch logic and the starting watch ask of the compositor.
pub trait Windows {
    /// Every app window (not the launcher).
    fn windows(&self) -> Vec<Window>;
    /// The workspace on the screen.
    fn shown(&self) -> Option<String>;
    /// Moves `window` to `workspace` on the screen and shows it there.
    fn show(&self, window: &Window, workspace: &str);
    /// Shows the launcher and gives it the focus.
    fn focus_launcher(&self);
    /// Most of the backstage output is drawn, not black.
    fn backstage_lit(&self) -> bool;
}

/// `backstage`: the virtual output apps come up on
/// (`TV_LAUNCHERD_BACKSTAGE`).
pub struct Sway {
    socket: Option<PathBuf>,
    backstage: Option<String>,
}

impl Sway {
    pub fn from_env() -> Self {
        Self {
            socket: std::env::var_os("SWAYSOCK").map(PathBuf::from),
            backstage: std::env::var("TV_LAUNCHERD_BACKSTAGE").ok(),
        }
    }

    /// A connection that has sent `kind` with `payload`; `timeout` bounds
    /// each read (`None`: wait for events).
    pub fn send(
        &self,
        kind: u32,
        payload: &str,
        timeout: Option<Duration>,
    ) -> Result<UnixStream, String> {
        let path = self.socket.as_ref().ok_or("SWAYSOCK is not set")?;
        let mut stream =
            UnixStream::connect(path).map_err(|e| format!("{}: {e}", path.display()))?;
        stream
            .set_read_timeout(timeout)
            .map_err(|e| e.to_string())?;
        stream
            .write_all(&frame(kind, payload))
            .map_err(|e| e.to_string())?;
        Ok(stream)
    }

    fn request(&self, kind: u32, payload: &str) -> Result<Value, String> {
        receive(&mut self.send(kind, payload, Some(TIMEOUT))?)
    }

    pub fn tree(&self) -> Option<Value> {
        self.request(GET_TREE, "")
            .map_err(|e| eprintln!("sway: get_tree: {e}"))
            .ok()
    }

    pub fn backstage(&self) -> Option<&str> {
        self.backstage.as_deref()
    }

    pub fn run(&self, command: &str) {
        if let Err(e) = self.request(RUN_COMMAND, command) {
            eprintln!("sway: {command}: {e}");
        }
    }

    /// `command`, an error unless every part of it succeeded.
    pub fn command(&self, command: &str) -> Result<(), String> {
        let reply = self.request(RUN_COMMAND, command)?;
        let failed: Vec<&str> = reply
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r.get("success").and_then(Value::as_bool) != Some(true))
            .map(|r| r.get("error").and_then(Value::as_str).unwrap_or("failed"))
            .collect();
        if failed.is_empty() {
            Ok(())
        } else {
            Err(format!("sway: {command}: {}", failed.join("; ")))
        }
    }

    pub fn outputs(&self) -> Result<Value, String> {
        self.request(GET_OUTPUTS, "")
    }
}

impl Windows for Sway {
    fn windows(&self) -> Vec<Window> {
        self.tree().map(|tree| windows(&tree)).unwrap_or_default()
    }

    fn shown(&self) -> Option<String> {
        shown(&self.tree()?).map(str::to_owned)
    }

    fn show(&self, window: &Window, workspace: &str) {
        let mut command = format!(
            "[con_id={}] move container to workspace \"{workspace}\"; workspace \"{workspace}\"",
            window.id
        );
        if let Some(screen) = self
            .tree()
            .as_ref()
            .and_then(|tree| screen(tree).map(str::to_owned))
        {
            command.push_str(&format!("; move workspace to output \"{screen}\""));
        }
        self.run(&command);
    }

    fn focus_launcher(&self) {
        self.run(&format!(
            r#"[app_id="^{}$"] focus"#,
            LAUNCHER_APP_ID.replace('.', r"\.")
        ));
    }

    fn backstage_lit(&self) -> bool {
        let Some(output) = &self.backstage else {
            return false;
        };
        match process::succeed(
            Command::new("grim").args(["-o", output, "-s", "0.05", "-t", "ppm", "-"]),
            GRAB_LIMIT,
        ) {
            Ok(grab) => lit(&grab.stdout),
            Err(e) => {
                eprintln!("sway: grim: {e}");
                false
            }
        }
    }
}

/// More than half of a binary PPM's pixels are brighter than black.
fn lit(ppm: &[u8]) -> bool {
    let mut fields = 0;
    let mut start = 0;
    let mut in_field = false;
    for (index, byte) in ppm.iter().enumerate() {
        if byte.is_ascii_whitespace() {
            if in_field {
                fields += 1;
                in_field = false;
                if fields == 4 {
                    start = index + 1;
                    break;
                }
            }
        } else {
            in_field = true;
        }
    }
    let pixels = ppm.get(start..).unwrap_or_default().as_chunks::<3>().0;
    !pixels.is_empty()
        && pixels.iter().filter(|p| p.iter().any(|&c| c > LIT)).count() * 2 > pixels.len()
}

fn frame(kind: u32, payload: &str) -> Vec<u8> {
    let mut message = Vec::with_capacity(14 + payload.len());
    message.extend_from_slice(MAGIC);
    message.extend_from_slice(
        &u32::try_from(payload.len())
            .unwrap_or(u32::MAX)
            .to_ne_bytes(),
    );
    message.extend_from_slice(&kind.to_ne_bytes());
    message.extend_from_slice(payload.as_bytes());
    message
}

fn payload_length(header: &[u8; 14]) -> Result<usize, String> {
    if &header[..6] != MAGIC {
        return Err("not an i3-ipc reply".into());
    }
    let bytes: [u8; 4] = header[6..10].try_into().map_err(|_| "short header")?;
    usize::try_from(u32::from_ne_bytes(bytes)).map_err(|e| e.to_string())
}

/// One message (a reply or an event) from sway.
pub fn receive(stream: &mut UnixStream) -> Result<Value, String> {
    let mut header = [0u8; 14];
    stream.read_exact(&mut header).map_err(|e| e.to_string())?;
    let length = payload_length(&header)?;
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).map_err(|e| e.to_string())?;
    serde_json::from_slice(&body).map_err(|e| e.to_string())
}

pub fn children(node: &Value) -> impl Iterator<Item = &Value> {
    ["nodes", "floating_nodes"]
        .into_iter()
        .filter_map(|key| node.get(key).and_then(Value::as_array))
        .flatten()
}

/// A window (only views have a pid), whatever its app id, even none.
pub fn is_view(node: &Value) -> bool {
    node.get("pid").is_some_and(Value::is_u64)
}

pub fn is_launcher(node: &Value) -> bool {
    node.get("app_id").and_then(Value::as_str) == Some(LAUNCHER_APP_ID)
}

fn is_app(node: &Value) -> bool {
    is_view(node) && !is_launcher(node)
}

fn collect(node: &Value, workspace: &str, found: &mut Vec<Window>) {
    let workspace = if node.get("type").and_then(Value::as_str) == Some("workspace") {
        node.get("name").and_then(Value::as_str).unwrap_or_default()
    } else {
        workspace
    };
    if is_app(node) {
        let rect = |name| {
            node.get("rect")
                .and_then(|rect| rect.get(name))
                .and_then(Value::as_i64)
                .unwrap_or(0)
        };
        if let (Some(id), Some(pid)) = (
            node.get("id").and_then(Value::as_i64),
            node.get("pid")
                .and_then(Value::as_u64)
                .and_then(|pid| u32::try_from(pid).ok()),
        ) {
            found.push(Window {
                id,
                pid,
                size: (rect("width"), rect("height")),
                fullscreen: node.get("fullscreen_mode").and_then(Value::as_i64) == Some(1),
                workspace: workspace.to_owned(),
            });
        }
    }
    for child in children(node) {
        collect(child, workspace, found);
    }
}

fn windows(tree: &Value) -> Vec<Window> {
    let mut found = Vec::new();
    collect(tree, "", &mut found);
    found
}

fn outputs(tree: &Value) -> impl Iterator<Item = &Value> {
    children(tree).filter(|node| node.get("type").and_then(Value::as_str) == Some("output"))
}

fn is_screen(name: &str) -> bool {
    !name.starts_with("__") && !name.starts_with("HEADLESS-")
}

/// The real screen: the first output that is neither sway's internal one nor
/// a virtual (`HEADLESS-n`) output.
fn screen(tree: &Value) -> Option<&str> {
    outputs(tree)
        .filter_map(|node| node.get("name").and_then(Value::as_str))
        .find(|name| is_screen(name))
}

/// The screen's current workspace: the first in its focus order.
fn shown(tree: &Value) -> Option<&str> {
    let output = outputs(tree).find(|node| {
        node.get("name")
            .and_then(Value::as_str)
            .is_some_and(is_screen)
    })?;
    let current = output.get("focus")?.as_array()?.first()?.as_i64()?;
    children(output)
        .find(|node| node.get("id").and_then(Value::as_i64) == Some(current))?
        .get("name")?
        .as_str()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn tree() -> Value {
        json!({"type": "root", "nodes": [
            {"type": "output", "name": "__i3", "nodes": []},
            {"type": "output", "name": "HEADLESS-1", "focus": [20], "nodes": [
                {"type": "workspace", "id": 20, "name": "apps", "nodes": [
                    {"id": 7, "pid": 70, "app_id": "org.moonfin.linux", "nodes": [], "fullscreen_mode": 1,
                     "rect": {"width": 1920, "height": 1080}},
                ]},
            ]},
            {"type": "output", "name": "HDMI-A-1", "focus": [11, 10], "nodes": [
                {"type": "workspace", "id": 10, "name": "home", "nodes": [
                    {"id": 4, "pid": 40, "app_id": "tv.launcher", "nodes": []},
                ]},
                {"type": "workspace", "id": 11, "name": "app-youtube", "nodes": [], "floating_nodes": [
                    {"id": 8, "pid": 80, "app_id": null, "window_properties": {"class": "x"}, "nodes": [],
                     "rect": {"width": 800, "height": 600}},
                ]},
            ]},
        ]})
    }

    #[test]
    fn frames_a_message() {
        let message = frame(GET_TREE, "ab");
        assert_eq!(&message[..6], MAGIC);
        let header: [u8; 14] = message[..14].try_into().unwrap();
        assert_eq!(payload_length(&header).unwrap(), 2);
        assert_eq!(&message[10..14], &GET_TREE.to_ne_bytes());
        assert_eq!(&message[14..], b"ab");
    }

    #[test]
    fn rejects_a_foreign_header() {
        assert!(payload_length(&[0u8; 14]).is_err());
    }

    #[test]
    fn app_windows_with_their_workspaces() {
        assert_eq!(
            windows(&tree()),
            [
                Window {
                    id: 7,
                    pid: 70,
                    size: (1920, 1080),
                    fullscreen: true,
                    workspace: "apps".into(),
                },
                Window {
                    id: 8,
                    pid: 80,
                    size: (800, 600),
                    fullscreen: false,
                    workspace: "app-youtube".into(),
                },
            ]
        );
    }

    #[test]
    fn the_screen_and_what_it_shows() {
        assert_eq!(screen(&tree()), Some("HDMI-A-1"));
        assert_eq!(shown(&tree()), Some("app-youtube"));
        assert_eq!(screen(&json!({"nodes": []})), None);
    }

    #[test]
    fn a_drawn_backstage_is_lit() {
        let ppm = |pixel: [u8; 3]| {
            let mut data = b"P6\n2 2\n255\n".to_vec();
            for _ in 0..4 {
                data.extend_from_slice(&pixel);
            }
            data
        };
        assert!(lit(&ppm([36, 36, 36])));
        assert!(!lit(&ppm([0, 0, 2])));
        assert!(!lit(b""));
    }
}
