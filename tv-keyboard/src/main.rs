use rustix::event::{PollFd, PollFlags, Timespec, poll};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tv_keyboard::board::{Board, Effect, Mode};
use tv_keyboard::config::{self, Config};
use tv_keyboard::focus;
use tv_keyboard::layout::Layout;
use tv_keyboard::notify::Notifier;
use tv_keyboard::phone::Phone;
use tv_keyboard::server::{self, Request, Server};
use tv_keyboard::view;
use tv_keyboard::wayland::{self, Event, Ime};

/// After the keyboard's own edit, the field's reports are trusted again
/// once this long has passed without another one (a client may answer a
/// commit with its text from before it).
const SETTLE: Duration = Duration::from_millis(500);

struct Held {
    code: u32,
    next: Instant,
}

fn fallback() -> Config {
    Config {
        layout: Layout::us(),
        quiet: Vec::new(),
        no_backspace: Vec::new(),
        phone: Default::default(),
        raw: json!({"layout": "us"}),
    }
}

fn would_block(error: &wayland_client::backend::WaylandError) -> bool {
    matches!(error, wayland_client::backend::WaylandError::Io(e) if e.kind() == std::io::ErrorKind::WouldBlock)
}

/// Applies the board's effects; returns whether one edited the field.
fn apply(ime: &mut Ime, effects: Vec<Effect>) -> bool {
    let mut edited = false;
    for effect in effects {
        edited |= matches!(
            effect,
            Effect::Commit(_) | Effect::Tap(_) | Effect::DeleteBack
        );
        ime.apply(effect);
    }
    edited
}

fn timespec(wait: Duration) -> Timespec {
    Timespec {
        tv_sec: wait.as_secs() as i64,
        tv_nsec: i64::from(wait.subsec_nanos()),
    }
}

fn run() -> Result<(), String> {
    let config = config::load(&config::path()).unwrap_or_else(|e| {
        eprintln!("tv-keyboardd: {e}; using the us layout");
        fallback()
    });
    let (conn, mut queue, mut ime) = wayland::connect()?;
    let mut board = Board::new(config.layout.clone());
    let socket = server::default_path();
    let mut server = Server::bind(&socket).map_err(|e| format!("{}: {e}", socket.display()))?;
    let mut notifier = Notifier::from_env();
    let mut phone = Phone::new(config.phone.clone());
    let mut shown = view::state(&board);
    let mut held: Option<Held> = None;
    let mut long_press: Option<Instant> = None;
    let mut last_edit: Option<Instant> = None;
    notifier.ready();
    eprintln!(
        "tv-keyboardd: ready ({} layout, {})",
        config.layout.name,
        socket.display()
    );

    loop {
        let now = Instant::now();
        let ping = notifier.alive(now);
        match queue.flush() {
            Err(e) if !would_block(&e) => return Err(format!("wayland: {e}")),
            _ => {}
        }
        let guard = loop {
            match queue.prepare_read() {
                Some(guard) => break guard,
                None => {
                    queue
                        .dispatch_pending(&mut ime)
                        .map_err(|e| format!("wayland: {e}"))?;
                }
            }
        };
        let deadline = [
            held.as_ref().map(|h| h.next),
            long_press,
            ping,
            phone.deadline(),
        ]
        .into_iter()
        .flatten()
        .min();
        let timeout = deadline.map(|d| timespec(d.saturating_duration_since(now)));
        let wayland_ready = {
            let mut fds: Vec<PollFd> = std::iter::once(PollFd::from_borrowed_fd(
                guard.connection_fd(),
                PollFlags::IN,
            ))
            .chain(
                server
                    .fds()
                    .into_iter()
                    .chain(phone.fds())
                    .map(|(fd, writing)| {
                        let flags = if writing {
                            PollFlags::IN | PollFlags::OUT
                        } else {
                            PollFlags::IN
                        };
                        PollFd::from_borrowed_fd(fd, flags)
                    }),
            )
            .collect();
            match poll(&mut fds, timeout.as_ref()) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(e) => return Err(format!("poll: {e}")),
            }
            !fds[0].revents().is_empty()
        };
        if wayland_ready {
            match guard.read() {
                Err(e) if !would_block(&e) => return Err(format!("wayland: {e}")),
                _ => {}
            }
        } else {
            drop(guard);
        }
        queue
            .dispatch_pending(&mut ime)
            .map_err(|e| format!("wayland: {e}"))?;
        if ime.unavailable {
            return Err("another input method is running".into());
        }

        for event in std::mem::take(&mut ime.events) {
            let effects = match event {
                Event::Activate(field) => {
                    let app = if config.quiet.is_empty() && config.no_backspace.is_empty() {
                        None
                    } else {
                        focus::current()
                    };
                    let listed = |ids: &[String]| app.as_ref().is_some_and(|a| ids.contains(a));
                    let quiet = listed(&config.quiet);
                    let no_backspace = listed(&config.no_backspace);
                    eprintln!(
                        "tv-keyboardd: text field focused{}{}",
                        if quiet { " (no preview)" } else { "" },
                        if no_backspace {
                            " (deletes without Backspace)"
                        } else {
                            ""
                        }
                    );
                    board.set_quiet(quiet);
                    board.set_no_backspace(no_backspace);
                    board.activate(field)
                }
                Event::Update { field, external } => {
                    let settled = last_edit.is_none_or(|t| t.elapsed() >= SETTLE);
                    let old = board.field();
                    if (old.secret, old.numeric) != (field.secret, field.numeric) {
                        eprintln!(
                            "tv-keyboardd: text field is now{}{}",
                            if field.secret { " secret" } else { " plain" },
                            if field.numeric { ", numeric" } else { "" }
                        );
                    }
                    board.update(field, external || settled);
                    vec![]
                }
                Event::Deactivate => {
                    eprintln!("tv-keyboardd: text field left");
                    held = None;
                    board.deactivate()
                }
                Event::Key { code, pressed } => {
                    let (rate, delay) = ime.repeat;
                    if pressed && rate > 0 && board.repeats(code) {
                        held = Some(Held {
                            code,
                            next: Instant::now() + Duration::from_millis(delay.max(0) as u64),
                        });
                    } else if held.as_ref().is_some_and(|h| h.code == code) {
                        held = None;
                    }
                    let effects = board.key(code, pressed);
                    if pressed && board.holding() == Some(code) {
                        long_press =
                            Some(Instant::now() + Duration::from_millis(delay.max(0) as u64));
                    }
                    effects
                }
            };
            if apply(&mut ime, effects) {
                last_edit = Some(Instant::now());
            }
        }
        if board.holding().is_none() {
            long_press = None;
        }

        if let Some(h) = held.as_mut()
            && Instant::now() >= h.next
        {
            let code = h.code;
            if board.repeats(code) {
                h.next += Duration::from_millis(1000 / ime.repeat.0.max(1) as u64);
                let effects = board.key(code, true);
                if apply(&mut ime, effects) {
                    last_edit = Some(Instant::now());
                }
            } else {
                held = None;
            }
        }
        if long_press.is_some_and(|t| Instant::now() >= t) {
            long_press = None;
            board.long_press();
        }

        server.accept(&[view::hello(), view::look(&config.raw), shown.clone()]);
        for request in server.read() {
            if let Request::Press { row, col } = request {
                let effects = board.press(row, col);
                if apply(&mut ime, effects) {
                    last_edit = Some(Instant::now());
                }
            }
        }
        let effects = board.set_panel(server.ready());
        apply(&mut ime, effects);

        // Text from the phone, typed as if it came from the keys.
        phone.update(board.mode() == Mode::Shown, Instant::now());
        phone.serve(
            Instant::now(),
            &mut |text, enter| match board.paste(text, enter) {
                Some(effects) => {
                    if apply(&mut ime, effects) {
                        last_edit = Some(Instant::now());
                    }
                    true
                }
                None => false,
            },
        );

        let mut state: Value = view::state(&board);
        state["phone"] = phone.view();
        if state != shown {
            shown = state;
            server.broadcast(&shown);
        }
        match conn.flush() {
            Err(e) if !would_block(&e) => return Err(format!("wayland: {e}")),
            _ => {}
        }
    }
}

fn main() {
    let result = match std::env::args().nth(1).as_deref() {
        Some("state") => server::print_state(&server::default_path()),
        Some(other) => Err(format!("unknown command {other:?} (expected: state)")),
        None => run(),
    };
    if let Err(e) = result {
        eprintln!("tv-keyboardd: {e}");
        std::process::exit(1);
    }
}
