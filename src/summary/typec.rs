//! Type-C port summaries: [`DeviceSummary::from_typec_port`] and the
//! cable, partner and power helpers only it uses.
//!
//! # Trusting the UCSI contract
//!
//! sysfs lists the PDOs a charger advertises, not the one in use, so the
//! active PDO is inferred from the voltage of the port's online UCSI supply.
//! That reading can be wrong. It is distrusted, and the active PDO left
//! unknown, for one of two reasons:
//!
//! - the battery charges faster than the inferred PDO can supply, which
//!   proves the reading wrong;
//! - it sits on vSafe5V while the charger offers 9 V or more to a
//!   battery-powered sink: UCSI firmware can keep reporting the initial 5 V
//!   contract after the sink moved on.
//!
//! Both hold only while this port can be the battery's only feed. A
//! distrusted reading stays distrusted while it reads the same and no other
//! feed appears; otherwise a battery tapering near full would flip the
//! contract on every refresh.
//!
//! A port without USB PD (`power_operation_mode` default, 1.5A or 3.0A) has
//! no contract at all, so nothing contract-shaped is published for it.
//!
//! `ucsi_contract_trust` is the one publish gate: the Devices6 `power`
//! section, the `sources` labels and the verdict facts all ask it.
//! `distrusted_ucsi_reading` only feeds the latch, through
//! [`BuildContext::ucsi_distrusted`].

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

/// The vSafe5V voltage in mV: the 5 V fixed PDO every PD source puts at
/// object position 1, and the contract a sink starts on.
const VSAFE5V_MV: u32 = 5_000;

/// The lowest top voltage (mV) of a source PDO that counts as offering more
/// than vSafe5V: 9 V, the next standard fixed PD voltage. A PPS APDO that
/// tops out below it (3.3-5.9 V) does not count (inferred).
const VSAFE5V_HIGHER_PDO_MIN_MV: u32 = 9_000;

/// A source PDO's top voltage in mV: a fixed or battery PDO's voltage, the
/// larger of the two bounds of a PPS or variable PDO.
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
    /// Map a negotiated USB link speed in Mbps to a comparable
    /// [`crate::pd::CableSpeed`] tier.
    ///
    /// Thresholds mirror the single-lane Gbps buckets encoded by
    /// `cable_speed_max_gbps`. Returns `None` for `0` (unknown — never
    /// trigger on unknown speed).
    fn negotiated_cable_speed(mbps: u32) -> Option<crate::pd::CableSpeed> {
        use crate::pd::CableSpeed;
        match mbps {
            0 => None,
            1..=4999 => Some(CableSpeed::Usb20),
            5000..=9999 => Some(CableSpeed::Usb32Gen1),
            10000..=19999 => Some(CableSpeed::Usb32Gen2),
            20000..=39999 => Some(CableSpeed::Usb4Gen3),
            _ => Some(CableSpeed::Usb4Gen4),
        }
    }

    /// Build a summary for a [`TypeCPort`], optionally enriched with the
    /// companion PD port, cable view, and the correlated USB device (matched
    /// via the partner's USB child node).
    ///
    /// Context-free: equivalent to [`Self::from_typec_port_in`] with an
    /// empty [`BuildContext`].
    pub fn from_typec_port(
        port: &TypeCPort,
        pd: Option<PowerDeliveryPort>,
        cable_info: Option<CableInfo>,
        usb: Option<&UsbDevice>,
    ) -> DeviceSummary {
        Self::from_typec_port_in(port, pd, cable_info, usb, &BuildContext::default())
    }

    /// Build a summary for a [`TypeCPort`] like [`Self::from_typec_port`],
    /// reading cross-device facts from `ctx`. The joins themselves (PD
    /// port, USB device) are resolved by the caller, normally through
    /// [`crate::topology::Topology::pd_for_typec`] and
    /// [`crate::topology::Topology::usb_for_typec`].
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
            // Type-C port entries carry no data-rate assessment: the BOS
            // belongs to the enumerated USB device, which gets its own
            // summary entry (correlated via the `usb_device` property).
            data_rate: None,
            // Every port carries the system battery, connected or not.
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
            trust: None,
            vendor_db: None,
            fault: None,
        };
        // The cable vendor through the name databases (LINK-07) and its
        // name from the user's fingerprints file (LINK-08).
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
        // Graded once, after the data link it may be proven by (D-15). A
        // VID known to the system usb.ids counts as a known vendor (D-14).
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
                // Precedence 1: identity VDO label — wins when present.
                let hdr = decode_id_header(vdo);
                // Inferred UX decision: a defined UFP product type wins;
                // otherwise fall back to the DFP type, so a charger partner
                // reads "Apple — Power Brick" instead of "Apple — Unknown".
                // Both decoders yield `None`, never `Undefined`, for an
                // unrecognized type; a type reserved on a partner counts as
                // undefined too.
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
                // The PID pairs with the ID Header VID: Product VDO bits
                // 31:16 (see `sysfs::typec::read_identity`).
                s.product_id = id.product_id;
                if vendor::is_hex_fallback(&vendor_label) {
                    s.subtitle = product_label.to_string();
                } else {
                    s.vendor = vendor_label.clone();
                    s.subtitle = format!("{vendor_label} — {product_label}");
                }
            } else if let Some(d) = usb {
                // Precedence 2: USB product string — the no-identity enrichment
                // path (e.g. a PD 2.0 phone that skips Discover Identity).
                // Prefer "{manufacturer} {product}" when both are present;
                // fall back to whichever is non-empty; final fall-through to
                // "Device connected" when both are empty.
                let mfr_ne = !d.manufacturer.is_empty();
                let prd_ne = !d.product.is_empty();
                if mfr_ne && prd_ne {
                    s.subtitle = format!("{} {}", d.manufacturer, d.product);
                } else if prd_ne {
                    s.subtitle = d.product.clone();
                } else if mfr_ne {
                    s.subtitle = d.manufacturer.clone();
                } else {
                    // Precedence 3: both USB strings empty — final fallback.
                    s.subtitle = "Device connected".into();
                }
            } else {
                // Precedence 3: no identity VDO and no USB device — final fallback.
                s.subtitle = "Device connected".into();
            }
        }

        let data = port.current_data_role();
        let power_role_str = port.current_power_role();
        // A port without USB PD (`power_operation_mode` default, 1.5A or
        // 3.0A) has no contract: its UCSI supply reads the Type-C current
        // level, or a 100 mA placeholder at default power, never an RDO.
        let typec_current = port.typec_current();
        if !data.is_empty() {
            s.properties.push(("data_role".into(), data));
        }
        if !port.power_op_mode.is_empty() {
            s.properties
                .push(("power_mode".into(), port.power_op_mode.clone()));
        }

        // Cross-reference to the correlated USB device using the stable-id
        // form `usb:<bus_port>` (matches the daemon id convention in
        // src/dbus.rs: `usb:<bus_port>`), so a UI can resolve the linked
        // entry by id. Reverse link (a `typec_port` property on the USB
        // entry) is omitted — `from_usb_device` has no port context, and
        // threading it is not cheap; the forward cross-ref is sufficient.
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

        // Transport flags from partner altmodes. SVIDs:
        //   0xFF01 — VESA DisplayPort
        //   0x8087 — Intel Thunderbolt 3
        // Tri-state per SVID: the active key (`transport.dp_altmode` /
        // `transport.tb`) when the kernel reports the mode entered, else the
        // `*_advertised` key when the partner only offers it, else nothing.
        // [inferred] `*_advertised` means "advertised but not entered", never
        // both keys for one SVID; consumers asking "does it support DP" OR
        // the two keys.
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
            // DisplayPort lanes (LINK-09): only from an entered, configured
            // DP altmode; the pin token also when the pin has no lane count.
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
            // A VPD answered on SOP': a device on the cable path, not a
            // cable. Its speed/current/power properties are absent above.
            if c.vpd.is_some() {
                s.properties.push(("cable.vpd".into(), "true".into()));
            }
            if !c.vendor_name.is_empty() && !vendor::is_hex_fallback(&c.vendor_name) {
                s.properties
                    .push(("cable_vendor".into(), c.vendor_name.clone()));
            }
            // Trust signals: push only the flags that fire — UI consumers
            // render badges per key, clean cables stay quiet.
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
            // Reserved speed/current encodings: one value-bearing warning
            // naming each, so consumers see why the rating reads Reserved.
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

        // Cable-vs-device data-speed cross-check: a Hub/Peripheral
        // partner's UFP VDO1 advertises its highest USB speed; when the
        // e-marked cable is rated below it, the cable caps the link.
        // Capability property only — ChargingDiagnostic and
        // CapabilityDegraded stay charging-only.
        //
        // Two triggers (either fires the property, deduped):
        //   (a) VDO trigger: partner_speed is Some(ps) AND cable_speed < ps.
        //   (b) Negotiated-speed refinement: (a) is true AND negotiated <=
        //       cable_speed — i.e. the link did not exceed the cable's rating,
        //       confirming the cable is the observed bottleneck. Trigger (b)
        //       is a confidence refinement of (a); both require cable_speed < ps.
        //
        // A negotiated speed alone is NOT a trigger: the link speed is the
        // lesser of device + host-port capability, so without the partner's
        // *advertised* capability there is no evidence the cable is implicated.
        // Specifically this guards the Pixel-7 case (no identity VDO) from
        // spuriously flagging the cable.
        //
        // A reserved cable speed is not a speed: the derived `Ord` puts it
        // above USB4, so it is filtered out before any comparison and never
        // named as the limit.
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
            // Trigger (a): VDO-based — cable rated below partner advertised speed.
            // Trigger (b): negotiated-speed refinement — partner_speed Some(ps)
            // AND cable_speed < ps AND negotiated <= cable_speed. The extra
            // `negotiated <= cable_speed` clause confirms the link did not exceed
            // the cable's rating; it guards against emitting on inconsistent data
            // (e.g. a 10 Gbps negotiated link behind a USB 2.0 cable).
            //
            // Both triggers share the base condition `cable_speed < ps`, so (b)
            // is always a strict subset of (a). Emitting on (a) covers both;
            // (b) never independently fires. Negotiated-only is NOT a trigger:
            // the link speed reflects the lesser of device + host-port capability;
            // without the partner's *advertised* speed there is no evidence the
            // cable is implicated. This guards the Pixel-7 no-identity case.
            let negotiated = usb
                .map(|d| d.speed)
                .and_then(DeviceSummary::negotiated_cable_speed);
            let vdo_trigger = partner_speed.is_some_and(|ps| cable_speed < ps);
            // (b) adds a confidence check but does not suppress (a).
            let negotiated_confirms = negotiated.is_some_and(|n| n <= cable_speed) && vdo_trigger;
            if vdo_trigger || negotiated_confirms {
                s.properties.push((
                    "cable.data_speed_limit".into(),
                    crate::pd::cable_speed_label(cable_speed).into(),
                ));
            }
        }

        // Infer the active PDO from the live UCSI voltage. sysfs only
        // publishes which PDOs are *advertised*, not which one is
        // contracted — so without this pass `is_active` is always `false`
        // against real hardware and `active_pdo_index` resolves to `-1`.
        //
        // `ucsi_reading_distrusted` is set when the battery proves that
        // reading wrong, or when it is an unconfirmed vSafe5V reading
        // (below).
        let mut ucsi_reading_distrusted = false;
        if let (Some(pd_port), Some(psy)) = (s.power_delivery.as_mut(), port.power_supply.as_ref())
        {
            if psy.online {
                if let Some(uv) = psy.voltage_now_uv {
                    if uv > 0 {
                        let live_mv = (uv / 1000) as u32;
                        if let Some(i) = pd_port.infer_active_source_pdo(live_mv) {
                            // The reading is distrusted, and the active PDO
                            // unknown, for one of two reasons.
                            //
                            // Physical-impossibility check, not a measurement
                            // of the contract: a battery charging faster than
                            // the inferred PDO can supply means the UCSI
                            // voltage is wrong (seen on a Lenovo reading 5 V
                            // while its battery took 29 W from a 65 W
                            // charger).
                            //
                            // Unconfirmed vSafe5V: UCSI firmware can keep
                            // reporting the initial vSafe5V contract (5 V,
                            // object position 1) after the sink moved to a
                            // higher PDO (the same Lenovo reads 5 V x 3 A at
                            // its 80 % charge limit on a 65 W PPS charger,
                            // when no charging battery contradicts it). A
                            // battery-powered sink offered 9 V or more does
                            // not settle on 5 V, so that reading is not
                            // taken as the contract. A 5 V-only charger, a
                            // PPS APDO topping out below 9 V, a sink without
                            // a battery, or a port sourcing power keeps it.
                            //
                            // A reading distrusted for either reason stays
                            // wrong while it
                            // reads the same (`ctx.ucsi_distrusted`, filled
                            // from the previous refresh): otherwise a battery
                            // tapering through the PDO's power near full
                            // would flip the contract, and every change
                            // signal with it, on each refresh.
                            //
                            // Both reasons hold only while this port can
                            // be the battery's only feed: no other online supply
                            // besides `Mains` (`ctx.online_feeds`; an ACPI AC
                            // adapter reads online for a USB-C charger too),
                            // and no more charge power than this charger
                            // offers at all, which only another feed (a
                            // barrel adapter) explains. With a second feed a
                            // deliberate 5 V contract is plausible too. Once
                            // that fails, a latched reading is judged on its
                            // own again, so the latch drops.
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

        // UCSI operating power (`voltage_now × current_now`). NOT a
        // measurement — the kernel derives both values from the negotiated
        // contract (selected PDO voltage × RDO operating current), so this
        // is the draw ceiling the sink requested. Crucially it is published
        // on the `ucsi-source-psy` power-supply, which is attached to the
        // Type-C port directly — it does NOT require a `source-capabilities`
        // directory or a linked `usb_power_delivery` node, and on many
        // laptops the kernel exposes neither (the `pdN` device carries no
        // `parent_port`, so it never pairs with a port). Reading it off
        // `port.power_supply` rather than gating it behind `s.power_delivery`
        // is what makes a live contract show up — e.g. a phone sourcing
        // 5V @ 3A into the port, where the only evidence is the online PSY.
        // That PSY reads non-zero only while the partner is actively sourcing
        // (i.e. we are the sink), so attribute it by the power role.
        // A distrusted UCSI voltage makes this product unknown as well, and
        // a port without USB PD has no RDO to read.
        let requested_mw = port
            .power_supply
            .as_ref()
            .filter(|_| !ucsi_reading_distrusted && typec_current.is_none())
            .and_then(|psy| psy.negotiated_power_mw())
            .filter(|&mw| mw > 0)
            .map(|mw| mw as u32);

        // RDO operating current in mA — the second half of the UCSI
        // operating point. Feeds the no-e-marker 3A heuristic: a request
        // pinned at exactly 3A against a >3A PDO is the signature of a
        // cable without an e-marker (3A by spec).
        let requested_ma = port
            .power_supply
            .as_ref()
            .filter(|_| typec_current.is_none())
            .and_then(|psy| psy.current_now_ua)
            .filter(|&ua| ua > 0)
            .map(|ua| (ua / 1000) as u32)
            .unwrap_or(0);

        // PD source advertisement → sinking power (we're being charged).
        let mut sink_power_mw: u32 = 0;
        let mut source_power_mw: u32 = 0;
        let mut contract_mw: u32 = 0;
        if let Some(pd_port) = &s.power_delivery {
            if !pd_port.source_capabilities.is_empty() {
                let max_w = pd_port.max_source_power_mw / 1000;
                s.properties
                    .push(("charger_max".into(), format!("{max_w}W")));
                s.status = Status::Charging;
                // Active PDO ⇒ what the contract allows. Fall back to the
                // advertised max for the display figure only — contract_mw
                // stays 0 unless a contract was actually inferred.
                let active_pdo = pd_port.source_capabilities.iter().find(|p| p.is_active);
                let active_pdo_mw = active_pdo.map(|p| p.power_mw);
                let active_ma = active_pdo.map(|p| p.current_ma).unwrap_or(0);
                contract_mw = active_pdo_mw.unwrap_or(0);
                sink_power_mw = active_pdo_mw.unwrap_or(pd_port.max_source_power_mw);

                // No e-marker visible while the *selected* PDO offers more
                // than 3A: the cable may silently pin the contract at the
                // spec's 3A default. Soft hint — some UCSI firmwares never
                // populate cable nodes at all, so this means "not visible",
                // never "missing".
                //
                // The charger-side basis is the ACTIVE PDO's current, not
                // the largest figure anywhere in the caps. A 5A PDO that is
                // merely advertised and never negotiated says nothing about
                // the cable: a device on a 9V/3A contract is drawing exactly
                // what it asked for, from a PDO a plain 3A cable carries
                // perfectly well.
                //
                // The absent rating likewise cannot carry the hint on its
                // own: a PPM that does not answer GET_CABLE_PROPERTY leaves
                // `current_rating` permanently `None`, and the hint would
                // fire on every big charger — including a port running a
                // live 20V/5A contract that is itself only legal over a 5A
                // e-marked cable. So we also require positive evidence: the
                // RDO operating current sitting at the spec's 3A default. An
                // unknown request (`0`) or a higher one is not evidence of a
                // non-e-marked cable.
                //
                // Both the charger-side threshold and the requested-current
                // bounds are held byte-identical to
                // `ChargingDiagnostic::evaluate` on purpose, so this property
                // and the `CableNoEMarker` bottleneck verdict cannot disagree
                // on either axis. Accepted consequence of that identity: a
                // port where the kernel marks no PDO active yields 0 here and
                // therefore never raises the hint. `evaluate` has always
                // behaved exactly that way; aligning with it is the point.
                if port.partner.is_some()
                    && active_ma > 3_100
                    && s.cable.as_ref().and_then(|c| c.current_rating).is_none()
                    && (2_900..=3_100).contains(&requested_ma)
                {
                    s.properties
                        .push(("cable.no_emarker".into(), "true".into()));
                }
            }
            s.charging_diag = ChargingDiagnostic::evaluate(
                pd_port,
                s.cable.as_ref(),
                requested_mw.unwrap_or(0),
                requested_ma,
            );
        }

        // A port without USB PD sinking from an online UCSI supply: the
        // Type-C current level is the only inbound figure (none at USB
        // default power). The port still counts as a charger port for the
        // battery rules.
        if let Some(level) = typec_current {
            let online = port.power_supply.as_ref().is_some_and(|p| p.online);
            if online && !power_role_str.eq_ignore_ascii_case("source") && sink_power_mw == 0 {
                sink_power_mw = level.power_mw().unwrap_or(0);
                s.status = Status::Charging;
            }
        }

        if power_role_str.eq_ignore_ascii_case("source") && sink_power_mw == 0 {
            // We're the source: power flows out. UCSI seldom reports the
            // outbound direction, so this is usually 0 and the role flag carries.
            source_power_mw = requested_mw.unwrap_or(0);
            s.status = Status::Sourcing;
        } else if let Some(mw) = requested_mw {
            // Sink with a live contract: the requested operating power is the
            // most specific inbound figure we have — it overrides the PDO
            // estimate above (which is what the contract *allows*, kept
            // separately in `contract_mw`).
            sink_power_mw = mw;
            s.status = Status::Charging;
        }

        // The battery-aware verdict for the CLI and Devices6, once the status
        // is final. `charging_diag` above stays the frozen Devices5 value.
        //
        // The battery rules speak for this port only while it sinks. The
        // status reads `Charging` whenever the partner publishes source
        // capabilities, and a dual-role partner (a phone, a power bank) does
        // that while this laptop powers it: on battery, that must not read
        // as "Charger connected but running on battery".
        let sinking = !power_role_str.eq_ignore_ascii_case("source");
        let charging = ChargingDiagnostic::evaluate_with_battery(&ChargingInputs {
            pd_port: s.power_delivery.as_ref(),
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

/// Whether the UCSI contract reading of a Type-C summary may be published:
/// the single publish gate for the Devices6 `power` contract keys, their
/// `sources` labels and the `charging` verdict's request facts.
///
/// `None` when the port runs without USB PD ([`TypeCPort::typec_current`]):
/// there is no contract, so nothing contract-shaped is published, not even
/// an untrusted mark. Otherwise `Some(true)` for a trusted reading and
/// `Some(false)` for one [`distrusted_ucsi_reading`] rejects.
pub(crate) fn ucsi_contract_trust(s: &DeviceSummary) -> Option<bool> {
    if s.typec_port.as_ref()?.typec_current().is_some() {
        return None;
    }
    Some(distrusted_ucsi_reading(s).is_none())
}

/// The (port number, UCSI voltage in mV) of a Type-C summary whose UCSI
/// voltage reading was distrusted: the reading points at a source PDO, yet
/// the summary carries no active PDO, because the battery charged faster
/// than that PDO can supply, or because it is an unconfirmed vSafe5V
/// reading (5 V while the charger offers 9 V or more to a battery-powered
/// sink). `None` for any other summary.
///
/// The latch feed only: the manager feeds these back through
/// [`BuildContext::ucsi_distrusted`] on its next refresh. Publishing
/// decisions go through [`ucsi_contract_trust`].
pub(crate) fn distrusted_ucsi_reading(s: &DeviceSummary) -> Option<(i32, u32)> {
    let port = s.typec_port.as_ref()?;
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
        // Real-hardware regression: a partner sourcing 5V @ 3A into a port the
        // laptop sinks on. The kernel exposes the live wattage only through the
        // online `ucsi-source-psy` — there is no `source-capabilities` directory
        // and no `usb_power_delivery` node paired to the port (so
        // `power_delivery` is None). The 15W must still surface as inbound power.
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
        // The motivating real-world case: a 65W charger with a full
        // 20V/3.25A contract, but the laptop only requests 0.75A in its
        // RDO because the battery is charge-limited at 80%. UCSI reports
        // the RDO operating point — so power_in must carry the 15W
        // request, contract_mw the 65W the contract allows, and the
        // diagnostic must blame the sink, not the cable.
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
        // Real-hardware path: sysfs publishes every advertised PDO with
        // is_active=false. The UCSI live voltage_now reading tells us which
        // one is contracted — summary builder must cross-reference and
        // populate is_active so the wire's active_pdo_index resolves.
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
        // No UCSI psy → can't infer; is_active stays as advertised. (Tests
        // that use explicit is_active=true still work.)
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

    /// A reserved cable speed must never take part in the cable-vs-partner
    /// comparison: not as "faster than USB4", and never named as the limit
    /// (which would happen if `Reserved` sorted below the real speeds).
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

    // --- Task 3: negotiated-speed cable cross-check tests ---

    #[test]
    fn negotiated_cable_speed_maps_thresholds() {
        use crate::pd::CableSpeed;
        assert_eq!(DeviceSummary::negotiated_cable_speed(0), None);
        assert_eq!(
            DeviceSummary::negotiated_cable_speed(480),
            Some(CableSpeed::Usb20)
        );
        assert_eq!(
            DeviceSummary::negotiated_cable_speed(4999),
            Some(CableSpeed::Usb20)
        );
        assert_eq!(
            DeviceSummary::negotiated_cable_speed(5000),
            Some(CableSpeed::Usb32Gen1)
        );
        assert_eq!(
            DeviceSummary::negotiated_cable_speed(9999),
            Some(CableSpeed::Usb32Gen1)
        );
        assert_eq!(
            DeviceSummary::negotiated_cable_speed(10000),
            Some(CableSpeed::Usb32Gen2)
        );
        assert_eq!(
            DeviceSummary::negotiated_cable_speed(19999),
            Some(CableSpeed::Usb32Gen2)
        );
        assert_eq!(
            DeviceSummary::negotiated_cable_speed(20000),
            Some(CableSpeed::Usb4Gen3)
        );
        assert_eq!(
            DeviceSummary::negotiated_cable_speed(39999),
            Some(CableSpeed::Usb4Gen3)
        );
        assert_eq!(
            DeviceSummary::negotiated_cable_speed(40000),
            Some(CableSpeed::Usb4Gen4)
        );
    }

    #[test]
    fn cable_speed_limit_fires_with_vdo_gen2_partner_usb2_cable_negotiated_480() {
        use crate::pd::CableSpeed;
        // VDO Gen2 partner + USB 2.0 cable + negotiated 480 Mbps device.
        // Both (a) and (b) agree → property present, value "USB 2.0".
        let gen2_ufp_vdo = (0b011u32 << 29) | 2; // Peripheral UFP, Gen 2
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
        // No-VDO partner (PD 2.0 phone, partner_speed None) + USB 2.0 cable
        // + negotiated 480 → absent (negotiated-only must not trigger).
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
        // VDO Gen2 partner + USB 2.0 cable but negotiated 10000 Mbps (link
        // exceeded the e-marker rating — inconsistent data). Trigger (b) does
        // NOT fire but trigger (a) does; property must still be present.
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
            speed: 10000, // negotiated > cable_speed → (b) does not fire
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, Some(cable), Some(&usb));
        assert!(
            s.properties
                .iter()
                .any(|(k, v)| k == "cable.data_speed_limit" && v == "USB 2.0"),
            "trigger (a) must still fire even when negotiated exceeds cable speed"
        );
    }

    #[test]
    fn cable_no_emarker_property_fires_for_big_charger_without_cable_node() {
        // 65W charger (20V/3.25A top PDO) with no cable directory at all,
        // and a real contract whose RDO operating current is pinned at
        // exactly 3.0A — the >3A offer is unreachable without an e-marked
        // cable, and the 3A pin is the positive evidence the hint keys on
        // (an unknown request, or a higher one, is not enough). So the soft
        // hint must surface.
        //
        // The charger-side basis is the ACTIVE PDO's current: this 20V PDO
        // is the contracted one (3250mA > 3100), marked explicitly here and
        // independently inferred from the 20V `voltage_now_uv` below.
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
        // A 15W charger never offers beyond 3A — a non-e-marked cable costs
        // nothing here, so the hint must stay quiet. The 5V/3A PDO is marked
        // active so that the reason in this test's name is what keeps it
        // silent (3000 is not greater than 3100), rather than the vacuous
        // absence of any active PDO.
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
        // Upstream false positive: a UCSI laptop running a live 20V/5A 100W
        // contract, reported as `cable.no_emarker` anyway. The PPM never
        // answers GET_CABLE_PROPERTY, so the kernel registers no
        // `portN-cable` node at all and `current_rating` is permanently
        // `None` — no cable, however good, could ever satisfy the old
        // condition away. Meanwhile the 5A contract the port ships alongside
        // is itself proof of a 5A e-marked cable: 5A is only legal over one.
        // The hint must key on the negotiated request, not on the mere
        // advertisement, so it stays absent here.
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
        // The originating bug report's PDO layout: a 100W charger that also
        // advertises 20V/5A, but the device negotiated the 9V/3A PDO and is
        // drawing exactly the 3.0A that contract offers. The 5A PDO is merely
        // advertised — never selected — so it says nothing about the cable.
        // The hint must key on the current the ACTIVE PDO offers, exactly as
        // `ChargingDiagnostic::evaluate` does, and therefore stay absent.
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
        // Build a Hub partner identity: ID Header with ufp_product_type=Hub
        // (bits 29:27 = 0b001, product_type = Hub = 1). VID = 0x05AC (Apple).
        // id_header encoding: bits 31:16 = nothing critical, bits 15:0 = VID.
        // ufp_product_type in bits 29:27 of id_header. Hub = 1 → bits 29:27 = 001.
        // So 0x0200_05AC | (1 << 27) = 0x0800_05AC.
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
