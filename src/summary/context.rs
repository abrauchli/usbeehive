//! The shared, read-only input every summary builder receives.

use crate::battery::BatteryState;
use crate::topology::Topology;
use crate::usbids::NameDb;

/// Shared, read-only input of the summary builders, built once per refresh after all raw lists are
/// collected. `#[non_exhaustive]`: outside this crate, start from [`BuildContext::default()`] or
/// [`BuildContext::with_topology`].
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct BuildContext<'a> {
    /// `None` builds without any cross-device facts (no hub depth, for one).
    pub topology: Option<&'a Topology<'a>>,
    /// USB Ethernet interfaces of the snapshot; empty builds no `network` section.
    pub net_adapters: &'a [crate::net::NetAdapter],
    /// Aggregated system battery; `None` without one.
    pub battery: Option<&'a BatteryState>,
    /// `true` while the on-battery hold has not elapsed, holding back the `on_battery_with_charger`
    /// verdict; `false` answers at once.
    pub on_battery_pending: bool,
    /// (port number, mV) UCSI readings distrusted on the previous refresh; they stay distrusted at
    /// the same voltage, so the contract does not flip.
    pub ucsi_distrusted: &'a [(i32, u32)],
    /// Online supplies other than `Mains`; a battery proves a port's UCSI reading wrong only while
    /// none besides that port's own is listed.
    pub online_feeds: &'a [String],
    /// `Some(false)`: `Mains` supplies are published and none is online; `None`: none is published.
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

    /// This context with the UCSI readings distrusted on the previous refresh
    /// ([`Self::ucsi_distrusted`]).
    pub fn with_ucsi_distrusted(mut self, distrusted: &'a [(i32, u32)]) -> Self {
        self.ucsi_distrusted = distrusted;
        self
    }

    /// This context with the online supplies other than `Mains` ([`Self::online_feeds`]).
    pub fn with_online_feeds(mut self, feeds: &'a [String]) -> Self {
        self.online_feeds = feeds;
        self
    }

    /// This context with the `Mains` supply state ([`Self::mains_online`]).
    pub fn with_mains_online(mut self, mains: Option<bool>) -> Self {
        self.mains_online = mains;
        self
    }
}
