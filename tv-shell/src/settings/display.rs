//! The screen's resolution and refresh rate, from the modes sway reports
//! for the output. A new mode is applied at once and kept only when
//! confirmed within [`REVERT`] (a mode the TV cannot show would otherwise
//! leave a black screen the remote cannot fix); kept, it is saved and
//! `tv-settings display` applies it at every sway start and reload, over
//! `tv.display.mode`. "Default" drops it and goes back to the mode sway
//! chose from the configuration, as `tv-settings display` noted it.
//!
//! One screen shows the picture: the first of `tv.display.output` that is
//! connected, else an external one before a laptop's own panel; the others
//! are turned off. With more than one connected the page lists them, and a
//! choice goes on trial like a mode. A screen plugged in or out picks again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Action, Page, Prompt, Row, Section, Settings, Status, System};
use crate::prefs::{self, Defaults, Prefs};
use crate::protocol::Event;
use crate::sway::{Sway, receive};

pub const REVERT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// mHz, as sway reports it.
    pub refresh: u32,
}

impl Mode {
    fn from_json(value: &Value) -> Option<Self> {
        let number = |key: &str| value.get(key)?.as_u64().and_then(|n| u32::try_from(n).ok());
        Some(Self {
            width: number("width")?,
            height: number("height")?,
            refresh: number("refresh")?,
        })
    }

    /// For `output <name> mode`.
    pub fn sway(&self) -> String {
        format!(
            "{}x{}@{}.{:03}Hz",
            self.width,
            self.height,
            self.refresh / 1000,
            self.refresh % 1000
        )
    }

    pub fn label(&self) -> String {
        let hz = f64::from(self.refresh) / 1000.0;
        let hz = if (hz - hz.round()).abs() < 0.005 {
            format!("{}", hz.round())
        } else {
            format!("{hz:.2}")
        };
        format!("{} × {} · {hz} Hz", self.width, self.height)
    }

    /// `text` (`1920x1080`, `1920x1080@60Hz`, `1920x1080@59.940Hz`) names this mode.
    pub fn matches(&self, text: &str) -> bool {
        let (size, rate) = text
            .split_once('@')
            .map_or((text, None), |(s, r)| (s, Some(r)));
        let Some((w, h)) = size.split_once('x') else {
            return false;
        };
        if w.parse() != Ok(self.width) || h.parse() != Ok(self.height) {
            return false;
        }
        rate.is_none_or(|r| {
            r.trim_end_matches("Hz")
                .parse::<f64>()
                .is_ok_and(|hz| (hz - f64::from(self.refresh) / 1000.0).abs() < 0.5)
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub name: String,
    /// The screen's make and model, as far as it says.
    pub screen: String,
    pub current: Option<Mode>,
    /// Distinct, largest first, then by refresh rate.
    pub modes: Vec<Mode>,
    /// Showing the picture (sway also lists connected outputs it turned off).
    pub active: bool,
}

impl Output {
    /// The screen's name for a person: make and model, else the connector.
    pub fn title(&self) -> &str {
        if self.screen.is_empty() {
            &self.name
        } else {
            &self.screen
        }
    }
}

/// The real, active outputs in `get_outputs` (not the backstage `HEADLESS-*`).
pub fn outputs(value: &Value) -> Vec<Output> {
    connected(value).into_iter().filter(|o| o.active).collect()
}

/// Every real output with a screen connected, on or off.
pub fn connected(value: &Value) -> Vec<Output> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let name = o.get("name")?.as_str()?;
            if name.starts_with("HEADLESS-") {
                return None;
            }
            let mut modes: Vec<Mode> = o
                .get("modes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Mode::from_json)
                .filter(|m| m.refresh >= 23_000 && m.width >= 640)
                .collect();
            modes.sort_by(|a, b| {
                (b.width, b.height, b.refresh).cmp(&(a.width, a.height, a.refresh))
            });
            modes.dedup_by_key(|m| (m.width, m.height, m.refresh / 10));
            let screen = ["make", "model"]
                .iter()
                .filter_map(|k| o.get(*k)?.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "Unknown")
                .collect::<Vec<_>>()
                .join(" ");
            Some(Output {
                name: name.to_owned(),
                screen,
                current: o.get("current_mode").and_then(Mode::from_json),
                modes,
                active: o.get("active").and_then(Value::as_bool) != Some(false),
            })
        })
        .collect()
}

/// `$XDG_RUNTIME_DIR/tv-display-default.json`: the mode each output had
/// from the configuration, before a saved choice replaced it.
pub fn defaults_path() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("tv-display-default.json")
}

fn read_defaults(path: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// A laptop's or tablet's own panel: shown on only without another screen.
fn built_in(name: &str) -> bool {
    ["eDP", "LVDS", "DSI"].iter().any(|p| name.starts_with(p))
}

/// The screen to show on: the first of `wanted` that is connected, else an
/// external one before a built-in panel (by connector name).
pub fn choose<'a>(connected: &'a [Output], wanted: &[String]) -> Option<&'a Output> {
    wanted
        .iter()
        .find_map(|w| connected.iter().find(|o| &o.name == w))
        .or_else(|| {
            connected
                .iter()
                .min_by(|a, b| (built_in(&a.name), &a.name).cmp(&(built_in(&b.name), &b.name)))
        })
}

/// The outputs to try in order: the settings page's choice (while the
/// Display section is shown), then `tv.display.output`.
pub fn wanted(defaults: &Defaults, prefs: &Prefs) -> Vec<String> {
    prefs
        .display_output
        .iter()
        .filter(|_| defaults.shows("display"))
        .chain(&defaults.display_output)
        .cloned()
        .collect()
}

/// Shows the picture on `name` alone: turns it on first, then the others
/// off. Whether anything changed.
fn show_on(system: &dyn System, connected: &[Output], name: &str) -> Result<bool, String> {
    let mut changed = false;
    if connected.iter().any(|o| o.name == name && !o.active) {
        system.sway(&format!("output {name} enable"))?;
        changed = true;
    }
    for other in connected.iter().filter(|o| o.active && o.name != name) {
        system.sway(&format!("output {} disable", other.name))?;
        changed = true;
    }
    Ok(changed)
}

/// One screen on, the one [`choose`] picks; its name when that changed
/// anything. Nothing runs when it is already so.
pub fn select(system: &dyn System, wanted: &[String]) -> Result<Option<String>, String> {
    let connected = connected(&system.outputs()?);
    let Some(chosen) = choose(&connected, wanted) else {
        return Ok(None);
    };
    Ok(show_on(system, &connected, &chosen.name)?.then(|| chosen.name.clone()))
}

/// `tv-settings display` (sway's `exec_always`) and a screen plugged in or
/// out: picks the screen, notes the configured mode of each output
/// (`renote`: all of them, as after sway's start or reload, which bring
/// back the configured modes; else only outputs not noted yet), then
/// applies the saved mode where the output offers it.
pub fn apply_saved(
    system: &dyn System,
    defaults: &Defaults,
    prefs: &Prefs,
    path: &Path,
    renote: bool,
) -> Result<(), String> {
    if let Some(name) = select(system, &wanted(defaults, prefs))? {
        eprintln!("display: showing on {name}");
    }
    let outputs = outputs(&system.outputs()?);
    let mut noted = if renote {
        BTreeMap::new()
    } else {
        read_defaults(path)
    };
    for output in &outputs {
        if let Some(mode) = output.current {
            noted.entry(output.name.clone()).or_insert(mode.sway());
        }
    }
    std::fs::write(path, serde_json::to_string(&noted).unwrap_or_default())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let Some(wanted) = prefs
        .display_mode
        .as_ref()
        .filter(|_| defaults.shows("display"))
    else {
        return Ok(());
    };
    for output in &outputs {
        match output.modes.iter().find(|m| m.matches(wanted)) {
            Some(mode) if output.current != Some(*mode) => {
                eprintln!(
                    "display: {} mode {} (saved choice)",
                    output.name,
                    mode.sway()
                );
                system.sway(&format!("output {} mode {}", output.name, mode.sway()))?;
            }
            Some(_) => {}
            None => eprintln!(
                "display: {} does not offer {wanted}, keeping its mode",
                output.name
            ),
        }
    }
    Ok(())
}

/// What is on trial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// `mode` on `output`; `previous` is a sway mode.
    Mode {
        output: String,
        mode: Mode,
        previous: String,
    },
    /// The picture on `output` (`title` for the prompt) instead of `previous`.
    Output {
        output: String,
        title: String,
        previous: String,
    },
}

/// A change on trial: kept with `keep`, else reverted after [`REVERT`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trial {
    pub change: Change,
    pub until: Instant,
}

impl Trial {
    fn title(&self) -> String {
        match &self.change {
            Change::Mode { mode, .. } => mode.label(),
            Change::Output { title, .. } => title.clone(),
        }
    }
}

/// A change is on trial: a screen plugged in or out waits for it to end.
pub fn on_trial(settings: &Settings) -> bool {
    pending(settings).trial.is_some()
}

#[derive(Debug, Default)]
pub struct Pending {
    pub token: u64,
    pub trial: Option<Trial>,
}

fn screen(settings: &Settings) -> Result<Output, String> {
    outputs(&settings.inner.system.outputs()?)
        .into_iter()
        .next()
        .ok_or_else(|| "No screen".to_owned())
}

fn pending(settings: &Settings) -> std::sync::MutexGuard<'_, Pending> {
    settings
        .inner
        .display
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The mode the configuration gives `output`: as noted at sway's start,
/// else `tv.display.mode`, else the output's largest.
fn default_mode(settings: &Settings, defaults: &Defaults, output: &Output) -> Option<Mode> {
    let noted = read_defaults(&settings.inner.runtime);
    let wanted = noted
        .get(&output.name)
        .cloned()
        .or_else(|| defaults.display_mode.clone());
    wanted
        .and_then(|w| output.modes.iter().copied().find(|m| m.matches(&w)))
        .or_else(|| output.modes.first().copied())
}

/// Back to the default (with a saved choice); with more than one screen
/// connected, every screen, the one showing marked; then every mode the
/// output offers, the one in use marked. OK tries a screen or a mode.
pub fn rows(output: &Output, screens: &[Output], saved: bool, default: Option<Mode>) -> Vec<Row> {
    let current = output.current;
    let mut rows = Vec::new();
    if saved {
        rows.push(
            Row::button(
                "default",
                "Back to the default",
                default.map(|m| m.label()).unwrap_or_default(),
                Action::new("default", "Default", Value::Null),
            )
            .icon("refresh"),
        );
    }
    if screens.len() > 1 {
        rows.push(Row::heading("screens", "Screen"));
        for screen in screens {
            let showing = screen.name == output.name;
            rows.push(
                Row::button(
                    &format!("output:{}", screen.name),
                    screen.title(),
                    &screen.name,
                    Action {
                        current: showing,
                        ..Action::new("output", screen.title(), json!(screen.name))
                    },
                )
                .current(showing),
            );
        }
    }
    rows.push(Row::heading("modes", "Resolution"));
    for mode in &output.modes {
        let label = mode.label();
        let (size, rate) = label.split_once(" · ").unwrap_or((&label, ""));
        rows.push(
            Row::button(
                &format!("mode:{}", mode.sway()),
                size,
                rate,
                Action {
                    current: Some(*mode) == current,
                    ..Action::new("mode", label.clone(), json!(mode.sway()))
                },
            )
            .current(Some(*mode) == current),
        );
    }
    rows
}

/// The mode in use and the screen showing it.
pub fn status(output: &Output) -> Status {
    let title = output
        .current
        .map_or_else(|| "Unknown".into(), |m| m.label());
    let detail = if output.screen.is_empty() {
        output.name.clone()
    } else {
        format!("{} · {}", output.screen, output.name)
    };
    Status::new("NOW", title, detail)
}

pub fn page(settings: &Settings, defaults: &Defaults) -> Page {
    let (status, rows, prompt) = match screen(settings) {
        Ok(output) => {
            let prefs = settings.prefs();
            let saved = prefs.display_mode.is_some() || prefs.display_output.is_some();
            let screens = settings
                .inner
                .system
                .outputs()
                .map(|value| connected(&value))
                .unwrap_or_default();
            let prompt = pending(settings).trial.as_ref().map(|t| Prompt {
                title: format!("Keep {}?", t.title()),
                seconds: t.until.saturating_duration_since(Instant::now()).as_secs(),
                actions: vec![
                    Action::new("keep", "Keep", Value::Null),
                    Action::new("revert", "Go back", Value::Null),
                ],
            });
            (
                status(&output),
                rows(
                    &output,
                    &screens,
                    saved,
                    default_mode(settings, defaults, &output),
                ),
                prompt,
            )
        }
        Err(e) => {
            eprintln!("settings: display: {e}");
            (
                Status::new("", "No screen", ""),
                vec![Row::info("mode", "Resolution", "No screen")],
                None,
            )
        }
    };
    Page {
        section: Section::Display,
        status,
        rows,
        hint: format!(
            "A new screen or resolution asks to be kept · without an answer the old one comes back after {} s",
            REVERT.as_secs()
        ),
        prompt,
        notice: None,
    }
}

fn set(settings: &Settings, output: &str, mode: &str) -> Result<(), String> {
    settings
        .inner
        .system
        .sway(&format!("output {output} mode {mode}"))
}

fn show(settings: &Settings, output: &str) -> Result<(), String> {
    let system = settings.inner.system.as_ref();
    show_on(system, &connected(&system.outputs()?), output).map(|_| ())
}

/// Ends the trial `token` (if it is still on) by going back.
fn revert(settings: &Settings, token: Option<u64>) -> Option<Trial> {
    let trial = {
        let mut pending = pending(settings);
        if token.is_some_and(|t| t != pending.token) {
            return None;
        }
        pending.trial.take()?
    };
    let back = match &trial.change {
        Change::Mode {
            output, previous, ..
        } => set(settings, output, previous),
        Change::Output { previous, .. } => show(settings, previous),
    };
    if let Err(e) = back {
        eprintln!("settings: display: going back: {e}");
    }
    Some(trial)
}

/// Keeps the trial: saved, unless it is what the configuration gives anyway.
fn keep(settings: &Settings, defaults: &Defaults) -> Result<Option<String>, String> {
    // Saved while still on trial, so a screen event in between does not
    // go back to the old choice.
    let Some(trial) = pending(settings).trial.clone() else {
        return Ok(None);
    };
    let kept = match trial.change {
        Change::Mode { mode, .. } => {
            let declared = defaults
                .display_mode
                .as_deref()
                .is_some_and(|d| mode.matches(d));
            let wanted = mode.sway();
            settings
                .update(|p| p.display_mode = (!declared).then_some(wanted))
                .map(|()| Some(format!("Resolution {}", mode.label())))
        }
        Change::Output { output, title, .. } => {
            let screens = connected(&settings.inner.system.outputs()?);
            let declared =
                choose(&screens, &defaults.display_output).is_some_and(|o| o.name == output);
            settings
                .update(|p| p.display_output = (!declared).then_some(output))
                .map(|()| Some(format!("Showing on {title}")))
        }
    };
    pending(settings).trial = None;
    kept
}

pub fn apply(settings: &Settings, defaults: &Defaults, action: &str, value: &Value) -> Page {
    let notice = match action {
        "mode" => try_mode(settings, value),
        "output" => try_output(settings, value),
        "keep" => keep(settings, defaults),
        "revert" => Ok(revert(settings, None).map(|trial| match trial.change {
            Change::Mode { .. } => "Resolution unchanged".to_owned(),
            Change::Output { .. } => "Screen unchanged".to_owned(),
        })),
        "default" => (|| {
            revert(settings, None);
            settings.update(|p| {
                p.display_mode = None;
                p.display_output = None;
            })?;
            select(settings.inner.system.as_ref(), &defaults.display_output)?;
            let output = screen(settings)?;
            let mode = default_mode(settings, defaults, &output).ok_or("No mode")?;
            set(settings, &output.name, &mode.sway())?;
            Ok(Some(format!("{} · {}", output.title(), mode.label())))
        })(),
        _ => Err(format!("unknown action {action}")),
    };
    let notice = notice.unwrap_or_else(|e| {
        eprintln!("settings: display {action}: {e}");
        Some(e)
    });
    settings.page(Section::Display, notice)
}

/// Puts `change` on trial, then makes it (`make`; registered first, so the
/// screen events it causes find it on trial); without `keep` within
/// [`REVERT`] it goes back.
fn start_trial(
    settings: &Settings,
    change: Change,
    make: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let token = {
        let mut pending = pending(settings);
        pending.token += 1;
        pending.trial = Some(Trial {
            change,
            until: Instant::now() + REVERT,
        });
        pending.token
    };
    if let Err(e) = make() {
        let mut pending = pending(settings);
        if pending.token == token {
            pending.trial = None;
        }
        return Err(e);
    }
    let watcher = settings.clone();
    std::thread::spawn(move || {
        std::thread::sleep(REVERT);
        if let Some(trial) = revert(&watcher, Some(token)) {
            let notice = match trial.change {
                Change::Mode { .. } => "Resolution unchanged",
                Change::Output { .. } => "Screen unchanged",
            };
            eprintln!("settings: display: not confirmed, going back");
            let page = watcher.page(Section::Display, Some(notice.into()));
            watcher.inner.hub.send(&Event::Settings(page));
        }
    });
    Ok(())
}

fn try_mode(settings: &Settings, value: &Value) -> Result<Option<String>, String> {
    let wanted = value.as_str().ok_or("no mode")?;
    // A trial already on goes back first, so `previous` is the kept mode.
    revert(settings, None);
    let output = screen(settings)?;
    let mode = output
        .modes
        .iter()
        .copied()
        .find(|m| m.matches(wanted))
        .ok_or("The screen does not offer that mode")?;
    let Some(previous) = output.current else {
        return Err("The current mode is unknown".into());
    };
    if previous == mode {
        return Ok(None);
    }
    start_trial(
        settings,
        Change::Mode {
            output: output.name.clone(),
            mode,
            previous: previous.sway(),
        },
        || set(settings, &output.name, &mode.sway()),
    )?;
    Ok(None)
}

fn try_output(settings: &Settings, value: &Value) -> Result<Option<String>, String> {
    let wanted = value.as_str().ok_or("no screen")?;
    revert(settings, None);
    let previous = screen(settings)?;
    if previous.name == wanted {
        return Ok(None);
    }
    let screens = connected(&settings.inner.system.outputs()?);
    let target = screens
        .iter()
        .find(|o| o.name == wanted)
        .ok_or("That screen is not connected")?;
    start_trial(
        settings,
        Change::Output {
            output: target.name.clone(),
            title: target.title().to_owned(),
            previous: previous.name,
        },
        || show_on(settings.inner.system.as_ref(), &screens, &target.name).map(|_| ()),
    )?;
    Ok(None)
}

/// For `tv-settings display`: after sway's start or reload.
pub fn apply_from_env(system: &dyn System, settings: &Value) -> Result<(), String> {
    apply_saved(
        system,
        &Defaults::from_config(settings),
        &Prefs::load(&prefs::path()),
        &defaults_path(),
        true,
    )
}

const SUBSCRIBE: u32 = 2;

/// A screen plugged in or out (sway's `output` events): the screen is
/// picked again and the saved mode applied, as at sway's start. Waits while
/// a change is on trial (it would undo it); our own enable and disable
/// cause events too, which then change nothing.
pub fn watch(sway: &Sway, settings: &Settings) {
    loop {
        if let Err(e) = follow(sway, settings) {
            eprintln!("display: sway events: {e}");
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn follow(sway: &Sway, settings: &Settings) -> Result<(), String> {
    let mut events = sway.send(SUBSCRIBE, r#"["output"]"#, None)?;
    receive(&mut events)?;
    loop {
        receive(&mut events)?;
        if on_trial(settings) {
            continue;
        }
        let before = screen(settings).ok().map(|o| o.name);
        let applied = apply_saved(
            settings.inner.system.as_ref(),
            &settings.defaults(),
            &settings.prefs(),
            &settings.inner.runtime,
            false,
        );
        if let Err(e) = applied {
            eprintln!("display: {e}");
        }
        if screen(settings).ok().map(|o| o.name) != before {
            settings.refresh(Section::Display);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::fixture;
    use super::*;

    fn sway_outputs() -> Value {
        let mode = |w: u32, h: u32, r: u32| json!({"width": w, "height": h, "refresh": r});
        json!([
            {"name": "HDMI-A-1", "active": true,
             "current_mode": mode(1920, 1080, 60000),
             "modes": [mode(1920, 1080, 60000), mode(1920, 1080, 59940), mode(3840, 2160, 30000),
                       mode(1280, 720, 60000), mode(1920, 1080, 60000), mode(720, 576, 50000), mode(640, 480, 15000)]},
            {"name": "HEADLESS-1", "active": true, "current_mode": mode(1920, 1080, 60000), "modes": []}
        ])
    }

    #[test]
    fn modes_are_distinct_and_largest_first() {
        let all = outputs(&sway_outputs());
        assert_eq!(all.len(), 1);
        let labels: Vec<_> = all[0].modes.iter().map(Mode::label).collect();
        assert_eq!(
            labels,
            [
                "3840 × 2160 · 30 Hz",
                "1920 × 1080 · 60 Hz",
                "1920 × 1080 · 59.94 Hz",
                "1280 × 720 · 60 Hz",
                "720 × 576 · 50 Hz"
            ]
        );
        assert_eq!(all[0].modes[2].sway(), "1920x1080@59.940Hz");
        let m = all[0].modes[1];
        assert!(
            m.matches("1920x1080@60Hz")
                && m.matches("1920x1080")
                && m.matches("1920x1080@60.000Hz")
        );
        assert!(!m.matches("1920x1080@30Hz") && !m.matches("1280x720"));
    }

    #[test]
    fn a_new_mode_is_on_trial_until_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        *fake.outputs.lock().unwrap() = sway_outputs();
        let defaults = settings.defaults();
        let page = apply(&settings, &defaults, "mode", &json!("1280x720@60.000Hz"));
        assert!(fake.ran("sway output HDMI-A-1 mode 1280x720@60.000Hz"));
        let prompt = page.prompt.expect("asks to keep it");
        assert_eq!(prompt.title, "Keep 1280 × 720 · 60 Hz?");
        assert!(prompt.seconds >= 14);
        assert_eq!(
            settings.prefs().display_mode,
            None,
            "not saved before it is kept"
        );
        let page = apply(&settings, &defaults, "keep", &Value::Null);
        assert!(page.prompt.is_none());
        assert_eq!(
            settings.prefs().display_mode.as_deref(),
            Some("1280x720@60.000Hz")
        );
        assert!(fake.ran("systemctl --user restart --no-block tv-idle.service"));
    }

    #[test]
    fn every_mode_is_a_row_the_one_in_use_checked() {
        let mut value = sway_outputs();
        value[0]["make"] = json!("Samsung");
        value[0]["model"] = json!("Q60");
        let output = &outputs(&value)[0];
        let rows = rows(output, &[], false, None);
        assert_eq!(rows[0].label, "Resolution");
        assert_eq!(rows.len(), 1 + output.modes.len());
        let current: Vec<_> = rows.iter().filter(|r| r.current).collect();
        assert_eq!(current.len(), 1);
        assert_eq!(
            (current[0].label.as_str(), current[0].value.as_str()),
            ("1920 × 1080", "60 Hz")
        );
        assert!(current[0].direct && current[0].actions[0].action == "mode");
        let status = status(output);
        assert_eq!(status.title, "1920 × 1080 · 60 Hz");
        assert_eq!(status.detail, "Samsung Q60 · HDMI-A-1");
        assert_eq!(super::rows(output, &[], true, None)[0].id, "default");
    }

    #[test]
    fn going_back_restores_the_previous_mode() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        *fake.outputs.lock().unwrap() = sway_outputs();
        let defaults = settings.defaults();
        apply(&settings, &defaults, "mode", &json!("720x576@50.000Hz"));
        let page = apply(&settings, &defaults, "revert", &Value::Null);
        assert!(fake.ran("sway output HDMI-A-1 mode 1920x1080@60.000Hz"));
        assert_eq!(page.notice.as_deref(), Some("Resolution unchanged"));
        assert_eq!(settings.prefs().display_mode, None);
        assert!(
            revert(&settings, Some(1)).is_none(),
            "a finished trial is not reverted again"
        );
    }

    #[test]
    fn the_saved_mode_is_applied_at_start_and_the_default_noted() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        *fake.outputs.lock().unwrap() = sway_outputs();
        let defaults = settings.defaults();
        let noted = dir.path().join("noted.json");
        let prefs = Prefs {
            display_mode: Some("1280x720@60.000Hz".into()),
            ..Prefs::default()
        };
        apply_saved(
            settings.inner.system.as_ref(),
            &defaults,
            &prefs,
            &noted,
            true,
        )
        .unwrap();
        assert!(fake.ran("sway output HDMI-A-1 mode 1280x720@60.000Hz"));
        assert_eq!(read_defaults(&noted)["HDMI-A-1"], "1920x1080@60.000Hz");
        let missing = Prefs {
            display_mode: Some("5120x2880@60Hz".into()),
            ..Prefs::default()
        };
        fake.log.lock().unwrap().clear();
        apply_saved(
            settings.inner.system.as_ref(),
            &defaults,
            &missing,
            &noted,
            true,
        )
        .unwrap();
        assert!(!fake.ran("sway"), "a mode the screen lacks is left alone");
    }

    /// A laptop: its panel on, a TV connected on HDMI but off.
    fn laptop_and_tv() -> Value {
        let mode = |w: u32, h: u32, r: u32| json!({"width": w, "height": h, "refresh": r});
        json!([
            {"name": "eDP-1", "active": true, "make": "BOE", "model": "0x0850",
             "current_mode": mode(1920, 1080, 60000), "modes": [mode(1920, 1080, 60000)]},
            {"name": "HDMI-A-1", "active": false, "make": "LG Electronics", "model": "OLED55",
             "modes": [mode(3840, 2160, 60000), mode(1920, 1080, 60000)]},
            {"name": "HEADLESS-1", "active": true, "current_mode": mode(1920, 1080, 60000), "modes": []}
        ])
    }

    /// The same, after a switch to the TV.
    fn tv_showing() -> Value {
        let mut value = laptop_and_tv();
        value[0]["active"] = json!(false);
        value[0]["current_mode"] = Value::Null;
        value[1]["active"] = json!(true);
        value[1]["current_mode"] = json!({"width": 1920, "height": 1080, "refresh": 60000});
        value
    }

    #[test]
    fn the_tv_wins_over_the_laptop_panel_unless_one_is_named() {
        let screens = connected(&laptop_and_tv());
        let names: Vec<_> = screens
            .iter()
            .map(|o| (o.name.as_str(), o.active))
            .collect();
        assert_eq!(names, [("eDP-1", true), ("HDMI-A-1", false)]);
        assert_eq!(choose(&screens, &[]).unwrap().name, "HDMI-A-1");
        let wanted = ["DP-2".to_owned(), "eDP-1".to_owned()];
        assert_eq!(
            choose(&screens, &wanted).unwrap().name,
            "eDP-1",
            "first connected one"
        );
        assert_eq!(
            choose(&screens[..1], &["HDMI-A-1".into()]).unwrap().name,
            "eDP-1",
            "unplugged: the next"
        );
        assert!(choose(&[], &[]).is_none());
    }

    #[test]
    fn at_start_the_tv_is_turned_on_before_the_panel_goes_off() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        *fake.outputs.lock().unwrap() = laptop_and_tv();
        let noted = dir.path().join("noted.json");
        apply_saved(
            settings.inner.system.as_ref(),
            &settings.defaults(),
            &Prefs::default(),
            &noted,
            true,
        )
        .unwrap();
        assert_eq!(
            fake.log(),
            ["sway output HDMI-A-1 enable", "sway output eDP-1 disable"]
        );
        // The settings page's choice comes first (the Display section is shown).
        fake.log.lock().unwrap().clear();
        let prefs = Prefs {
            display_output: Some("eDP-1".into()),
            ..Prefs::default()
        };
        apply_saved(
            settings.inner.system.as_ref(),
            &settings.defaults(),
            &prefs,
            &noted,
            true,
        )
        .unwrap();
        assert!(
            fake.log().is_empty(),
            "eDP-1 already shows alone: nothing to do"
        );
    }

    #[test]
    fn another_screen_is_on_trial_until_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        *fake.outputs.lock().unwrap() = laptop_and_tv();
        let defaults = settings.defaults();
        let page = apply(&settings, &defaults, "default", &Value::Null);
        let screens: Vec<_> = page
            .rows
            .iter()
            .filter(|r| r.id.starts_with("output:"))
            .map(|r| (r.label.as_str(), r.value.as_str(), r.current))
            .collect();
        assert_eq!(
            screens,
            [
                ("BOE 0x0850", "eDP-1", true),
                ("LG Electronics OLED55", "HDMI-A-1", false)
            ]
        );
        fake.log.lock().unwrap().clear();
        let page = apply(&settings, &defaults, "output", &json!("HDMI-A-1"));
        assert_eq!(
            fake.log(),
            ["sway output HDMI-A-1 enable", "sway output eDP-1 disable"]
        );
        assert_eq!(
            page.prompt.expect("asks to keep it").title,
            "Keep LG Electronics OLED55?"
        );
        assert!(on_trial(&settings));
        *fake.outputs.lock().unwrap() = tv_showing();
        fake.log.lock().unwrap().clear();
        let page = apply(&settings, &defaults, "revert", &Value::Null);
        assert_eq!(page.notice.as_deref(), Some("Screen unchanged"));
        assert_eq!(
            fake.log(),
            ["sway output eDP-1 enable", "sway output HDMI-A-1 disable"],
            "back to the panel"
        );
        *fake.outputs.lock().unwrap() = laptop_and_tv();
        assert_eq!(settings.prefs().display_output, None);
        // Kept: saved, unless the configuration picks it anyway (the TV, here).
        apply(&settings, &defaults, "output", &json!("HDMI-A-1"));
        apply(&settings, &defaults, "keep", &Value::Null);
        assert_eq!(
            settings.prefs().display_output,
            None,
            "the TV is the default"
        );
        *fake.outputs.lock().unwrap() = tv_showing();
        apply(&settings, &defaults, "output", &json!("eDP-1"));
        let page = apply(&settings, &defaults, "keep", &Value::Null);
        assert_eq!(page.notice.as_deref(), Some("Showing on BOE 0x0850"));
        assert_eq!(settings.prefs().display_output.as_deref(), Some("eDP-1"));
    }
}
