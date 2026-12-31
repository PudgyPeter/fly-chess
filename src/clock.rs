//! Chess clocks. Time starts running after White's first move.
use shakmaty::Color;
use std::time::{Duration, Instant};

/// (name, starting seconds, seconds added per move)
pub const CONTROLS: [(&str, u64, u64); 6] =
    [("No clock", 0, 0), ("1 min", 60, 0), ("3 | 2", 180, 2), ("5 min", 300, 0), ("10 min", 600, 0), ("15 | 10", 900, 10)];

pub struct Clock {
    pub control: usize,
    left: [Duration; 2],
    last: Instant,
    pub flagged: Option<Color>,
}

fn side(c: Color) -> usize {
    if c == Color::White { 0 } else { 1 }
}

impl Clock {
    pub fn new(control: usize) -> Clock {
        Clock { control, left: [Duration::from_secs(CONTROLS[control].1); 2], last: Instant::now(), flagged: None }
    }

    pub fn enabled(&self) -> bool {
        CONTROLS[self.control].1 > 0
    }

    pub fn left(&self, c: Color) -> Duration {
        self.left[side(c)]
    }

    /// Charge the time since the last call to `to_move`, if the clock is running.
    pub fn tick(&mut self, to_move: Color, running: bool) {
        let now = Instant::now();
        if self.enabled() && running && self.flagged.is_none() {
            let i = side(to_move);
            self.left[i] = self.left[i].saturating_sub(now - self.last);
            if self.left[i].is_zero() {
                self.flagged = Some(to_move);
            }
        }
        self.last = now;
    }

    pub fn add_increment(&mut self, mover: Color) {
        if self.enabled() {
            self.left[side(mover)] += Duration::from_secs(CONTROLS[self.control].2);
        }
    }

    pub fn show(&self, c: Color) -> String {
        let t = self.left(c);
        let s = t.as_secs();
        if s < 20 {
            format!("{}:{:02}.{}", s / 60, s % 60, t.subsec_millis() / 100)
        } else {
            format!("{}:{:02}", s / 60, s % 60)
        }
    }
}
