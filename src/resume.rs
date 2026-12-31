//! Suspend detection: `CLOCK_BOOTTIME` counts suspend time, `CLOCK_MONOTONIC` does not; fault
//! tracking rebases while resumed so a wake is no fault.
//! Not `Instant`: its suspend behavior is unspecified. Sampled only at refreshes, so the first one
//! after a sleep reads as resume even if a real hot-plug triggered it.

use std::time::Duration;

/// BOOTTIME advancing this much more than MONOTONIC means a suspend.
pub const SUSPEND_GAP: Duration = Duration::from_secs(3);

/// Monotonic time after a suspend during which devices still re-enumerate.
pub const RESUME_SETTLE: Duration = Duration::from_secs(10);

/// Detects a suspend from one [`sample`] per refresh.
#[derive(Debug, Clone, Default)]
pub struct ResumeDetector {
    /// The previous `(boot, mono)` sample.
    last: Option<(Duration, Duration)>,
    /// Monotonic time up to which observations count as resumed.
    until_mono: Option<Duration>,
}

impl ResumeDetector {
    /// A detector with no sample yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// `true` inside the resume window; the first sample is `false`, and clocks going backwards
    /// never read as a suspend.
    pub fn observe(&mut self, boot: Duration, mono: Duration) -> bool {
        if let Some((last_boot, last_mono)) = self.last {
            let gap = boot
                .saturating_sub(last_boot)
                .saturating_sub(mono.saturating_sub(last_mono));
            if gap > SUSPEND_GAP {
                self.until_mono = Some(mono.saturating_add(RESUME_SETTLE));
            }
        }
        self.last = Some((boot, mono));
        self.until_mono.is_some_and(|until| mono <= until)
    }
}

/// `None` on a failed read; skip `observe` then, or a zero BOOTTIME would later read as a suspend
/// of the whole uptime.
#[allow(unsafe_code)]
pub fn sample() -> Option<(Duration, Duration)> {
    fn read(clock: libc::clockid_t) -> Option<Duration> {
        // SAFETY: `timespec` is plain old data, so all-zero bytes are a
        // valid value; built this way because some libc targets add
        // private padding fields a struct literal cannot name.
        let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
        // SAFETY: `ts` is a valid, writable local `timespec` and `clock` is
        // one of the two clock ids below, both known to the kernel.
        let r = unsafe { libc::clock_gettime(clock, &mut ts) };
        if r != 0 || ts.tv_sec < 0 || !(0..1_000_000_000).contains(&ts.tv_nsec) {
            return None;
        }
        Some(Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32))
    }
    Some((read(libc::CLOCK_BOOTTIME)?, read(libc::CLOCK_MONOTONIC)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(secs: f64) -> Duration {
        Duration::from_secs_f64(secs)
    }

    #[test]
    fn the_first_observe_is_not_resumed() {
        let mut d = ResumeDetector::new();
        assert!(!d.observe(s(100.0), s(100.0)));
    }

    #[test]
    fn steady_samples_are_not_resumed() {
        let mut d = ResumeDetector::new();
        for i in 0..10 {
            let t = 100.0 + 1.5 * f64::from(i);
            assert!(!d.observe(s(t), s(t - 0.5)), "sample {i}");
        }
    }

    #[test]
    fn a_suspend_reads_as_resumed_for_the_settle_window() {
        let mut d = ResumeDetector::new();
        assert!(!d.observe(s(100.0), s(100.0)));
        // Slept 60 s: BOOTTIME +62 s, MONOTONIC +2 s.
        assert!(d.observe(s(162.0), s(102.0)));
        assert!(d.observe(s(167.0), s(107.0)));
        assert!(!d.observe(s(174.0), s(114.0)));
    }

    #[test]
    fn a_second_suspend_after_the_window_re_arms() {
        let mut d = ResumeDetector::new();
        d.observe(s(100.0), s(100.0));
        assert!(d.observe(s(162.0), s(102.0)));
        assert!(!d.observe(s(180.0), s(120.0)));
        assert!(d.observe(s(300.0), s(122.0)));
        assert!(!d.observe(s(320.0), s(142.0)));
    }

    #[test]
    fn clocks_going_backwards_never_read_as_resumed() {
        let mut d = ResumeDetector::new();
        d.observe(s(100.0), s(100.0));
        assert!(!d.observe(s(50.0), s(100.0)));
        assert!(!d.observe(s(50.0), s(10.0)));
        assert!(!d.observe(Duration::ZERO, Duration::ZERO));
        assert!(!d.observe(Duration::MAX, Duration::MAX));
    }

    #[test]
    fn sample_reads_both_clocks() {
        let (boot, mono) = sample().expect("both clocks readable");
        assert!(boot > Duration::ZERO);
        assert!(mono > Duration::ZERO);
    }
}
