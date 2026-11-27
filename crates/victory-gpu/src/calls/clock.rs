//! The notes' clock: the processor's time-stamp counter, a few cycles to
//! read, turned into microseconds only when a report is written, by the
//! rate measured between the clock's start and that moment.

use std::sync::OnceLock;
use std::time::Instant;

/// The clock's start: the moment and the ticks then.
static START: OnceLock<(Instant, u64)> = OnceLock::new();

/// The ticks now.
pub fn ticks() -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: `rdtsc` has no preconditions on x86-64.
        unsafe { std::arch::x86_64::_rdtsc() }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        start().0.elapsed().as_nanos() as u64
    }
}

/// Starts the clock (the first call; later ones do nothing).
pub fn start() -> (Instant, u64) {
    *START.get_or_init(|| (Instant::now(), ticks()))
}

/// Microseconds from the clock's start to `at` (ticks), by the rate of
/// the ticks from the start until now; 0 for ticks before the start.
pub fn us_of(at: u64) -> u64 {
    let (began, first) = start();
    let (seconds, ticks) = (began.elapsed().as_secs_f64(), ticks().saturating_sub(first));
    if ticks == 0 || seconds <= 0.0 {
        return 0;
    }
    let per_us = ticks as f64 / (seconds * 1e6);
    (at.saturating_sub(first) as f64 / per_us) as u64
}

/// Microseconds from the clock's start until now.
pub fn now_us() -> u64 {
    us_of(ticks())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_turn_into_the_time_between_them() {
        start();
        let a = ticks();
        std::thread::sleep(std::time::Duration::from_millis(30));
        let b = ticks();
        let between = us_of(b) - us_of(a);
        assert!((25_000..200_000).contains(&between), "{between} us");
        assert!(now_us() >= us_of(b));
    }
}
