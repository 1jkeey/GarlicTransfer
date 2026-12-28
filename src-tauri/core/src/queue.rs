//! Minutes left in the GarlicSaves queue, from how fast the position moves.
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Estimate {
    first: Option<(u64, Instant)>,
    moves: u32,
    last: u64,
}

impl Estimate {
    pub fn update(&mut self, position: u64) -> Option<u64> {
        self.update_at(position, Instant::now())
    }

    fn update_at(&mut self, position: u64, now: Instant) -> Option<u64> {
        let (start, since) = match self.first {
            Some(first) if position <= first.0 => {
                self.moves += u32::from(position != self.last);
                first
            }
            _ => {
                self.moves = 0;
                *self.first.insert((position, now))
            }
        };
        self.last = position;
        let elapsed = now - since;
        if self.moves < 2 || start == position || elapsed < Duration::from_secs(60) {
            return None;
        }
        let per_minute = (start - position) as f64 / (elapsed.as_secs_f64() / 60.0);
        Some((position as f64 / per_minute).round().max(1.0) as u64)
    }
}

pub fn line(position: u64, total: &str, minutes: Option<u64>) -> String {
    let base = format!("[oracle] Queue position {position} of {total}");
    minutes.map_or(base.clone(), |minutes| format!("{base}, about {minutes} min left"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_enough_moves() {
        let start = Instant::now();
        let mut estimate = Estimate::default();
        let at = |seconds| start + Duration::from_secs(seconds);
        assert_eq!(estimate.update_at(100, at(0)), None);
        assert_eq!(estimate.update_at(90, at(60)), None);
        assert_eq!(estimate.update_at(80, at(120)), Some(8));
        assert_eq!(estimate.update_at(120, at(130)), None);
        assert_eq!(line(3, "10", Some(2)), "[oracle] Queue position 3 of 10, about 2 min left");
    }
}
