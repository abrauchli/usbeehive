//! The shared, read-only input every summary builder receives.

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
/// the same way (power supplies, vendor tables, network devices, displays),
/// each `Default`-able, so the empty context stays a one-liner. The struct
/// is `#[non_exhaustive]` for that reason: outside this crate, start from
/// [`BuildContext::default()`] or [`BuildContext::with_topology`] and set
/// fields on it.
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct BuildContext<'a> {
    /// Index over the whole snapshot. `None` builds without any
    /// cross-device facts (no hub depth, for one).
    pub topology: Option<&'a Topology<'a>>,
    /// Name databases (system `usb.ids`). `None` names vendors from the
    /// built-in table only.
    pub names: Option<&'a NameDb>,
}

impl<'a> BuildContext<'a> {
    /// A context that reads cross-device facts from `topology`.
    pub fn with_topology(topology: &'a Topology<'a>) -> Self {
        BuildContext {
            topology: Some(topology),
            names: None,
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
}
