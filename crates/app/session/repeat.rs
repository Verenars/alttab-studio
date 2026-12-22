//! macOS reports a registered shortcut once, however long the key stays down.
//! Repeat it at the rate chosen in System Settings until the key goes up.
use std::time::{Duration, Instant};

pub(crate) struct Repeat {
    pub(crate) direction: isize,
    next: Option<Instant>,
    interval: Duration,
}

impl Repeat {
    /// Both times are in seconds. Two seconds is the slowest choice. Anything
    /// far beyond means that the user turned key repeat off.
    pub(crate) fn new(direction: isize, now: Instant, delay: f64, interval: f64) -> Option<Self> {
        const OFF: f64 = 60.0;
        if delay >= OFF || interval >= OFF {
            return None;
        }
        Some(Self {
            direction,
            next: now.checked_add(Duration::try_from_secs_f64(delay).ok()?),
            interval: Duration::try_from_secs_f64(interval).ok()?,
        })
    }

    /// Whether to move once now. Time lost to a busy main thread is skipped,
    /// so the selection never jumps several cards at once.
    pub(crate) fn due(&mut self, now: Instant) -> bool {
        let Some(next) = self.next.filter(|next| *next <= now) else {
            return false;
        };
        self.next = next
            .checked_add(self.interval)
            .map(|following| following.max(now));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn first_step_waits_for_the_delay_then_keeps_the_average_rate() -> Result<(), &'static str> {
        let start = Instant::now();
        let mut repeat = Repeat::new(1, start, 0.25, 0.033).ok_or("repeat")?;
        // The panel's timer ticks every 16 ms, not exactly on the deadline.
        let steps = (0..1_000)
            .step_by(16)
            .filter(|&t| repeat.due(start + ms(t)))
            .collect::<Vec<_>>();
        assert_eq!(steps[0], 256);
        assert_eq!(steps.len(), 23);
        Ok(())
    }

    #[test]
    fn a_stall_never_causes_a_burst_and_disabled_repeat_never_moves() -> Result<(), &'static str> {
        let start = Instant::now();
        let mut repeat = Repeat::new(-1, start, 0.25, 0.03).ok_or("repeat")?;
        let late = start + ms(2_000);
        assert!(repeat.due(late));
        assert!(repeat.due(late));
        assert!(!repeat.due(late));
        assert!(Repeat::new(1, start, f64::INFINITY, 0.03).is_none());
        assert!(Repeat::new(1, start, 0.25, f64::NAN).is_none());
        // This is how macOS stores that the user turned it off.
        let off = 300_000. / 60.;
        assert!(Repeat::new(1, start, 0.25, off).is_none());
        assert!(Repeat::new(1, start, off, 0.03).is_none());
        Ok(())
    }
}
