//! Mutable daemon state shared between the hot-plug loop and D-Bus dispatch.
//!
//! [`State`] owns the [`DeviceManager`] and the previous [`Snapshot`], so a
//! refresh yields the [`SnapshotDiff`] the daemon turns into signals. It
//! also holds the Devices6 `Generation` counter, which belongs to the one
//! snapshot both interfaces read (DBUS-V6-DESIGN-SPEC section 10).

use crate::sysfs::manager::{DeviceManager, Snapshot, SnapshotDiff};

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
}

impl State {
    /// Build a fresh state around `manager`. The first [`Self::refresh`]
    /// call will treat every device as `added`.
    pub fn new(manager: DeviceManager) -> Self {
        State {
            manager,
            previous: Snapshot::default(),
            generation: 0,
        }
    }

    /// Re-enumerate `/sys`, advance `previous` and `generation`, and return
    /// the diff.
    pub fn refresh(&mut self) -> SnapshotDiff {
        self.manager.refresh();
        let diff = self.manager.snapshot().diff(&self.previous);
        self.previous = self.manager.snapshot().clone();
        self.generation = next_generation(self.generation, &diff);
        diff
    }

    /// Headline for the summary identified by `id`, or `id` itself when no
    /// matching summary is currently held.
    pub fn headline_for(&self, id: &str) -> String {
        self.manager
            .devices()
            .iter()
            .find(|s| s.id() == id)
            .map(|s| s.headline.clone())
            .unwrap_or_else(|| id.to_string())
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn generation_wraps_to_one() {
        assert_eq!(next_generation(u32::MAX, &added()), 1);
        assert_eq!(
            next_generation(u32::MAX, &SnapshotDiff::default()),
            u32::MAX
        );
    }
}
