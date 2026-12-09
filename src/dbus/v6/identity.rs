//! The Devices6 `identity` section (DBUS-V6-DESIGN-SPEC section 5, identity
//! rows): what the thing is.
//!
//! Every enum goes through an explicit `match` to its section 4 token
//! (tables 4.3, 4.4, 4.23). A key whose value is unknown is left out, never
//! sent as `""`, `0` or a sentinel (spec section 3, rule 4).

use zbus::Variant;

use super::{ov, SectionMap};
use crate::summary::{BuildContext, Category, DeviceClass, DeviceSummary};
use crate::usbids::VendorSource;

/// Build the `identity` section of `s`.
///
/// Keys: `device_class`, `device_subclass`, `vendor`, `vendor_source`,
/// `product`, `vendor_id`, `product_id`, `driver`, `drivers`, `serial`,
/// `mount`, `product_db`, `container_id`, `xid` (the partner's USB-IF XID
/// claim from `identity/cert_stat`, Type-C port entries only, absent when
/// zero). `vendor` follows the source order
/// of spec 4.38 (iManufacturer, system `usb.ids`, built-in table, kernel)
/// and `vendor_source` names the one that answered.
pub(super) fn identity(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let mut map = SectionMap::new();
    let mut put = |key: &str, value: Variant<'static>| {
        if let Some(v) = ov(value) {
            map.insert(key.to_string(), v);
        }
    };

    // Only USB entries have a USB device class: Type-C ports (spec 4.3:
    // Devices5 sent `Unknown`, Devices6 omits the key), display entries and
    // Thunderbolt entries carry none.
    if matches!(s.category, Category::UsbDevice | Category::Hub) {
        put("device_class", device_class_token(s.device_class).into());
    }
    if let Some(sub) = device_subclass_token(&s.device_subclass) {
        put("device_subclass", sub.into());
    }
    match &s.vendor_db {
        Some(v) if !v.name.is_empty() => {
            put("vendor", v.name.clone().into());
            put("vendor_source", vendor_source_token(v.source).into());
        }
        _ if !s.vendor.is_empty() => put("vendor", s.vendor.clone().into()),
        _ => {}
    }
    if !s.product.is_empty() {
        put("product", s.product.clone().into());
    }
    if s.vendor_id != 0 {
        put("vendor_id", u32::from(s.vendor_id).into());
    }
    if s.product_id != 0 {
        put("product_id", u32::from(s.product_id).into());
    }

    if let Some(dev) = &s.usb_device {
        if !s.primary_driver.is_empty() {
            put("driver", s.primary_driver.clone().into());
        }
        // Every bound driver, distinct, in interface order (Devices5 sent
        // the key only for two or more drivers; Devices6 always lists all).
        let mut drivers: Vec<String> = Vec::new();
        for iface in &dev.interfaces {
            if !iface.driver.is_empty() && !drivers.contains(&iface.driver) {
                drivers.push(iface.driver.clone());
            }
        }
        if !drivers.is_empty() {
            put("drivers", drivers.into());
        }
        if !dev.serial.is_empty() {
            put("serial", dev.serial.clone().into());
        }
        if let Some(mount) = mount_token(&dev.removable) {
            put("mount", mount.into());
        }
        if let Some(cid) = dev.bos.as_ref().and_then(|b| b.container_id_string()) {
            put("container_id", cid.into());
        }
    }

    // The partner's cert_stat VDO (vdos[1], USB-PD spec order): a claim,
    // never verified (D-18).
    if let Some(xid) = s
        .typec_port
        .as_ref()
        .and_then(|p| p.partner.as_ref())
        .and_then(|p| p.identity.as_ref())
        .and_then(|id| id.vdos.get(1).copied())
        .filter(|&x| x != 0)
    {
        put("xid", xid.into());
    }

    // The summary already applies the "adds nothing over iProduct" rule to
    // the hwdb name; it exists nowhere else as a typed field.
    if let Some((_, db)) = s.properties.iter().find(|(k, _)| k == "product_db") {
        if !db.is_empty() {
            put("product_db", db.clone().into());
        }
    }

    Some(("identity", map))
}

/// Spec table 4.38.
pub(super) fn vendor_source_token(src: VendorSource) -> &'static str {
    match src {
        VendorSource::Descriptor => "descriptor",
        VendorSource::UsbIds => "usb_ids",
        VendorSource::BuiltinTable => "builtin_table",
        VendorSource::Kernel => "kernel",
    }
}

/// Spec table 4.3.
pub(super) fn device_class_token(c: DeviceClass) -> &'static str {
    match c {
        DeviceClass::Keyboard => "keyboard",
        DeviceClass::Mouse => "mouse",
        DeviceClass::InputTablet => "input_tablet",
        DeviceClass::Gamepad => "gamepad",
        DeviceClass::Storage => "storage",
        DeviceClass::Display => "display",
        DeviceClass::Audio => "audio",
        DeviceClass::Camera => "camera",
        DeviceClass::VideoCapture => "video_capture",
        DeviceClass::Printer => "printer",
        DeviceClass::Phone => "phone",
        DeviceClass::Hub => "hub",
        DeviceClass::NetworkWired => "network_wired",
        DeviceClass::NetworkWireless => "network_wireless",
        DeviceClass::SecurityKey => "security_key",
        DeviceClass::SmartcardReader => "smartcard_reader",
        DeviceClass::Bluetooth => "bluetooth",
        DeviceClass::Serial => "serial",
        DeviceClass::Unknown => "unknown",
    }
}

/// Spec table 4.4: `None` for no hint, `unknown` for a hint outside the
/// table.
pub(super) fn device_subclass_token(sub: &str) -> Option<&'static str> {
    match sub {
        "" => None,
        "scsi" => Some("scsi"),
        "sff8070i" => Some("sff8070i"),
        "ufi" => Some("ufi"),
        "atapi" => Some("atapi"),
        "microphone" => Some("microphone"),
        "headset" => Some("headset"),
        "dac" => Some("dac"),
        "capture" => Some("capture"),
        "webcam" => Some("webcam"),
        _ => Some("unknown"),
    }
}

/// Spec table 4.23, from the kernel `removable` attribute: `None` when the
/// kernel says `unknown` or the attribute was unreadable.
pub(super) fn mount_token(removable: &str) -> Option<&'static str> {
    match removable {
        "" | "unknown" => None,
        "removable" => Some("removable"),
        "fixed" => Some("fixed"),
        _ => Some("unknown"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typec::{TypeCPartner, TypeCPort};
    use crate::usb::{UsbDevice, UsbInterface};

    fn get<'a>(map: &'a SectionMap, key: &str) -> Option<&'a Variant<'static>> {
        map.get(key).map(|v| &**v)
    }

    #[test]
    fn usb_device_identity_keys_and_absences() {
        let dev = UsbDevice {
            bus_port: "1-1".into(),
            product: "Widget".into(),
            manufacturer: "Acme".into(),
            vendor_id: 0x1234,
            product_id: 0,
            removable: "unknown".into(),
            interfaces: vec![
                UsbInterface {
                    driver: "usbhid".into(),
                    ..Default::default()
                },
                UsbInterface {
                    driver: "usbhid".into(),
                    ..Default::default()
                },
                UsbInterface {
                    driver: "snd-usb-audio".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&dev);
        let (name, map) = identity(&s, &BuildContext::default()).unwrap();
        assert_eq!(name, "identity");
        assert_eq!(get(&map, "vendor_id"), Some(&Variant::U32(0x1234)));
        assert_eq!(get(&map, "product"), Some(&Variant::from("Widget")));
        assert_eq!(get(&map, "driver"), Some(&Variant::from("usbhid")));
        assert_eq!(
            get(&map, "drivers"),
            Some(&Variant::from(vec![
                "usbhid".to_string(),
                "snd-usb-audio".to_string()
            ]))
        );
        assert!(map.contains_key("device_class"));
        // Unknown means absent: no product id, no serial, `removable`
        // `unknown`, no BOS.
        for key in [
            "product_id",
            "serial",
            "mount",
            "container_id",
            "product_db",
        ] {
            assert!(!map.contains_key(key), "{key} must be absent");
        }
    }

    #[test]
    fn typec_port_has_no_device_class_and_no_usb_keys() {
        let port = TypeCPort {
            port_number: 0,
            port_name: "port0".into(),
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, None, None);
        let (_, map) = identity(&s, &BuildContext::default()).unwrap();
        for key in ["device_class", "driver", "drivers", "serial", "mount"] {
            assert!(!map.contains_key(key), "{key} must be absent");
        }
    }

    #[test]
    fn vendor_source_follows_the_name_source() {
        // iManufacturer wins.
        let mut dev = UsbDevice {
            bus_port: "1-1".into(),
            manufacturer: "Acme".into(),
            vendor_id: 0x05AC,
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&dev);
        let (_, map) = identity(&s, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "vendor"), Some(&Variant::from("Acme")));
        assert_eq!(
            get(&map, "vendor_source"),
            Some(&Variant::from("descriptor"))
        );

        // No iManufacturer, no usb.ids: the built-in table.
        dev.manufacturer.clear();
        let s = DeviceSummary::from_usb_device(&dev);
        let (_, map) = identity(&s, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "vendor"), Some(&Variant::from("Apple")));
        assert_eq!(
            get(&map, "vendor_source"),
            Some(&Variant::from("builtin_table"))
        );

        // usb.ids attached: its name; Devices5 `vendor` keeps the table's.
        let names =
            crate::usbids::NameDb::with_usb_ids(crate::usbids::parse("05ac  Apple, Inc.\n"));
        let ctx = BuildContext {
            names: Some(&names),
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device_in(&dev, &ctx);
        assert_eq!(s.vendor, "Apple");
        let (_, map) = identity(&s, &ctx).unwrap();
        assert_eq!(get(&map, "vendor"), Some(&Variant::from("Apple, Inc.")));
        assert_eq!(get(&map, "vendor_source"), Some(&Variant::from("usb_ids")));

        // Unknown everywhere: neither key.
        dev.vendor_id = 0xDEAD;
        let s = DeviceSummary::from_usb_device_in(&dev, &ctx);
        let (_, map) = identity(&s, &ctx).unwrap();
        assert!(!map.contains_key("vendor"));
        assert!(!map.contains_key("vendor_source"));

        // A Thunderbolt router names its vendor through the kernel.
        let r = crate::thunderbolt::ThunderboltRouter {
            route: "0-1".into(),
            vendor_name: "Intel".into(),
            ..Default::default()
        };
        let s = DeviceSummary::from_thunderbolt_router_in(&r, &BuildContext::default());
        let (_, map) = identity(&s, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "vendor_source"), Some(&Variant::from("kernel")));
        assert_eq!(vendor_source_token(VendorSource::UsbIds), "usb_ids");
    }

    #[test]
    fn tokens_follow_the_spec_tables() {
        assert_eq!(
            device_class_token(DeviceClass::VideoCapture),
            "video_capture"
        );
        assert_eq!(
            device_class_token(DeviceClass::SmartcardReader),
            "smartcard_reader"
        );
        assert_eq!(device_class_token(DeviceClass::Unknown), "unknown");
        assert_eq!(device_subclass_token(""), None);
        assert_eq!(device_subclass_token("webcam"), Some("webcam"));
        assert_eq!(device_subclass_token("sd_reader"), Some("unknown"));
        assert_eq!(mount_token("removable"), Some("removable"));
        assert_eq!(mount_token("fixed"), Some("fixed"));
        assert_eq!(mount_token("unknown"), None);
        assert_eq!(mount_token(""), None);
        assert_eq!(mount_token("weird"), Some("unknown"));
    }
}
