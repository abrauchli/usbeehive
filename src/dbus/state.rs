//! Daemon state shared by the hot-plug loop and D-Bus dispatch: one snapshot, `Generation` and
//! `since_generation` for both interfaces.

use std::collections::BTreeMap;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use std::time::Instant;

use crate::battery::BatteryHold;
use crate::fault::FaultNote;
use crate::resume::ResumeDetector;
use crate::sysfs::manager::{DeviceManager, Snapshot, SnapshotDiff};
use crate::verdict::Family;

/// Mutable state shared between the hot-plug loop and D-Bus dispatch.
pub struct State {
    /// Underlying device manager that owns the live [`Snapshot`].
    pub manager: DeviceManager,
    /// Snapshot captured at the previous refresh — diff baseline.
    pub previous: Snapshot,
    /// Devices6 `Generation`: 0 before the first refresh, then +1 per diff with generation events;
    /// wraps to 1.
    pub generation: u32,
    /// `since_generation` per (entry id, family); verdicts of the first refresh carry 1.
    pub verdict_since: BTreeMap<(String, Family), u32>,
    /// `previous` as it was before the last refresh, for removed headlines and cleared verdicts.
    pub prior: Snapshot,
    /// `verdict_since` as it was before the last refresh.
    pub prior_since: BTreeMap<(String, Family), u32>,
    /// Hold in front of the `on_battery_with_charger` verdict.
    pub battery_hold: BatteryHold,
    /// Timer wake wanted while the on-battery hold runs.
    pub battery_wake: Option<Instant>,
    /// Last refresh fell in the resume window (`false` if the clocks are unreadable); tests may set
    /// it.
    pub resumed: bool,
    /// Suspend detection over the clock samples of successive refreshes.
    resume: ResumeDetector,
    /// Fault notes waiting for the next refresh ([`Self::set_fault_notes`]).
    fault_notes: Option<Receiver<FaultNote>>,
}

impl State {
    /// The first refresh reports every device as `added`; enables fault tracking, which the
    /// one-shot CLI never does.
    pub fn new(mut manager: DeviceManager) -> Self {
        manager.enable_fault_tracking();
        State {
            manager,
            previous: Snapshot::default(),
            generation: 0,
            verdict_since: BTreeMap::new(),
            prior: Snapshot::default(),
            prior_since: BTreeMap::new(),
            battery_hold: BatteryHold::default(),
            battery_wake: None,
            resumed: false,
            resume: ResumeDetector::new(),
            fault_notes: None,
        }
    }

    /// Receiver of watcher fault notes (replaces any earlier); every refresh drains it first, so a
    /// D-Bus `Refresh` cannot mistake a replugged dock for a re-enumeration.
    pub fn set_fault_notes(&mut self, notes: Receiver<FaultNote>) {
        self.fault_notes = Some(notes);
    }

    /// Queue fault uevent notes for the next refresh; watcher notes arrive via
    /// [`Self::set_fault_notes`].
    pub fn note_faults<N>(&mut self, notes: impl IntoIterator<Item = N>)
    where
        N: Into<crate::fault::FaultNote>,
    {
        for note in notes {
            self.manager.note_fault(note);
        }
    }

    /// Re-enumerate and return the diff, sampling `CLOCK_BOOTTIME` and `CLOCK_MONOTONIC` for resume
    /// detection; unreadable clocks count as not resumed.
    pub fn refresh(&mut self) -> SnapshotDiff {
        self.refresh_sampled(crate::resume::sample())
    }

    /// A failed clock sample skips the [`ResumeDetector`], which keeps its last good one.
    fn refresh_sampled(&mut self, clocks: Option<(Duration, Duration)>) -> SnapshotDiff {
        match clocks {
            Some(clocks) => self.refresh_at(clocks),
            None => self.refresh_resumed(false),
        }
    }

    /// [`Self::refresh`] at a given `(BOOTTIME, MONOTONIC)` sample, for tests; moves the old state
    /// to `prior` and `prior_since`.
    pub fn refresh_at(&mut self, clocks: (Duration, Duration)) -> SnapshotDiff {
        let resumed = self.resume.observe(clocks.0, clocks.1);
        self.refresh_resumed(resumed)
    }

    /// Every refresh goes through here.
    fn refresh_resumed(&mut self, resumed: bool) -> SnapshotDiff {
        for note in self.fault_notes.iter().flat_map(|rx| rx.try_iter()) {
            self.manager.note_fault(note);
        }
        self.resumed = resumed;
        self.battery_wake = self.manager.refresh_with_hold_and_resume(
            &mut self.battery_hold,
            Instant::now(),
            self.resumed,
        );
        let diff = self.manager.snapshot().diff(&self.previous);
        self.prior = std::mem::replace(&mut self.previous, self.manager.snapshot().clone());
        self.prior_since = self.verdict_since.clone();
        self.generation = next_generation(self.generation, &diff);
        advance_since(&mut self.verdict_since, &diff, self.generation);
        diff
    }
}

fn next_generation(current: u32, diff: &SnapshotDiff) -> u32 {
    match current {
        0 => 1,
        u32::MAX if diff.has_generation_events() => 1,
        n if diff.has_generation_events() => n + 1,
        n => n,
    }
}

fn advance_since(
    since: &mut BTreeMap<(String, Family), u32>,
    diff: &SnapshotDiff,
    generation: u32,
) {
    for c in diff.verdict_raised.iter().chain(&diff.verdict_updated) {
        since.insert((c.id.clone(), c.family), generation);
    }
    for c in &diff.verdict_cleared {
        since.remove(&(c.id.clone(), c.family));
    }
    if !diff.removed.is_empty() {
        since.retain(|(id, _), _| !diff.removed.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verdict::{Culprit, Severity, VerdictChange, VerdictKey};

    fn change(id: &str, family: Family, code: &'static str) -> VerdictChange {
        VerdictChange {
            id: id.into(),
            family,
            key: VerdictKey {
                code,
                severity: Severity::Info,
                culprit: Culprit::None,
            },
        }
    }

    #[test]
    fn since_follows_raised_updated_cleared_and_removed() {
        let mut since = BTreeMap::new();
        let first = SnapshotDiff {
            added: vec!["usb:1-1".into(), "usb:2-2".into()],
            verdict_raised: vec![
                change("usb:1-1", Family::DataRate, "at_capability"),
                change("usb:1-1", Family::HubPower, "within_budget"),
                change("usb:2-2", Family::DataRate, "at_capability"),
            ],
            ..Default::default()
        };
        advance_since(&mut since, &first, 1);
        assert_eq!(since.len(), 3);
        assert!(since.values().all(|g| *g == 1));

        // Generation 4: data_rate on 1-1 updated, hub_power on 1-1 cleared,
        // 2-2 removed.
        let later = SnapshotDiff {
            removed: vec!["usb:2-2".into()],
            verdict_updated: vec![change("usb:1-1", Family::DataRate, "degraded")],
            verdict_cleared: vec![change("usb:1-1", Family::HubPower, "within_budget")],
            ..Default::default()
        };
        advance_since(&mut since, &later, 4);
        assert_eq!(
            since.into_iter().collect::<Vec<_>>(),
            vec![(("usb:1-1".to_string(), Family::DataRate), 4)]
        );
    }

    fn added() -> SnapshotDiff {
        SnapshotDiff {
            added: vec!["usb:1-1".into()],
            ..Default::default()
        }
    }

    #[test]
    fn generation_starts_at_one_and_moves_only_on_events() {
        let empty = SnapshotDiff::default();
        assert_eq!(next_generation(0, &empty), 1);
        assert_eq!(next_generation(0, &added()), 1);
        assert_eq!(next_generation(1, &empty), 1);
        assert_eq!(next_generation(1, &added()), 2);
        // `changed` alone (only the Devices5 `usb_link_verdict` moved) does
        // not count.
        let v5_only = SnapshotDiff {
            changed: vec!["usb:1-1".into()],
            ..Default::default()
        };
        assert_eq!(next_generation(7, &v5_only), 7);
    }

    #[test]
    fn a_new_state_is_not_resumed() {
        let sysfs = crate::Sysfs::with_root("/nonexistent-usbeehive-root");
        assert!(!State::new(DeviceManager::with_sysfs(sysfs)).resumed);
    }

    #[test]
    fn refresh_at_follows_the_resume_window() {
        let sysfs = crate::Sysfs::with_root("/nonexistent-usbeehive-root");
        let mut state = State::new(DeviceManager::with_sysfs(sysfs));
        let at =
            |boot: f64, mono: f64| (Duration::from_secs_f64(boot), Duration::from_secs_f64(mono));
        for ((boot, mono), resumed) in [
            ((100.0, 100.0), false),
            ((101.5, 101.5), false),
            ((163.5, 103.5), true),
            ((168.5, 108.5), true),
            ((175.5, 115.5), false),
        ] {
            state.refresh_at(at(boot, mono));
            assert_eq!(state.resumed, resumed, "at ({boot}, {mono})");
        }
    }

    /// A failed clock read must not count the whole uptime as a suspend at the next good one.
    #[test]
    fn a_failed_clock_sample_never_reads_as_resume() {
        let sysfs = crate::Sysfs::with_root("/nonexistent-usbeehive-root");
        let at =
            |boot: f64, mono: f64| (Duration::from_secs_f64(boot), Duration::from_secs_f64(mono));
        let mut state = State::new(DeviceManager::with_sysfs(sysfs));
        state.refresh_at(at(1000.0, 1000.0));
        state.refresh_sampled(None);
        assert!(!state.resumed);
        state.refresh_at(at(1001.5, 1001.5));
        assert!(!state.resumed);
        // A suspend across the failed sample is still seen, measured from the last good one.
        state.refresh_sampled(None);
        state.refresh_at(at(1063.0, 1003.0));
        assert!(state.resumed);
    }

    #[test]
    fn generation_wraps_to_one() {
        assert_eq!(next_generation(u32::MAX, &added()), 1);
        assert_eq!(
            next_generation(u32::MAX, &SnapshotDiff::default()),
            u32::MAX
        );
    }
}
