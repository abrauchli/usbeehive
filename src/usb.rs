//! USB device data model shared by every backend; the sysfs walk is in the `sysfs` module.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use serde::Serialize;

use crate::usbclass;

/// A single interface descriptor of a USB device.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct UsbInterface {
    /// `bInterfaceNumber`.
    pub number: u32,
    /// `bInterfaceClass`.
    pub class_code: u8,
    /// `bInterfaceSubClass`.
    pub sub_class: u8,
    /// `bInterfaceProtocol`.
    pub protocol: u8,
    /// `""` if no driver is bound.
    pub driver: String,
}

/// One device from `/sys/bus/usb/devices/`; fields are public so tests and other backends can build
/// it.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct UsbDevice {
    /// Absolute sysfs path of the device directory.
    pub sysfs_path: PathBuf,
    /// Bus-port identifier as used in sysfs file names (e.g. `"1-1.4"`).
    pub bus_port: String,

    /// `idVendor`.
    pub vendor_id: u16,
    /// `idProduct`.
    pub product_id: u16,
    /// `manufacturer` string, or `""`.
    pub manufacturer: String,
    /// `product` string, or `""`.
    pub product: String,
    /// `serial` string, or `""`.
    pub serial: String,

    /// `version` string (e.g. `"2.10"`).
    pub version: String,
    /// Negotiated Mbps; Low Speed (1.5) is stored as `2`, `0` means not reported.
    pub speed: u32,
    /// `bMaxPower` × 2 (i.e. milliamps drawn from the upstream port).
    pub max_power_ma: u32,

    /// `bDeviceClass`.
    pub device_class: u8,
    /// `bDeviceSubClass`.
    pub device_sub_class: u8,
    /// `bDeviceProtocol`.
    pub device_protocol: u8,

    /// `busnum`.
    pub bus_num: u32,
    /// `devnum`.
    pub dev_num: u32,
    /// SuperSpeed RX-lane count.
    pub rx_lanes: u32,
    /// SuperSpeed TX-lane count.
    pub tx_lanes: u32,
    /// `removable` attribute (`"removable"`, `"fixed"`, `"unknown"`, `""`).
    pub removable: String,

    /// `bNumInterfaces`.
    pub num_interfaces: u32,
    /// `bNumConfigurations`.
    pub num_configurations: u32,

    /// Interfaces of the active configuration.
    pub interfaces: Vec<UsbInterface>,
    /// Direct children when this device is a hub.
    pub children: Vec<UsbDevice>,

    /// `device_class == 0x09`.
    pub is_hub: bool,
    /// Sysfs name starts with `"usb"` (a kernel-synthesized root hub).
    pub is_root_hub: bool,

    /// Decoded `bos_descriptors`: what the device is capable of, not what was negotiated
    /// ([`crate::bos`]). `None` is normal for USB 2.0-only devices.
    #[serde(default)]
    pub bos: Option<crate::bos::BosDescriptors>,

    /// sysfs `quirks` bitmask, 0 when absent; see [`USB_QUIRK_NO_BOS`].
    #[serde(default)]
    pub quirks: u32,

    /// Target of the `port` symlink (e.g. `usb5-port2`), empty for root hubs or when unread.
    #[serde(default)]
    pub port_id: String,

    /// `<port>/peer`: the companion root-hub port (USB 2.0 or 3.x half) of the same connector.
    /// Usually empty on hub-internal ports.
    #[serde(default)]
    pub port_peer_id: String,

    /// The companion port's `state`, or empty.
    /// A SuperSpeed device at 480 Mbps with `not attached` here never trained SuperSpeed: a USB
    /// 2.0-only cable or receptacle.
    #[serde(default)]
    pub port_peer_state: String,

    /// Port `connect_type`; empty when unreadable or `unknown`, which every hub-internal port
    /// reports.
    #[serde(default)]
    pub port_connect_type: String,

    /// `port/over_current_count`: u32, wraps to 0. Counts the port's lifetime, so may include
    /// earlier devices; [`crate::fault::FaultTracker`] tracks the rise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over_current_count: Option<u32>,

    /// `maxchild`; 0 for non-hubs and when unreadable.
    #[serde(default)]
    pub max_child: u32,

    /// Downstream ports `configured` or `suspended`. `None` (not a hub, or no port readable) is not
    /// zero used.
    #[serde(default)]
    pub ports_used: Option<u32>,

    /// Configuration `bmAttributes`: bit 6 self-powered, bit 5 remote wakeup. Bit 7 is always set,
    /// so 0 means not read.
    #[serde(default)]
    pub bm_attributes: u32,

    /// udev hwdb model name (`watch` feature), else empty.
    /// Advisory, often names the silicon or is stale; never overrides [`Self::product`].
    #[serde(default)]
    pub product_db: String,

    /// For `--raw`; backends may leave it empty.
    pub raw_attributes: BTreeMap<String, String>,
}

/// `BIT(17)` in `include/linux/usb/quirks.h`: the kernel never reads the BOS, so a missing one
/// means unknown, not USB 2.0 only.
pub const USB_QUIRK_NO_BOS: u32 = 1 << 17;

/// `BIT(10)` in `include/linux/usb/quirks.h`; does not affect BOS visibility.
pub const USB_QUIRK_NO_LPM: u32 = 1 << 10;

/// `USB_QUIRK_*` names by bit, from Linux 7.0 `include/linux/usb/quirks.h` (0-18). The kernel only
/// appends; later bits render as `bit<N>`.
const QUIRK_BIT_NAMES: [&str; 19] = [
    "STRING_FETCH_255",
    "RESET_RESUME",
    "NO_SET_INTF",
    "CONFIG_INTF_STRINGS",
    "RESET",
    "HONOR_BNUMINTERFACES",
    "DELAY_INIT",
    "LINEAR_UFRAME_INTR_BINTERVAL",
    "DEVICE_QUALIFIER",
    "IGNORE_REMOTE_WAKEUP",
    "NO_LPM",
    "LINEAR_FRAME_INTR_BINTERVAL",
    "DISCONNECT_SUSPEND",
    "DELAY_CTRL_MSG",
    "HUB_SLOW_RESET",
    "ENDPOINT_IGNORE",
    "SHORT_SET_ADDRESS_REQ_TIMEOUT",
    "NO_BOS",
    "FORCE_ONE_CONFIG",
];

/// Decode a kernel quirk bitmask into names, in ascending bit order.
///
/// Bits this build does not know are rendered `bit<N>` so a newer kernel's
/// quirks are still reported rather than silently dropped. An empty result
/// means the kernel applied no workaround to the device.
///
/// ```
/// use usbeehive::usb::quirk_names;
///
/// assert!(quirk_names(0).is_empty());
/// assert_eq!(quirk_names(0x400), vec!["NO_LPM".to_string()]);
/// assert_eq!(quirk_names(1 << 31), vec!["bit31".to_string()]);
/// ```
pub fn quirk_names(quirks: u32) -> Vec<String> {
    (0..u32::BITS)
        .filter(|bit| quirks & (1 << bit) != 0)
        .map(|bit| match QUIRK_BIT_NAMES.get(bit as usize) {
            Some(name) => (*name).to_string(),
            None => format!("bit{bit}"),
        })
        .collect()
}

impl UsbDevice {
    /// Names of the kernel quirks applied to this device, ascending by bit.
    pub fn quirk_names(&self) -> Vec<String> {
        quirk_names(self.quirks)
    }

    /// Device class name, else the distinct interface class names when the class is `0x00`, `0xFF`
    /// or `0xEF` (only grouping, as on nearly every webcam).
    pub fn function_class_names(&self) -> Vec<String> {
        if !matches!(self.device_class, 0x00 | 0xEF | 0xFF) {
            return vec![usbclass::class_name(self.device_class)];
        }
        let mut names: Vec<String> = Vec::new();
        for iface in &self.interfaces {
            let name = usbclass::class_name(iface.class_code);
            if name != "Composite" && !name.starts_with("0x") && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// `None` when `bmAttributes` was not read.
    pub fn self_powered(&self) -> Option<bool> {
        if self.bm_attributes == 0 {
            return None;
        }
        Some(self.bm_attributes & 0x40 != 0)
    }

    /// 500 mA on USB 2.0, 900 mA on SuperSpeed; `None` unless a bus-powered hub with `bmAttributes`
    /// read.
    pub fn hub_power_budget_ma(&self) -> Option<u32> {
        if !self.is_hub || self.self_powered()? {
            return None;
        }
        Some(if self.speed >= 5000 { 900 } else { 500 })
    }

    /// Sum of the children's declared `bMaxPower`, self-powered ones as 0. A declared maximum,
    /// never word it as "draws".
    pub fn hub_power_committed_ma(&self) -> Option<u32> {
        if self.children.is_empty() {
            return None;
        }
        Some(
            self.children
                .iter()
                .filter(|c| c.self_powered() != Some(true))
                .map(|c| c.max_power_ma)
                .sum(),
        )
    }

    /// Whether a rate below capability costs function: false for audio/HID only, true for any other
    /// class.
    /// `None` without interfaces, or when only audio/HID were read and some are unread.
    pub fn bandwidth_sensitive(&self) -> Option<bool> {
        const CLASS_AUDIO: u8 = 0x01;
        const CLASS_HID: u8 = 0x03;

        if self.interfaces.is_empty() {
            return None;
        }
        if self
            .interfaces
            .iter()
            .any(|i| !matches!(i.class_code, CLASS_AUDIO | CLASS_HID))
        {
            return Some(true);
        }
        let declared = usize::try_from(self.num_interfaces).unwrap_or(usize::MAX);
        if declared > self.interfaces.len() {
            return None;
        }
        Some(false)
    }
}

impl UsbDevice {
    /// The kernel suppressed the BOS (`USB_QUIRK_NO_BOS`): capability is unknown, never infer "USB
    /// 2.0 only" or any shortfall.
    pub fn bos_suppressed_by_quirk(&self) -> bool {
        self.quirks & USB_QUIRK_NO_BOS != 0
    }

    /// `None` without a BOS: normal on USB 2.0 devices (never a fault), or suppressed by quirk
    /// ([`Self::bos_suppressed_by_quirk`]).
    pub fn data_rate(&self) -> Option<crate::bos::DataRateAssessment> {
        self.bos
            .as_ref()
            .map(|b| crate::bos::DataRateAssessment::evaluate(self.speed, b))
    }
}

/// Negotiated link-speed tier; Low Speed (1.5 Mbps) is stored as `2` in [`UsbDevice::speed`], `0`
/// gives [`Self::Unknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LinkSpeed {
    /// Speed not reported by sysfs.
    Unknown,
    /// USB 1.x Low Speed — 1.5 Mbps.
    Low,
    /// USB 1.x Full Speed — 12 Mbps.
    Full,
    /// USB 2.0 High Speed — 480 Mbps.
    High,
    /// USB 3.0 / 3.1 Gen 1 SuperSpeed — 5 Gbps.
    Super,
    /// USB 3.1 Gen 2 SuperSpeed+ — 10 Gbps.
    SuperPlus,
    /// USB 3.2 Gen 2x2 / USB4 — 20 Gbps.
    SuperPlus20,
    /// USB4 — 40 Gbps.
    Usb4,
}

impl LinkSpeed {
    /// Pretty-printed label, identical to the value previously returned by [`speed_label`].
    pub fn label(self) -> &'static str {
        match self {
            LinkSpeed::Usb4 => "USB4 40 Gbps",
            LinkSpeed::SuperPlus20 => "USB4 20 Gbps",
            LinkSpeed::SuperPlus => "SuperSpeed+ 10 Gbps",
            LinkSpeed::Super => "SuperSpeed 5 Gbps",
            LinkSpeed::High => "High Speed 480 Mbps",
            LinkSpeed::Full => "Full Speed 12 Mbps",
            LinkSpeed::Low => "Low Speed 1.5 Mbps",
            LinkSpeed::Unknown => "Unknown speed",
        }
    }
}

/// Bucket a Mbps figure into a [`LinkSpeed`] tier.
pub fn link_speed_tier(mbps: u32) -> LinkSpeed {
    match mbps {
        s if s >= 40000 => LinkSpeed::Usb4,
        s if s >= 20000 => LinkSpeed::SuperPlus20,
        s if s >= 10000 => LinkSpeed::SuperPlus,
        s if s >= 5000 => LinkSpeed::Super,
        s if s >= 480 => LinkSpeed::High,
        s if s >= 12 => LinkSpeed::Full,
        s if s >= 2 => LinkSpeed::Low,
        _ => LinkSpeed::Unknown,
    }
}

impl UsbDevice {
    /// `product`, else `vid:pid`.
    pub fn display_name(&self) -> String {
        if !self.product.is_empty() {
            self.product.clone()
        } else {
            format!("{:04x}:{:04x}", self.vendor_id, self.product_id)
        }
    }

    /// Pretty-printed link speed (e.g.
    pub fn speed_label(&self) -> &'static str {
        speed_label(self.speed)
    }

    /// Speed tier negotiated on this device's upstream link.
    pub fn link_speed_tier(&self) -> LinkSpeed {
        link_speed_tier(self.speed)
    }

    /// `500 mA` or `1.5 A`; `None` when no current is recorded.
    pub fn power_label(&self) -> Option<String> {
        if self.max_power_ma == 0 {
            return None;
        }
        Some(if self.max_power_ma >= 1000 {
            format!("{:.1} A", self.max_power_ma as f64 / 1000.0)
        } else {
            format!("{} mA", self.max_power_ma)
        })
    }

    /// Parent's `bus_port` (`5-2.4` for `5-2.4.1`, `usb1` for `1-1`); `None` for root hubs. A sysfs
    /// name, not a path.
    pub fn parent_bus_port(&self) -> Option<String> {
        if self.is_root_hub {
            return None;
        }
        if let Some((head, _)) = self.bus_port.rsplit_once('.') {
            return Some(head.to_string());
        }
        if let Some((bus, _)) = self.bus_port.split_once('-') {
            return Some(format!("usb{bus}"));
        }
        None
    }
}

/// Translate a Mbps figure to a USB speed-tier label.
pub fn speed_label(speed: u32) -> &'static str {
    link_speed_tier(speed).label()
}

/// Root hubs plus orphans whose parent is not in `devs`: the entry points of a topology walk.
pub fn tree_roots(devs: &[UsbDevice]) -> Vec<&UsbDevice> {
    let names: HashSet<&str> = devs.iter().map(|d| d.bus_port.as_str()).collect();
    devs.iter()
        .filter(|d| match d.parent_bus_port() {
            None => true,
            Some(p) => !names.contains(p.as_str()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_classes(classes: &[u8], declared: u32) -> UsbDevice {
        UsbDevice {
            interfaces: classes
                .iter()
                .enumerate()
                .map(|(n, &class_code)| UsbInterface {
                    number: n as u32,
                    class_code,
                    ..Default::default()
                })
                .collect(),
            num_interfaces: declared,
            ..Default::default()
        }
    }

    #[test]
    fn function_class_names_list_the_interfaces_unless_the_device_class_says_it() {
        let names = |device_class: u8, classes: &[u8]| {
            UsbDevice {
                device_class,
                ..with_classes(classes, classes.len() as u32)
            }
            .function_class_names()
        };
        // A webcam with a button, for each class that names no function.
        for device_class in [0x00, 0xEF, 0xFF] {
            assert_eq!(
                names(device_class, &[0x0E, 0x0E, 0x01, 0x01, 0x03]),
                ["Video", "Audio", "HID"],
                "{device_class:#04x}"
            );
            assert_eq!(
                names(device_class, &[0xAA, 0x00, 0xFF]),
                ["Vendor Specific"]
            );
            assert!(names(device_class, &[]).is_empty());
        }
        assert_eq!(names(0x09, &[0x09]), ["Hub"]);
        assert_eq!(names(0xE0, &[0x03]), ["Wireless"]);
    }

    #[test]
    fn bandwidth_sensitive_true_for_other_classes() {
        assert_eq!(with_classes(&[0x08], 1).bandwidth_sensitive(), Some(true));
        assert_eq!(
            with_classes(&[0x02, 0x0A], 2).bandwidth_sensitive(),
            Some(true)
        );
        assert_eq!(with_classes(&[0xFF], 1).bandwidth_sensitive(), Some(true));
    }

    #[test]
    fn bandwidth_sensitive_none_without_interfaces() {
        assert_eq!(with_classes(&[], 0).bandwidth_sensitive(), None);
        assert_eq!(with_classes(&[], 2).bandwidth_sensitive(), None);
    }

    #[test]
    fn bandwidth_sensitive_partial_read() {
        // The unread interface could be any class.
        assert_eq!(with_classes(&[0x01], 2).bandwidth_sensitive(), None);
        assert_eq!(with_classes(&[0x0E], 2).bandwidth_sensitive(), Some(true));
        // `bNumInterfaces` unread (0): the read interfaces decide.
        assert_eq!(with_classes(&[0x03], 0).bandwidth_sensitive(), Some(false));
    }

    #[test]
    fn speed_label_thresholds() {
        assert_eq!(speed_label(0), "Unknown speed");
        assert_eq!(speed_label(2), "Low Speed 1.5 Mbps");
        assert_eq!(speed_label(12), "Full Speed 12 Mbps");
        assert_eq!(speed_label(480), "High Speed 480 Mbps");
        assert_eq!(speed_label(5000), "SuperSpeed 5 Gbps");
        assert_eq!(speed_label(10000), "SuperSpeed+ 10 Gbps");
        assert_eq!(speed_label(20000), "USB4 20 Gbps");
        assert_eq!(speed_label(40000), "USB4 40 Gbps");
    }

    #[test]
    fn link_speed_tier_buckets() {
        assert_eq!(link_speed_tier(0), LinkSpeed::Unknown);
        assert_eq!(link_speed_tier(2), LinkSpeed::Low);
        assert_eq!(link_speed_tier(12), LinkSpeed::Full);
        assert_eq!(link_speed_tier(480), LinkSpeed::High);
        assert_eq!(link_speed_tier(5_000), LinkSpeed::Super);
        assert_eq!(link_speed_tier(10_000), LinkSpeed::SuperPlus);
        assert_eq!(link_speed_tier(20_000), LinkSpeed::SuperPlus20);
        assert_eq!(link_speed_tier(40_000), LinkSpeed::Usb4);
    }

    #[test]
    fn link_speed_label_matches_legacy() {
        for mbps in [0, 2, 12, 480, 5_000, 10_000, 20_000, 40_000] {
            assert_eq!(link_speed_tier(mbps).label(), speed_label(mbps));
        }
    }

    #[test]
    fn parent_bus_port_resolves_levels() {
        let mk = |bp: &str, root: bool| UsbDevice {
            bus_port: bp.into(),
            is_root_hub: root,
            ..Default::default()
        };
        assert_eq!(
            mk("5-2.4.1", false).parent_bus_port().as_deref(),
            Some("5-2.4")
        );
        assert_eq!(mk("1-1", false).parent_bus_port().as_deref(), Some("usb1"));
        assert_eq!(mk("usb5", true).parent_bus_port(), None);
    }

    #[test]
    fn tree_roots_includes_root_hubs_and_orphans() {
        let root = UsbDevice {
            bus_port: "usb1".into(),
            is_root_hub: true,
            ..Default::default()
        };
        let attached = UsbDevice {
            bus_port: "1-1".into(),
            ..Default::default()
        };
        let orphan = UsbDevice {
            bus_port: "9-9".into(),
            ..Default::default()
        };
        let devs = vec![root, attached, orphan];
        let roots: Vec<&str> = tree_roots(&devs)
            .iter()
            .map(|d| d.bus_port.as_str())
            .collect();
        assert!(roots.contains(&"usb1"));
        assert!(roots.contains(&"9-9"));
        assert!(!roots.contains(&"1-1"));
    }

    #[test]
    fn power_label_formats() {
        let d = UsbDevice {
            max_power_ma: 0,
            ..Default::default()
        };
        assert!(d.power_label().is_none());
        let d = UsbDevice {
            max_power_ma: 100,
            ..Default::default()
        };
        assert_eq!(d.power_label().as_deref(), Some("100 mA"));
        let d = UsbDevice {
            max_power_ma: 1500,
            ..Default::default()
        };
        assert_eq!(d.power_label().as_deref(), Some("1.5 A"));
    }

    #[test]
    fn quirk_names_are_ascending_and_prefix_stripped() {
        assert!(quirk_names(0).is_empty());
        // 0x400 is a live RTL8153 value.
        assert_eq!(quirk_names(USB_QUIRK_NO_LPM), vec!["NO_LPM"]);
        assert_eq!(quirk_names(USB_QUIRK_NO_BOS), vec!["NO_BOS"]);
        assert_eq!(
            quirk_names(USB_QUIRK_NO_BOS | (1 << 1) | USB_QUIRK_NO_LPM),
            vec!["RESET_RESUME", "NO_LPM", "NO_BOS"]
        );
    }

    #[test]
    fn quirk_names_render_unknown_bits_rather_than_dropping_them() {
        // A newer kernel's bit must still be reported.
        assert_eq!(quirk_names(1 << 19), vec!["bit19"]);
        assert_eq!(quirk_names(1 << 31), vec!["bit31"]);
        assert_eq!(
            quirk_names(USB_QUIRK_NO_BOS | (1 << 19)),
            ["NO_BOS", "bit19"]
        );
    }

    #[test]
    fn self_powered_reads_bmattributes_bit6() {
        let mk = |bm: u32| UsbDevice {
            bm_attributes: bm,
            ..Default::default()
        };
        assert_eq!(mk(0xe0).self_powered(), Some(true));
        assert_eq!(mk(0xc0).self_powered(), Some(true));
        assert_eq!(mk(0xa0).self_powered(), Some(false));
        assert_eq!(mk(0x80).self_powered(), Some(false));
        assert_eq!(mk(0).self_powered(), None); // attribute absent
    }

    #[test]
    fn hub_power_budget_only_for_bus_powered_hubs() {
        let mk = |is_hub: bool, bm: u32, speed: u32| UsbDevice {
            is_hub,
            bm_attributes: bm,
            speed,
            ..Default::default()
        };
        assert_eq!(mk(true, 0xa0, 12).hub_power_budget_ma(), Some(500));
        assert_eq!(mk(true, 0xa0, 5000).hub_power_budget_ma(), Some(900));
        assert_eq!(mk(true, 0xe0, 480).hub_power_budget_ma(), None);
        assert_eq!(mk(false, 0xa0, 480).hub_power_budget_ma(), None);
        assert_eq!(mk(true, 0, 480).hub_power_budget_ma(), None);
    }

    #[test]
    fn hub_power_committed_sums_bus_powered_children_only() {
        let child = |ma: u32, bm: u32| UsbDevice {
            max_power_ma: ma,
            bm_attributes: bm,
            ..Default::default()
        };
        let mut hub = UsbDevice {
            is_hub: true,
            bm_attributes: 0xa0,
            ..Default::default()
        };
        assert_eq!(hub.hub_power_committed_ma(), None);

        hub.children = vec![child(90, 0xa0), child(98, 0xa0)];
        assert_eq!(hub.hub_power_committed_ma(), Some(188));

        // A self-powered child draws from its own supply, not this budget.
        hub.children.push(child(500, 0xe0));
        assert_eq!(hub.hub_power_committed_ma(), Some(188));

        // An unreadable child is counted: conservative for a budget.
        hub.children.push(child(100, 0));
        assert_eq!(hub.hub_power_committed_ma(), Some(288));
    }

    #[test]
    fn display_name_falls_back_to_vidpid() {
        let mut d = UsbDevice {
            vendor_id: 0x05AC,
            product_id: 0x12A8,
            ..Default::default()
        };
        assert_eq!(d.display_name(), "05ac:12a8");
        d.product = "iPhone".into();
        assert_eq!(d.display_name(), "iPhone");
    }
}
