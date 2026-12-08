//! Mid-session fault hints (LIVE-02).
//!
//! A fault hint is evidence that a connection misbehaved *during this
//! session*, which a single snapshot cannot show: a hub port's lifetime
//! over-current counter rose since the device was first seen. [`FaultTracker`]
//! keeps the per-location baselines between refreshes and turns them into one
//! [`FaultHint`] per entry.
//!
//! The module is pure: it reads only the [`DeviceSummary`] slices it is
//! handed and does no I/O. The tracker runs only where `DeviceManager` fault
//! tracking is enabled (the daemon), so the one-shot CLI never shows a hint.
//! How a hint is worded lives in the `fault` verdict producer, not here.
//!
//! # Over-current rules
//!
//! State is keyed by location (`bus_port`), not by entry presence, because an
//! over-current power-cycles the port and the device often disappears and
//! re-enumerates (it must not be primed afresh on return).
//!
//! - The first observation only primes baselines and raises nothing.
//! - A rising counter adds its rise; a falling one (a wrap or a hub reset)
//!   rebases and keeps what was already counted, so it never raises.
//! - A different `vid:pid` at a location starts a new connection there.
//! - A location is forgotten once its parent hub entry leaves the snapshot;
//!   root-port locations (parent `usbN`, which has no entry) keep their state.

use std::collections::BTreeMap;

use crate::summary::DeviceSummary;

/// Fault evidence for one entry, counted since its connection was first seen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FaultHint {
    /// Over-current events reported by the hub port since the connection was
    /// first seen (0 included). `None` when the port has no readable
    /// over-current counter and nothing was counted at its location.
    pub over_current_count: Option<u32>,
    /// Re-enumerations since the connection was first seen: the same device
    /// came back with a new device number while its Type-C partner stayed
    /// attached.
    pub reenumeration_count: u32,
}

/// Over-current bookkeeping for one location.
#[derive(Debug, Default)]
struct OcState {
    /// Last counter reading, `None` until one is seen (or after a rebase at
    /// an absent location).
    baseline: Option<u32>,
    /// Events counted since the connection was first seen.
    accumulated: u32,
    /// `(vendor_id, product_id)` of the device last seen here.
    vid_pid: Option<(u16, u16)>,
}

impl OcState {
    /// Move one counter reading through the baseline: a rise is counted, a
    /// drop rebases and keeps what was counted.
    fn reading(&mut self, count: u32) {
        if let Some(b) = self.baseline {
            if count >= b {
                self.accumulated = self.accumulated.saturating_add(count - b);
            }
        }
        self.baseline = Some(count);
    }
}

/// Per-location fault bookkeeping between refreshes.
///
/// Feed it every refreshed snapshot with [`FaultTracker::observe`], then read
/// hints with [`FaultTracker::hint`] or fill them in with
/// [`FaultTracker::apply`].
#[derive(Debug, Default)]
pub struct FaultTracker {
    /// `false` until the first [`FaultTracker::observe`] returned.
    primed: bool,
    /// Over-current state by location (`bus_port`).
    over_current: BTreeMap<String, OcState>,
}

impl FaultTracker {
    /// Fold one refreshed snapshot into the tracker.
    ///
    /// `resumed` is `true` for a refresh inside the resume window: like the
    /// first observation it only rebases baselines and counts nothing, but
    /// it keeps every count already made.
    pub fn observe(&mut self, summaries: &[DeviceSummary], resumed: bool) {
        let rebase_only = !self.primed || resumed;
        let present: BTreeMap<&str, &crate::usb::UsbDevice> = summaries
            .iter()
            .filter_map(|s| s.usb_device.as_ref())
            .map(|d| (d.bus_port.as_str(), d))
            .collect();

        // (a) A different device at a known location is a new connection.
        for (loc, dev) in &present {
            if let Some(st) = self.over_current.get_mut(*loc) {
                let now = (dev.vendor_id, dev.product_id);
                if st.vid_pid.is_some_and(|v| v != now) {
                    *st = OcState::default();
                }
                st.vid_pid = Some(now);
            }
        }

        // (b) Counter readings, or (c) a rebase on the first or a resumed
        // observation.
        if rebase_only {
            for (loc, st) in self.over_current.iter_mut() {
                st.baseline = present.get(loc.as_str()).and_then(|d| d.over_current_count);
            }
        }
        for (loc, dev) in &present {
            let Some(count) = dev.over_current_count else {
                continue;
            };
            let st = self.over_current.entry((*loc).to_string()).or_default();
            st.vid_pid = Some((dev.vendor_id, dev.product_id));
            if rebase_only {
                st.baseline = Some(count);
            } else {
                st.reading(count);
            }
        }

        // (d) Forget locations whose parent hub entry is gone.
        self.over_current
            .retain(|loc, _| parent_hub_present(loc, &present));

        self.primed = true;
    }

    /// The fault hint for one entry, or `None` for an entry that carries no
    /// fault bookkeeping.
    pub fn hint(&self, s: &DeviceSummary) -> Option<FaultHint> {
        let dev = s.usb_device.as_ref()?;
        if s.typec_port.is_some() {
            return None;
        }
        let st = self.over_current.get(&dev.bus_port);
        let over_current_count = match st {
            Some(st) if dev.over_current_count.is_some() || st.accumulated > 0 => {
                Some(st.accumulated)
            }
            _ => dev.over_current_count.map(|_| 0),
        };
        Some(FaultHint {
            over_current_count,
            reenumeration_count: 0,
        })
    }
}

/// `true` when `loc` hangs off a root port, or its parent hub is present.
fn parent_hub_present(loc: &str, present: &BTreeMap<&str, &crate::usb::UsbDevice>) -> bool {
    match loc.rsplit_once('.') {
        Some((parent, _)) => present.contains_key(parent),
        // `B-P` hangs off root hub `usbB`, which has no summary entry.
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usb::UsbDevice;

    fn dev(bus_port: &str, vid: u16, pid: u16, oc: Option<u32>) -> UsbDevice {
        UsbDevice {
            bus_port: bus_port.into(),
            vendor_id: vid,
            product_id: pid,
            bus_num: bus_port
                .split('-')
                .next()
                .and_then(|b| b.parse().ok())
                .unwrap_or(1),
            dev_num: 2,
            over_current_count: oc,
            ..Default::default()
        }
    }

    fn hub(bus_port: &str) -> UsbDevice {
        UsbDevice {
            device_class: 0x09,
            is_hub: true,
            ..dev(bus_port, 0x05e3, 0x0610, None)
        }
    }

    fn summaries(devs: &[UsbDevice]) -> Vec<DeviceSummary> {
        devs.iter().map(DeviceSummary::from_usb_device).collect()
    }

    fn oc_of(t: &FaultTracker, devs: &[UsbDevice], bus_port: &str) -> Option<u32> {
        summaries(devs)
            .iter()
            .find(|s| {
                s.usb_device
                    .as_ref()
                    .is_some_and(|d| d.bus_port == bus_port)
            })
            .and_then(|s| t.hint(s))
            .and_then(|h| h.over_current_count)
    }

    /// Observe `devs` and return the over-current count of `bus_port`.
    fn step(
        t: &mut FaultTracker,
        devs: &[UsbDevice],
        resumed: bool,
        bus_port: &str,
    ) -> Option<u32> {
        t.observe(&summaries(devs), resumed);
        oc_of(t, devs, bus_port)
    }

    #[test]
    fn first_observe_raises_nothing() {
        let mut t = FaultTracker::default();
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(7))], false, "1-1"),
            Some(0)
        );
    }

    #[test]
    fn a_rise_from_0_to_2_counts_two() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(2))], false, "1-1"),
            Some(2)
        );
    }

    #[test]
    fn a_drop_rebases_without_counting() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(5))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(1))], false, "1-1"),
            Some(0)
        );
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(2))], false, "1-1"),
            Some(1)
        );
    }

    #[test]
    fn a_drop_after_a_counted_event_keeps_the_count() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(1))], false, "1-1"),
            Some(1)
        );
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1"),
            Some(1)
        );
    }

    #[test]
    fn a_different_device_at_the_same_location_resets() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(1))], false, "1-1"),
            Some(1)
        );
        // A different vid:pid primes afresh: its counter reading is the new
        // baseline, nothing counted.
        assert_eq!(
            step(&mut t, &[dev("1-1", 2, 2, Some(3))], false, "1-1"),
            Some(0)
        );
        assert_eq!(
            step(&mut t, &[dev("1-1", 2, 2, Some(4))], false, "1-1"),
            Some(1)
        );
    }

    #[test]
    fn a_resumed_observe_rebases_and_keeps_earlier_counts() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(1))], false, "1-1"),
            Some(1)
        );
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(9))], true, "1-1"),
            Some(1)
        );
        // The rebase moved the baseline to 9: the next rise counts from there.
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(10))], false, "1-1"),
            Some(2)
        );
    }

    #[test]
    fn a_location_absent_for_one_observe_keeps_its_baseline() {
        let mut t = FaultTracker::default();
        let h = hub("1-1");
        step(
            &mut t,
            &[h.clone(), dev("1-1.2", 1, 1, Some(0))],
            false,
            "1-1.2",
        );
        // The port power-cycled: the device is gone for one refresh.
        t.observe(&summaries(std::slice::from_ref(&h)), false);
        assert_eq!(
            step(&mut t, &[h, dev("1-1.2", 1, 1, Some(1))], false, "1-1.2"),
            Some(1)
        );
    }

    #[test]
    fn a_location_is_forgotten_once_its_parent_hub_is_gone() {
        let mut t = FaultTracker::default();
        let h = hub("1-1");
        step(
            &mut t,
            &[h.clone(), dev("1-1.2", 1, 1, Some(0))],
            false,
            "1-1.2",
        );
        assert_eq!(
            step(
                &mut t,
                &[h.clone(), dev("1-1.2", 1, 1, Some(1))],
                false,
                "1-1.2"
            ),
            Some(1)
        );
        // The hub left: the location is dropped, so its return primes afresh.
        t.observe(&[], false);
        assert_eq!(
            step(&mut t, &[h, dev("1-1.2", 1, 1, Some(2))], false, "1-1.2"),
            Some(0)
        );
    }

    #[test]
    fn a_root_port_location_survives_absence() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        t.observe(&[], false);
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(1))], false, "1-1"),
            Some(1)
        );
    }

    #[test]
    fn no_readable_counter_is_none() {
        let mut t = FaultTracker::default();
        assert_eq!(step(&mut t, &[dev("1-1", 1, 1, None)], false, "1-1"), None);
        let s = DeviceSummary::from_usb_device(&dev("1-1", 1, 1, None));
        assert_eq!(
            t.hint(&s),
            Some(FaultHint {
                over_current_count: None,
                reenumeration_count: 0
            })
        );
    }
}
