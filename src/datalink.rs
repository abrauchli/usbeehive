//! Per-port data-link verdict (LINK-02, LINK-03): which party limits the
//! link between this computer and the device on one Type-C port.
//!
//! Pure: [`classify`] compares the host, cable, hub and device ceilings with
//! the active rate and returns a [`DataLinkVerdict`]; [`assess_port`]
//! gathers those ceilings from the raw model through [`Topology`]. Nothing
//! here reads sysfs.
//!
//! The rule order is ported from upstream WhatCable
//! `Sources/WhatCableCore/USB/DataLinkDiagnostic.swift` (Darryl Morley,
//! MIT): speeds come in well separated tiers, so a ratio inside
//! [`SAME_TIER_LOW`]..=[`SAME_TIER_HIGH`] counts as the same tier, a ceiling
//! meaningfully below the rate the link demonstrably carried is dropped as
//! self-refuting, and when several parties tie at the floor the device is
//! named before the hub, the host and the cable (the cable is named only as
//! the unique floor).
//!
//! The verdict lives on the entry attached to the port (D-04); the
//! `typec_port` entry keeps the same outcome for its "Data link" CLI line and
//! the cable's trust grade, but publishes no verdict.

use crate::bos::{hub_version_label, rate_str, SPEED_LOW_MBPS};
use crate::cable::CableInfo;
use crate::pd::{active_cable_two_lanes, tbt3_cable_speed_mbps, CableSpeed, CableVdoLayout};
use crate::summary::{Category, DeviceSummary};
use crate::thunderbolt::{tb_generation_ceiling_mbps, ThunderboltRouter};
use crate::topology::Topology;
use crate::typec::{TypeCCable, TypeCPort};
use crate::usb::UsbDevice;
use crate::verdict::{
    envelope, known_uint, Culprit, FactValue, Family, Severity, Verdict, VerdictRef,
};

/// Lower bound of the same-tier ratio band (upstream `sameTier`).
pub const SAME_TIER_LOW: f64 = 0.9;
/// Upper bound of the same-tier ratio band (upstream `sameTier`).
pub const SAME_TIER_HIGH: f64 = 1.111;
/// `a` is meaningfully slower than `b` below `b * MEANINGFUL_RATIO`
/// (upstream `meaningfullySlower`).
pub const MEANINGFUL_RATIO: f64 = 0.9;

/// The USB 2.0 data rate in Mbps: the host ceiling of a port whose
/// `usb_capability` lists neither `usb3` nor `usb4`, and a USB 2.0 cable's.
const USB2_MBPS: u32 = 480;

/// The ceilings of one link, in Mbps (D-09). `None` is an unknown ceiling,
/// never a zero one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ceilings {
    /// The rate the link runs at now (USB `speed`, already aggregate).
    pub active: u32,
    /// This computer's port: the faster root hub of the controller, capped
    /// by the port's `usb_capability`.
    pub host: Option<u32>,
    /// The cable's e-marker figure for the lanes in use.
    pub cable: Option<u32>,
    /// The attached device's own maximum: its BOS figure, 480 for a USB
    /// 2.0-only device, or Low Speed for a Low-Speed device.
    pub device: Option<u32>,
    /// The USB 2.0 or 1.1 hub `bos::attribute` named on the path.
    pub hub: Option<u32>,
}

/// Facts about the path that change which rules apply.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkPath {
    /// A Thunderbolt / USB4 link is up and carried `active`.
    pub live_tb: bool,
    /// The cable's e-marker figure is not authoritative for this live
    /// Thunderbolt link, in one of two explained cases: a Thunderbolt 3 cable
    /// reads USB 3.2 Gen 2 in its e-marker yet carries 20 Gb/s per lane, and
    /// a passive USB4 Gen 3 (40 Gbps) cable carries 40 Gb/s per lane, since
    /// USB4 version 2 and Thunderbolt 5 run 80 Gbps over existing passive 40
    /// Gbps cables. [`classify`] then compares a cable figure meaningfully
    /// below the link as the link's own rate ([`effective_cable_mbps`])
    /// instead of calling it a contradiction. Any other cable below a live
    /// link still contradicts it.
    pub cable_may_exceed_emarker: bool,
    /// The device ceiling describes the end of a multi-hop chain, not the
    /// direct partner, so it may legitimately sit below `active`.
    pub multi_hop: bool,
    /// Host-to-host (XDomain) link: no party can be named.
    pub xdomain: bool,
    /// Thunderbolt `authorized`; only `Some(false)` blocks the link.
    pub authorized: Option<bool>,
    /// Lanes in use, when known.
    pub lanes: Option<u32>,
    /// Summary id of the hub `bos::attribute` named (`usb:<bus_port>`).
    pub limiting_hub_id: Option<String>,
    /// Only the USB 2 half of a SuperSpeed hub on the path enumerated.
    pub companion_missing: bool,
}

/// Data-link outcome (spec 7.2 `data_link` codes, plus [`Self::Fine`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataLinkCode {
    /// Every known part is in the active rate's tier: nothing is held back.
    /// Never published.
    Fine,
    /// The cable is the unique floor.
    CableLimit,
    /// This computer's port is the floor.
    HostLimit,
    /// The device's own maximum is the floor.
    DeviceLimit,
    /// A USB 2.0 or 1.1 hub on the path is the floor.
    HubLimit,
    /// Slower than every known part supports, cause unidentified.
    Degraded,
    /// No cable figure (or no device figure) to tell whether the cable
    /// limits the link.
    UnknownCable,
    /// The link runs faster than the cable's e-marker claims.
    CableContradictsActive,
    /// The host keeps the link unauthorized.
    BlockedBySecurity,
    /// A host-to-host (XDomain) link.
    HostToHost,
}

impl DataLinkCode {
    /// The spec 7.2 code token; `None` for [`Self::Fine`].
    pub fn wire_token(self) -> Option<&'static str> {
        match self {
            DataLinkCode::Fine => None,
            DataLinkCode::CableLimit => Some("cable_limit"),
            DataLinkCode::HostLimit => Some("host_limit"),
            DataLinkCode::DeviceLimit => Some("device_limit"),
            DataLinkCode::HubLimit => Some("hub_limit"),
            DataLinkCode::Degraded => Some("degraded"),
            DataLinkCode::UnknownCable => Some("unknown_cable"),
            DataLinkCode::CableContradictsActive => Some("cable_contradicts_active"),
            DataLinkCode::BlockedBySecurity => Some("blocked_by_security"),
            DataLinkCode::HostToHost => Some("host_to_host"),
        }
    }

    /// Severity per spec 7.2.
    pub fn severity(self) -> Severity {
        match self {
            DataLinkCode::Fine => Severity::Fine,
            DataLinkCode::CableLimit
            | DataLinkCode::HubLimit
            | DataLinkCode::Degraded
            | DataLinkCode::CableContradictsActive
            | DataLinkCode::BlockedBySecurity => Severity::Notice,
            DataLinkCode::HostLimit
            | DataLinkCode::DeviceLimit
            | DataLinkCode::UnknownCable
            | DataLinkCode::HostToHost => Severity::Info,
        }
    }

    /// Culprit per spec 7.2.
    pub fn culprit(self) -> Culprit {
        match self {
            DataLinkCode::Fine | DataLinkCode::HostToHost => Culprit::None,
            DataLinkCode::CableLimit | DataLinkCode::CableContradictsActive => Culprit::Cable,
            DataLinkCode::HostLimit | DataLinkCode::BlockedBySecurity => Culprit::Host,
            DataLinkCode::DeviceLimit => Culprit::Device,
            DataLinkCode::HubLimit => Culprit::Hub,
            DataLinkCode::Degraded | DataLinkCode::UnknownCable => Culprit::Unknown,
        }
    }
}

/// The outcome of [`classify`]: the code plus the ceilings it was decided
/// on (after dropping self-refuting ones) and the path facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataLinkVerdict {
    /// The outcome.
    pub code: DataLinkCode,
    /// The ceilings the code was decided on: a host or direct-device ceiling
    /// meaningfully below the active rate is dropped (`None`). The cable
    /// figure is always the e-marker's own, never floored; see
    /// [`LinkPath::cable_may_exceed_emarker`] and [`effective_cable_mbps`].
    pub ceilings: Ceilings,
    /// The path facts the code was decided on.
    pub path: LinkPath,
}

/// `true` when `a` and `b` are in the same speed tier: both zero, or the
/// ratio `a / b` within [`SAME_TIER_LOW`]..=[`SAME_TIER_HIGH`].
pub fn same_tier(a: u32, b: u32) -> bool {
    if a == 0 || b == 0 {
        return a == b;
    }
    let r = f64::from(a) / f64::from(b);
    (SAME_TIER_LOW..=SAME_TIER_HIGH).contains(&r)
}

/// `true` when `a` is more than about 10% below `b`.
pub fn meaningfully_slower(a: u32, b: u32) -> bool {
    f64::from(a) < f64::from(b) * MEANINGFUL_RATIO
}

/// The parties a ceiling can belong to, in culprit priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Party {
    Device,
    Hub,
    Host,
    Cable,
}

/// The cable figure a verdict compares with the link: the e-marker's own
/// figure, except that when [`LinkPath::cable_may_exceed_emarker`] says the
/// e-marker does not bind this live Thunderbolt link, a figure meaningfully below `active` stands for the rate the link
/// demonstrably carried. The published ceiling stays the e-marker's.
pub fn effective_cable_mbps(cable: Option<u32>, active: u32, p: &LinkPath) -> Option<u32> {
    cable.filter(|&v| v > 0).map(|v| {
        if p.cable_may_exceed_emarker && meaningfully_slower(v, active) {
            active
        } else {
            v
        }
    })
}

/// Classify one link (rule order of upstream `DataLinkDiagnostic`).
///
/// `None` when the active rate is unknown (0) and the link is not blocked.
pub fn classify(c: &Ceilings, p: &LinkPath) -> Option<DataLinkVerdict> {
    let done = |code, ceilings| {
        Some(DataLinkVerdict {
            code,
            ceilings,
            path: p.clone(),
        })
    };
    // 1. The host blocks the link: nothing else is meaningful.
    if p.authorized == Some(false) {
        return done(DataLinkCode::BlockedBySecurity, *c);
    }
    let active = c.active;
    if active == 0 {
        return None;
    }
    // 2. Host to host: the peer's ceiling is unknowable, no culprit.
    if p.xdomain {
        return done(DataLinkCode::HostToHost, *c);
    }

    // 3. Drop ceilings the active rate refutes. A zero ceiling is unknown.
    let host = c.host.filter(|&h| h > 0 && !meaningfully_slower(h, active));
    let device = c
        .device
        .filter(|&d| d > 0 && (p.multi_hop || !meaningfully_slower(d, active)));
    let cable = c.cable.filter(|&v| v > 0);
    // What the cable is compared as; see `effective_cable_mbps`.
    let cable_cmp = effective_cable_mbps(cable, active, p);
    let hub = c.hub.filter(|&h| h > 0);
    let seen = Ceilings {
        active,
        host,
        cable,
        device,
        hub,
    };

    // 4. The link runs faster than the e-marker claims: one of the two
    //    readings is wrong.
    if let Some(v) = cable_cmp {
        if v < active && !same_tier(v, active) {
            return done(DataLinkCode::CableContradictsActive, seen);
        }
    }

    // 5. Every known ceiling, in culprit priority order. A hub counts only
    //    when `bos::attribute` named it.
    let caps: Vec<(Party, u32)> = [
        (Party::Device, device),
        (Party::Hub, hub.filter(|_| p.limiting_hub_id.is_some())),
        (Party::Host, host),
        (Party::Cable, cable_cmp),
    ]
    .into_iter()
    .filter_map(|(party, v)| v.map(|v| (party, v)))
    .collect();
    let Some(expected) = caps.iter().map(|&(_, v)| v).min() else {
        return done(DataLinkCode::UnknownCable, seen);
    };

    // 6. Slower than every known ceiling. Only a device seen to do more,
    //    with a cable figure in hand, earns `degraded`.
    if meaningfully_slower(active, expected) {
        let device_exceeds = device.is_some_and(|d| meaningfully_slower(active, d));
        let code = if !device_exceeds || cable_cmp.is_none() {
            DataLinkCode::UnknownCable
        } else {
            DataLinkCode::Degraded
        };
        return done(code, seen);
    }

    // 7. At the floor: the floor holds the link back only when another known
    //    part is faster. On a multi-hop chain the link itself demonstrably
    //    carried more than an end device below it can take.
    let faster = caps.iter().any(|&(_, v)| meaningfully_slower(expected, v))
        || (p.multi_hop && meaningfully_slower(expected, active));
    if !faster {
        return done(DataLinkCode::Fine, seen);
    }
    let culprit = caps
        .iter()
        .find(|&&(_, v)| same_tier(v, expected))
        .map_or(Party::Device, |&(party, _)| party);
    let code = match culprit {
        Party::Device => DataLinkCode::DeviceLimit,
        Party::Hub => DataLinkCode::HubLimit,
        Party::Host => DataLinkCode::HostLimit,
        Party::Cable => DataLinkCode::CableLimit,
    };
    done(code, seen)
}

/// The cable's ceiling for this link in Mbps: the e-marker's per-lane USB
/// rate times the lanes in use, so a Gen 2x2 device over a Gen 2 cable is
/// at the cable's rate. `rx_lanes` is authoritative when the kernel reports
/// it: `1` is a known single lane (every SuperSpeed device, Gen x1) and
/// `2` or more is two lanes (Gen x2). Only `0` (unknown) infers the lanes
/// from the link, two when it runs above one lane's rate (Pitfall 6); a
/// link above one lane's rate over a known single lane is the cable
/// contradicting the link, not a second lane. `None` for a reserved speed
/// encoding.
pub fn cable_ceiling_mbps(speed: CableSpeed, active: u32, rx_lanes: u32) -> Option<u32> {
    let per_lane = |rate: u32| {
        let lanes = match rx_lanes {
            0 if active > rate => 2,
            0 | 1 => 1,
            _ => 2,
        };
        rate.checked_mul(lanes)
    };
    match speed {
        CableSpeed::Usb20 => Some(USB2_MBPS),
        CableSpeed::Usb32Gen1 => per_lane(5_000),
        CableSpeed::Usb32Gen2 => per_lane(10_000),
        CableSpeed::Usb4Gen3 => Some(40_000),
        CableSpeed::Usb4Gen4 => Some(80_000),
        CableSpeed::Reserved(_) => None,
    }
}

/// The e-marker figure of `cable` for a link at `active` ([`cable_ceiling_mbps`]).
/// An active cable with a PD 3 layout states its lanes in Active Cable
/// VDO2 (identity `vdos[4]`, [`active_cable_two_lanes`]): two lanes there
/// count two; otherwise `rx_lanes` and the link rate decide (05-02
/// inference). `None` without a readable speed.
fn emarker_ceiling_mbps(cable: &TypeCCable, active: u32, rx_lanes: u32) -> Option<u32> {
    let info = CableInfo::from_typec_cable(cable);
    let vdo2 = cable.identity.as_ref().and_then(|i| i.vdos.get(4).copied());
    let lanes = match (info.is_active, info.vdo_layout, vdo2) {
        (true, Some(CableVdoLayout::Pd3), Some(v)) if active_cable_two_lanes(v) => 2,
        (true, Some(CableVdoLayout::Pd3), Some(_)) => 1,
        _ => rx_lanes,
    };
    cable_ceiling_mbps(info.speed?, active, lanes)
}

/// The host ceiling of `dev`'s controller: the faster of its own root hub
/// and the companion root hub of the other half of the controller (Pitfall
/// 5: a USB 3 device that came up on the USB 2 bus would otherwise see a
/// 480 Mbps host). A root hub speed of `0` is unknown.
fn host_ceiling_mbps(dev: &UsbDevice, topo: &Topology<'_>) -> Option<u32> {
    // The device on the root port carries the port peer: `dev` itself, or
    // the first hub above it.
    let on_root_port = topo
        .hub_chain(&dev.bus_port)
        .and_then(|chain| chain.first().copied())
        .unwrap_or(dev);
    [
        topo.root_hub(&dev.bus_port),
        topo.companion_root_hub(&on_root_port.bus_port),
    ]
    .into_iter()
    .flatten()
    .map(|r| r.speed)
    .filter(|&s| s > 0)
    .max()
}

/// The device's own maximum in Mbps: the BOS figure, 480 for a device known
/// to do USB 2.0 only, or Low Speed for a device that runs at it. `None` when
/// its capability is unknown.
///
/// A device is USB 2.0 only when it runs at 480 Mbps and either its complete
/// BOS lists no SuperSpeed capability, or it has no BOS and its bcdUSB is
/// below 2.01. The version matters because a SuperSpeed-capable device on a
/// high-speed link reports 2.10, also on kernels that publish no BOS. The
/// 480 Mbps link matters because a full-speed headset reports bcdUSB 2.00 as
/// well: a 480 Mbps ceiling on its 12 Mbps link would make [`classify`] call
/// it degraded. A BOS the kernel suppresses (`USB_QUIRK_NO_BOS`) proves
/// nothing.
fn device_ceiling_mbps(dev: &UsbDevice) -> Option<u32> {
    let bos_max = dev.bos.as_ref().map_or(0, |b| b.max_capable_mbps());
    if bos_max > 0 {
        return Some(bos_max);
    }
    // A Low-Speed device is built for that rate alone: its pull-up resistor
    // sits on D- and tells the host so, and it has no faster mode to fall
    // back from. No cable or port could make it run faster.
    if dev.speed == SPEED_LOW_MBPS {
        return Some(SPEED_LOW_MBPS);
    }
    if dev.speed != USB2_MBPS || dev.bos_suppressed_by_quirk() {
        return None;
    }
    let usb2_only = match &dev.bos {
        Some(b) => !b.truncated && b.superspeed().is_none() && b.superspeed_plus().is_none(),
        None => bcd_usb(&dev.version).is_some_and(|v| v < (2, 1)),
    };
    usb2_only.then_some(USB2_MBPS)
}

/// The kernel's `version` attribute (`" 2.10"`) as its two BCD parts,
/// `(2, 10)`. `None` when empty or malformed.
fn bcd_usb(version: &str) -> Option<(u8, u8)> {
    let (major, minor) = version.trim().split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// `true` when the port's `usb_capability` lists modes but neither `usb3`
/// nor `usb4` (brackets around the active mode ignored): the port itself
/// carries USB 2 only. An empty value says nothing.
pub fn caps_host_to_usb2(usb_capability: &str) -> bool {
    let mut tokens = usb_capability
        .split_whitespace()
        .map(|t| t.trim_matches(|c| c == '[' || c == ']'))
        .peekable();
    tokens.peek().is_some() && !tokens.any(|t| t == "usb3" || t == "usb4")
}

/// Gather the ceilings of the USB link on `port` and classify them. `None`
/// when the partner enumerated no USB device or its rate is unknown.
///
/// - active: the device's `speed` (already aggregate, D-06);
/// - host: the faster root hub of the controller (both halves), capped at
///   480 Mbps by a USB 2-only `usb_capability`;
/// - cable: the e-marker speed for the lanes in use
///   ([`cable_ceiling_mbps`]);
/// - device: the BOS maximum, 480 Mbps for a USB 2.0-only device, or Low
///   Speed for a Low-Speed device;
/// - hub: the hub `bos::attribute` names, with its id and the
///   `companion_missing` finding.
///
/// A port whose host router links a `usb4_port` to it carries a Thunderbolt
/// link instead: that link is assessed by [`assess_router`] on the router
/// behind it, and the USB path is not consulted.
pub fn assess_port(port: &TypeCPort, topo: &Topology<'_>) -> Option<DataLinkVerdict> {
    if let Some(r) = topo.router_for_typec(port) {
        return assess_router(r, topo);
    }
    let dev = topo.usb_for_typec(port)?;
    let active = dev.speed;
    if active == 0 {
        return None;
    }
    let device = device_ceiling_mbps(dev);
    let cable = port
        .cable
        .as_ref()
        .and_then(|c| emarker_ceiling_mbps(c, active, dev.rx_lanes));
    let host = host_ceiling_mbps(dev, topo).map(|h| {
        if caps_host_to_usb2(&port.usb_capability) {
            h.min(USB2_MBPS)
        } else {
            h
        }
    });
    // The hub on the path comes from the Phase 3 attribution (D-12), never
    // from a second hub walk.
    let mut path = LinkPath::default();
    let mut hub = None;
    if let Some(mut a) = dev.data_rate() {
        crate::bos::attribute(&mut a, dev, topo);
        hub = a.limiting_hub_mbps;
        path.limiting_hub_id = a.limiting_hub_id;
        path.companion_missing = a.companion_missing;
    }
    let ceilings = Ceilings {
        active,
        host,
        cable,
        device,
        hub,
    };
    classify(&ceilings, &path)
}

/// Gather the ceilings of the Thunderbolt link of router `r` and classify
/// them (D-09, D-11).
///
/// - A router whose kernel `authorized` is `0`, at any depth, gives
///   `blocked_by_security`; an absent `authorized` never does.
/// - An XDomain peer gives `host_to_host` with its active rate and lanes.
/// - Otherwise only the router on a host port (depth 1) carries the link
///   verdict; deeper routers and host routers give `None`. Its ceilings:
///   - active: per-lane rx speed times rx lanes
///     ([`ThunderboltRouter::link_mbps`]);
///   - host: [`tb_generation_ceiling_mbps`] of the domain's host router;
///   - device: the same mapping on the end of the chain below `r` (the
///     deepest router whose route descends from it), `multi_hop` when that
///     is not `r` itself;
///   - cable: the larger of the e-marker figure and the TBT3 cable-mode
///     figure of the Type-C port the router is joined to
///     ([`Topology::typec_port_for_router`]), `None` without a join;
///   - a known active rate makes the link live; a TBT3 cable that reads
///     exactly USB 3.2 Gen 2 in its e-marker, and a passive USB4 Gen 3 cable
///     on 40 Gb/s lanes, are compared as the link's own rate
///     ([`LinkPath::cable_may_exceed_emarker`]); any other cable below a
///     live link contradicts it. The published cable figure is the
///     e-marker's, never floored.
///
/// A generation 4 ceiling is known only with a 40 Gb/s lane to show for it
/// (Pitfall 7): for the host router, any router in the domain reporting
/// one; for a device, its own link (IN-05).
pub fn assess_router(r: &ThunderboltRouter, topo: &Topology<'_>) -> Option<DataLinkVerdict> {
    if r.is_host {
        return None;
    }
    let active = r.link_mbps().unwrap_or(0);
    // Rule 1 at any depth: the unauthorized router is the one the user has
    // to approve (inferred). Only the kernel's own `0` counts (Pitfall 3).
    if r.authorized == Some(false) {
        let path = LinkPath {
            authorized: Some(false),
            ..Default::default()
        };
        return classify(&Ceilings::default(), &path);
    }
    // Rule 2: a host-to-host link names no party; the lanes are its fact.
    if r.xdomain {
        let path = LinkPath {
            live_tb: active > 0,
            xdomain: true,
            lanes: r.rx_lanes,
            ..Default::default()
        };
        return classify(
            &Ceilings {
                active,
                ..Default::default()
            },
            &path,
        );
    }
    if Topology::tb_depth(&r.route) != Some(1) {
        return None;
    }
    let lane_40g_seen = topo
        .tb_routers_in(r.domain)
        .any(|x| x.rx_lane_speed_mbps == Some(40_000));
    // A generation 4 router covers USB4 v1 (40 Gbps) and v2 (80 Gbps), so
    // its ceiling needs evidence of a 40 Gb/s lane. The host router has no
    // speed attribute, so any 40 Gb/s lane in the domain stands for it; a
    // device must show one on its own link, or a USB4 v1 device behind a
    // Thunderbolt 5 hop would read 80 Gbps (IN-05).
    let ceiling = |x: &ThunderboltRouter| {
        let seen = if x.is_host {
            lane_40g_seen
        } else {
            x.rx_lane_speed_mbps == Some(40_000)
        };
        tb_generation_ceiling_mbps(x.generation, seen)
    };
    let host = topo
        .tb_routers_in(r.domain)
        .find(|h| h.is_host)
        .and_then(ceiling);
    let end = chain_end(r, topo);
    let device = ceiling(end);
    // The e-marker's USB figure and the TBT3 cable-mode figure, the larger
    // one (D-10): a TB3 cable reads USB 3.2 Gen 2 in its e-marker but
    // carries 20 Gb/s per lane in Thunderbolt mode.
    let plug = topo
        .typec_port_for_router(&r.route)
        .and_then(|p| p.cable.as_ref());
    let tbt3 = plug
        .and_then(|c| c.tbt3_mode_vdo)
        .and_then(tbt3_cable_speed_mbps);
    let cable = plug.and_then(|c| {
        // Lanes unknown (0): the router's `rx_lanes` counts bonded
        // Thunderbolt lanes, not the USB 3 lanes the e-marker rates, so
        // the lanes are inferred from the link's rate.
        let emarker = emarker_ceiling_mbps(c, active, 0);
        emarker.max(tbt3)
    });
    // Two cables carry more than their e-marker says (the field's docs):
    // a TBT3 cable, which reads exactly USB 3.2 Gen 2, unless its TBT3 mode
    // VDO gave a figure of its own; and a passive USB4 Gen 3 cable on 40
    // Gb/s lanes, whatever its TBT3 mode VDO says (a Thunderbolt 4 cable
    // often reads 40 Gbps there too). Any other cable below the live link
    // (USB 2.0, Gen 1, an active Gen 3 cable, whose electronics are rated
    // for its lane speed, a TBT3 figure below the link) contradicts it.
    let cable_may_exceed_emarker = active > 0
        && plug.is_some_and(|c| {
            let info = CableInfo::from_typec_cable(c);
            match info.speed {
                Some(CableSpeed::Usb32Gen2) => tbt3.is_none(),
                Some(CableSpeed::Usb4Gen3) => {
                    info.is_passive && r.rx_lane_speed_mbps == Some(40_000)
                }
                _ => false,
            }
        });
    let path = LinkPath {
        live_tb: active > 0,
        cable_may_exceed_emarker,
        multi_hop: end.route != r.route,
        lanes: r.rx_lanes,
        ..Default::default()
    };
    classify(
        &Ceilings {
            active,
            host,
            cable,
            device,
            hub: None,
        },
        &path,
    )
}

/// The router at the end of the chain below `r`: the deepest non-host,
/// non-XDomain router whose parent walk reaches `r` (the first in route
/// order on a tie), or `r` itself when nothing hangs off it.
fn chain_end<'a>(r: &'a ThunderboltRouter, topo: &Topology<'a>) -> &'a ThunderboltRouter {
    let descends = |x: &ThunderboltRouter| {
        let mut route = Topology::tb_parent_route(&x.route);
        while let Some(p) = route {
            if p == r.route {
                return true;
            }
            route = Topology::tb_parent_route(&p);
        }
        false
    };
    topo.tb_routers_in(r.domain)
        .filter(|x| !x.is_host && !x.xdomain && descends(x))
        .fold(r, |best, x| {
            if Topology::tb_depth(&x.route) > Topology::tb_depth(&best.route) {
                x
            } else {
                best
            }
        })
}

/// A rate as the CLI and verdict prose write it ("5 Gbps", "480 Mbps").
pub fn rate_label(mbps: u32) -> String {
    rate_str(mbps)
}

/// The known parties among `names`, joined as English ("host and device").
fn join_parties(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_string(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

impl DataLinkVerdict {
    /// The smallest ceiling meaningfully above the floor, and the parties
    /// at it or above, for "X can do Y" prose.
    fn faster_than(&self, floor: u32) -> (Vec<&'static str>, Option<u32>) {
        let c = &self.ceilings;
        let mut names = Vec::new();
        let mut capable: Option<u32> = None;
        for (name, v) in [
            ("host", c.host),
            ("cable", self.cable_compared()),
            ("device", c.device),
        ] {
            if let Some(v) = v.filter(|&v| meaningfully_slower(floor, v)) {
                names.push(name);
                capable = Some(capable.map_or(v, |m| m.min(v)));
            }
        }
        (names, capable)
    }

    /// The cable figure the code was decided on ([`effective_cable_mbps`]):
    /// the e-marker's own, or the link's rate for a cable the e-marker does
    /// not bind ([`LinkPath::cable_may_exceed_emarker`]).
    fn cable_compared(&self) -> Option<u32> {
        effective_cable_mbps(self.ceilings.cable, self.ceilings.active, &self.path)
    }

    /// The finding in one clause, without the active rate and without a
    /// remedy: "the cable's e-marker caps it at 5 Gbps; the host and device
    /// can do 10 Gbps".
    pub fn finding(&self) -> String {
        let c = &self.ceilings;
        let others = |floor: u32| {
            let (names, capable) = self.faster_than(floor);
            match capable {
                Some(v) if !names.is_empty() => {
                    format!("; the {} can do {}", join_parties(&names), rate_str(v))
                }
                _ => String::new(),
            }
        };
        match self.code {
            DataLinkCode::Fine => {
                let known: Vec<&str> = [("host", c.host), ("cable", c.cable), ("device", c.device)]
                    .into_iter()
                    .filter(|(_, v)| v.is_some())
                    .map(|(n, _)| n)
                    .collect();
                if known.is_empty() {
                    "at the full rate of every known part".to_string()
                } else {
                    format!("at the full rate of the {}", join_parties(&known))
                }
            }
            DataLinkCode::CableLimit => {
                let v = self.cable_compared().unwrap_or(c.active);
                format!(
                    "the cable's e-marker caps it at {}{}",
                    rate_str(v),
                    others(v)
                )
            }
            DataLinkCode::HostLimit => {
                let v = c.host.unwrap_or(c.active);
                format!(
                    "this computer's port caps it at {}{}",
                    rate_str(v),
                    others(v)
                )
            }
            DataLinkCode::DeviceLimit => {
                let v = c.device.unwrap_or(c.active);
                let whose = if self.path.multi_hop {
                    "the maximum of the device at the end of the chain"
                } else {
                    "the device's own maximum"
                };
                format!("{whose} is {}{}", rate_str(v), others(v))
            }
            DataLinkCode::HubLimit => {
                let v = c.hub.unwrap_or(c.active);
                match &self.path.limiting_hub_id {
                    Some(id) => format!(
                        "the {} hub {} caps it at {}",
                        hub_version_label(v),
                        id.strip_prefix("usb:").unwrap_or(id),
                        rate_str(v)
                    ),
                    None => format!("a hub on the path caps it at {}", rate_str(v)),
                }
            }
            DataLinkCode::Degraded => {
                let floor = [c.host, self.cable_compared(), c.device]
                    .into_iter()
                    .flatten()
                    .min();
                let base = match floor {
                    Some(v) => format!("slower than the {} every known part supports", rate_str(v)),
                    None => "slower than every known part supports".to_string(),
                };
                if self.path.companion_missing {
                    format!("{base}; only the USB 2 half of a hub on the path came up")
                } else {
                    base
                }
            }
            DataLinkCode::UnknownCable => match c.cable {
                None => "no cable e-marker was read, so the cable may be the limit".to_string(),
                Some(v) => format!(
                    "the cable claims {}; there is no device figure to compare against",
                    rate_str(v)
                ),
            },
            DataLinkCode::CableContradictsActive => format!(
                "the cable's e-marker claims only {}, below the rate the link runs at",
                rate_str(c.cable.unwrap_or(0))
            ),
            DataLinkCode::BlockedBySecurity => {
                "the host has not authorized this device, so no data flows".to_string()
            }
            DataLinkCode::HostToHost => {
                "a host-to-host link; the peer's ceiling is not known".to_string()
            }
        }
    }

    /// One line of verdict prose: "Data link 5 Gbps: " and [`Self::finding`].
    pub fn summary(&self) -> String {
        if self.code == DataLinkCode::BlockedBySecurity && self.ceilings.active == 0 {
            return format!("Data link blocked: {}", self.finding());
        }
        format!(
            "Data link {}: {}",
            rate_str(self.ceilings.active),
            self.finding()
        )
    }

    /// The known ceilings as one line ("Host 10 Gbps, cable 5 Gbps, device
    /// 10 Gbps"), `""` when none is known.
    pub fn ceilings_line(&self) -> String {
        let c = &self.ceilings;
        let mut parts = Vec::new();
        for (name, v) in [
            ("Host", c.host),
            ("cable", c.cable),
            ("hub", c.hub.filter(|_| self.path.limiting_hub_id.is_some())),
            ("device", c.device),
        ] {
            if let Some(v) = v {
                parts.push(format!("{name} {}", rate_str(v)));
            }
        }
        let mut line = parts.join(", ");
        if let Some(first) = line.get(..1) {
            line = first.to_uppercase() + &line[1..];
        }
        line
    }
}

impl Verdict for DataLinkVerdict {
    fn family(&self) -> Family {
        Family::DataLink
    }

    fn code(&self) -> Option<&'static str> {
        self.code.wire_token()
    }

    fn severity(&self) -> Severity {
        self.code.severity()
    }

    fn culprit(&self) -> Culprit {
        self.code.culprit()
    }
}

/// `data_link` producer (spec 7.2): from [`DeviceSummary::data_link`] on the
/// entry attached to the port. A `typec_port` entry publishes none (D-04);
/// [`DataLinkCode::Fine`] publishes none.
pub(crate) fn producer(s: &DeviceSummary) -> Option<VerdictRef> {
    if s.category == Category::TypeCPort {
        return None;
    }
    let v = s.data_link.as_ref()?;
    let c = &v.ceilings;
    let u = |x: Option<u32>| x.unwrap_or(0);
    let mut facts: Vec<(String, FactValue)> = Vec::new();
    let wanted: &[(&str, u32)] = match v.code {
        DataLinkCode::Fine | DataLinkCode::BlockedBySecurity => &[],
        DataLinkCode::CableLimit => &[
            ("active_mbps", c.active),
            ("cable_max_mbps", u(v.cable_compared())),
            ("host_max_mbps", u(c.host)),
            ("device_max_mbps", u(c.device)),
        ],
        DataLinkCode::HostLimit => &[
            ("active_mbps", c.active),
            ("host_max_mbps", u(c.host)),
            ("device_max_mbps", u(c.device)),
        ],
        DataLinkCode::DeviceLimit => &[
            ("active_mbps", c.active),
            ("device_max_mbps", u(c.device)),
            ("host_max_mbps", u(c.host)),
        ],
        DataLinkCode::HubLimit => &[("active_mbps", c.active), ("hub_max_mbps", u(c.hub))],
        DataLinkCode::Degraded => &[
            ("active_mbps", c.active),
            ("host_max_mbps", u(c.host)),
            ("cable_max_mbps", u(c.cable)),
            ("device_max_mbps", u(c.device)),
        ],
        DataLinkCode::UnknownCable => &[
            ("active_mbps", c.active),
            ("host_max_mbps", u(c.host)),
            ("device_max_mbps", u(c.device)),
        ],
        DataLinkCode::CableContradictsActive => {
            &[("active_mbps", c.active), ("cable_max_mbps", u(c.cable))]
        }
        DataLinkCode::HostToHost => &[("active_mbps", c.active), ("lanes", u(v.path.lanes))],
    };
    for (key, value) in wanted {
        known_uint(&mut facts, key, *value);
    }
    match v.code {
        DataLinkCode::HubLimit => {
            if let Some(id) = &v.path.limiting_hub_id {
                facts.push(("limiting_hub_id".to_string(), FactValue::Str(id.clone())));
            }
        }
        DataLinkCode::Degraded => facts.push((
            "companion_missing".to_string(),
            FactValue::Bool(v.path.companion_missing),
        )),
        _ => {}
    }
    envelope(v, v.summary(), v.ceilings_line(), facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typec::{TypeCPartner, TypeCPort};

    fn ceil(active: u32, host: Option<u32>, cable: Option<u32>, device: Option<u32>) -> Ceilings {
        Ceilings {
            active,
            host,
            cable,
            device,
            hub: None,
        }
    }

    fn code(c: Ceilings) -> Option<DataLinkCode> {
        classify(&c, &LinkPath::default()).map(|v| v.code)
    }

    #[test]
    fn cable_is_the_unique_floor() {
        let v = classify(
            &ceil(5000, Some(10_000), Some(5000), Some(10_000)),
            &LinkPath::default(),
        )
        .unwrap();
        assert_eq!(v.code, DataLinkCode::CableLimit);
        assert_eq!(v.code.culprit(), Culprit::Cable);
        assert_eq!(v.code.severity(), Severity::Notice);
        assert_eq!(v.code.wire_token(), Some("cable_limit"));
    }

    #[test]
    fn everything_in_tier_is_fine() {
        assert_eq!(
            code(ceil(10_000, Some(10_000), Some(10_000), Some(10_000))),
            Some(DataLinkCode::Fine)
        );
        assert_eq!(DataLinkCode::Fine.wire_token(), None);
    }

    #[test]
    fn missing_figures_give_unknown_cable_or_fine() {
        assert_eq!(
            code(ceil(5000, None, None, None)),
            Some(DataLinkCode::UnknownCable)
        );
        assert_eq!(
            code(ceil(10_000, None, Some(10_000), None)),
            Some(DataLinkCode::Fine)
        );
        // No device figure exceeds the active rate (upstream
        // `deviceExceedsActive`), so the cable claim is unverified.
        assert_eq!(
            code(ceil(5000, None, Some(10_000), None)),
            Some(DataLinkCode::UnknownCable)
        );
        assert_eq!(code(ceil(0, None, None, None)), None);
    }

    fn summary_with(cat: Category, v: Option<DataLinkVerdict>) -> DeviceSummary {
        let mut s = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            speed: 5000,
            ..Default::default()
        });
        s.category = cat;
        s.data_link = v;
        s
    }

    #[test]
    fn producer_publishes_on_the_attached_entry_only() {
        let v = classify(
            &ceil(5000, Some(10_000), Some(5000), None),
            &LinkPath::default(),
        );
        assert!(producer(&summary_with(Category::TypeCPort, v.clone())).is_none());
        let r = producer(&summary_with(Category::UsbDevice, v)).unwrap();
        assert_eq!(r.family, Family::DataLink);
        assert_eq!(r.code, "cable_limit");
        assert_eq!(r.severity, Severity::Notice);
        assert_eq!(r.culprit, Culprit::Cable);
        let keys: Vec<&str> = r.facts.iter().map(|(k, _)| k.as_str()).collect();
        // The unknown device ceiling is left out, never sent as 0.
        assert_eq!(keys, ["active_mbps", "cable_max_mbps", "host_max_mbps"]);
        assert_eq!(r.fact("cable_max_mbps"), Some(&FactValue::UInt(5000)));
        assert!(r.summary.contains("5 Gbps"), "{}", r.summary);
    }

    #[test]
    fn fine_publishes_nothing() {
        let v = classify(
            &ceil(10_000, Some(10_000), None, None),
            &LinkPath::default(),
        );
        assert_eq!(v.as_ref().map(|v| v.code), Some(DataLinkCode::Fine));
        assert!(producer(&summary_with(Category::UsbDevice, v)).is_none());
    }

    #[test]
    fn prose_names_no_remedy() {
        const REMEDY_WORDS: [&str; 5] = ["move ", "try ", "use a", "replace", "plug "];
        let paths = [
            LinkPath::default(),
            LinkPath {
                limiting_hub_id: Some("usb:1-1".into()),
                companion_missing: true,
                ..Default::default()
            },
        ];
        for code in [
            DataLinkCode::Fine,
            DataLinkCode::CableLimit,
            DataLinkCode::HostLimit,
            DataLinkCode::DeviceLimit,
            DataLinkCode::HubLimit,
            DataLinkCode::Degraded,
            DataLinkCode::UnknownCable,
            DataLinkCode::CableContradictsActive,
            DataLinkCode::BlockedBySecurity,
            DataLinkCode::HostToHost,
        ] {
            for path in &paths {
                for cable in [None, Some(480)] {
                    let v = DataLinkVerdict {
                        code,
                        ceilings: Ceilings {
                            active: 5000,
                            host: Some(10_000),
                            cable,
                            device: Some(10_000),
                            hub: Some(480),
                        },
                        path: path.clone(),
                    };
                    for text in [v.summary(), v.ceilings_line()] {
                        let lower = text.to_lowercase();
                        for w in REMEDY_WORDS {
                            assert!(!lower.contains(w), "remedy '{w}' in: {text}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn assess_port_reads_the_joined_usb_device() {
        let usb = [
            UsbDevice {
                bus_port: "usb1".into(),
                is_root_hub: true,
                speed: 10_000,
                ..Default::default()
            },
            UsbDevice {
                bus_port: "1-1".into(),
                speed: 5000,
                ..Default::default()
            },
        ];
        let ports = [TypeCPort {
            partner: Some(TypeCPartner {
                usb_name: "1-1".into(),
                ..Default::default()
            }),
            ..Default::default()
        }];
        let topo = Topology::build(&usb, &ports, &[], &[]);
        let v = assess_port(&ports[0], &topo).unwrap();
        assert_eq!(v.ceilings.host, Some(10_000));
        // Host only, faster than the link: nothing to compare the cable to.
        assert_eq!(v.code, DataLinkCode::UnknownCable);
        let empty = TypeCPort::default();
        assert!(assess_port(&empty, &topo).is_none());
    }

    struct Row {
        name: &'static str,
        c: Ceilings,
        p: LinkPath,
        code: Option<DataLinkCode>,
        culprit: Culprit,
    }

    fn row(
        name: &'static str,
        c: Ceilings,
        p: LinkPath,
        code: Option<DataLinkCode>,
        culprit: Culprit,
    ) -> Row {
        Row {
            name,
            c,
            p,
            code,
            culprit,
        }
    }

    fn hub_path() -> LinkPath {
        LinkPath {
            limiting_hub_id: Some("usb:1-1".into()),
            ..Default::default()
        }
    }

    /// One row per LINK-03 rule; a failing row is a porting bug in
    /// `classify`, never a reason to change the row.
    #[test]
    fn every_rule_has_a_row() {
        use DataLinkCode::*;
        let d = LinkPath::default;
        let with_hub = |mut c: Ceilings, hub: u32| {
            c.hub = Some(hub);
            c
        };
        let rows = [
            row(
                "cable_limit",
                ceil(5000, Some(10_000), Some(5000), Some(10_000)),
                d(),
                Some(CableLimit),
                Culprit::Cable,
            ),
            row(
                "host_limit",
                ceil(5000, Some(5000), Some(10_000), Some(10_000)),
                d(),
                Some(HostLimit),
                Culprit::Host,
            ),
            row(
                "device_limit",
                ceil(5000, Some(10_000), Some(10_000), Some(5000)),
                d(),
                Some(DeviceLimit),
                Culprit::Device,
            ),
            row(
                "hub_limit",
                with_hub(ceil(480, Some(10_000), Some(10_000), Some(5000)), 480),
                hub_path(),
                Some(HubLimit),
                Culprit::Hub,
            ),
            row(
                "hub_limit ties with the host: the hub is named first",
                with_hub(ceil(480, Some(480), None, Some(5000)), 480),
                hub_path(),
                Some(HubLimit),
                Culprit::Hub,
            ),
            row(
                "a hub figure without attribution is ignored",
                with_hub(ceil(480, Some(10_000), Some(10_000), Some(10_000)), 480),
                d(),
                Some(Degraded),
                Culprit::Unknown,
            ),
            row(
                "degraded",
                ceil(480, Some(10_000), Some(10_000), Some(10_000)),
                d(),
                Some(Degraded),
                Culprit::Unknown,
            ),
            row(
                "unknown_cable: no device figure",
                ceil(480, Some(10_000), Some(10_000), None),
                d(),
                Some(UnknownCable),
                Culprit::Unknown,
            ),
            row(
                "unknown_cable: no cable figure",
                ceil(5000, Some(10_000), None, Some(10_000)),
                d(),
                Some(UnknownCable),
                Culprit::Unknown,
            ),
            row(
                "unknown_cable: nothing known",
                ceil(5000, None, None, None),
                d(),
                Some(UnknownCable),
                Culprit::Unknown,
            ),
            row(
                "cable_contradicts_active",
                ceil(5000, None, Some(480), None),
                d(),
                Some(CableContradictsActive),
                Culprit::Cable,
            ),
            row(
                "a cable figure in the link's tier does not contradict it",
                ceil(10_000, None, Some(9500), None),
                d(),
                Some(Fine),
                Culprit::None,
            ),
            row(
                "a TBT3 cable the e-marker does not bind is compared as the live link",
                ceil(40_000, None, Some(20_000), None),
                LinkPath {
                    live_tb: true,
                    cable_may_exceed_emarker: true,
                    ..Default::default()
                },
                Some(Fine),
                Culprit::None,
            ),
            row(
                "a live Thunderbolt link over any other slower cable contradicts it",
                ceil(40_000, None, Some(20_000), None),
                LinkPath {
                    live_tb: true,
                    ..Default::default()
                },
                Some(CableContradictsActive),
                Culprit::Cable,
            ),
            row(
                "blocked_by_security",
                ceil(0, None, None, None),
                LinkPath {
                    authorized: Some(false),
                    ..Default::default()
                },
                Some(BlockedBySecurity),
                Culprit::Host,
            ),
            row(
                "authorized absent never blocks",
                ceil(10_000, Some(10_000), Some(10_000), Some(10_000)),
                d(),
                Some(Fine),
                Culprit::None,
            ),
            row(
                "authorized true never blocks",
                ceil(10_000, Some(10_000), None, None),
                LinkPath {
                    authorized: Some(true),
                    ..Default::default()
                },
                Some(Fine),
                Culprit::None,
            ),
            row(
                "host_to_host",
                ceil(40_000, None, Some(40_000), None),
                LinkPath {
                    xdomain: true,
                    lanes: Some(2),
                    ..Default::default()
                },
                Some(HostToHost),
                Culprit::None,
            ),
            row(
                "fine",
                ceil(10_000, Some(10_000), Some(10_000), Some(10_000)),
                d(),
                Some(Fine),
                Culprit::None,
            ),
            row(
                "gen 2x2 at the full rate",
                ceil(20_000, Some(20_000), Some(20_000), Some(20_000)),
                d(),
                Some(Fine),
                Culprit::None,
            ),
            row(
                "host below the link is dropped",
                ceil(5000, Some(480), Some(5000), Some(10_000)),
                d(),
                Some(CableLimit),
                Culprit::Cable,
            ),
            row(
                "unknown_cable: the direct device's figure is below the link and dropped",
                ceil(5000, Some(10_000), Some(10_000), Some(480)),
                d(),
                Some(UnknownCable),
                Culprit::Unknown,
            ),
            row(
                "the terminal device of a multi-hop chain is kept",
                ceil(5000, Some(10_000), Some(10_000), Some(480)),
                LinkPath {
                    multi_hop: true,
                    ..Default::default()
                },
                Some(DeviceLimit),
                Culprit::Device,
            ),
            row(
                "a multi-hop end device below the link is the floor without a host figure",
                ceil(40_000, None, None, Some(20_000)),
                LinkPath {
                    multi_hop: true,
                    live_tb: true,
                    ..Default::default()
                },
                Some(DeviceLimit),
                Culprit::Device,
            ),
            row(
                "tie: device before host",
                ceil(5000, Some(5000), Some(10_000), Some(5000)),
                d(),
                Some(DeviceLimit),
                Culprit::Device,
            ),
            row(
                "tie: host before cable",
                ceil(5000, Some(5000), Some(5000), Some(10_000)),
                d(),
                Some(HostLimit),
                Culprit::Host,
            ),
            row(
                "zero ceilings are unknown",
                Ceilings {
                    active: 5000,
                    host: Some(0),
                    cable: Some(0),
                    device: Some(0),
                    hub: Some(0),
                },
                hub_path(),
                Some(UnknownCable),
                Culprit::Unknown,
            ),
            row(
                "an unknown active rate gives nothing",
                ceil(0, Some(10_000), Some(10_000), Some(10_000)),
                d(),
                None,
                Culprit::None,
            ),
        ];
        for r in rows {
            let got = classify(&r.c, &r.p);
            assert_eq!(got.as_ref().map(|v| v.code), r.code, "{}", r.name);
            if let Some(v) = got {
                assert_eq!(v.code.culprit(), r.culprit, "{}", r.name);
            }
        }
    }

    #[test]
    fn dropped_ceilings_are_left_out_of_the_outcome() {
        let v = classify(
            &ceil(5000, Some(480), Some(5000), Some(10_000)),
            &LinkPath::default(),
        )
        .unwrap();
        assert_eq!(v.ceilings.host, None);
        // The cable figure is never floored in the outcome: the e-marker's
        // own number stays published even when it is compared as the link.
        let v = classify(
            &ceil(40_000, None, Some(20_000), None),
            &LinkPath {
                live_tb: true,
                cable_may_exceed_emarker: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(v.ceilings.cable, Some(20_000));
        assert_eq!(v.code, DataLinkCode::Fine);
    }

    #[test]
    fn same_tier_band() {
        assert!(same_tier(9000, 10_000));
        assert!(!same_tier(8900, 10_000));
        assert!(same_tier(11_110, 10_000));
        assert!(!same_tier(11_200, 10_000));
        assert!(same_tier(0, 0));
        assert!(!same_tier(0, 5));
        assert!(!same_tier(5, 0));
        assert!(meaningfully_slower(480, 5000));
        assert!(!meaningfully_slower(9000, 10_000));
        assert!(!meaningfully_slower(0, 0));
    }

    #[test]
    fn cable_ceiling_counts_the_lanes_in_use() {
        assert_eq!(
            cable_ceiling_mbps(CableSpeed::Usb32Gen2, 20_000, 2),
            Some(20_000)
        );
        assert_eq!(
            cable_ceiling_mbps(CableSpeed::Usb32Gen2, 10_000, 1),
            Some(10_000)
        );
        assert_eq!(
            cable_ceiling_mbps(CableSpeed::Usb32Gen1, 5000, 0),
            Some(5000)
        );
        // A known single lane stays one lane: 10 Gbps over a Gen 1 cable
        // is a contradiction, not a second lane (CR-01).
        assert_eq!(
            cable_ceiling_mbps(CableSpeed::Usb32Gen1, 10_000, 1),
            Some(5000)
        );
        assert_eq!(
            cable_ceiling_mbps(CableSpeed::Usb32Gen2, 20_000, 1),
            Some(10_000)
        );
        // Two known lanes count two, whatever the rate.
        assert_eq!(
            cable_ceiling_mbps(CableSpeed::Usb32Gen1, 5000, 2),
            Some(10_000)
        );
        // Only an unknown lane count is inferred from the link's rate.
        assert_eq!(
            cable_ceiling_mbps(CableSpeed::Usb32Gen1, 10_000, 0),
            Some(10_000)
        );
        assert_eq!(cable_ceiling_mbps(CableSpeed::Usb20, 480, 1), Some(480));
        assert_eq!(
            cable_ceiling_mbps(CableSpeed::Usb4Gen3, 40_000, 2),
            Some(40_000)
        );
        assert_eq!(
            cable_ceiling_mbps(CableSpeed::Usb4Gen4, 80_000, 2),
            Some(80_000)
        );
        assert_eq!(cable_ceiling_mbps(CableSpeed::Reserved(5), 5000, 1), None);
    }

    #[test]
    fn usb_capability_caps_the_host_only_without_usb3_or_usb4() {
        assert!(caps_host_to_usb2("usb2"));
        assert!(caps_host_to_usb2("[usb2]"));
        assert!(!caps_host_to_usb2("usb2 [usb3]"));
        assert!(!caps_host_to_usb2("usb2 usb3 [usb4]"));
        assert!(!caps_host_to_usb2(""));
        assert!(!caps_host_to_usb2("  \n"));
    }

    fn root(bus: &str, speed: u32) -> UsbDevice {
        UsbDevice {
            bus_port: bus.into(),
            is_root_hub: true,
            speed,
            ..Default::default()
        }
    }

    fn tb_router(
        route: &str,
        generation: u8,
        lane: Option<u32>,
        lanes: Option<u32>,
    ) -> ThunderboltRouter {
        let (domain, hops) = crate::topology::parse_tb_route(route).unwrap();
        ThunderboltRouter {
            route: route.into(),
            domain,
            is_host: hops == 0,
            generation,
            rx_lane_speed_mbps: lane,
            rx_lanes: lanes,
            ..Default::default()
        }
    }

    #[test]
    fn thunderbolt_link_at_the_full_rate_is_fine() {
        let tb = [
            tb_router("0-0", 3, None, None),
            tb_router("0-1", 3, Some(20_000), Some(2)),
        ];
        let topo = Topology::build(&[], &[], &[], &tb);
        let v = assess_router(&tb[1], &topo).unwrap();
        assert_eq!(v.ceilings.active, 40_000);
        assert_eq!(v.ceilings.host, Some(40_000));
        assert_eq!(v.ceilings.device, Some(40_000));
        assert_eq!(v.ceilings.cable, None);
        assert!(v.path.live_tb);
        assert!(!v.path.multi_hop);
        assert_eq!(v.code, DataLinkCode::Fine);
        // The host router itself carries no link verdict.
        assert!(assess_router(&tb[0], &topo).is_none());
    }

    #[test]
    fn multi_hop_compares_against_the_end_of_the_chain() {
        let tb = [
            tb_router("0-0", 3, None, None),
            tb_router("0-1", 3, Some(20_000), Some(2)),
            tb_router("0-301", 2, Some(10_000), Some(2)),
        ];
        let topo = Topology::build(&[], &[], &[], &tb);
        let v = assess_router(&tb[1], &topo).unwrap();
        assert_eq!(v.ceilings.device, Some(20_000));
        assert!(v.path.multi_hop);
        assert_eq!(v.code, DataLinkCode::DeviceLimit);
        // The router deeper in the chain carries none.
        assert!(assess_router(&tb[2], &topo).is_none());
    }

    #[test]
    fn generation_4_needs_a_40g_lane_for_a_ceiling() {
        let tb = [
            tb_router("0-0", 4, None, None),
            tb_router("0-1", 4, Some(20_000), Some(2)),
        ];
        let topo = Topology::build(&[], &[], &[], &tb);
        let v = assess_router(&tb[1], &topo).unwrap();
        assert_eq!((v.ceilings.host, v.ceilings.device), (None, None));
        let tb = [
            tb_router("0-0", 4, None, None),
            tb_router("0-1", 4, Some(40_000), Some(2)),
        ];
        let topo = Topology::build(&[], &[], &[], &tb);
        let v = assess_router(&tb[1], &topo).unwrap();
        assert_eq!(v.ceilings.host, Some(80_000));
        assert_eq!(v.code, DataLinkCode::Fine);
    }

    #[test]
    fn a_usb4_v1_device_behind_a_tb5_hop_is_not_given_80_gbps() {
        // Host and dock show a 40 Gb/s lane (Thunderbolt 5); the SSD behind
        // the dock links at 2 x 20 Gb/s. The domain-wide 40 Gb/s lane proves
        // the host, not the device: its ceiling stays unknown (IN-05).
        let tb = [
            tb_router("0-0", 4, None, None),
            tb_router("0-1", 4, Some(40_000), Some(2)),
            tb_router("0-301", 4, Some(20_000), Some(2)),
        ];
        let topo = Topology::build(&[], &[], &[], &tb);
        let v = assess_router(&tb[1], &topo).unwrap();
        assert_eq!(v.ceilings.host, Some(80_000));
        assert_eq!(v.ceilings.device, None);
        assert!(v.path.multi_hop);
        // A device that shows its own 40 Gb/s lane keeps the 80 Gbps one.
        let tb = [
            tb_router("0-0", 4, None, None),
            tb_router("0-1", 4, Some(40_000), Some(2)),
            tb_router("0-301", 4, Some(40_000), Some(2)),
        ];
        let topo = Topology::build(&[], &[], &[], &tb);
        let v = assess_router(&tb[1], &topo).unwrap();
        assert_eq!(v.ceilings.device, Some(80_000));
    }

    #[test]
    fn a_joined_port_is_assessed_through_its_router() {
        let mut host = tb_router("0-0", 3, None, None);
        host.usb4_ports = vec![crate::thunderbolt::Usb4Port {
            adapter: 1,
            connector: Some("port0".into()),
        }];
        let tb = [host, tb_router("0-1", 3, Some(20_000), Some(2))];
        let ports = [TypeCPort {
            port_name: "port0".into(),
            ..Default::default()
        }];
        let topo = Topology::build(&[], &ports, &[], &tb);
        let v = assess_port(&ports[0], &topo).unwrap();
        assert_eq!(v.ceilings.active, 40_000);
        assert!(v.path.live_tb);
    }

    #[test]
    fn unauthorized_routers_are_blocked_at_any_depth() {
        let mut dock = tb_router("0-1", 3, Some(20_000), Some(2));
        dock.authorized = Some(false);
        let mut ssd = tb_router("0-301", 3, None, None);
        ssd.authorized = Some(false);
        let mut open = tb_router("0-3", 3, Some(20_000), Some(2));
        open.authorized = None;
        let tb = [tb_router("0-0", 3, None, None), dock, ssd, open];
        let topo = Topology::build(&[], &[], &[], &tb);
        for r in &tb[1..3] {
            let v = assess_router(r, &topo).unwrap();
            assert_eq!(v.code, DataLinkCode::BlockedBySecurity, "{}", r.route);
            assert_eq!(v.code.culprit(), Culprit::Host);
            let mut s = summary_with(Category::ThunderboltDevice, Some(v));
            s.usb_device = None;
            let p = producer(&s).unwrap();
            assert_eq!(p.code, "blocked_by_security");
            assert!(p.facts.is_empty(), "{:?}", p.facts);
        }
        // Absent `authorized` is not `false`.
        assert_eq!(
            assess_router(&tb[3], &topo).map(|v| v.code),
            Some(DataLinkCode::Fine)
        );
    }

    #[test]
    fn xdomain_peer_is_host_to_host_with_lanes() {
        let mut peer = tb_router("0-1", 0, Some(20_000), Some(2));
        peer.xdomain = true;
        let tb = [tb_router("0-0", 4, None, None), peer];
        let topo = Topology::build(&[], &[], &[], &tb);
        let v = assess_router(&tb[1], &topo).unwrap();
        assert_eq!(v.code, DataLinkCode::HostToHost);
        assert_eq!(v.code.culprit(), Culprit::None);
        let p = producer(&summary_with(Category::ThunderboltPeer, Some(v))).unwrap();
        assert_eq!(p.code, "host_to_host");
        assert_eq!(p.fact("active_mbps"), Some(&FactValue::UInt(40_000)));
        assert_eq!(p.fact("lanes"), Some(&FactValue::UInt(2)));
        assert_eq!(p.facts.len(), 2);
    }

    /// A cable of kernel `kind` with ID header product type `ptype`, Cable
    /// VDO `vdo1`, and VDO2 when given.
    fn emarked(kind: &str, ptype: u32, vdo1: u32, vdo2: Option<u32>) -> TypeCCable {
        let mut vdos = vec![(ptype << 27) | 0x05AC, 0, 0, vdo1];
        vdos.extend(vdo2);
        TypeCCable {
            r#type: kind.into(),
            identity: Some(crate::typec::TypeCIdentity {
                vendor_id: 0x05AC,
                product_id: 0,
                vdos,
            }),
            pd_revision: "3.1".into(),
            ..Default::default()
        }
    }

    /// [`gen_tb_on_port`] with generation 3 routers.
    fn tb_on_port(lane: u32, cable: TypeCCable) -> DataLinkVerdict {
        gen_tb_on_port(3, lane, cable)
    }

    /// Host 0-0 with usb4_port1 -> port0, the router 0-1 at `lane` x2 behind
    /// it, both of `generation`, and `cable` on port0.
    fn gen_tb_on_port(generation: u8, lane: u32, cable: TypeCCable) -> DataLinkVerdict {
        let mut host = tb_router("0-0", generation, None, None);
        host.usb4_ports = vec![crate::thunderbolt::Usb4Port {
            adapter: 1,
            connector: Some("port0".into()),
        }];
        let tb = [host, tb_router("0-1", generation, Some(lane), Some(2))];
        let ports = [TypeCPort {
            port_name: "port0".into(),
            cable: Some(cable),
            ..Default::default()
        }];
        let topo = Topology::build(&[], &ports, &[], &tb);
        assess_router(&tb[1], &topo).unwrap()
    }

    #[test]
    fn tbt3_cable_at_20g_per_lane_is_never_the_limit() {
        // E-marker: passive USB 3.2 Gen 2; TBT3 mode: speed 3.
        let mut c = emarked("passive", 3, 2 | (1 << 5), None);
        c.tbt3_mode_vdo = Some(3 << 16);
        let v = tb_on_port(20_000, c);
        assert_eq!(v.ceilings.cable, Some(40_000));
        assert_eq!(v.code, DataLinkCode::Fine);

        // Without the TBT3 mode the Gen 2 figure (20000) sits below the
        // live link. A Gen 2 e-marker is how TBT3 cables read, so the link
        // is compared as the cable's rate (never cable_limit or a
        // contradiction) while the e-marker's own figure stays published.
        let v = tb_on_port(20_000, emarked("passive", 3, 2 | (1 << 5), None));
        assert_eq!(v.ceilings.cable, Some(20_000));
        assert!(v.path.cable_may_exceed_emarker);
        assert_eq!(v.code, DataLinkCode::Fine);

        // A TBT3 figure below the e-marker one does not lower it.
        let mut c = emarked("passive", 3, 3 | (1 << 5), None);
        c.tbt3_mode_vdo = Some(1 << 16);
        assert_eq!(tb_on_port(20_000, c).ceilings.cable, Some(40_000));

        // Any other e-marker below the live link contradicts it (WR-01):
        // USB 2.0, USB 3.2 Gen 1, and a TBT3 figure below the link.
        for speed in [0, 1] {
            let v = tb_on_port(20_000, emarked("passive", 3, speed | (1 << 5), None));
            assert!(!v.path.cable_may_exceed_emarker, "speed {speed}");
            assert_eq!(
                v.code,
                DataLinkCode::CableContradictsActive,
                "speed {speed}"
            );
        }
        let mut c = emarked("passive", 3, 2 | (1 << 5), None);
        c.tbt3_mode_vdo = Some(1 << 16);
        let v = tb_on_port(20_000, c);
        assert_eq!(v.ceilings.cable, Some(20_000));
        assert_eq!(v.code, DataLinkCode::CableContradictsActive);

        // A 10 Gb/s per lane link over a TBT3 speed-1 cable: the cable
        // figure (20000) meets the link, the host could do 40000.
        let mut c = emarked("passive", 3, 1 << 5, None);
        c.tbt3_mode_vdo = Some(1 << 16);
        let v = tb_on_port(10_000, c);
        assert_eq!(v.ceilings.cable, Some(20_000));
        assert_ne!(v.code, DataLinkCode::CableContradictsActive);
    }

    #[test]
    fn a_passive_gen3_cable_carries_80_gbps() {
        // A Thunderbolt 4 cable often answers the TBT3 mode with 40 Gbps too.
        for tbt3 in [None, Some(3 << 16)] {
            let mut c = emarked("passive", 3, 3 | (1 << 5), None);
            c.tbt3_mode_vdo = tbt3;
            let v = gen_tb_on_port(4, 40_000, c);
            assert_eq!(v.ceilings.active, 80_000);
            assert_eq!(v.code, DataLinkCode::Fine, "{tbt3:?}");
            assert!(v.path.cable_may_exceed_emarker);
            assert_eq!(v.ceilings.cable, Some(40_000), "never floored");

            // An active cable's electronics are rated for its lane speed.
            let mut c = emarked("active", 4, 3, None);
            c.tbt3_mode_vdo = tbt3;
            let v = gen_tb_on_port(4, 40_000, c);
            assert!(!v.path.cable_may_exceed_emarker);
            assert_eq!(v.code, DataLinkCode::CableContradictsActive, "{tbt3:?}");
        }
    }

    #[test]
    fn active_cable_vdo2_states_the_lanes() {
        // Active PD 3 cable, USB 3.2 Gen 2, VDO2 two lanes: 2 x 10 Gbps
        // even on a link that does not show the second lane.
        let two = emarked("active", 4, 2, Some(1 << 3));
        assert_eq!(emarker_ceiling_mbps(&two, 10_000, 1), Some(20_000));
        // VDO2 one lane: a known single lane, whatever the link shows
        // (a 20 Gbps link over it contradicts the e-marker, CR-01).
        let one = emarked("active", 4, 2, Some(0));
        assert_eq!(emarker_ceiling_mbps(&one, 10_000, 2), Some(10_000));
        assert_eq!(emarker_ceiling_mbps(&one, 20_000, 2), Some(10_000));
        // No VDO2: rx_lanes decides when known, the link's rate otherwise.
        let bare = emarked("active", 4, 2, None);
        assert_eq!(emarker_ceiling_mbps(&bare, 10_000, 2), Some(20_000));
        assert_eq!(emarker_ceiling_mbps(&bare, 20_000, 0), Some(20_000));
        assert_eq!(emarker_ceiling_mbps(&bare, 20_000, 1), Some(10_000));
        // A passive cable never reads VDO2.
        let passive = emarked("passive", 3, 2, Some(1 << 3));
        assert_eq!(emarker_ceiling_mbps(&passive, 10_000, 1), Some(10_000));
    }

    #[test]
    fn host_ceiling_sees_the_companion_root_hub_and_usb_capability() {
        let usb = [
            root("usb1", 480),
            root("usb2", 10_000),
            UsbDevice {
                bus_port: "1-1".into(),
                speed: 480,
                port_peer_id: "usb2-port1".into(),
                bos: crate::bos::parse(&[
                    0x05, 0x0f, 0x16, 0x00, 0x02, //
                    0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, //
                    0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07,
                ]),
                ..Default::default()
            },
        ];
        let mut ports = [TypeCPort {
            partner: Some(TypeCPartner {
                usb_name: "1-1".into(),
                ..Default::default()
            }),
            ..Default::default()
        }];
        let topo = Topology::build(&usb, &ports, &[], &[]);
        let v = assess_port(&ports[0], &topo).unwrap();
        // max(usb1 480, usb2 10000): a USB 3 device on the USB 2 bus is not
        // host-limited (Pitfall 5).
        assert_eq!(v.ceilings.host, Some(10_000));
        assert_ne!(v.code, DataLinkCode::HostLimit);

        ports[0].usb_capability = "usb2".into();
        let topo = Topology::build(&usb, &ports, &[], &[]);
        let v = assess_port(&ports[0], &topo).unwrap();
        assert_eq!(v.ceilings.host, Some(480));
        assert_eq!(v.code, DataLinkCode::HostLimit);
    }

    /// A Low-Speed keyboard cannot link faster, so it is its own limit. A
    /// Full-Speed device may be one a faster link was refused to.
    #[test]
    fn a_low_speed_device_is_its_own_limit() {
        let on_port = |speed: u32| {
            let usb = [
                UsbDevice {
                    bus_port: "usb1".into(),
                    is_root_hub: true,
                    speed: 480,
                    ..Default::default()
                },
                UsbDevice {
                    bus_port: "1-1".into(),
                    speed,
                    version: " 1.10".into(),
                    ..Default::default()
                },
            ];
            let ports = [TypeCPort {
                partner: Some(TypeCPartner {
                    usb_name: "1-1".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }];
            let topo = Topology::build(&usb, &ports, &[], &[]);
            assess_port(&ports[0], &topo).unwrap()
        };
        let low = on_port(SPEED_LOW_MBPS);
        assert_eq!(low.code, DataLinkCode::DeviceLimit);
        assert_eq!(low.code.severity(), Severity::Info);
        assert_eq!(
            low.summary(),
            "Data link 1.5 Mbps: the device's own maximum is 1.5 Mbps; the host can do 480 Mbps"
        );
        assert_eq!(on_port(12).code, DataLinkCode::UnknownCable);
    }

    /// A USB 2.0, 5 A passive e-marker: a common 100 W charging cable.
    fn usb2_charging_cable() -> TypeCCable {
        emarked("passive", 3, (2 << 5) | (1 << 13), None)
    }

    /// The partner `1-1` at `speed` Mbps with bcdUSB `version`.
    fn usb2_device(speed: u32, version: &str) -> UsbDevice {
        UsbDevice {
            bus_port: "1-1".into(),
            speed,
            version: version.into(),
            ..Default::default()
        }
    }

    /// `dev` joined to a port of a 10 Gbps controller, through `cable`.
    fn on_10g_port(dev: UsbDevice, cable: Option<TypeCCable>) -> DataLinkVerdict {
        let usb = [
            root("usb1", 480),
            root("usb2", 10_000),
            UsbDevice {
                port_peer_id: "usb2-port1".into(),
                ..dev
            },
        ];
        let ports = [TypeCPort {
            partner: Some(TypeCPartner {
                usb_name: "1-1".into(),
                ..Default::default()
            }),
            cable,
            ..Default::default()
        }];
        let topo = Topology::build(&usb, &ports, &[], &[]);
        let v = assess_port(&ports[0], &topo).unwrap();
        assert_eq!(v.ceilings.host, Some(10_000));
        v
    }

    #[test]
    fn a_usb2_only_device_is_the_limit_not_its_cable() {
        let v = on_10g_port(usb2_device(480, " 2.00"), Some(usb2_charging_cable()));
        assert_eq!(v.code, DataLinkCode::DeviceLimit);
        assert_eq!(v.code.severity(), Severity::Info);
        assert_eq!(v.code.culprit(), Culprit::Device);
        assert_eq!(v.ceilings.device, Some(480));
        assert_eq!(v.ceilings.cable, Some(480));
        // No cable figure is needed to know it.
        let v = on_10g_port(usb2_device(480, " 2.00"), None);
        assert_eq!(v.code, DataLinkCode::DeviceLimit);
    }

    #[test]
    fn a_bos_without_superspeed_proves_a_usb2_only_device() {
        let mut dev = usb2_device(480, " 2.10");
        dev.bos = crate::bos::parse(&[
            0x05, 0x0f, 0x0c, 0x00, 0x01, //
            0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00,
        ]);
        assert!(!dev.bos.as_ref().unwrap().truncated);
        let v = on_10g_port(dev.clone(), Some(usb2_charging_cable()));
        assert_eq!(v.code, DataLinkCode::DeviceLimit);
        assert_eq!(v.ceilings.device, Some(480));
        // A cut-off BOS may have lost its SuperSpeed capability.
        dev.bos.as_mut().unwrap().truncated = true;
        let v = on_10g_port(dev, Some(usb2_charging_cable()));
        assert_eq!(v.code, DataLinkCode::CableLimit);
        assert_eq!(v.ceilings.device, None);
    }

    #[test]
    fn an_unproven_usb2_device_has_no_ceiling() {
        for version in [" 2.01", " 2.10", "", "2", "x.y", "2.\u{e9}"] {
            let v = on_10g_port(usb2_device(480, version), Some(usb2_charging_cable()));
            assert_eq!(v.ceilings.device, None, "{version:?}");
            assert_eq!(v.code, DataLinkCode::CableLimit, "{version:?}");
        }
        // The kernel hides the BOS: the device may well do SuperSpeed.
        let mut dev = usb2_device(480, " 2.00");
        dev.quirks = crate::usb::USB_QUIRK_NO_BOS;
        let v = on_10g_port(dev, Some(usb2_charging_cable()));
        assert_eq!(v.ceilings.device, None);
        assert_eq!(v.code, DataLinkCode::CableLimit);
    }

    #[test]
    fn a_full_speed_device_is_never_degraded() {
        // A headset also reports bcdUSB 2.00; that says nothing about 480.
        for cable in [None, Some(usb2_charging_cable())] {
            let v = on_10g_port(usb2_device(12, " 2.00"), cable);
            assert_eq!(v.ceilings.device, None);
            assert_eq!(v.code, DataLinkCode::UnknownCable);
        }
    }
}
