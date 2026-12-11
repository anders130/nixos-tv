//! A small xorshift generator: random mode needs no cryptographic quality.

use std::time::{SystemTime, UNIX_EPOCH};

pub struct Rng(u64);

impl Rng {
    pub fn seeded(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn from_time() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        Self::seeded(u64::try_from(nanos % u128::from(u64::MAX)).unwrap_or(1))
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// An index below `len` (> 0).
    pub fn below(&mut self, len: usize) -> usize {
        usize::try_from(self.next_u64() % len as u64).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_in_range_and_varies() {
        let mut rng = Rng::seeded(42);
        let picks: Vec<usize> = (0..50).map(|_| rng.below(4)).collect();
        assert!(picks.iter().all(|&i| i < 4));
        assert!((0..4).all(|i| picks.contains(&i)));
    }
}
