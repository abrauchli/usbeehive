//! The shared, read-only input every summary builder receives.

use crate::battery::BatteryState;
use crate::topology::Topology;
use crate::usbids::NameDb;

/// Context for [`super::DeviceSummary::from_usb_device_in`] and
/// [`super::DeviceSummary::from_typec_port_in`].
///
/// Built once per refresh, after every raw device list has been collected,
/// so a builder can look at other devices (its parent hub, its Type-C port)
/// without reading sysfs itself.
///
/// Every field has an empty default: [`BuildContext::default()`] builds a
/// summary from the device alone, which is what the context-free
/// constructors ([`super::DeviceSummary::from_usb_device`],
/// [`super::DeviceSummary::from_typec_port`]) do. Later phases add fields
/// the same way (power supplies, vendor tables, displays), each
/// `Default`-able, so the empty context stays a one-liner. The struct
/// is `#[non_exhaustive]` for that reason: outside this crate, start from
/// [`BuildContext::default()`] or [`BuildContext::with_topology`] and set
/// fields on it.
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct BuildContext<'a> {
    /// Index over the whole snapshot. `None` builds without any
    /// cross-device facts (no hub depth, for one).
    pub topology: Option<&'a Topology<'a>>,
    /// USB Ethernet interfaces of the snapshot
    /// (`Sysfs::usb_net_adapters`). Empty builds no `network` section.
    pub net_adapters: &'a [crate::net::NetAdapter],
    /// The system battery state (several batteries aggregated), read from
    /// `class/power_supply`. `None` without a system battery; Type-C port
    /// summaries copy it into [`super::DeviceSummary::battery`].
    pub battery: Option<&'a BatteryState>,
    /// `true` while the daemon or `--watch` on-battery hold has not yet
    /// elapsed, so the `on_battery_with_charger` charging verdict is held
    /// back. `false`, the default, answers at once, as one-shot `usbeehive`
    /// does (D-11).
    pub on_battery_pending: bool,
    /// (Type-C port number, UCSI voltage in mV) pairs whose UCSI voltage was
    /// distrusted on the previous refresh: a charging battery proved it
    /// wrong, or it was an unconfirmed vSafe5V reading (5 V while the
    /// charger offers 9 V or more to a battery-powered sink). While the
    /// port reads the same voltage, it stays distrusted for active-PDO
    /// inference even after the battery's charge power drops below that
    /// PDO's power, so the contract does not flip back and forth. Empty,
    /// the default, judges each refresh on its own.
    pub ucsi_distrusted: &'a [(i32, u32)],
    /// Names of the online external supplies other than `Mains`
    /// ([`crate::battery::PowerSupplies::online_feeds`]). A battery proves
    /// a port's UCSI reading wrong only while no supply besides that
    /// port's own UCSI supply is in this list. Empty, the default, knows of
    /// no other feed.
    pub online_feeds: &'a [String],
    /// Whether a `Mains` supply (the ACPI AC adapter) reads online
    /// ([`crate::battery::PowerSupplies::mains_online`]): `Some(false)` when
    /// Mains supplies are published and none is online, `None`, the
    /// default, when none is published. A Type-C port whose own UCSI supply
    /// is online while this reads `Some(false)` feeds a charger the firmware
    /// does not count as AC power.
    pub mains_online: Option<bool>,
    /// Name databases (system `usb.ids`). `None` names vendors from the
    /// built-in table only.
    pub names: Option<&'a NameDb>,
}

impl<'a> BuildContext<'a> {
    /// A context that reads cross-device facts from `topology`.
    pub fn with_topology(topology: &'a Topology<'a>) -> Self {
        BuildContext {
            topology: Some(topology),
            ..Default::default()
        }
    }

    /// The vendor name for `vid` from [`Self::names`], or from the
    /// built-in table when no database is attached.
    pub fn vendor_name(&self, vid: u16) -> Option<crate::usbids::VendorName> {
        match self.names {
            Some(n) => n.vendor_name(vid),
            None => NameDb::default().vendor_name(vid),
        }
    }

    /// This context, reading USB Ethernet interfaces from `net`.
    pub fn with_net_adapters(self, net: &'a [crate::net::NetAdapter]) -> Self {
        BuildContext {
            net_adapters: net,
            ..self
        }
    }

    /// This context with `battery` as the system battery state.
    pub fn with_battery(mut self, battery: Option<&'a BatteryState>) -> Self {
        self.battery = battery;
        self
    }

    /// This context with the on-battery hold pending (`true`) or elapsed.
    pub fn with_on_battery_pending(mut self, pending: bool) -> Self {
        self.on_battery_pending = pending;
        self
    }

    /// This context with `distrusted` as the UCSI readings proven wrong on
    /// the previous refresh ([`Self::ucsi_distrusted`]).
    pub fn with_ucsi_distrusted(mut self, distrusted: &'a [(i32, u32)]) -> Self {
        self.ucsi_distrusted = distrusted;
        self
    }

    /// This context with `feeds` as the online supplies other than `Mains`
    /// ([`Self::online_feeds`]).
    pub fn with_online_feeds(mut self, feeds: &'a [String]) -> Self {
        self.online_feeds = feeds;
        self
    }

    /// This context with `mains` as the `Mains` supply state
    /// ([`Self::mains_online`]).
    pub fn with_mains_online(mut self, mains: Option<bool>) -> Self {
        self.mains_online = mains;
        self
    }
}
