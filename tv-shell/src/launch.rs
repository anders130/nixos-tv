//! Apps on and off the screen. Each app runs as its own transient user unit
//! (`tv-app-<id>`). The screen shows the launcher or one app; an app taken
//! off the screen (Home, or another app opened) stays alive in the
//! background, frozen, on its own workspace (`app-<id>`), and comes back at
//! once when opened again. Apps that may not stay (`background` off) stop
//! instead, and the least recently used apps stop when more than
//! `background.max` would run.

use std::fmt;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config::{App, Config};
use crate::sway::{Window, Windows};
use crate::units::{Units, unit_id};

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How long a launch waits for the launch lock.
    pub lock: Duration,
    /// How long a launch waits for a stopped unit to be gone.
    pub gone: Duration,
    pub poll: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            lock: Duration::from_secs(30),
            gone: Duration::from_secs(10),
            poll: Duration::from_millis(100),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// A new unit runs; its window shows once it is ready.
    Started,
    /// The app is still coming up.
    AlreadyRunning,
    /// The app was in the background and is on screen again.
    Resumed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Unknown(String),
    Busy {
        app: String,
        waited: Duration,
    },
    Lingering {
        app: String,
        description: String,
        active: String,
    },
    Systemd(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(id) => write!(f, "unknown app: {id}"),
            Self::Busy { app, waited } => write!(
                f,
                "another launch has held the lock for {} s, giving up on {app}",
                waited.as_secs()
            ),
            Self::Lingering {
                app,
                description,
                active,
            } => write!(
                f,
                "{description} ({active}) is still loaded after stopping {app}"
            ),
            Self::Systemd(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

/// The workspace an app lives on once it has been on screen.
pub fn workspace(app: &str) -> String {
    format!("app-{}", unit_id(app))
}

/// The app's window, wherever it is.
pub fn window(app: &str, units: &impl Units, windows: &impl Windows) -> Option<Window> {
    let id = unit_id(app);
    windows
        .windows()
        .into_iter()
        .find(|w| units.owner(w.pid).as_deref() == Some(id.as_str()))
}

/// The apps whose units are alive.
pub fn running(units: &impl Units) -> Result<Vec<String>, Error> {
    Ok(units
        .all()
        .map_err(Error::Systemd)?
        .iter()
        .filter(|state| state.alive())
        .filter_map(|state| state.app().map(str::to_owned))
        .collect())
}

pub struct Stage<'a, U, W> {
    pub units: &'a U,
    pub windows: &'a W,
    pub config: &'a Config,
    pub limits: Limits,
}

impl<U: Units, W: Windows> Stage<'_, U, W> {
    fn keeps(&self, app: &str) -> bool {
        self.config.background.enable && self.config.app(app).is_some_and(|a| a.background)
    }

    /// Takes every running app but `except` off the screen: one that may
    /// stay and has a window is frozen, the others stop.
    pub fn park(&self, except: Option<&str>) -> Result<(), Error> {
        for state in self.units.all().map_err(Error::Systemd)? {
            let Some(app) = state.app() else { continue };
            if !state.alive() || Some(app) == except {
                continue;
            }
            if self.keeps(app) && window(app, self.units, self.windows).is_some() {
                if self.config.background.freeze && !state.frozen {
                    self.units.freeze(app, true);
                }
            } else if let Err(e) = self.units.stop(app) {
                eprintln!("launch: stopping {app}: {e}");
            }
        }
        Ok(())
    }

    /// Stops the least recently used apps (by `recent`, oldest first) so
    /// that `app` fits under `background.max`.
    fn evict(&self, app: &str, recent: &[String]) -> Result<(), Error> {
        let mut others: Vec<String> = running(self.units)?
            .into_iter()
            .filter(|other| other != app)
            .collect();
        others.sort_by_key(|other| recent.iter().position(|r| r == other));
        let room = self.config.background.max.max(1) - 1;
        while others.len() > room {
            let oldest = others.remove(0);
            eprintln!("launch: {oldest} makes room for {app}");
            if let Err(e) = self.units.stop(&oldest) {
                eprintln!("launch: stopping {oldest}: {e}");
            }
        }
        Ok(())
    }

    /// Opens `app`: back from the background when it has been on screen,
    /// left alone while it comes up, else started (`starting` runs first).
    pub fn launch(
        &self,
        app: &App,
        recent: &[String],
        starting: impl FnOnce(),
    ) -> Result<Outcome, Error> {
        let state = self.units.state(&app.id).map_err(Error::Systemd)?;
        if state.alive() {
            let place = workspace(&app.id);
            return Ok(match window(&app.id, self.units, self.windows) {
                Some(window) if window.workspace == place => {
                    if state.frozen {
                        self.units.freeze(&app.id, false);
                    }
                    self.windows.show(&window, &place);
                    self.park(Some(&app.id))?;
                    Outcome::Resumed
                }
                _ => Outcome::AlreadyRunning,
            });
        }
        starting();
        self.windows.focus_launcher();
        self.park(Some(&app.id))?;
        self.evict(&app.id, recent)?;
        if state.loaded() {
            self.close(app)?;
        }
        self.units
            .start(&app.id, &app.command)
            .map_err(Error::Systemd)?;
        Ok(Outcome::Started)
    }

    /// Stops `app` (thawed first, so it saves on SIGTERM) and waits until
    /// its unit is gone; an app that is not loaded is left as it is.
    pub fn close(&self, app: &App) -> Result<(), Error> {
        if !self.units.state(&app.id).map_err(Error::Systemd)?.loaded() {
            return Ok(());
        }
        if let Err(e) = self.units.stop(&app.id) {
            eprintln!("launch: stopping {}: {e}", app.id);
        }
        self.units.reset_failed(&app.id);
        self.wait_gone(app)
    }

    fn wait_gone(&self, app: &App) -> Result<(), Error> {
        let rounds = (self.limits.gone.as_millis() / self.limits.poll.as_millis().max(1)).max(1);
        let mut state = self.units.state(&app.id).map_err(Error::Systemd)?;
        for _ in 0..rounds {
            if !state.loaded() {
                return Ok(());
            }
            thread::sleep(self.limits.poll);
            state = self.units.state(&app.id).map_err(Error::Systemd)?;
        }
        if state.loaded() {
            return Err(Error::Lingering {
                app: app.id.clone(),
                description: state.description,
                active: state.active,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Background;
    use crate::fake::{FakeUnits, FakeWindows};

    fn app(id: &str) -> App {
        App {
            id: id.into(),
            name: id.to_uppercase(),
            command: format!("run-{id}"),
            description: String::new(),
            color: None,
            icon: None,
            background: true,
        }
    }

    fn config(max: usize) -> Config {
        Config {
            apps: ["a", "b", "c", "d"].map(app).to_vec(),
            background: Background {
                max,
                ..Background::default()
            },
            ..Config::default()
        }
    }

    const FAST: Limits = Limits {
        lock: Duration::ZERO,
        gone: Duration::from_millis(50),
        poll: Duration::from_millis(10),
    };

    fn stage<'a>(
        units: &'a FakeUnits,
        windows: &'a FakeWindows,
        config: &'a Config,
    ) -> Stage<'a, FakeUnits, FakeWindows> {
        Stage {
            units,
            windows,
            config,
            limits: FAST,
        }
    }

    #[test]
    fn starts_when_nothing_runs() {
        let (units, windows, config) = (FakeUnits::default(), FakeWindows::default(), config(3));
        let mut marked = false;
        let outcome = stage(&units, &windows, &config).launch(&app("a"), &[], || marked = true);
        assert_eq!(outcome, Ok(Outcome::Started));
        assert!(marked);
        assert_eq!(units.log(), ["start a: run-a"]);
    }

    #[test]
    fn an_app_still_coming_up_is_left_alone() {
        let (units, windows, config) = (
            FakeUnits::with(&[("a", "activating")]),
            FakeWindows::default(),
            config(3),
        );
        windows.open("a", "apps", true);
        let outcome =
            stage(&units, &windows, &config).launch(&app("a"), &[], || panic!("not starting"));
        assert_eq!(outcome, Ok(Outcome::AlreadyRunning));
        assert!(units.log().is_empty());
        assert!(windows.log().is_empty());
    }

    #[test]
    fn a_background_app_comes_back_thawed_without_a_restart() {
        let (units, windows, config) = (
            FakeUnits::with(&[("a", "active")]),
            FakeWindows::default(),
            config(3),
        );
        units.freeze("a", true);
        windows.open("a", "app-a", true);
        let outcome =
            stage(&units, &windows, &config).launch(&app("a"), &[], || panic!("not starting"));
        assert_eq!(outcome, Ok(Outcome::Resumed));
        assert_eq!(units.log(), ["freeze a", "thaw a"]);
        assert_eq!(windows.log(), ["show app-a"]);
    }

    #[test]
    fn another_app_sends_the_shown_one_to_the_background() {
        let (units, windows, config) = (
            FakeUnits::with(&[("b", "active")]),
            FakeWindows::default(),
            config(3),
        );
        windows.open("b", "app-b", true);
        *windows.shown.lock().unwrap() = Some("app-b".into());
        let outcome = stage(&units, &windows, &config).launch(&app("a"), &["b".into()], || {});
        assert_eq!(outcome, Ok(Outcome::Started));
        assert_eq!(units.log(), ["freeze b", "start a: run-a"]);
        assert_eq!(windows.log(), ["launcher"]);
    }

    #[test]
    fn apps_that_may_not_stay_stop_and_so_does_one_without_a_window() {
        let mut config = config(3);
        config.apps[1].background = false;
        let units = FakeUnits::with(&[("b", "active"), ("c", "activating")]);
        let windows = FakeWindows::default();
        windows.open("b", "app-b", true);
        stage(&units, &windows, &config).park(None).unwrap();
        assert_eq!(units.log(), ["stop b", "stop c"]);
    }

    #[test]
    fn the_least_recently_used_app_makes_room() {
        let (units, windows, config) = (
            FakeUnits::with(&[("a", "active"), ("b", "active"), ("c", "active")]),
            FakeWindows::default(),
            config(3),
        );
        for id in ["a", "b", "c"] {
            windows.open(id, &workspace(id), true);
            units.freeze(id, true);
        }
        units.log.lock().unwrap().clear();
        let recent = ["b".into(), "a".into(), "c".into()];
        stage(&units, &windows, &config)
            .launch(&app("d"), &recent, || {})
            .unwrap();
        assert_eq!(units.log(), ["stop b", "start d: run-d"]);
    }

    #[test]
    fn a_failed_unit_of_the_same_app_is_cleared_and_started_again() {
        let (units, windows, config) = (
            FakeUnits::with(&[("a", "failed")]),
            FakeWindows::default(),
            config(3),
        );
        let outcome = stage(&units, &windows, &config).launch(&app("a"), &[], || {});
        assert_eq!(outcome, Ok(Outcome::Started));
        assert_eq!(units.log(), ["stop a", "reset-failed a", "start a: run-a"]);
    }

    #[test]
    fn a_unit_that_will_not_go_stops_the_launch() {
        let units = FakeUnits {
            stuck: Some("a".into()),
            ..FakeUnits::with(&[("a", "failed")])
        };
        let (windows, config) = (FakeWindows::default(), config(3));
        let err = stage(&units, &windows, &config)
            .launch(&app("a"), &[], || {})
            .unwrap_err();
        assert!(matches!(err, Error::Lingering { .. }), "{err:?}");
        assert!(err.to_string().contains("after stopping a"), "{err}");
        assert!(!units.log().iter().any(|l| l.starts_with("start")));
    }

    #[test]
    fn close_stops_a_background_app_and_leaves_a_stopped_one_alone() {
        let (units, windows, config) = (
            FakeUnits::with(&[("a", "active")]),
            FakeWindows::default(),
            config(3),
        );
        units.freeze("a", true);
        units.log.lock().unwrap().clear();
        let stage = stage(&units, &windows, &config);
        assert_eq!(stage.close(&app("a")), Ok(()));
        assert_eq!(units.log(), ["stop a", "reset-failed a"]);
        assert_eq!(stage.close(&app("b")), Ok(()));
        assert_eq!(units.log().len(), 2);
    }

    #[test]
    fn errors_say_what_happened() {
        assert_eq!(
            Error::Unknown("nope".into()).to_string(),
            "unknown app: nope"
        );
        let busy = Error::Busy {
            app: "a".into(),
            waited: Duration::from_secs(30),
        };
        assert_eq!(
            busy.to_string(),
            "another launch has held the lock for 30 s, giving up on a"
        );
    }
}
