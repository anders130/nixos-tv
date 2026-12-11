//! `/etc/tv/launcher.json`, as rendered by the NixOS module. Apps are read one
//! by one, so a broken entry costs only that tile; the look sections
//! (`theme`, `layout`, `clock`, `power`, `settings`, `screensaver`) are passed
//! through to the shell untouched.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const VERSION: u64 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    /// May stay in the background (frozen) when the launcher comes back.
    #[serde(default = "yes")]
    pub background: bool,
}

fn yes() -> bool {
    true
}

/// `tv.launcher.background`: apps left for the launcher stay alive out of
/// sight (frozen when `freeze`), at most `max` apps running at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Background {
    pub enable: bool,
    pub max: usize,
    pub freeze: bool,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            enable: true,
            max: 3,
            freeze: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub apps: Vec<App>,
    pub background: Background,
    pub theme: Value,
    pub layout: Value,
    pub clock: Value,
    pub wallpaper: Value,
    /// `tv.power`: whether the shell offers the power menu.
    pub power: Value,
    /// `tv.settings`: the settings page's sections and the declarative
    /// defaults its runtime choices override.
    pub settings: Value,
    /// `tv.screensaver`: the slideshow's look (interval, pan).
    pub screensaver: Value,
}

impl Config {
    pub fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|app| app.id == id)
    }
}

/// A config that loaded, with what was skipped on the way.
#[derive(Debug)]
pub struct Loaded {
    pub config: Config,
    pub warnings: Vec<String>,
}

pub fn load(path: &Path) -> Result<Loaded, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn parse(text: &str) -> Result<Loaded, String> {
    let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let Value::Object(mut root) = root else {
        return Err("not a JSON object".into());
    };
    match root.get("version").and_then(Value::as_u64) {
        Some(VERSION) => {}
        other => return Err(format!("version {other:?}, expected {VERSION}")),
    }
    let mut warnings = Vec::new();
    let apps = match root.remove("apps") {
        Some(Value::Array(entries)) => apps(entries, &mut warnings),
        None => Vec::new(),
        Some(_) => return Err("apps is not a list".into()),
    };
    let background = match root.remove("background") {
        None | Some(Value::Null) => Background::default(),
        Some(value) => serde_json::from_value(value).map_err(|e| format!("background: {e}"))?,
    };
    let mut section = |name: &str| root.remove(name).unwrap_or(Value::Null);
    Ok(Loaded {
        config: Config {
            apps,
            background,
            theme: section("theme"),
            layout: section("layout"),
            clock: section("clock"),
            wallpaper: section("wallpaper"),
            power: section("power"),
            settings: section("settings"),
            screensaver: section("screensaver"),
        },
        warnings,
    })
}

fn apps(entries: Vec<Value>, warnings: &mut Vec<String>) -> Vec<App> {
    let mut apps: Vec<App> = Vec::with_capacity(entries.len());
    for (index, entry) in entries.into_iter().enumerate() {
        match serde_json::from_value::<App>(entry) {
            Ok(app) if app.id.is_empty() => warnings.push(format!("app {index}: empty id")),
            Ok(app) if apps.iter().any(|seen| seen.id == app.id) => {
                warnings.push(format!("app {index}: duplicate id {}", app.id));
            }
            Ok(app) => apps.push(app),
            Err(e) => warnings.push(format!("app {index}: {e}")),
        }
    }
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = r##"{
        "version": 1,
        "apps": [
            {"id": "youtube", "name": "YouTube", "command": "chromium", "order": 10,
             "description": "Videos", "color": "#FF0033", "icon": "/nix/store/x.png"},
            {"id": "moonfin", "name": "Moonfin", "command": "moonfin", "order": 20,
             "description": "", "color": null, "icon": null}
        ],
        "theme": {"font": "Inter"},
        "layout": {"cardWidth": 320},
        "clock": {"enable": true},
        "wallpaper": {"enable": true}
    }"##;

    #[test]
    fn reads_apps_in_file_order_and_passes_sections_through() {
        let loaded = parse(FULL).unwrap();
        let ids: Vec<_> = loaded.config.apps.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["youtube", "moonfin"]);
        assert_eq!(loaded.config.apps[0].color.as_deref(), Some("#FF0033"));
        assert_eq!(loaded.config.apps[1].icon, None);
        assert_eq!(loaded.config.theme["font"], "Inter");
        assert_eq!(loaded.config.layout["cardWidth"], 320);
        assert_eq!(loaded.config.clock["enable"], true);
        assert_eq!(loaded.config.wallpaper["enable"], true);
        assert!(loaded.warnings.is_empty());
    }

    #[test]
    fn a_broken_app_is_skipped_not_the_file() {
        let loaded = parse(
            r#"{"version": 1, "apps": [
                {"id": "a", "name": "A"},
                {"id": "b", "name": "B", "command": "b"},
                {"id": "b", "name": "B2", "command": "b2"},
                {"id": "", "name": "E", "command": "e"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(loaded.config.apps.len(), 1);
        assert_eq!(loaded.config.apps[0].name, "B");
        assert_eq!(loaded.warnings.len(), 3, "{:?}", loaded.warnings);
    }

    #[test]
    fn rejects_what_is_not_a_launcher_config() {
        assert!(parse("[]").is_err());
        assert!(parse("{").is_err());
        assert!(parse(r#"{"apps": []}"#).is_err(), "no version");
        assert!(parse(r#"{"version": 2}"#).is_err());
        assert!(parse(r#"{"version": 1, "apps": {}}"#).is_err());
    }

    #[test]
    fn missing_sections_are_null() {
        let loaded = parse(r#"{"version": 1}"#).unwrap();
        assert!(loaded.config.apps.is_empty());
        assert!(loaded.config.theme.is_null());
    }

    #[test]
    fn background_defaults_and_overrides() {
        let config = parse(FULL).unwrap().config;
        assert_eq!(config.background, Background::default());
        assert!(config.apps[0].background);
        let config = parse(
            r#"{"version": 1, "background": {"enable": true, "max": 1, "freeze": false},
                "apps": [{"id": "a", "name": "A", "command": "a", "background": false}]}"#,
        )
        .unwrap()
        .config;
        assert_eq!(config.background.max, 1);
        assert!(!config.background.freeze);
        assert!(!config.apps[0].background);
    }

    #[test]
    fn looks_apps_up_by_id() {
        let config = parse(FULL).unwrap().config;
        assert_eq!(config.app("moonfin").unwrap().command, "moonfin");
        assert!(config.app("nope").is_none());
    }
}
