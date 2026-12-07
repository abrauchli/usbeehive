//! Mutable daemon state shared between the hot-plug loop and D-Bus dispatch.
//!
//! [`State`] owns the [`DeviceManager`] and the previous [`Snapshot`], so a
//! refresh yields the [`SnapshotDiff`] the daemon turns into signals.

use crate::sysfs::manager::{DeviceManager, Snapshot, SnapshotDiff};

/// Mutable state shared between the hot-plug loop and D-Bus dispatch.
pub struct State {
    /// Underlying device manager that owns the live [`Snapshot`].
    pub manager: DeviceManager,
    /// Snapshot captured at the previous refresh — diff baseline.
    pub previous: Snapshot,
}

impl State {
    /// Build a fresh state around `manager`. The first [`Self::refresh`]
    /// call will treat every device as `added`.
    pub fn new(manager: DeviceManager) -> Self {
        State {
            manager,
            previous: Snapshot::default(),
        }
    }

    /// Re-enumerate `/sys`, advance `previous`, and return the diff.
    pub fn refresh(&mut self) -> SnapshotDiff {
        self.manager.refresh();
        let diff = self.manager.snapshot().diff(&self.previous);
        self.previous = self.manager.snapshot().clone();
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
