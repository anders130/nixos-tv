//! The screen's resolution and refresh rate, from the modes sway reports
//! for the output. A new mode is applied at once and kept only when
//! confirmed within [`REVERT`] (a mode the TV cannot show would otherwise
//! leave a black screen the remote cannot fix); kept, it is saved and
//! `tv-settings display` applies it at every sway start and reload, over
//! `tv.display.mode`. "Default" drops it and goes back to the mode sway
//! chose from the configuration, as `tv-settings display` noted it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Action, Page, Prompt, Row, Section, Settings, Status, System};
use crate::prefs::{self, Defaults, Prefs};
use crate::protocol::Event;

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
}

/// The real, active outputs in `get_outputs` (not the backstage `HEADLESS-*`).
pub fn outputs(value: &Value) -> Vec<Output> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| o.get("active").and_then(Value::as_bool) != Some(false))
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

/// `tv-settings display` (sway's `exec_always`): notes the configured mode
/// of each output, then applies the saved choice where the output offers it.
pub fn apply_saved(
    system: &dyn System,
    defaults: &Defaults,
    prefs: &Prefs,
    path: &Path,
) -> Result<(), String> {
    let outputs = outputs(&system.outputs()?);
    let noted: BTreeMap<String, String> = outputs
        .iter()
        .filter_map(|o| Some((o.name.clone(), o.current?.sway())))
        .collect();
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

/// A mode on trial: kept with `keep`, else reverted after [`REVERT`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trial {
    pub output: String,
    pub mode: Mode,
    pub previous: String,
    pub until: Instant,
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

/// Back to the default (with a saved choice), then every mode the output
/// offers, the one in use marked; OK tries one.
pub fn rows(output: &Output, saved: bool, default: Option<Mode>) -> Vec<Row> {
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
            let saved = settings.prefs().display_mode.is_some();
            let prompt = pending(settings).trial.as_ref().map(|t| Prompt {
                title: format!("Keep {}?", t.mode.label()),
                seconds: t.until.saturating_duration_since(Instant::now()).as_secs(),
                actions: vec![
                    Action::new("keep", "Keep", Value::Null),
                    Action::new("revert", "Go back", Value::Null),
                ],
            });
            (
                status(&output),
                rows(&output, saved, default_mode(settings, defaults, &output)),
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
            "A new resolution asks to be kept · without an answer the old one comes back after {} s",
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

/// Ends the trial `token` (if it is still on) by going back.
fn revert(settings: &Settings, token: Option<u64>) -> Option<Trial> {
    let trial = {
        let mut pending = pending(settings);
        if token.is_some_and(|t| t != pending.token) {
            return None;
        }
        pending.trial.take()?
    };
    if let Err(e) = set(settings, &trial.output, &trial.previous) {
        eprintln!("settings: display: going back: {e}");
    }
    Some(trial)
}

pub fn apply(settings: &Settings, defaults: &Defaults, action: &str, value: &Value) -> Page {
    let notice = match action {
        "mode" => try_mode(settings, value),
        "keep" => {
            let trial = pending(settings).trial.take();
            match trial {
                Some(trial) => {
                    let declared = defaults
                        .display_mode
                        .as_deref()
                        .is_some_and(|d| trial.mode.matches(d));
                    let wanted = trial.mode.sway();
                    settings
                        .update(|p| p.display_mode = (!declared).then_some(wanted))
                        .map(|()| Some(format!("Resolution {}", trial.mode.label())))
                }
                None => Ok(None),
            }
        }
        "revert" => Ok(revert(settings, None).map(|_| "Resolution unchanged".to_owned())),
        "default" => (|| {
            revert(settings, None);
            let output = screen(settings)?;
            settings.update(|p| p.display_mode = None)?;
            let mode = default_mode(settings, defaults, &output).ok_or("No mode")?;
            set(settings, &output.name, &mode.sway())?;
            Ok(Some(format!("Resolution {}", mode.label())))
        })(),
        _ => Err(format!("unknown action {action}")),
    };
    let notice = notice.unwrap_or_else(|e| {
        eprintln!("settings: display {action}: {e}");
        Some(e)
    });
    settings.page(Section::Display, notice)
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
    set(settings, &output.name, &mode.sway())?;
    let token = {
        let mut pending = pending(settings);
        pending.token += 1;
        pending.trial = Some(Trial {
            output: output.name.clone(),
            mode,
            previous: previous.sway(),
            until: Instant::now() + REVERT,
        });
        pending.token
    };
    let watcher = settings.clone();
    std::thread::spawn(move || {
        std::thread::sleep(REVERT);
        if revert(&watcher, Some(token)).is_some() {
            eprintln!("settings: display: not confirmed, back to the previous mode");
            let page = watcher.page(Section::Display, Some("Resolution unchanged".into()));
            watcher.inner.hub.send(&Event::Settings(page));
        }
    });
    Ok(None)
}

/// For `tv-settings display`.
pub fn apply_from_env(system: &dyn System, settings: &Value) -> Result<(), String> {
    apply_saved(
        system,
        &Defaults::from_config(settings),
        &Prefs::load(&prefs::path()),
        &defaults_path(),
    )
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
        let rows = rows(output, false, None);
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
        assert_eq!(super::rows(output, true, None)[0].id, "default");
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
        apply_saved(settings.inner.system.as_ref(), &defaults, &prefs, &noted).unwrap();
        assert!(fake.ran("sway output HDMI-A-1 mode 1280x720@60.000Hz"));
        assert_eq!(read_defaults(&noted)["HDMI-A-1"], "1920x1080@60.000Hz");
        let missing = Prefs {
            display_mode: Some("5120x2880@60Hz".into()),
            ..Prefs::default()
        };
        fake.log.lock().unwrap().clear();
        apply_saved(settings.inner.system.as_ref(), &defaults, &missing, &noted).unwrap();
        assert!(!fake.ran("sway"), "a mode the screen lacks is left alone");
    }
}
