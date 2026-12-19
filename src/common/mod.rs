//! Code every game shares: terminal, drawing, sound, high scores, and the
//! shell that runs a game (title screen, pause, game over, initials).
pub mod audio;
pub mod scores;
pub mod screen;
pub mod shell;
pub mod term;

pub use audio::Sfx;
pub use screen::*;
pub use shell::{Game, Info};
pub use term::Key;

/// Small fast random numbers (xorshift). Not for anything secret.
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng { Rng(seed | 1) }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// 0.0..1.0
    pub fn f(&mut self) -> f32 { (self.next() >> 40) as f32 / (1u64 << 24) as f32 }
    pub fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.f() }
    /// 0..n (n > 0)
    pub fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
}

/// A seed from the clock.
pub fn seed() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1)
}

/// x wrapped into 0..w.
pub fn wrap(x: f32, w: f32) -> f32 { x.rem_euclid(w) }

/// Shortest signed distance from b to a on a world that wraps at w.
pub fn delta(a: f32, b: f32, w: f32) -> f32 {
    let d = (a - b).rem_euclid(w);
    if d > w / 2.0 { d - w } else { d }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraparound_distance() {
        assert_eq!(delta(1.0, 99.0, 100.0), 2.0);
        assert_eq!(delta(99.0, 1.0, 100.0), -2.0);
        assert_eq!(wrap(-1.0, 100.0), 99.0);
    }
}
