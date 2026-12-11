//! Keyboard layouts: rows of keys with widths in key units, and the D-pad
//! geometry over them. Every row is centred in the layout's width.
//!
//! A layout is data (a [`Spec`]): the letter rows come from the XKB layout
//! the system is configured with (`tv-keyboard-layout`, run by the NixOS
//! module), the symbol rows are shared. `us` is built in as the fallback.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    Letters,
    Symbols,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Char(char),
    Shift,
    Switch(Layer),
    Backspace,
    Space,
    Enter,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub action: Action,
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

const WIDE: f32 = 1.5;
const BACKSPACE_SYMBOLS: f32 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub name: String,
    /// Shown on the space bar.
    pub language: String,
    /// The label of the key that submits (Return) and closes.
    pub done: String,
    pub columns: f32,
    letters: Vec<Vec<Key>>,
    symbols: Vec<Vec<Key>>,
}

/// A layout as data: each row a string of the characters it types. The last
/// letter row gets Shift and Backspace, the last symbol row Backspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spec {
    pub name: String,
    pub language: String,
    pub done: String,
    pub letters: Vec<String>,
    pub symbols: Vec<String>,
}

/// The digit and symbol rows every layout shares; `$` stands for the
/// layout's currency.
pub const SYMBOLS: [&str; 3] = ["1234567890", "@#$%&-+()/", "=*\"':;!?"];

impl Spec {
    pub fn us() -> Spec {
        Spec {
            name: "us".into(),
            language: "English".into(),
            done: "Done".into(),
            letters: ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
                .map(String::from)
                .into(),
            symbols: SYMBOLS.map(String::from).into(),
        }
    }
}

fn key(action: Action, width: f32) -> Key {
    Key { action, width }
}

fn chars(row: &str) -> Vec<Key> {
    row.chars().map(|c| key(Action::Char(c), 1.0)).collect()
}

fn bottom(switch: Layer, space: f32) -> Vec<Key> {
    vec![
        key(Action::Switch(switch), WIDE),
        key(Action::Char(','), 1.0),
        key(Action::Space, space),
        key(Action::Char('.'), 1.0),
        key(Action::Enter, WIDE),
    ]
}

fn width(row: &[Key]) -> f32 {
    row.iter().map(|k| k.width).sum()
}

/// The fewest columns that still leave the space bar wide.
const MIN_COLUMNS: f32 = 10.0;

impl Layout {
    pub fn us() -> Layout {
        Layout::build(&Spec::us()).expect("the us layout")
    }

    pub fn build(spec: &Spec) -> Result<Layout, String> {
        let name = &spec.name;
        if spec.letters.is_empty() || spec.letters.iter().any(String::is_empty) {
            return Err(format!("layout {name:?}: an empty letter row"));
        }
        if spec.symbols.is_empty() || spec.symbols.iter().any(String::is_empty) {
            return Err(format!("layout {name:?}: an empty symbol row"));
        }
        let mut letters: Vec<Vec<Key>> = spec.letters.iter().map(|r| chars(r)).collect();
        let last = letters.last_mut().expect("a letter row");
        last.insert(0, key(Action::Shift, WIDE));
        last.push(key(Action::Backspace, WIDE));
        let mut symbols: Vec<Vec<Key>> = spec.symbols.iter().map(|r| chars(r)).collect();
        symbols
            .last_mut()
            .expect("a symbol row")
            .push(key(Action::Backspace, BACKSPACE_SYMBOLS));
        let columns = letters
            .iter()
            .chain(symbols.iter())
            .map(|r| width(r))
            .fold(MIN_COLUMNS, f32::max);
        let fixed = width(&bottom(Layer::Letters, 0.0));
        letters.push(bottom(Layer::Symbols, columns - fixed));
        symbols.push(bottom(Layer::Letters, columns - fixed));
        Ok(Layout {
            name: spec.name.clone(),
            language: spec.language.clone(),
            done: spec.done.clone(),
            columns,
            letters,
            symbols,
        })
    }

    pub fn rows(&self, layer: Layer) -> &[Vec<Key>] {
        match layer {
            Layer::Letters => &self.letters,
            Layer::Symbols => &self.symbols,
        }
    }

    pub fn key(&self, layer: Layer, (row, col): (usize, usize)) -> Option<&Key> {
        self.rows(layer).get(row)?.get(col)
    }

    pub fn offset(&self, layer: Layer, row: usize) -> f32 {
        (self.columns - width(&self.rows(layer)[row])) / 2.0
    }

    /// The horizontal centre of a key, in units from the left edge.
    pub fn center(&self, layer: Layer, (row, col): (usize, usize)) -> f32 {
        let keys = &self.rows(layer)[row];
        self.offset(layer, row) + width(&keys[..col]) + keys[col].width / 2.0
    }

    /// The key under `x` in `row`, else the one whose centre is nearest (the
    /// leftmost one on a tie).
    pub fn nearest(&self, layer: Layer, row: usize, x: f32) -> usize {
        let keys = &self.rows(layer)[row];
        let mut left = self.offset(layer, row);
        for (i, key) in keys.iter().enumerate() {
            if (left..left + key.width).contains(&x) {
                return i;
            }
            left += key.width;
        }
        (0..keys.len())
            .min_by(|&a, &b| {
                let da = (self.center(layer, (row, a)) - x).abs();
                let db = (self.center(layer, (row, b)) - x).abs();
                da.total_cmp(&db)
            })
            .unwrap_or(0)
    }

    /// Where a D-pad press goes from `at`. Vertical moves aim at `x` (the
    /// column the user started from), so passing a wide key and coming back
    /// returns to the same key. Edges stop the highlight.
    pub fn step(
        &self,
        layer: Layer,
        (row, col): (usize, usize),
        direction: Direction,
        x: f32,
    ) -> (usize, usize) {
        let rows = self.rows(layer);
        match direction {
            Direction::Left => (row, col.saturating_sub(1)),
            Direction::Right => (row, (col + 1).min(rows[row].len() - 1)),
            Direction::Up if row > 0 => (row - 1, self.nearest(layer, row - 1, x)),
            Direction::Down if row + 1 < rows.len() => (row + 1, self.nearest(layer, row + 1, x)),
            Direction::Up | Direction::Down => (row, col),
        }
    }

    /// Where a character is typed from: its layer and position.
    pub fn find(&self, wanted: Action) -> Option<(Layer, (usize, usize))> {
        [Layer::Letters, Layer::Symbols]
            .into_iter()
            .find_map(|layer| {
                self.rows(layer).iter().enumerate().find_map(|(r, keys)| {
                    keys.iter()
                        .position(|k| k.action == wanted)
                        .map(|c| (layer, (r, c)))
                })
            })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn us() -> Layout {
        Layout::us()
    }

    /// What `tv-keyboard-layout de` writes.
    pub(crate) fn de() -> Layout {
        Layout::build(&Spec {
            name: "de".into(),
            language: "Deutsch".into(),
            done: "Fertig".into(),
            letters: ["qwertzuiopü", "asdfghjklöä", "yxcvbnmß"]
                .map(String::from)
                .into(),
            symbols: ["1234567890", "@#€%&-+()/", "=*\"':;!?°"]
                .map(String::from)
                .into(),
        })
        .unwrap()
    }

    /// Czech: the letters of the digit row get a row of their own.
    fn cz() -> Layout {
        Layout::build(&Spec {
            name: "cz".into(),
            language: "Čeština".into(),
            done: "Hotovo".into(),
            letters: ["ěščřžýáíé", "qwertzuiopú", "asdfghjklů", "yxcvbnm"]
                .map(String::from)
                .into(),
            symbols: SYMBOLS.map(String::from).into(),
        })
        .unwrap()
    }

    #[test]
    fn every_layout_builds_with_equal_row_widths_at_most_columns() {
        for layout in [us(), de(), cz()] {
            let name = &layout.name;
            for layer in [Layer::Letters, Layer::Symbols] {
                for row in layout.rows(layer) {
                    assert!(width(row) <= layout.columns + f32::EPSILON, "{name}");
                }
                let last = layout.rows(layer).last().unwrap();
                assert!((width(last) - layout.columns).abs() < 1e-4, "{name}");
            }
        }
        assert_eq!(us().rows(Layer::Letters).len(), 4);
        assert_eq!(cz().rows(Layer::Letters).len(), 5);
    }

    #[test]
    fn empty_rows_are_refused() {
        let mut spec = Spec::us();
        spec.letters.push(String::new());
        assert!(
            Layout::build(&spec)
                .unwrap_err()
                .contains("empty letter row")
        );
        let mut spec = Spec::us();
        spec.symbols.clear();
        assert!(Layout::build(&spec).is_err());
    }

    #[test]
    fn shift_and_backspace_frame_the_last_letter_row() {
        let layout = cz();
        assert_eq!(layout.find(Action::Shift), Some((Layer::Letters, (3, 0))));
        assert_eq!(
            layout.find(Action::Backspace),
            Some((Layer::Letters, (3, 8)))
        );
        assert_eq!(
            layout.find(Action::Char('ř')),
            Some((Layer::Letters, (0, 3)))
        );
    }

    #[test]
    fn us_is_ten_columns_with_a_five_wide_space() {
        let layout = us();
        assert_eq!(layout.columns, 10.0);
        let space = layout.find(Action::Space).unwrap();
        assert_eq!(space, (Layer::Letters, (3, 2)));
        assert_eq!(layout.key(Layer::Letters, space.1).unwrap().width, 5.0);
    }

    #[test]
    fn german_has_umlauts_and_eszett() {
        let layout = de();
        for c in ['ü', 'ö', 'ä', 'ß', 'z', 'y'] {
            assert!(layout.find(Action::Char(c)).is_some(), "{c}");
        }
        assert_eq!(layout.columns, 11.0);
    }

    #[test]
    fn digits_live_on_the_symbols_layer() {
        let layout = us();
        assert_eq!(
            layout.find(Action::Char('4')),
            Some((Layer::Symbols, (0, 3)))
        );
    }

    #[test]
    fn horizontal_moves_stop_at_the_edges() {
        let layout = us();
        assert_eq!(
            layout.step(Layer::Letters, (0, 0), Direction::Left, 0.5),
            (0, 0)
        );
        assert_eq!(
            layout.step(Layer::Letters, (0, 9), Direction::Right, 9.5),
            (0, 9)
        );
        assert_eq!(
            layout.step(Layer::Letters, (0, 3), Direction::Right, 3.5),
            (0, 4)
        );
    }

    #[test]
    fn vertical_moves_pick_the_nearest_key() {
        let layout = us();
        // q (centre 0.5) down to a (offset 0.5, centre 1.0).
        assert_eq!(
            layout.step(Layer::Letters, (0, 0), Direction::Down, 0.5),
            (1, 0)
        );
        // p (9.5) down: l is at 9.0.
        assert_eq!(
            layout.step(Layer::Letters, (0, 9), Direction::Down, 9.5),
            (1, 8)
        );
        // v (centre 5.0) down is the space bar.
        assert_eq!(
            layout.step(Layer::Letters, (2, 4), Direction::Down, 5.0),
            (3, 2)
        );
        // From the space bar up, aiming at the original column.
        assert_eq!(
            layout.step(Layer::Letters, (3, 2), Direction::Up, 5.0),
            (2, 4)
        );
        assert_eq!(
            layout.step(Layer::Letters, (3, 2), Direction::Up, 7.0),
            (2, 6)
        );
        assert_eq!(
            layout.step(Layer::Letters, (0, 4), Direction::Up, 4.5),
            (0, 4)
        );
        assert_eq!(
            layout.step(Layer::Letters, (3, 0), Direction::Down, 0.75),
            (3, 0)
        );
        // n (6.5..7.5) sits over the space bar (2.5..7.5), not over '.'.
        assert_eq!(
            layout.step(Layer::Letters, (2, 6), Direction::Down, 7.0),
            (3, 2)
        );
    }
}
