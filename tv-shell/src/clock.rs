//! The clock line: `tv.launcher.clock` formats (strftime, as chrono reads
//! them) applied to the local time, sent at each minute (each second when a
//! format shows seconds) and right after a config change.

use std::time::Duration;

use chrono::format::{Item, StrftimeItems};
use chrono::{DateTime, Local, TimeZone, Timelike};
use serde_json::Value;

use crate::hub::Hub;
use crate::protocol::Clock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formats {
    pub time: String,
    pub date: String,
}

impl Formats {
    /// From the config's `clock` section; `None` when the clock is off or the
    /// section is missing.
    pub fn from_config(clock: &Value) -> Option<Self> {
        if clock.get("enable").and_then(Value::as_bool) != Some(true) {
            return None;
        }
        let text = |key: &str| {
            clock
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Some(Self {
            time: text("format"),
            date: text("dateFormat"),
        })
    }

    fn seconds(&self) -> bool {
        [&self.time, &self.date]
            .iter()
            .any(|f| f.contains("%S") || f.contains("%T") || f.contains("%s"))
    }

    pub fn render<Tz: TimeZone>(&self, now: &DateTime<Tz>) -> Clock
    where
        Tz::Offset: std::fmt::Display,
    {
        Clock {
            time: format(now, &self.time),
            date: format(now, &self.date),
        }
    }
}

/// `now` in `pattern`; an invalid pattern is shown as it is (and logged), never a panic.
pub fn format<Tz: TimeZone>(now: &DateTime<Tz>, pattern: &str) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let items: Vec<Item<'_>> = StrftimeItems::new(pattern).collect();
    if items.contains(&Item::Error) {
        eprintln!("clock: invalid format {pattern:?}");
        return pattern.to_owned();
    }
    now.format_with_items(items.into_iter()).to_string()
}

fn until_next_tick(formats: Option<&Formats>, now: &DateTime<Local>) -> Duration {
    let into_second = Duration::from_nanos(u64::from(now.nanosecond() % 1_000_000_000));
    let second = Duration::from_secs(1).saturating_sub(into_second);
    match formats {
        Some(formats) if formats.seconds() => second,
        _ => second + Duration::from_secs(u64::from(59 - now.second().min(59))),
    }
}

pub fn run(hub: &Hub) -> ! {
    let mut config = hub.config();
    loop {
        let formats = Formats::from_config(&config.clock);
        let now = Local::now();
        if let Some(formats) = &formats {
            hub.set_clock(formats.render(&now));
        }
        config = hub.wait_config(until_next_tick(formats.as_ref(), &now));
    }
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, NaiveDate};
    use serde_json::json;

    use super::*;

    fn tuesday() -> DateTime<FixedOffset> {
        let naive = NaiveDate::from_ymd_opt(2026, 12, 8)
            .unwrap()
            .and_hms_opt(9, 5, 7)
            .unwrap();
        FixedOffset::east_opt(3600)
            .unwrap()
            .from_local_datetime(&naive)
            .unwrap()
    }

    #[test]
    fn renders_the_nix_defaults() {
        let formats = Formats::from_config(
            &json!({"enable": true, "format": "%H:%M", "dateFormat": "%A, %-d %B"}),
        )
        .unwrap();
        assert_eq!(
            formats.render(&tuesday()),
            Clock {
                time: "09:05".into(),
                date: "Tuesday, 8 December".into()
            }
        );
    }

    #[test]
    fn renders_week_numbers_and_empty_dates() {
        assert_eq!(format(&tuesday(), "Week %V"), "Week 50");
        assert_eq!(format(&tuesday(), ""), "");
    }

    #[test]
    fn an_invalid_format_is_shown_not_a_panic() {
        assert_eq!(format(&tuesday(), "%Q oops"), "%Q oops");
    }

    #[test]
    fn off_or_missing_means_no_clock() {
        assert_eq!(
            Formats::from_config(&json!({"enable": false, "format": "%H"})),
            None
        );
        assert_eq!(Formats::from_config(&Value::Null), None);
    }

    #[test]
    fn ticks_per_minute_unless_seconds_are_shown() {
        let minutes = Formats {
            time: "%H:%M".into(),
            date: String::new(),
        };
        let seconds = Formats {
            time: "%H:%M:%S".into(),
            date: String::new(),
        };
        let now = Local::now();
        assert!(until_next_tick(Some(&minutes), &now) <= Duration::from_secs(60));
        assert!(until_next_tick(Some(&seconds), &now) <= Duration::from_secs(1));
        assert!(!minutes.seconds() && seconds.seconds());
    }
}
