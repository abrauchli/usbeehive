//! USB Type-C port data model for `/sys/class/typec/` entries, enumerated by the `sysfs` module.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;

/// Decoded `Discover Identity` response; `vdos` keeps USB-PD wire order (`id_header`, `cert_stat`,
/// `product`, `product_type_vdo1..3`).
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct TypeCIdentity {
    /// Vendor ID extracted from the ID Header VDO.
    pub vendor_id: u16,
    /// From Product VDO bits 31:16; bcdDevice is `vdos[2] & 0xFFFF`.
    pub product_id: u16,
    /// Raw VDO values, in spec order.
    pub vdos: Vec<u32>,
}

/// Alternate mode of a partner or cable, a `<port>-partner.<n>` child device.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct TypeCAltMode {
    /// e.g. `0xFF01` VESA DisplayPort, `0x8087` Intel Thunderbolt.
    pub svid: u16,
    /// The kernel exposes one row per mode of an SVID.
    pub mode: u32,
    /// `active` attribute: entered, not merely advertised.
    pub active: bool,
    /// Bracketed `displayport/pin_assignment` (`D` for `C [D]`); SVID `0xFF01` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dp_pin_assignment: Option<String>,
    /// Bracketed `displayport/configuration`: `USB` (not configured), `source` or `sink`; SVID
    /// `0xFF01` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dp_configuration: Option<String>,
    /// `displayport/hpd`: a sink is detected; SVID `0xFF01` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dp_hpd: Option<bool>,
}

impl TypeCAltMode {
    /// Pin of an active DisplayPort altmode configured other than `USB`.
    /// The kernel ABI lets a pin be chosen before configuration, so the pin bracket alone is not
    /// enough.
    pub fn dp_entered_pin(&self) -> Option<&str> {
        if self.svid != 0xFF01 || !self.active {
            return None;
        }
        let configuration = self.dp_configuration.as_deref()?;
        if configuration.eq_ignore_ascii_case("usb") {
            return None;
        }
        self.dp_pin_assignment.as_deref()
    }

    /// For a [`dp_entered_pin`](Self::dp_entered_pin): C or E give 4 lanes, D 2 (the rest stays USB
    /// data); deprecated A, B, F give `None`.
    pub fn dp_lanes(&self) -> Option<u32> {
        match self.dp_entered_pin()? {
            "C" | "E" => Some(4),
            "D" => Some(2),
            _ => None,
        }
    }
}

/// Devices6 token (spec table 4.40): `A`..`F` map to `a`..`f`, else `unknown`; never the raw kernel
/// string.
pub fn dp_pin_token(pin: &str) -> &'static str {
    match pin {
        "A" => "a",
        "B" => "b",
        "C" => "c",
        "D" => "d",
        "E" => "e",
        "F" => "f",
        _ => "unknown",
    }
}

/// Snapshot of a Type-C **partner** device attached to a port.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct TypeCPartner {
    /// Kernel `type` attribute (e.g. `"upstream"`, `"downstream"`).
    pub r#type: String,
    /// Basename of the `usb_power_delivery` symlink target (e.g. `pd2`), empty when none.
    pub pd_name: String,
    /// First of [`Self::usb_names`] (e.g. `2-2`), empty without a USB device.
    /// A stable name, not the fastest link: see [`crate::topology::Topology::usb_for_typec`].
    #[serde(default)]
    pub usb_name: String,
    /// Every USB child, sorted; a USB 3 hub or dock has two (USB 2 and SuperSpeed).
    /// Not serialized: the Devices5 `SnapshotJson` payload is frozen.
    #[serde(skip)]
    pub usb_names: Vec<String>,
    /// Decoded Discover Identity, if the partner advertises one.
    pub identity: Option<TypeCIdentity>,
    /// Altmodes advertised by the partner (DisplayPort, Thunderbolt, …).
    pub altmodes: Vec<TypeCAltMode>,
    /// Every regular file under the partner sysfs directory.
    pub raw_attributes: BTreeMap<String, String>,
}

/// Snapshot of a Type-C **cable** plug attached to a port.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct TypeCCable {
    /// `type` attribute — `"passive"` or `"active"`.
    pub r#type: String,
    /// `plug_type` attribute (`"type-c"`, `"type-a"`, …).
    pub plug_type: String,
    /// Decoded Discover Identity, if the cable advertises an e-marker.
    pub identity: Option<TypeCIdentity>,
    /// `X.Y`, `0.0` without PD, empty when unpublished; parse with
    /// [`crate::pd::PdRevision::parse`].
    #[serde(default)]
    pub pd_revision: String,
    /// Every regular file under the cable sysfs directory.
    pub raw_attributes: BTreeMap<String, String>,
    /// `vdo` of the plug's Thunderbolt 3 altmode (SVID `8087`), see
    /// [`crate::pd::tbt3_cable_speed_mbps`].
    /// Not serialized: Devices5 `SnapshotJson` stays byte-identical.
    #[serde(skip)]
    pub tbt3_mode_vdo: Option<u32>,
}

/// UCSI view of a Type-C source (`/sys/class/power_supply/ucsi-source-psy-USBC*`).
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct TypeCPowerSupply {
    /// Sysfs path of the power-supply directory.
    pub sysfs_path: PathBuf,
    /// Power-supply name (basename of `sysfs_path`).
    pub name: String,
    /// `online` attribute.
    pub online: bool,
    /// `voltage_now` in microvolts.
    pub voltage_now_uv: Option<i64>,
    /// `current_now` in microamps.
    pub current_now_ua: Option<i64>,
    /// `current_max` in microamps.
    pub current_max_ua: Option<i64>,
    /// `voltage_min` in microvolts.
    pub voltage_min_uv: Option<i64>,
    /// `voltage_max` in microvolts.
    pub voltage_max_uv: Option<i64>,
    /// `charge_type` attribute.
    pub charge_type: String,
    /// `usb_type` attribute.
    pub usb_type: String,
    /// All regular files under the power-supply directory.
    pub raw_attributes: BTreeMap<String, String>,
}

impl TypeCPowerSupply {
    /// `voltage_now × current_now` in mW; `None` if either is missing or non-positive.
    /// Not a measurement: UCSI derives both from the PD contract, so this is the ceiling the sink
    /// asked for (`drivers/usb/typec/ucsi/psy.c`).
    pub fn negotiated_power_mw(&self) -> Option<i64> {
        let v = self.voltage_now_uv?;
        let i = self.current_now_ua?;
        if v <= 0 || i <= 0 {
            return None;
        }
        Some(((v as i128 * i as i128) / 1_000_000_000) as i64)
    }
}

/// Snapshot of one entry under `/sys/class/typec/`.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct TypeCPort {
    /// Absolute sysfs path of the port directory.
    pub sysfs_path: PathBuf,
    /// Kernel-assigned name (e.g.
    pub port_name: String,
    /// `-1` if `port_name` is unparseable.
    pub port_number: i32,

    /// Raw `data_role` attribute (e.g. `"host [device]"`).
    pub data_role: String,
    /// Raw `power_role` attribute (e.g. `"[source] sink"`).
    pub power_role: String,
    /// `port_type` (DRP / Source-only / …).
    pub port_type: String,
    /// `power_operation_mode`.
    pub power_op_mode: String,
    /// Plug `orientation` (`normal` / `reverse` / `unknown`).
    pub orientation: String,
    /// `usb_power_delivery_revision`.
    pub pd_revision: String,
    /// `usb_typec_revision`.
    pub usb_typec_rev: String,
    /// `usb_capability`, active mode bracketed (`usb2 [usb3] usb4`).
    /// Not serialized: Devices5 `SnapshotJson` stays byte-identical.
    #[serde(skip)]
    pub usb_capability: String,
    /// Companion UCSI power-supply, if one was located.
    pub power_supply: Option<TypeCPowerSupply>,

    /// Attached partner, if connected.
    pub partner: Option<TypeCPartner>,
    /// Attached cable, if any.
    pub cable: Option<TypeCCable>,

    /// All regular files under the port sysfs directory.
    pub raw_attributes: BTreeMap<String, String>,
}

impl TypeCPort {
    /// `true` when either a partner or a cable is currently attached.
    pub fn is_connected(&self) -> bool {
        self.partner.is_some() || self.cable.is_some()
    }

    /// The bracketed active value: `device` from `host [device]`.
    pub fn current_data_role(&self) -> String {
        bracketed(&self.data_role)
    }

    /// `power_role` reduced to the bracketed active value.
    pub fn current_power_role(&self) -> String {
        bracketed(&self.power_role)
    }

    /// Current level without USB PD (`default`, `1.5A`, `3.0A`); `None` for anything else, which
    /// keeps the PD handling.
    pub fn typec_current(&self) -> Option<TypeCCurrent> {
        match self.power_op_mode.as_str() {
            "default" => Some(TypeCCurrent::Default),
            "1.5A" => Some(TypeCCurrent::Current1_5A),
            "3.0A" => Some(TypeCCurrent::Current3_0A),
            _ => None,
        }
    }

    /// False only on Type-C current with no PD evidence from the partner (non-zero ID Header VDO or
    /// a PD node).
    /// UCSI can publish an all-zero identity for a partner that never answered, and an unknown mode
    /// does not prove non-PD.
    pub fn uses_usb_pd(&self) -> bool {
        if self.typec_current().is_none() {
            return true;
        }
        self.partner.as_ref().is_some_and(|p| {
            !p.pd_name.is_empty()
                || p.identity
                    .as_ref()
                    .is_some_and(|id| id.vdos.first().is_some_and(|&h| h != 0))
        })
    }
}

/// Current a source advertises through Rp without a PD contract; there is no contract to grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeCCurrent {
    /// 500 mA (USB 2.0), 900 mA (USB 3.x) or a BC 1.2 charger; the port cannot tell which.
    Default,
    /// Type-C current at 1.5 A (7.5 W at 5 V).
    Current1_5A,
    /// Type-C current at 3.0 A (15 W at 5 V).
    Current3_0A,
}

impl TypeCCurrent {
    /// At 5 V. `None` for `Default`: UCSI cannot tell it from BC 1.2 and reports a 100 mA
    /// placeholder.
    pub fn power_mw(self) -> Option<u32> {
        match self {
            TypeCCurrent::Default => None,
            TypeCCurrent::Current1_5A => Some(7_500),
            TypeCCurrent::Current3_0A => Some(15_000),
        }
    }
}

/// The `[...]` value of a sysfs choice list, else the whole string.
pub fn bracketed(s: &str) -> String {
    if let Some(start) = s.find('[') {
        if let Some(end) = s[start + 1..].find(']') {
            return s[start + 1..start + 1 + end].to_string();
        }
    }
    s.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typec_current_maps_the_non_pd_power_operation_modes() {
        let port = |mode: &str| TypeCPort {
            power_op_mode: mode.into(),
            ..Default::default()
        };
        assert_eq!(port("default").typec_current(), Some(TypeCCurrent::Default));
        assert_eq!(
            port("1.5A").typec_current(),
            Some(TypeCCurrent::Current1_5A)
        );
        assert_eq!(
            port("3.0A").typec_current(),
            Some(TypeCCurrent::Current3_0A)
        );
        for other in ["usb_power_delivery", "", "3.0a", "unknown"] {
            assert_eq!(port(other).typec_current(), None, "{other:?}");
        }
        assert_eq!(TypeCCurrent::Default.power_mw(), None);
        assert_eq!(TypeCCurrent::Current1_5A.power_mw(), Some(7_500));
        assert_eq!(TypeCCurrent::Current3_0A.power_mw(), Some(15_000));
    }

    #[test]
    fn uses_usb_pd_is_false_only_on_type_c_current_without_partner_pd_evidence() {
        let port = |mode: &str, partner: Option<TypeCPartner>| TypeCPort {
            power_op_mode: mode.into(),
            partner,
            ..Default::default()
        };
        let identity = |vdos: Vec<u32>| TypeCPartner {
            identity: Some(TypeCIdentity {
                vdos,
                ..Default::default()
            }),
            ..Default::default()
        };
        for mode in ["usb_power_delivery", "", "unknown"] {
            assert!(port(mode, None).uses_usb_pd(), "{mode:?}");
        }
        for mode in ["default", "1.5A", "3.0A"] {
            assert!(!port(mode, None).uses_usb_pd(), "{mode:?}, no partner");
            assert!(
                !port(mode, Some(TypeCPartner::default())).uses_usb_pd(),
                "{mode:?}, partner without identity"
            );
            assert!(
                !port(mode, Some(identity(vec![0, 0, 0]))).uses_usb_pd(),
                "{mode:?}, zeroed identity"
            );
            assert!(
                !port(mode, Some(identity(Vec::new()))).uses_usb_pd(),
                "{mode:?}, identity without VDOs"
            );
            assert!(
                port(mode, Some(identity(vec![0x1800_05ac, 0, 0]))).uses_usb_pd(),
                "{mode:?}, non-zero ID Header"
            );
            let linked = TypeCPartner {
                pd_name: "pd1".into(),
                ..Default::default()
            };
            assert!(
                port(mode, Some(linked)).uses_usb_pd(),
                "{mode:?}, linked PD node"
            );
        }
    }

    #[test]
    fn bracketed_extracts_active_role() {
        assert_eq!(bracketed("host [device]"), "device");
        assert_eq!(bracketed("[source] sink"), "source");
        assert_eq!(bracketed("plain"), "plain");
        assert_eq!(bracketed(""), "");
    }

    fn dp_mode(pin: Option<&str>, configuration: Option<&str>) -> TypeCAltMode {
        TypeCAltMode {
            svid: 0xFF01,
            mode: 1,
            active: true,
            dp_pin_assignment: pin.map(str::to_string),
            dp_configuration: configuration.map(str::to_string),
            dp_hpd: None,
        }
    }

    #[test]
    fn dp_lanes_by_pin() {
        let lanes = |pin| dp_mode(Some(pin), Some("source")).dp_lanes();
        assert_eq!(lanes("C"), Some(4));
        assert_eq!(lanes("E"), Some(4));
        assert_eq!(lanes("D"), Some(2));
        assert_eq!(lanes("A"), None);
        assert_eq!(lanes("B"), None);
        assert_eq!(lanes("F"), None);
    }

    #[test]
    fn dp_lanes_none_unless_entered_and_configured() {
        let mut m = dp_mode(Some("C"), Some("source"));
        m.active = false;
        assert_eq!(m.dp_lanes(), None);
        assert_eq!(dp_mode(Some("C"), Some("USB")).dp_lanes(), None);
        assert_eq!(dp_mode(Some("C"), Some("usb")).dp_lanes(), None);
        assert_eq!(dp_mode(Some("C"), None).dp_lanes(), None);
        assert_eq!(dp_mode(None, Some("source")).dp_lanes(), None);
        let mut tb = dp_mode(Some("C"), Some("source"));
        tb.svid = 0x8087;
        assert_eq!(tb.dp_lanes(), None);
        assert_eq!(dp_mode(Some("D"), Some("sink")).dp_lanes(), Some(2));
    }

    #[test]
    fn dp_entered_pin_reports_pins_without_lanes() {
        assert_eq!(
            dp_mode(Some("A"), Some("source")).dp_entered_pin(),
            Some("A")
        );
        let mut unentered = dp_mode(Some("A"), Some("source"));
        unentered.active = false;
        assert_eq!(unentered.dp_entered_pin(), None);
    }

    #[test]
    fn dp_pin_token_maps_table_4_40() {
        for (pin, token) in [
            ("A", "a"),
            ("B", "b"),
            ("C", "c"),
            ("D", "d"),
            ("E", "e"),
            ("F", "f"),
        ] {
            assert_eq!(dp_pin_token(pin), token);
        }
        assert_eq!(dp_pin_token("G"), "unknown");
        assert_eq!(dp_pin_token(""), "unknown");
        assert_eq!(dp_pin_token("c"), "unknown");
    }

    #[test]
    fn is_connected_logic() {
        let mut p = TypeCPort::default();
        assert!(!p.is_connected());
        p.cable = Some(TypeCCable::default());
        assert!(p.is_connected());
        p.cable = None;
        p.partner = Some(TypeCPartner::default());
        assert!(p.is_connected());
    }

    #[test]
    fn negotiated_power_mw_basic() {
        let psy = TypeCPowerSupply {
            voltage_now_uv: Some(5_000_000),
            current_now_ua: Some(3_000_000),
            ..Default::default()
        };
        assert_eq!(psy.negotiated_power_mw(), Some(15_000));
    }

    #[test]
    fn negotiated_power_mw_epr_no_overflow() {
        // 240 W EPR: a naive i32 multiply overflows.
        let psy = TypeCPowerSupply {
            voltage_now_uv: Some(48_000_000),
            current_now_ua: Some(5_000_000),
            ..Default::default()
        };
        assert_eq!(psy.negotiated_power_mw(), Some(240_000));
    }

    #[test]
    fn negotiated_power_mw_returns_none_on_missing() {
        let psy = TypeCPowerSupply::default();
        assert!(psy.negotiated_power_mw().is_none());

        let only_voltage = TypeCPowerSupply {
            voltage_now_uv: Some(5_000_000),
            ..Default::default()
        };
        assert!(only_voltage.negotiated_power_mw().is_none());
    }

    #[test]
    fn negotiated_power_mw_rejects_zero_or_negative() {
        let zero = TypeCPowerSupply {
            voltage_now_uv: Some(0),
            current_now_ua: Some(3_000_000),
            ..Default::default()
        };
        assert!(zero.negotiated_power_mw().is_none());

        let neg = TypeCPowerSupply {
            voltage_now_uv: Some(5_000_000),
            current_now_ua: Some(-1),
            ..Default::default()
        };
        assert!(neg.negotiated_power_mw().is_none());
    }

    #[test]
    fn current_roles_handle_brackets() {
        let p = TypeCPort {
            data_role: "host [device]".into(),
            power_role: "[source] sink".into(),
            ..Default::default()
        };
        assert_eq!(p.current_data_role(), "device");
        assert_eq!(p.current_power_role(), "source");
    }
}
