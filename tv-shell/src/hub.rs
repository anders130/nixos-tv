//! The daemon's state (config, the starting app, the clock) and the clients
//! that see it: a config or starting change goes out to all of them as a
//! `state` line, the clock as a `clock` line.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use crate::config::Config;
use crate::protocol::{Clock, Event, State, VERSION, Wallpaper, line};

const DEFAULT_SCREEN_WIDTH: u32 = 1920;

/// Where a client's lines go.
pub trait Sink: Send {
    fn send(&mut self, text: &str) -> std::io::Result<()>;
}

pub type ClientId = u64;

/// The app that is starting. Unarmed while the previous app is being stopped;
/// armed once its unit runs, so the starting watch may clear it. `start`
/// tells one start from the next of the same app (a restart).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Mark {
    id: String,
    armed: bool,
    start: u64,
}

/// A start the starting watch follows: the app and which start it is.
pub type Start = (String, u64);

#[derive(Default)]
struct Inner {
    config: Config,
    generation: u64,
    starting: Option<Mark>,
    starts: u64,
    running: Vec<String>,
    recent: Vec<String>,
    clock: Option<Clock>,
    wallpaper: Option<Wallpaper>,
    screen_width: Option<u32>,
    /// The screensaver is up.
    screensaver: bool,
    /// The pictures it shows: local wallpapers and the cache.
    slides: Vec<Wallpaper>,
    clients: Vec<(ClientId, Box<dyn Sink>)>,
    next: ClientId,
}

impl Inner {
    fn state(&self) -> String {
        let starting = self.starting.as_ref().map(|mark| mark.id.as_str());
        line(&Event::State(State::new(
            &self.config,
            starting,
            &self.running,
        )))
    }

    fn send_all(&mut self, text: &str) {
        self.clients
            .retain_mut(|(_, client)| client.send(text).is_ok());
    }

    fn broadcast(&mut self) {
        let text = self.state();
        self.send_all(&text);
    }

    fn screensaver_event(&self) -> Event {
        Event::Screensaver {
            active: self.screensaver,
            slides: if self.screensaver {
                self.slides.clone()
            } else {
                Vec::new()
            },
        }
    }

    fn screensaver_line(&self) -> String {
        line(&self.screensaver_event())
    }
}

/// Shared between the socket, the watches, the launcher and the starting watch.
#[derive(Clone, Default)]
pub struct Hub {
    inner: Arc<Mutex<Inner>>,
    armed: Arc<Condvar>,
    reconfigured: Arc<Condvar>,
}

impl Hub {
    pub fn new(config: Config) -> Self {
        let hub = Self::default();
        hub.lock().config = config;
        hub
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Greets a client with hello, state and clock; it gets every later
    /// change until it [leaves](Hub::leave).
    pub fn join(&self, mut client: Box<dyn Sink>) -> ClientId {
        let mut inner = self.lock();
        inner.next += 1;
        let id = inner.next;
        let mut greeting = line(&Event::Hello { version: VERSION }) + &inner.state();
        if let Some(clock) = &inner.clock {
            greeting += &line(&Event::Clock(clock.clone()));
        }
        if inner.wallpaper.is_some() {
            greeting += &line(&Event::Wallpaper {
                wallpaper: inner.wallpaper.clone(),
            });
        }
        if inner.screensaver {
            greeting += &inner.screensaver_line();
        }
        if client.send(&greeting).is_ok() {
            inner.clients.push((id, client));
        }
        id
    }

    pub fn leave(&self, id: ClientId) {
        self.lock().clients.retain(|(client, _)| *client != id);
    }

    pub fn config(&self) -> Config {
        self.lock().config.clone()
    }

    pub fn set_config(&self, config: Config) {
        let mut inner = self.lock();
        if inner.config != config {
            inner.config = config;
            inner.generation += 1;
            inner.broadcast();
            self.reconfigured.notify_all();
        }
    }

    pub fn starting(&self) -> Option<String> {
        self.lock().starting.as_ref().map(|mark| mark.id.clone())
    }

    fn set_mark(&self, mark: Option<Mark>) {
        let mut inner = self.lock();
        if inner.starting == mark {
            return;
        }
        let shown =
            inner.starting.as_ref().map(|m| m.id.clone()) != mark.as_ref().map(|m| m.id.clone());
        inner.starting = mark;
        if shown {
            inner.broadcast();
        }
        self.armed.notify_all();
    }

    /// The begun start of `id`, else a new one.
    fn start_of(&self, id: &str, begun: bool) -> u64 {
        let mut inner = self.lock();
        match &inner.starting {
            Some(mark) if begun && mark.id == id && !mark.armed => mark.start,
            _ => {
                inner.starts += 1;
                inner.starts
            }
        }
    }

    /// `id` will start (the previous app may still be stopping).
    pub fn begin_starting(&self, id: &str) {
        let start = self.start_of(id, false);
        self.set_mark(Some(Mark {
            id: id.to_owned(),
            armed: false,
            start,
        }));
    }

    /// `id`'s unit runs; from now on its window or its end clears the mark.
    pub fn arm_starting(&self, id: &str) {
        let start = self.start_of(id, true);
        self.set_mark(Some(Mark {
            id: id.to_owned(),
            armed: true,
            start,
        }));
    }

    /// The armed start, if any.
    pub fn armed(&self) -> Option<Start> {
        match &self.lock().starting {
            Some(mark) if mark.armed => Some((mark.id.clone(), mark.start)),
            _ => None,
        }
    }

    /// Clears the mark only while it is still `id`'s (a newer launch keeps its own).
    pub fn clear_starting(&self, id: &str) {
        if self.starting().as_deref() == Some(id) {
            self.set_mark(None);
        }
    }

    /// Clears the mark only while it is still this very start.
    pub fn finish(&self, start: &Start) {
        let mut inner = self.lock();
        if inner
            .starting
            .as_ref()
            .is_some_and(|mark| mark.armed && (&mark.id, mark.start) == (&start.0, start.1))
        {
            inner.starting = None;
            inner.broadcast();
            self.armed.notify_all();
        }
    }

    pub fn clear_any_starting(&self) {
        self.set_mark(None);
    }

    /// Blocks until a started app waits for its window.
    pub fn wait_armed(&self) -> Start {
        let mut inner = self.lock();
        loop {
            if let Some(Mark {
                id,
                armed: true,
                start,
            }) = &inner.starting
            {
                return (id.clone(), *start);
            }
            inner = self
                .armed
                .wait(inner)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    /// Waits up to `limit` for a config change; the config afterwards.
    pub fn wait_config(&self, limit: std::time::Duration) -> Config {
        let inner = self.lock();
        let seen = inner.generation;
        let (inner, _) = self
            .reconfigured
            .wait_timeout_while(inner, limit, |inner| inner.generation == seen)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.config.clone()
    }

    pub fn set_clock(&self, clock: Clock) {
        let mut inner = self.lock();
        if inner.clock.as_ref() != Some(&clock) {
            let text = line(&Event::Clock(clock.clone()));
            inner.clock = Some(clock);
            inner.send_all(&text);
        }
    }

    /// The picture the shells show (`None`: the plain backdrop).
    pub fn set_wallpaper(&self, wallpaper: Option<Wallpaper>) {
        let mut inner = self.lock();
        if inner.wallpaper != wallpaper {
            let text = line(&Event::Wallpaper {
                wallpaper: wallpaper.clone(),
            });
            inner.wallpaper = wallpaper;
            inner.send_all(&text);
        }
    }

    pub fn set_screen_width(&self, width: u32) {
        self.lock().screen_width = Some(width);
    }

    /// The shell's screen width in device pixels (1920 until it reports).
    pub fn screen_width(&self) -> u32 {
        self.lock().screen_width.unwrap_or(DEFAULT_SCREEN_WIDTH)
    }

    /// The apps alive (in the background or on screen), for the tiles.
    pub fn set_running(&self, mut running: Vec<String>) {
        running.sort();
        let mut inner = self.lock();
        if inner.running != running {
            inner.running = running;
            inner.broadcast();
        }
    }

    /// `id` was opened just now.
    pub fn touch(&self, id: &str) {
        let mut inner = self.lock();
        inner.recent.retain(|r| r != id);
        inner.recent.push(id.to_owned());
    }

    pub fn forget(&self, id: &str) {
        self.lock().recent.retain(|r| r != id);
    }

    /// The apps by when they were last opened, oldest first.
    pub fn recent(&self) -> Vec<String> {
        self.lock().recent.clone()
    }

    /// Tells the shells their QML changed.
    pub fn reload_shell(&self) {
        self.lock().send_all(&line(&Event::Reload));
    }

    /// Tells the shells to open their power menu.
    pub fn power_menu(&self) {
        self.lock().send_all(&line(&Event::PowerMenu));
    }

    /// A settings page (or any other line) to every shell.
    pub fn send(&self, event: &Event) {
        self.lock().send_all(&line(event));
    }

    /// The screensaver comes up or goes; the shells hear of a change. The
    /// event either way (the requester's reply).
    pub fn set_screensaver(&self, active: bool) -> Event {
        let mut inner = self.lock();
        if inner.screensaver != active {
            inner.screensaver = active;
            let text = inner.screensaver_line();
            inner.send_all(&text);
        }
        inner.screensaver_event()
    }

    pub fn screensaver(&self) -> bool {
        self.lock().screensaver
    }

    /// The pictures the screensaver may show.
    pub fn set_slides(&self, slides: Vec<Wallpaper>) {
        self.lock().slides = slides;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};

    use super::*;
    use crate::config::App;

    struct Channel(Sender<String>);

    impl Sink for Channel {
        fn send(&mut self, text: &str) -> std::io::Result<()> {
            self.0.send(text.to_owned()).map_err(std::io::Error::other)
        }
    }

    fn config(ids: &[&str]) -> Config {
        Config {
            apps: ids
                .iter()
                .map(|id| App {
                    id: (*id).into(),
                    name: (*id).into(),
                    command: "true".into(),
                    description: String::new(),
                    color: None,
                    icon: None,
                    background: true,
                })
                .collect(),
            ..Config::default()
        }
    }

    fn clock(time: &str) -> Clock {
        Clock {
            time: time.into(),
            date: "Tuesday".into(),
        }
    }

    #[test]
    fn a_client_gets_hello_state_clock_and_changes() {
        let hub = Hub::new(config(&["a"]));
        hub.set_clock(clock("12:00"));
        let (tx, rx) = channel();
        hub.join(Box::new(Channel(tx)));
        let greeting = rx.recv().unwrap();
        assert!(greeting.starts_with("{\"type\":\"hello\",\"version\":1}\n{\"type\":\"state\""));
        assert!(
            greeting.ends_with("{\"type\":\"clock\",\"time\":\"12:00\",\"date\":\"Tuesday\"}\n")
        );
        hub.begin_starting("a");
        assert!(rx.recv().unwrap().contains(r#""starting":"a""#));
        hub.set_config(config(&["a", "b"]));
        assert!(rx.recv().unwrap().contains(r#""id":"b""#));
        hub.set_clock(clock("12:01"));
        assert!(rx.recv().unwrap().contains("12:01"));
        hub.reload_shell();
        assert_eq!(rx.recv().unwrap(), "{\"type\":\"reload\"}\n");
    }

    #[test]
    fn nothing_goes_out_without_a_change() {
        let hub = Hub::new(config(&["a"]));
        hub.set_clock(clock("12:00"));
        hub.begin_starting("a");
        let (tx, rx) = channel();
        hub.join(Box::new(Channel(tx)));
        rx.recv().unwrap();
        hub.set_config(config(&["a"]));
        hub.set_clock(clock("12:00"));
        hub.arm_starting("a");
        assert!(
            rx.try_recv().is_err(),
            "arming does not change what is shown"
        );
    }

    #[test]
    fn gone_and_departed_clients_are_dropped() {
        let hub = Hub::new(Config::default());
        let (tx, rx) = channel();
        hub.join(Box::new(Channel(tx)));
        drop(rx);
        let (tx, _rx) = channel();
        let left = hub.join(Box::new(Channel(tx)));
        hub.begin_starting("a");
        assert_eq!(hub.lock().clients.len(), 1);
        hub.leave(left);
        assert!(hub.lock().clients.is_empty());
    }

    #[test]
    fn clearing_keeps_a_newer_mark() {
        let hub = Hub::default();
        hub.begin_starting("b");
        hub.clear_starting("a");
        assert_eq!(hub.starting().as_deref(), Some("b"));
        hub.clear_starting("b");
        assert_eq!(hub.starting(), None);
    }

    #[test]
    fn waits_for_an_armed_start() {
        let hub = Hub::default();
        let waiter = {
            let hub = hub.clone();
            std::thread::spawn(move || hub.wait_armed())
        };
        hub.begin_starting("c");
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(!waiter.is_finished(), "a switch in progress is not armed");
        hub.arm_starting("c");
        let (id, start) = waiter.join().unwrap();
        assert_eq!(id, "c");
        assert_eq!(hub.armed(), Some(("c".into(), start)));
        hub.begin_starting("c");
        hub.arm_starting("c");
        assert_ne!(
            hub.armed(),
            Some(("c".into(), start)),
            "a restart is a new start"
        );
    }
}
