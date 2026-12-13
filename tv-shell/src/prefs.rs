//! Runtime choices from the settings page, kept in
//! `$XDG_STATE_HOME/tv/settings.json`, over the declarative defaults in the
//! config's `settings` section. A choice only counts while its section is on
//! the settings page (`tv.settings.sections`); choosing the default again
//! drops the choice, so a later change of the NixOS option takes effect.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The runtime choices; `None`: the declarative default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Prefs {
    /// Minutes without input until standby; 0: never.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle_standby: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screensaver: Option<bool>,
    /// Seconds without input until the screensaver.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screensaver_delay: Option<u64>,
    /// A sway mode, `1920x1080@60.000Hz`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_mode: Option<String>,
    /// The screen chosen on the settings page (a sway output name).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_output: Option<String>,
}

pub fn path() -> PathBuf {
    if let Some(path) = std::env::var_os("TV_SETTINGS_STATE") {
        return PathBuf::from(path);
    }
    let base = std::env::var_os("XDG_STATE_HOME").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"),
        PathBuf::from,
    );
    base.join("tv").join("settings.json")
}

impl Prefs {
    /// The saved choices; none when the file is missing or unreadable.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                eprintln!("settings: ignoring {}: {e}", path.display());
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    /// Written to a temporary file and renamed, so a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let dir = path.parent().ok_or("no directory")?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let partial = path.with_extension("json.part");
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())? + "\n";
        std::fs::write(&partial, text).map_err(|e| format!("{}: {e}", partial.display()))?;
        std::fs::rename(&partial, path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// The config's `settings` section: what the page shows and the defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defaults {
    pub enable: bool,
    pub sections: Vec<String>,
    /// tv.power.enable: standby exists at all.
    pub power: bool,
    /// tv.power.idleStandby in minutes; 0: never.
    pub idle_standby: u32,
    pub screensaver: bool,
    pub screensaver_delay: u64,
    /// tv.display.mode.
    pub display_mode: Option<String>,
    /// tv.display.output: the outputs to show on, first connected wins;
    /// empty: an external screen before a built-in panel.
    pub display_output: Vec<String>,
    /// Wi-Fi profiles from the NixOS configuration (cannot be forgotten).
    pub wifi_profiles: Vec<String>,
    /// tv.volume.mode.
    pub volume: String,
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            enable: false,
            sections: Vec::new(),
            power: false,
            idle_standby: 0,
            screensaver: false,
            screensaver_delay: 600,
            display_mode: None,
            display_output: Vec::new(),
            wifi_profiles: Vec::new(),
            volume: "local".into(),
        }
    }
}

impl Defaults {
    pub fn from_config(settings: &Value) -> Self {
        let fallback = Self::default();
        let strings = |value: Option<&Value>| -> Vec<String> {
            value
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        let number = |value: Option<&Value>| value.and_then(Value::as_u64);
        Self {
            enable: settings.get("enable").and_then(Value::as_bool) == Some(true),
            sections: strings(settings.get("sections")),
            power: settings.get("power").and_then(Value::as_bool) == Some(true),
            idle_standby: number(settings.get("idleStandby"))
                .and_then(|m| u32::try_from(m).ok())
                .unwrap_or(fallback.idle_standby),
            screensaver: settings
                .pointer("/screensaver/enable")
                .and_then(Value::as_bool)
                == Some(true),
            screensaver_delay: number(settings.pointer("/screensaver/delay"))
                .filter(|d| *d > 0)
                .unwrap_or(fallback.screensaver_delay),
            display_mode: settings
                .pointer("/display/mode")
                .and_then(Value::as_str)
                .map(str::to_owned),
            display_output: match settings.pointer("/display/output") {
                Some(Value::String(name)) => vec![name.clone()],
                list => strings(list),
            },
            wifi_profiles: strings(settings.pointer("/wifi/profiles")),
            volume: settings
                .get("volume")
                .and_then(Value::as_str)
                .unwrap_or("local")
                .to_owned(),
        }
    }

    /// The section is on the page, so its runtime choice counts.
    pub fn shows(&self, section: &str) -> bool {
        self.enable && self.sections.iter().any(|s| s == section)
    }
}

/// What applies now: the defaults with the choices of the shown sections.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effective {
    /// Minutes; 0: never (also without tv.power).
    pub idle_standby: u32,
    pub screensaver: bool,
    pub screensaver_delay: u64,
    pub display_mode: Option<String>,
}

pub fn effective(defaults: &Defaults, prefs: &Prefs) -> Effective {
    let standby = if defaults.shows("standby") {
        prefs.idle_standby.unwrap_or(defaults.idle_standby)
    } else {
        defaults.idle_standby
    };
    let screensaver = defaults.shows("screensaver");
    Effective {
        idle_standby: if defaults.power { standby } else { 0 },
        screensaver: if screensaver {
            prefs.screensaver.unwrap_or(defaults.screensaver)
        } else {
            defaults.screensaver
        },
        screensaver_delay: if screensaver {
            prefs
                .screensaver_delay
                .unwrap_or(defaults.screensaver_delay)
        } else {
            defaults.screensaver_delay
        },
        display_mode: if defaults.shows("display") {
            prefs
                .display_mode
                .clone()
                .or_else(|| defaults.display_mode.clone())
        } else {
            defaults.display_mode.clone()
        },
    }
}

impl Effective {
    /// The screensaver runs: on, and before standby (if any).
    pub fn screensaver_first(&self) -> bool {
        self.screensaver
            && (self.idle_standby == 0
                || self.screensaver_delay < u64::from(self.idle_standby) * 60)
    }
}

/// The commands swayidle runs.
pub struct Commands {
    /// `tv-launch`, for `--screensaver on|off`.
    pub launch: String,
    /// `tv-power`, for `idle`.
    pub power: Option<String>,
}

/// swayidle's arguments (after the program), or `None` when nothing waits
/// for idle.
pub fn idle_args(effective: &Effective, commands: &Commands) -> Option<Vec<String>> {
    let mut args = vec!["-w".to_owned()];
    if effective.screensaver_first() {
        args.extend([
            "timeout".into(),
            effective.screensaver_delay.to_string(),
            format!("{} --screensaver on", commands.launch),
            "resume".into(),
            format!("{} --screensaver off", commands.launch),
        ]);
    }
    if let Some(power) = commands
        .power
        .as_ref()
        .filter(|_| effective.idle_standby > 0)
    {
        args.extend([
            "timeout".into(),
            (u64::from(effective.idle_standby) * 60).to_string(),
            format!("{power} idle"),
        ]);
    }
    (args.len() > 1).then_some(args)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn defaults() -> Defaults {
        Defaults::from_config(&json!({
            "enable": true,
            "sections": ["wifi", "standby", "screensaver", "display"],
            "power": true,
            "idleStandby": 30,
            "screensaver": {"enable": true, "delay": 300},
            "display": {"mode": "1920x1080@60Hz"},
            "wifi": {"profiles": ["wifi"]},
            "volume": "cec"
        }))
    }

    fn commands() -> Commands {
        Commands {
            launch: "/bin/tv-launch".into(),
            power: Some("/bin/tv-power".into()),
        }
    }

    #[test]
    fn reads_the_config_section() {
        let d = defaults();
        assert!(d.shows("wifi") && !d.shows("about"));
        assert_eq!(d.idle_standby, 30);
        assert_eq!(d.screensaver_delay, 300);
        assert_eq!(d.display_mode.as_deref(), Some("1920x1080@60Hz"));
        assert_eq!(d.wifi_profiles, ["wifi"]);
        assert_eq!(d.volume, "cec");
        let off = Defaults::from_config(&Value::Null);
        assert!(!off.enable && !off.shows("wifi"));
    }

    #[test]
    fn choices_override_defaults_only_for_shown_sections() {
        let prefs = Prefs {
            idle_standby: Some(120),
            screensaver: Some(false),
            screensaver_delay: Some(60),
            display_mode: Some("1280x720@60.000Hz".into()),
            display_output: None,
        };
        let e = effective(&defaults(), &prefs);
        assert_eq!(e.idle_standby, 120);
        assert!(!e.screensaver);
        assert_eq!(e.screensaver_delay, 60);
        assert_eq!(e.display_mode.as_deref(), Some("1280x720@60.000Hz"));
        let mut hidden = defaults();
        hidden.sections = vec!["wifi".into()];
        let e = effective(&hidden, &prefs);
        assert_eq!(e.idle_standby, 30);
        assert!(e.screensaver);
        assert_eq!(e.display_mode.as_deref(), Some("1920x1080@60Hz"));
        let mut powerless = defaults();
        powerless.power = false;
        assert_eq!(effective(&powerless, &prefs).idle_standby, 0);
    }

    #[test]
    fn swayidle_gets_the_screensaver_before_standby() {
        let e = effective(&defaults(), &Prefs::default());
        let args = idle_args(&e, &commands()).unwrap();
        assert_eq!(
            args,
            [
                "-w",
                "timeout",
                "300",
                "/bin/tv-launch --screensaver on",
                "resume",
                "/bin/tv-launch --screensaver off",
                "timeout",
                "1800",
                "/bin/tv-power idle"
            ]
        );
        let late = Prefs {
            screensaver_delay: Some(1800),
            ..Prefs::default()
        };
        let args = idle_args(&effective(&defaults(), &late), &commands()).unwrap();
        assert_eq!(args, ["-w", "timeout", "1800", "/bin/tv-power idle"]);
        let nothing = Prefs {
            idle_standby: Some(0),
            screensaver: Some(false),
            ..Prefs::default()
        };
        assert_eq!(
            idle_args(&effective(&defaults(), &nothing), &commands()),
            None
        );
        let saver_only = Prefs {
            idle_standby: Some(0),
            screensaver_delay: Some(7200),
            ..Prefs::default()
        };
        let args = idle_args(&effective(&defaults(), &saver_only), &commands()).unwrap();
        assert_eq!(args[2], "7200");
    }

    #[test]
    fn saves_and_loads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tv/settings.json");
        assert_eq!(Prefs::load(&path), Prefs::default());
        let prefs = Prefs {
            idle_standby: Some(15),
            ..Prefs::default()
        };
        prefs.save(&path).unwrap();
        assert_eq!(Prefs::load(&path), prefs);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"idleStandby\": 15"), "{text}");
        assert!(!text.contains("displayMode"), "{text}");
        std::fs::write(&path, "{").unwrap();
        assert_eq!(Prefs::load(&path), Prefs::default());
    }
}
