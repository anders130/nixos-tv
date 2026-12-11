//! The starting watch: while a started app has not shown up, the launcher
//! stays on screen with the tile marked as starting. Sway maps the app's
//! window on the workspace `apps` on a virtual output, where it renders as
//! usual but out of sight, so whatever the app does while it comes up (an
//! empty first frame, leaving and re-entering fullscreen, a resize) is not
//! seen. The window goes to the screen (its own workspace) once it is
//! fullscreen, has kept its place for a moment and the backstage shows
//! something other than black; or after a longer still moment whatever it
//! draws; or at the latest a while after it appeared. The mark goes when the
//! app is on screen, or its unit ended.

use std::thread;
use std::time::{Duration, Instant};

use crate::hub::Hub;
use crate::launch::{window, workspace};
use crate::sway::{Window, Windows};
use crate::units::Units;

pub const POLL: Duration = Duration::from_millis(100);
/// Still this long and drawn: shown.
pub const QUICK: Duration = Duration::from_millis(300);
/// Still this long, drawn or not: shown.
pub const SETTLE: Duration = Duration::from_millis(1500);
/// Shown anyway once the app has had a window this long.
pub const PATIENCE: Duration = Duration::from_secs(8);

/// What one look at the app's unit and window says.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// The app is on screen, stopped, or another app took over.
    Done,
    /// Show the window now.
    Show(Window),
    Wait,
}

/// Remembers when the window first appeared and since when it has looked
/// the same.
#[derive(Default)]
pub struct Settle {
    first: Option<Instant>,
    same: Option<(Window, Instant)>,
}

impl Settle {
    pub fn step(
        &mut self,
        id: &str,
        units: &impl Units,
        windows: &impl Windows,
        now: Instant,
    ) -> Step {
        match units.state(id) {
            Ok(state) if !state.alive() || state.app() != Some(id) => return Step::Done,
            Ok(_) => {}
            Err(e) => {
                eprintln!("starting: {e}");
                return Step::Wait;
            }
        }
        let place = workspace(id);
        if windows.shown().as_deref() == Some(place.as_str()) {
            return Step::Done;
        }
        let Some(window) = window(id, units, windows) else {
            self.same = None;
            return Step::Wait;
        };
        if window.workspace == place {
            return Step::Done;
        }
        let first = *self.first.get_or_insert(now);
        let since = match &self.same {
            Some((seen, since)) if *seen == window => *since,
            _ => {
                self.same = Some((window.clone(), now));
                now
            }
        };
        let still = now.duration_since(since);
        let ready =
            window.fullscreen && (still >= SETTLE || (still >= QUICK && windows.backstage_lit()));
        if ready || now.duration_since(first) >= PATIENCE {
            Step::Show(window)
        } else {
            Step::Wait
        }
    }
}

pub fn watch(hub: &Hub, units: &impl Units, windows: &impl Windows) -> ! {
    loop {
        let start = hub.wait_armed();
        let id = start.0.clone();
        let mut settle = Settle::default();
        while hub.armed().as_ref() == Some(&start) {
            thread::sleep(POLL);
            match settle.step(&id, units, windows, Instant::now()) {
                Step::Done => hub.finish(&start),
                Step::Show(window) => {
                    eprintln!("starting: showing {id}");
                    windows.show(&window, &workspace(&id));
                }
                Step::Wait => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeUnits, FakeWindows};

    fn running() -> FakeUnits {
        FakeUnits::with(&[("c", "active")])
    }

    fn shown(step: Step) -> bool {
        matches!(step, Step::Show(_))
    }

    #[test]
    fn waits_while_the_app_has_no_window() {
        let (units, windows) = (running(), FakeWindows::default());
        let mut settle = Settle::default();
        let t = Instant::now();
        assert_eq!(settle.step("c", &units, &windows, t), Step::Wait);
        assert_eq!(
            settle.step("c", &units, &windows, t + PATIENCE * 2),
            Step::Wait
        );
    }

    #[test]
    fn a_drawn_fullscreen_window_shows_quickly() {
        let (units, windows) = (running(), FakeWindows::default());
        let mut settle = Settle::default();
        let t = Instant::now();
        windows.open("c", "apps", false);
        assert_eq!(settle.step("c", &units, &windows, t), Step::Wait);
        windows.open("c", "apps", true);
        let fullscreen = t + POLL;
        assert_eq!(settle.step("c", &units, &windows, fullscreen), Step::Wait);
        assert_eq!(
            settle.step("c", &units, &windows, fullscreen + QUICK),
            Step::Wait,
            "still black"
        );
        *windows.lit.lock().unwrap() = true;
        assert!(shown(settle.step(
            "c",
            &units,
            &windows,
            fullscreen + QUICK
        )));
    }

    #[test]
    fn a_black_fullscreen_window_shows_after_a_longer_still_moment() {
        let (units, windows) = (running(), FakeWindows::default());
        let mut settle = Settle::default();
        let t = Instant::now();
        windows.open("c", "apps", true);
        assert_eq!(settle.step("c", &units, &windows, t), Step::Wait);
        assert_eq!(
            settle.step("c", &units, &windows, t + SETTLE / 2),
            Step::Wait
        );
        assert!(shown(settle.step("c", &units, &windows, t + SETTLE)));
    }

    #[test]
    fn a_window_that_never_goes_fullscreen_is_shown_after_a_while() {
        let (units, windows) = (running(), FakeWindows::default());
        let mut settle = Settle::default();
        let t = Instant::now();
        windows.open("c", "apps", false);
        *windows.lit.lock().unwrap() = true;
        assert_eq!(settle.step("c", &units, &windows, t), Step::Wait);
        assert!(shown(settle.step("c", &units, &windows, t + PATIENCE)));
    }

    #[test]
    fn done_when_the_app_is_on_screen() {
        let (units, windows) = (running(), FakeWindows::default());
        *windows.shown.lock().unwrap() = Some("app-c".into());
        assert_eq!(
            Settle::default().step("c", &units, &windows, Instant::now()),
            Step::Done
        );
    }

    #[test]
    fn done_when_the_unit_stopped() {
        let windows = FakeWindows::default();
        let now = Instant::now();
        for units in [FakeUnits::default(), FakeUnits::with(&[("c", "failed")])] {
            assert_eq!(
                Settle::default().step("c", &units, &windows, now),
                Step::Done
            );
        }
    }
}
