//! `/etc/tv/keyboard.json`, written by the NixOS module: the layout name,
//! and the theme and sizes the shell draws with. Read once at start; the
//! NixOS activation restarts the daemon when a switch changes it.

use crate::layout::{Layout, Spec};
use crate::phone::Cidr;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_PATH: &str = "/etc/tv/keyboard.json";

#[derive(Debug)]
pub struct Config {
    pub layout: Layout,
    /// App ids whose fields get no preview (`tv.keyboard.hidePreview`).
    pub quiet: Vec<String>,
    /// App ids that take a Backspace key as Back: the keyboard deletes
    /// through the input method (`tv.keyboard.backspaceIsBack`).
    pub no_backspace: Vec<String>,
    pub phone: PhoneConfig,
    pub raw: Value,
}

/// Typing from a phone (`tv.keyboard.phone`).
#[derive(Clone, Debug)]
pub struct PhoneConfig {
    pub enable: bool,
    pub port: u16,
    /// How long the server stays up after the keyboard was hidden.
    pub linger: Duration,
    /// Peers that may connect.
    pub allow: Vec<Cidr>,
    /// The host name or address in the QR code; found out when unset.
    pub host: Option<String>,
}

impl Default for PhoneConfig {
    fn default() -> PhoneConfig {
        PhoneConfig {
            enable: false,
            port: 8765,
            linger: Duration::from_secs(120),
            allow: [
                "10.0.0.0/8",
                "172.16.0.0/12",
                "192.168.0.0/16",
                "fc00::/7",
                "fe80::/10",
            ]
            .iter()
            .filter_map(|c| Cidr::parse(c))
            .collect(),
            host: None,
        }
    }
}

pub fn path() -> PathBuf {
    std::env::var_os("TV_KEYBOARD_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PATH.into())
}

/// The layout: `layoutFile` (the grid `tv-keyboard-layout` generated, which
/// the NixOS module writes), else `layout` as a grid or the name `"us"`.
fn layout(raw: &Value) -> Result<Layout, String> {
    if let Some(path) = raw.get("layoutFile").and_then(Value::as_str) {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let spec: Spec = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        return Layout::build(&spec);
    }
    match raw.get("layout").ok_or("no layout")? {
        Value::String(name) if name == "us" => Ok(Layout::us()),
        Value::String(name) => Err(format!(
            "unknown layout {name:?}: only us is built in, the NixOS module generates the others"
        )),
        grid => {
            Layout::build(&serde_json::from_value::<Spec>(grid.clone()).map_err(|e| e.to_string())?)
        }
    }
}

pub fn parse(text: &str) -> Result<Config, String> {
    let raw: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let layout = layout(&raw)?;
    let phone = phone(raw.get("phone"))?;
    Ok(Config {
        layout,
        quiet: app_ids(&raw, "hidePreview"),
        no_backspace: app_ids(&raw, "backspaceIsBack"),
        phone,
        raw,
    })
}

/// A list of app ids (empty when missing).
fn app_ids(raw: &Value, key: &str) -> Vec<String> {
    raw.get(key)
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// `phone`: `{enable, port, linger (seconds), allow (CIDRs), host}`.
fn phone(raw: Option<&Value>) -> Result<PhoneConfig, String> {
    let Some(raw) = raw.filter(|v| !v.is_null()) else {
        return Ok(PhoneConfig::default());
    };
    let default = PhoneConfig::default();
    let port = match raw.get("port").and_then(Value::as_u64) {
        Some(p) => u16::try_from(p)
            .ok()
            .filter(|&p| p > 0)
            .ok_or("phone: bad port")?,
        None => default.port,
    };
    let allow = match raw.get("allow").and_then(Value::as_array) {
        Some(list) => list
            .iter()
            .map(|c| {
                c.as_str()
                    .and_then(Cidr::parse)
                    .ok_or_else(|| format!("phone: bad address range {c}"))
            })
            .collect::<Result<_, _>>()?,
        None => default.allow,
    };
    Ok(PhoneConfig {
        enable: raw.get("enable").and_then(Value::as_bool).unwrap_or(false),
        port,
        linger: raw
            .get("linger")
            .and_then(Value::as_u64)
            .map_or(default.linger, Duration::from_secs),
        allow,
        host: raw.get("host").and_then(Value::as_str).map(str::to_owned),
    })
}

pub fn load(path: &Path) -> Result<Config, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_layout_and_keeps_the_rest() {
        let config = parse(r#"{"version":1,"layout":"us","theme":{"font":"Inter"}}"#).unwrap();
        assert_eq!(config.layout.name, "us");
        assert_eq!(config.raw["theme"]["font"], "Inter");
        assert!(config.quiet.is_empty());
        let config = parse(r#"{"layout":"us","hidePreview":["org.moonfin.linux"]}"#).unwrap();
        assert_eq!(config.quiet, ["org.moonfin.linux"]);
        assert!(config.no_backspace.is_empty());
        let config = parse(r#"{"layout":"us","backspaceIsBack":["org.moonfin.linux"]}"#).unwrap();
        assert_eq!(config.no_backspace, ["org.moonfin.linux"]);
    }

    #[test]
    fn phone_settings() {
        let config = parse(r#"{"layout":"us"}"#).unwrap();
        assert!(!config.phone.enable);
        let config = parse(
            r#"{"layout":"us","phone":{"enable":true,"port":9000,"linger":5,"allow":["192.168.1.0/24"],"host":null}}"#,
        )
        .unwrap();
        assert!(config.phone.enable);
        assert_eq!(config.phone.port, 9000);
        assert_eq!(config.phone.linger, Duration::from_secs(5));
        assert_eq!(config.phone.allow, [Cidr::parse("192.168.1.0/24").unwrap()]);
        assert_eq!(config.phone.host, None);
        assert!(parse(r#"{"layout":"us","phone":{"allow":["nope"]}}"#).is_err());
        assert!(parse(r#"{"layout":"us","phone":{"port":70000}}"#).is_err());
    }

    #[test]
    fn generated_layouts_load_from_a_file_or_inline() {
        let grid = r#"{"name":"de","language":"Deutsch","done":"Fertig","letters":["qwertzuiopü","asdfghjklöä","yxcvbnmß"],"symbols":["1234567890","@#€%&-+()/","=*\"':;!?°"]}"#;
        let inline = parse(&format!(r#"{{"layout":{grid}}}"#)).unwrap();
        assert_eq!(
            (inline.layout.name.as_str(), inline.layout.columns),
            ("de", 11.0)
        );
        let path =
            std::env::temp_dir().join(format!("tv-keyboard-layout-{}.json", std::process::id()));
        std::fs::write(&path, grid).unwrap();
        let text = serde_json::json!({"layout": "de", "layoutFile": path}).to_string();
        let loaded = parse(&text);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(loaded.unwrap().layout, inline.layout);
        assert!(
            parse(r#"{"layoutFile":"/nonexistent.json"}"#)
                .unwrap_err()
                .contains("nonexistent")
        );
        assert!(
            parse(
                r#"{"layout":{"name":"x","language":"","done":"","letters":[],"symbols":["1"]}}"#
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_unknown_layouts_and_bad_json() {
        assert!(parse(r#"{"layout":"xx"}"#).unwrap_err().contains("xx"));
        assert!(parse("{").is_err());
        assert!(parse("{}").is_err());
    }
}
