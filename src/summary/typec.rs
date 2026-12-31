//! Type-C port summaries and their cable, partner and power helpers.
//! The active PDO is inferred from the port's online UCSI voltage (sysfs lists only advertised
//! PDOs). It is distrusted when the battery charges faster than that PDO supplies, or on vSafe5V
//! while a battery-powered sink is offered 9 V or more; only while this port can be the battery's
//! only feed, and for as long as the reading is unchanged.
//! Without USB PD there is no contract. `ucsi_contract_trust` is the one publish gate;
//! `distrusted_ucsi_reading` only feeds the latch.

use super::{BuildContext, Category, DeviceClass, DeviceSummary, PowerRole, PowerSummary, Status};
use crate::cable::CableInfo;
use crate::diagnostic::{ChargingDiagnostic, ChargingInputs};
use crate::pd::{
    decode_id_header, decode_ufp_vdo_highest_speed, partner_ufp_type, product_type_label,
    ProductType,
};
use crate::power::{PdoType, PowerDataObject, PowerDeliveryPort, PDO_MATCH_TOLERANCE_MV};
use crate::typec::{TypeCPort, TypeCPowerSupply};
use crate::usb::UsbDevice;
use crate::vendor;

/// vSafe5V in mV: the 5 V fixed PDO at object position 1, the contract a sink starts on.
const VSAFE5V_MV: u32 = 5_000;

/// Lowest top voltage (mV) counted as offering more than vSafe5V; a PPS APDO topping out below it
/// does not count (inferred).
const VSAFE5V_HIGHER_PDO_MIN_MV: u32 = 9_000;

fn pdo_top_voltage_mv(p: &PowerDataObject) -> u32 {
    match p.r#type {
        PdoType::Pps | PdoType::VariableSupply => p.voltage_mv.max(p.max_voltage_mv),
        _ => p.voltage_mv,
    }
}

fn power_contract_string(psy: &TypeCPowerSupply) -> Option<String> {
    let _mw = psy.negotiated_power_mw()?;
    let v_uv = psy.voltage_now_uv?;
    let i_ua = psy.current_now_ua?;
    let volts = v_uv as f64 / 1_000_000.0;
    let amps = i_ua as f64 / 1_000_000.0;
    Some(format!("{volts:.1}V @ {amps:.2}A"))
}

impl DeviceSummary {
    /// Summary of a [`TypeCPort`] without cross-device facts ([`Self::from_typec_port_in`] with an
    /// empty [`BuildContext`]).
    pub fn from_typec_port(
        port: &TypeCPort,
        pd: Option<PowerDeliveryPort>,
        cable_info: Option<CableInfo>,
        usb: Option<&UsbDevice>,
    ) -> DeviceSummary {
        Self::from_typec_port_in(port, pd, cable_info, usb, &BuildContext::default())
    }

    /// Like [`Self::from_typec_port`], reading cross-device facts from `ctx`; the caller resolves
    /// the PD port and USB device.
    pub fn from_typec_port_in(
        port: &TypeCPort,
        pd: Option<PowerDeliveryPort>,
        cable_info: Option<CableInfo>,
        usb: Option<&UsbDevice>,
        ctx: &BuildContext<'_>,
    ) -> DeviceSummary {
        let mut s = DeviceSummary {
            category: Category::TypeCPort,
            device_class: DeviceClass::Unknown,
            device_subclass: String::new(),
            status: Status::Empty,
            headline: format!("USB-C Port {}", port.port_number),
            subtitle: String::new(),
            icon: "plug".into(),
            vendor: String::new(),
            product: String::new(),
            vendor_id: 0,
            product_id: 0,
            primary_driver: String::new(),
            properties: Vec::new(),
            link_speed_mbps: 0,
            usb_version: String::new(),
            power: PowerSummary::default(),
            charging_diag: None,
            charging: None,
            // The BOS belongs to the USB device, which has its own entry.
            data_rate: None,
            battery: ctx.battery.cloned(),
            usb_device: None,
            typec_port: Some(port.clone()),
            power_delivery: pd,
            cable: cable_info,
            network: None,
            display: None,
            tb_router: None,
            data_link: ctx
                .topology
                .and_then(|t| crate::datalink::assess_port(port, t)),
            tb_route: ctx
                .topology
                .and_then(|t| t.router_for_typec(port))
                .map(|r| r.route.clone()),
            usb4_active: ctx.topology.and_then(|t| t.usb4_active(port)),
            trust: None,
            vendor_db: None,
            fault: None,
        };
        let cable_id = port.cable.as_ref().and_then(|k| k.identity.as_ref());
        if let (Some(c), Some(id)) = (s.cable.as_mut(), cable_id) {
            if c.vendor_id != 0 {
                c.vendor_db = ctx.vendor_name(c.vendor_id);
            }
            let xid = id.vdos.get(1).copied().filter(|&x| x != 0);
            c.fingerprint_name = ctx
                .names
                .and_then(|n| n.cable_fingerprint(id.vendor_id, id.product_id, xid))
                .map(str::to_string);
        }
        // After the data link that may prove it. A VID known to the system usb.ids counts as a
        // known vendor.
        if port.cable.is_some() {
            s.trust = s.cable.as_ref().map(|c| {
                crate::trust::grade(
                    port,
                    c,
                    s.data_link.as_ref(),
                    s.power_delivery.as_ref(),
                    |vid| ctx.vendor_name(vid).map(|v| v.name),
                )
            });
        }

        if !port.is_connected() {
            s.subtitle = "Nothing connected".into();
            return s;
        }
        s.status = Status::Connected;

        if let Some(partner) = &port.partner {
            if let Some((id, &vdo)) = partner
                .identity
                .as_ref()
                .and_then(|id| id.vdos.first().map(|v| (id, v)))
            {
                let hdr = decode_id_header(vdo);
                // A defined UFP type wins, else the DFP type (a charger reads "Power Brick"); a
                // type reserved on a partner counts as undefined.
                let product_type = hdr
                    .ufp_product_type
                    .map(partner_ufp_type)
                    .filter(|&t| t != ProductType::Other)
                    .or(hdr.dfp_product_type)
                    .unwrap_or(ProductType::Undefined);
                let product_label = product_type_label(product_type);
                let vendor_label = vendor::lookup(hdr.vendor_id);
                s.vendor_db = ctx.vendor_name(hdr.vendor_id);
                s.vendor_id = hdr.vendor_id;
                // Product VDO bits 31:16, paired with the ID Header VID.
                s.product_id = id.product_id;
                if vendor::is_hex_fallback(&vendor_label) {
                    s.subtitle = product_label.to_string();
                } else {
                    s.vendor = vendor_label.clone();
                    s.subtitle = format!("{vendor_label} — {product_label}");
                }
            } else if let Some(d) = usb {
                // Without identity (a PD 2.0 phone skipping Discover Identity), use the USB
                // strings.
                let mfr_ne = !d.manufacturer.is_empty();
                let prd_ne = !d.product.is_empty();
                if mfr_ne && prd_ne {
                    s.subtitle = format!("{} {}", d.manufacturer, d.product);
                } else if prd_ne {
                    s.subtitle = d.product.clone();
                } else if mfr_ne {
                    s.subtitle = d.manufacturer.clone();
                } else {
                    s.subtitle = "Device connected".into();
                }
            } else {
                s.subtitle = "Device connected".into();
            }
        }

        let data = port.current_data_role();
        let power_role_str = port.current_power_role();
        // Without USB PD the UCSI supply reads the Type-C current level (or a 100 mA placeholder),
        // never an RDO.
        let typec_current = port.typec_current();
        if !data.is_empty() {
            s.properties.push(("data_role".into(), data));
        }
        if !port.power_op_mode.is_empty() {
            s.properties
                .push(("power_mode".into(), port.power_op_mode.clone()));
        }

        // No reverse `typec_port` property on the USB entry: it has no port context.
        if let Some(d) = usb {
            s.properties
                .push(("usb_device".into(), format!("usb:{}", d.bus_port)));
        }

        // Live PD contract — only when actually online, and only with PD.
        if let Some(psy) = &s.typec_port.as_ref().unwrap().power_supply {
            if psy.online && typec_current.is_none() {
                if let Some(c) = power_contract_string(psy) {
                    s.properties.push(("pd_contract".into(), c));
                }
            }
        }

        if !port.pd_revision.is_empty() {
            s.properties
                .push(("pd_revision".into(), port.pd_revision.clone()));
        }
        if !port.orientation.is_empty() && port.orientation != "unknown" {
            s.properties
                .push(("plug_orientation".into(), port.orientation.clone()));
        }

        // SVIDs 0xFF01 (DisplayPort), 0x8087 (Thunderbolt 3): the active key when the mode is
        // entered, else the `*_advertised` one, never both for one SVID.
        if let Some(partner) = &port.partner {
            let flags: [(u16, &str, &str); 2] = [
                (0xFF01, "transport.dp_altmode", "transport.dp_advertised"),
                (0x8087, "transport.tb", "transport.tb_advertised"),
            ];
            for (svid, active_key, advertised_key) in flags {
                let mut modes = partner.altmodes.iter().filter(|a| a.svid == svid);
                let advertised = modes.clone().next().is_some();
                if modes.any(|a| a.active) {
                    s.properties.push((active_key.into(), "true".into()));
                } else if advertised {
                    s.properties.push((advertised_key.into(), "true".into()));
                }
            }
            // Only from an entered, configured DP altmode; the pin token even when the pin has no
            // lane count.
            let entered = partner
                .altmodes
                .iter()
                .find_map(|a| a.dp_entered_pin().map(|pin| (a, pin)));
            if let Some((dp, pin)) = entered {
                if let Some(lanes) = dp.dp_lanes() {
                    s.properties
                        .push(("transport.dp_lanes".into(), lanes.to_string()));
                }
                s.properties.push((
                    "transport.dp_pin_assignment".into(),
                    crate::typec::dp_pin_token(pin).into(),
                ));
            }
        }

        if let Some(c) = &s.cable {
            if let Some(speed) = c.speed {
                s.properties.push((
                    "cable_speed".into(),
                    crate::pd::cable_speed_label(speed).into(),
                ));
            }
            if let Some(curr) = c.current_rating {
                s.properties.push((
                    "cable_max_current".into(),
                    crate::pd::cable_current_label(curr).into(),
                ));
            }
            if c.max_watts > 0 {
                s.properties
                    .push(("cable_max_power".into(), format!("{}W", c.max_watts)));
            }
            if c.is_active {
                s.properties.push(("cable_type".into(), "active".into()));
            } else if c.is_passive {
                s.properties.push(("cable_type".into(), "passive".into()));
            }
            // A VPD answering on SOP' is a device on the cable path, not a cable: no speed, current
            // or power properties.
            if c.vpd.is_some() {
                s.properties.push(("cable.vpd".into(), "true".into()));
            }
            if !c.vendor_name.is_empty() && !vendor::is_hex_fallback(&c.vendor_name) {
                s.properties
                    .push(("cable_vendor".into(), c.vendor_name.clone()));
            }
            if c.trust.zero_vid {
                s.properties
                    .push(("cable.trust.zero_vid".into(), "true".into()));
            }
            if c.trust.vid_unknown {
                s.properties
                    .push(("cable.trust.vid_unknown".into(), "true".into()));
            }
            if c.trust.reserved_bits_set {
                s.properties
                    .push(("cable.trust.reserved_bits".into(), "true".into()));
            }
            // Name each reserved encoding, so consumers see why a rating reads Reserved.
            if !c.decode_warnings.is_empty() {
                let labels: Vec<String> = c
                    .decode_warnings
                    .iter()
                    .map(|&w| crate::pd::cable_decode_warning_label(w))
                    .collect();
                s.properties
                    .push(("cable.decode_warning".into(), labels.join(", ")));
            }
        }

        // A cable rated below the partner's UFP VDO1 speed caps the link. A property only, not a
        // charging diagnostic; a slow link alone does not implicate the cable.
        if let (Some(partner), Some(cable_speed)) = (
            &port.partner,
            s.cable
                .as_ref()
                .and_then(|c| c.speed)
                .filter(|sp| !matches!(sp, crate::pd::CableSpeed::Reserved(_))),
        ) {
            let partner_speed = partner
                .identity
                .as_ref()
                .filter(|id| {
                    id.vdos.first().is_some_and(|&hdr| {
                        matches!(
                            decode_id_header(hdr).ufp_product_type,
                            Some(ProductType::Hub | ProductType::Peripheral)
                        )
                    })
                })
                .and_then(|id| id.vdos.get(3))
                .and_then(|&vdo1| decode_ufp_vdo_highest_speed(vdo1));
            if partner_speed.is_some_and(|ps| cable_speed < ps) {
                s.properties.push((
                    "cable.data_speed_limit".into(),
                    crate::pd::cable_speed_label(cable_speed).into(),
                ));
            }
        }

        // sysfs lists advertised PDOs, not the contracted one, so infer it from the live UCSI
        // voltage.
        let mut ucsi_reading_distrusted = false;
        if let (Some(pd_port), Some(psy)) = (s.power_delivery.as_mut(), port.power_supply.as_ref())
        {
            if psy.online && typec_current.is_none() {
                if let Some(uv) = psy.voltage_now_uv {
                    if uv > 0 {
                        let live_mv = (uv / 1000) as u32;
                        if let Some(i) = pd_port.infer_active_source_pdo(live_mv) {
                            // A battery charging faster than the PDO can supply proves the voltage
                            // wrong (a Lenovo reads 5 V while taking 29 W from a 65 W charger), and
                            // UCSI may keep reporting vSafe5V after the sink moved up.
                            // Latched while the reading is unchanged, so a tapering battery does
                            // not flip the contract; only while this port can be the battery's only
                            // feed (`Mains` doesn't count: an ACPI AC adapter reads online for a
                            // USB-C charger too).
                            let matched = &pd_port.source_capabilities[i];
                            let on_vsafe5v = i == 0
                                && matches!(matched.r#type, PdoType::FixedSupply)
                                && matched.voltage_mv.abs_diff(VSAFE5V_MV)
                                    <= PDO_MATCH_TOLERANCE_MV;
                            let offers_more = pd_port
                                .source_capabilities
                                .iter()
                                .any(|p| pdo_top_voltage_mv(p) >= VSAFE5V_HIGHER_PDO_MIN_MV);
                            let battery_sink = ctx.battery.is_some()
                                && !power_role_str.eq_ignore_ascii_case("source");
                            let vsafe5v_unconfirmed = on_vsafe5v && offers_more && battery_sink;
                            let inferred_mw = matched.power_mw;
                            let charge_mw = ctx.battery.and_then(|b| b.charge_power_mw);
                            let other_feed = ctx.online_feeds.iter().any(|n| *n != psy.name);
                            let beyond_charger =
                                charge_mw.is_some_and(|mw| mw > pd_port.max_source_power_mw);
                            let sole_feed = !other_feed && !beyond_charger;
                            let proven_wrong = charge_mw.is_some_and(|mw| mw > inferred_mw);
                            let latched =
                                ctx.ucsi_distrusted.contains(&(port.port_number, live_mv));
                            if sole_feed && (proven_wrong || latched || vsafe5v_unconfirmed) {
                                for p in pd_port.source_capabilities.iter_mut() {
                                    p.is_active = false;
                                }
                                pd_port.active_source_pdo_index = None;
                                ucsi_reading_distrusted = true;
                            }
                        }
                    }
                }
            }
        }
        if ucsi_reading_distrusted {
            // The live "PD contract" is the same wrong reading.
            s.properties.retain(|(k, _)| k != "pd_contract");
        }

        // UCSI operating power: the sink's requested ceiling, not a measurement. Read from the
        // port's own supply since many laptops link no PD node; non-zero only while sinking, so the
        // power role attributes it.
        let requested_mw = port
            .power_supply
            .as_ref()
            .filter(|_| !ucsi_reading_distrusted && typec_current.is_none())
            .and_then(|psy| psy.negotiated_power_mw())
            .filter(|&mw| mw > 0)
            .map(|mw| mw as u32);

        // RDO operating current in mA; exactly 3 A against a larger PDO suggests a cable without an
        // e-marker.
        let requested_ma = port
            .power_supply
            .as_ref()
            .filter(|_| typec_current.is_none())
            .and_then(|psy| psy.current_now_ua)
            .filter(|&ua| ua > 0)
            .map(|ua| (ua / 1000) as u32)
            .unwrap_or(0);

        let mut sink_power_mw: u32 = 0;
        let mut source_power_mw: u32 = 0;
        let mut contract_mw: u32 = 0;
        if let Some(pd_port) = &s.power_delivery {
            if !pd_port.source_capabilities.is_empty() {
                let max_w = pd_port.max_source_power_mw / 1000;
                s.properties
                    .push(("charger_max".into(), format!("{max_w}W")));
                s.status = Status::Charging;
                // `contract_mw` stays 0 unless a contract was inferred; the advertised maximum is
                // only a display fallback.
                let active_pdo = pd_port
                    .source_capabilities
                    .iter()
                    .find(|p| p.is_active && typec_current.is_none());
                let active_pdo_mw = active_pdo.map(|p| p.power_mw);
                let active_ma = active_pdo.map(|p| p.current_ma).unwrap_or(0);
                contract_mw = active_pdo_mw.unwrap_or(0);
                if typec_current.is_none() {
                    sink_power_mw = active_pdo_mw.unwrap_or(pd_port.max_source_power_mw);
                }

                // Means "not visible", never "missing": some UCSI firmwares expose no cable node.
                // Needs an active PDO above 3 A and a request at the 3 A default, the same bounds
                // as `ChargingDiagnostic::evaluate`, so property and verdict agree.
                if port.partner.is_some()
                    && active_ma > 3_100
                    && s.cable.as_ref().and_then(|c| c.current_rating).is_none()
                    && (2_900..=3_100).contains(&requested_ma)
                {
                    s.properties
                        .push(("cable.no_emarker".into(), "true".into()));
                }
            }
            // Without a contract the verdict would quote the charger's
            // maximum ("Charging at up to 65W") for a port that gets 7.5 W.
            if typec_current.is_none() {
                s.charging_diag = ChargingDiagnostic::evaluate(
                    pd_port,
                    s.cable.as_ref(),
                    requested_mw.unwrap_or(0),
                    requested_ma,
                );
            }
        }

        // Without USB PD the Type-C current level is the only inbound figure; the port still counts
        // as a charger port for the battery rules.
        let sinking = !power_role_str.eq_ignore_ascii_case("source");
        if let Some(level) = typec_current {
            let online = port.power_supply.as_ref().is_some_and(|p| p.online);
            if sinking && (online || s.status == Status::Charging) {
                sink_power_mw = level.power_mw().unwrap_or(0);
                s.status = Status::Charging;
            }
        }

        if !sinking && sink_power_mw == 0 {
            // UCSI seldom reports the outbound direction, so this is usually 0 and the role flag
            // carries it.
            source_power_mw = requested_mw.unwrap_or(0);
            s.status = Status::Sourcing;
        } else if let Some(mw) = requested_mw {
            // The requested operating power is more specific than the PDO estimate, which stays in
            // `contract_mw`.
            sink_power_mw = mw;
            s.status = Status::Charging;
        }

        // Speaks only while this port sinks: a dual-role partner publishes source PDOs while this
        // laptop powers it. Without a contract the battery rules decide alone.
        let charging = ChargingDiagnostic::evaluate_with_battery(&ChargingInputs {
            pd_port: s
                .power_delivery
                .as_ref()
                .filter(|_| sinking && typec_current.is_none()),
            cable: s.cable.as_ref(),
            requested_mw: requested_mw.unwrap_or(0),
            requested_ma,
            battery: ctx.battery,
            port_has_charger: s.status == Status::Charging && sinking,
            on_battery_pending: ctx.on_battery_pending,
            // Both signals, never Mains alone: this port's UCSI supply is
            // online and every published Mains supply is offline.
            mains_offline: ctx.mains_online == Some(false)
                && port.power_supply.as_ref().is_some_and(|p| p.online),
        });
        s.charging = charging;

        let role = if sink_power_mw > 0 {
            PowerRole::Sink
        } else if source_power_mw > 0 {
            PowerRole::Source
        } else {
            match port.port_type.as_str() {
                "dual" | "drp" => PowerRole::DualRole,
                "source" => PowerRole::Source,
                "sink" => PowerRole::Sink,
                _ => match power_role_str.to_ascii_lowercase().as_str() {
                    "source" => PowerRole::Source,
                    "sink" => PowerRole::Sink,
                    _ => PowerRole::Unknown,
                },
            }
        };

        s.power = PowerSummary {
            power_in_mw: sink_power_mw,
            power_out_mw: source_power_mw,
            contract_mw,
            power_role: role,
        };

        s
    }
}

/// The cable's SOP' identity, when its VDOs were read.
pub(crate) fn cable_identity(s: &DeviceSummary) -> Option<&crate::typec::TypeCIdentity> {
    s.typec_port
        .as_ref()?
        .cable
        .as_ref()?
        .identity
        .as_ref()
        .filter(|id| !id.vdos.is_empty())
}

/// The single publish gate for the UCSI contract values: `None` without USB PD (no contract), else
/// whether the reading is trusted.
pub(crate) fn ucsi_contract_trust(s: &DeviceSummary) -> Option<bool> {
    if s.typec_port.as_ref()?.typec_current().is_some() {
        return None;
    }
    Some(distrusted_ucsi_reading(s).is_none())
}

/// (port number, mV) of a distrusted UCSI reading, `None` without USB PD. Feeds only the latch
/// ([`BuildContext::ucsi_distrusted`]); publishing goes through [`ucsi_contract_trust`].
pub(crate) fn distrusted_ucsi_reading(s: &DeviceSummary) -> Option<(i32, u32)> {
    let port = s.typec_port.as_ref()?;
    if port.typec_current().is_some() {
        return None;
    }
    let psy = port.power_supply.as_ref().filter(|p| p.online)?;
    let uv = psy.voltage_now_uv.filter(|&uv| uv > 0)?;
    let pd = s.power_delivery.as_ref()?;
    if pd.active_source_pdo_index.is_some() {
        return None;
    }
    let live_mv = (uv / 1000) as u32;
    pd.clone().infer_active_source_pdo(live_mv)?;
    Some((port.port_number, live_mv))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Transport keys a Type-C port with these `(svid, active)` partner
    /// altmodes produces, in push order.
    fn transport_keys_for(altmodes: &[(u16, bool)]) -> Vec<String> {
        use crate::typec::{TypeCAltMode, TypeCPartner};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner {
                altmodes: altmodes
                    .iter()
                    .map(|&(svid, active)| TypeCAltMode {
                        svid,
                        mode: 1,
                        active,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, None, None);
        s.properties
            .iter()
            .filter(|(k, _)| k.starts_with("transport."))
            .inspect(|(_, v)| assert_eq!(v, "true"))
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// A sinking port in `power_operation_mode` `mode` whose UCSI supply
    /// reads 5 V × 0.1 A, without a PD node.
    fn non_pd_port(mode: &str) -> DeviceSummary {
        use crate::typec::TypeCPartner;
        let port = TypeCPort {
            port_number: 1,
            power_role: "source [sink]".into(),
            power_op_mode: mode.into(),
            partner: Some(TypeCPartner::default()),
            power_supply: Some(TypeCPowerSupply {
                online: true,
                voltage_now_uv: Some(5_000_000),
                current_now_ua: Some(100_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        DeviceSummary::from_typec_port(&port, None, None, None)
    }

    #[test]
    fn a_non_pd_port_has_no_contract_and_states_its_current_level() {
        for (mode, mw) in [("default", 0), ("1.5A", 7_500), ("3.0A", 15_000)] {
            let s = non_pd_port(mode);
            assert!(
                !s.properties.iter().any(|(k, _)| k == "pd_contract"),
                "{mode}"
            );
            assert_eq!(s.power.power_in_mw, mw, "{mode}");
            assert_eq!(s.power.contract_mw, 0, "{mode}");
            assert_eq!(s.status, Status::Charging, "{mode}");
            assert_eq!(ucsi_contract_trust(&s), None, "{mode}");
        }
        // With USB PD the same reading is a contract, and trusted.
        let s = non_pd_port("usb_power_delivery");
        assert!(s.properties.iter().any(|(k, _)| k == "pd_contract"));
        assert_eq!(s.power.power_in_mw, 500);
        assert_eq!(ucsi_contract_trust(&s), Some(true));
    }

    /// A PD node with the port still on the Type-C current level: 5 V there is no contract, so
    /// never latched.
    #[test]
    fn a_reading_without_a_contract_is_never_latched() {
        use crate::typec::TypeCPartner;
        let fixed = |index: u32, mv: u32, ma: u32| PowerDataObject {
            r#type: PdoType::FixedSupply,
            voltage_mv: mv,
            current_ma: ma,
            power_mw: mv * ma / 1000,
            index,
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![fixed(1, 5_000, 3_000), fixed(2, 20_000, 3_250)],
            max_source_power_mw: 65_000,
            ..Default::default()
        };
        let battery = crate::battery::BatteryState::default();
        let ctx = BuildContext::default().with_battery(Some(&battery));
        let summary = |mode: &str| {
            let port = TypeCPort {
                port_number: 1,
                power_role: "source [sink]".into(),
                power_op_mode: mode.into(),
                partner: Some(TypeCPartner::default()),
                power_supply: Some(TypeCPowerSupply {
                    online: true,
                    voltage_now_uv: Some(5_000_000),
                    current_now_ua: Some(3_000_000),
                    ..Default::default()
                }),
                ..Default::default()
            };
            DeviceSummary::from_typec_port_in(&port, Some(pd.clone()), None, None, &ctx)
        };
        let s = summary("1.5A");
        assert_eq!(s.power.power_in_mw, 7_500);
        assert_eq!(distrusted_ucsi_reading(&s), None);
        // Under PD the same reading is the unconfirmed vSafe5V contract.
        let s = summary("usb_power_delivery");
        assert_eq!(distrusted_ucsi_reading(&s), Some((1, 5_000)));
    }

    #[test]
    fn transport_dp_and_tb_from_partner_altmodes() {
        // DP entered, TB only advertised: the inactive TB mode must not
        // claim the active key.
        assert_eq!(
            transport_keys_for(&[(0xFF01, true), (0x8087, false)]),
            vec!["transport.dp_altmode", "transport.tb_advertised"]
        );
    }

    #[test]
    fn transport_tb_active_only_pushes_active_key() {
        assert_eq!(transport_keys_for(&[(0x8087, true)]), vec!["transport.tb"]);
    }

    #[test]
    fn transport_any_active_entry_wins_for_its_svid() {
        assert_eq!(
            transport_keys_for(&[(0xFF01, false), (0xFF01, true)]),
            vec!["transport.dp_altmode"]
        );
    }

    #[test]
    fn transport_dp_inactive_only_is_advertised() {
        assert_eq!(
            transport_keys_for(&[(0xFF01, false)]),
            vec!["transport.dp_advertised"]
        );
    }

    #[test]
    fn transport_no_altmodes_pushes_no_altmode_key() {
        assert!(transport_keys_for(&[]).is_empty());
        // Unknown SVIDs map to nothing either.
        assert!(transport_keys_for(&[(0x1234, true)]).is_empty());
    }

    /// Transport properties of a port whose only partner altmode is one DP
    /// mode with these facts.
    fn dp_transport_props(active: bool, pin: &str, configuration: &str) -> Vec<(String, String)> {
        use crate::typec::{TypeCAltMode, TypeCPartner};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner {
                altmodes: vec![TypeCAltMode {
                    svid: 0xFF01,
                    mode: 1,
                    active,
                    dp_pin_assignment: Some(pin.into()),
                    dp_configuration: Some(configuration.into()),
                    dp_hpd: Some(true),
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        DeviceSummary::from_typec_port(&port, None, None, None)
            .properties
            .into_iter()
            .filter(|(k, _)| k.starts_with("transport."))
            .collect()
    }

    #[test]
    fn transport_dp_lanes_for_entered_pin_d() {
        let kv = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(
            dp_transport_props(true, "D", "source"),
            vec![
                kv("transport.dp_altmode", "true"),
                kv("transport.dp_lanes", "2"),
                kv("transport.dp_pin_assignment", "d"),
            ]
        );
    }

    #[test]
    fn transport_dp_lanes_absent_when_advertised_or_unconfigured() {
        let keys = |props: Vec<(String, String)>| -> Vec<String> {
            props.into_iter().map(|(k, _)| k).collect()
        };
        assert_eq!(
            keys(dp_transport_props(false, "D", "source")),
            vec!["transport.dp_advertised"]
        );
        assert_eq!(
            keys(dp_transport_props(true, "C", "USB")),
            vec!["transport.dp_altmode"]
        );
    }

    #[test]
    fn empty_typec_port_is_disconnected() {
        let port = TypeCPort {
            port_number: 1,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, None, None);
        assert_eq!(s.headline, "USB-C Port 1");
        assert_eq!(s.subtitle, "Nothing connected");
        assert_eq!(s.status, Status::Empty);
        assert_eq!(s.power.power_role, PowerRole::Unknown);
    }

    #[test]
    fn live_ucsi_power_reported_without_linked_pd_port() {
        // A sinking port with only the online `ucsi-source-psy` (no PD node) must still report its
        // 15 W inbound.
        let port = TypeCPort {
            port_number: 1,
            data_role: "host [device]".into(),
            power_role: "source [sink]".into(),
            partner: Some(crate::typec::TypeCPartner::default()),
            power_supply: Some(TypeCPowerSupply {
                online: true,
                voltage_now_uv: Some(5_000_000),
                current_now_ua: Some(3_000_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, None, None);
        assert_eq!(s.power.power_role, PowerRole::Sink);
        assert_eq!(s.power.power_in_mw, 15_000);
        assert_eq!(s.power.power_out_mw, 0);
        assert_eq!(s.status, Status::Charging);
    }

    #[test]
    fn charging_status_when_pd_source_present() {
        use crate::power::{PdoType, PowerDataObject};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(crate::typec::TypeCPartner::default()),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![PowerDataObject {
                r#type: PdoType::FixedSupply,
                voltage_mv: 20_000,
                current_ma: 5_000,
                power_mw: 100_000,
                is_active: true,
                ..Default::default()
            }],
            max_source_power_mw: 100_000,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, Some(pd), None, None);
        assert_eq!(s.status, Status::Charging);
        assert!(s
            .properties
            .iter()
            .any(|(k, v)| k == "charger_max" && v == "100W"));
        assert!(s.charging_diag.is_some());
        assert_eq!(s.power.power_role, PowerRole::Sink);
        assert_eq!(s.power.power_in_mw, 100_000);
        assert_eq!(s.power.power_out_mw, 0);
    }

    #[test]
    fn sink_limited_laptop_reports_request_and_contract_separately() {
        // A 65 W contract with only 0.75 A requested (battery charge-limited): `power_in` carries
        // 15 W, `contract_mw` 65 W, and the sink is blamed, not the cable.
        use crate::power::{PdoType, PowerDataObject};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(crate::typec::TypeCPartner::default()),
            power_supply: Some(TypeCPowerSupply {
                online: true,
                voltage_now_uv: Some(20_000_000), // selected PDO voltage
                current_now_ua: Some(750_000),    // RDO operating current
                ..Default::default()
            }),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![PowerDataObject {
                r#type: PdoType::FixedSupply,
                voltage_mv: 20_000,
                current_ma: 3_250,
                power_mw: 65_000,
                index: 1,
                ..Default::default()
            }],
            max_source_power_mw: 65_000,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, Some(pd), None, None);
        assert_eq!(s.status, Status::Charging);
        assert_eq!(s.power.power_in_mw, 15_000);
        assert_eq!(s.power.contract_mw, 65_000);
        let diag = s.charging_diag.as_ref().unwrap();
        assert_eq!(diag.bottleneck, crate::diagnostic::Bottleneck::SinkLimit);
        assert!(!diag.is_warning);
    }

    #[test]
    fn power_contract_string_renders_volts_amps() {
        let psy = TypeCPowerSupply {
            online: true,
            voltage_now_uv: Some(9_000_000),
            current_now_ua: Some(2_000_000),
            ..Default::default()
        };
        let label = power_contract_string(&psy).unwrap();
        assert!(label.contains("9.0V"));
        assert!(label.contains("2.00A"));
    }

    #[test]
    fn active_pdo_inferred_from_live_ucsi_voltage() {
        // sysfs publishes every PDO with is_active=false; the UCSI `voltage_now` says which is
        // contracted.
        use crate::power::{PdoType, PowerDataObject};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(crate::typec::TypeCPartner::default()),
            power_supply: Some(TypeCPowerSupply {
                online: true,
                voltage_now_uv: Some(20_000_000), // 20.0V live
                current_now_ua: Some(4_500_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![
                PowerDataObject {
                    r#type: PdoType::FixedSupply,
                    voltage_mv: 5_000,
                    current_ma: 3_000,
                    power_mw: 15_000,
                    is_active: false,
                    index: 1,
                    ..Default::default()
                },
                PowerDataObject {
                    r#type: PdoType::FixedSupply,
                    voltage_mv: 9_000,
                    current_ma: 3_000,
                    power_mw: 27_000,
                    is_active: false,
                    index: 2,
                    ..Default::default()
                },
                PowerDataObject {
                    r#type: PdoType::FixedSupply,
                    voltage_mv: 20_000,
                    current_ma: 5_000,
                    power_mw: 100_000,
                    is_active: false,
                    index: 3,
                    ..Default::default()
                },
            ],
            max_source_power_mw: 100_000,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, Some(pd), None, None);
        let pd_out = s.power_delivery.as_ref().unwrap();
        assert!(!pd_out.source_capabilities[0].is_active);
        assert!(!pd_out.source_capabilities[1].is_active);
        assert!(
            pd_out.source_capabilities[2].is_active,
            "20V PDO should be active"
        );
        assert_eq!(pd_out.active_source_pdo_index, Some(3));
    }

    #[test]
    fn active_pdo_inference_skipped_when_no_power_supply() {
        // No UCSI psy: `is_active` stays as advertised.
        use crate::power::{PdoType, PowerDataObject};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(crate::typec::TypeCPartner::default()),
            power_supply: None,
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![PowerDataObject {
                r#type: PdoType::FixedSupply,
                voltage_mv: 5_000,
                is_active: false,
                ..Default::default()
            }],
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, Some(pd), None, None);
        assert!(!s.power_delivery.as_ref().unwrap().source_capabilities[0].is_active);
    }

    fn peripheral_partner_with_ufp_vdo(vdo1: u32) -> crate::typec::TypeCPartner {
        // ID Header: Peripheral UFP product type; vdos in spec order with
        // vdos[3] = product_type_vdo1 (the UFP VDO1).
        crate::typec::TypeCPartner {
            identity: Some(crate::typec::TypeCIdentity {
                vendor_id: 0x05AC,
                product_id: 0,
                vdos: vec![(2u32 << 27) | 0x05AC, 0, 0, vdo1],
            }),
            ..Default::default()
        }
    }

    #[test]
    fn cable_data_speed_limit_fires_when_cable_slower_than_partner() {
        use crate::pd::CableSpeed;
        // Gen 2 peripheral behind a USB 2.0-only e-marked cable.
        let gen2_ufp_vdo = (0b011u32 << 29) | 2;
        let port = TypeCPort {
            port_number: 0,
            partner: Some(peripheral_partner_with_ufp_vdo(gen2_ufp_vdo)),
            ..Default::default()
        };
        let cable = CableInfo {
            speed: Some(CableSpeed::Usb20),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(cable), None);
        assert!(s
            .properties
            .iter()
            .any(|(k, v)| k == "cable.data_speed_limit" && v == "USB 2.0"));
    }

    #[test]
    fn cable_data_speed_limit_silent_when_cable_matches_partner() {
        use crate::pd::CableSpeed;
        let gen2_ufp_vdo = (0b011u32 << 29) | 2;
        let port = TypeCPort {
            port_number: 0,
            partner: Some(peripheral_partner_with_ufp_vdo(gen2_ufp_vdo)),
            ..Default::default()
        };
        let cable = CableInfo {
            speed: Some(CableSpeed::Usb32Gen2),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(cable), None);
        assert!(!s
            .properties
            .iter()
            .any(|(k, _)| k == "cable.data_speed_limit"));
    }

    #[test]
    fn cable_data_speed_limit_silent_for_pd20_partner() {
        use crate::pd::CableSpeed;
        // PD 2.0 identity: no UFP VDO — the reader pads vdos[3] with 0.
        let port = TypeCPort {
            port_number: 0,
            partner: Some(peripheral_partner_with_ufp_vdo(0)),
            ..Default::default()
        };
        let cable = CableInfo {
            speed: Some(CableSpeed::Usb20),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(cable), None);
        assert!(!s
            .properties
            .iter()
            .any(|(k, _)| k == "cable.data_speed_limit"));
    }

    /// A reserved cable speed takes no part in the comparison; sorted below the real speeds it
    /// would be named as the limit.
    #[test]
    fn reserved_cable_speed_never_limits_data() {
        use crate::pd::CableSpeed;
        for ufp_speed in 0u32..=4 {
            let ufp_vdo = (0b011u32 << 29) | ufp_speed;
            for n in 0u8..=7 {
                let port = TypeCPort {
                    port_number: 0,
                    partner: Some(peripheral_partner_with_ufp_vdo(ufp_vdo)),
                    ..Default::default()
                };
                let cable = CableInfo {
                    speed: Some(CableSpeed::Reserved(n)),
                    ..Default::default()
                };
                let usb = UsbDevice {
                    speed: 480,
                    ..Default::default()
                };
                let s = DeviceSummary::from_typec_port(&port, None, Some(cable), Some(&usb));
                assert!(
                    !s.properties
                        .iter()
                        .any(|(k, _)| k == "cable.data_speed_limit"),
                    "Reserved({n}) vs UFP speed {ufp_speed}"
                );
            }
        }
    }

    #[test]
    fn cable_decode_warning_joins_labels() {
        use crate::pd::{CableCurrent, CableDecodeWarning, CableSpeed};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(crate::typec::TypeCPartner::default()),
            ..Default::default()
        };
        let dirty = CableInfo {
            speed: Some(CableSpeed::Reserved(5)),
            current_rating: Some(CableCurrent::Reserved(3)),
            decode_warnings: vec![
                CableDecodeWarning::ReservedSpeed(5),
                CableDecodeWarning::ReservedCurrent(3),
            ],
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(dirty), None);
        let warnings: Vec<_> = s
            .properties
            .iter()
            .filter(|(k, _)| k == "cable.decode_warning")
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(
            warnings,
            vec!["reserved speed value 5, reserved current value 3"]
        );

        let clean = CableInfo {
            speed: Some(CableSpeed::Usb32Gen2),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(clean), None);
        assert!(!s
            .properties
            .iter()
            .any(|(k, _)| k == "cable.decode_warning"));
    }

    #[test]
    fn vpd_cable_pushes_vpd_flag_and_no_ratings() {
        use crate::typec::{TypeCCable, TypeCIdentity};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(crate::typec::TypeCPartner::default()),
            ..Default::default()
        };
        let vpd = CableInfo::from_typec_cable(&TypeCCable {
            r#type: "passive".into(),
            identity: Some(TypeCIdentity {
                vendor_id: 0x05AC,
                product_id: 0,
                vdos: vec![(6 << 27) | 0x05AC, 0, 0, 0x1200_451F],
            }),
            ..Default::default()
        });
        let s = DeviceSummary::from_typec_port(&port, None, Some(vpd), None);
        let keys: Vec<_> = s.properties.iter().map(|(k, _)| k.as_str()).collect();
        assert!(keys.contains(&"cable.vpd"), "{keys:?}");
        for absent in ["cable_speed", "cable_max_current", "cable_max_power"] {
            assert!(!keys.contains(&absent), "{absent} in {keys:?}");
        }
    }

    #[test]
    fn cable_speed_limit_fires_with_vdo_gen2_partner_usb2_cable_negotiated_480() {
        use crate::pd::CableSpeed;
        // Gen2 partner, USB 2.0 cable, 480 Mbps link: property present.
        let gen2_ufp_vdo = (0b011u32 << 29) | 2;
        let port = TypeCPort {
            port_number: 0,
            partner: Some(peripheral_partner_with_ufp_vdo(gen2_ufp_vdo)),
            ..Default::default()
        };
        let cable = CableInfo {
            speed: Some(CableSpeed::Usb20),
            ..Default::default()
        };
        let usb = UsbDevice {
            bus_port: "2-2".into(),
            speed: 480,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(cable), Some(&usb));
        assert!(
            s.properties
                .iter()
                .any(|(k, v)| k == "cable.data_speed_limit" && v == "USB 2.0"),
            "expected cable.data_speed_limit=USB 2.0"
        );
    }

    #[test]
    fn cable_speed_limit_absent_when_cable_matches_gen2_partner_negotiated_10000() {
        use crate::pd::CableSpeed;
        // VDO Gen2 partner + Gen2 cable + negotiated 10000 → absent.
        let gen2_ufp_vdo = (0b011u32 << 29) | 2;
        let port = TypeCPort {
            port_number: 0,
            partner: Some(peripheral_partner_with_ufp_vdo(gen2_ufp_vdo)),
            ..Default::default()
        };
        let cable = CableInfo {
            speed: Some(CableSpeed::Usb32Gen2),
            ..Default::default()
        };
        let usb = UsbDevice {
            bus_port: "2-2".into(),
            speed: 10000,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(cable), Some(&usb));
        assert!(
            !s.properties
                .iter()
                .any(|(k, _)| k == "cable.data_speed_limit"),
            "cable.data_speed_limit must be absent"
        );
    }

    #[test]
    fn cable_speed_limit_absent_for_no_vdo_partner_with_negotiated_480_usb2_cable() {
        use crate::pd::CableSpeed;
        // No-VDO partner, USB 2.0 cable, 480 Mbps: absent (the link speed alone must not trigger).
        let port = TypeCPort {
            port_number: 0,
            // No identity → partner_speed will be None
            partner: Some(crate::typec::TypeCPartner::default()),
            ..Default::default()
        };
        let cable = CableInfo {
            speed: Some(CableSpeed::Usb20),
            ..Default::default()
        };
        let usb = UsbDevice {
            bus_port: "2-2".into(),
            speed: 480,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(cable), Some(&usb));
        assert!(
            !s.properties
                .iter()
                .any(|(k, _)| k == "cable.data_speed_limit"),
            "negotiated-only must not trigger cable.data_speed_limit"
        );
    }

    #[test]
    fn cable_speed_limit_present_via_vdo_even_when_negotiated_exceeds_cable() {
        use crate::pd::CableSpeed;
        // A link above the e-marker rating is ignored; the property stays.
        let gen2_ufp_vdo = (0b011u32 << 29) | 2;
        let port = TypeCPort {
            port_number: 0,
            partner: Some(peripheral_partner_with_ufp_vdo(gen2_ufp_vdo)),
            ..Default::default()
        };
        let cable = CableInfo {
            speed: Some(CableSpeed::Usb20),
            ..Default::default()
        };
        let usb = UsbDevice {
            bus_port: "2-2".into(),
            speed: 10000,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(cable), Some(&usb));
        assert!(
            s.properties
                .iter()
                .any(|(k, v)| k == "cable.data_speed_limit" && v == "USB 2.0"),
            "must still fire even when negotiated exceeds cable speed"
        );
    }

    #[test]
    fn cable_no_emarker_property_fires_for_big_charger_without_cable_node() {
        // A 65 W charger, no cable node, RDO current pinned at 3 A: the hint must surface.
        use crate::power::{PdoType, PowerDataObject};
        let port = TypeCPort {
            port_number: 1,
            partner: Some(crate::typec::TypeCPartner::default()),
            power_supply: Some(TypeCPowerSupply {
                online: true,
                voltage_now_uv: Some(20_000_000),
                current_now_ua: Some(3_000_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![PowerDataObject {
                r#type: PdoType::FixedSupply,
                voltage_mv: 20_000,
                current_ma: 3_250,
                power_mw: 65_000,
                is_active: true,
                ..Default::default()
            }],
            max_source_power_mw: 65_000,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, Some(pd), None, None);
        assert!(s
            .properties
            .iter()
            .any(|(k, v)| k == "cable.no_emarker" && v == "true"));
    }

    #[test]
    fn cable_no_emarker_property_silent_for_3a_only_charger() {
        // The 5 V/3 A PDO is marked active so the 3 A limit, not a missing active PDO, keeps the
        // hint quiet.
        use crate::power::{PdoType, PowerDataObject};
        let port = TypeCPort {
            port_number: 1,
            partner: Some(crate::typec::TypeCPartner::default()),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![PowerDataObject {
                r#type: PdoType::FixedSupply,
                voltage_mv: 5_000,
                current_ma: 3_000,
                power_mw: 15_000,
                is_active: true,
                ..Default::default()
            }],
            max_source_power_mw: 15_000,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, Some(pd), None, None);
        assert!(!s.properties.iter().any(|(k, _)| k == "cable.no_emarker"));
    }

    #[test]
    fn cable_no_emarker_property_silent_when_emarker_rating_present() {
        use crate::pd::CableCurrent;
        use crate::power::{PdoType, PowerDataObject};
        let port = TypeCPort {
            port_number: 1,
            partner: Some(crate::typec::TypeCPartner::default()),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![PowerDataObject {
                r#type: PdoType::FixedSupply,
                voltage_mv: 20_000,
                current_ma: 5_000,
                power_mw: 100_000,
                ..Default::default()
            }],
            max_source_power_mw: 100_000,
            ..Default::default()
        };
        let cable = CableInfo {
            current_rating: Some(CableCurrent::FiveAmp),
            max_watts: 100,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, Some(pd), Some(cable), None);
        assert!(!s.properties.iter().any(|(k, _)| k == "cable.no_emarker"));
    }

    #[test]
    fn cable_no_emarker_property_absent_when_5a_contract_negotiated() {
        // A PPM that never answers GET_CABLE_PROPERTY registers no cable node: a live 5 A contract,
        // only legal over an e-marked cable, must not raise the hint.
        use crate::power::{PdoType, PowerDataObject};
        let port = TypeCPort {
            port_number: 1,
            partner: Some(crate::typec::TypeCPartner::default()),
            power_supply: Some(TypeCPowerSupply {
                online: true,
                voltage_now_uv: Some(20_000_000),
                current_now_ua: Some(5_000_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![PowerDataObject {
                r#type: PdoType::FixedSupply,
                voltage_mv: 20_000,
                current_ma: 5_000,
                power_mw: 100_000,
                is_active: true,
                ..Default::default()
            }],
            max_source_power_mw: 100_000,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, Some(pd), None, None);
        assert!(
            !s.properties.iter().any(|(k, _)| k == "cable.no_emarker"),
            "a negotiated 5A contract proves an e-marked cable — the hint must not fire"
        );
        // Pin the property and the bottleneck verdict to agree.
        assert!(
            s.charging_diag.as_ref().map(|d| &d.bottleneck)
                != Some(&crate::diagnostic::Bottleneck::CableNoEMarker),
            "the diagnostic must not blame a missing e-marker either"
        );
    }

    #[test]
    fn cable_no_emarker_property_absent_when_active_pdo_is_3a() {
        // The 20 V/5 A PDO is only advertised; the active 9 V/3 A one says nothing about the cable,
        // so no hint.
        use crate::power::{PdoType, PowerDataObject};
        let port = TypeCPort {
            port_number: 1,
            partner: Some(crate::typec::TypeCPartner::default()),
            power_supply: Some(TypeCPowerSupply {
                online: true,
                voltage_now_uv: Some(9_000_000),
                current_now_ua: Some(3_000_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![
                PowerDataObject {
                    r#type: PdoType::FixedSupply,
                    voltage_mv: 9_000,
                    current_ma: 3_000,
                    power_mw: 27_000,
                    is_active: true,
                    ..Default::default()
                },
                PowerDataObject {
                    r#type: PdoType::FixedSupply,
                    voltage_mv: 20_000,
                    current_ma: 5_000,
                    power_mw: 100_000,
                    ..Default::default()
                },
            ],
            max_source_power_mw: 100_000,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, Some(pd), None, None);
        assert!(
            !s.properties.iter().any(|(k, _)| k == "cable.no_emarker"),
            "the device is drawing what its own active 3A PDO offers — that is \
             not evidence of a 3A cable pin, so the hint must not fire"
        );
        // Pin the property and the bottleneck verdict to agree.
        assert!(
            s.charging_diag.as_ref().map(|d| &d.bottleneck)
                != Some(&crate::diagnostic::Bottleneck::CableNoEMarker),
            "the diagnostic must not blame a missing e-marker either"
        );
    }

    #[test]
    fn cable_properties_appear() {
        use crate::pd::{CableCurrent, CableSpeed};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(crate::typec::TypeCPartner::default()),
            ..Default::default()
        };
        let cable = CableInfo {
            cable_type: "passive".into(),
            speed: Some(CableSpeed::Usb32Gen2),
            current_rating: Some(CableCurrent::FiveAmp),
            max_watts: 100,
            is_passive: true,
            vendor_name: "Apple".into(),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(cable), None);
        let p: std::collections::HashMap<_, _> = s
            .properties
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert!(p
            .get("cable_speed")
            .is_some_and(|v| v.contains("3.2 Gen 2")));
        assert_eq!(p.get("cable_max_current").copied(), Some("5A"));
        assert_eq!(p.get("cable_max_power").copied(), Some("100W"));
        assert_eq!(p.get("cable_type").copied(), Some("passive"));
        assert_eq!(p.get("cable_vendor").copied(), Some("Apple"));
    }

    fn pixel_usb_device() -> UsbDevice {
        UsbDevice {
            bus_port: "2-2".into(),
            vendor_id: 0x18D1,
            product_id: 0x4EE7,
            product: "Pixel 7".into(),
            manufacturer: String::new(),
            speed: 10000,
            ..Default::default()
        }
    }

    fn partner_no_identity() -> crate::typec::TypeCPartner {
        crate::typec::TypeCPartner {
            usb_name: "2-2".into(),
            ..Default::default()
        }
    }

    #[test]
    fn usb_device_subtitle_when_no_identity() {
        // Partner with no identity VDO + USB device → subtitle is the product string.
        let port = TypeCPort {
            port_number: 0,
            partner: Some(partner_no_identity()),
            ..Default::default()
        };
        let usb = pixel_usb_device();
        let s = DeviceSummary::from_typec_port(&port, None, None, Some(&usb));
        assert_eq!(s.subtitle, "Pixel 7");
        let p: std::collections::HashMap<_, _> = s
            .properties
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(p.get("usb_device").copied(), Some("usb:2-2"));
    }

    #[test]
    fn identity_vdo_wins_over_usb_string() {
        // Partner with identity VDO (Hub) + a USB device → subtitle stays
        // the identity label; usb_device property still present.
        use crate::typec::TypeCIdentity;
        // Hub (UFP product type 1 in bits 29:27), VID 0x05AC (Apple).
        let id_header_vdo: u32 = (1 << 27) | 0x05AC;
        let identity = TypeCIdentity {
            vendor_id: 0x05AC,
            product_id: 0,
            vdos: vec![id_header_vdo],
        };
        let port = TypeCPort {
            port_number: 0,
            partner: Some(crate::typec::TypeCPartner {
                usb_name: "2-2".into(),
                identity: Some(identity),
                ..Default::default()
            }),
            ..Default::default()
        };
        let usb = pixel_usb_device();
        let s = DeviceSummary::from_typec_port(&port, None, None, Some(&usb));
        // Identity wins — subtitle is not "Pixel 7".
        assert_ne!(s.subtitle, "Pixel 7");
        assert!(!s.subtitle.is_empty());
        // usb_device property still present.
        assert!(s
            .properties
            .iter()
            .any(|(k, v)| k == "usb_device" && v == "usb:2-2"));
    }

    fn subtitle_for_id_header(id_header_vdo: u32) -> String {
        use crate::typec::TypeCIdentity;
        let port = TypeCPort {
            port_number: 0,
            partner: Some(crate::typec::TypeCPartner {
                identity: Some(TypeCIdentity {
                    vendor_id: (id_header_vdo & 0xFFFF) as u16,
                    product_id: 0,
                    vdos: vec![id_header_vdo],
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        DeviceSummary::from_typec_port(&port, None, None, None).subtitle
    }

    #[test]
    fn power_brick_subtitle_falls_back_to_dfp_type() {
        // UFP field 0 (undefined), DFP field 3 (power brick), Apple VID.
        assert_eq!(
            subtitle_for_id_header((3 << 23) | 0x05AC),
            "Apple — Power Brick"
        );
        // DFP field 2 is a host.
        assert_eq!(
            subtitle_for_id_header((2 << 23) | 0x05AC),
            "Apple — USB Host"
        );
    }

    #[test]
    fn partner_subtitle_reads_the_ufp_type_as_a_partner() {
        for (ufp, dfp, expected) in [
            // Type 3 is a power sink device on a partner, not a cable.
            (3, 0, "Apple — Power Sink Device"),
            // Type 4 is reserved there: the DFP type counts, if any.
            (4, 3, "Apple — Power Brick"),
            (4, 0, "Apple — Unknown"),
        ] {
            let vdo = (ufp << 27) | (dfp << 23) | 0x05AC;
            assert_eq!(subtitle_for_id_header(vdo), expected, "{ufp} {dfp}");
        }
    }

    #[test]
    fn typec_summary_carries_partner_vid_and_pid() {
        use crate::typec::{TypeCIdentity, TypeCPartner};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner {
                identity: Some(TypeCIdentity {
                    vendor_id: 0x05AC,
                    product_id: 0x12A8,
                    vdos: vec![(2 << 23) | 0x05AC, 0, 0x12A8_0001],
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, None, None);
        assert_eq!(s.vendor_id, 0x05AC);
        assert_eq!(s.product_id, 0x12A8);
    }

    #[test]
    fn defined_ufp_type_wins_over_dfp_type() {
        // UFP field 2 (peripheral) and DFP field 3 (power brick).
        assert_eq!(
            subtitle_for_id_header((2 << 27) | (3 << 23) | 0x05AC),
            "Apple — USB Peripheral"
        );
        // Neither field defined: Unknown.
        assert_eq!(subtitle_for_id_header(0x05AC), "Apple — Unknown");
        // A reserved UFP value falls through to the DFP type.
        assert_eq!(
            subtitle_for_id_header((7 << 27) | (3 << 23) | 0x05AC),
            "Apple — Power Brick"
        );
        // The precedence needs no `Undefined` filter: an unrecognized
        // field decodes as `None` in either role.
        for bits in 0..8u32 {
            let hdr = decode_id_header((bits << 27) | (bits << 23));
            assert_ne!(hdr.ufp_product_type, Some(ProductType::Undefined));
            assert_ne!(hdr.dfp_product_type, Some(ProductType::Undefined));
        }
    }

    #[test]
    fn no_usb_device_falls_back_to_device_connected() {
        // Partner with empty usb_name / usb = None → subtitle "Device connected".
        let port = TypeCPort {
            port_number: 0,
            partner: Some(crate::typec::TypeCPartner::default()),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, None, None);
        assert_eq!(s.subtitle, "Device connected");
        assert!(!s.properties.iter().any(|(k, _)| k == "usb_device"));
    }

    #[test]
    fn manufacturer_and_product_both_set_combined_with_space() {
        let port = TypeCPort {
            port_number: 0,
            partner: Some(partner_no_identity()),
            ..Default::default()
        };
        let usb = UsbDevice {
            bus_port: "2-2".into(),
            product: "Pixel 7".into(),
            manufacturer: "Google".into(),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, None, Some(&usb));
        assert_eq!(s.subtitle, "Google Pixel 7");
    }
}
