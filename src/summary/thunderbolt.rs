//! Thunderbolt / USB4 entries: [`DeviceSummary::from_thunderbolt_router_in`].
//!
//! Every non-host router and every XDomain peer becomes its own `tb:<route>`
//! entry (D-03). Host routers (`<domain>-0`) are the local controller and
//! never become entries. Thunderbolt facts are typed (they live on
//! [`DeviceSummary::tb_router`]) and never go into the Devices5 property bag.

use super::{BuildContext, Category, DeviceClass, DeviceSummary, PowerSummary, Status};
use crate::thunderbolt::ThunderboltRouter;
use crate::usbids::{VendorName, VendorSource};

impl DeviceSummary {
    /// Build the entry for a non-host Thunderbolt router or an XDomain peer.
    ///
    /// The category is [`Category::ThunderboltPeer`] for an XDomain peer and
    /// [`Category::ThunderboltDevice`] otherwise. `link_speed_mbps` is the
    /// aggregate rate (per-lane speed times lanes), zero when unknown. The
    /// context's topology gives the Thunderbolt data link
    /// ([`crate::datalink::assess_router`]).
    pub fn from_thunderbolt_router_in(
        r: &ThunderboltRouter,
        ctx: &BuildContext<'_>,
    ) -> DeviceSummary {
        let (category, fallback) = if r.xdomain {
            (Category::ThunderboltPeer, "Thunderbolt peer")
        } else {
            (Category::ThunderboltDevice, "Thunderbolt device")
        };
        let headline = if r.device_name.is_empty() {
            fallback.to_string()
        } else {
            r.device_name.clone()
        };
        DeviceSummary {
            category,
            device_class: DeviceClass::Unknown,
            device_subclass: String::new(),
            status: Status::Connected,
            headline,
            subtitle: r.vendor_name.clone(),
            icon: "thunderbolt".into(),
            vendor: r.vendor_name.clone(),
            product: r.device_name.clone(),
            vendor_id: r.vendor_id,
            product_id: r.device_id,
            primary_driver: String::new(),
            properties: Vec::new(),
            link_speed_mbps: r.link_mbps().unwrap_or(0),
            usb_version: String::new(),
            power: PowerSummary::default(),
            charging_diag: None,
            charging: None,
            data_rate: None,
            battery: None,
            usb_device: None,
            typec_port: None,
            power_delivery: None,
            cable: None,
            network: None,
            display: None,
            tb_router: Some(r.clone()),
            // Only the router on a host port gets one (D-04).
            data_link: ctx
                .topology
                .and_then(|t| crate::datalink::assess_router(r, t)),
            tb_route: None,
            usb4_active: None,
            trust: None,
            vendor_db: (!r.vendor_name.is_empty()).then(|| VendorName {
                name: r.vendor_name.clone(),
                source: VendorSource::Kernel,
            }),
            fault: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn router(route: &str, xdomain: bool) -> ThunderboltRouter {
        ThunderboltRouter {
            route: route.into(),
            generation: if xdomain { 0 } else { 3 },
            xdomain,
            rx_lane_speed_mbps: Some(20_000),
            rx_lanes: Some(2),
            ..Default::default()
        }
    }

    #[test]
    fn router_entry_has_tb_id_category_and_aggregate_speed() {
        let s = DeviceSummary::from_thunderbolt_router_in(
            &router("0-1", false),
            &BuildContext::default(),
        );
        assert_eq!(s.id(), "tb:0-1");
        assert_eq!(s.category, Category::ThunderboltDevice);
        assert_eq!(s.headline, "Thunderbolt device");
        assert_eq!(s.link_speed_mbps, 40_000);
        assert!(s.properties.is_empty());
        assert!(!super::super::is_devices5_id(&s.id()));
    }

    #[test]
    fn xdomain_entry_is_a_peer() {
        let mut r = router("0-3", true);
        r.device_name = "Other Laptop".into();
        let s = DeviceSummary::from_thunderbolt_router_in(&r, &BuildContext::default());
        assert_eq!(s.category, Category::ThunderboltPeer);
        assert_eq!(s.headline, "Other Laptop");
    }
}
