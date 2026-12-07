//! Plain-data summary of a USB device or Type-C port.
//!
//! [`DeviceSummary`] is the structured façade most consumers reach for. It
//! carries a coarse classification (`category`, `device_class`,
//! `device_subclass`, `status`), the universal identity fields
//! (`vendor`, `product`, `vendor_id`, `product_id`, `primary_driver`), the
//! per-port/per-device transport stats (`link_speed_mbps`, `usb_version`,
//! `power`, `charging_diag`), and a `properties` list of `(machine_key,
//! value)` pairs for everything that doesn't fit a typed field.
//!
//! Owner of English display prose is the CLI text renderer
//! (`src/output.rs`) — `DeviceSummary` carries machine keys only. UI
//! clients translate keys to localized strings.
//!
//! Enums are extensible: adding a new `DeviceClass` / `Status` /
//! `PowerRole` variant is a non-breaking change. Consumers MUST treat
//! any unrecognized variant as `Unknown` / fall back to category-based
//! behavior.

use serde::Serialize;

use crate::cable::CableInfo;
use crate::diagnostic::ChargingDiagnostic;
use crate::pd::{decode_id_header, decode_ufp_vdo_highest_speed, product_type_label, ProductType};
use crate::power::PowerDeliveryPort;
use crate::typec::{TypeCPort, TypeCPowerSupply};
use crate::usb::{UsbDevice, UsbInterface};
use crate::usbclass;
use crate::vendor;

/// High-level grouping a [`DeviceSummary`] belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Category {
    /// Plain USB peripheral.
    UsbDevice,
    /// USB Type-C port (with or without a partner attached).
    TypeCPort,
    /// USB hub (`device_class == 0x09`).
    Hub,
}

/// Connection / power flow status surfaced to the UI layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Status {
    /// Type-C port with nothing attached.
    Empty,
    /// Attached (no active PD contract, or USB device).
    Connected,
    /// Attached and we are sinking PD power from this port.
    Charging,
    /// Attached and we are sourcing PD power through this port to a
    /// downstream device (e.g. host charging a phone).
    Sourcing,
}

/// Coarse device classification for UI badging / sorting / search.
///
/// Adding a new variant is non-breaking. UI consumers must treat any
/// unrecognized value as [`Self::Unknown`]. When [`DeviceSummary::category`]
/// is [`Category::TypeCPort`], `device_class` is always [`Self::Unknown`]
/// — Type-C ports don't get a device class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DeviceClass {
    /// USB-IF HID keyboard.
    Keyboard,
    /// USB-IF HID mouse.
    Mouse,
    /// HID device with `tablet` / `digitizer` / `pen` in the product name.
    InputTablet,
    /// HID device with `gamepad` / `joystick` / `controller` in the product name.
    Gamepad,
    /// USB-IF Mass Storage (0x08).
    Storage,
    /// USB-IF Video class with display-like product naming. Reserved —
    /// day-one fidelity is low; unmatched devices fall to [`Self::Unknown`].
    Display,
    /// USB-IF Audio (0x01).
    Audio,
    /// USB-IF Video (0x0E), camera variant.
    Camera,
    /// USB-IF Video (0x0E) with product-string match for capture cards.
    VideoCapture,
    /// USB-IF Printer (0x07).
    Printer,
    /// iPhones (Apple VID + product) and Android handsets — detected via
    /// product-string `android`, ADB/PTP+vendor-class interface signatures,
    /// or a phone-VID allowlist paired with PTP / MTP-shaped functions.
    Phone,
    /// USB-IF Hub (0x09).
    Hub,
    /// CDC Ethernet (0x02/0x06) or vendor-specific NIC driver.
    NetworkWired,
    /// USB-IF Wireless (0xE0) excluding Bluetooth subclass.
    NetworkWireless,
    /// FIDO / U2F / smartcard token (Yubico, Nitrokey, Titan, Solo, …).
    SecurityKey,
    /// USB-IF Smart Card / CCID (0x0B).
    SmartcardReader,
    /// USB-IF Wireless (0xE0) Radio Frequency subclass 0x01 / protocol 0x01.
    Bluetooth,
    /// CDC ACM (0x02/0x02) or vendor-specific USB-UART
    /// (FTDI, CP210x, CH340/CH341, PL2303, TI, MOS).
    Serial,
    /// Fallthrough — classification could not narrow the device.
    Unknown,
}

/// PD power-role for a Type-C port. Reflects the **current contract
/// direction** when one is active; otherwise reflects capability.
///
/// - `Sink` / `Source` — active contract in that direction
/// - `DualRole` — port is dual-role-capable but no active contract
/// - `Unknown` — port has no PD info (e.g. a plain USB-A device)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PowerRole {
    /// We are sourcing power out through this port.
    Source,
    /// We are sinking power in through this port (i.e. being charged).
    Sink,
    /// Port is dual-role-capable, no active contract.
    DualRole,
    /// No PD information.
    Unknown,
}

/// Per-entry power flow summary.
///
/// Invariant: `power_in_mw > 0` ⟺ "this port is actively sinking PD
/// power right now". `power_out_mw > 0` ⟺ "this port is actively
/// sourcing PD power right now". Both zero for non-PD-capable entries
/// (plain USB devices, hubs). For plain USB device descriptor draw see
/// the `usb_max_power_ma` entry in [`DeviceSummary::properties`].
///
/// All wattages here are *negotiated ceilings*, not measurements — UCSI
/// publishes the PD contract's operating point, never a metered flow.
/// Render them as "up to N W".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PowerSummary {
    /// Power the sink requested from this port, in milliwatts. This is
    /// the RDO operating power (a declared draw ceiling) when the UCSI
    /// reading is available, falling back to the active / advertised PDO
    /// power. Zero when not sinking, or for non-PD entries.
    pub power_in_mw: u32,
    /// Power flowing out of the host through this port, in milliwatts.
    /// Zero when not sourcing.
    pub power_out_mw: u32,
    /// Maximum power of the *active PDO* — what the negotiated contract
    /// allows, in milliwatts. Zero when no active contract could be
    /// inferred. When `contract_mw > power_in_mw` the sink is asking for
    /// less than the contract permits (sink-side limit, not cable/port).
    pub contract_mw: u32,
    /// Current contract direction (or capability when no contract).
    pub power_role: PowerRole,
}

impl Default for PowerSummary {
    fn default() -> Self {
        PowerSummary {
            power_in_mw: 0,
            power_out_mw: 0,
            contract_mw: 0,
            power_role: PowerRole::Unknown,
        }
    }
}

/// One renderable summary entry.
#[derive(Debug, Clone, Serialize)]
pub struct DeviceSummary {
    /// High-level grouping for color/iconography.
    pub category: Category,
    /// Coarse device classification. [`DeviceClass::Unknown`] when this
    /// is a [`Category::TypeCPort`] or classification couldn't narrow.
    pub device_class: DeviceClass,
    /// Optional fine-grain class hint (`"webcam"` / `"capture"` /
    /// `"sd_reader"` / …). Advisory only; UIs that don't care ignore it.
    /// Empty string by default. Never carries security-relevant info.
    pub device_subclass: String,
    /// Connection / power flow state.
    pub status: Status,
    /// Single-line title (e.g. `"USB-C Port 0"` or the product string).
    pub headline: String,
    /// Single-line subtitle (vendor + class).
    pub subtitle: String,
    /// Suggested freedesktop icon name.
    pub icon: String,
    /// USB descriptor `iManufacturer` (or vendor-DB fallback). Empty
    /// when both fail.
    pub vendor: String,
    /// USB descriptor `iProduct`. Empty when unset.
    pub product: String,
    /// `idVendor`. Zero for non-USB entries.
    pub vendor_id: u16,
    /// `idProduct`. Zero for non-USB entries.
    pub product_id: u16,
    /// Kernel driver bound to the device's first interface. Empty when
    /// no driver is bound — a meaningful UI signal.
    pub primary_driver: String,
    /// `(machine_key, value)` pairs for attributes that don't fit a typed
    /// field. Adding new keys is non-breaking; renaming or removing is
    /// breaking. Key vocabulary is daemon-owned and documented in
    /// CHANGELOG.
    pub properties: Vec<(String, String)>,
    /// Negotiated link speed in **Mbps**. Zero when unknown.
    pub link_speed_mbps: u32,
    /// Canonical USB version short form (`"2.0"`, `"3.2"`, `"4.0"`).
    /// Empty when unknown.
    pub usb_version: String,
    /// Power flow summary.
    pub power: PowerSummary,
    /// Computed charging diagnostic. Present only when the port is
    /// actively sinking PD power.
    pub charging_diag: Option<ChargingDiagnostic>,
    /// Computed **data-rate** assessment — negotiated link speed versus what
    /// the device's BOS says it can do. Present only for USB devices that
    /// published a Binary Object Store; `None` on USB 2.0-only devices and
    /// on every Type-C port entry.
    ///
    /// Deliberately separate from [`Self::charging_diag`]: that one is
    /// power-side and keyed on Type-C port numbers, this one is data-side
    /// and keyed on the summary [`Self::id`]. See [`crate::bos`].
    #[serde(default)]
    pub data_rate: Option<crate::bos::DataRateAssessment>,

    /// Original USB device, if this summary describes one.
    pub usb_device: Option<UsbDevice>,
    /// Original Type-C port, if this summary describes one.
    pub typec_port: Option<TypeCPort>,
    /// Companion PD port for `typec_port`.
    pub power_delivery: Option<PowerDeliveryPort>,
    /// Decoded cable info attached to `typec_port`.
    pub cable: Option<CableInfo>,
}

/// `true` when a hardware-database model name carries no information the
/// device's own `iProduct` string does not already carry — i.e. it is equal
/// to it, or contained in it (case-insensitively).
///
/// Ordinary substring containment, not tokenisation: hwdb legitimately
/// answers just `"Hub"` for generic silicon, which is noise next to an
/// `iProduct` of `"USB2.0 Hub"`, while `"RTS5411 Hub"` next to
/// `"4-Port USB 2.0 Hub"` names the actual chip and is worth surfacing.
fn adds_nothing_over_product(product_db: &str, product: &str) -> bool {
    if product.is_empty() {
        return false;
    }
    product.to_lowercase().contains(&product_db.to_lowercase())
}

fn canonical_usb_version(bcd: &str) -> String {
    // bcdUSB sysfs strings are decimal-formatted like "2.10", "3.20", "4.00".
    // The `.NN` part is *decimal subversion* in USB-IF convention, not a
    // fraction — "2.10" means USB 2.1, "3.20" means USB 3.2. Round-trip
    // through f32 to drop the trailing zero while preserving "2.0" / "4.0".
    if bcd.is_empty() {
        return String::new();
    }
    bcd.parse::<f32>()
        .map(|v| format!("{v:.1}"))
        .unwrap_or_default()
}

fn power_contract_string(psy: &TypeCPowerSupply) -> Option<String> {
    let _mw = psy.negotiated_power_mw()?;
    let v_uv = psy.voltage_now_uv?;
    let i_ua = psy.current_now_ua?;
    let volts = v_uv as f64 / 1_000_000.0;
    let amps = i_ua as f64 / 1_000_000.0;
    Some(format!("{volts:.1}V @ {amps:.2}A"))
}

fn is_security_key(vendor_id: u16, product_lower: &str) -> bool {
    // Yubico, Nitrokey by VID; everyone else by product-string heuristic.
    if vendor_id == 0x1050 || vendor_id == 0x20A0 {
        return true;
    }
    [
        "yubikey",
        "security key",
        "nitrokey",
        "solokey",
        "onlykey",
        "titan security",
        "fido",
    ]
    .iter()
    .any(|needle| product_lower.contains(needle))
}

/// Known phone-maker USB vendor IDs. Used as a fallback signal when a
/// composite advertises an MTP/PTP function but no ADB function — most real
/// phones do, modulo developer-mode off.
const PHONE_VIDS: &[u16] = &[
    0x18D1, // Google
    0x04E8, // Samsung
    0x22B8, // Motorola
    0x0FCE, // Sony Mobile
    0x1BBB, // Bullitt / Cat
    0x2A70, // OnePlus
    0x2717, // Xiaomi
    0x12D1, // Huawei
    0x19D2, // ZTE
    0x0BB4, // HTC
    0x1004, // LG Electronics
    0x0E8D, // MediaTek (used by many phone OEMs)
    0x2A45, // Meizu
    0x2916, // Oppo
    0x05C6, // Qualcomm (used by many Android composites)
];

fn iface_matches(ifaces: &[UsbInterface], class: u8, sub: u8, proto: u8) -> bool {
    ifaces
        .iter()
        .any(|i| i.class_code == class && i.sub_class == sub && i.protocol == proto)
}

fn is_phone(vendor_id: u16, product_lower: &str, ifaces: &[UsbInterface]) -> bool {
    if vendor_id == 0x05AC && product_lower.contains("iphone") {
        return true;
    }
    if product_lower.contains("android") {
        return true;
    }
    // ADB function signature. No camera, printer, or UART bridge uses this
    // triple — it's a strong positive indicator of an Android composite.
    if iface_matches(ifaces, 0xFF, 0x42, 0x01) {
        return true;
    }
    let has_ptp = iface_matches(ifaces, 0x06, 0x01, 0x01);
    // MTP isn't a USB-IF class — it's typically advertised as vendor-specific
    // (0xFF). Phones that expose MTP without ADB show a 0xFF interface
    // alongside the PTP one.
    let has_vendor_specific = ifaces.iter().any(|i| i.class_code == 0xFF);
    // PTP-only is a DSLR (Canon, Nikon). PTP paired with vendor-specific is
    // the Android composite shape.
    if has_ptp && has_vendor_specific {
        return true;
    }
    // Phone-VID fallback: catches Android phones that don't expose ADB and
    // are PTP-only (e.g. Cat S61 in MTP/Photo Transfer modes).
    if PHONE_VIDS.contains(&vendor_id) && (has_ptp || has_vendor_specific) {
        return true;
    }
    false
}

fn is_capture_card(product_lower: &str) -> bool {
    [
        "capture", "hdmi", "elgato", "cam link", "magewell", "av.io", "epiphan",
    ]
    .iter()
    .any(|needle| product_lower.contains(needle))
}

/// Drivers commonly bound to USB-to-UART vendor-specific bridges.
/// Matched against `UsbDevice.primary_driver()` to classify [`DeviceClass::Serial`].
const SERIAL_DRIVERS: &[&str] = &[
    "ftdi_sio",
    "cp210x",
    "ch341",
    "ch340",
    "pl2303",
    "ti_usb_3410_5052",
    "mos7720",
    "mos7840",
    "ark3116",
    "io_ti",
];

/// Drivers commonly bound to USB-to-Ethernet vendor-specific NICs.
const ETHERNET_DRIVERS: &[&str] = &[
    "cdc_ether",
    "r8152",
    "asix",
    "ax88179_178a",
    "ax88172a",
    "rndis_host",
    "smsc75xx",
    "smsc95xx",
    "lan78xx",
];

fn primary_driver(dev: &UsbDevice) -> String {
    dev.interfaces
        .iter()
        .find(|i| !i.driver.is_empty())
        .map(|i| i.driver.clone())
        .unwrap_or_default()
}

fn unique_drivers(dev: &UsbDevice) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for iface in &dev.interfaces {
        if !iface.driver.is_empty() && !out.contains(&iface.driver) {
            out.push(iface.driver.clone());
        }
    }
    out
}

/// Classify a [`UsbDevice`] into a coarse [`DeviceClass`] plus optional
/// subclass hint. Reads interface class/subclass/protocol bytes plus
/// vendor + product string heuristics. See CONTEXT.md for the day-one
/// fidelity matrix.
pub fn classify_usb(dev: &UsbDevice) -> (DeviceClass, String) {
    if dev.is_hub {
        return (DeviceClass::Hub, String::new());
    }

    let product_lower = dev.product.to_ascii_lowercase();

    // SecurityKey checked before HID — FIDO tokens advertise HID interfaces.
    if is_security_key(dev.vendor_id, &product_lower) {
        return (DeviceClass::SecurityKey, String::new());
    }
    if is_phone(dev.vendor_id, &product_lower, &dev.interfaces) {
        return (DeviceClass::Phone, String::new());
    }

    let driver = primary_driver(dev);
    let driver_l = driver.to_ascii_lowercase();

    // Interface-class scan. First match wins — order is important for
    // overlapping cases (e.g. CCID + HID is a smartcard, not a keyboard).
    let mut hid_keyboard = false;
    let mut hid_mouse = false;
    let mut hid_other = false;
    for iface in &dev.interfaces {
        match iface.class_code {
            0x0B => return (DeviceClass::SmartcardReader, String::new()),
            0x07 => return (DeviceClass::Printer, String::new()),
            0x08 => {
                let sub = match iface.sub_class {
                    0x06 => "scsi",
                    0x05 => "sff8070i",
                    0x04 => "ufi",
                    0x02 => "atapi",
                    _ => "",
                };
                return (DeviceClass::Storage, sub.into());
            }
            0x01 => {
                let sub = if product_lower.contains("microphone") || product_lower.contains("mic ")
                {
                    "microphone"
                } else if product_lower.contains("headset")
                    || product_lower.contains("headphone")
                    || product_lower.contains("earbud")
                    || product_lower.contains("airpod")
                {
                    "headset"
                } else if product_lower.contains("dac") || product_lower.contains("interface") {
                    "dac"
                } else {
                    ""
                };
                return (DeviceClass::Audio, sub.into());
            }
            0x0E => {
                if is_capture_card(&product_lower) {
                    return (DeviceClass::VideoCapture, "capture".into());
                }
                return (DeviceClass::Camera, "webcam".into());
            }
            0xE0 => {
                // Wireless. Subclass 0x01 = Radio Frequency. Protocol 0x01 = Bluetooth.
                if iface.sub_class == 0x01 && iface.protocol == 0x01 {
                    return (DeviceClass::Bluetooth, String::new());
                }
                return (DeviceClass::NetworkWireless, String::new());
            }
            0x02 => {
                // CDC. Subclass 0x06 = Ethernet, 0x02 = ACM (serial).
                match iface.sub_class {
                    0x06 => return (DeviceClass::NetworkWired, String::new()),
                    0x02 => return (DeviceClass::Serial, String::new()),
                    _ => {}
                }
            }
            0x03 => {
                // HID. Protocol 0x01 = keyboard, 0x02 = mouse. Tablets /
                // gamepads use product-string heuristics on the boot protocol 0.
                match iface.protocol {
                    0x01 => hid_keyboard = true,
                    0x02 => hid_mouse = true,
                    _ => hid_other = true,
                }
            }
            _ => {}
        }
    }

    // Vendor-specific driver allowlists for serial UARTs and NICs (FTDI,
    // CP210x, CH340, etc. don't advertise CDC).
    if SERIAL_DRIVERS.iter().any(|d| driver_l == *d) {
        return (DeviceClass::Serial, String::new());
    }
    if ETHERNET_DRIVERS.iter().any(|d| driver_l == *d) {
        return (DeviceClass::NetworkWired, String::new());
    }

    if hid_keyboard {
        return (DeviceClass::Keyboard, String::new());
    }
    if hid_mouse {
        return (DeviceClass::Mouse, String::new());
    }
    if hid_other {
        if ["tablet", "digitizer", "pen", "wacom"]
            .iter()
            .any(|n| product_lower.contains(n))
        {
            return (DeviceClass::InputTablet, String::new());
        }
        if ["gamepad", "joystick", "controller", "xbox", "dualshock"]
            .iter()
            .any(|n| product_lower.contains(n))
        {
            return (DeviceClass::Gamepad, String::new());
        }
    }

    (DeviceClass::Unknown, String::new())
}

fn icon_for_class(class: DeviceClass) -> &'static str {
    match class {
        DeviceClass::Keyboard => "input-keyboard",
        DeviceClass::Mouse => "input-mouse",
        DeviceClass::InputTablet => "input-tablet",
        DeviceClass::Gamepad => "input-gaming",
        DeviceClass::Storage => "drive-removable-media",
        DeviceClass::Display => "video-display",
        DeviceClass::Audio => "audio-card",
        DeviceClass::Camera => "camera-web",
        DeviceClass::VideoCapture => "camera-video",
        DeviceClass::Printer => "printer",
        DeviceClass::Phone => "phone",
        DeviceClass::Hub => "network-wired",
        DeviceClass::NetworkWired => "network-wired",
        DeviceClass::NetworkWireless => "network-wireless",
        DeviceClass::SecurityKey => "auth-smartcard",
        DeviceClass::SmartcardReader => "auth-smartcard",
        DeviceClass::Bluetooth => "bluetooth",
        DeviceClass::Serial => "utilities-terminal",
        DeviceClass::Unknown => "drive-removable-media-usb",
    }
}

fn refine_audio_icon(class: DeviceClass, subclass: &str) -> &'static str {
    if class == DeviceClass::Audio
        && (subclass == "headset" || subclass.contains("headphone") || subclass == "earbud")
    {
        "audio-headphones"
    } else {
        icon_for_class(class)
    }
}

impl DeviceSummary {
    /// Stable identifier suitable for diffing two snapshots.
    pub fn id(&self) -> String {
        if let Some(p) = &self.typec_port {
            format!("typec:{}", p.port_name)
        } else if let Some(d) = &self.usb_device {
            format!("usb:{}", d.bus_port)
        } else {
            String::new()
        }
    }

    /// Build a summary for a [`UsbDevice`].
    pub fn from_usb_device(dev: &UsbDevice) -> DeviceSummary {
        let vendor_name = vendor::lookup(dev.vendor_id);
        let has_vendor = !vendor::is_hex_fallback(&vendor_name);

        let device_type = if dev.device_class != 0 && dev.device_class != 0xFF {
            usbclass::class_name(dev.device_class)
        } else {
            let mut types: Vec<String> = Vec::new();
            for iface in &dev.interfaces {
                let t = usbclass::class_name(iface.class_code);
                if t == "Composite" || vendor::is_hex_fallback(&t) {
                    continue;
                }
                if !types.contains(&t) {
                    types.push(t);
                }
            }
            types.join(", ")
        };

        let mut subtitle = String::new();
        if has_vendor {
            subtitle.push_str(&vendor_name);
        }
        if !device_type.is_empty() {
            if !subtitle.is_empty() {
                subtitle.push_str(" · ");
            }
            subtitle.push_str(&device_type);
        }

        let (device_class, device_subclass) = classify_usb(dev);
        let icon = refine_audio_icon(device_class, &device_subclass).to_string();

        let vendor_display = if !dev.manufacturer.is_empty() {
            dev.manufacturer.clone()
        } else if has_vendor {
            vendor_name.clone()
        } else {
            String::new()
        };

        // Headline preference: iProduct descriptor first; otherwise
        // synthesize a friendlier name than the raw VID:PID. Lots of
        // built-in chips (Intel 8087:0029 Bluetooth, USB-IF root hubs,
        // composite SoCs) ship without an iProduct string — UI clients
        // showing only the headline would otherwise render "8087:0029".
        let headline = if !dev.product.is_empty() {
            dev.product.clone()
        } else {
            let mut parts: Vec<&str> = Vec::new();
            if !vendor_display.is_empty() {
                parts.push(&vendor_display);
            }
            if !device_type.is_empty() && !parts.iter().any(|p| p == &device_type.as_str()) {
                parts.push(&device_type);
            }
            if parts.is_empty() {
                dev.display_name()
            } else {
                parts.join(" ")
            }
        };

        let primary = primary_driver(dev);

        // Properties — machine keys per CONTEXT.md.
        let mut properties: Vec<(String, String)> = Vec::new();
        if !dev.serial.is_empty() {
            properties.push(("serial".into(), dev.serial.clone()));
        }
        match dev.removable.as_str() {
            "removable" | "fixed" => properties.push(("mount".into(), dev.removable.clone())),
            _ => {}
        }
        let drivers = unique_drivers(dev);
        if drivers.len() > 1 {
            properties.push(("drivers".into(), drivers.join(", ")));
        }
        if dev.max_power_ma > 0 {
            properties.push(("usb_max_power_ma".into(), dev.max_power_ma.to_string()));
        }

        // Transport flags — only emit booleans that fire. USB devices can't
        // expose DP or Thunderbolt altmodes; those live on the Type-C port.
        if (1..=480).contains(&dev.speed) {
            properties.push(("transport.usb2".into(), "true".into()));
        }
        if dev.speed >= 5000 {
            properties.push(("transport.usb3".into(), "true".into()));
        }

        // Capability (BOS) vs negotiated link. Every key here is optional —
        // USB 2.0-only devices publish no BOS at all, which is normal, so
        // absence must never render as a fault.
        let data_rate = dev.data_rate();
        if let Some(bos) = &dev.bos {
            if let Some(cid) = bos.container_id_string() {
                properties.push(("usb_bos_container_id".into(), cid));
            }
            if let Some((rx, tx)) = bos.lane_counts() {
                if rx > 0 {
                    properties.push(("usb_capable_rx_lanes".into(), rx.to_string()));
                }
                if tx > 0 {
                    properties.push(("usb_capable_tx_lanes".into(), tx.to_string()));
                }
            }
            // Billboard: why an alternate mode is (not) up. Facts only — no
            // warning flag and no signal, because a Billboard device that
            // never attempted a mode is often simply not plugged into a
            // Type-C port at all.
            if let Some(bb) = bos.billboard() {
                let svids: Vec<String> = bb
                    .alt_modes
                    .iter()
                    .map(|m| format!("{:04x}", m.svid))
                    .collect();
                if !svids.is_empty() {
                    properties.push(("usb_altmode_svids".into(), svids.join(",")));
                }
                if let Some(state) = bb.overall_state() {
                    properties.push(("usb_altmode_state".into(), state.label().into()));
                }
                let reasons = bb.failure_reasons();
                if !reasons.is_empty() {
                    properties.push(("usb_altmode_failure".into(), reasons.join(",")));
                }
            }
        } else if dev.bos_suppressed_by_quirk() {
            // The kernel refuses to read this device's BOS
            // (USB_QUIRK_NO_BOS). Absence here says nothing about what the
            // device can do — surface that explicitly so a client never
            // renders "no BOS" as "USB 2.0 only".
            properties.push(("usb_bos_suppressed".into(), "true".into()));
        }
        if let Some(a) = &data_rate {
            if a.capable_mbps > 0 {
                properties.push(("usb_capable_speed_mbps".into(), a.capable_mbps.to_string()));
                properties.push((
                    "usb_capable_speed".into(),
                    crate::usb::speed_label(a.capable_mbps).into(),
                ));
            }
            if !a.capable_gen.is_empty() {
                properties.push(("usb_capable_gen".into(), a.capable_gen.clone()));
            }
            if a.functional_floor_mbps > 0 {
                properties.push((
                    "usb_functional_floor_mbps".into(),
                    a.functional_floor_mbps.to_string(),
                ));
            }
            if a.verdict != crate::bos::DataRateVerdict::Unknown {
                properties.push(("usb_link_verdict".into(), a.verdict.label().into()));
            }
            // Flag key — present only when it fires, per the convention used
            // by the transport.* / cable.trust.* families.
            if a.is_warning {
                properties.push(("usb_link_degraded".into(), "true".into()));
            }
        }

        // Physical connector / port. `port.peer_state` is the companion of
        // the BOS verdict above: the BOS says "this device could go faster",
        // a peer state of `not attached` says "because the SuperSpeed lanes
        // of this connector never trained". Keys are absent, never zero,
        // when the kernel publishes no port object.
        if !dev.port_id.is_empty() {
            properties.push(("port.id".into(), dev.port_id.clone()));
        }
        if !dev.port_peer_id.is_empty() {
            properties.push(("port.peer_id".into(), dev.port_peer_id.clone()));
        }
        if !dev.port_peer_state.is_empty() {
            properties.push(("port.peer_state".into(), dev.port_peer_state.clone()));
        }
        if !dev.port_connect_type.is_empty() {
            properties.push(("port.connect_type".into(), dev.port_connect_type.clone()));
        }
        if dev.is_hub {
            if dev.max_child > 0 {
                properties.push(("hub.ports_total".into(), dev.max_child.to_string()));
            }
            if let Some(used) = dev.ports_used {
                properties.push(("hub.ports_used".into(), used.to_string()));
            }
        }

        // Power source and, for a bus-powered hub, its downstream budget
        // versus what its children have declared. Every figure here is a
        // *declared* maximum from a descriptor, never a measured draw.
        if let Some(self_powered) = dev.self_powered() {
            properties.push((
                "power.source".into(),
                if self_powered { "self" } else { "bus" }.into(),
            ));
        }
        if let Some(budget) = dev.hub_power_budget_ma() {
            properties.push(("hub.power_budget_ma".into(), budget.to_string()));
        }
        if let Some(committed) = dev.hub_power_committed_ma() {
            properties.push(("hub.power_committed_ma".into(), committed.to_string()));
        }

        // Kernel workarounds applied to this device, from the bitmask the
        // BOS work already reads. Absent when the kernel applied none.
        let quirks = dev.quirk_names();
        if !quirks.is_empty() {
            properties.push(("kernel.quirks".into(), quirks.join(",")));
        }

        // hwdb model name. Advisory and secondary: it never overrides the
        // device's own `iProduct`, and is omitted when it adds nothing over
        // it — hwdb answers "Hub" for a device whose iProduct already says
        // "USB2.0 Hub", but "RTS5411 Hub" for one that says
        // "4-Port USB 2.0 Hub", and only the latter is worth a key.
        if !dev.product_db.is_empty() && !adds_nothing_over_product(&dev.product_db, &dev.product) {
            properties.push(("product_db".into(), dev.product_db.clone()));
        }

        DeviceSummary {
            category: if dev.is_hub {
                Category::Hub
            } else {
                Category::UsbDevice
            },
            device_class,
            device_subclass,
            status: Status::Connected,
            headline,
            subtitle,
            icon,
            vendor: vendor_display,
            product: dev.product.clone(),
            vendor_id: dev.vendor_id,
            product_id: dev.product_id,
            primary_driver: primary,
            properties,
            link_speed_mbps: dev.speed,
            usb_version: canonical_usb_version(&dev.version),
            power: PowerSummary::default(),
            charging_diag: None,
            data_rate,
            usb_device: Some(dev.clone()),
            typec_port: None,
            power_delivery: None,
            cable: None,
        }
    }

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
    pub fn from_typec_port(
        port: &TypeCPort,
        pd: Option<PowerDeliveryPort>,
        cable_info: Option<CableInfo>,
        usb: Option<&UsbDevice>,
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
            // Type-C port entries carry no data-rate assessment: the BOS
            // belongs to the enumerated USB device, which gets its own
            // summary entry (correlated via the `usb_device` property).
            data_rate: None,
            usb_device: None,
            typec_port: Some(port.clone()),
            power_delivery: pd,
            cable: cable_info,
        };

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
                // unrecognized type.
                let product_type = hdr
                    .ufp_product_type
                    .or(hdr.dfp_product_type)
                    .unwrap_or(ProductType::Undefined);
                let product_label = product_type_label(product_type);
                let vendor_label = vendor::lookup(hdr.vendor_id);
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

        // Live PD contract — only when actually online.
        if let Some(psy) = &s.typec_port.as_ref().unwrap().power_supply {
            if psy.online {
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
        if let (Some(pd_port), Some(psy)) = (s.power_delivery.as_mut(), port.power_supply.as_ref())
        {
            if psy.online {
                if let Some(uv) = psy.voltage_now_uv {
                    if uv > 0 {
                        let live_mv = (uv / 1000) as u32;
                        pd_port.infer_active_source_pdo(live_mv);
                    }
                }
            }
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
        let requested_mw = port
            .power_supply
            .as_ref()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usb::UsbInterface;

    fn dev() -> UsbDevice {
        UsbDevice {
            vendor_id: 0x05AC,
            product_id: 0x12A8,
            product: "iPhone".into(),
            manufacturer: "Apple".into(),
            version: "2.10".into(),
            speed: 480,
            max_power_ma: 500,
            device_class: 0,
            interfaces: vec![UsbInterface {
                class_code: 0x03,
                protocol: 0x01,
                driver: "usbhid".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn usb_summary_extracts_structured_fields() {
        let s = DeviceSummary::from_usb_device(&dev());
        assert_eq!(s.headline, "iPhone");
        assert_eq!(s.vendor, "Apple");
        assert_eq!(s.product, "iPhone");
        assert_eq!(s.vendor_id, 0x05AC);
        assert_eq!(s.product_id, 0x12A8);
        assert_eq!(s.primary_driver, "usbhid");
        assert_eq!(s.link_speed_mbps, 480);
        assert_eq!(s.usb_version, "2.1");
        assert_eq!(s.device_class, DeviceClass::Phone);
        assert_eq!(s.category, Category::UsbDevice);
        // usb_max_power_ma surfaces in properties, not in `power`.
        assert_eq!(s.power.power_in_mw, 0);
        assert!(s
            .properties
            .iter()
            .any(|(k, v)| k == "usb_max_power_ma" && v == "500"));
    }

    #[test]
    fn hub_class_marks_hub() {
        let mut d = dev();
        d.device_class = 0x09;
        d.is_hub = true;
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(s.category, Category::Hub);
        assert_eq!(s.device_class, DeviceClass::Hub);
        assert_eq!(s.icon, "network-wired");
    }

    #[test]
    fn classify_keyboard_via_hid_protocol() {
        let d = UsbDevice {
            product: "Generic Keyboard".into(),
            interfaces: vec![UsbInterface {
                class_code: 0x03,
                protocol: 0x01,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::Keyboard);
    }

    #[test]
    fn classify_mouse_via_hid_protocol() {
        let d = UsbDevice {
            interfaces: vec![UsbInterface {
                class_code: 0x03,
                protocol: 0x02,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::Mouse);
    }

    #[test]
    fn classify_storage_via_class_code() {
        let d = UsbDevice {
            interfaces: vec![UsbInterface {
                class_code: 0x08,
                sub_class: 0x06,
                ..Default::default()
            }],
            ..Default::default()
        };
        let (class, sub) = classify_usb(&d);
        assert_eq!(class, DeviceClass::Storage);
        assert_eq!(sub, "scsi");
    }

    #[test]
    fn classify_smartcard_via_ccid_class() {
        let d = UsbDevice {
            interfaces: vec![UsbInterface {
                class_code: 0x0B,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::SmartcardReader);
    }

    #[test]
    fn classify_serial_via_cdc_acm() {
        let d = UsbDevice {
            interfaces: vec![UsbInterface {
                class_code: 0x02,
                sub_class: 0x02,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::Serial);
    }

    #[test]
    fn classify_serial_via_ftdi_driver() {
        let d = UsbDevice {
            interfaces: vec![UsbInterface {
                class_code: 0xFF,
                driver: "ftdi_sio".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::Serial);
    }

    #[test]
    fn classify_bluetooth_via_wireless_subclass() {
        let d = UsbDevice {
            interfaces: vec![UsbInterface {
                class_code: 0xE0,
                sub_class: 0x01,
                protocol: 0x01,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::Bluetooth);
    }

    #[test]
    fn classify_security_key_by_vid() {
        // Security keys advertise HID — must take precedence over keyboard.
        let d = UsbDevice {
            vendor_id: 0x1050,
            interfaces: vec![UsbInterface {
                class_code: 0x03,
                protocol: 0x01,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::SecurityKey);
    }

    #[test]
    fn classify_phone_iphone_by_vid_and_product() {
        let d = UsbDevice {
            vendor_id: 0x05AC,
            product: "iPhone".into(),
            interfaces: vec![UsbInterface {
                class_code: 0xFF,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::Phone);
    }

    #[test]
    fn classify_phone_android_via_adb_signature() {
        // Pixel-like composite with USB debugging enabled — ADB function
        // present alongside MTP (vendor-class) and an ACM serial diag
        // interface. The serial interface would otherwise win the inner
        // CDC-ACM branch and misclassify the device.
        let d = UsbDevice {
            vendor_id: 0x18D1,
            product: "Pixel 7".into(),
            interfaces: vec![
                UsbInterface {
                    class_code: 0xFF,
                    sub_class: 0x42,
                    protocol: 0x01,
                    ..Default::default()
                },
                UsbInterface {
                    class_code: 0x02,
                    sub_class: 0x02,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::Phone);
    }

    #[test]
    fn classify_phone_cat_s61_via_vid_and_ptp() {
        // Cat S61 (Bullitt 0x1BBB). iProduct is the model name — no `android`
        // substring — and the device exposes PTP + a CDC-ACM diag function.
        // Without the VID+PTP fallback this gets classified as Serial.
        let d = UsbDevice {
            vendor_id: 0x1BBB,
            product: "Cat S61".into(),
            interfaces: vec![
                UsbInterface {
                    class_code: 0x06,
                    sub_class: 0x01,
                    protocol: 0x01,
                    ..Default::default()
                },
                UsbInterface {
                    class_code: 0x02,
                    sub_class: 0x02,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::Phone);
    }

    #[test]
    fn classify_camera_not_misidentified_as_phone() {
        // DSLR exposing pure PTP (no vendor-class interface, unknown VID).
        // Must classify as Camera, not Phone — the heuristic threshold is
        // PTP + vendor-class, OR phone-VID + PTP.
        let d = UsbDevice {
            vendor_id: 0x04A9, // Canon
            product: "EOS R5".into(),
            interfaces: vec![UsbInterface {
                class_code: 0x06,
                sub_class: 0x01,
                protocol: 0x01,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_ne!(classify_usb(&d).0, DeviceClass::Phone);
    }

    #[test]
    fn classify_capture_card_product_heuristic() {
        let d = UsbDevice {
            product: "Elgato Cam Link 4K".into(),
            interfaces: vec![UsbInterface {
                class_code: 0x0E,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(classify_usb(&d).0, DeviceClass::VideoCapture);
    }

    #[test]
    fn canonical_usb_version_normalizes_bcd() {
        assert_eq!(canonical_usb_version(""), "");
        assert_eq!(canonical_usb_version("2.10"), "2.1");
        assert_eq!(canonical_usb_version("3.20"), "3.2");
        assert_eq!(canonical_usb_version("4.00"), "4.0");
        assert_eq!(canonical_usb_version("2.00"), "2.0");
    }

    #[test]
    fn headline_synthesizes_vendor_class_when_iproduct_is_empty() {
        // Intel 8087:0029 Bluetooth radio — built-in chip with no iProduct
        // descriptor. UI clients reading only `headline` should see
        // "Intel Wireless" instead of "8087:0029".
        let d = UsbDevice {
            vendor_id: 0x8087,
            product_id: 0x0029,
            product: String::new(),
            manufacturer: String::new(),
            device_class: 0xE0,
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(s.headline, "Intel Wireless");
        // Vendor / product / VID:PID are still exposed structurally for UI
        // clients that want to render the raw identifier.
        assert_eq!(s.vendor_id, 0x8087);
        assert_eq!(s.product_id, 0x0029);
    }

    #[test]
    fn headline_uses_manufacturer_descriptor_over_vendor_db() {
        // When the USB descriptor's `iManufacturer` is populated, prefer
        // that over the vendor DB lookup for the headline.
        let d = UsbDevice {
            vendor_id: 0x8087,
            product_id: 0x0029,
            product: String::new(),
            manufacturer: "Intel Corp.".into(),
            device_class: 0xE0,
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(s.headline, "Intel Corp. Wireless");
    }

    #[test]
    fn headline_falls_back_to_class_when_vendor_unknown() {
        let d = UsbDevice {
            vendor_id: 0xDEAD,
            product_id: 0xBEEF,
            product: String::new(),
            manufacturer: String::new(),
            device_class: 0x08, // Mass Storage
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(s.headline, "Mass Storage");
    }

    #[test]
    fn headline_falls_back_to_vendor_when_class_unknown() {
        let d = UsbDevice {
            vendor_id: 0x8087,
            product_id: 0x0029,
            product: String::new(),
            manufacturer: String::new(),
            device_class: 0,
            interfaces: vec![],
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(s.headline, "Intel");
    }

    #[test]
    fn headline_falls_back_to_vidpid_when_nothing_known() {
        let d = UsbDevice {
            vendor_id: 0xDEAD,
            product_id: 0xBEEF,
            product: String::new(),
            manufacturer: String::new(),
            device_class: 0,
            interfaces: vec![],
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(s.headline, "dead:beef");
    }

    #[test]
    fn headline_prefers_iproduct_descriptor_when_present() {
        // Existing behaviour preserved: a real iProduct string wins over
        // the synthesized vendor+class form.
        let d = UsbDevice {
            vendor_id: 0x05AC,
            product_id: 0x12A8,
            product: "iPhone".into(),
            manufacturer: "Apple".into(),
            device_class: 0,
            interfaces: vec![],
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(s.headline, "iPhone");
    }

    /// Helper for the connector/power/quirk key tests: fetch one property.
    fn prop<'a>(s: &'a DeviceSummary, key: &str) -> Option<&'a str> {
        s.properties
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn port_keys_mirror_the_reference_hub_connector() {
        // Live values for `5-2` (RTS5411): a USB 3 hub linked at 480 Mbps
        // whose companion root-hub port never saw the SuperSpeed lanes come
        // up. This pairing is what makes the BOS verdict actionable.
        let d = UsbDevice {
            bus_port: "5-2".into(),
            speed: 480,
            is_hub: true,
            port_id: "usb5-port2".into(),
            port_peer_id: "usb6-port2".into(),
            port_peer_state: "not attached".into(),
            port_connect_type: "hotplug".into(),
            max_child: 4,
            ports_used: Some(2),
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(prop(&s, "port.id"), Some("usb5-port2"));
        assert_eq!(prop(&s, "port.peer_id"), Some("usb6-port2"));
        assert_eq!(prop(&s, "port.peer_state"), Some("not attached"));
        assert_eq!(prop(&s, "port.connect_type"), Some("hotplug"));
        assert_eq!(prop(&s, "hub.ports_total"), Some("4"));
        assert_eq!(prop(&s, "hub.ports_used"), Some("2"));
    }

    #[test]
    fn port_keys_are_absent_rather_than_empty_or_zero() {
        // A hub-internal port has no peer and reports connect_type
        // "unknown", which the sysfs layer already drops. Nothing may be
        // emitted as an empty string, and a non-hub gets no hub.* key.
        let d = UsbDevice {
            bus_port: "5-2.4.1".into(),
            port_id: "5-2.4-port1".into(),
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(prop(&s, "port.id"), Some("5-2.4-port1"));
        for absent in [
            "port.peer_id",
            "port.peer_state",
            "port.connect_type",
            "hub.ports_total",
            "hub.ports_used",
            "power.source",
            "kernel.quirks",
            "product_db",
        ] {
            assert!(prop(&s, absent).is_none(), "{absent} must be absent");
        }
    }

    #[test]
    fn hub_ports_used_zero_is_emitted_but_unreadable_is_not() {
        // `Some(0)` is a real answer ("4-port hub, nothing plugged in" —
        // live on `3-6`); `None` means no port object was readable, which
        // must not be flattened into "0 in use".
        let mk = |used: Option<u32>| UsbDevice {
            is_hub: true,
            max_child: 4,
            ports_used: used,
            ..Default::default()
        };
        assert_eq!(
            prop(
                &DeviceSummary::from_usb_device(&mk(Some(0))),
                "hub.ports_used"
            ),
            Some("0")
        );
        assert!(prop(&DeviceSummary::from_usb_device(&mk(None)), "hub.ports_used").is_none());
    }

    #[test]
    fn power_source_and_hub_budget_track_bmattributes() {
        // Live `5-2.4`: a bus-powered USB 1.1 keyboard hub with a 90 mA
        // keyboard and a 98 mA mouse behind it.
        let child = |ma: u32| UsbDevice {
            max_power_ma: ma,
            bm_attributes: 0xa0,
            ..Default::default()
        };
        let d = UsbDevice {
            bus_port: "5-2.4".into(),
            speed: 12,
            is_hub: true,
            bm_attributes: 0xa0,
            children: vec![child(90), child(98)],
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(prop(&s, "power.source"), Some("bus"));
        assert_eq!(prop(&s, "hub.power_budget_ma"), Some("500"));
        assert_eq!(prop(&s, "hub.power_committed_ma"), Some("188"));
    }

    #[test]
    fn self_powered_hub_reports_source_but_no_budget() {
        // Live `5-2`: self-powered, so there is no bus-derived ceiling to
        // quote — but its one bus-powered child's commitment still is.
        let d = UsbDevice {
            is_hub: true,
            bm_attributes: 0xe0,
            children: vec![
                UsbDevice {
                    max_power_ma: 100,
                    bm_attributes: 0xa0,
                    ..Default::default()
                },
                UsbDevice {
                    max_power_ma: 100,
                    bm_attributes: 0xe0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(prop(&s, "power.source"), Some("self"));
        assert!(prop(&s, "hub.power_budget_ma").is_none());
        assert_eq!(prop(&s, "hub.power_committed_ma"), Some("100"));
    }

    #[test]
    fn kernel_quirks_render_names_not_the_bitmask() {
        // Live `5-2.1.1` (RTL8153) reads quirks = 0x400.
        let d = UsbDevice {
            quirks: crate::usb::USB_QUIRK_NO_LPM,
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(prop(&s, "kernel.quirks"), Some("NO_LPM"));

        let d = UsbDevice {
            quirks: crate::usb::USB_QUIRK_NO_LPM | crate::usb::USB_QUIRK_NO_BOS,
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(prop(&s, "kernel.quirks"), Some("NO_LPM,NO_BOS"));
    }

    #[test]
    fn product_db_only_when_it_adds_something() {
        // Live: hwdb says "RTS5411 Hub" where iProduct says "4-Port USB 2.0
        // Hub" — the chip name is a real capability clue, so it is emitted.
        let d = UsbDevice {
            product: "4-Port USB 2.0 Hub".into(),
            product_db: "RTS5411 Hub".into(),
            ..Default::default()
        };
        assert_eq!(
            prop(&DeviceSummary::from_usb_device(&d), "product_db"),
            Some("RTS5411 Hub")
        );

        // Live: hwdb says "AX200 Bluetooth" for a device with no iProduct.
        let d = UsbDevice {
            product_db: "AX200 Bluetooth".into(),
            ..Default::default()
        };
        assert_eq!(
            prop(&DeviceSummary::from_usb_device(&d), "product_db"),
            Some("AX200 Bluetooth")
        );

        // Live: hwdb says just "Hub" where iProduct says "USB2.0 Hub" —
        // pure noise, dropped.
        let d = UsbDevice {
            product: "USB2.0 Hub".into(),
            product_db: "Hub".into(),
            ..Default::default()
        };
        assert!(prop(&DeviceSummary::from_usb_device(&d), "product_db").is_none());

        // Identical strings are likewise dropped.
        let d = UsbDevice {
            product: "Widget".into(),
            product_db: "Widget".into(),
            ..Default::default()
        };
        assert!(prop(&DeviceSummary::from_usb_device(&d), "product_db").is_none());
    }

    #[test]
    fn adds_nothing_over_product_is_case_insensitive_containment() {
        assert!(adds_nothing_over_product("hub", "USB2.0 Hub"));
        assert!(adds_nothing_over_product("Widget", "Widget"));
        assert!(!adds_nothing_over_product(
            "RTS5411 Hub",
            "4-Port USB 2.0 Hub"
        ));
        // No iProduct at all: the database name is all the user gets.
        assert!(!adds_nothing_over_product("AX200 Bluetooth", ""));
    }

    #[test]
    fn transport_usb3_fires_for_superspeed() {
        let d = UsbDevice {
            speed: 10_000,
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert!(s
            .properties
            .iter()
            .any(|(k, v)| k == "transport.usb3" && v == "true"));
        assert!(!s.properties.iter().any(|(k, _)| k == "transport.usb2"));
    }

    #[test]
    fn transport_usb2_fires_for_highspeed() {
        let d = UsbDevice {
            speed: 480,
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert!(s
            .properties
            .iter()
            .any(|(k, v)| k == "transport.usb2" && v == "true"));
        assert!(!s.properties.iter().any(|(k, _)| k == "transport.usb3"));
    }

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
