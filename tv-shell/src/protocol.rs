//! The socket protocol (v1): one JSON object per line. The daemon greets with
//! `hello`, then sends `state` on connect and after every change; requests
//! (`launch`, `close`, `restart`, `home`, `power`, `power_menu`,
//! `screensaver`, and `gone` from an ending app unit) get a `launched`,
//! `closed`, `home`, `power`, `screensaver` or `error` reply; `settings` and
//! `setting` (the settings page) are answered with a `settings` event to
//! every shell; `clock` comes every minute, `wallpaper` with each new
//! picture, `screensaver` when it comes or goes, `reload` when the shell's
//! QML changed, `power_menu` when the shell should open its power menu; the
//! shell reports its `screen` size.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{App, Config};
pub use crate::launch::Outcome;
pub use crate::settings::{Page, Section};

pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Launch {
        id: String,
    },
    /// Stops the app (thawed first, so it can save) and waits until it is gone.
    Close {
        id: String,
    },
    /// Close, then launch.
    Restart {
        id: String,
    },
    Home,
    /// An app's unit ended (its `ExecStopPost`), by [unit id](crate::units::unit_id).
    Gone {
        id: String,
    },
    /// The shell's screen in device pixels (for the thumbnail width).
    Screen {
        width: u32,
        height: u32,
    },
    /// A power action from the shell's power menu, run by `tv-power`.
    Power {
        action: PowerAction,
    },
    /// Home, then the shell opens its power menu (`tv-home --power`, the
    /// remote's long press on the power key).
    PowerMenu,
    /// The settings page wants a section; it comes as a `settings` event to
    /// every shell (no reply on this connection).
    Settings {
        section: Section,
    },
    /// A choice on the settings page: `action` of the row's actions with
    /// its `value`; `secret` is a Wi-Fi password (never logged). The
    /// section comes back as a `settings` event.
    Setting {
        section: Section,
        action: String,
        #[serde(default)]
        value: Value,
        #[serde(default)]
        secret: Option<Secret>,
    },
    /// The screensaver comes up (swayidle's timeout, `tv-launch
    /// --screensaver on`) or goes (input, the shell).
    Screensaver {
        active: bool,
    },
}

/// A password on its way to NetworkManager: it never shows in a log line.
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerAction {
    Standby,
    Restart,
    Shutdown,
}

impl PowerAction {
    /// The `tv-power` command.
    pub fn command(self) -> &'static str {
        match self {
            Self::Standby => "standby",
            Self::Restart => "restart",
            Self::Shutdown => "shutdown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Hello {
        version: u32,
    },
    State(State),
    Launched {
        id: String,
        outcome: Outcome,
    },
    Closed {
        id: String,
    },
    Home,
    Error {
        id: Option<String>,
        message: String,
    },
    Clock(Clock),
    Reload,
    Wallpaper {
        wallpaper: Option<Wallpaper>,
    },
    /// To every shell: open the power menu.
    PowerMenu,
    /// The reply to `power`: the action was handed to `tv-power`.
    Power {
        action: PowerAction,
    },
    /// A settings section to show (after `settings`, `setting`, or a
    /// change the daemon made by itself, like a reverted resolution).
    Settings(Page),
    /// The screensaver is up (with the pictures to show) or gone.
    Screensaver {
        active: bool,
        slides: Vec<Wallpaper>,
    },
}

/// The picture to show: a local file, its key and the attribution line
/// (empty when attribution is off).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wallpaper {
    pub path: String,
    pub key: String,
    pub attribution: String,
}

/// The clock as `tv.launcher.clock` formats it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clock {
    pub time: String,
    pub date: String,
}

/// What the shell shows: the tiles (no commands), the look sections and the
/// app that is starting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub apps: Vec<Tile>,
    pub theme: Value,
    pub layout: Value,
    pub clock: Value,
    pub power: Value,
    pub settings: Value,
    pub screensaver: Value,
    pub starting: Option<String>,
    /// The apps alive in the background (or on screen).
    pub running: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub color: Option<String>,
    pub icon: Option<String>,
}

impl From<&App> for Tile {
    fn from(app: &App) -> Self {
        Self {
            id: app.id.clone(),
            name: app.name.clone(),
            description: app.description.clone(),
            color: app.color.clone(),
            icon: app.icon.clone(),
        }
    }
}

impl State {
    pub fn new(config: &Config, starting: Option<&str>, running: &[String]) -> Self {
        Self {
            apps: config.apps.iter().map(Tile::from).collect(),
            theme: config.theme.clone(),
            layout: config.layout.clone(),
            clock: config.clock.clone(),
            power: config.power.clone(),
            settings: config.settings.clone(),
            screensaver: config.screensaver.clone(),
            starting: starting.map(str::to_owned),
            running: running.to_vec(),
        }
    }
}

/// One message as a line.
pub fn line<T: Serialize>(message: &T) -> String {
    let mut text = serde_json::to_string(message).unwrap_or_default();
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_on_the_wire() {
        let launch: Request = serde_json::from_str(r#"{"type":"launch","id":"a"}"#).unwrap();
        assert_eq!(launch, Request::Launch { id: "a".into() });
        let home: Request = serde_json::from_str(r#"{"type":"home"}"#).unwrap();
        assert_eq!(home, Request::Home);
        let close: Request = serde_json::from_str(r#"{"type":"close","id":"a"}"#).unwrap();
        assert_eq!(close, Request::Close { id: "a".into() });
        let restart: Request = serde_json::from_str(r#"{"type":"restart","id":"a"}"#).unwrap();
        assert_eq!(restart, Request::Restart { id: "a".into() });
        assert!(serde_json::from_str::<Request>(r#"{"type":"reboot"}"#).is_err());
        let power: Request =
            serde_json::from_str(r#"{"type":"power","action":"shutdown"}"#).unwrap();
        assert_eq!(
            power,
            Request::Power {
                action: PowerAction::Shutdown
            }
        );
        assert!(serde_json::from_str::<Request>(r#"{"type":"power","action":"rm -rf"}"#).is_err());
        let menu: Request = serde_json::from_str(r#"{"type":"power_menu"}"#).unwrap();
        assert_eq!(menu, Request::PowerMenu);
    }

    #[test]
    fn events_on_the_wire() {
        assert_eq!(
            line(&Event::Hello { version: VERSION }),
            "{\"type\":\"hello\",\"version\":1}\n"
        );
        let launched = line(&Event::Launched {
            id: "a".into(),
            outcome: Outcome::AlreadyRunning,
        });
        assert_eq!(
            launched,
            "{\"type\":\"launched\",\"id\":\"a\",\"outcome\":\"already_running\"}\n"
        );
        assert_eq!(
            line(&Event::Closed { id: "a".into() }),
            "{\"type\":\"closed\",\"id\":\"a\"}\n"
        );
    }

    #[test]
    fn state_leaves_commands_out() {
        let config = Config {
            apps: vec![App {
                id: "a".into(),
                name: "A".into(),
                command: "secret-command".into(),
                description: "d".into(),
                color: Some("#112233".into()),
                icon: None,
                background: true,
            }],
            ..Config::default()
        };
        let text = line(&Event::State(State::new(&config, Some("a"), &["a".into()])));
        assert!(!text.contains("secret-command"), "{text}");
        assert!(text.contains(r#""starting":"a""#), "{text}");
        assert!(text.contains(r#""running":["a"]"#), "{text}");
        assert!(text.starts_with(r#"{"type":"state","apps":"#), "{text}");
    }
}
