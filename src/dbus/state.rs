//! Mutable daemon state shared between the hot-plug loop and D-Bus dispatch.
//!
//! [`State`] owns the [`DeviceManager`] and the previous [`Snapshot`], so a
//! refresh yields the [`SnapshotDiff`] the daemon turns into signals. It
//! also holds the Devices6 `Generation` counter, which belongs to the one
//! snapshot both interfaces read (DBUS-V6-DESIGN-SPEC section 10), and the
//! `since_generation` of every current verdict (spec 7.1).

use std::collections::BTreeMap;

use crate::sysfs::manager::{DeviceManager, Snapshot, SnapshotDiff};
use crate::verdict::Family;

/// Mutable state shared between the hot-plug loop and D-Bus dispatch.
pub struct State {
    /// Underlying device manager that owns the live [`Snapshot`].
    pub manager: DeviceManager,
    /// Snapshot captured at the previous refresh — diff baseline.
    pub previous: Snapshot,
    /// Devices6 `Generation` (spec 2.3): `0` before the first refresh, `1`
    /// after it, then one more for every refresh whose diff
    /// [`SnapshotDiff::has_generation_events`]. Wraps to `1` after
    /// `u32::MAX`.
    pub generation: u32,
    /// The `Generation` in which each current verdict's code and severity
    /// began (spec 7.1 `since_generation`), keyed by (entry id, family).
    /// Verdicts present after the first refresh carry `1`.
    pub verdict_since: BTreeMap<(String, Family), u32>,
    /// The snapshot before the last refresh: `previous` as it was when
    /// [`Self::refresh`] started. Devices6 reads removed headlines and
    /// cleared verdicts from it.
    pub prior: Snapshot,
    /// `verdict_since` as it was before the last refresh, so a cleared
    /// verdict can be published with its last `since_generation`.
    pub prior_since: BTreeMap<(String, Family), u32>,
    /// Whether the last refresh fell inside the suspend and resume window
    /// (LIVE-02, D-13). [`crate::dbus::emit::plan_v6`] then reports every
    /// Devices6 `DevicesChanged` with `reason` `resume` and `notable`
    /// false. `State` refreshes set it from the clocks; tests may set it
    /// directly. `false` from [`Self::new`].
    pub resumed: bool,
}

impl State {
    /// Build a fresh state around `manager`. The first [`Self::refresh`]
    /// call will treat every device as `added`.
    ///
    /// Turns on the manager's fault tracking
    /// ([`DeviceManager::enable_fault_tracking`], LIVE-02): the daemon's
    /// state shows mid-session fault hints, while a `DeviceManager` used
    /// alone (the one-shot CLI) never does.
    pub fn new(mut manager: DeviceManager) -> Self {
        manager.enable_fault_tracking();
        State {
            manager,
            previous: Snapshot::default(),
            generation: 0,
            verdict_since: BTreeMap::new(),
            prior: Snapshot::default(),
            prior_since: BTreeMap::new(),
            resumed: false,
        }
    }

    /// Queue over-current uevent notes for the fault tracker. Call it before
    /// [`Self::refresh`]: the notes apply on the next refresh.
    pub fn note_over_current(
        &mut self,
        notes: impl IntoIterator<Item = crate::fault::OverCurrentNote>,
    ) {
        for note in notes {
            self.manager.note_over_current(note);
        }
    }

    /// Re-enumerate `/sys`, advance `previous`, `generation` and
    /// `verdict_since`, and return the diff.
    ///
    /// The old `previous` moves to `prior` and the old `verdict_since` to
    /// `prior_since`, so the Devices6 signal planner sees both sides of the
    /// transition.
    pub fn refresh(&mut self) -> SnapshotDiff {
        self.manager.refresh();
        let diff = self.manager.snapshot().diff(&self.previous);
        self.prior = std::mem::replace(&mut self.previous, self.manager.snapshot().clone());
        self.prior_since = self.verdict_since.clone();
        self.generation = next_generation(self.generation, &diff);
        advance_since(&mut self.verdict_since, &diff, self.generation);
        diff
    }
}

/// The generation after a refresh that produced `diff`, starting from
/// `current`.
fn next_generation(current: u32, diff: &SnapshotDiff) -> u32 {
    match current {
        0 => 1,
        u32::MAX if diff.has_generation_events() => 1,
        n if diff.has_generation_events() => n + 1,
        n => n,
    }
}

/// Apply `diff`'s verdict transitions to `since`: a raised or updated
/// verdict begins at `generation`, a cleared one leaves the map, and so does
/// every verdict of a removed entry. An unchanged verdict keeps its value.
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
    fn generation_wraps_to_one() {
        assert_eq!(next_generation(u32::MAX, &added()), 1);
        assert_eq!(
            next_generation(u32::MAX, &SnapshotDiff::default()),
            u32::MAX
        );
    }
}
