//! USB device enumeration from `/sys/bus/usb/devices/`.
//!
//! sysfs interleaves device-level entries (`1-1`, `usb1`) with interface
//! entries (`1-1:1.0`) in the same directory. We treat any name containing
//! a colon as an interface child of its parent device.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::bos::SPEED_LOW_MBPS;
use crate::usb::{UsbDevice, UsbInterface};

use super::reader::{self, Sysfs};

impl Sysfs {
    /// Walk this sysfs root's USB devices directory and return a snapshot.
    ///
    /// Returns an empty `Vec` if the directory is missing.
    pub fn usb_devices(&self) -> Vec<UsbDevice> {
        enumerate_in(&self.usb_devices_dir())
    }
}

/// `bMaxPower` may be reported as `"500mA"` or just `"500"`. We pull the
/// leading run of digits.
fn parse_max_power(s: &str) -> u32 {
    let mut n: u32 = 0;
    for b in s.bytes() {
        if b.is_ascii_digit() {
            n = n.saturating_mul(10).saturating_add((b - b'0') as u32);
        } else if n > 0 {
            break;
        }
    }
    n
}

/// The `speed` attribute in whole Mbps. The kernel writes Low Speed, the only
/// speed that is not a whole number, as `1.5`; it is stored as
/// [`SPEED_LOW_MBPS`]. Anything malformed is 0, "not reported".
fn parse_speed(s: &str) -> u32 {
    if s == "1.5" {
        return SPEED_LOW_MBPS;
    }
    s.parse::<i64>().unwrap_or(0).max(0) as u32
}

fn read_interfaces(dev_path: &Path) -> Vec<UsbInterface> {
    let mut out = Vec::new();
    for entry in reader::entries(dev_path) {
        let name = entry.name;
        if !name.contains(':') {
            continue;
        }
        let if_path = entry.path;
        let Some(class) = reader::read_hex(if_path.join("bInterfaceClass")) else {
            continue;
        };
        let driver = reader::resolve_link(if_path.join("driver")).unwrap_or_default();
        let number = name
            .rsplit_once('.')
            .and_then(|(_, n)| n.parse().ok())
            .unwrap_or(0);
        out.push(UsbInterface {
            number,
            class_code: class as u8,
            sub_class: reader::read_hex(if_path.join("bInterfaceSubClass")).unwrap_or(0) as u8,
            protocol: reader::read_hex(if_path.join("bInterfaceProtocol")).unwrap_or(0) as u8,
            driver,
        });
    }
    out.sort_by_key(|i| i.number);
    out
}

/// Port states that mean "a device is sitting here". `powered`,
/// `reconnecting`, `unauthenticated` and friends are transient or empty, and
/// `not attached` is the idle case.
const OCCUPIED_PORT_STATES: [&str; 2] = ["configured", "suspended"];

/// The physical-connector view of a device: which hub port it hangs off,
/// that port's connector type, and — for a root-hub port — the companion
/// port of the *other* speed half of the same receptacle.
#[derive(Default)]
struct PortView {
    id: String,
    peer_id: String,
    peer_state: String,
    connect_type: String,
    over_current_count: Option<u32>,
}

/// Resolve `<dev>/port`, then `<port>/peer`.
///
/// Both are relative symlinks (`../5-0:1.0/usb5-port2`,
/// `../../../usb6/6-0:1.0/usb6-port2`). We deliberately *join* rather than
/// canonicalize: the kernel resolves the `..` components against the real
/// device directory at open() time, which is exactly what we want, and it
/// keeps the injectable-root design working for fixtures.
fn read_port_view(dev_path: &Path) -> PortView {
    let mut view = PortView::default();
    let Some(port_link) = reader::read_link(dev_path.join("port")) else {
        return view;
    };
    view.id = reader::link_target_name(&port_link).unwrap_or_default();
    let port_dir = dev_path.join(&port_link);

    // The port's lifetime over-current counter (u32 in the kernel, wraps to
    // 0). Anything that does not fit a u32 is treated as unreadable.
    view.over_current_count =
        reader::read_int(port_dir.join("over_current_count")).and_then(|n| u32::try_from(n).ok());

    // The kernel writes the literal "unknown" on every hub-internal port.
    // Emitting that would put a useless value on most devices; absence
    // already means "unknown" throughout this crate's key vocabulary.
    view.connect_type = reader::read_attr(port_dir.join("connect_type"))
        .filter(|s| s != "unknown")
        .unwrap_or_default();

    if let Some(peer_link) = reader::read_link(port_dir.join("peer")) {
        view.peer_id = reader::link_target_name(&peer_link).unwrap_or_default();
        view.peer_state =
            reader::read_attr(port_dir.join(&peer_link).join("state")).unwrap_or_default();
    }
    view
}

/// Count this hub's occupied downstream ports.
///
/// The port objects are children of the hub's *interface* directory
/// (`5-2/5-2:1.0/5-2-port1`, `usb5/5-0:1.0/usb5-port2`), not of the device
/// directory itself. `None` when no port object was readable — which is not
/// the same statement as "zero ports in use".
fn count_ports_used(dev_path: &Path) -> Option<u32> {
    let mut seen = false;
    let mut used = 0;
    for iface in reader::subdirs(dev_path) {
        if !iface
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains(':'))
        {
            continue;
        }
        for port in reader::subdirs(&iface) {
            if !port
                .file_name()
                .is_some_and(|n| n.to_string_lossy().contains("-port"))
            {
                continue;
            }
            let Some(state) = reader::read_attr(port.join("state")) else {
                continue;
            };
            seen = true;
            if OCCUPIED_PORT_STATES.contains(&state.as_str()) {
                used += 1;
            }
        }
    }
    seen.then_some(used)
}

/// Model name from the udev hardware database (`ID_MODEL_FROM_DATABASE`).
///
/// Only available when the `watch` feature brings in the `udev` crate; every
/// other build simply omits the name, which callers already treat as "not
/// looked up". Never fails loudly: a missing udev database, a fixture root,
/// or a device with no hwdb match all yield an empty string.
#[cfg(feature = "watch")]
fn read_product_db(path: &Path) -> String {
    udev::Device::from_syspath(path)
        .ok()
        .and_then(|d| {
            d.property_value("ID_MODEL_FROM_DATABASE")
                .map(|v| v.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

#[cfg(not(feature = "watch"))]
fn read_product_db(_path: &Path) -> String {
    String::new()
}

fn from_sysfs(path: &Path, name: &str) -> Option<UsbDevice> {
    if name.contains(':') {
        return None;
    }
    let vid = reader::read_hex(path.join("idVendor"))?;
    let pid = reader::read_hex(path.join("idProduct"))?;

    let device_class = reader::read_hex(path.join("bDeviceClass")).unwrap_or(0) as u8;
    let is_hub = device_class == 0x09;
    let port = read_port_view(path);

    let dev = UsbDevice {
        sysfs_path: path.to_path_buf(),
        bus_port: name.to_string(),
        vendor_id: vid as u16,
        product_id: pid as u16,
        manufacturer: reader::read_attr(path.join("manufacturer")).unwrap_or_default(),
        product: reader::read_attr(path.join("product")).unwrap_or_default(),
        serial: reader::read_attr(path.join("serial")).unwrap_or_default(),
        version: reader::read_attr(path.join("version")).unwrap_or_default(),
        removable: reader::read_attr(path.join("removable")).unwrap_or_default(),

        speed: parse_speed(&reader::read_attr(path.join("speed")).unwrap_or_default()),
        max_power_ma: parse_max_power(
            &reader::read_attr(path.join("bMaxPower")).unwrap_or_default(),
        ),
        bus_num: reader::read_int(path.join("busnum")).unwrap_or(0).max(0) as u32,
        dev_num: reader::read_int(path.join("devnum")).unwrap_or(0).max(0) as u32,
        rx_lanes: reader::read_int(path.join("rx_lanes")).unwrap_or(0).max(0) as u32,
        tx_lanes: reader::read_int(path.join("tx_lanes")).unwrap_or(0).max(0) as u32,
        num_configurations: reader::read_int(path.join("bNumConfigurations"))
            .unwrap_or(0)
            .max(0) as u32,
        num_interfaces: reader::read_attr(path.join("bNumInterfaces"))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),

        device_class,
        device_sub_class: reader::read_hex(path.join("bDeviceSubClass")).unwrap_or(0) as u8,
        device_protocol: reader::read_hex(path.join("bDeviceProtocol")).unwrap_or(0) as u8,

        is_hub,
        is_root_hub: name.starts_with("usb"),

        // Physical connector view. `port_peer_state` is the key that makes a
        // BOS capability shortfall actionable: a SuperSpeed-capable device
        // linked at 480 Mbps whose companion port reads `not attached` never
        // trained its SuperSpeed lanes.
        port_id: port.id,
        port_peer_id: port.peer_id,
        port_peer_state: port.peer_state,
        port_connect_type: port.connect_type,
        over_current_count: port.over_current_count,
        max_child: if is_hub {
            reader::read_int(path.join("maxchild")).unwrap_or(0).max(0) as u32
        } else {
            0
        },
        ports_used: if is_hub { count_ports_used(path) } else { None },

        // Config `bmAttributes` — bit 6 self-powered, bit 5 remote wakeup.
        // Without it `bMaxPower` cannot be read as a bus-power commitment.
        bm_attributes: reader::read_hex(path.join("bmAttributes")).unwrap_or(0),

        product_db: read_product_db(path),

        // Optional by design: USB 2.0-only devices publish no BOS and the
        // kernel does not create the attribute. Absence is never an error —
        // and when `USB_QUIRK_NO_BOS` is set it does not even imply the
        // device lacks the capability (see `UsbDevice::data_rate`).
        bos: reader::read_bytes(path.join("bos_descriptors"))
            .as_deref()
            .and_then(crate::bos::parse),
        quirks: reader::read_hex(path.join("quirks")).unwrap_or(0),

        interfaces: read_interfaces(path),
        children: Vec::new(),
        raw_attributes: reader::read_all_attrs(path),
    };

    Some(dev)
}

/// Attach each non-root device as a child of its parent (by `bus_port` name).
///
/// Processed deepest-first so a child's `children` vector is fully populated
/// before the child itself is cloned into its parent.
fn build_topology(devices: &mut [UsbDevice]) {
    let mut idx: HashMap<String, usize> = HashMap::with_capacity(devices.len());
    for (i, d) in devices.iter().enumerate() {
        idx.insert(d.bus_port.clone(), i);
    }

    let mut order: Vec<usize> = (0..devices.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(bus_port_depth(&devices[i].bus_port)));

    for i in order {
        let Some(parent) = devices[i].parent_bus_port() else {
            continue;
        };
        if let Some(&pi) = idx.get(&parent) {
            if pi == i {
                continue;
            }
            let child = devices[i].clone();
            devices[pi].children.push(child);
        }
    }
}

fn bus_port_depth(bp: &str) -> usize {
    if bp.starts_with("usb") {
        0
    } else {
        bp.matches('.').count() + 1
    }
}

pub(crate) fn enumerate_in(base: &Path) -> Vec<UsbDevice> {
    let mut entries: Vec<(PathBuf, String)> = reader::subdirs(base)
        .into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            Some((p, name))
        })
        .collect();
    entries.sort_by(|a, b| a.1.cmp(&b.1));

    let mut devices: Vec<UsbDevice> = entries
        .iter()
        .filter_map(|(p, n)| from_sysfs(p, n))
        .collect();
    build_topology(&mut devices);
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_max_power_strips_units() {
        assert_eq!(parse_max_power("500mA"), 500);
        assert_eq!(parse_max_power("100"), 100);
        assert_eq!(parse_max_power(""), 0);
        assert_eq!(parse_max_power("garbage"), 0);
    }

    #[test]
    fn parse_speed_maps_low_speed_and_keeps_the_integer_rule() {
        assert_eq!(parse_speed("1.5"), 2);
        assert_eq!(parse_speed("480"), 480);
        assert_eq!(parse_speed("10000"), 10_000);
        for s in ["", "garbage", "-1"] {
            assert_eq!(parse_speed(s), 0, "{s:?}");
        }
    }

    #[test]
    fn bus_port_depth_counts_dots() {
        assert_eq!(bus_port_depth("usb1"), 0);
        assert_eq!(bus_port_depth("1-1"), 1);
        assert_eq!(bus_port_depth("1-1.2"), 2);
        assert_eq!(bus_port_depth("1-1.2.3"), 3);
    }

    #[test]
    fn enumerate_missing_dir_returns_empty() {
        let result = enumerate_in(Path::new("/no/such/usbeehive/path"));
        assert!(result.is_empty());
    }
}
