//! Which picture comes next: random (never the same twice in a row),
//! sequential (album order, wrapping) or daily (one per calendar day).

use chrono::{Datelike, NaiveDate};
use serde::Deserialize;

use super::Picture;
use super::rng::Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Random,
    Sequential,
    Daily,
}

pub struct Selector {
    pub mode: Mode,
    /// The key of the picture picked last (or shown).
    pub current: Option<String>,
    rng: Rng,
}

impl Selector {
    pub fn new(mode: Mode, rng: Rng) -> Self {
        Self {
            mode,
            current: None,
            rng,
        }
    }

    pub fn pick<'a>(&mut self, pictures: &'a [Picture], today: NaiveDate) -> Option<&'a Picture> {
        if pictures.is_empty() {
            return None;
        }
        let index = match self.mode {
            Mode::Sequential => self
                .position(pictures)
                .map_or(0, |i| (i + 1) % pictures.len()),
            Mode::Daily => {
                usize::try_from(today.num_days_from_ce().unsigned_abs()).unwrap_or(0)
                    % pictures.len()
            }
            Mode::Random => {
                let others: Vec<usize> = (0..pictures.len())
                    .filter(|&i| Some(&pictures[i].key) != self.current.as_ref())
                    .collect();
                if others.is_empty() {
                    0
                } else {
                    others[self.rng.below(others.len())]
                }
            }
        };
        let picture = &pictures[index];
        self.current = Some(picture.key.clone());
        Some(picture)
    }

    fn position(&self, pictures: &[Picture]) -> Option<usize> {
        let current = self.current.as_ref()?;
        pictures.iter().position(|p| &p.key == current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pictures(keys: &[&str]) -> Vec<Picture> {
        keys.iter()
            .map(|key| Picture {
                key: (*key).into(),
                ..Picture::default()
            })
            .collect()
    }

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    fn keys(selector: &mut Selector, pictures: &[Picture], n: usize) -> Vec<String> {
        (0..n)
            .map(|_| selector.pick(pictures, day(8)).unwrap().key.clone())
            .collect()
    }

    #[test]
    fn sequential_wraps_and_resumes_after_the_current() {
        let all = pictures(&["a", "b", "c"]);
        let mut selector = Selector::new(Mode::Sequential, Rng::seeded(1));
        assert_eq!(keys(&mut selector, &all, 4), ["a", "b", "c", "a"]);
        selector.current = Some("b".into());
        assert_eq!(keys(&mut selector, &all, 1), ["c"]);
        selector.current = Some("gone".into());
        assert_eq!(keys(&mut selector, &all, 1), ["a"]);
    }

    #[test]
    fn random_never_repeats_in_a_row() {
        let all = pictures(&["a", "b"]);
        let mut selector = Selector::new(Mode::Random, Rng::seeded(7));
        let picked = keys(&mut selector, &all, 20);
        assert!(picked.windows(2).all(|w| w[0] != w[1]), "{picked:?}");
        let one = pictures(&["only"]);
        assert_eq!(keys(&mut selector, &one, 2), ["only", "only"]);
    }

    #[test]
    fn daily_is_stable_within_a_day_and_moves_on() {
        let all = pictures(&["a", "b", "c"]);
        let mut selector = Selector::new(Mode::Daily, Rng::seeded(1));
        let today = selector.pick(&all, day(8)).unwrap().key.clone();
        assert_eq!(selector.pick(&all, day(8)).unwrap().key, today);
        assert_ne!(selector.pick(&all, day(9)).unwrap().key, today);
    }

    #[test]
    fn nothing_to_pick() {
        let mut selector = Selector::new(Mode::Random, Rng::seeded(1));
        assert!(selector.pick(&[], day(8)).is_none());
    }
}
