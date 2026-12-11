//! The apps' user units, one `tv-app-<id>` per app: the port the launch
//! logic uses, and its adapter over `systemctl --user` and
//! `systemd-run --user`.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use crate::process;

const UNIT_PREFIX: &str = "tv-app-";
const DESCRIPTION_PREFIX: &str = "tv-app:";
const APP_GROUP: &str = "app";
const SHOW_LIMIT: Duration = Duration::from_secs(5);
const STOP_LIMIT: Duration = Duration::from_secs(20);
const RUN_LIMIT: Duration = Duration::from_secs(20);

/// The part of the unit name that stands for the app: the id with anything
/// a unit name cannot hold replaced.
pub fn unit_id(app: &str) -> String {
    app.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn unit(app: &str) -> String {
    format!("{UNIT_PREFIX}{}.service", unit_id(app))
}

/// What systemd says about an app's unit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnitState {
    pub load: String,
    pub active: String,
    pub description: String,
    /// The unit's control group (systemd's `ControlGroup`).
    pub cgroup: String,
    pub frozen: bool,
}

impl UnitState {
    pub fn loaded(&self) -> bool {
        !self.load.is_empty() && self.load != "not-found"
    }

    /// Running or on its way there.
    pub fn alive(&self) -> bool {
        matches!(self.active.as_str(), "active" | "activating" | "reloading")
    }

    /// The app id the unit was started for.
    pub fn app(&self) -> Option<&str> {
        self.description.strip_prefix(DESCRIPTION_PREFIX)
    }

    fn parse(text: &str) -> Self {
        let mut state = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key {
                "LoadState" => state.load = value.to_owned(),
                "ActiveState" => state.active = value.to_owned(),
                "Description" => state.description = value.to_owned(),
                "ControlGroup" => state.cgroup = value.to_owned(),
                _ => {}
            }
        }
        state
    }
}

pub trait Units {
    fn state(&self, app: &str) -> Result<UnitState, String>;
    /// Every loaded app unit.
    fn all(&self) -> Result<Vec<UnitState>, String>;
    /// Stops the app (thawed first, so it can save on SIGTERM and its
    /// `ExecStopPost` runs).
    fn stop(&self, app: &str) -> Result<(), String>;
    fn reset_failed(&self, app: &str);
    fn start(&self, app: &str, command: &str) -> Result<(), String>;
    /// Freezes (cgroup freezer: no CPU at all) or thaws the app.
    fn freeze(&self, app: &str, frozen: bool);
    /// The [unit id](unit_id) of the app unit that holds `pid`.
    fn owner(&self, pid: u32) -> Option<String>;
}

/// `shell` runs the app commands: `TV_LAUNCHERD_SHELL` (the unit sets Nix's
/// runtime shell), else `sh` from PATH. `gone` (`tv-home` next to the
/// daemon) is each unit's `ExecStop` (`--thaw`: a frozen app takes the
/// stop signal) and `ExecStopPost` (`--gone <id>`, whenever the unit ends,
/// however it ends, so the daemon learns of it).
pub struct Systemd {
    pub shell: PathBuf,
    pub gone: Option<PathBuf>,
}

impl Systemd {
    pub fn from_env() -> Self {
        Self {
            shell: std::env::var_os("TV_LAUNCHERD_SHELL")
                .map_or_else(|| PathBuf::from("sh"), PathBuf::from),
            gone: std::env::current_exe()
                .ok()
                .and_then(|exe| Some(exe.parent()?.join("tv-home")))
                .filter(|path| path.exists()),
        }
    }

    fn run_args(&self, app: &str) -> Vec<String> {
        let mut args = vec![
            "--user".to_owned(),
            format!("--unit={}", unit(app)),
            format!("--description={DESCRIPTION_PREFIX}{app}"),
            "--collect".to_owned(),
            "--property=KillMode=mixed".to_owned(),
            "--property=Delegate=yes".to_owned(),
            format!("--property=DelegateSubgroup={APP_GROUP}"),
        ];
        if let Some(home) = &self.gone {
            args.push(format!("--property=ExecStop={} --thaw", home.display()));
            args.push(format!(
                "--property=ExecStopPost={} --gone {}",
                home.display(),
                unit_id(app)
            ));
        }
        args
    }

    fn systemctl(args: &[&str]) -> Command {
        let mut command = Command::new("systemctl");
        command.arg("--user").args(args);
        command
    }

    fn show(units: &str) -> Result<String, String> {
        let output = process::succeed(
            &mut Self::systemctl(&[
                "show",
                "-p",
                "LoadState",
                "-p",
                "ActiveState",
                "-p",
                "Description",
                "-p",
                "ControlGroup",
                units,
            ]),
            SHOW_LIMIT,
        )?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

impl Units for Systemd {
    fn state(&self, app: &str) -> Result<UnitState, String> {
        Self::show(&unit(app)).map(|text| with_freezer(UnitState::parse(&text)))
    }

    fn all(&self) -> Result<Vec<UnitState>, String> {
        let text = Self::show(&format!("{UNIT_PREFIX}*.service"))?;
        Ok(text
            .split("\n\n")
            .map(|text| with_freezer(UnitState::parse(text)))
            .filter(UnitState::loaded)
            .collect())
    }

    fn stop(&self, app: &str) -> Result<(), String> {
        self.freeze(app, false);
        process::succeed(&mut Self::systemctl(&["stop", &unit(app)]), STOP_LIMIT).map(drop)
    }

    fn reset_failed(&self, app: &str) {
        let _ = process::run(
            &mut Self::systemctl(&["reset-failed", &unit(app)]),
            SHOW_LIMIT,
        );
    }

    fn start(&self, app: &str, command: &str) -> Result<(), String> {
        process::succeed(
            Command::new("systemd-run")
                .args(self.run_args(app))
                .arg(&self.shell)
                .args(["-c", command]),
            RUN_LIMIT,
        )
        .map(drop)
    }

    fn freeze(&self, app: &str, frozen: bool) {
        let Ok(state) = self.state(app) else { return };
        if state.cgroup.is_empty() {
            return;
        }
        if let Err(e) = std::fs::write(freezer(&state.cgroup), if frozen { "1" } else { "0" }) {
            eprintln!("units: freezing {app} ({frozen}): {e}");
        }
    }

    fn owner(&self, pid: u32) -> Option<String> {
        owner(&std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?)
    }
}

/// The freezer of the app's processes: the unit's `app` subgroup
/// (`DelegateSubgroup`), not the unit itself, so systemd's own control
/// processes (`ExecStop`, `ExecStopPost`) are never frozen and a frozen app
/// that gets killed cannot wedge the user manager.
pub fn freezer(cgroup: &str) -> PathBuf {
    PathBuf::from(format!("/sys/fs/cgroup{cgroup}/{APP_GROUP}/cgroup.freeze"))
}

fn with_freezer(mut state: UnitState) -> UnitState {
    state.frozen = !state.cgroup.is_empty()
        && std::fs::read_to_string(freezer(&state.cgroup)).is_ok_and(|v| v.trim() == "1");
    state
}

/// Thaws the app whose unit this process runs in (as its `ExecStop`), so
/// it can take the stop signal.
pub fn thaw_own_unit() -> Result<(), String> {
    let own = std::fs::read_to_string("/proc/self/cgroup").map_err(|e| e.to_string())?;
    let path = own
        .lines()
        .find_map(|line| line.strip_prefix("0::"))
        .ok_or("no cgroup v2 entry")?;
    let unit = path.rsplit_once('/').map_or(path, |(parent, _)| parent);
    std::fs::write(freezer(unit), "0").map_err(|e| e.to_string())
}

fn owner(cgroup: &str) -> Option<String> {
    cgroup
        .split(['/', '\n'])
        .find_map(|part| part.strip_prefix(UNIT_PREFIX)?.strip_suffix(".service"))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_systemctl_show() {
        let state = UnitState::parse(
            "Description=tv-app:youtube\nLoadState=loaded\nActiveState=activating\nControlGroup=/app.slice/tv-app-youtube.service\n",
        );
        assert!(state.loaded());
        assert!(state.alive());
        assert_eq!(
            freezer(&state.cgroup),
            PathBuf::from("/sys/fs/cgroup/app.slice/tv-app-youtube.service/app/cgroup.freeze")
        );
        assert_eq!(state.app(), Some("youtube"));
    }

    #[test]
    fn a_unit_that_is_gone() {
        let state = UnitState::parse(
            "LoadState=not-found\nActiveState=inactive\nDescription=tv-app-x.service\n",
        );
        assert!(!state.loaded());
        assert!(!state.alive());
        assert_eq!(state.app(), None);
    }

    #[test]
    fn one_unit_per_app() {
        assert_eq!(unit("youtube"), "tv-app-youtube.service");
        assert_eq!(unit("my app"), "tv-app-my_app.service");
        assert_eq!(
            owner(
                "0::/user.slice/user-1000.slice/user@1000.service/app.slice/tv-app-moonfin.service\n"
            ),
            Some("moonfin".into())
        );
        assert_eq!(
            owner("0::/user.slice/user-1000.slice/session-1.scope\n"),
            None
        );
    }

    #[test]
    fn the_unit_reports_its_end() {
        let plain = Systemd {
            shell: "sh".into(),
            gone: None,
        };
        assert!(
            !plain
                .run_args("a")
                .iter()
                .any(|a| a.contains("ExecStopPost"))
        );
        let kiosk = Systemd {
            gone: Some("/bin/tv-home".into()),
            ..plain
        };
        assert_eq!(
            kiosk.run_args("a").last().map(String::as_str),
            Some("--property=ExecStopPost=/bin/tv-home --gone a")
        );
        let args = kiosk.run_args("a");
        assert!(args.contains(&"--property=ExecStop=/bin/tv-home --thaw".to_owned()));
        assert!(args.contains(&"--property=DelegateSubgroup=app".to_owned()));
    }

    #[test]
    fn failed_and_deactivating_are_not_alive() {
        for active in ["failed", "deactivating", "inactive"] {
            let state = UnitState {
                active: active.into(),
                ..UnitState::default()
            };
            assert!(!state.alive(), "{active}");
        }
    }
}
