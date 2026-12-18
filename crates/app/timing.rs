//! --trace records phase durations locally. Delay all formatting and I/O until
//! after ordering the window so the logger cannot stall the measured work.
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Opening {
    last: Option<Instant>,
    phases: Vec<(&'static str, Duration)>,
}

impl Opening {
    pub(crate) fn start(enabled: bool, began: Instant) -> Self {
        Self {
            last: enabled.then_some(began),
            phases: Vec::new(),
        }
    }

    pub(crate) fn mark(&mut self, name: &'static str) {
        if let Some(last) = &mut self.last {
            let now = Instant::now();
            self.phases.push((name, now.duration_since(*last)));
            *last = now;
        }
    }

    pub(crate) fn report(&mut self) {
        self.last = None;
        let mut line = String::from("phases_us");
        for (name, duration) in self.phases.drain(..) {
            use std::fmt::Write;
            let _ = write!(line, " {name}={}", duration.as_micros());
        }
        eprintln!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_operation_records_no_phase_data_or_allocations() {
        let mut timing = Opening::start(false, Instant::now());
        timing.mark("focus");
        timing.mark("reveal");
        assert_eq!(timing.phases.capacity(), 0);
    }

    #[test]
    fn trace_uses_disjoint_intervals_and_stops_after_first_render() -> Result<(), &'static str> {
        let began = Instant::now();
        let mut timing = Opening::start(true, began);
        timing.mark("focus");
        timing.mark("wait");
        let total: Duration = timing.phases.iter().map(|(_, t)| *t).sum();
        assert_eq!(
            total,
            timing
                .last
                .ok_or("missing measurement")?
                .duration_since(began)
        );
        timing.report();
        timing.mark("search");
        assert!(timing.phases.is_empty());
        Ok(())
    }
}
