//! USB device summaries: [`classify_usb`] and
//! [`DeviceSummary::from_usb_device`], plus the classification and
//! naming helpers only they use.

use super::{BuildContext, Category, DeviceClass, DeviceSummary, PowerSummary, Status};
use crate::usb::{UsbDevice, UsbInterface};
use crate::usbids::{VendorName, VendorSource};
use crate::vendor;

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
    // are PTP-only (e.g. Cat S61 in MTP/Photo Transfer modes) or MTP-only.
    // These vendors also make Wi-Fi dongles, LTE sticks and printers with
    // vendor-specific interfaces, so one counts only when it looks like
    // Android's MTP function: FF/FF/00 without a kernel driver. MTP is
    // handled in user space, so the interface has no driver, or `usbfs`
    // while a program (such as gvfs on GNOME) has claimed it.
    let has_mtp = ifaces.iter().any(|i| {
        i.class_code == 0xFF
            && i.sub_class == 0xFF
            && i.protocol == 0x00
            && (i.driver.is_empty() || i.driver == "usbfs")
    });
    PHONE_VIDS.contains(&vendor_id) && (has_ptp || has_mtp)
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

/// Drivers bound to USB-to-Ethernet adapters: the vendor-specific NICs and
/// the CDC Ethernet, NCM and RNDIS class drivers.
const ETHERNET_DRIVERS: &[&str] = &[
    "cdc_ether",
    "cdc_ncm",
    "r8152",
    "asix",
    "ax88179_178a",
    "ax88172a",
    "rndis_host",
    "smsc75xx",
    "smsc95xx",
    "lan78xx",
    "aqc111",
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

    // Before the interface scan: RNDIS declares itself as CDC ACM (02/02/FF)
    // or Wireless (E0/01/03), so only the bound driver tells it apart.
    if ETHERNET_DRIVERS.iter().any(|d| driver_l == *d) {
        return (DeviceClass::NetworkWired, String::new());
    }

    // Interface-class scan. First match wins — order is important for
    // overlapping cases (e.g. CCID + HID is a smartcard, not a keyboard).
    //
    // Of the HID interfaces the first keyboard or mouse decides: gaming mice
    // carry a keyboard interface for macro keys after the mouse, keyboards a
    // mouse interface after the keyboard.
    let mut hid_boot: Option<DeviceClass> = None;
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
                // CDC. Subclass 0x06 = Ethernet, 0x0D = NCM (Ethernet),
                // 0x02 = ACM (serial).
                match iface.sub_class {
                    0x06 | 0x0D => return (DeviceClass::NetworkWired, String::new()),
                    0x02 => return (DeviceClass::Serial, String::new()),
                    _ => {}
                }
            }
            0x03 => {
                // HID. Protocol 0x01 = keyboard, 0x02 = mouse. Tablets /
                // gamepads use product-string heuristics on the boot protocol 0.
                match iface.protocol {
                    0x01 => {
                        hid_boot.get_or_insert(DeviceClass::Keyboard);
                    }
                    0x02 => {
                        hid_boot.get_or_insert(DeviceClass::Mouse);
                    }
                    _ => hid_other = true,
                }
            }
            _ => {}
        }
    }

    // Vendor-specific driver allowlist for serial UARTs (FTDI, CP210x,
    // CH340, etc. don't advertise CDC).
    if SERIAL_DRIVERS.iter().any(|d| driver_l == *d) {
        return (DeviceClass::Serial, String::new());
    }

    if let Some(class) = hid_boot {
        return (class, String::new());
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
    /// Build a summary for a [`UsbDevice`].
    ///
    /// Context-free: equivalent to [`Self::from_usb_device_in`] with an
    /// empty [`BuildContext`], so no cross-device facts (hub depth) appear.
    pub fn from_usb_device(dev: &UsbDevice) -> DeviceSummary {
        Self::from_usb_device_in(dev, &BuildContext::default())
    }

    /// Build a summary for a [`UsbDevice`], reading cross-device facts
    /// from `ctx`.
    pub fn from_usb_device_in(dev: &UsbDevice, ctx: &BuildContext<'_>) -> DeviceSummary {
        let vendor_name = vendor::lookup(dev.vendor_id);
        let has_vendor = !vendor::is_hex_fallback(&vendor_name);

        let device_type = dev.function_class_names().join(", ");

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

        let vendor_db = if dev.manufacturer.is_empty() {
            ctx.vendor_name(dev.vendor_id)
        } else {
            Some(VendorName {
                name: dev.manufacturer.clone(),
                source: VendorSource::Descriptor,
            })
        };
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
        // `evaluate` compares the device against its own BOS only; the hub
        // chain above it, when the context has a topology, then says who
        // the shortfall points at (FIX-11).
        // The data link of the Type-C port this device's partner enumerated
        // as: computed from raw data through the topology, so it does not
        // depend on the order summaries are built in (D-04).
        // A port joined to a Thunderbolt router carries a Thunderbolt link:
        // its verdict lives on the `tb:` entry, never on a USB device.
        let data_link = ctx.topology.and_then(|topo| {
            topo.typec_port_for_usb(&dev.bus_port)
                .filter(|port| topo.router_for_typec(port).is_none())
                .and_then(|port| crate::datalink::assess_port(port, topo))
        });
        let mut data_rate = dev.data_rate();
        if let (Some(a), Some(topo)) = (data_rate.as_mut(), ctx.topology) {
            crate::bos::attribute(a, dev, topo);
        }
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
            // Who the shortfall points at (bos::attribute). CLI and JSON
            // only: neither key is on the Devices5 allowlist.
            if a.culprit == crate::verdict::Culprit::Hub {
                let hub = a.limiting_hub_id.as_deref().and_then(|id| {
                    let bus_port = id.strip_prefix("usb:")?;
                    ctx.topology?.usb(bus_port)
                });
                if let Some(hub) = hub {
                    properties.push(("usb_link_limited_by".into(), crate::bos::hub_label(hub)));
                }
            }
            if a.companion_missing {
                properties.push(("usb_link_companion_missing".into(), "true".into()));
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
        // Hubs above this device, root hub excluded. Absent (not zero) when
        // there is no topology or the parent chain is broken.
        if let Some(d) = ctx.topology.and_then(|t| t.hub_depth(&dev.bus_port)) {
            properties.push(("topology.hub_depth_raw".into(), d.raw.to_string()));
            properties.push(("topology.hub_depth_external".into(), d.external.to_string()));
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

        // The USB Ethernet interface this device carries (Phase 6, NET-01).
        // Every key is present only when the kernel reported its value.
        let network = crate::net::pick_for_usb(ctx.net_adapters, &dev.bus_port).cloned();
        if let Some(n) = &network {
            push_net_properties(&mut properties, n);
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
            charging: None,
            data_rate,
            battery: None,
            usb_device: Some(dev.clone()),
            typec_port: None,
            power_delivery: None,
            cable: None,
            network,
            display: None,
            tb_router: None,
            data_link,
            tb_route: None,
            usb4_active: None,
            trust: None,
            vendor_db,
            fault: None,
        }
    }
}

/// The `net.*` properties of a USB Ethernet interface, in a fixed order,
/// each only when known.
fn push_net_properties(properties: &mut Vec<(String, String)>, n: &crate::net::NetAdapter) {
    properties.push(("net.ifname".into(), n.ifname.clone()));
    let mut put = |key: &str, value: Option<String>| {
        if let Some(v) = value {
            properties.push((key.into(), v));
        }
    };
    put("net.speed_mbps", n.speed_mbps.map(|v| v.to_string()));
    put("net.duplex", n.duplex.clone());
    put("net.carrier", n.carrier.map(|v| v.to_string()));
    put("net.operstate", n.operstate.clone());
    put("net.rx_errors", n.rx_errors.map(|v| v.to_string()));
    put("net.tx_errors", n.tx_errors.map(|v| v.to_string()));
    put(
        "net.adapter_max_mbps",
        n.adapter_max_mbps.map(|v| v.to_string()),
    );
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

    /// The class of a device of vendor `vid` with `ifaces`, each
    /// `(class, subclass, protocol, driver)`.
    fn class_of(vid: u16, ifaces: &[(u8, u8, u8, &str)]) -> DeviceClass {
        let d = UsbDevice {
            vendor_id: vid,
            interfaces: ifaces
                .iter()
                .map(|&(class_code, sub_class, protocol, driver)| UsbInterface {
                    class_code,
                    sub_class,
                    protocol,
                    driver: driver.into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        classify_usb(&d).0
    }

    #[test]
    fn a_phone_vendor_with_a_vendor_interface_is_not_a_phone_by_itself() {
        // MediaTek MT7612U Wi-Fi dongle, Huawei and ZTE LTE sticks (the
        // second without a driver).
        for (vid, iface) in [
            (0x0E8D, (0xFF, 0xFF, 0xFF, "mt76x2u")),
            (0x12D1, (0xFF, 0xFF, 0x00, "option")),
            (0x19D2, (0xFF, 0xFF, 0xFF, "")),
        ] {
            assert_ne!(class_of(vid, &[iface]), DeviceClass::Phone, "{vid:04x}");
        }
        // A Samsung multifunction printer with an unbound scanner interface.
        assert_eq!(
            class_of(
                0x04E8,
                &[(0x07, 0x01, 0x02, "usblp"), (0xFF, 0xFF, 0xFF, "")]
            ),
            DeviceClass::Printer
        );
        // An older Samsung phone that offers MTP only.
        assert_eq!(
            class_of(0x04E8, &[(0xFF, 0xFF, 0x00, "")]),
            DeviceClass::Phone
        );
        // The same phone while a program has its storage open, alone and
        // next to its modem interface.
        assert_eq!(
            class_of(0x04E8, &[(0xFF, 0xFF, 0x00, "usbfs")]),
            DeviceClass::Phone
        );
        assert_eq!(
            class_of(
                0x04E8,
                &[(0xFF, 0xFF, 0x00, "usbfs"), (0x02, 0x02, 0x01, "cdc_acm")]
            ),
            DeviceClass::Phone
        );
        // The multifunction printer while a program scans.
        assert_eq!(
            class_of(
                0x04E8,
                &[(0x07, 0x01, 0x02, "usblp"), (0xFF, 0xFF, 0xFF, "usbfs")]
            ),
            DeviceClass::Printer
        );
    }

    #[test]
    fn ethernet_adapters_are_wired_whatever_class_they_declare() {
        for iface in [
            (0x02, 0x0D, 0x00, "cdc_ncm"),
            (0x02, 0x0D, 0x00, ""),
            (0x02, 0x02, 0xFF, "rndis_host"),
            (0xE0, 0x01, 0x03, "rndis_host"),
            (0xFF, 0xFF, 0x00, "aqc111"),
        ] {
            assert_eq!(
                class_of(0x1234, &[iface]),
                DeviceClass::NetworkWired,
                "{iface:?}"
            );
        }
        assert_eq!(
            class_of(0x1234, &[(0x02, 0x02, 0x01, "cdc_acm")]),
            DeviceClass::Serial
        );
        assert_eq!(
            class_of(0x1234, &[(0xE0, 0x01, 0x01, "btusb")]),
            DeviceClass::Bluetooth
        );
    }

    #[test]
    fn the_first_hid_boot_interface_tells_a_mouse_from_a_keyboard() {
        let mouse = (0x03, 0x01, 0x02, "usbhid");
        let keyboard = (0x03, 0x01, 0x01, "usbhid");
        assert_eq!(class_of(0x1234, &[mouse, keyboard]), DeviceClass::Mouse);
        assert_eq!(class_of(0x1234, &[keyboard, mouse]), DeviceClass::Keyboard);
    }

    #[test]
    fn a_class_ef_device_is_named_after_its_functions() {
        let mut d = UsbDevice {
            vendor_id: 0x046D,
            product: "Logitech StreamCam".into(),
            device_class: 0xEF,
            interfaces: [0x0E, 0x0E, 0x01, 0x01, 0x03]
                .map(|class_code| UsbInterface {
                    class_code,
                    ..Default::default()
                })
                .to_vec(),
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(s.subtitle, "Logitech · Video, Audio, HID");
        d.product.clear();
        let s = DeviceSummary::from_usb_device(&d);
        assert_eq!(s.headline, "Logitech Video, Audio, HID");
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

    /// The `usb_behind_hub` golden topology: a SuperSpeed LAN adapter at
    /// 480 Mbps under a USB 2.0 hub.
    fn lan_behind_usb2_hub() -> [UsbDevice; 2] {
        const LAN_BOS: &[u8] = &[
            0x05, 0x0f, 0x16, 0x00, 0x02, // BOS header, 2 caps
            0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, // USB 2.0 Extension
            0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07, // SuperSpeed
        ];
        [
            UsbDevice {
                bus_port: "2-1.1".into(),
                speed: 480,
                version: "3.20".into(),
                bos: crate::bos::parse(LAN_BOS),
                ..Default::default()
            },
            UsbDevice {
                bus_port: "2-1".into(),
                product: "4-Port USB 2.0 Hub".into(),
                speed: 480,
                version: "2.10".into(),
                is_hub: true,
                device_class: 0x09,
                ..Default::default()
            },
        ]
    }

    #[test]
    fn limited_by_names_the_hub_only_when_it_is_the_culprit() {
        let usb = lan_behind_usb2_hub();
        let topo = crate::topology::Topology::build(&usb, &[], &[], &[]);
        let ctx = BuildContext::with_topology(&topo);
        let s = DeviceSummary::from_usb_device_in(&usb[0], &ctx);
        assert_eq!(
            prop(&s, "usb_link_limited_by"),
            Some("4-Port USB 2.0 Hub (2-1)")
        );
        assert!(prop(&s, "usb_link_companion_missing").is_none());

        // No topology: no attribution, no key.
        let bare = DeviceSummary::from_usb_device(&usb[0]);
        assert!(prop(&bare, "usb_link_limited_by").is_none());

        // A SuperSpeed-capable hub is not the culprit: no key.
        let mut usb = lan_behind_usb2_hub();
        usb[1].version = "3.20".into();
        let topo = crate::topology::Topology::build(&usb, &[], &[], &[]);
        let ctx = BuildContext::with_topology(&topo);
        let s = DeviceSummary::from_usb_device_in(&usb[0], &ctx);
        assert!(prop(&s, "usb_link_limited_by").is_none());
        // Its SuperSpeed twin is missing (no peer, no Container ID twin).
        assert_eq!(prop(&s, "usb_link_companion_missing"), Some("true"));

        // Twin evidence from the peer port: neither key.
        usb[1].port_peer_state = "configured".into();
        let topo = crate::topology::Topology::build(&usb, &[], &[], &[]);
        let ctx = BuildContext::with_topology(&topo);
        let s = DeviceSummary::from_usb_device_in(&usb[0], &ctx);
        assert!(prop(&s, "usb_link_limited_by").is_none());
        assert!(prop(&s, "usb_link_companion_missing").is_none());
    }

    #[test]
    fn hub_depth_keys_come_from_the_context_topology() {
        let usb = [
            UsbDevice {
                bus_port: "usb2".into(),
                is_root_hub: true,
                ..Default::default()
            },
            UsbDevice {
                bus_port: "2-1".into(),
                is_hub: true,
                removable: "removable".into(),
                ..Default::default()
            },
            UsbDevice {
                bus_port: "2-1.1".into(),
                ..Default::default()
            },
            UsbDevice {
                bus_port: "3-1.2".into(),
                ..Default::default()
            },
        ];
        let topo = crate::topology::Topology::build(&usb, &[], &[], &[]);
        let ctx = BuildContext::with_topology(&topo);

        let hub = DeviceSummary::from_usb_device_in(&usb[1], &ctx);
        assert_eq!(prop(&hub, "topology.hub_depth_raw"), Some("0"));
        assert_eq!(prop(&hub, "topology.hub_depth_external"), Some("0"));
        let leaf = DeviceSummary::from_usb_device_in(&usb[2], &ctx);
        assert_eq!(prop(&leaf, "topology.hub_depth_raw"), Some("1"));
        assert_eq!(prop(&leaf, "topology.hub_depth_external"), Some("1"));

        // Unresolved chain (orphan) and the context-free constructor: absent.
        let orphan = DeviceSummary::from_usb_device_in(&usb[3], &ctx);
        let bare = DeviceSummary::from_usb_device(&usb[2]);
        for s in [&orphan, &bare] {
            assert!(prop(s, "topology.hub_depth_raw").is_none());
            assert!(prop(s, "topology.hub_depth_external").is_none());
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
}
