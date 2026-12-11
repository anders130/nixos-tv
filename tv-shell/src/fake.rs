//! Test doubles for the units and the compositor: in-memory state and a log
//! of what was asked of them.

use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::sway::{Window, Windows};
use crate::units::{UnitState, Units, unit_id};

fn running(app: &str) -> UnitState {
    UnitState {
        load: "loaded".into(),
        active: "active".into(),
        description: format!("tv-app:{app}"),
        cgroup: String::new(),
        frozen: false,
    }
}

#[derive(Default)]
pub struct FakeUnits {
    pub units: Mutex<BTreeMap<String, UnitState>>,
    pub log: Mutex<Vec<String>>,
    /// The app a stop leaves loaded (a unit that will not go).
    pub stuck: Option<String>,
}

impl FakeUnits {
    pub fn with(apps: &[(&str, &str)]) -> Self {
        let units = Self::default();
        for (app, active) in apps {
            units.units.lock().unwrap().insert(
                (*app).to_owned(),
                UnitState {
                    active: (*active).into(),
                    ..running(app)
                },
            );
        }
        units
    }

    pub fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    fn note(&self, entry: String) {
        self.log.lock().unwrap().push(entry);
    }

    pub fn frozen(&self, app: &str) -> bool {
        self.units
            .lock()
            .unwrap()
            .get(app)
            .is_some_and(|u| u.frozen)
    }
}

impl Units for FakeUnits {
    fn state(&self, app: &str) -> Result<UnitState, String> {
        Ok(self
            .units
            .lock()
            .unwrap()
            .get(app)
            .cloned()
            .unwrap_or(UnitState {
                load: "not-found".into(),
                active: "inactive".into(),
                ..UnitState::default()
            }))
    }

    fn all(&self) -> Result<Vec<UnitState>, String> {
        Ok(self.units.lock().unwrap().values().cloned().collect())
    }

    fn stop(&self, app: &str) -> Result<(), String> {
        self.note(format!("stop {app}"));
        let mut units = self.units.lock().unwrap();
        if self.stuck.as_deref() == Some(app) {
            if let Some(unit) = units.get_mut(app) {
                unit.active = "deactivating".into();
            }
        } else {
            units.remove(app);
        }
        Ok(())
    }

    fn reset_failed(&self, app: &str) {
        self.note(format!("reset-failed {app}"));
    }

    fn start(&self, app: &str, command: &str) -> Result<(), String> {
        self.note(format!("start {app}: {command}"));
        self.units
            .lock()
            .unwrap()
            .insert(app.to_owned(), running(app));
        Ok(())
    }

    fn freeze(&self, app: &str, frozen: bool) {
        self.note(format!("{} {app}", if frozen { "freeze" } else { "thaw" }));
        if let Some(unit) = self.units.lock().unwrap().get_mut(app) {
            unit.frozen = frozen;
        }
    }

    /// Windows of app `x` have pid `x`'s first byte.
    fn owner(&self, pid: u32) -> Option<String> {
        self.units
            .lock()
            .unwrap()
            .keys()
            .find(|app| app.bytes().next().map(u32::from) == Some(pid))
            .map(|app| unit_id(app))
    }
}

#[derive(Default)]
pub struct FakeWindows {
    pub windows: Mutex<Vec<Window>>,
    pub shown: Mutex<Option<String>>,
    pub lit: Mutex<bool>,
    pub log: Mutex<Vec<String>>,
}

impl FakeWindows {
    /// `app`'s window on `workspace`.
    pub fn open(&self, app: &str, workspace: &str, fullscreen: bool) {
        let mut windows = self.windows.lock().unwrap();
        windows.retain(|w| w.pid != pid(app));
        windows.push(Window {
            id: i64::from(pid(app)),
            pid: pid(app),
            size: (1920, 1080),
            fullscreen,
            workspace: workspace.into(),
        });
    }

    pub fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

pub fn pid(app: &str) -> u32 {
    app.bytes().next().map(u32::from).unwrap_or_default()
}

impl Windows for FakeWindows {
    fn windows(&self) -> Vec<Window> {
        self.windows.lock().unwrap().clone()
    }

    fn shown(&self) -> Option<String> {
        self.shown.lock().unwrap().clone()
    }

    fn show(&self, window: &Window, workspace: &str) {
        self.log.lock().unwrap().push(format!("show {workspace}"));
        for w in self.windows.lock().unwrap().iter_mut() {
            if w.id == window.id {
                w.workspace = workspace.into();
            }
        }
        *self.shown.lock().unwrap() = Some(workspace.into());
    }

    fn focus_launcher(&self) {
        self.log.lock().unwrap().push("launcher".into());
        *self.shown.lock().unwrap() = Some("home".into());
    }

    fn backstage_lit(&self) -> bool {
        *self.lit.lock().unwrap()
    }
}
