//! Where each labeled fact came from (OUT-01, DBUS-V6-DESIGN-SPEC table
//! 4.21).
//!
//! This is the one place a fact's provenance is decided. The Devices6
//! `sources` section, the CLI `--json` per-entry `sources` object and the
//! CLI text tags (such as `[charger claim]`) all call [`sources_for`], so
//! the three outputs cannot drift apart.
//!
//! Keys are Devices6 `section.key` names. A key is labeled exactly when the
//! Devices6 builder of that section publishes it for the same summary: every
//! guard below mirrors its builder's guard, and an integration test checks
//! the two-way rule over every fixture. Nothing here is stored on
//! [`DeviceSummary`]: the labels are computed on demand, so the Devices5
//! payload and the model view never carry them.

use std::collections::BTreeMap;
use std::fmt;

use crate::cable::CableClassification;
use crate::display::LiveMode;
use crate::net::duplex_token;
use crate::pd::{cable_current_ma, cable_speed_mbps};
use crate::power::micro_to_milli;
use crate::summary::{cable_identity, ucsi_contract_trust, DeviceSummary, PowerRole};
use crate::usbids::VendorSource;
use crate::vendor;

/// The origin of one labeled fact (spec table 4.21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Source {
    /// The cable's e-marker claims it (SOP' identity and Cable VDO).
    EmarkerClaim,
    /// The charger advertises it (its PD source capabilities).
    ChargerClaim,
    /// The kernel measured or counted it (battery capacity, error
    /// counters).
    Measured,
    /// Both ends agreed on it (link speed, PD request, live display mode).
    Negotiated,
    /// A name database supplied it (`usb.ids`, the built-in tables, the
    /// udev hwdb, the user's cable fingerprints file).
    Database,
    /// The kernel decided or reports it (driver, quirks, kernel flags).
    Kernel,
    /// The device's own descriptor declares it (USB descriptors, BOS,
    /// EDID).
    Descriptor,
}

impl Source {
    /// Every variant, in declaration order.
    pub const ALL: [Source; 7] = [
        Source::EmarkerClaim,
        Source::ChargerClaim,
        Source::Measured,
        Source::Negotiated,
        Source::Database,
        Source::Kernel,
        Source::Descriptor,
    ];

    /// The spec table 4.21 token, as published in Devices6 and CLI JSON.
    pub fn wire_token(self) -> &'static str {
        match self {
            Source::EmarkerClaim => "emarker_claim",
            Source::ChargerClaim => "charger_claim",
            Source::Measured => "measured",
            Source::Negotiated => "negotiated",
            Source::Database => "database",
            Source::Kernel => "kernel",
            Source::Descriptor => "descriptor",
        }
    }

    /// The CLI text tag label: the token with `_` replaced by a space.
    pub fn label(self) -> &'static str {
        match self {
            Source::EmarkerClaim => "emarker claim",
            Source::ChargerClaim => "charger claim",
            Source::Measured => "measured",
            Source::Negotiated => "negotiated",
            Source::Database => "database",
            Source::Kernel => "kernel",
            Source::Descriptor => "descriptor",
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.wire_token())
    }
}

/// Every Devices6 `section.key` that can carry a source label. Any other
/// key (`typec.*`, `topology.*`, `trust.*`, `verdicts`, roles, statuses,
/// interface names) is never labeled.
pub const LABELED_KEYS: &[&str] = &[
    "identity.vendor",
    "identity.product_db",
    "identity.driver",
    "link.speed_mbps",
    "link.usb_version",
    "link.capable_speed_mbps",
    "link.capable_gen",
    "link.functional_floor_mbps",
    "link.capable_rx_lanes",
    "link.capable_tx_lanes",
    "power.charger_max_mw",
    "power.pdos",
    "power.requested_mw",
    "power.contract_mv",
    "power.requested_ma",
    "power.contract_mw",
    "power.sourcing_mw",
    "power.declared_max_ma",
    "cable.speed",
    "cable.speed_mbps",
    "cable.current",
    "cable.max_current_ma",
    "cable.max_power_mw",
    "cable.max_vbus_mv",
    "cable.epr_capable",
    "cable.plug_type",
    "cable.latency_max_ns",
    "cable.vendor_id",
    "cable.product_id",
    "cable.type",
    "cable.vendor",
    "cable.fingerprint_name",
    "cable.emarker_chip_vendor",
    "network.speed_mbps",
    "network.duplex",
    "network.carrier",
    "network.rx_errors_count",
    "network.tx_errors_count",
    "network.adapter_max_mbps",
    "kernel.quirks",
    "kernel.over_current_count",
    "kernel.reenumeration_count",
    "battery.capacity_pct",
    "battery.charge_end_threshold_pct",
    "battery.charge_start_threshold_pct",
    "display.pnp_id",
    "display.edid_version",
    "display.max_width_px",
    "display.max_height_px",
    "display.max_refresh_hz",
    "display.live_width_px",
    "display.live_height_px",
    "display.live_refresh_hz",
];

/// The source of every labeled fact `s` publishes, keyed by Devices6
/// `section.key` (every key is in [`LABELED_KEYS`]).
///
/// A key is present exactly when its Devices6 section publishes it: a
/// distrusted UCSI reading is left out (never `negotiated`), as the `power`
/// section leaves it out.
pub fn sources_for(s: &DeviceSummary) -> BTreeMap<&'static str, Source> {
    let mut m = BTreeMap::new();
    identity(s, &mut m);
    link(s, &mut m);
    power(s, &mut m);
    cable(s, &mut m);
    network(s, &mut m);
    kernel(s, &mut m);
    battery(s, &mut m);
    display(s, &mut m);
    m
}

type Map = BTreeMap<&'static str, Source>;

/// Mirrors the Devices6 `identity` builder.
fn identity(s: &DeviceSummary, m: &mut Map) {
    match &s.vendor_db {
        Some(v) if !v.name.is_empty() => {
            let src = match v.source {
                VendorSource::Descriptor => Source::Descriptor,
                VendorSource::UsbIds | VendorSource::BuiltinTable => Source::Database,
                VendorSource::Kernel => Source::Kernel,
            };
            m.insert("identity.vendor", src);
        }
        _ if !s.vendor.is_empty() => {
            // No usable `vendor_db`: a USB entry's iManufacturer, or the
            // built-in VID table (Type-C partner identity).
            let from_descriptor = s
                .usb_device
                .as_ref()
                .is_some_and(|d| !d.manufacturer.is_empty() && d.manufacturer == s.vendor);
            let src = if from_descriptor {
                Source::Descriptor
            } else {
                Source::Database
            };
            m.insert("identity.vendor", src);
        }
        _ => {}
    }
    if s.usb_device.is_some() && !s.primary_driver.is_empty() {
        m.insert("identity.driver", Source::Kernel);
    }
    if let Some((_, db)) = s.properties.iter().find(|(k, _)| k == "product_db") {
        if !db.is_empty() {
            m.insert("identity.product_db", Source::Database);
        }
    }
}

/// Mirrors the Devices6 `link` builder.
fn link(s: &DeviceSummary, m: &mut Map) {
    if s.link_speed_mbps > 0 {
        m.insert("link.speed_mbps", Source::Negotiated);
    }
    if !s.usb_version.is_empty() {
        m.insert("link.usb_version", Source::Descriptor);
    }
    if let Some(a) = &s.data_rate {
        if a.capable_mbps > 0 {
            m.insert("link.capable_speed_mbps", Source::Descriptor);
        }
        if !a.capable_gen.is_empty() {
            m.insert("link.capable_gen", Source::Descriptor);
        }
        if a.functional_floor_mbps > 0 {
            m.insert("link.functional_floor_mbps", Source::Descriptor);
        }
    }
    if let Some((rx, tx)) = s
        .usb_device
        .as_ref()
        .and_then(|d| d.bos.as_ref())
        .and_then(|b| b.lane_counts())
    {
        if rx > 0 {
            m.insert("link.capable_rx_lanes", Source::Descriptor);
        }
        if tx > 0 {
            m.insert("link.capable_tx_lanes", Source::Descriptor);
        }
    }
}

/// Mirrors the Devices6 `power` builder, including its UCSI trust gate.
fn power(s: &DeviceSummary, m: &mut Map) {
    if let Some(port) = &s.typec_port {
        let live = s.live_power();
        let psy = port.power_supply.as_ref();
        let trusted = ucsi_contract_trust(s) == Some(true);
        if trusted
            && live.power_role == PowerRole::Sink
            && live.power_in_mw > 0
            && psy
                .and_then(|p| p.negotiated_power_mw())
                .and_then(|mw| u32::try_from(mw).ok())
                .is_some_and(|mw| mw > 0)
        {
            m.insert("power.requested_mw", Source::Negotiated);
        }
        if live.power_out_mw > 0 {
            m.insert("power.sourcing_mw", Source::Negotiated);
        }
        if live.contract_mw > 0 {
            m.insert("power.contract_mw", Source::Negotiated);
        }
        if let Some(psy) = psy.filter(|p| p.online && trusted) {
            if micro_to_milli(psy.voltage_now_uv).is_some() {
                m.insert("power.contract_mv", Source::Negotiated);
            }
            if micro_to_milli(psy.current_now_ua).is_some() {
                m.insert("power.requested_ma", Source::Negotiated);
            }
        }
        if let Some(pd) = s
            .power_delivery
            .as_ref()
            .filter(|pd| !pd.source_capabilities.is_empty())
        {
            if pd.max_source_power_mw > 0 && !s.is_sourcing() {
                m.insert("power.charger_max_mw", Source::ChargerClaim);
            }
            m.insert("power.pdos", Source::ChargerClaim);
        }
    } else if let Some(dev) = &s.usb_device {
        if dev.max_power_ma > 0 {
            m.insert("power.declared_max_ma", Source::Descriptor);
        }
    }
}

/// Mirrors the Devices6 `cable` builder.
fn cable(s: &DeviceSummary, m: &mut Map) {
    let Some(c) = &s.cable else {
        return;
    };
    let claim = Source::EmarkerClaim;
    if let Some(speed) = c.speed {
        m.insert("cable.speed", claim);
        if cable_speed_mbps(speed).is_some() {
            m.insert("cable.speed_mbps", claim);
        }
    }
    if let Some(current) = c.current_rating {
        m.insert("cable.current", claim);
        if cable_current_ma(current).is_some() {
            m.insert("cable.max_current_ma", claim);
        }
    }
    if c.max_watts > 0 {
        m.insert("cable.max_power_mw", claim);
    }
    if c.max_vbus_volts.is_some() {
        m.insert("cable.max_vbus_mv", claim);
    }
    if c.vdo_layout.is_some() {
        m.insert("cable.epr_capable", claim);
    }
    if c.vdo_plug.is_some() {
        m.insert("cable.plug_type", claim);
    }
    if c.latency_max_ns.is_some() {
        m.insert("cable.latency_max_ns", claim);
    }
    if c.is_active || c.is_passive {
        let src = match c.classification {
            Some(CableClassification::Emarker) | Some(CableClassification::LayoutContradiction) => {
                Source::EmarkerClaim
            }
            Some(CableClassification::Kernel) | None => Source::Kernel,
        };
        m.insert("cable.type", src);
    }
    if c.emarker_chip_vendor.is_some() {
        m.insert("cable.emarker_chip_vendor", Source::Database);
    } else if c.vendor_id != 0 {
        let name = match &c.vendor_db {
            Some(v) => v.name.as_str(),
            None => c.vendor_name.as_str(),
        };
        if !name.is_empty() && !vendor::is_hex_fallback(name) {
            m.insert("cable.vendor", Source::Database);
        }
    }
    if c.fingerprint_name.as_deref().is_some_and(|n| !n.is_empty()) {
        m.insert("cable.fingerprint_name", Source::Database);
    }
    if cable_identity(s).is_some() {
        m.insert("cable.vendor_id", claim);
        m.insert("cable.product_id", claim);
    }
}

/// Mirrors the Devices6 `network` builder.
fn network(s: &DeviceSummary, m: &mut Map) {
    let Some(n) = &s.network else {
        return;
    };
    if n.speed_mbps.is_some() {
        m.insert("network.speed_mbps", Source::Negotiated);
    }
    if n.duplex.as_deref().and_then(duplex_token).is_some() {
        m.insert("network.duplex", Source::Negotiated);
    }
    if n.carrier.is_some() {
        m.insert("network.carrier", Source::Negotiated);
    }
    if n.rx_errors.is_some() {
        m.insert("network.rx_errors_count", Source::Measured);
    }
    if n.tx_errors.is_some() {
        m.insert("network.tx_errors_count", Source::Measured);
    }
    if n.adapter_max_mbps.is_some() {
        m.insert("network.adapter_max_mbps", Source::Kernel);
    }
}

/// Mirrors the Devices6 `kernel` builder.
fn kernel(s: &DeviceSummary, m: &mut Map) {
    if s.usb_device.is_some() {
        m.insert("kernel.quirks", Source::Kernel);
        if s.fault.and_then(|f| f.over_current_count).is_some() {
            m.insert("kernel.over_current_count", Source::Kernel);
        }
    } else if s.typec_port.as_ref().is_some_and(|p| p.partner.is_some()) && s.fault.is_some() {
        m.insert("kernel.reenumeration_count", Source::Kernel);
    }
}

/// Mirrors the Devices6 `battery` builder.
fn battery(s: &DeviceSummary, m: &mut Map) {
    let Some(b) = &s.battery else {
        return;
    };
    if b.capacity_pct.is_some() {
        m.insert("battery.capacity_pct", Source::Measured);
    }
    if b.charge_end_threshold_pct.is_some() {
        m.insert("battery.charge_end_threshold_pct", Source::Kernel);
    }
    if b.charge_start_threshold_pct.is_some() {
        m.insert("battery.charge_start_threshold_pct", Source::Kernel);
    }
}

/// Mirrors the Devices6 `display` builder.
fn display(s: &DeviceSummary, m: &mut Map) {
    let Some(d) = &s.display else {
        return;
    };
    if d.pnp_id.is_some() {
        m.insert("display.pnp_id", Source::Descriptor);
    }
    if d.edid_version.is_some() {
        m.insert("display.edid_version", Source::Descriptor);
    }
    if d.top_mode.is_some() {
        m.insert("display.max_width_px", Source::Descriptor);
        m.insert("display.max_height_px", Source::Descriptor);
        m.insert("display.max_refresh_hz", Source::Descriptor);
    }
    if let LiveMode::Read { .. } = d.live {
        m.insert("display.live_width_px", Source::Negotiated);
        m.insert("display.live_height_px", Source::Negotiated);
        m.insert("display.live_refresh_hz", Source::Negotiated);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battery::BatteryState;
    use crate::cable::CableInfo;
    use crate::typec::TypeCPort;
    use crate::usb::UsbDevice;
    use crate::usbids::VendorName;

    fn port() -> DeviceSummary {
        DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None)
    }

    fn assert_labeled(m: &Map) {
        for key in m.keys() {
            assert!(LABELED_KEYS.contains(key), "{key} not in LABELED_KEYS");
        }
    }

    #[test]
    fn tokens_labels_and_display_follow_table_4_21() {
        let tokens: Vec<&str> = Source::ALL.iter().map(|s| s.wire_token()).collect();
        assert_eq!(
            tokens,
            [
                "emarker_claim",
                "charger_claim",
                "measured",
                "negotiated",
                "database",
                "kernel",
                "descriptor"
            ]
        );
        for s in Source::ALL {
            assert_eq!(s.label(), s.wire_token().replace('_', " "));
            assert_eq!(s.to_string(), s.wire_token());
        }
    }

    #[test]
    fn labeled_keys_are_unique() {
        let mut keys = LABELED_KEYS.to_vec();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), LABELED_KEYS.len());
    }

    #[test]
    fn a_bare_port_has_no_labeled_fact() {
        assert!(sources_for(&port()).is_empty());
    }

    #[test]
    fn a_cable_rating_is_an_emarker_claim() {
        let mut s = port();
        s.cable = Some(CableInfo {
            max_watts: 100,
            ..CableInfo::default()
        });
        let m = sources_for(&s);
        assert_labeled(&m);
        assert_eq!(m.get("cable.max_power_mw"), Some(&Source::EmarkerClaim));
    }

    #[test]
    fn the_vendor_source_follows_vendor_db() {
        let mut s = DeviceSummary::from_usb_device(&UsbDevice {
            vendor_id: 0x1d6b,
            ..UsbDevice::default()
        });
        s.vendor_db = Some(VendorName {
            name: "Linux Foundation".into(),
            source: VendorSource::UsbIds,
        });
        let m = sources_for(&s);
        assert_labeled(&m);
        assert_eq!(m.get("identity.vendor"), Some(&Source::Database));

        s.vendor_db = Some(VendorName {
            name: "ACME".into(),
            source: VendorSource::Descriptor,
        });
        let m = sources_for(&s);
        assert_labeled(&m);
        assert_eq!(m.get("identity.vendor"), Some(&Source::Descriptor));
    }

    #[test]
    fn battery_capacity_is_measured() {
        let mut s = port();
        s.battery = Some(BatteryState {
            name: "BAT0".into(),
            capacity_pct: Some(80),
            charge_end_threshold_pct: Some(80),
            ..BatteryState::default()
        });
        let m = sources_for(&s);
        assert_labeled(&m);
        assert_eq!(m.get("battery.capacity_pct"), Some(&Source::Measured));
        assert_eq!(
            m.get("battery.charge_end_threshold_pct"),
            Some(&Source::Kernel)
        );
    }
}
