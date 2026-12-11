//! The settings page's daemon side. The shell asks for a section and gets
//! it as rows (a label, a value, and the actions OK offers), so the QML
//! only draws; every section is built and changed here, off the socket
//! thread (nmcli and friends may take seconds), and goes out to every shell
//! as a `settings` event. Runtime choices live in [`crate::prefs`].

pub mod about;
pub mod audio;
pub mod display;
#[cfg(test)]
pub mod fake;
pub mod idle;
pub mod system;
pub mod wifi;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::hub::Hub;
use crate::prefs::{self, Defaults, Prefs};
use crate::protocol::{Event, Secret};
pub use system::{Host, System};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Wifi,
    Audio,
    Display,
    Standby,
    Screensaver,
    About,
}

impl Section {
    pub fn name(self) -> &'static str {
        match self {
            Self::Wifi => "wifi",
            Self::Audio => "audio",
            Self::Display => "display",
            Self::Standby => "standby",
            Self::Screensaver => "screensaver",
            Self::About => "about",
        }
    }
}

fn is_false(value: &bool) -> bool {
    !value
}

/// What OK offers on a row: `action` with `value` goes back to the daemon;
/// `shell` is done by the shell itself (e.g. open the power menu). `current`
/// marks the chosen one of a list of choices, `confirm` asks for a second
/// OK, `password` asks for a password first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Action {
    pub action: String,
    pub label: String,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub value: Value,
    #[serde(skip_serializing_if = "is_false")]
    pub current: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub password: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
}

impl Action {
    pub fn new(action: &str, label: impl Into<String>, value: Value) -> Self {
        Self {
            action: action.into(),
            label: label.into(),
            value,
            ..Self::default()
        }
    }
}

/// How the shell draws a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A label, a value, OK does the action(s).
    #[default]
    Row,
    /// A small label over the rows that follow (never focused).
    Heading,
    /// A switch (`on`); OK runs the only action.
    Toggle,
    /// ‹ value ›: Left/Right run the previous/next of the `actions` (the
    /// choices, the current one marked) in place.
    Stepper,
}

fn is_row(kind: &Kind) -> bool {
    *kind == Kind::Row
}

/// One line of a section. Without actions and note it is information only
/// (the focus skips it); `direct`: OK runs the only action without a menu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub id: String,
    pub label: String,
    pub value: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
    #[serde(skip_serializing_if = "is_false")]
    pub direct: bool,
    /// Shown when OK has nothing to offer (e.g. why a profile stays).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "is_row")]
    pub kind: Kind,
    /// A toggle's state.
    #[serde(skip_serializing_if = "is_false")]
    pub on: bool,
    /// The one in use of a list (a check mark; the focus starts there).
    #[serde(skip_serializing_if = "is_false")]
    pub current: bool,
    /// An icon before the label (`wifi-1` to `wifi-3`, `sound`, `refresh`,
    /// `power`) and one after the value (`lock`, `play`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub trail: String,
}

impl Row {
    pub fn info(id: &str, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: value.into(),
            ..Self::default()
        }
    }

    /// A row whose OK runs `action` at once.
    pub fn button(
        id: &str,
        label: impl Into<String>,
        value: impl Into<String>,
        action: Action,
    ) -> Self {
        Self {
            direct: true,
            actions: vec![action],
            ..Self::info(id, label, value)
        }
    }

    /// A row whose OK opens a menu of `actions`.
    pub fn menu(
        id: &str,
        label: impl Into<String>,
        value: impl Into<String>,
        actions: Vec<Action>,
    ) -> Self {
        Self {
            actions,
            ..Self::info(id, label, value)
        }
    }

    /// A label over the rows that follow.
    pub fn heading(id: &str, label: impl Into<String>) -> Self {
        Self {
            kind: Kind::Heading,
            ..Self::info(id, label, "")
        }
    }

    /// A switch; OK runs `action` (which turns it over).
    pub fn toggle(id: &str, label: impl Into<String>, on: bool, action: Action) -> Self {
        Self {
            kind: Kind::Toggle,
            on,
            ..Self::button(id, label, if on { "On" } else { "Off" }, action)
        }
    }

    /// ‹ value ›: Left/Right go through the `choices` in place.
    pub fn stepper(
        id: &str,
        label: impl Into<String>,
        value: impl Into<String>,
        choices: Vec<Action>,
    ) -> Self {
        Self {
            kind: Kind::Stepper,
            ..Self::menu(id, label, value, choices)
        }
    }

    #[must_use]
    pub fn icon(mut self, icon: &str) -> Self {
        icon.clone_into(&mut self.icon);
        self
    }

    #[must_use]
    pub fn trail(mut self, trail: &str) -> Self {
        trail.clone_into(&mut self.trail);
        self
    }

    #[must_use]
    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }
}

/// Where a section stands: the big tile left of its rows (a small label
/// over the title, a line under it) and its line on the home tile.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    /// Small capitals (CONNECTED, NOW); may be empty.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// All is well (the label in green).
    #[serde(skip_serializing_if = "is_false")]
    pub good: bool,
    /// The home tile's line.
    pub summary: String,
}

impl Status {
    pub fn new(label: &str, title: impl Into<String>, detail: impl Into<String>) -> Self {
        let title = title.into();
        Self {
            label: label.into(),
            summary: title.clone(),
            title,
            detail: detail.into(),
            good: false,
        }
    }

    #[must_use]
    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = summary.into();
        self
    }
}

/// A question the shell asks over the page (Keep this resolution?), with a
/// countdown after which the daemon acts by itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prompt {
    pub title: String,
    pub seconds: u64,
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub section: Section,
    #[serde(default)]
    pub status: Status,
    pub rows: Vec<Row>,
    /// A line at the bottom of the page.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<Prompt>,
    /// A short message for a toast (Connected to …, Wrong password?).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

/// Choices and their labels, the current one marked, smallest first; the
/// declarative default is added (and named) when it is not one of `values`.
pub fn choices<T: PartialOrd + Copy + Into<Value>>(
    action: &str,
    values: &[T],
    current: T,
    default: T,
    label: impl Fn(T) -> String,
) -> Vec<Action> {
    let mut all: Vec<T> = values.to_vec();
    if !all.contains(&default) {
        all.push(default);
    }
    all.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    all.into_iter()
        .map(|v| {
            let mut text = label(v);
            if v == default {
                text.push_str(" (default)");
            }
            Action {
                current: v == current,
                ..Action::new(action, text, v.into())
            }
        })
        .collect()
}

pub(crate) struct Inner {
    pub hub: Hub,
    pub system: Box<dyn System>,
    /// The runtime choices (`$XDG_STATE_HOME/tv/settings.json`).
    pub state: PathBuf,
    /// The default display modes as `tv-settings display` saw them.
    pub runtime: PathBuf,
    /// Serializes read-modify-write of the state file.
    pub prefs: Mutex<()>,
    pub display: Mutex<display::Pending>,
}

#[derive(Clone)]
pub struct Settings {
    pub(crate) inner: Arc<Inner>,
}

impl Settings {
    pub fn new(hub: Hub, system: Box<dyn System>, state: PathBuf, runtime: PathBuf) -> Self {
        Self {
            inner: Arc::new(Inner {
                hub,
                system,
                state,
                runtime,
                prefs: Mutex::new(()),
                display: Mutex::new(display::Pending::default()),
            }),
        }
    }

    /// From the environment: sway, nmcli & co., the state file.
    pub fn from_env(hub: Hub) -> Self {
        Self::new(
            hub,
            Box::new(Host::from_env()),
            prefs::path(),
            display::defaults_path(),
        )
    }

    pub fn defaults(&self) -> Defaults {
        Defaults::from_config(&self.inner.hub.config().settings)
    }

    pub fn prefs(&self) -> Prefs {
        Prefs::load(&self.inner.state)
    }

    /// Changes the saved choices and restarts the idle watch, which reads them.
    pub fn update(&self, change: impl FnOnce(&mut Prefs)) -> Result<(), String> {
        {
            let _held = self
                .inner
                .prefs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut prefs = self.prefs();
            change(&mut prefs);
            prefs.save(&self.inner.state)?;
        }
        self.restart_idle();
        Ok(())
    }

    /// `tv-idle` reads the choices when it starts.
    pub fn restart_idle(&self) {
        if let Err(e) = self.inner.system.run(
            "systemctl",
            &["--user", "restart", "--no-block", "tv-idle.service"],
        ) {
            eprintln!("settings: restarting tv-idle: {e}");
        }
    }

    /// The section as it is now.
    pub fn page(&self, section: Section, notice: Option<String>) -> Page {
        let defaults = self.defaults();
        let mut page = if defaults.shows(section.name()) {
            match section {
                Section::Wifi => wifi::page(self, &defaults),
                Section::Audio => audio::page(self, &defaults),
                Section::Display => display::page(self, &defaults),
                Section::Standby => idle::standby(self, &defaults),
                Section::Screensaver => idle::screensaver(self, &defaults),
                Section::About => about::page(self),
            }
        } else {
            Page {
                section,
                status: Status::new("", "Not available", ""),
                rows: vec![Row::info("off", "Not available", "")],
                hint: String::new(),
                prompt: None,
                notice: None,
            }
        };
        if notice.is_some() {
            page.notice = notice;
        }
        page
    }

    /// Runs `action` and answers with the section (and what happened).
    pub fn apply(
        &self,
        section: Section,
        action: &str,
        value: &Value,
        secret: Option<&Secret>,
    ) -> Page {
        let defaults = self.defaults();
        if !defaults.shows(section.name()) {
            return self.page(section, Some("This setting is not available".into()));
        }
        let notice = match section {
            Section::Wifi => wifi::apply(self, &defaults, action, value, secret),
            Section::Audio => audio::apply(self, action, value),
            Section::Display => return display::apply(self, &defaults, action, value),
            Section::Standby | Section::Screensaver => {
                idle::apply(self, &defaults, section, action, value)
            }
            Section::About => Err(format!("unknown action {action}")),
        };
        let notice = match notice {
            Ok(text) => text,
            Err(e) => {
                eprintln!("settings: {} {action}: {e}", section.name());
                Some(e)
            }
        };
        self.page(section, notice)
    }

    fn send(&self, page: Page) {
        self.inner.hub.send(&Event::Settings(page));
    }

    /// [`page`](Self::page) on its own thread, out to every shell.
    pub fn refresh(&self, section: Section) {
        let settings = self.clone();
        thread::spawn(move || settings.send(settings.page(section, None)));
    }

    /// [`apply`](Self::apply) on its own thread, out to every shell.
    pub fn change(&self, section: Section, action: String, value: Value, secret: Option<Secret>) {
        eprintln!("settings: {} {action}", section.name());
        let settings = self.clone();
        thread::spawn(move || {
            let page = settings.apply(section, &action, &value, secret.as_ref());
            settings.send(page);
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::fake::fixture;
    use super::*;
    use crate::config::Config;

    #[test]
    fn a_hidden_section_offers_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        settings.inner.hub.set_config(Config {
            settings: json!({"enable": true, "sections": ["about"]}),
            ..Config::default()
        });
        let page = settings.apply(Section::Standby, "set", &json!(15), None);
        assert_eq!(page.rows[0].label, "Not available");
        assert!(page.notice.is_some());
        assert!(fake.log().is_empty(), "nothing ran");
        assert_eq!(settings.prefs(), Prefs::default());
    }

    #[test]
    fn choices_mark_the_current_and_the_default() {
        let list = choices("set", &[15_u32, 30, 60], 30, 45, |m| format!("{m} min"));
        let labels: Vec<_> = list.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, ["15 min", "30 min", "45 min (default)", "60 min"]);
        assert!(list[1].current && !list[0].current);
        assert_eq!(list[2].value, json!(45));
    }

    #[test]
    fn pages_on_the_wire() {
        let page = Page {
            section: Section::Standby,
            status: Status::new("", "T", "").summary("S"),
            rows: vec![Row::toggle(
                "x",
                "X",
                true,
                Action::new("toggle", "Toggle", Value::Null),
            )],
            hint: String::new(),
            prompt: None,
            notice: None,
        };
        let text = crate::protocol::line(&Event::Settings(page));
        assert_eq!(
            text,
            "{\"type\":\"settings\",\"section\":\"standby\",\"status\":{\"title\":\"T\",\"summary\":\"S\"},\"rows\":[{\"id\":\"x\",\"label\":\"X\",\"value\":\"On\",\"actions\":[{\"action\":\"toggle\",\"label\":\"Toggle\"}],\"direct\":true,\"kind\":\"toggle\",\"on\":true}]}\n"
        );
    }
}
