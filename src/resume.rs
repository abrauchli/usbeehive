//! Suspend and resume detection from two kernel clocks (LIVE-02, SC4).
//!
//! `CLOCK_BOOTTIME` counts the time the machine spent suspended and
//! `CLOCK_MONOTONIC` does not, so between two samples the amount by which
//! BOOTTIME advanced beyond MONOTONIC is the time the machine slept.
//! [`ResumeDetector`] turns that gap into a "resumed" flag that stays up for
//! [`RESUME_SETTLE`] of monotonic time, because devices keep re-enumerating
//! for a while after wake. While it is up, fault tracking rebases instead of
//! counting, so a wake never reads as a fault.
//!
//! `std::time::Instant` is not used: Rust leaves its behavior across suspend
//! unspecified. There is no logind dependency.
//!
//! # Limitations
//!
//! The clocks are sampled only when a refresh runs; the daemon adds no
//! polling timer (inferred decision). After a sleep with no refresh between
//! it and the next genuine hot-plug event, that next refresh reads as resume
//! once: its events carry `reason` `resume` and it counts no fault. A timer
//! sample or logind `PrepareForSleep` would fix this and is deferred until
//! hardware UAT shows the need.

use std::time::Duration;

/// BOOTTIME advancing more than this beyond MONOTONIC between two samples
/// means the machine was suspended. A threshold UAT may retune.
pub const SUSPEND_GAP: Duration = Duration::from_secs(3);

/// How long after a detected suspend (in monotonic time) refreshes still
/// count as resume, since devices keep re-enumerating after wake. A
/// threshold UAT may retune.
pub const RESUME_SETTLE: Duration = Duration::from_secs(10);

/// Recognizes a suspend from the BOOTTIME / MONOTONIC gap between samples.
///
/// Feed it one [`sample`] per refresh with [`ResumeDetector::observe`].
///
/// # Limitations
///
/// Samples are taken only at refreshes (no polling timer), so the first
/// refresh after a sleep reads as resume even when a genuine event triggered
/// it. See the [module docs](self).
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

    /// Record one `(CLOCK_BOOTTIME, CLOCK_MONOTONIC)` sample and return
    /// `true` while inside the resume window: a suspend was seen between
    /// this sample and the previous one, or within the [`RESUME_SETTLE`]
    /// before it. The first sample returns `false`. Clocks that go backwards
    /// never panic and never read as a suspend.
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

/// Read `(CLOCK_BOOTTIME, CLOCK_MONOTONIC)` now.
///
/// `None` when either read fails or returns an out-of-range value. Callers
/// skip [`ResumeDetector::observe`] then, so the next good sample compares
/// with the last good one: a failed read never fakes a gap (a zero
/// BOOTTIME followed by a real one would read as a suspend as long as the
/// uptime).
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
