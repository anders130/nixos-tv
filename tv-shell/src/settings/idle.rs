//! Standby when idle and the screensaver: runtime choices over
//! `tv.power.idleStandby` and `tv.screensaver.{enable,delay}`, applied by
//! restarting `tv-idle` (swayidle with the timeouts of the moment).

use serde_json::{Value, json};

use super::{Action, Page, Row, Section, Settings, Status, choices};
use crate::prefs::{Defaults, effective};

/// Minutes; 0 is never.
pub const STANDBY: [u32; 5] = [0, 15, 30, 60, 120];
/// Seconds.
pub const DELAYS: [u64; 6] = [60, 120, 300, 600, 900, 1800];

pub fn minutes(m: u32) -> String {
    match m {
        0 => "Never".into(),
        m if m.is_multiple_of(60) => format!("{} h", m / 60),
        m => format!("{m} min"),
    }
}

pub fn seconds(s: u64) -> String {
    if s.is_multiple_of(60) {
        format!("{} min", s / 60)
    } else {
        format!("{s} s")
    }
}

pub fn standby(settings: &Settings, defaults: &Defaults) -> Page {
    let now = effective(defaults, &settings.prefs());
    let (when, why) = match now.idle_standby {
        0 => ("Never".to_owned(), "Only with the power key"),
        m => (
            format!("After {}", minutes(m)),
            "A playing video keeps it on",
        ),
    };
    Page {
        section: Section::Standby,
        status: Status::new("STANDBY", when, why),
        rows: vec![Row::stepper(
            "standby",
            "Standby when idle",
            minutes(now.idle_standby),
            choices(
                "set",
                &STANDBY,
                now.idle_standby,
                defaults.idle_standby,
                minutes,
            ),
        )],
        hint: "Left/Right changes the time in place · Back returns to the tiles".into(),
        prompt: None,
        notice: None,
    }
}

pub fn screensaver(settings: &Settings, defaults: &Defaults) -> Page {
    let now = effective(defaults, &settings.prefs());
    let mut rows = vec![Row::toggle(
        "enable",
        "Screensaver",
        now.screensaver,
        Action::new("enable", "Toggle", json!(!now.screensaver)),
    )];
    let standby = u64::from(now.idle_standby) * 60;
    let fits = |d: &u64| standby == 0 || *d < standby;
    let delays: Vec<u64> = DELAYS.iter().copied().filter(fits).collect();
    rows.push(Row::stepper(
        "delay",
        "Start after",
        seconds(now.screensaver_delay),
        choices(
            "delay",
            &delays,
            now.screensaver_delay,
            defaults.screensaver_delay,
            seconds,
        ),
    ));
    let late = now.screensaver && !now.screensaver_first();
    if late {
        rows.push(Row::info(
            "late",
            format!("Standby comes first ({})", minutes(now.idle_standby)),
            "",
        ));
    }
    rows.push(
        Row::button(
            "preview",
            "Show it now",
            "",
            Action::new("preview", "Show", Value::Null),
        )
        .trail("play"),
    );
    let status = if !now.screensaver {
        Status::new("PREVIEW", "Off", "The screensaver is off").summary("Off")
    } else if late {
        Status::new("PREVIEW", "On", "Standby comes first").summary("Standby comes first")
    } else {
        let after = format!("After {}", seconds(now.screensaver_delay));
        Status::new("PREVIEW", "On", after.clone()).summary(after)
    };
    let mut hint = "Left/Right changes the time in place".to_owned();
    if standby > 0 {
        hint.push_str(&format!(
            " · only times shorter than standby ({}) are offered",
            minutes(now.idle_standby)
        ));
    }
    Page {
        section: Section::Screensaver,
        status,
        rows,
        hint,
        prompt: None,
        notice: None,
    }
}

pub fn apply(
    settings: &Settings,
    defaults: &Defaults,
    section: Section,
    action: &str,
    value: &Value,
) -> Result<Option<String>, String> {
    match (section, action) {
        (Section::Standby, "set") => {
            let m = value
                .as_u64()
                .and_then(|m| u32::try_from(m).ok())
                .ok_or("no minutes")?;
            settings.update(|p| p.idle_standby = (m != defaults.idle_standby).then_some(m))?;
            Ok(Some(match m {
                0 => "No standby when idle".into(),
                m => format!("Standby after {}", minutes(m)),
            }))
        }
        (Section::Screensaver, "enable") => {
            let on = value.as_bool().ok_or("no value")?;
            settings.update(|p| p.screensaver = (on != defaults.screensaver).then_some(on))?;
            Ok(None)
        }
        (Section::Screensaver, "delay") => {
            let s = value.as_u64().filter(|s| *s > 0).ok_or("no delay")?;
            settings.update(|p| {
                p.screensaver_delay = (s != defaults.screensaver_delay).then_some(s);
            })?;
            Ok(None)
        }
        (Section::Screensaver, "preview") => {
            settings.inner.hub.set_screensaver(true);
            Ok(None)
        }
        _ => Err(format!("unknown action {action}")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::fixture;
    use super::*;

    #[test]
    fn standby_choices_are_saved_unless_they_are_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, fake) = fixture(dir.path());
        let page = settings.page(Section::Standby, None);
        assert_eq!(page.rows[0].value, "Never");
        let labels: Vec<_> = page.rows[0]
            .actions
            .iter()
            .map(|a| a.label.as_str())
            .collect();
        assert_eq!(
            labels,
            ["Never (default)", "15 min", "30 min", "1 h", "2 h"]
        );
        let page = settings.apply(Section::Standby, "set", &json!(30), None);
        assert_eq!(page.rows[0].value, "30 min");
        assert_eq!(settings.prefs().idle_standby, Some(30));
        assert!(fake.ran("systemctl --user restart --no-block tv-idle.service"));
        settings.apply(Section::Standby, "set", &json!(0), None);
        assert_eq!(settings.prefs().idle_standby, None, "back to the default");
    }

    #[test]
    fn the_screensaver_delays_stay_below_standby() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, _) = fixture(dir.path());
        settings.apply(Section::Standby, "set", &json!(15), None);
        let page = settings.page(Section::Screensaver, None);
        let delays: Vec<_> = page.rows[1]
            .actions
            .iter()
            .map(|a| a.value.clone())
            .collect();
        assert_eq!(delays, [json!(60), json!(120), json!(300), json!(600)]);
        settings.apply(Section::Screensaver, "enable", &json!(false), None);
        let page = settings.page(Section::Screensaver, None);
        assert_eq!(page.rows[0].value, "Off");
        assert_eq!(page.rows[0].actions[0].value, json!(true));
        settings.apply(Section::Screensaver, "delay", &json!(1800), None);
        settings.apply(Section::Screensaver, "enable", &json!(true), None);
        let page = settings.page(Section::Screensaver, None);
        assert!(page.rows.iter().any(|r| r.id == "late"), "{page:?}");
    }

    #[test]
    fn preview_shows_the_screensaver() {
        let dir = tempfile::tempdir().unwrap();
        let (settings, _) = fixture(dir.path());
        settings.apply(Section::Screensaver, "preview", &Value::Null, None);
        assert!(settings.inner.hub.screensaver());
    }
}
