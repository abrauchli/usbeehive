//! Decoded cable e-marker information.
//!
//! [`CableInfo::from_typec_cable`] is the bridge from the raw [`TypeCCable`]
//! sysfs snapshot to a strongly-typed cable view, applying the VDO decoders
//! from [`crate::pd`].

use std::collections::BTreeMap;

use serde::Serialize;

use crate::pd::{
    cable_conformance_warnings, cable_latency_max_ns, cable_plug, decode_cable_vdo,
    decode_id_header, decode_vpd_vdo, CableCurrent, CableDecodeWarning, CableKind, CablePlug,
    CableSpeed, CableVdoLayout, PdRevision, ProductType, VpdVdo,
};
use crate::typec::TypeCCable;
use crate::vendor;

/// Cable trust signals.
///
/// Three heuristics that, taken together, hint at a counterfeit or buggy
/// e-marker. None is conclusive — UI consumers should render these with a
/// hedged tone (e.g. *"this cable's identity looks unusual"*).
#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
pub struct CableTrust {
    /// `true` when the cable's ID Header VDO reports a vendor ID of zero.
    /// That usually means an unprogrammed or generic e-marker; it is not
    /// proof the cable is fake, so render it as a note, not an accusation.
    pub zero_vid: bool,
    /// `true` when the vendor ID is non-zero but isn't in the bundled
    /// USB-IF vendor database (i.e. [`vendor::lookup`] fell back to a hex
    /// string).
    pub vid_unknown: bool,
    /// `true` when a PD 3.x passive Cable VDO sets reserved bits 8..7
    /// (see [`crate::pd::cable_vdo_reserved_bits_set`]). Never fires for
    /// active or PD 2.0 cables, where those bits carry meaning.
    pub reserved_bits_set: bool,
}

impl CableTrust {
    /// `true` when any of the three heuristics fire.
    pub fn any(&self) -> bool {
        self.zero_vid || self.vid_unknown || self.reserved_bits_set
    }
}

/// Where a cable's active / passive classification came from.
///
/// The rules port upstream WhatCable `Cable/CableClassification.swift`
/// (`resolve`, Darryl Morley), with one Linux deviation: the bit-3
/// contradiction only counts under the PD 3.x layout, because PD 2.0 defines
/// bit 3 as "SOP'' controller present" on passive cables too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum CableClassification {
    /// The e-marker's ID Header product type (active or passive cable)
    /// decided.
    Emarker,
    /// The kernel `type` attribute decided: it reports the cable active
    /// while the e-marker claims passive (the kernel is never downgraded),
    /// or the e-marker does not identify as a cable at all.
    Kernel,
    /// The e-marker claims passive, but its PD 3.x Cable VDO sets bit 3,
    /// which only active cables define, so the cable counts as active.
    LayoutContradiction,
}

/// Decoded view of a cable's e-marker.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CableInfo {
    /// `true` if the cable is electrically active.
    pub is_active: bool,
    /// `true` if the cable is passive (plain wires + e-marker).
    pub is_passive: bool,
    /// Raw `type` string from sysfs (`"active"` / `"passive"`).
    pub cable_type: String,
    /// Raw `plug_type` string.
    pub plug_type: String,

    /// Decoded link speed, when a Cable VDO is present.
    pub speed: Option<CableSpeed>,
    /// Decoded VBUS current rating.
    pub current_rating: Option<CableCurrent>,
    /// Rated cable power in watts, from [`crate::pd::cable_max_watts`]
    /// (48 V delivery cap, 240 W only with the EPR bit); 0 when unknown.
    pub max_watts: u32,
    /// Maximum VBUS voltage the cable is rated for, in volts; `None` when
    /// there is no Cable VDO or the PD 2.0 layout was inferred without a
    /// cable revision.
    pub max_vbus_volts: Option<u32>,
    /// `true` when the PD 3.x Cable VDO sets the EPR-capable bit.
    pub epr_capable: bool,
    /// The Cable VDO layout used for decoding, when a Cable VDO is present.
    pub vdo_layout: Option<CableVdoLayout>,
    /// Reserved encodings found in the Cable VDO (empty for a clean VDO).
    /// The Devices5 `cable.decode_warning` source: never gains the PD 3.x
    /// conformance warnings, which live in [`Self::conformance_warnings`].
    pub decode_warnings: Vec<CableDecodeWarning>,
    /// PD 3.x conformance warnings of the Cable VDO
    /// ([`crate::pd::cable_conformance_warnings`]): invalid VDO version or
    /// termination, EPR with a 20 V maximum, reserved latency. Empty for
    /// the PD 2.0 layout. Not serialized (Devices5 stays byte-identical).
    #[serde(skip)]
    pub conformance_warnings: Vec<CableDecodeWarning>,
    /// The far-end plug from the PD 3.x Cable VDO; `None` without one.
    /// Not serialized.
    #[serde(skip)]
    pub vdo_plug: Option<CablePlug>,
    /// Upper bound of the PD 3.x cable latency bucket in ns; `None` without
    /// a PD 3.x Cable VDO, for a reserved encoding, or for the open-ended
    /// top bucket. Not serialized.
    #[serde(skip)]
    pub latency_max_ns: Option<u32>,
    /// Where [`Self::is_active`] / [`Self::is_passive`] came from; set by
    /// [`Self::from_typec_cable`].
    pub classification: Option<CableClassification>,
    /// The decoded VPD VDO when the SOP' identity is a VCONN-Powered Device
    /// rather than a cable. A VPD has no cable speed, current or power.
    pub vpd: Option<VpdVdo>,

    /// Cable vendor ID (low 16 bits of the ID Header VDO).
    pub vendor_id: u16,
    /// Friendly vendor name (or hex fallback) for `vendor_id`.
    pub vendor_name: String,
    /// The e-marker chip maker when `vendor_id` is one's own VID
    /// ([`crate::emarker_silicon::chip_vendor`]): the cable was never
    /// reprogrammed, so the VID names the silicon, not the cable brand. A
    /// presentation hint, never a trust signal. Not serialized.
    #[serde(skip)]
    pub emarker_chip_vendor: Option<&'static str>,
    /// The cable vendor's name with its source ([`crate::usbids`]): the
    /// system `usb.ids` first, then the built-in table. Set by
    /// [`crate::DeviceSummary::from_typec_port_in`] from its context;
    /// `None` from [`Self::from_typec_cable`] alone, for a zero VID and for
    /// a VID no database knows. Devices6 `cable.vendor` /
    /// `cable.vendor_source` read it; [`Self::vendor_name`] keeps the
    /// Devices5 string. Not serialized.
    #[serde(skip)]
    pub vendor_db: Option<crate::usbids::VendorName>,
    /// The cable's name from the user's fingerprints file
    /// ([`crate::fingerprints`]), matched on the e-marker's VID, PID and
    /// XID claims. A name only, never a trust signal. Set by
    /// [`crate::DeviceSummary::from_typec_port_in`]. Not serialized.
    #[serde(skip)]
    pub fingerprint_name: Option<String>,

    /// Trust signals derived from the cable's e-marker. See [`CableTrust`].
    pub trust: CableTrust,

    /// Raw sysfs attributes captured for `--raw` rendering.
    pub raw_attributes: BTreeMap<String, String>,
}

impl CableInfo {
    /// Decode a [`TypeCCable`] snapshot into a [`CableInfo`].
    ///
    /// The SOP' ID Header's UFP product type decides what the 4th VDO is
    /// (rules ported from upstream WhatCable `Cable/CableClassification.swift`):
    ///
    /// - **Active cable:** Cable VDO decoded with the active layout; the
    ///   cable is active ([`CableClassification::Emarker`]), even when the
    ///   kernel says passive.
    /// - **Passive cable:** Cable VDO decoded with the passive layout. The
    ///   cable is active when the kernel `type` says so
    ///   ([`CableClassification::Kernel`]: e-marker data never downgrades
    ///   the kernel) or when a PD 3.x VDO sets bit 3
    ///   ([`CableClassification::LayoutContradiction`]); otherwise passive
    ///   ([`CableClassification::Emarker`]).
    /// - **VPD:** the 4th VDO is decoded as a VPD VDO into [`Self::vpd`]; no
    ///   cable speed, current or power; active / passive from the kernel.
    /// - **Anything else** (hub, peripheral, AMA, undefined) or no identity:
    ///   nothing is decoded; active / passive from the kernel.
    ///
    /// The reserved-bits trust flag is kept only when the resolved kind
    /// matches the header's: a promoted cable keeps its passive-layout
    /// decode without raising a false trust flag.
    pub fn from_typec_cable(cable: &TypeCCable) -> CableInfo {
        let kernel_active = cable.r#type == "active";
        let mut info = CableInfo {
            cable_type: cable.r#type.clone(),
            plug_type: cable.plug_type.clone(),
            is_active: kernel_active,
            is_passive: cable.r#type == "passive",
            classification: Some(CableClassification::Kernel),
            raw_attributes: cable.raw_attributes.clone(),
            ..Default::default()
        };
        let Some(id) = &cable.identity else {
            return info;
        };
        info.vendor_id = id.vendor_id;
        info.vendor_name = vendor::lookup(id.vendor_id);
        info.emarker_chip_vendor = crate::emarker_silicon::chip_vendor(id.vendor_id);
        info.trust.zero_vid = id.vendor_id == 0;
        info.trust.vid_unknown = id.vendor_id != 0 && vendor::is_hex_fallback(&info.vendor_name);
        let Some(&first) = id.vdos.first() else {
            return info;
        };
        let header_kind = match decode_id_header(first).ufp_product_type {
            Some(ProductType::ActiveCable) => CableKind::Active,
            Some(ProductType::PassiveCable) => CableKind::Passive,
            Some(ProductType::Vpd) => {
                info.vpd = id.vdos.get(3).map(|&v| decode_vpd_vdo(v));
                return info;
            }
            _ => return info,
        };

        let vdo = id
            .vdos
            .get(3)
            .map(|&v| decode_cable_vdo(v, header_kind, PdRevision::parse(&cable.pd_revision)));
        let (kind, classification) = match header_kind {
            CableKind::Passive if kernel_active => (CableKind::Active, CableClassification::Kernel),
            CableKind::Passive if vdo.is_some_and(|v| v.layout_contradiction) => {
                (CableKind::Active, CableClassification::LayoutContradiction)
            }
            k => (k, CableClassification::Emarker),
        };
        info.is_active = kind == CableKind::Active;
        info.is_passive = kind == CableKind::Passive;
        info.classification = Some(classification);
        if let Some(v) = vdo {
            info.speed = Some(v.speed);
            info.current_rating = Some(v.current_rating);
            info.max_watts = v.max_watts;
            info.max_vbus_volts = v.max_vbus_volts;
            info.epr_capable = v.epr_capable;
            info.vdo_layout = Some(v.layout);
            info.decode_warnings = v.warnings();
            info.trust.reserved_bits_set = kind == header_kind && v.reserved_bits_set;
            // Conformance is judged against the layout the e-marker claims
            // (its header kind), like the decode itself: a cable the kernel
            // promotes to active keeps its passive VDO valid.
            if v.layout == CableVdoLayout::Pd3 {
                if let Some(&raw) = id.vdos.get(3) {
                    info.conformance_warnings = cable_conformance_warnings(raw, header_kind);
                    info.vdo_plug = Some(cable_plug(raw));
                    info.latency_max_ns = cable_latency_max_ns(raw, header_kind);
                }
            }
        }
        info
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typec::TypeCIdentity;

    fn id(vdos: Vec<u32>, vid: u16) -> TypeCIdentity {
        TypeCIdentity {
            vendor_id: vid,
            product_id: 0,
            vdos,
        }
    }

    /// A cable with the given kernel `type`, revision and VDOs (Apple VID).
    fn cable(kernel_type: &str, rev: &str, vdos: Vec<u32>) -> TypeCCable {
        TypeCCable {
            r#type: kernel_type.into(),
            plug_type: String::new(),
            identity: Some(id(vdos, 0x05AC)),
            pd_revision: rev.into(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        }
    }

    const ACTIVE_HDR: u32 = 4 << 27;
    const PASSIVE_HDR: u32 = 3 << 27;
    const VPD_HDR: u32 = 6 << 27;

    #[test]
    fn pd3_conformance_fields_stay_out_of_decode_warnings() {
        // Passive PD 3.x: latency 0 (reserved), VDO version 1 (invalid),
        // EPR bit with a 20 V maximum, captive plug.
        let raw = 2 | (2 << 5) | (1 << 17) | (1 << 21) | (3 << 18);
        let info =
            CableInfo::from_typec_cable(&cable("passive", "3.1", vec![PASSIVE_HDR, 0, 0, raw]));
        assert!(info.decode_warnings.is_empty(), "Devices5 source unchanged");
        assert_eq!(
            info.conformance_warnings,
            [
                CableDecodeWarning::ReservedLatency(0),
                CableDecodeWarning::InvalidVdoVersion(1),
                CableDecodeWarning::EprWith20vMax,
            ]
        );
        assert_eq!(info.vdo_plug, Some(CablePlug::Captive));
        assert_eq!(info.latency_max_ns, None);

        // PD 2.0 layout: none of the PD 3.x fields.
        let info = CableInfo::from_typec_cable(&cable(
            "passive",
            "2.0",
            vec![PASSIVE_HDR, 0, 0, 0x0040_2FB2],
        ));
        assert!(info.conformance_warnings.is_empty());
        assert_eq!(info.vdo_plug, None);
        assert_eq!(info.latency_max_ns, None);
    }

    #[test]
    fn conformance_follows_the_header_kind_on_a_promoted_cable() {
        // The kernel says active, the e-marker header passive: termination
        // 0 is valid for the passive layout the VDO was written in.
        let raw = 2 | (2 << 5) | (3 << 13);
        let info =
            CableInfo::from_typec_cable(&cable("active", "3.1", vec![PASSIVE_HDR, 0, 0, raw]));
        assert!(info.is_active);
        assert!(info.conformance_warnings.is_empty());
        assert_eq!(info.latency_max_ns, Some(30));
    }

    #[test]
    fn chip_maker_vid_names_the_emarker_silicon() {
        let mut c = cable(
            "passive",
            "3.1",
            vec![PASSIVE_HDR | 0x315C, 0, 0, 2 | (1 << 5)],
        );
        c.identity.as_mut().unwrap().vendor_id = 0x315C;
        let info = CableInfo::from_typec_cable(&c);
        assert_eq!(info.emarker_chip_vendor, Some("CPS"));
        let apple = CableInfo::from_typec_cable(&cable("passive", "3.1", vec![PASSIVE_HDR]));
        assert_eq!(apple.emarker_chip_vendor, None);
    }

    #[test]
    fn active_header_is_active_from_the_emarker() {
        let info = CableInfo::from_typec_cable(&cable(
            "passive",
            "3.1",
            vec![ACTIVE_HDR, 0, 0, 3 | (2 << 5)],
        ));
        assert!(info.is_active);
        assert!(!info.is_passive);
        assert_eq!(info.classification, Some(CableClassification::Emarker));
        assert_eq!(info.speed, Some(CableSpeed::Usb4Gen3));
    }

    #[test]
    fn kernel_active_is_never_downgraded() {
        // Passive header, PD 3.x bits 8..7 set (reserved on passive).
        let raw = 2 | (2 << 5) | (1 << 7) | (1 << 8);
        let info =
            CableInfo::from_typec_cable(&cable("active", "3.1", vec![PASSIVE_HDR, 0, 0, raw]));
        assert!(info.is_active);
        assert!(!info.is_passive);
        assert_eq!(info.classification, Some(CableClassification::Kernel));
        // Decoded with the passive layout, but no trust flag on a promoted cable.
        assert_eq!(info.vdo_layout, Some(CableVdoLayout::Pd3));
        assert_eq!(info.speed, Some(CableSpeed::Usb32Gen2));
        assert!(!info.trust.reserved_bits_set);
    }

    #[test]
    fn pd3_passive_bit3_promotes_to_active() {
        let raw = 2 | (1 << 3) | (1 << 5);
        let info =
            CableInfo::from_typec_cable(&cable("passive", "3.1", vec![PASSIVE_HDR, 0, 0, raw]));
        assert!(info.is_active);
        assert!(!info.is_passive);
        assert_eq!(
            info.classification,
            Some(CableClassification::LayoutContradiction)
        );
        assert!(!info.trust.reserved_bits_set);
    }

    #[test]
    fn pd20_passive_bit3_stays_passive() {
        // Bit 3 is "SOP'' controller present" in PD 2.0, not active evidence.
        let raw = 2 | (1 << 3) | (1 << 5);
        let info =
            CableInfo::from_typec_cable(&cable("passive", "2.0", vec![PASSIVE_HDR, 0, 0, raw]));
        assert!(info.is_passive);
        assert!(!info.is_active);
        assert_eq!(info.classification, Some(CableClassification::Emarker));
    }

    #[test]
    fn clean_passive_stays_passive_from_the_emarker() {
        let info = CableInfo::from_typec_cable(&cable(
            "passive",
            "3.0",
            vec![PASSIVE_HDR, 0, 0, 2 | (2 << 5)],
        ));
        assert!(info.is_passive);
        assert!(!info.is_active);
        assert_eq!(info.classification, Some(CableClassification::Emarker));
    }

    #[test]
    fn vpd_identity_decodes_as_vpd_not_cable() {
        // The VPD VDO's speed bits read 7 and its bit 8 is set: as a cable VDO
        // that would be a reserved speed and a reserved-bits flag.
        let info = CableInfo::from_typec_cable(&cable(
            "passive",
            "3.0",
            vec![VPD_HDR, 0, 0, 0x1200_451F | 0x187],
        ));
        let vpd = info.vpd.expect("VPD decoded");
        assert_eq!(vpd.hw_version, 1);
        assert!(vpd.charge_through);
        assert_eq!(info.speed, None);
        assert_eq!(info.current_rating, None);
        assert_eq!(info.max_watts, 0);
        assert_eq!(info.vdo_layout, None);
        assert!(info.decode_warnings.is_empty());
        assert!(!info.trust.reserved_bits_set);
        assert!(info.is_passive); // from the kernel string
        assert_eq!(info.classification, Some(CableClassification::Kernel));
        // Active / passive follows the kernel either way.
        let info = CableInfo::from_typec_cable(&cable("active", "3.0", vec![VPD_HDR, 0, 0, 1]));
        assert!(info.is_active);
        assert!(info.vpd.is_some());
    }

    #[test]
    fn non_cable_headers_decode_nothing() {
        // Hub, Peripheral, AMA, undefined (0) and reserved (7) UFP types.
        for ufp in [1u32, 2, 5, 0, 7] {
            let info = CableInfo::from_typec_cable(&cable(
                "passive",
                "3.0",
                vec![ufp << 27, 0, 0, 2 | (2 << 5) | (3 << 9) | (1 << 17)],
            ));
            assert_eq!(info.speed, None, "ufp {ufp}");
            assert_eq!(info.current_rating, None, "ufp {ufp}");
            assert_eq!(info.max_watts, 0, "ufp {ufp}");
            assert!(info.vpd.is_none(), "ufp {ufp}");
            assert!(info.is_passive, "ufp {ufp}");
            assert_eq!(
                info.classification,
                Some(CableClassification::Kernel),
                "ufp {ufp}"
            );
        }
    }

    #[test]
    fn passive_string_only() {
        let c = TypeCCable {
            r#type: "passive".into(),
            plug_type: "type-c".into(),
            identity: None,
            pd_revision: String::new(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&c);
        assert!(info.is_passive);
        assert!(info.speed.is_none());
        assert_eq!(info.max_watts, 0);
        assert_eq!(info.classification, Some(CableClassification::Kernel));
    }

    #[test]
    fn cable_vdo_drives_active_flag() {
        let id_hdr = 4u32 << 27;
        let cable_vdo = 2u32 | (2 << 5) | (3 << 9);
        let cable = TypeCCable {
            r#type: "passive".into(), // overridden by the active ID header
            plug_type: String::new(),
            identity: Some(id(vec![id_hdr, 0, 0, cable_vdo], 0x05AC)),
            pd_revision: String::new(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&cable);
        assert_eq!(info.vendor_name, "Apple");
        assert_eq!(info.speed, Some(CableSpeed::Usb32Gen2));
        assert_eq!(info.current_rating, Some(CableCurrent::FiveAmp));
        // 50 V 5 A without the EPR bit: the SPR 20 V ceiling applies.
        assert_eq!(info.max_watts, 100);
        assert_eq!(info.max_vbus_volts, Some(50));
        assert!(!info.epr_capable);
        assert!(info.is_active);
        assert!(!info.is_passive);
    }

    #[test]
    fn passive_with_vdo_keeps_passive_flag() {
        let id_hdr = 3u32 << 27; // PassiveCable
        let cable_vdo = 1u32 | (1 << 5); // Gen1, 3A
        let cable = TypeCCable {
            r#type: "passive".into(),
            plug_type: String::new(),
            identity: Some(id(vec![id_hdr, 0, 0, cable_vdo], 0x0BDA)),
            pd_revision: String::new(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&cable);
        assert_eq!(info.speed, Some(CableSpeed::Usb32Gen1));
        assert_eq!(info.current_rating, Some(CableCurrent::ThreeAmp));
        assert!(info.is_passive);
        assert!(!info.is_active);
        assert_eq!(info.vendor_name, "Realtek");
    }

    #[test]
    fn trust_zero_vid_fires_on_blank_emarker() {
        let cable = TypeCCable {
            r#type: "passive".into(),
            plug_type: String::new(),
            identity: Some(id(vec![3u32 << 27, 0, 0, 1], 0)),
            pd_revision: String::new(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&cable);
        assert!(info.trust.zero_vid);
        assert!(!info.trust.vid_unknown);
    }

    #[test]
    fn trust_vid_unknown_fires_on_hex_fallback() {
        // 0xDEAD isn't in the bundled vendor DB — lookup falls back to a
        // hex string and vid_unknown fires.
        let cable = TypeCCable {
            r#type: "passive".into(),
            plug_type: String::new(),
            identity: Some(id(vec![3u32 << 27, 0, 0, 1], 0xDEAD)),
            pd_revision: String::new(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&cable);
        assert!(!info.trust.zero_vid);
        assert!(info.trust.vid_unknown);
    }

    #[test]
    fn trust_reserved_bits_fires_on_dirty_vdo() {
        // Bit 7 is reserved on a PD 3.x passive cable. The revision must be
        // known: without it, bits 8..7 select the PD 2.0 layout.
        let dirty = 1u32 | (1 << 5) | (1 << 7);
        let cable = TypeCCable {
            r#type: "passive".into(),
            plug_type: String::new(),
            identity: Some(id(vec![3u32 << 27, 0, 0, dirty], 0x05AC)),
            pd_revision: "3.0".into(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&cable);
        assert!(info.trust.reserved_bits_set);
        assert!(!info.trust.vid_unknown); // Apple is in the vendor DB
    }

    #[test]
    fn pd20_cable_raises_no_flag_and_rates_60w() {
        for rev in ["2.0", ""] {
            let cable = TypeCCable {
                r#type: "passive".into(),
                plug_type: String::new(),
                identity: Some(id(vec![3u32 << 27, 0, 0, 0x0040_2FB2], 0x05AC)),
                pd_revision: rev.into(),
                raw_attributes: BTreeMap::new(),
                tbt3_mode_vdo: None,
            };
            let info = CableInfo::from_typec_cable(&cable);
            assert!(!info.trust.reserved_bits_set, "rev {rev:?}");
            assert_eq!(info.max_watts, 60, "rev {rev:?}");
            assert_eq!(info.vdo_layout, Some(CableVdoLayout::Pd2), "rev {rev:?}");
            assert!(!info.epr_capable, "rev {rev:?}");
            let expect_vbus = if rev.is_empty() { None } else { Some(20) };
            assert_eq!(info.max_vbus_volts, expect_vbus, "rev {rev:?}");
            assert!(info.decode_warnings.is_empty());
        }
    }

    #[test]
    fn reserved_values_surface_as_decode_warnings() {
        let cable = TypeCCable {
            r#type: "passive".into(),
            plug_type: String::new(),
            identity: Some(id(vec![3u32 << 27, 0, 0, 5 | (3 << 5)], 0x05AC)),
            pd_revision: "3.0".into(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&cable);
        assert_eq!(info.speed, Some(CableSpeed::Reserved(5)));
        assert_eq!(info.current_rating, Some(CableCurrent::Reserved(3)));
        assert_eq!(info.max_watts, 0);
        assert_eq!(
            info.decode_warnings,
            vec![
                CableDecodeWarning::ReservedSpeed(5),
                CableDecodeWarning::ReservedCurrent(3)
            ]
        );
    }

    #[test]
    fn trust_clean_cable_fires_nothing() {
        let clean = 2u32 | (2 << 5) | (3 << 9);
        let cable = TypeCCable {
            r#type: "passive".into(),
            plug_type: String::new(),
            identity: Some(id(vec![3u32 << 27, 0, 0, clean], 0x05AC)),
            pd_revision: String::new(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&cable);
        assert!(!info.trust.any());
    }

    #[test]
    fn missing_cable_vdo_keeps_only_vendor() {
        let cable = TypeCCable {
            r#type: "passive".into(),
            plug_type: String::new(),
            identity: Some(id(vec![1u32 << 31], 0x05AC)),
            pd_revision: String::new(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&cable);
        assert_eq!(info.vendor_name, "Apple");
        assert!(info.speed.is_none());
        assert_eq!(info.max_watts, 0);
    }

    /// `max_watts` and `current_rating` are populated together from the Cable
    /// VDO, so `max_watts > 0` implies `current_rating.is_some()`. The
    /// `Bottleneck::CableNoEMarker` branch in `diagnostic.rs` sits after
    /// `Bottleneck::CableLimit` and is only unmaskable because of that — if a
    /// future change sets `max_watts` from another source without a rating,
    /// this test fails before the diagnostic silently disappears.
    #[test]
    fn max_watts_implies_current_rating_is_set() {
        // With a Cable VDO: both fields land together.
        let with_vdo = TypeCCable {
            r#type: "passive".into(),
            plug_type: String::new(),
            identity: Some(id(vec![3u32 << 27, 0, 0, 1u32 | (1 << 5)], 0x05AC)),
            pd_revision: String::new(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&with_vdo);
        assert!(info.max_watts > 0);
        assert!(info.current_rating.is_some());

        // Without one: neither field is set.
        let without_vdo = TypeCCable {
            r#type: "passive".into(),
            plug_type: String::new(),
            identity: Some(id(vec![3u32 << 27], 0x05AC)),
            pd_revision: String::new(),
            raw_attributes: BTreeMap::new(),
            tbt3_mode_vdo: None,
        };
        let info = CableInfo::from_typec_cable(&without_vdo);
        assert_eq!(info.max_watts, 0);
        assert!(info.current_rating.is_none());
    }
}
