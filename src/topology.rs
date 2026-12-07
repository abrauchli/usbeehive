//! Pure topology index over one snapshot's raw device lists.
//!
//! [`Topology`] is built once per refresh from the flat lists a backend
//! collected ([`UsbDevice`], [`TypeCPort`], [`PowerDeliveryPort`],
//! [`ThunderboltRouter`]) and answers the relational questions the summary
//! builders need: who is a device's parent hub, how many hubs sit above it,
//! which root hub it hangs off. It does no I/O and owns no data: every
//! accessor borrows from the slices handed to [`Topology::build`].
//!
//! Summaries are built in two passes: first the backend collects the raw
//! structs and builds one `Topology`, then every summary is built from the
//! raw struct plus a [`crate::summary::BuildContext`] that points at it. No
//! summary constructor reads sysfs.
//!
//! # Facts, not culprits
//!
//! Some joins come from firmware rather than from the kernel's own device
//! tree: the USB `port/peer` companion link (`port_peer_id`) and, later,
//! ACPI `_PLD` connector locations. Firmware tables are routinely wrong, so
//! such a join only ever attaches a fact to a device. It never, on its own,
//! names the culprit of a verdict. Culprit rules use the kernel's
//! `parent_bus_port` chain and the device's own descriptors (BOS) instead.
//!
//! Later phases append their accessors under a section header of their own
//! instead of adding new types.

use std::collections::BTreeMap;

use crate::power::PowerDeliveryPort;
use crate::thunderbolt::ThunderboltRouter;
use crate::typec::TypeCPort;
use crate::usb::UsbDevice;

/// Hub depth of one USB device.
///
/// Both counts exclude the root hub. A device plugged straight into a root
/// port has `raw == 0` and `external == 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HubDepth {
    /// Number of hubs between this device and its root hub.
    pub raw: u32,
    /// Hubs counted in `raw` that are not built into the host.
    ///
    /// Walking from the root down, a hub counts as host-internal only while
    /// it and every hub above it are `removable == "fixed"` or have a
    /// `port_connect_type` of `hardwired`. The first hub that is removable,
    /// hotplug or of unknown mounting, and every hub below it, counts as
    /// external. A hub built into a dock is fixed relative to the dock,
    /// which is why the rule is a prefix and not a per-hub test.
    pub external: u32,
}

/// Read-only index over one snapshot's raw device lists. See the module
/// docs.
#[derive(Debug, Clone)]
pub struct Topology<'a> {
    usb_by_id: BTreeMap<&'a str, &'a UsbDevice>,
}

/// `true` for a kernel root-hub name: `usb` followed by one or more digits.
fn is_root_hub_name(name: &str) -> bool {
    name.strip_prefix("usb")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// `true` when a hub is built into whatever its parent is: the kernel marks
/// it `fixed`, or its port is `hardwired`.
fn is_fixed_hub(hub: &UsbDevice) -> bool {
    hub.removable == "fixed" || hub.port_connect_type == "hardwired"
}

impl<'a> Topology<'a> {
    /// Index one snapshot. `usb` is the flat device list (every device once,
    /// root hubs included), not the `children` tree.
    ///
    /// When two devices share a `bus_port`, the first one wins.
    pub fn build(
        usb: &'a [UsbDevice],
        ports: &'a [TypeCPort],
        pd: &'a [PowerDeliveryPort],
        tb: &'a [ThunderboltRouter],
    ) -> Self {
        let mut usb_by_id = BTreeMap::new();
        for d in usb {
            usb_by_id.entry(d.bus_port.as_str()).or_insert(d);
        }
        // The Type-C, PD and Thunderbolt joins are not indexed yet.
        let _ = (ports, pd, tb);
        Topology { usb_by_id }
    }

    // USB tree

    /// The USB device with this `bus_port`, if enumerated.
    pub fn usb(&self, bus_port: &str) -> Option<&'a UsbDevice> {
        self.usb_by_id.get(bus_port).copied()
    }

    /// The non-root hubs above `bus_port`, ordered from the root side down
    /// (the hub on the root port first, the device's own parent last).
    ///
    /// Empty for a device on a root port. A parent named `usb<N>` ends the
    /// chain whether or not that root hub is enumerated. `None` for a root
    /// hub, for a device not in the index, and when any other parent is
    /// missing from the index (an orphan), because the depth is then
    /// unknown.
    ///
    /// The walk follows `parent_bus_port`, which is strictly shorter at
    /// every step, so a crafted name cannot make it loop.
    pub fn hub_chain(&self, bus_port: &str) -> Option<Vec<&'a UsbDevice>> {
        let dev = self.usb(bus_port)?;
        if dev.is_root_hub || is_root_hub_name(&dev.bus_port) {
            return None;
        }
        let mut chain = Vec::new();
        let mut parent = dev.parent_bus_port()?;
        loop {
            if is_root_hub_name(&parent) {
                break;
            }
            let hub = self.usb(&parent)?;
            if hub.is_root_hub {
                break;
            }
            chain.push(hub);
            parent = hub.parent_bus_port()?;
        }
        chain.reverse();
        Some(chain)
    }

    /// The root hub (`usb<N>`) of the bus `bus_port` is on, when that root
    /// hub is enumerated. A root hub returns itself.
    pub fn root_hub(&self, bus_port: &str) -> Option<&'a UsbDevice> {
        if is_root_hub_name(bus_port) {
            return self.usb(bus_port);
        }
        let (bus, _) = bus_port.split_once('-')?;
        if bus.is_empty() || !bus.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        self.usb(&format!("usb{bus}"))
    }

    /// Raw and external hub depth of `bus_port`. `None` wherever
    /// [`Self::hub_chain`] is `None` (root hubs, unknown devices, orphans).
    pub fn hub_depth(&self, bus_port: &str) -> Option<HubDepth> {
        let chain = self.hub_chain(bus_port)?;
        let internal = chain.iter().take_while(|h| is_fixed_hub(h)).count();
        let raw = chain.len() as u32;
        Some(HubDepth {
            raw,
            external: raw - internal as u32,
        })
    }

    /// Summary id (`usb:<bus_port>`) of the non-root hub `bus_port` hangs
    /// off. `None` under a root hub, for a root hub, and when the parent is
    /// not enumerated.
    pub fn parent_id(&self, bus_port: &str) -> Option<String> {
        let dev = self.usb(bus_port)?;
        let parent = dev.parent_bus_port()?;
        if is_root_hub_name(&parent) {
            return None;
        }
        let hub = self.usb(&parent)?;
        if hub.is_root_hub {
            return None;
        }
        Some(format!("usb:{}", hub.bus_port))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(bus_port: &str) -> UsbDevice {
        UsbDevice {
            bus_port: bus_port.into(),
            is_root_hub: is_root_hub_name(bus_port),
            ..Default::default()
        }
    }

    fn hub(bus_port: &str, removable: &str, connect_type: &str) -> UsbDevice {
        UsbDevice {
            bus_port: bus_port.into(),
            is_hub: true,
            device_class: 0x09,
            removable: removable.into(),
            port_connect_type: connect_type.into(),
            ..Default::default()
        }
    }

    fn depth(raw: u32, external: u32) -> Option<HubDepth> {
        Some(HubDepth { raw, external })
    }

    #[test]
    fn device_on_root_port_has_zero_depth_and_no_parent_id() {
        let usb = [dev("usb2"), dev("2-1")];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("2-1"), depth(0, 0));
        assert_eq!(t.parent_id("2-1"), None);
        assert_eq!(t.hub_chain("2-1").map(|c| c.len()), Some(0));
    }

    #[test]
    fn root_port_ends_chain_without_enumerated_root_hub() {
        let usb = [dev("2-1")];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("2-1"), depth(0, 0));
        assert!(t.root_hub("2-1").is_none());
    }

    #[test]
    fn device_under_removable_hub() {
        let usb = [
            dev("usb2"),
            hub("2-1", "removable", "hotplug"),
            dev("2-1.1"),
        ];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("2-1.1"), depth(1, 1));
        assert_eq!(t.parent_id("2-1.1").as_deref(), Some("usb:2-1"));
        assert_eq!(t.hub_depth("2-1"), depth(0, 0));
        assert_eq!(
            t.root_hub("2-1.1").map(|d| d.bus_port.as_str()),
            Some("usb2")
        );
    }

    #[test]
    fn fixed_or_hardwired_hub_is_host_internal() {
        let fixed = [dev("usb1"), hub("1-1", "fixed", ""), dev("1-1.2")];
        let t = Topology::build(&fixed, &[], &[], &[]);
        assert_eq!(t.hub_depth("1-1.2"), depth(1, 0));

        let wired = [
            dev("usb1"),
            hub("1-1", "unknown", "hardwired"),
            dev("1-1.2"),
        ];
        let t = Topology::build(&wired, &[], &[], &[]);
        assert_eq!(t.hub_depth("1-1.2"), depth(1, 0));
    }

    #[test]
    fn external_depth_follows_the_prefix_rule() {
        // Built-in hub, then a removable dock hub, then the device.
        let usb = [
            dev("usb1"),
            hub("1-1", "fixed", "hardwired"),
            hub("1-1.3", "removable", "hotplug"),
            dev("1-1.3.2"),
        ];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("1-1.3.2"), depth(2, 1));

        // Removable dock hub with a hub fixed inside the dock: both external.
        let usb = [
            dev("usb1"),
            hub("1-1", "removable", "hotplug"),
            hub("1-1.1", "fixed", ""),
            dev("1-1.1.4"),
        ];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("1-1.1.4"), depth(2, 2));
    }

    #[test]
    fn unknown_mounting_counts_as_external() {
        let usb = [dev("usb1"), hub("1-1", "unknown", ""), dev("1-1.1")];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("1-1.1"), depth(1, 1));
    }

    #[test]
    fn orphan_and_root_hub_have_no_depth() {
        let usb = [dev("usb3"), dev("3-1.2")];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("3-1.2"), None);
        assert_eq!(t.parent_id("3-1.2"), None);
        assert_eq!(t.hub_depth("usb3"), None);
        assert_eq!(t.hub_depth("9-9"), None);
        assert_eq!(
            t.root_hub("usb3").map(|d| d.bus_port.as_str()),
            Some("usb3")
        );
    }

    #[test]
    fn hub_chain_is_ordered_root_side_first() {
        let usb = [
            dev("usb2"),
            hub("2-1", "removable", "hotplug"),
            dev("2-1.1"),
            hub("2-1.4", "fixed", ""),
            dev("2-1.4.1"),
        ];
        let t = Topology::build(&usb, &[], &[], &[]);
        let names = |bp: &str| -> Vec<String> {
            t.hub_chain(bp)
                .unwrap()
                .iter()
                .map(|d| d.bus_port.clone())
                .collect()
        };
        assert_eq!(names("2-1.1"), ["2-1"]);
        assert_eq!(names("2-1.4.1"), ["2-1", "2-1.4"]);
        assert_eq!(t.parent_id("2-1.4.1").as_deref(), Some("usb:2-1.4"));
    }
}
