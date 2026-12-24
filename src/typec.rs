//! USB Type-C port data model.
//!
//! Plain-data types corresponding to entries under `/sys/class/typec/`.
//! Enumeration lives in the `sysfs` module (feature `sysfs`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;

/// Decoded `Discover Identity` response from a partner or cable.
///
/// `vdos` holds every VDO file present under the kernel's `identity/`
/// directory in the order kernels publish them (`id_header`, `cert_stat`,
/// `product`, then `product_type_vdo1..3` if present), which is the same
/// order they appear in the USB-PD wire format.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct TypeCIdentity {
    /// Vendor ID extracted from the ID Header VDO.
    pub vendor_id: u16,
    /// USB Product ID from Product VDO bits 31:16; bcdDevice is
    /// `vdos[2] & 0xFFFF`.
    pub product_id: u16,
    /// Raw VDO values, in spec order.
    pub vdos: Vec<u32>,
}

/// One alternate-mode entry advertised by a Type-C partner or cable.
///
/// Mirrors a `/sys/class/typec/<port>-partner/<port>-partner.<n>/`
/// directory: alternate modes are child devices of the partner, not
/// members of the typec class.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct TypeCAltMode {
    /// Standard or Vendor ID — e.g. `0xFF01` for VESA DisplayPort,
    /// `0x8087` for Intel Thunderbolt.
    pub svid: u16,
    /// Mode index within the SVID (the kernel exposes one row per mode).
    pub mode: u32,
    /// The kernel's entered state (`active` attribute, `yes`/`no`): `true`
    /// when the mode has been entered, `false` when it is only advertised.
    pub active: bool,
    /// Bracketed choice of the DisplayPort altmode's
    /// `displayport/pin_assignment` attribute (e.g. `D` for `C [D]`).
    /// Read only for SVID `0xFF01`; see the kernel's
    /// `Documentation/ABI/testing/sysfs-driver-typec-displayport`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dp_pin_assignment: Option<String>,
    /// Bracketed choice of `displayport/configuration`: `USB` (not
    /// configured for DisplayPort), `source` or `sink`. Read only for SVID
    /// `0xFF01`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dp_configuration: Option<String>,
    /// `displayport/hpd`: the DisplayPort hot-plug-detect state
    /// (`true` when a sink is detected). Read only for SVID `0xFF01`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dp_hpd: Option<bool>,
}

impl TypeCAltMode {
    /// The bracketed DisplayPort pin assignment of an **entered and
    /// configured** DisplayPort altmode, else `None`.
    ///
    /// Some only when the SVID is `0xFF01`, the mode is active, the
    /// `displayport/configuration` bracket is present and not `USB`
    /// (ASCII case-insensitive), and a pin is bracketed. The kernel ABI
    /// (`Documentation/ABI/testing/sysfs-driver-typec-displayport`) lets a
    /// pin be chosen before the connector is configured, so the pin bracket
    /// alone is not enough; an unreadable `configuration` gives `None`.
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

    /// DisplayPort lane count of an entered, configured DisplayPort
    /// altmode: pin assignment C or E gives 4 lanes, D gives 2 (the other
    /// two SuperSpeed pairs stay with USB data). Pins A, B and F are
    /// deprecated in the kernel ABI and give `None`, as does any mode
    /// [`dp_entered_pin`](Self::dp_entered_pin) rejects.
    pub fn dp_lanes(&self) -> Option<u32> {
        match self.dp_entered_pin()? {
            "C" | "E" => Some(4),
            "D" => Some(2),
            _ => None,
        }
    }
}

/// Devices6 / summary token for a DisplayPort pin assignment (spec table
/// 4.40): `A`..`F` map to `a`..`f`; anything else, lowercase input
/// included, is `unknown`. Never returns the raw kernel string.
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
    /// Basename of the partner's `usb_power_delivery` symlink target
    /// (e.g. `"pd2"`) — the kernel's canonical linkage from a port to its
    /// PD capabilities node. Empty when no PD node is linked.
    pub pd_name: String,
    /// Basename of the partner's enumerated USB device child directory (a
    /// `bus-port` like `"2-2"`) — the kernel's canonical linkage from a
    /// Type-C partner to its USB device node. Empty when the partner
    /// enumerates no USB device (e.g. a charger).
    ///
    /// The first of [`Self::usb_names`]: a stable name for the connection,
    /// not its fastest link. [`crate::topology::Topology::usb_for_typec`]
    /// gives the device that carries the port's data link.
    #[serde(default)]
    pub usb_name: String,
    /// Every USB device child directory of the partner, sorted by name. A USB
    /// 3 hub or dock has two: its USB 2 half and its SuperSpeed half.
    ///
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
    /// Raw cable `usb_power_delivery_revision` attribute (`"X.Y"`, or
    /// `"0.0"` when PD is unsupported); empty when the kernel does not
    /// publish it. Parse with [`crate::pd::PdRevision::parse`].
    #[serde(default)]
    pub pd_revision: String,
    /// Every regular file under the cable sysfs directory.
    pub raw_attributes: BTreeMap<String, String>,
    /// The `vdo` of the cable plug's Thunderbolt 3 alternate mode
    /// (`<port>-plug0/<port>-plug0.<N>` with SVID `8087`), decoded by
    /// [`crate::pd::tbt3_cable_speed_mbps`]. `None` without one. Not
    /// serialized: Devices5 `SnapshotJson` stays byte-identical.
    #[serde(skip)]
    pub tbt3_mode_vdo: Option<u32>,
}

/// UCSI power-supply view of an attached Type-C source.
///
/// Mirrors a `/sys/class/power_supply/ucsi-source-psy-USBC*` directory.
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
    /// Negotiated operating power in **mW**, computed as
    /// `voltage_now × current_now`. Uses `i128` internally so EPR
    /// voltages (up to 48V) don't overflow when multiplied by current.
    ///
    /// This is **not a measurement**. The kernel's UCSI driver derives
    /// both attributes from the negotiated PD contract: `voltage_now` is
    /// the selected PDO's voltage and `current_now` is the *operating
    /// current* the sink requested in its RDO (see
    /// `drivers/usb/typec/ucsi/psy.c`). The product is therefore the
    /// draw ceiling the sink asked for — actual flow can be anything up
    /// to it, and a sink that is e.g. battery-charge-limited may request
    /// far less than the contract allows.
    ///
    /// Returns `None` when either reading is missing or non-positive —
    /// callers should treat that as "no negotiated wattage available
    /// right now", not as an error.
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
    /// Kernel-assigned name (e.g. `"port0"`).
    pub port_name: String,
    /// Numeric port index parsed from `port_name`, or `-1` if unparseable.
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
    /// `usb_capability`: the USB modes the port supports, the active one in
    /// brackets (`"usb2 [usb3] usb4"`). Empty when the kernel publishes
    /// none. Not serialized: Devices5 `SnapshotJson` stays byte-identical.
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

    /// `data_role` reduced to the bracketed active value (e.g. `"device"`
    /// from `"host [device]"`).
    pub fn current_data_role(&self) -> String {
        bracketed(&self.data_role)
    }

    /// `power_role` reduced to the bracketed active value.
    pub fn current_power_role(&self) -> String {
        bracketed(&self.power_role)
    }

    /// The Type-C current level of a port that runs without USB PD, from
    /// `power_operation_mode`: `default`, `1.5A` or `3.0A`. `None` for
    /// `usb_power_delivery`, an empty value or any other string, which
    /// keeps the PD handling.
    pub fn typec_current(&self) -> Option<TypeCCurrent> {
        match self.power_op_mode.as_str() {
            "default" => Some(TypeCCurrent::Default),
            "1.5A" => Some(TypeCCurrent::Current1_5A),
            "3.0A" => Some(TypeCCurrent::Current3_0A),
            _ => None,
        }
    }

    /// Whether the port may run USB PD, so its PD-only facts (the port's PD
    /// revision, a PD contract) mean something.
    ///
    /// False only when the port runs on Type-C current ([`typec_current`]
    /// is `Some`: `power_operation_mode` `default`, `1.5A` or `3.0A`) and
    /// the partner shows no PD evidence: neither a Discover Identity whose
    /// ID Header VDO is non-zero nor a linked `usb_power_delivery` node. No
    /// partner counts as no evidence. An all-zero identity counts as none,
    /// since the kernel (UCSI) can publish the identity directory with
    /// zeroed VDOs for a partner that never answered Discover Identity. An
    /// empty or unknown mode keeps `true`: non-PD is not proven then.
    ///
    /// [`typec_current`]: TypeCPort::typec_current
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

/// The current a Type-C source advertises through its Rp pull-up when no
/// USB PD contract exists (`power_operation_mode` other than
/// `usb_power_delivery`). There is no contract to grade then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeCCurrent {
    /// USB default power: 500 mA (USB 2.0), 900 mA (USB 3.x) or a BC 1.2
    /// charger, which the port cannot tell apart.
    Default,
    /// Type-C current at 1.5 A (7.5 W at 5 V).
    Current1_5A,
    /// Type-C current at 3.0 A (15 W at 5 V).
    Current3_0A,
}

impl TypeCCurrent {
    /// The power in mW the level allows at 5 V. `None` for
    /// [`TypeCCurrent::Default`]: UCSI cannot tell a USB 2.0 or 3.x port
    /// from a BC 1.2 charger, and its supply reports a 100 mA placeholder.
    pub fn power_mw(self) -> Option<u32> {
        match self {
            TypeCCurrent::Default => None,
            TypeCCurrent::Current1_5A => Some(7_500),
            TypeCCurrent::Current3_0A => Some(15_000),
        }
    }
}

/// Extract the value inside `[...]` from a sysfs choice list. Falls back to
/// the raw string when no brackets are present.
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
        // 48V (EPR) × 5A = 240W = 240_000 mW. Naive i32 multiply overflows
        // 48_000_000 µV × 5_000_000 µA — make sure i128 path is reached.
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
