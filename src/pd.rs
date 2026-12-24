//! USB Power Delivery VDO decoders.
//!
//! USB-PD partners exchange capability information through 32-bit *Vendor
//! Defined Objects* (VDOs). This module decodes the bit-fields defined by
//! the USB Power Delivery specification's "Discover Identity" command:
//!
//! - [`decode_id_header`] — parses the **ID Header VDO** (always the first
//!   VDO of a Discover Identity response).
//! - [`decode_cable_vdo`] — parses a **Cable VDO** (passive cables: 4th VDO;
//!   active cables: 4th and 5th VDOs). The layout depends on the cable's PD
//!   revision ([`PdRevision`]) and kind ([`CableKind`]); see
//!   [`cable_vdo_layout`].
//! - [`decode_vpd_vdo`] — parses a **VPD VDO** (the 4th VDO when the SOP'
//!   ID Header names a VCONN-Powered Device instead of a cable).
//!
//! Decoders are pure functions: hand them a `u32` and they return strongly
//! typed enums. They never read sysfs, never panic, and never allocate
//! (except [`CableVdo::warnings`], which builds a small `Vec`).
//!
//! # Example
//!
//! ```
//! use usbeehive::pd::{decode_cable_vdo, CableCurrent, CableKind, CableSpeed, PdRevision};
//!
//! // Cable VDO bits: speed=2 (USB 3.2 Gen 2), current=2 (5A), max VBUS=3 (50V),
//! // bit 17 = EPR capable.
//! let raw = 2u32 | (2 << 5) | (3 << 9) | (1 << 17);
//! let v = decode_cable_vdo(raw, CableKind::Passive, PdRevision::parse("3.1"));
//! assert_eq!(v.speed, CableSpeed::Usb32Gen2);
//! assert_eq!(v.current_rating, CableCurrent::FiveAmp);
//! assert_eq!(v.max_vbus_volts, Some(50));
//! assert!(v.epr_capable);
//! assert_eq!(v.max_watts, 240);
//! ```

use serde::Serialize;

/// The kind of USB-PD product reported in a `Discover Identity` ID Header.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum ProductType {
    /// Field absent or reserved.
    #[default]
    Undefined,
    /// USB hub.
    Hub,
    /// USB peripheral (storage, HID, audio, …).
    Peripheral,
    /// Passive USB-C cable assembly.
    PassiveCable,
    /// Active USB-C cable assembly (powered re-driver / re-timer).
    ActiveCable,
    /// Alternate Mode Adapter (AMA).
    Ama,
    /// VCONN-Powered Device (VPD).
    Vpd,
    /// USB host (DFP product type 2).
    Host,
    /// Power brick / charger (DFP product type 3).
    PowerBrick,
    /// Power sink device: what UFP product type 3 means for a port partner
    /// (SOP). [`decode_id_header`] never yields it: it reads the shared field
    /// the cable (SOP') way, as [`ProductType::PassiveCable`].
    Psd,
    /// Reserved or vendor-specific value not interpreted.
    Other,
}

/// USB data-rate capability advertised in a Cable VDO.
///
/// Invariant: variants are declared in ascending speed order — the
/// derived `Ord` relies on it (`Usb20 < Usb32Gen1 < … < Usb4Gen4`), so
/// callers can compare a cable's rating against a device's capability.
///
/// [`CableSpeed::Reserved`] is declared last, so it compares **above**
/// every real speed. It is not a speed: callers must exclude it before
/// any `<` / `<=` comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[non_exhaustive]
pub enum CableSpeed {
    /// USB 2.0 (480 Mbps), or no SuperSpeed support advertised.
    Usb20,
    /// USB 3.2 Gen 1 — 5 Gbps single lane.
    Usb32Gen1,
    /// USB 3.2 Gen 2 — 10 Gbps single lane.
    Usb32Gen2,
    /// USB4 Gen 3 — 20 Gbps single lane / 40 Gbps dual lane (Thunderbolt 4
    /// class).
    Usb4Gen3,
    /// USB4 Gen 4 — 40 Gbps single lane / 80 Gbps dual lane (Thunderbolt 5
    /// class).
    Usb4Gen4,
    /// A speed encoding the cable's VDO layout reserves (the raw field
    /// value). Not a speed; compares above every real speed (see the type
    /// docs), so exclude it before comparing.
    Reserved(u8),
}

/// VBUS current rating advertised by a cable's e-marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum CableCurrent {
    /// USB Default — only nominal 5V @ 0.9A guaranteed.
    UsbDefault,
    /// 3 A rating (60W at 20V VBUS).
    ThreeAmp,
    /// 5 A rating (100W at 20V, 240W at 48V).
    FiveAmp,
    /// The reserved current encoding (the raw field value, always 3).
    /// The rating is unknown.
    Reserved(u8),
}

/// A USB Power Delivery specification revision, as published by the kernel
/// in `usb_power_delivery_revision`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct PdRevision {
    /// Major revision (2 for PD 2.0, 3 for PD 3.x).
    pub major: u8,
    /// Minor revision.
    pub minor: u8,
}

impl PdRevision {
    /// Parse the kernel's `"X.Y"` revision string.
    ///
    /// The kernel ABI publishes `"X.Y"`, or `"0.0"` when USB Power Delivery
    /// is not supported. UCSI fills the cable revision only on UCSI 2.1+ and
    /// only the major revision, so `None` is common. A bare major (`"3"`)
    /// parses as `X.0`; `"0.0"`, an empty string and garbage give `None`.
    pub fn parse(s: &str) -> Option<PdRevision> {
        let s = s.trim();
        let (major, minor) = s.split_once('.').unwrap_or((s, "0"));
        let major: u8 = major.parse().ok()?;
        let minor: u8 = minor.parse().ok()?;
        if major == 0 {
            return None;
        }
        Some(PdRevision { major, minor })
    }
}

/// Whether a cable is passive or active, as the decoder needs to know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum CableKind {
    /// Passive cable (wires plus an e-marker).
    Passive,
    /// Active cable (re-driver / re-timer).
    Active,
}

/// Which Cable VDO bit layout a VDO was decoded with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum CableVdoLayout {
    /// USB-PD 2.0 layout: bits 10..7 are SuperSpeed directionality, bit 4
    /// VBUS through cable, bit 3 SOP'' controller present, no max-VBUS field.
    Pd2,
    /// USB-PD 3.x layout: bits 10..9 max VBUS, bit 17 EPR capable; on
    /// passive cables bits 8..7 and 4..3 are reserved.
    Pd3,
}

/// A value in a Cable VDO the decoder could not map to a meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum CableDecodeWarning {
    /// The speed field holds a reserved encoding (the raw value).
    ReservedSpeed(u8),
    /// The current field holds a reserved encoding (the raw value).
    ReservedCurrent(u8),
    /// The PD 3.x VDO version field (bits 23..21) is invalid for the cable
    /// type (the raw value); see [`cable_conformance_warnings`].
    InvalidVdoVersion(u8),
    /// The PD 3.x cable termination field (bits 12..11) is invalid for the
    /// cable type (the raw value).
    InvalidTermination(u8),
    /// A PD 3.x passive cable claims EPR (bit 17) with a 20 V maximum VBUS.
    EprWith20vMax,
    /// The PD 3.x cable latency field (bits 16..13) holds a reserved
    /// encoding for the cable type (the raw value).
    ReservedLatency(u8),
}

/// Human-readable label for a [`CableDecodeWarning`], e.g.
/// `reserved speed value 5`.
pub fn cable_decode_warning_label(w: CableDecodeWarning) -> String {
    match w {
        CableDecodeWarning::ReservedSpeed(n) => format!("reserved speed value {n}"),
        CableDecodeWarning::ReservedCurrent(n) => format!("reserved current value {n}"),
        CableDecodeWarning::InvalidVdoVersion(n) => format!("invalid VDO version {n}"),
        CableDecodeWarning::InvalidTermination(n) => format!("invalid termination value {n}"),
        CableDecodeWarning::EprWith20vMax => "EPR claimed with a 20 V maximum".to_string(),
        CableDecodeWarning::ReservedLatency(n) => format!("reserved latency value {n}"),
    }
}

/// Decoded fields of an ID Header VDO.
#[derive(Debug, Clone, Copy, Default)]
pub struct IdHeaderVdo {
    /// USB Communications Capable as Host (DFP).
    pub usb_comm_capable_as_host: bool,
    /// USB Communications Capable as Device (UFP).
    pub usb_comm_capable_as_device: bool,
    /// Modal Operation Supported (i.e. supports Alternate Modes).
    pub modal_operation: bool,
    /// Product type advertised in the UFP role, if recognized.
    pub ufp_product_type: Option<ProductType>,
    /// Product type advertised in the DFP role, if recognized.
    pub dfp_product_type: Option<ProductType>,
    /// Cable / device vendor ID (low 16 bits of the VDO).
    pub vendor_id: u16,
}

/// Decoded fields of a Cable VDO.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct CableVdo {
    /// Maximum link speed supported by the cable.
    pub speed: CableSpeed,
    /// Maximum VBUS current rating.
    pub current_rating: CableCurrent,
    /// `true` when the cable carries VBUS through to the partner. Read only
    /// for active cables and the PD 2.0 layout; bit 4 is reserved on PD 3.x
    /// passive cables, so this is `false` there.
    pub vbus_through_cable: bool,
    /// Maximum VBUS voltage the cable is rated for, in volts: 20 or 50 on the
    /// PD 3.x layout, 20 on PD 2.0 with a known revision, and `None` when
    /// the PD 2.0 layout was inferred without a revision (that layout has
    /// no max-VBUS field).
    pub max_vbus_volts: Option<u32>,
    /// `true` when the PD 3.x max-VBUS field uses a deprecated encoding
    /// (1 = 30 V, 2 = 40 V), which now reads as 20 V.
    pub max_vbus_deprecated: bool,
    /// `true` when the PD 3.x EPR-capable bit (17) is set.
    pub epr_capable: bool,
    /// `true` when the cable is electrically active (re-driver / re-timer).
    pub is_active: bool,
    /// The bit layout this VDO was decoded with.
    pub layout: CableVdoLayout,
    /// `true` when a PD 3.x passive Cable VDO sets reserved bits 8..7
    /// (see [`cable_vdo_reserved_bits_set`]).
    pub reserved_bits_set: bool,
    /// `true` when a PD 3.x passive Cable VDO sets bit 3, which only active
    /// cables define (SOP'' controller). Evidence the cable may be active;
    /// never a trust flag.
    pub layout_contradiction: bool,
    /// Rated cable power in watts, from [`cable_max_watts`]; 0 when the
    /// current rating is unknown.
    pub max_watts: u32,
}

impl CableVdo {
    /// Decode warnings for the reserved encodings this VDO carries, in
    /// field order (speed, then current). Empty for a clean VDO.
    pub fn warnings(&self) -> Vec<CableDecodeWarning> {
        let mut w = Vec::new();
        if let CableSpeed::Reserved(n) = self.speed {
            w.push(CableDecodeWarning::ReservedSpeed(n));
        }
        if let CableCurrent::Reserved(n) = self.current_rating {
            w.push(CableDecodeWarning::ReservedCurrent(n));
        }
        w
    }
}

/// Human-readable label for a [`ProductType`].
pub fn product_type_label(t: ProductType) -> &'static str {
    match t {
        ProductType::Hub => "USB Hub",
        ProductType::Peripheral => "USB Peripheral",
        ProductType::PassiveCable => "Passive Cable",
        ProductType::ActiveCable => "Active Cable",
        ProductType::Ama => "Alternate Mode Adapter",
        ProductType::Vpd => "VCONN-Powered Device",
        ProductType::Host => "USB Host",
        ProductType::PowerBrick => "Power Brick",
        ProductType::Psd => "Power Sink Device",
        ProductType::Other => "Other",
        ProductType::Undefined => "Unknown",
    }
}

/// Human-readable label for a [`CableSpeed`].
pub fn cable_speed_label(s: CableSpeed) -> &'static str {
    match s {
        CableSpeed::Usb20 => "USB 2.0",
        CableSpeed::Usb32Gen1 => "USB 3.2 Gen 1 (5 Gbps)",
        CableSpeed::Usb32Gen2 => "USB 3.2 Gen 2 (10 Gbps)",
        CableSpeed::Usb4Gen3 => "USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)",
        CableSpeed::Usb4Gen4 => "USB4 Gen 4 (80 Gbps, Thunderbolt 5 class)",
        CableSpeed::Reserved(_) => "Reserved",
    }
}

/// Headline single-lane Gbps figure for a [`CableSpeed`].
///
/// Returns 0 for [`CableSpeed::Usb20`] and [`CableSpeed::Reserved`].
pub fn cable_speed_max_gbps(s: CableSpeed) -> u32 {
    match s {
        CableSpeed::Usb20 => 0,
        CableSpeed::Usb32Gen1 => 5,
        CableSpeed::Usb32Gen2 => 10,
        CableSpeed::Usb4Gen3 => 40,
        CableSpeed::Usb4Gen4 => 80,
        CableSpeed::Reserved(_) => 0,
    }
}

/// Human-readable label for a [`CableCurrent`].
pub fn cable_current_label(c: CableCurrent) -> &'static str {
    match c {
        CableCurrent::UsbDefault => "USB Default",
        CableCurrent::ThreeAmp => "3A",
        CableCurrent::FiveAmp => "5A",
        CableCurrent::Reserved(_) => "Reserved",
    }
}

/// Headline aggregate (Devices6 `cable.speed_mbps`) of a cable speed in Mbps; `None` for a reserved
/// encoding.
pub(crate) fn cable_speed_mbps(s: CableSpeed) -> Option<u32> {
    match s {
        CableSpeed::Usb20 => Some(480),
        CableSpeed::Usb32Gen1 => Some(5_000),
        CableSpeed::Usb32Gen2 => Some(10_000),
        CableSpeed::Usb4Gen3 => Some(40_000),
        CableSpeed::Usb4Gen4 => Some(80_000),
        CableSpeed::Reserved(_) => None,
    }
}

/// A cable current rating in mA (Devices6 `cable.max_current_ma`); `None` for the reserved encoding.
pub(crate) fn cable_current_ma(c: CableCurrent) -> Option<u32> {
    match c {
        CableCurrent::UsbDefault => Some(900),
        CableCurrent::ThreeAmp => Some(3_000),
        CableCurrent::FiveAmp => Some(5_000),
        CableCurrent::Reserved(_) => None,
    }
}

/// Numeric ampere figure for a [`CableCurrent`].
///
/// `0.0` means unknown: [`CableCurrent::Reserved`] carries no rating.
pub fn cable_current_max_amps(c: CableCurrent) -> f64 {
    match c {
        CableCurrent::UsbDefault => 0.9,
        CableCurrent::ThreeAmp => 3.0,
        CableCurrent::FiveAmp => 5.0,
        CableCurrent::Reserved(_) => 0.0,
    }
}

fn ufp_from_bits(bits: u32) -> Option<ProductType> {
    match bits {
        1 => Some(ProductType::Hub),
        2 => Some(ProductType::Peripheral),
        3 => Some(ProductType::PassiveCable),
        4 => Some(ProductType::ActiveCable),
        5 => Some(ProductType::Ama),
        6 => Some(ProductType::Vpd),
        _ => None,
    }
}

/// What a decoded UFP product type means for a port partner (SOP).
///
/// The ID Header decoder shares one UFP table between SOP and SOP' and reads
/// it the cable way. On SOP, type 3 is a power sink device (USB-PD R3.1 Table
/// 6.30, the kernel's `IDH_PTYPE_PSD`) and type 4 is reserved.
pub(crate) fn partner_ufp_type(t: ProductType) -> ProductType {
    match t {
        ProductType::PassiveCable => ProductType::Psd,
        ProductType::ActiveCable => ProductType::Other,
        t => t,
    }
}

/// DFP product type field (ID Header bits 25..23). The DFP table differs
/// from the UFP one: 1 hub, 2 host, 3 power brick; 0 is "not a DFP" and
/// 4..7 are reserved. Matches the kernel's `IDH_PTYPE_DFP_HUB` /
/// `IDH_PTYPE_DFP_HOST` / `IDH_PTYPE_DFP_PB` in `include/linux/usb/pd_vdo.h`.
fn dfp_from_bits(bits: u32) -> Option<ProductType> {
    match bits {
        1 => Some(ProductType::Hub),
        2 => Some(ProductType::Host),
        3 => Some(ProductType::PowerBrick),
        _ => None,
    }
}

/// Decode the ID Header VDO into typed fields.
///
/// See USB-PD R3.x § 6.4.4.2.1.
pub fn decode_id_header(vdo: u32) -> IdHeaderVdo {
    IdHeaderVdo {
        usb_comm_capable_as_host: (vdo >> 31) & 1 != 0,
        usb_comm_capable_as_device: (vdo >> 30) & 1 != 0,
        modal_operation: (vdo >> 26) & 1 != 0,
        ufp_product_type: ufp_from_bits((vdo >> 27) & 0x7),
        dfp_product_type: dfp_from_bits((vdo >> 23) & 0x7),
        vendor_id: (vdo & 0xFFFF) as u16,
    }
}

/// Decode the *USB Highest Speed* field of a UFP VDO1.
///
/// `vdo1` is the fourth VDO of a Discover Identity response
/// (`product_type_vdo1`) when the ID Header's `ufp_product_type` is
/// [`ProductType::Hub`] or [`ProductType::Peripheral`] — callers gate on
/// that; this function only decodes the bits.
///
/// Returns `None` when `vdo1` is zero or its UFP VDO version bits
/// `[31:29]` are zero — PD 2.0 identities carry no UFP VDO, and the
/// sysfs reader pads the missing slot with zero. Bits `[2:0]` map
/// 0 → USB 2.0, 1 → Gen 1, 2 → Gen 2, 3 → USB4 Gen 3, 4 → USB4 Gen 4;
/// other values are reserved → `None`.
///
/// See USB-PD R3.x § 6.4.4.3.1.4 (UFP VDO).
pub fn decode_ufp_vdo_highest_speed(vdo1: u32) -> Option<CableSpeed> {
    if vdo1 == 0 || (vdo1 >> 29) & 0x7 == 0 {
        return None;
    }
    match vdo1 & 0x7 {
        0 => Some(CableSpeed::Usb20),
        1 => Some(CableSpeed::Usb32Gen1),
        2 => Some(CableSpeed::Usb32Gen2),
        3 => Some(CableSpeed::Usb4Gen3),
        4 => Some(CableSpeed::Usb4Gen4),
        _ => None,
    }
}

/// Mask of Cable VDO bits 8..7: SuperSpeed directionality in PD 2.0, SBU
/// fields on PD 3.x active cables, reserved on PD 3.x passive cables.
const BITS_8_7: u32 = 0x0000_0180;

/// Choose the Cable VDO bit layout.
///
/// - A known revision decides: major `<= 2` is [`CableVdoLayout::Pd2`],
///   anything newer [`CableVdoLayout::Pd3`].
/// - Without a revision, a passive cable that sets bits 8..7 is read as
///   PD 2.0 (those bits are directionality there and reserved on a PD 3.x
///   passive cable). Every other cable, including an active one (bits 8..7
///   are its SBU fields), is read as PD 3.x.
pub fn cable_vdo_layout(vdo: u32, kind: CableKind, rev: Option<PdRevision>) -> CableVdoLayout {
    match rev {
        Some(r) if r.major <= 2 => CableVdoLayout::Pd2,
        Some(_) => CableVdoLayout::Pd3,
        None if kind == CableKind::Passive && vdo & BITS_8_7 != 0 => CableVdoLayout::Pd2,
        None => CableVdoLayout::Pd3,
    }
}

/// `true` when the raw Cable VDO sets bits its layout defines as reserved —
/// a soft trust signal that the e-marker either is buggy or reuses a
/// counterfeit reference design.
///
/// Only PD 3.x passive cables qualify, and only bits 8..7: those are
/// directionality on PD 2.0 cables and SBU fields on active cables. Bit 3
/// is never a reserved-bits flag: it is the SOP'' controller field on
/// active and PD 2.0 cables, and on a PD 3.x passive cable it is a
/// classification contradiction ([`CableVdo::layout_contradiction`]), not
/// a trust signal.
///
/// Callers pass the same `kind` and `rev` used with [`decode_cable_vdo`].
pub fn cable_vdo_reserved_bits_set(vdo: u32, kind: CableKind, rev: Option<PdRevision>) -> bool {
    kind == CableKind::Passive
        && cable_vdo_layout(vdo, kind, rev) == CableVdoLayout::Pd3
        && vdo & BITS_8_7 != 0
}

/// Highest voltage USB Power Delivery ever delivers: the EPR fixed 48 V
/// supply. A 50 V e-marker rating is insulation headroom, not a delivery
/// voltage.
pub const MAX_PD_DELIVERY_VOLTS: u32 = 48;

/// Rated cable power in watts.
///
/// This is the single place the cable power rule lives:
///
/// - A cable rated above 20 V reaches `min(max_vbus, MAX_PD_DELIVERY_VOLTS)`
///   only with the EPR-capable bit set (a 50 V 5 A EPR cable: 240 W).
///   Without the bit it cannot enter EPR, so the SPR ceiling of 20 V
///   applies (the same cable: 100 W).
/// - Unknown max VBUS (`None`) uses the SPR floor of 20 V.
/// - An unknown current ([`CableCurrent::Reserved`]) gives 0 W (unknown).
///
/// **Inferred decision awaiting user confirmation (D-09).** Upstream
/// WhatCable shows 240 W for any 50 V 5 A cable regardless of the EPR bit;
/// this rule deviates from it. Change it here (and
/// [`MAX_PD_DELIVERY_VOLTS`]) only.
pub fn cable_max_watts(
    max_vbus_volts: Option<u32>,
    epr_capable: bool,
    current: CableCurrent,
) -> u32 {
    let volts = match max_vbus_volts {
        Some(v) if v > 20 && epr_capable => v.min(MAX_PD_DELIVERY_VOLTS),
        _ => 20,
    };
    (f64::from(volts) * cable_current_max_amps(current)).round() as u32
}

/// Decode a Cable VDO.
///
/// `kind` should come from the cable's ID Header product type and `rev`
/// from the cable's `usb_power_delivery_revision` ([`PdRevision::parse`]).
/// The layout is chosen first ([`cable_vdo_layout`]), then the fields:
///
/// | Field | PD 2.0 layout | PD 3.x layout |
/// |---|---|---|
/// | speed (bits 2..0) | 0..2; 3..7 reserved | 0..4; 5..7 reserved |
/// | current (bits 6..5) | 0 default, 1 3 A, 2 5 A, 3 reserved | same |
/// | VBUS through (bit 4) | read | active only (reserved on passive) |
/// | max VBUS (bits 10..9) | none: 20 V with a known revision, else unknown | 0..2 20 V (1, 2 deprecated), 3 50 V |
/// | EPR capable (bit 17) | ignored | read |
///
/// Total over every `u32`, kind and revision: reserved encodings become
/// [`CableSpeed::Reserved`] / [`CableCurrent::Reserved`], never a panic.
///
/// See USB-PD R3.x § 6.4.4.3.1 (Passive Cable VDO), § 6.4.4.3.1.1 (Active
/// Cable VDO), and the kernel's `include/linux/usb/pd_vdo.h` (PD 2.0 layout).
pub fn decode_cable_vdo(vdo: u32, kind: CableKind, rev: Option<PdRevision>) -> CableVdo {
    let layout = cable_vdo_layout(vdo, kind, rev);
    let is_active = kind == CableKind::Active;
    let speed_bits = (vdo & 0x7) as u8;
    let speed = match (layout, speed_bits) {
        (_, 0) => CableSpeed::Usb20,
        (_, 1) => CableSpeed::Usb32Gen1,
        (_, 2) => CableSpeed::Usb32Gen2,
        (CableVdoLayout::Pd3, 3) => CableSpeed::Usb4Gen3,
        (CableVdoLayout::Pd3, 4) => CableSpeed::Usb4Gen4,
        (_, n) => CableSpeed::Reserved(n),
    };
    let current_rating = match ((vdo >> 5) & 0x3) as u8 {
        0 => CableCurrent::UsbDefault,
        1 => CableCurrent::ThreeAmp,
        2 => CableCurrent::FiveAmp,
        n => CableCurrent::Reserved(n),
    };
    let bit = |n: u32| (vdo >> n) & 1 != 0;
    let (max_vbus_volts, max_vbus_deprecated, epr_capable) = match layout {
        CableVdoLayout::Pd3 => {
            let enc = (vdo >> 9) & 0x3;
            (
                Some(if enc == 3 { 50 } else { 20 }),
                enc == 1 || enc == 2,
                bit(17),
            )
        }
        CableVdoLayout::Pd2 => (rev.map(|_| 20), false, false),
    };
    let pd3_passive = layout == CableVdoLayout::Pd3 && kind == CableKind::Passive;
    CableVdo {
        speed,
        current_rating,
        vbus_through_cable: !pd3_passive && bit(4),
        max_vbus_volts,
        max_vbus_deprecated,
        epr_capable,
        is_active,
        layout,
        reserved_bits_set: pd3_passive && vdo & BITS_8_7 != 0,
        layout_contradiction: pd3_passive && bit(3),
        max_watts: cable_max_watts(max_vbus_volts, epr_capable, current_rating),
    }
}

/// Decoded fields of a VPD (VCONN-Powered Device) VDO.
///
/// A VPD answers Discover Identity on SOP' like a cable e-marker does, but
/// it is a device on the cable path (e.g. a charge-through dongle), not a
/// cable: its 4th VDO is a VPD VDO, never a Cable VDO.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct VpdVdo {
    /// Hardware version (bits 31..28).
    pub hw_version: u8,
    /// Firmware version (bits 27..24).
    pub fw_version: u8,
    /// VDO version (bits 23..21); only 0 is valid.
    pub vdo_version: u8,
    /// Maximum VBUS voltage in volts, from bits 16..15: 0 gives 20, the
    /// deprecated encodings 1 and 2 give 20, 3 gives 50.
    pub max_vbus_volts: u32,
    /// Charge-through current support (bit 14): 0 is 3 A, 1 is 5 A.
    pub charge_through_current: CableCurrent,
    /// VBUS impedance in milliohms (bits 12..7, in 2 mΩ units).
    pub vbus_impedance_mohm: u32,
    /// Ground impedance in milliohms (bits 6..1, in 1 mΩ units).
    pub ground_impedance_mohm: u32,
    /// `true` when the VPD supports charge-through (bit 0).
    pub charge_through: bool,
}

/// Decode a VPD VDO.
///
/// Derived from WhatCable `PD/USBPDVDO.swift` `decodeVPDVDO` (Darryl
/// Morley); bit layout per USB-PD R3.2 Table 6.45 (bits 16..15, 14 and 0
/// also in the kernel's `include/linux/usb/pd_vdo.h` "VPD VDO"). Total over
/// every `u32`.
pub fn decode_vpd_vdo(vdo: u32) -> VpdVdo {
    VpdVdo {
        hw_version: ((vdo >> 28) & 0xF) as u8,
        fw_version: ((vdo >> 24) & 0xF) as u8,
        vdo_version: ((vdo >> 21) & 0x7) as u8,
        max_vbus_volts: if (vdo >> 15) & 0x3 == 3 { 50 } else { 20 },
        charge_through_current: if (vdo >> 14) & 1 != 0 {
            CableCurrent::FiveAmp
        } else {
            CableCurrent::ThreeAmp
        },
        vbus_impedance_mohm: ((vdo >> 7) & 0x3F) * 2,
        ground_impedance_mohm: (vdo >> 1) & 0x3F,
        charge_through: vdo & 1 != 0,
    }
}

/// The Thunderbolt 3 SVID (kernel `USB_TYPEC_TBT_SID`).
pub const TBT3_SVID: u16 = 0x8087;

/// Data rate in Mbps over two lanes from a cable plug's TBT3 Discover Mode
/// VDO: the `TBT_CABLE_SPEED` field, bits 18..16 (kernel
/// `include/linux/usb/typec_tbt.h`). 3 (`TBT_CABLE_10_AND_20GBPS`) gives
/// 40000; 1 (`TBT_CABLE_USB3_GEN1`) and 2 (`TBT_CABLE_USB3_PASSIVE`) give
/// 20000; 0 and the reserved 4..7 give `None`. Only this field is decoded.
///
/// \[ASSUMED: the encodings name per-lane rates (3 = 20 Gb/s per lane, 1 and
/// 2 = 10 Gb/s per lane); the header only names them.\] Total over `u32`.
pub fn tbt3_cable_speed_mbps(vdo: u32) -> Option<u32> {
    match (vdo >> 16) & 0x7 {
        3 => Some(40_000),
        1 | 2 => Some(20_000),
        _ => None,
    }
}

/// `true` when an Active Cable VDO2 (identity `product_type_vdo2`) says the
/// cable carries two USB lanes: bit 3, "USB lanes supported" (kernel
/// `include/linux/usb/pd_vdo.h` "Active Cable VDO 2", `ACAB2_LANES_ONE` 0,
/// `ACAB2_LANES_TWO` 1). Only this bit is decoded. Total over `u32`.
pub fn active_cable_two_lanes(vdo2: u32) -> bool {
    vdo2 & (1 << 3) != 0
}

/// PD 3.x conformance warnings of a Cable VDO (LINK-04), in field order:
/// latency, VDO version, termination, then the EPR claim. Call it only for
/// the [`CableVdoLayout::Pd3`] layout; `kind` is the layout the e-marker
/// claims (its ID Header product type).
///
/// Field positions per the kernel `include/linux/usb/pd_vdo.h` passive and
/// active Cable VDO; validity rules ported from upstream WhatCable
/// `PD/USBPDVDO.swift` `decodeCableVDO` (Darryl Morley, MIT):
///
/// | Field | Passive valid | Active valid |
/// |---|---|---|
/// | latency (bits 16..13) | 1..=8 | 1..=10 |
/// | VDO version (bits 23..21) | 0 | 0, 2, 3 |
/// | termination (bits 12..11) | 0, 1 | 2, 3 |
///
/// A passive cable with the EPR-capable bit 17 and a max VBUS encoding
/// (bits 10..9) other than 3 (50 V) gives [`CableDecodeWarning::EprWith20vMax`];
/// active cables are never flagged for it. Masked shifts only: total over
/// `u32`. These never enter [`CableVdo::warnings`] (the Devices5
/// `cable.decode_warning` source).
pub fn cable_conformance_warnings(vdo: u32, kind: CableKind) -> Vec<CableDecodeWarning> {
    let active = kind == CableKind::Active;
    let latency = ((vdo >> 13) & 0xF) as u8;
    let version = ((vdo >> 21) & 0x7) as u8;
    let termination = ((vdo >> 11) & 0x3) as u8;
    let mut w = Vec::new();
    let latency_reserved = latency == 0 || if active { latency >= 11 } else { latency >= 9 };
    if latency_reserved {
        w.push(CableDecodeWarning::ReservedLatency(latency));
    }
    let version_valid = if active {
        matches!(version, 0 | 2 | 3)
    } else {
        version == 0
    };
    if !version_valid {
        w.push(CableDecodeWarning::InvalidVdoVersion(version));
    }
    let termination_valid = if active {
        termination >= 2
    } else {
        termination <= 1
    };
    if !termination_valid {
        w.push(CableDecodeWarning::InvalidTermination(termination));
    }
    if !active && (vdo >> 17) & 1 != 0 && (vdo >> 9) & 0x3 != 3 {
        w.push(CableDecodeWarning::EprWith20vMax);
    }
    w
}

/// The far-end plug of a PD 3.x Cable VDO, bits 19..18 (kernel `pd_vdo.h`
/// `CABLE_CTYPE` 2, `CABLE_CAPTIVE` 3; spec table 4.39).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum CablePlug {
    /// `10b`: a USB Type-C plug.
    TypeC,
    /// `11b`: captive cable.
    Captive,
    /// `00b` / `01b`: reserved in PD 3.x (Type-A / Type-B in older
    /// revisions).
    Reserved,
}

/// Decode the plug field (bits 19..18) of a PD 3.x Cable VDO. Total over
/// `u32`.
pub fn cable_plug(vdo: u32) -> CablePlug {
    match (vdo >> 18) & 0x3 {
        2 => CablePlug::TypeC,
        3 => CablePlug::Captive,
        _ => CablePlug::Reserved,
    }
}

/// Upper bound of the PD 3.x cable latency bucket in ns, from bits 16..13
/// (kernel `pd_vdo.h` `CABLE_LATENCY_1M`..`CABLE_LATENCY_7M_PLUS`): 1..=7
/// give 10..=70 (about 10 ns per meter); 8 (">7 m") is open-ended, so
/// `None`; an active cable's optical 9 and 10 give 1000 and 2000
/// (upstream WhatCable `latencyNanoseconds`); 0 and the reserved values give
/// `None`. Total over `u32`.
pub fn cable_latency_max_ns(vdo: u32, kind: CableKind) -> Option<u32> {
    match ((vdo >> 13) & 0xF, kind) {
        (n @ 1..=7, _) => Some(n * 10),
        (9, CableKind::Active) => Some(1000),
        (10, CableKind::Active) => Some(2000),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conformance_vdo_version_per_cable_type() {
        // Latency 1 m and a valid termination, so only the version varies.
        let passive = |v: u32| (v << 21) | (1 << 13);
        let active = |v: u32| (v << 21) | (1 << 13) | (2 << 11);
        assert!(cable_conformance_warnings(passive(0), CableKind::Passive).is_empty());
        assert_eq!(
            cable_conformance_warnings(passive(1), CableKind::Passive),
            [CableDecodeWarning::InvalidVdoVersion(1)]
        );
        for v in [0, 2, 3] {
            assert!(cable_conformance_warnings(active(v), CableKind::Active).is_empty());
        }
        assert_eq!(
            cable_conformance_warnings(active(1), CableKind::Active),
            [CableDecodeWarning::InvalidVdoVersion(1)]
        );
    }

    #[test]
    fn conformance_termination_per_cable_type() {
        let vdo = |t: u32| (t << 11) | (1 << 13);
        for t in [0, 1] {
            assert!(cable_conformance_warnings(vdo(t), CableKind::Passive).is_empty());
        }
        assert_eq!(
            cable_conformance_warnings(vdo(2), CableKind::Passive),
            [CableDecodeWarning::InvalidTermination(2)]
        );
        for t in [2, 3] {
            assert!(cable_conformance_warnings(vdo(t), CableKind::Active).is_empty());
        }
        assert_eq!(
            cable_conformance_warnings(vdo(0), CableKind::Active),
            [CableDecodeWarning::InvalidTermination(0)]
        );
    }

    #[test]
    fn conformance_epr_with_a_20v_maximum() {
        let epr = (1 << 17) | (1 << 13);
        for enc in 0..3 {
            assert_eq!(
                cable_conformance_warnings(epr | (enc << 9), CableKind::Passive),
                [CableDecodeWarning::EprWith20vMax]
            );
        }
        assert!(cable_conformance_warnings(epr | (3 << 9), CableKind::Passive).is_empty());
        let active = epr | (2 << 11);
        assert!(cable_conformance_warnings(active, CableKind::Active).is_empty());
    }

    #[test]
    fn conformance_latency_reserved_values() {
        let p = |l: u32| l << 13;
        let a = |l: u32| (l << 13) | (2 << 11);
        assert_eq!(
            cable_conformance_warnings(p(0), CableKind::Passive),
            [CableDecodeWarning::ReservedLatency(0)]
        );
        assert_eq!(
            cable_conformance_warnings(p(9), CableKind::Passive),
            [CableDecodeWarning::ReservedLatency(9)]
        );
        assert!(cable_conformance_warnings(p(8), CableKind::Passive).is_empty());
        assert!(cable_conformance_warnings(a(9), CableKind::Active).is_empty());
        assert!(cable_conformance_warnings(a(10), CableKind::Active).is_empty());
        assert_eq!(
            cable_conformance_warnings(a(11), CableKind::Active),
            [CableDecodeWarning::ReservedLatency(11)]
        );
        assert_eq!(
            cable_conformance_warnings(a(0), CableKind::Active),
            [CableDecodeWarning::ReservedLatency(0)]
        );
    }

    #[test]
    fn latency_bucket_upper_bounds() {
        for n in 1..=7 {
            assert_eq!(
                cable_latency_max_ns(n << 13, CableKind::Passive),
                Some(n * 10)
            );
        }
        assert_eq!(cable_latency_max_ns(8 << 13, CableKind::Passive), None);
        assert_eq!(cable_latency_max_ns(9 << 13, CableKind::Active), Some(1000));
        assert_eq!(
            cable_latency_max_ns(10 << 13, CableKind::Active),
            Some(2000)
        );
        assert_eq!(cable_latency_max_ns(9 << 13, CableKind::Passive), None);
        assert_eq!(cable_latency_max_ns(0, CableKind::Active), None);
        assert_eq!(cable_latency_max_ns(15 << 13, CableKind::Active), None);
    }

    #[test]
    fn plug_bits_19_18() {
        assert_eq!(cable_plug(2 << 18), CablePlug::TypeC);
        assert_eq!(cable_plug(3 << 18), CablePlug::Captive);
        assert_eq!(cable_plug(0), CablePlug::Reserved);
        assert_eq!(cable_plug(1 << 18), CablePlug::Reserved);
    }

    #[test]
    fn conformance_decoders_are_total() {
        for vdo in [0, u32::MAX, 0xDEAD_BEEF, 0x8000_0001] {
            for kind in [CableKind::Passive, CableKind::Active] {
                let _ = cable_conformance_warnings(vdo, kind);
                let _ = cable_latency_max_ns(vdo, kind);
            }
            let _ = cable_plug(vdo);
        }
    }

    #[test]
    fn new_warning_labels() {
        assert_eq!(
            cable_decode_warning_label(CableDecodeWarning::ReservedLatency(0)),
            "reserved latency value 0"
        );
        assert_eq!(
            cable_decode_warning_label(CableDecodeWarning::EprWith20vMax),
            "EPR claimed with a 20 V maximum"
        );
    }

    #[test]
    fn tbt3_cable_speed_reads_bits_18_16() {
        assert_eq!(tbt3_cable_speed_mbps(3 << 16), Some(40_000));
        assert_eq!(tbt3_cable_speed_mbps(1 << 16), Some(20_000));
        assert_eq!(tbt3_cable_speed_mbps(2 << 16), Some(20_000));
        for v in [0u32, 4, 5, 6, 7] {
            assert_eq!(tbt3_cable_speed_mbps(v << 16), None, "{v}");
        }
        // Other fields do not leak into the speed.
        assert_eq!(tbt3_cable_speed_mbps(0xFFF8_FFFF), None);
        assert_eq!(tbt3_cable_speed_mbps(0xFFF8_FFFF | (3 << 16)), Some(40_000));
    }

    #[test]
    fn active_cable_vdo2_lane_bit() {
        assert!(active_cable_two_lanes(1 << 3));
        assert!(!active_cable_two_lanes(0));
        assert!(!active_cable_two_lanes(!(1 << 3)));
        assert!(active_cable_two_lanes(u32::MAX));
    }

    #[test]
    fn id_header_vendor_low16() {
        let h = decode_id_header(0x12345678);
        assert_eq!(h.vendor_id, 0x5678);
    }

    #[test]
    fn id_header_active_cable_ufp() {
        let h = decode_id_header(4 << 27);
        assert_eq!(h.ufp_product_type, Some(ProductType::ActiveCable));
    }

    #[test]
    fn ufp_type_3_is_a_cable_in_the_header_and_a_power_sink_on_a_partner() {
        let ufp = |bits: u32| decode_id_header(bits << 27).ufp_product_type;
        assert_eq!(ufp(3), Some(ProductType::PassiveCable));
        assert_eq!(ufp(3).map(partner_ufp_type), Some(ProductType::Psd));
        assert_eq!(ufp(4).map(partner_ufp_type), Some(ProductType::Other));
        // The other types mean the same on both.
        for bits in [0, 1, 2, 5, 6, 7] {
            assert_eq!(ufp(bits).map(partner_ufp_type), ufp(bits), "UFP {bits}");
        }
    }

    #[test]
    fn id_header_dfp_field() {
        // The DFP table (bits 25..23) is 1 hub, 2 host, 3 power brick.
        let dfp = |bits: u32| decode_id_header(bits << 23).dfp_product_type;
        assert_eq!(dfp(1), Some(ProductType::Hub));
        assert_eq!(dfp(2), Some(ProductType::Host));
        assert_eq!(dfp(3), Some(ProductType::PowerBrick));
        for bits in [0u32, 4, 5, 6, 7] {
            assert_eq!(dfp(bits), None, "DFP field {bits}");
        }
        // The UFP table differs: field 2 is still a peripheral there.
        assert_eq!(
            decode_id_header(2 << 27).ufp_product_type,
            Some(ProductType::Peripheral)
        );
    }

    #[test]
    fn id_header_flag_bits() {
        let h = decode_id_header((1u32 << 31) | (1 << 30) | (1 << 26));
        assert!(h.usb_comm_capable_as_host);
        assert!(h.usb_comm_capable_as_device);
        assert!(h.modal_operation);
    }

    #[test]
    fn id_header_unknown_product_type_is_none() {
        // bits 27..29 = 7 → reserved
        let h = decode_id_header(7 << 27);
        assert_eq!(h.ufp_product_type, None);
    }

    const P: CableKind = CableKind::Passive;
    const A: CableKind = CableKind::Active;

    fn rev(s: &str) -> Option<PdRevision> {
        PdRevision::parse(s)
    }

    #[test]
    fn pd_revision_parse() {
        assert_eq!(rev("3.1"), Some(PdRevision { major: 3, minor: 1 }));
        assert_eq!(rev("2.0"), Some(PdRevision { major: 2, minor: 0 }));
        assert_eq!(rev("3"), Some(PdRevision { major: 3, minor: 0 }));
        assert_eq!(rev("3.1\n"), Some(PdRevision { major: 3, minor: 1 }));
        assert_eq!(rev("0.0"), None);
        assert_eq!(rev(""), None);
        assert_eq!(rev("x.y"), None);
    }

    #[test]
    fn layout_selection() {
        // A known revision decides.
        assert_eq!(cable_vdo_layout(0x180, P, rev("3.0")), CableVdoLayout::Pd3);
        assert_eq!(cable_vdo_layout(0, P, rev("2.0")), CableVdoLayout::Pd2);
        assert_eq!(cable_vdo_layout(0, A, rev("2.0")), CableVdoLayout::Pd2);
        assert_eq!(cable_vdo_layout(0, A, rev("3.1")), CableVdoLayout::Pd3);
        // Unknown revision: passive with bits 8..7 is PD 2.0.
        assert_eq!(cable_vdo_layout(1 << 7, P, None), CableVdoLayout::Pd2);
        assert_eq!(cable_vdo_layout(1 << 8, P, None), CableVdoLayout::Pd2);
        assert_eq!(cable_vdo_layout(0, P, None), CableVdoLayout::Pd3);
        // Active with no revision is PD 3.x (bits 8..7 are SBU fields).
        assert_eq!(cable_vdo_layout(0x180, A, None), CableVdoLayout::Pd3);
    }

    #[test]
    fn cable_vdo_decodes_speed_current_voltage() {
        let v = decode_cable_vdo(2 | (1 << 5), P, rev("3.0"));
        assert_eq!(v.speed, CableSpeed::Usb32Gen2);
        assert_eq!(v.current_rating, CableCurrent::ThreeAmp);
        assert_eq!(v.max_vbus_volts, Some(20));
        assert_eq!(v.max_watts, 60);
        assert!(!v.is_active);
        assert!(v.warnings().is_empty());
    }

    #[test]
    fn epr_cable_50v_5a_marks_240w() {
        let raw = 2 | (2 << 5) | (3 << 9) | (1 << 17);
        let v = decode_cable_vdo(raw, P, rev("3.1"));
        assert_eq!(v.layout, CableVdoLayout::Pd3);
        assert_eq!(v.current_rating, CableCurrent::FiveAmp);
        assert_eq!(v.max_vbus_volts, Some(50));
        assert!(!v.max_vbus_deprecated);
        assert!(v.epr_capable);
        assert_eq!(v.max_watts, 240);
    }

    #[test]
    fn cable_50v_5a_without_epr_bit_marks_100w() {
        let v = decode_cable_vdo(2 | (2 << 5) | (3 << 9), P, rev("3.1"));
        assert_eq!(v.max_vbus_volts, Some(50));
        assert!(!v.epr_capable);
        assert_eq!(v.max_watts, 100);
        // Same for an active cable.
        let v = decode_cable_vdo((2 << 5) | (3 << 9), A, rev("3.1"));
        assert_eq!(v.max_watts, 100);
        assert!(v.is_active);
    }

    #[test]
    fn deprecated_max_vbus_encodings_read_20v() {
        for enc in [1u32, 2] {
            let v = decode_cable_vdo((2 << 5) | (enc << 9) | (1 << 17), P, rev("3.1"));
            assert_eq!(v.max_vbus_volts, Some(20), "encoding {enc}");
            assert!(v.max_vbus_deprecated, "encoding {enc}");
            assert_eq!(v.max_watts, 100, "encoding {enc}");
        }
        let v = decode_cable_vdo(2 << 5, P, rev("3.1"));
        assert_eq!(v.max_vbus_volts, Some(20));
        assert!(!v.max_vbus_deprecated);
    }

    #[test]
    fn pd20_vector_with_revision() {
        let v = decode_cable_vdo(0x0040_2FB2, P, rev("2.0"));
        assert_eq!(v.layout, CableVdoLayout::Pd2);
        assert_eq!(v.speed, CableSpeed::Usb32Gen2);
        assert_eq!(v.current_rating, CableCurrent::ThreeAmp);
        assert_eq!(v.max_vbus_volts, Some(20));
        assert!(!v.epr_capable);
        assert!(v.vbus_through_cable);
        assert!(!v.reserved_bits_set);
        assert!(!v.layout_contradiction);
        assert_eq!(v.max_watts, 60);
        assert!(!cable_vdo_reserved_bits_set(0x0040_2FB2, P, rev("2.0")));
    }

    #[test]
    fn pd20_vector_without_revision() {
        let v = decode_cable_vdo(0x0040_2FB2, P, None);
        assert_eq!(v.layout, CableVdoLayout::Pd2);
        assert_eq!(v.max_vbus_volts, None);
        assert!(!v.epr_capable);
        assert!(!v.reserved_bits_set);
        assert_eq!(v.max_watts, 60);
        assert!(!cable_vdo_reserved_bits_set(0x0040_2FB2, P, None));
    }

    #[test]
    fn pd3_passive_vector_without_revision() {
        let v = decode_cable_vdo(0x0008_2052, P, None);
        assert_eq!(v.layout, CableVdoLayout::Pd3);
        assert_eq!(v.speed, CableSpeed::Usb32Gen2);
        assert_eq!(v.current_rating, CableCurrent::FiveAmp);
        assert_eq!(v.max_vbus_volts, Some(20));
        assert!(!v.vbus_through_cable); // bit 4 is reserved on PD 3.x passive
        assert!(!v.reserved_bits_set);
        assert_eq!(v.max_watts, 100);
    }

    #[test]
    fn active_bits_3_and_4_are_fields_not_flags() {
        let raw = 3 | (1 << 3) | (1 << 4) | (2 << 5);
        let v = decode_cable_vdo(raw, A, rev("3.1"));
        assert_eq!(v.layout, CableVdoLayout::Pd3);
        assert_eq!(v.speed, CableSpeed::Usb4Gen3);
        assert!(v.vbus_through_cable);
        assert!(!v.reserved_bits_set);
        assert!(!v.layout_contradiction);
        assert!(!cable_vdo_reserved_bits_set(raw, A, rev("3.1")));
        // Bits 8..7 are SBU fields on an active cable, with or without a revision.
        assert!(!cable_vdo_reserved_bits_set(0x180, A, rev("3.1")));
        assert!(!cable_vdo_reserved_bits_set(0x180, A, None));
    }

    #[test]
    fn cable_vdo_vbus_through_bit() {
        // PD 3.x passive: bit 4 is reserved, never read.
        assert!(!decode_cable_vdo(1 << 4, P, rev("3.0")).vbus_through_cable);
        // Active and PD 2.0 cables read it.
        assert!(decode_cable_vdo(1 << 4, A, rev("3.0")).vbus_through_cable);
        assert!(decode_cable_vdo(1 << 4, P, rev("2.0")).vbus_through_cable);
        assert!(!decode_cable_vdo(0, A, rev("3.0")).vbus_through_cable);
    }

    #[test]
    fn pd3_passive_bit3_is_a_contradiction_not_a_flag() {
        let v = decode_cable_vdo(2 | (1 << 3) | (1 << 5), P, rev("3.1"));
        assert!(!v.reserved_bits_set);
        assert!(v.layout_contradiction);
        assert!(!cable_vdo_reserved_bits_set(1 << 3, P, rev("3.1")));
        // Bit 3 under PD 2.0 is the SOP'' controller field: no contradiction.
        assert!(!decode_cable_vdo(1 << 3, P, rev("2.0")).layout_contradiction);
    }

    #[test]
    fn reserved_bits_pd3_passive_bits_8_7() {
        assert!(cable_vdo_reserved_bits_set(1 << 7, P, rev("3.0")));
        assert!(cable_vdo_reserved_bits_set(1 << 8, P, rev("3.0")));
        assert!(decode_cable_vdo(1 << 7, P, rev("3.0")).reserved_bits_set);
        // A well-formed passive cable VDO (Gen2, 5A, 50V, EPR) sets none.
        let clean = 2u32 | (2 << 5) | (3 << 9) | (1 << 17);
        assert!(!cable_vdo_reserved_bits_set(clean, P, rev("3.1")));
        // Unknown revision with bits 8..7 reads as PD 2.0: no flag.
        assert!(!cable_vdo_reserved_bits_set(1 << 7, P, None));
    }

    #[test]
    fn reserved_speed_values_are_visible() {
        for n in 5u8..=7 {
            let v = decode_cable_vdo(u32::from(n) | (1 << 5), P, rev("3.0"));
            assert_eq!(v.speed, CableSpeed::Reserved(n));
            assert_eq!(v.warnings(), vec![CableDecodeWarning::ReservedSpeed(n)]);
            assert_eq!(v.max_watts, 60); // the current field is still valid
        }
        // PD 2.0 reserves 3..7.
        let v = decode_cable_vdo(3, P, rev("2.0"));
        assert_eq!(v.speed, CableSpeed::Reserved(3));
        let v = decode_cable_vdo(7, P, rev("3.0"));
        assert_eq!(v.speed, CableSpeed::Reserved(7));
    }

    #[test]
    fn reserved_current_gives_zero_watts_and_a_warning() {
        let v = decode_cable_vdo(5 | (3 << 5) | (3 << 9) | (1 << 17), P, rev("3.0"));
        assert_eq!(v.current_rating, CableCurrent::Reserved(3));
        assert_eq!(v.max_watts, 0);
        assert_eq!(
            v.warnings(),
            vec![
                CableDecodeWarning::ReservedSpeed(5),
                CableDecodeWarning::ReservedCurrent(3)
            ]
        );
        assert_eq!(
            cable_decode_warning_label(CableDecodeWarning::ReservedSpeed(5)),
            "reserved speed value 5"
        );
        assert_eq!(
            cable_decode_warning_label(CableDecodeWarning::ReservedCurrent(3)),
            "reserved current value 3"
        );
    }

    #[test]
    fn cable_max_watts_rule() {
        use CableCurrent::*;
        assert_eq!(cable_max_watts(Some(50), true, FiveAmp), 240);
        assert_eq!(cable_max_watts(Some(50), false, FiveAmp), 100);
        assert_eq!(cable_max_watts(Some(20), true, FiveAmp), 100);
        assert_eq!(cable_max_watts(None, true, FiveAmp), 100);
        assert_eq!(cable_max_watts(Some(50), true, ThreeAmp), 144);
        assert_eq!(cable_max_watts(Some(20), false, UsbDefault), 18);
        assert_eq!(cable_max_watts(Some(50), true, Reserved(3)), 0);
    }

    #[test]
    fn decoder_is_total() {
        // Sampled sweep: every value of the low 11 bits (speed, bit 3/4,
        // current, bits 8..7, max VBUS) with and without the EPR bit, plus a
        // stride across the full u32 range, for every kind and revision.
        let revs = [
            None,
            rev("1.0"),
            rev("2.0"),
            rev("3.0"),
            rev("3.2"),
            rev("9.9"),
        ];
        let low = (0u32..1 << 11).flat_map(|v| [v, v | (1 << 17), v | 0xFFFF_F800]);
        let stride = (0..=u32::MAX / 0x0001_0F0F).map(|i| i.wrapping_mul(0x0001_0F0F));
        for vdo in low.chain(stride) {
            for kind in [P, A] {
                for r in revs {
                    let v = decode_cable_vdo(vdo, kind, r);
                    assert!(v.max_watts <= 240);
                    assert_eq!(
                        v.reserved_bits_set,
                        cable_vdo_reserved_bits_set(vdo, kind, r)
                    );
                    let _ = cable_speed_label(v.speed);
                    let _ = cable_current_label(v.current_rating);
                    for w in v.warnings() {
                        let _ = cable_decode_warning_label(w);
                    }
                }
            }
        }
    }

    #[test]
    fn ufp_vdo_highest_speed_decodes_known_values() {
        // Version bits [31:29] non-zero (PD 3.x UFP VDO version 1.3).
        let v = 0b011u32 << 29;
        assert_eq!(decode_ufp_vdo_highest_speed(v), Some(CableSpeed::Usb20));
        assert_eq!(
            decode_ufp_vdo_highest_speed(v | 2),
            Some(CableSpeed::Usb32Gen2)
        );
        assert_eq!(
            decode_ufp_vdo_highest_speed(v | 4),
            Some(CableSpeed::Usb4Gen4)
        );
    }

    #[test]
    fn ufp_vdo_highest_speed_rejects_zero_and_version_0() {
        // Zero VDO — PD 2.0 identity padded by the sysfs reader.
        assert_eq!(decode_ufp_vdo_highest_speed(0), None);
        // Non-zero payload but version bits [31:29] zero — not a UFP VDO.
        assert_eq!(decode_ufp_vdo_highest_speed(2), None);
    }

    #[test]
    fn ufp_vdo_highest_speed_rejects_reserved_speed() {
        let v = (0b011u32 << 29) | 7;
        assert_eq!(decode_ufp_vdo_highest_speed(v), None);
    }

    #[test]
    fn cable_speed_ord_follows_declaration_order() {
        // The Ord derive backs the cable-vs-device comparison; lock the
        // ascending declaration order.
        assert!(CableSpeed::Usb20 < CableSpeed::Usb32Gen2);
        assert!(CableSpeed::Usb32Gen2 < CableSpeed::Usb4Gen4);
        assert!(CableSpeed::Usb32Gen1 < CableSpeed::Usb32Gen2);
        assert!(CableSpeed::Usb4Gen3 < CableSpeed::Usb4Gen4);
        // Reserved is declared last and compares above every real speed;
        // callers must filter it out before comparing.
        assert!(CableSpeed::Reserved(0) > CableSpeed::Usb4Gen4);
    }

    #[test]
    fn label_helpers() {
        assert_eq!(product_type_label(ProductType::Hub), "USB Hub");
        assert_eq!(product_type_label(ProductType::Host), "USB Host");
        assert_eq!(product_type_label(ProductType::PowerBrick), "Power Brick");
        assert_eq!(product_type_label(ProductType::Psd), "Power Sink Device");
        assert_eq!(
            cable_speed_label(CableSpeed::Usb4Gen3),
            "USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)"
        );
        assert_eq!(
            cable_speed_label(CableSpeed::Usb4Gen4),
            "USB4 Gen 4 (80 Gbps, Thunderbolt 5 class)"
        );
        assert_eq!(cable_speed_max_gbps(CableSpeed::Usb32Gen1), 5);
        assert_eq!(cable_speed_max_gbps(CableSpeed::Usb20), 0);
        assert_eq!(cable_current_label(CableCurrent::FiveAmp), "5A");
        assert!((cable_current_max_amps(CableCurrent::ThreeAmp) - 3.0).abs() < 1e-9);
        assert_eq!(cable_speed_label(CableSpeed::Reserved(5)), "Reserved");
        assert_eq!(cable_speed_max_gbps(CableSpeed::Reserved(5)), 0);
        assert_eq!(cable_current_label(CableCurrent::Reserved(3)), "Reserved");
        assert!(cable_current_max_amps(CableCurrent::Reserved(3)).abs() < 1e-9);
    }

    #[test]
    fn vpd_vdo_decodes_every_field() {
        let v = decode_vpd_vdo(0x1200_451F);
        assert_eq!(v.hw_version, 1);
        assert_eq!(v.fw_version, 2);
        assert_eq!(v.vdo_version, 0);
        assert_eq!(v.max_vbus_volts, 20);
        assert_eq!(v.charge_through_current, CableCurrent::FiveAmp);
        assert_eq!(v.vbus_impedance_mohm, 20);
        assert_eq!(v.ground_impedance_mohm, 15);
        assert!(v.charge_through);
    }

    #[test]
    fn vpd_vdo_max_vbus_and_current_encodings() {
        let volts = |enc: u32| decode_vpd_vdo(enc << 15).max_vbus_volts;
        assert_eq!(volts(0), 20);
        assert_eq!(volts(1), 20); // deprecated
        assert_eq!(volts(2), 20); // deprecated
        assert_eq!(volts(3), 50);
        let v = decode_vpd_vdo(0);
        assert_eq!(v.charge_through_current, CableCurrent::ThreeAmp);
        assert!(!v.charge_through);
        let v = decode_vpd_vdo(u32::MAX);
        assert_eq!(v.hw_version, 15);
        assert_eq!(v.vdo_version, 7);
        assert_eq!(v.vbus_impedance_mohm, 126);
        assert_eq!(v.ground_impedance_mohm, 63);
    }
}
