//! The socket: every connection joins the hub (hello, state, changes) and may
//! send requests; each reply goes back on the same connection.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::config::{App, Config};
use crate::hub::{Hub, Sink};
use crate::launch::{Error, Limits, Outcome, Stage, running, workspace};
use crate::lock;
use crate::protocol::{Event, PowerAction, Request, line};
use crate::settings::Settings;
use crate::sway::Windows;
use crate::units::{Units, unit_id};

const WRITE_TIMEOUT: Duration = Duration::from_secs(1);

/// One connection's write half, shared by the hub and the replies so lines
/// never interleave.
#[derive(Clone)]
struct Writer(Arc<Mutex<UnixStream>>);

impl Sink for Writer {
    fn send(&mut self, text: &str) -> std::io::Result<()> {
        let mut stream = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
        stream.write_all(text.as_bytes())
    }
}

pub struct Daemon<U, W> {
    pub hub: Hub,
    pub units: U,
    pub windows: W,
    pub lock: PathBuf,
    pub limits: Limits,
    /// The program that runs power actions (`tv-power`).
    pub power: String,
    /// The settings page's sections and changes.
    pub settings: Settings,
}

impl<U: Units + Send + Sync + 'static, W: Windows + Send + Sync + 'static> Daemon<U, W> {
    /// The reply to `request`, if it gets one.
    pub fn handle(&self, request: Request) -> Option<Event> {
        match request {
            Request::Launch { id } => Some(self.launch(id)),
            Request::Close { id } => Some(self.close(id)),
            Request::Restart { id } => Some(match self.close(id.clone()) {
                Event::Closed { .. } => self.launch(id),
                error => error,
            }),
            Request::Home => Some(self.home()),
            Request::Gone { id } => Some(self.gone(&id)),
            Request::Screen { width, .. } => {
                self.hub.set_screen_width(width);
                None
            }
            Request::Power { action } => Some(self.power(action)),
            Request::PowerMenu => {
                let reply = self.home();
                self.hub.power_menu();
                Some(reply)
            }
            Request::Settings { section } => {
                self.settings.refresh(section);
                None
            }
            Request::Setting {
                section,
                action,
                value,
                secret,
            } => {
                self.settings.change(section, action, value, secret);
                None
            }
            Request::Screensaver { active } => {
                if active != self.hub.screensaver() {
                    eprintln!("screensaver {}", if active { "on" } else { "off" });
                }
                Some(self.hub.set_screensaver(active))
            }
        }
    }

    /// Hands the action to `tv-power` (which only queues it for its daemon,
    /// so this returns at once); reaped on its own thread.
    fn power(&self, action: PowerAction) -> Event {
        let command = action.command();
        eprintln!("power {command}");
        // Checked up front: under qemu-user (aarch64 builds on x86) spawning a
        // missing program "succeeds" and only exits 127 later.
        if !crate::process::found(&self.power) {
            eprintln!("power {command}: {}: not found", self.power);
            return Event::Error {
                id: None,
                message: format!("{}: not found", self.power),
            };
        }
        match Command::new(&self.power).arg(command).spawn() {
            Ok(mut child) => {
                thread::spawn(move || {
                    if let Ok(status) = child.wait()
                        && !status.success()
                    {
                        eprintln!("power {command}: {status}");
                    }
                });
                Event::Power { action }
            }
            Err(e) => {
                eprintln!("power {command}: {}: {e}", self.power);
                Event::Error {
                    id: None,
                    message: format!("{}: {e}", self.power),
                }
            }
        }
    }

    fn launch(&self, id: String) -> Event {
        let result = self.try_launch(&id);
        self.refresh();
        match result {
            Ok(outcome) => {
                if outcome == Outcome::Started {
                    self.hub.arm_starting(&id);
                }
                eprintln!("launch {id}: {outcome:?}");
                Event::Launched { id, outcome }
            }
            Err(e) => {
                self.hub.clear_starting(&id);
                eprintln!("launch {id}: {e}");
                Event::Error {
                    id: Some(id),
                    message: e.to_string(),
                }
            }
        }
    }

    fn stage<'a>(&'a self, config: &'a Config) -> Stage<'a, U, W> {
        Stage {
            units: &self.units,
            windows: &self.windows,
            config,
            limits: self.limits,
        }
    }

    /// Runs `act` on the app under the launch lock. Unknown ids fail before
    /// the lock; the app is looked up again once the lock is held, so a
    /// reload while waiting is honoured.
    fn locked<T>(
        &self,
        id: &str,
        act: impl FnOnce(Stage<'_, U, W>, &App) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let unknown = || Error::Unknown(id.to_owned());
        self.hub.config().app(id).ok_or_else(unknown)?;
        let _held = lock::acquire(&self.lock, self.limits.lock)
            .map_err(|e| Error::Systemd(format!("{}: {e}", self.lock.display())))?
            .ok_or_else(|| Error::Busy {
                app: id.to_owned(),
                waited: self.limits.lock,
            })?;
        let config = self.hub.config();
        let app = config.app(id).ok_or_else(unknown)?;
        act(self.stage(&config), app)
    }

    fn try_launch(&self, id: &str) -> Result<Outcome, Error> {
        let outcome = self.locked(id, |stage, app| {
            stage.launch(app, &self.hub.recent(), || self.hub.begin_starting(id))
        })?;
        self.hub.touch(id);
        Ok(outcome)
    }

    /// Stops the app; its `ExecStopPost` reports it gone as well, and the
    /// launcher takes over if it was on screen.
    fn close(&self, id: String) -> Event {
        let result = self.locked(&id, |stage, app| stage.close(app));
        if result.is_ok() {
            self.forget(&id);
        }
        self.refresh();
        match result {
            Ok(()) => {
                eprintln!("close {id}");
                Event::Closed { id }
            }
            Err(e) => {
                eprintln!("close {id}: {e}");
                Event::Error {
                    id: Some(id),
                    message: e.to_string(),
                }
            }
        }
    }

    fn forget(&self, id: &str) {
        self.hub.forget(id);
        self.hub.clear_starting(id);
        if self.windows.shown().as_deref() == Some(workspace(id).as_str()) {
            self.windows.focus_launcher();
        }
    }

    /// The launcher comes back first, so it is on screen (and has the
    /// focus) while the apps go to the background or stop.
    fn home(&self) -> Event {
        self.hub.clear_any_starting();
        self.hub.set_screensaver(false);
        self.windows.focus_launcher();
        let config = self.hub.config();
        let result = self.stage(&config).park(None);
        self.refresh();
        match result {
            Ok(()) => Event::Home,
            Err(e) => Event::Error {
                id: None,
                message: e.to_string(),
            },
        }
    }

    /// An app's unit ended: when its workspace was on screen the launcher
    /// takes over, and next time the app starts afresh.
    fn gone(&self, unit: &str) -> Event {
        let id = self
            .hub
            .config()
            .apps
            .iter()
            .find(|app| unit_id(&app.id) == unit)
            .map_or_else(|| unit.to_owned(), |app| app.id.clone());
        if self.units.state(&id).is_ok_and(|state| state.alive()) {
            eprintln!("gone: {id}, but a new unit runs already; keeping it");
            return Event::Home;
        }
        eprintln!("gone: {id}");
        self.forget(&id);
        self.refresh();
        Event::Home
    }

    /// Tells the shells which apps are alive.
    fn refresh(&self) {
        match running(&self.units) {
            Ok(running) => self.hub.set_running(running),
            Err(e) => eprintln!("running: {e}"),
        }
    }

    pub fn listen(self, path: &Path) -> std::io::Result<()> {
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        eprintln!("listening on {}", path.display());
        self.serve(listener)
    }

    pub fn serve(self, listener: UnixListener) -> std::io::Result<()> {
        let daemon = Arc::new(self);
        for stream in listener.incoming() {
            let stream = match stream {
                Ok(stream) => stream,
                Err(e) => {
                    eprintln!("accept: {e}");
                    continue;
                }
            };
            let daemon = Arc::clone(&daemon);
            thread::spawn(move || {
                if let Err(e) = daemon.connection(stream) {
                    eprintln!("connection: {e}");
                }
            });
        }
        Ok(())
    }

    fn connection(&self, stream: UnixStream) -> std::io::Result<()> {
        let reader = BufReader::new(stream.try_clone()?);
        let mut writer = Writer(Arc::new(Mutex::new(stream)));
        let client = self.hub.join(Box::new(writer.clone()));
        let result = self.requests(reader, &mut writer);
        self.hub.leave(client);
        result
    }

    fn requests(&self, reader: BufReader<UnixStream>, writer: &mut Writer) -> std::io::Result<()> {
        for text in reader.lines() {
            let text = text?;
            if text.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Request>(&text) {
                Ok(request) => match self.handle(request) {
                    Some(reply) => reply,
                    None => continue,
                },
                Err(e) => Event::Error {
                    id: None,
                    message: format!("bad request: {e}"),
                },
            };
            writer.send(&line(&reply))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::BufRead;

    use super::*;
    use crate::fake::{FakeUnits, FakeWindows};

    struct Client {
        lines: std::io::Lines<BufReader<UnixStream>>,
        stream: RefCell<UnixStream>,
    }

    impl Client {
        fn connect(path: &Path) -> Self {
            let stream = UnixStream::connect(path).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            Self {
                lines: BufReader::new(stream.try_clone().unwrap()).lines(),
                stream: RefCell::new(stream),
            }
        }

        fn next(&mut self) -> serde_json::Value {
            serde_json::from_str(&self.lines.next().unwrap().unwrap()).unwrap()
        }

        fn send(&self, text: &str) {
            self.stream.borrow_mut().write_all(text.as_bytes()).unwrap();
        }
    }

    fn daemon(dir: &Path) -> Daemon<FakeUnits, FakeWindows> {
        let app = |id: &str| App {
            id: id.into(),
            name: id.into(),
            command: "true".into(),
            description: String::new(),
            color: None,
            icon: None,
            background: true,
        };
        let hub = Hub::new(Config {
            apps: vec![app("a"), app("b")],
            settings: crate::settings::fake::settings_section(),
            ..Config::default()
        });
        let settings = Settings::new(
            hub.clone(),
            Box::new(crate::settings::fake::FakeSystem(std::sync::Arc::default())),
            dir.join("settings.json"),
            dir.join("display.json"),
        );
        Daemon {
            hub,
            settings,
            units: FakeUnits::default(),
            windows: FakeWindows::default(),
            lock: dir.join("tv-launch.lock"),
            limits: Limits {
                lock: Duration::from_millis(200),
                gone: Duration::from_millis(50),
                poll: Duration::from_millis(10),
            },
            power: "true".into(),
        }
    }

    #[test]
    fn settings_and_the_screensaver_over_the_socket() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sock");
        let listener = UnixListener::bind(&path).unwrap();
        let daemon = daemon(dir.path());
        let hub = daemon.hub.clone();
        hub.set_slides(vec![crate::protocol::Wallpaper {
            path: "/p/a.jpg".into(),
            key: "a".into(),
            attribution: String::new(),
        }]);
        thread::spawn(move || daemon.serve(listener));

        let mut shell = Client::connect(&path);
        assert_eq!(shell.next()["type"], "hello");
        let state = shell.next();
        assert_eq!(state["settings"]["sections"][0], "wifi");

        shell.send("{\"type\":\"settings\",\"section\":\"standby\"}\n");
        let page = shell.next();
        assert_eq!(page["type"], "settings");
        assert_eq!(page["rows"][0]["value"], "Never");

        shell.send(
            "{\"type\":\"setting\",\"section\":\"standby\",\"action\":\"set\",\"value\":60}\n",
        );
        let page = shell.next();
        assert_eq!(page["rows"][0]["value"], "1 h");
        assert_eq!(page["notice"], "Standby after 1 h");

        let reply = crate::client::request(
            &path,
            &Request::Screensaver { active: true },
            Duration::from_secs(1),
            Duration::from_secs(5),
        )
        .unwrap();
        assert!(
            matches!(reply, Event::Screensaver { active: true, .. }),
            "{reply:?}"
        );
        let shown = shell.next();
        assert_eq!(shown["type"], "screensaver");
        assert_eq!(shown["slides"][0]["path"], "/p/a.jpg");

        shell.send("{\"type\":\"home\"}\n");
        loop {
            let line = shell.next();
            if line["type"] == "screensaver" {
                assert_eq!(line["active"], false);
                break;
            }
        }
        assert!(!hub.screensaver());
    }

    #[test]
    fn a_password_never_shows_in_debug_output() {
        let request: Request = serde_json::from_str(
            r#"{"type":"setting","section":"wifi","action":"connect","value":{"ssid":"X"},"secret":"hunter22"}"#,
        )
        .unwrap();
        let text = format!("{request:?}");
        assert!(!text.contains("hunter22"), "{text}");
    }

    #[test]
    fn power_actions_go_to_the_power_program() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("power.log");
        let script = dir.path().join("tv-power");
        std::fs::write(
            &script,
            format!("#!/bin/sh\necho \"$1\" >> {}\n", log.display()),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut daemon = daemon(dir.path());
        daemon.power = script.display().to_string();
        let reply = daemon.handle(Request::Power {
            action: PowerAction::Restart,
        });
        assert_eq!(
            reply,
            Some(Event::Power {
                action: PowerAction::Restart
            })
        );
        let read = || std::fs::read_to_string(&log).unwrap_or_default();
        for _ in 0..100 {
            if !read().is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(read(), "restart\n");
        daemon.power = dir.path().join("missing").display().to_string();
        assert!(matches!(
            daemon.handle(Request::Power {
                action: PowerAction::Standby
            }),
            Some(Event::Error { .. })
        ));
    }

    #[test]
    fn the_power_menu_comes_with_home() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = daemon(dir.path());
        daemon.handle(Request::Launch { id: "a".into() });
        daemon.windows.open("a", &workspace("a"), true);
        let (tx, rx) = std::sync::mpsc::channel();
        struct Channel(std::sync::mpsc::Sender<String>);
        impl Sink for Channel {
            fn send(&mut self, text: &str) -> std::io::Result<()> {
                self.0.send(text.to_owned()).map_err(std::io::Error::other)
            }
        }
        daemon.hub.join(Box::new(Channel(tx)));
        assert_eq!(daemon.handle(Request::PowerMenu), Some(Event::Home));
        assert_eq!(daemon.windows.shown().as_deref(), Some("home"));
        assert!(daemon.units.frozen("a"));
        let lines: Vec<String> = rx.try_iter().collect();
        assert_eq!(
            lines.last().map(String::as_str),
            Some("{\"type\":\"power_menu\"}\n")
        );
    }

    #[test]
    fn launches_over_the_socket_and_marks_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sock");
        let listener = UnixListener::bind(&path).unwrap();
        let daemon = daemon(dir.path());
        thread::spawn(move || daemon.serve(listener));

        let mut client = Client::connect(&path);
        assert_eq!(client.next()["type"], "hello");
        let state = client.next();
        assert_eq!(state["apps"][1]["id"], "b");
        assert!(state["apps"][0].get("command").is_none());

        client.send("{\"type\":\"launch\",\"id\":\"a\"}\n");
        assert_eq!(client.next()["starting"], "a");
        assert_eq!(client.next()["running"][0], "a");
        let reply = client.next();
        assert_eq!(reply["type"], "launched");
        assert_eq!(reply["outcome"], "started");

        client.send("{\"type\":\"launch\",\"id\":\"a\"}\n");
        assert_eq!(client.next()["outcome"], "already_running");

        client.send("{\"type\":\"launch\",\"id\":\"nope\"}\nnot json\n");
        let unknown = client.next();
        assert_eq!(unknown["type"], "error");
        assert_eq!(unknown["message"], "unknown app: nope");
        assert_eq!(client.next()["type"], "error");

        client.send("{\"type\":\"screen\",\"width\":3840,\"height\":2160}\n");
        client.send("{\"type\":\"home\"}\n");
        let home = client.next();
        assert_eq!(home["starting"], serde_json::Value::Null);
        assert_eq!(
            client.next()["running"],
            serde_json::json!([]),
            "no window yet: stopped"
        );
        assert_eq!(client.next()["type"], "home");
    }

    #[test]
    fn home_sends_the_app_to_the_background_and_it_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = daemon(dir.path());
        daemon.handle(Request::Launch { id: "a".into() });
        daemon.windows.open("a", &workspace("a"), true);
        daemon.handle(Request::Home);
        assert!(daemon.units.frozen("a"));
        assert_eq!(daemon.windows.shown().as_deref(), Some("home"));
        let reply = daemon.handle(Request::Launch { id: "a".into() });
        assert!(
            matches!(
                reply,
                Some(Event::Launched {
                    outcome: Outcome::Resumed,
                    ..
                })
            ),
            "{reply:?}"
        );
        assert!(!daemon.units.frozen("a"));
        assert_eq!(daemon.windows.shown().as_deref(), Some("app-a"));
        assert_eq!(
            daemon
                .units
                .log()
                .iter()
                .filter(|l| l.starts_with("start"))
                .count(),
            1
        );
    }

    #[test]
    fn a_gone_app_on_screen_brings_the_launcher_back() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = daemon(dir.path());
        daemon.handle(Request::Launch { id: "a".into() });
        *daemon.windows.shown.lock().unwrap() = Some("app-a".into());
        daemon.units.units.lock().unwrap().clear();
        daemon.handle(Request::Gone { id: "a".into() });
        assert_eq!(daemon.windows.shown().as_deref(), Some("home"));
        assert!(daemon.hub.recent().is_empty());
    }

    #[test]
    fn a_late_gone_of_the_old_unit_leaves_the_new_start_alone() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = daemon(dir.path());
        daemon.handle(Request::Restart { id: "a".into() });
        assert_eq!(daemon.hub.starting().as_deref(), Some("a"));
        daemon.handle(Request::Gone { id: "a".into() });
        assert_eq!(
            daemon.hub.starting().as_deref(),
            Some("a"),
            "the new unit is still coming up"
        );
        assert_eq!(daemon.hub.recent(), ["a"]);
    }

    #[test]
    fn an_unknown_app_leaves_the_running_one_alone() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = daemon(dir.path());
        daemon.handle(Request::Launch { id: "a".into() });
        let reply = daemon.handle(Request::Launch { id: "nope".into() });
        assert!(matches!(reply, Some(Event::Error { .. })));
        assert_eq!(daemon.units.log(), ["start a: true"]);
    }

    #[test]
    fn a_held_lock_is_an_explicit_error() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = daemon(dir.path());
        let _held = lock::acquire(&daemon.lock, Duration::ZERO)
            .unwrap()
            .unwrap();
        let busy = daemon.try_launch("a").unwrap_err();
        assert!(matches!(busy, Error::Busy { .. }), "{busy:?}");
        assert!(daemon.units.log().is_empty());
    }

    #[test]
    fn the_app_is_looked_up_again_once_the_lock_is_held() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = Arc::new(daemon(dir.path()));
        let held = lock::acquire(&daemon.lock, Duration::ZERO)
            .unwrap()
            .unwrap();
        let waiting = {
            let daemon = Arc::clone(&daemon);
            thread::spawn(move || daemon.try_launch("a"))
        };
        thread::sleep(Duration::from_millis(50));
        daemon.hub.set_config(Config::default());
        drop(held);
        let result = waiting.join().unwrap();
        assert_eq!(result, Err(Error::Unknown("a".into())));
        assert!(daemon.units.log().is_empty());
    }

    #[test]
    fn a_failed_launch_clears_its_mark() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = daemon(dir.path());
        let _held = lock::acquire(&daemon.lock, Duration::ZERO)
            .unwrap()
            .unwrap();
        daemon.hub.begin_starting("a");
        assert!(matches!(
            daemon.handle(Request::Launch { id: "a".into() }),
            Some(Event::Error { .. })
        ));
        assert_eq!(daemon.hub.starting(), None);
    }

    fn starts(daemon: &Daemon<FakeUnits, FakeWindows>) -> usize {
        daemon
            .units
            .log()
            .iter()
            .filter(|l| l.starts_with("start"))
            .count()
    }

    #[test]
    fn close_stops_a_background_app() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = daemon(dir.path());
        daemon.handle(Request::Launch { id: "a".into() });
        daemon.windows.open("a", &workspace("a"), true);
        daemon.handle(Request::Home);
        assert_eq!(daemon.hub.recent(), ["a"]);
        let reply = daemon.handle(Request::Close { id: "a".into() });
        assert_eq!(reply, Some(Event::Closed { id: "a".into() }));
        assert!(daemon.units.log().contains(&"stop a".to_owned()));
        assert_eq!(running(&daemon.units), Ok(vec![]));
        assert!(daemon.hub.recent().is_empty());
        assert_eq!(
            daemon.handle(Request::Close { id: "a".into() }),
            Some(Event::Closed { id: "a".into() }),
            "closing a stopped app is fine"
        );
        assert!(matches!(
            daemon.handle(Request::Close { id: "nope".into() }),
            Some(Event::Error { .. })
        ));
    }

    #[test]
    fn restart_stops_and_starts_afresh() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = daemon(dir.path());
        daemon.handle(Request::Launch { id: "a".into() });
        daemon.windows.open("a", &workspace("a"), true);
        daemon.handle(Request::Home);
        let reply = daemon.handle(Request::Restart { id: "a".into() });
        assert!(
            matches!(
                reply,
                Some(Event::Launched {
                    outcome: Outcome::Started,
                    ..
                })
            ),
            "{reply:?}"
        );
        assert_eq!(starts(&daemon), 2);
        let log = daemon.units.log();
        let stop = log.iter().position(|l| l == "stop a").unwrap();
        assert!(log[stop..].iter().any(|l| l.starts_with("start a")));
    }

    #[test]
    fn a_held_lock_fails_a_close() {
        let dir = tempfile::tempdir().unwrap();
        let daemon = daemon(dir.path());
        daemon.handle(Request::Launch { id: "a".into() });
        let _held = lock::acquire(&daemon.lock, Duration::ZERO)
            .unwrap()
            .unwrap();
        assert!(matches!(
            daemon.handle(Request::Restart { id: "a".into() }),
            Some(Event::Error { .. })
        ));
        assert_eq!(starts(&daemon), 1);
        assert_eq!(running(&daemon.units), Ok(vec!["a".to_owned()]));
    }
}
