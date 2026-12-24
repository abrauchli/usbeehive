//! Programmatic builder for hand-crafted sysfs trees used by integration tests.
//!
//! sysfs is a directory of small text files; replicating that on a tmpdir
//! gives us deterministic, portable fixtures without needing data captured
//! from a specific machine.
//!
//! Fixtures that more than one test file needs live here, not as copies.

#![allow(dead_code, missing_docs)]

use std::fs;
use std::path::{Path, PathBuf};

/// A scratch directory cleaned up on `Drop`. Spelled out by hand to avoid a
/// `tempfile` dev-dependency.
pub struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    pub fn new(label: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        let n = N.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("wcfix-{label}-{pid}-{n}"));
        fs::create_dir_all(&path).unwrap();
        TempRoot { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn write_attr(dir: &Path, name: &str, value: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(name), value).unwrap();
}

/// Write a raw `bos_descriptors` binary blob for an already-written USB
/// device. Deliberately a free function rather than a `UsbDeviceFixture`
/// field: on real hardware the attribute is absent on USB 2.0-only devices,
/// so "no call" is the default and most fixtures should stay that way.
#[allow(dead_code)]
pub fn write_bos(root: &Path, bus_port: &str, blob: &[u8]) {
    let dir = root.join("bus/usb/devices").join(bus_port);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("bos_descriptors"), blob).unwrap();
}

/// Add a minimal USB device entry under `<root>/bus/usb/devices/<bus_port>/`.
pub struct UsbDeviceFixture<'a> {
    pub bus_port: &'a str,
    pub vendor: u16,
    pub product: u16,
    pub product_name: &'a str,
    pub manufacturer: &'a str,
    pub serial: &'a str,
    pub speed_mbps: u32,
    pub max_power_ma: u32,
    pub version: &'a str,
    pub device_class: u8,
    pub bus_num: u32,
    pub dev_num: u32,
    pub interfaces: &'a [InterfaceFixture<'a>],
    pub removable: &'a str,
}

pub struct InterfaceFixture<'a> {
    pub number: u32,
    pub class: u8,
    pub sub_class: u8,
    pub protocol: u8,
    pub driver: &'a str,
}

impl<'a> UsbDeviceFixture<'a> {
    pub fn write(&self, root: &Path) {
        let usb_dir = root.join("bus/usb/devices").join(self.bus_port);
        fs::create_dir_all(&usb_dir).unwrap();
        write_attr(&usb_dir, "idVendor", &format!("{:04x}", self.vendor));
        write_attr(&usb_dir, "idProduct", &format!("{:04x}", self.product));
        if !self.product_name.is_empty() {
            write_attr(&usb_dir, "product", self.product_name);
        }
        if !self.manufacturer.is_empty() {
            write_attr(&usb_dir, "manufacturer", self.manufacturer);
        }
        if !self.serial.is_empty() {
            write_attr(&usb_dir, "serial", self.serial);
        }
        write_attr(&usb_dir, "speed", &self.speed_mbps.to_string());
        write_attr(&usb_dir, "bMaxPower", &format!("{}mA", self.max_power_ma));
        write_attr(&usb_dir, "version", self.version);
        write_attr(
            &usb_dir,
            "bDeviceClass",
            &format!("{:02x}", self.device_class),
        );
        write_attr(&usb_dir, "busnum", &self.bus_num.to_string());
        write_attr(&usb_dir, "devnum", &self.dev_num.to_string());
        write_attr(&usb_dir, "removable", self.removable);
        write_attr(
            &usb_dir,
            "bNumInterfaces",
            &self.interfaces.len().to_string(),
        );
        for iface in self.interfaces {
            let if_dir = usb_dir.join(format!("{}:1.{}", self.bus_port, iface.number));
            fs::create_dir_all(&if_dir).unwrap();
            write_attr(&if_dir, "bInterfaceClass", &format!("{:02x}", iface.class));
            write_attr(
                &if_dir,
                "bInterfaceSubClass",
                &format!("{:02x}", iface.sub_class),
            );
            write_attr(
                &if_dir,
                "bInterfaceProtocol",
                &format!("{:02x}", iface.protocol),
            );
            if !iface.driver.is_empty() {
                let driver_target = root.join(format!("bus/usb/drivers/{}", iface.driver));
                fs::create_dir_all(&driver_target).unwrap();
                std::os::unix::fs::symlink(&driver_target, if_dir.join("driver")).unwrap();
            }
        }
    }
}

/// Write the `bmAttributes` config-descriptor byte for an already-written USB
/// device. Bit 6 = self-powered, bit 5 = remote wakeup, bit 7 reserved-set —
/// so `0xa0` is bus-powered + wakeup and `0xe0` is self-powered + wakeup.
pub fn write_bm_attributes(root: &Path, bus_port: &str, value: u8) {
    let dir = root.join("bus/usb/devices").join(bus_port);
    fs::create_dir_all(&dir).unwrap();
    write_attr(&dir, "bmAttributes", &format!("{value:02x}"));
}

/// Write the `quirks` bitmask for an already-written USB device, the way the
/// kernel does (bare lowercase hex, no `0x` prefix).
pub fn write_quirks(root: &Path, bus_port: &str, value: u32) {
    let dir = root.join("bus/usb/devices").join(bus_port);
    fs::create_dir_all(&dir).unwrap();
    write_attr(&dir, "quirks", &format!("{value:x}"));
}

/// Create one downstream port object for a hub, the way the kernel does:
/// the port directory is a child of the hub's **interface 0** directory, not
/// of the hub device directory (`5-2/5-2:1.0/5-2-port1`,
/// `usb5/5-0:1.0/usb5-port2`).
///
/// Returns the port directory so callers can add `peer` links to it.
///
/// `hub_bus_port` is the hub's own sysfs name; `iface` is the interface
/// directory basename (real kernels use `5-2:1.0` for a normal hub and
/// `5-0:1.0` for root hub `usb5`); `port_name` is the full port object name.
pub fn write_hub_port(
    root: &Path,
    hub_bus_port: &str,
    iface: &str,
    port_name: &str,
    state: &str,
    connect_type: &str,
) -> PathBuf {
    let dir = root
        .join("bus/usb/devices")
        .join(hub_bus_port)
        .join(iface)
        .join(port_name);
    fs::create_dir_all(&dir).unwrap();
    write_attr(&dir, "state", state);
    if !connect_type.is_empty() {
        write_attr(&dir, "connect_type", connect_type);
    }
    dir
}

/// Write the hub's `maxchild` attribute.
pub fn write_maxchild(root: &Path, hub_bus_port: &str, maxchild: u32) {
    let dir = root.join("bus/usb/devices").join(hub_bus_port);
    fs::create_dir_all(&dir).unwrap();
    write_attr(&dir, "maxchild", &maxchild.to_string());
}

/// Link a device to the hub port it hangs off, the way the kernel does — a
/// relative `port` symlink from the device directory to the port object
/// (`5-2/port -> ../5-0:1.0/usb5-port2`).
pub fn link_device_port(root: &Path, bus_port: &str, port_dir: &Path) {
    let dev_dir = root.join("bus/usb/devices").join(bus_port);
    fs::create_dir_all(&dev_dir).unwrap();
    let link = dev_dir.join("port");
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(port_dir, link).unwrap();
}

/// Link two root-hub port objects as companions of the same physical
/// connector — the kernel's `peer` symlink, which is what tells you that the
/// SuperSpeed half of a receptacle never trained.
pub fn link_port_peer(port_dir: &Path, peer_dir: &Path) {
    let link = port_dir.join("peer");
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(peer_dir, link).unwrap();
}

/// A USB hub interface bound to the `hub` driver.
pub const HUB_IFACE: &[InterfaceFixture] = &[InterfaceFixture {
    number: 0,
    class: 0x09,
    sub_class: 0,
    protocol: 0,
    driver: "hub",
}];

/// A Linux root hub `usb<bus>` with the given link speed and USB version.
pub fn root_hub(root: &Path, bus: u32, speed_mbps: u32, version: &str, product: u16) {
    let bus_port = format!("usb{bus}");
    UsbDeviceFixture {
        bus_port: &bus_port,
        vendor: 0x1D6B,
        product,
        product_name: "xHCI Host Controller",
        manufacturer: "Linux xhci-hcd",
        serial: "0000:00:14.0",
        speed_mbps,
        max_power_ma: 0,
        version,
        device_class: 0x09,
        bus_num: bus,
        dev_num: 1,
        removable: "unknown",
        interfaces: HUB_IFACE,
    }
    .write(root);
}

/// Real blob captured from a "USB 10/100/1000 LAN" adapter: advertises
/// SuperSpeed (`wSpeedsSupported == 0x000E`) but declares full functionality
/// already at High Speed (`bFunctionalitySupport == 2`).
///
/// The frozen `tests/dbus_interface.rs` keeps its own copy.
pub const BOS_LAN_SUPERSPEED: &[u8] = &[
    0x05, 0x0f, 0x16, 0x00, 0x02, //
    0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, //
    0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07,
];

/// `BOS_LAN_SUPERSPEED` with bFunctionalitySupport 0x03: the adapter declares
/// full function only from SuperSpeed (5 Gbps), so 480 Mbps is Degraded.
pub const BOS_LAN_SS_FLOOR: &[u8] = &[
    0x05, 0x0f, 0x16, 0x00, 0x02, //
    0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, //
    0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x03, 0x0a, 0xff, 0x07,
];

/// Root hubs usb2/usb3, a USB 2.0 hub `2-1` and an ASIX adapter `2-1.1` at
/// 480 Mbps carrying `adapter_bos`. With `root_port_peered` the first ports
/// of the two root hubs are SuperSpeed companions; without it `usb2-port1`
/// is a USB 2-only port.
pub fn write_adapter_behind_usb2_hub(r: &Path, adapter_bos: &[u8], root_port_peered: bool) {
    root_hub(r, 2, 480, " 2.00", 0x0002);
    root_hub(r, 3, 5000, " 3.10", 0x0003);
    let usb2_port1 = write_hub_port(r, "usb2", "2-0:1.0", "usb2-port1", "configured", "hotplug");
    let usb3_port1 = write_hub_port(
        r,
        "usb3",
        "3-0:1.0",
        "usb3-port1",
        "not attached",
        "hotplug",
    );
    if root_port_peered {
        link_port_peer(&usb2_port1, &usb3_port1);
        link_port_peer(&usb3_port1, &usb2_port1);
    }

    UsbDeviceFixture {
        bus_port: "2-1",
        vendor: 0x0BDA,
        product: 0x5411,
        product_name: "4-Port USB 2.0 Hub",
        manufacturer: "Generic",
        serial: "",
        speed_mbps: 480,
        max_power_ma: 0,
        version: " 2.10",
        device_class: 0x09,
        bus_num: 2,
        dev_num: 2,
        removable: "removable",
        interfaces: HUB_IFACE,
    }
    .write(r);
    link_device_port(r, "2-1", &usb2_port1);
    write_maxchild(r, "2-1", 4);
    let hub_port1 = write_hub_port(r, "2-1", "2-1:1.0", "2-1-port1", "configured", "");
    for n in 2..=4 {
        write_hub_port(
            r,
            "2-1",
            "2-1:1.0",
            &format!("2-1-port{n}"),
            "not attached",
            "",
        );
    }

    UsbDeviceFixture {
        bus_port: "2-1.1",
        vendor: 0x0B95,
        product: 0x1790,
        product_name: "AX88179A",
        manufacturer: "ASIX",
        serial: "",
        speed_mbps: 480,
        max_power_ma: 248,
        version: " 3.20",
        device_class: 0xFF,
        bus_num: 2,
        dev_num: 3,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0xFF,
            sub_class: 0xFF,
            protocol: 0,
            driver: "ax88179_178a",
        }],
    }
    .write(r);
    write_bos(r, "2-1.1", adapter_bos);
    link_device_port(r, "2-1.1", &hub_port1);
}

/// Helper: write a Type-C port directory (without partner/cable).
pub fn write_typec_port(root: &Path, port_name: &str, fields: &[(&str, &str)]) -> PathBuf {
    let dir = root.join("class/typec").join(port_name);
    fs::create_dir_all(&dir).unwrap();
    for (k, v) in fields {
        write_attr(&dir, k, v);
    }
    dir
}

/// Write a Type-C port's `usb_capability` (the USB modes it supports, the
/// active one in brackets, e.g. `"usb2 [usb3] usb4"`).
#[allow(dead_code)]
pub fn write_usb_capability(root: &Path, port_name: &str, value: &str) {
    write_attr(
        &root.join("class/typec").join(port_name),
        "usb_capability",
        value,
    );
}

/// Helper: write a Type-C port directory rooted under a fake UCSI platform
/// path so `Sysfs::canonicalize` resolves to a path containing the
/// `USBC000:00`-style controller id — needed for live-voltage / active-PDO
/// inference tests, which match the port to a `ucsi-source-psy-*` entry.
///
/// Layout produced:
/// - real dir: `<root>/devices/platform/<controller>/typec/<port_name>/`
/// - symlink:  `<root>/class/typec/<port_name>` → real dir
pub fn write_typec_port_under_ucsi(
    root: &Path,
    controller: &str,
    port_name: &str,
    fields: &[(&str, &str)],
) -> PathBuf {
    let real_dir = root
        .join("devices/platform")
        .join(controller)
        .join("typec")
        .join(port_name);
    fs::create_dir_all(&real_dir).unwrap();
    for (k, v) in fields {
        write_attr(&real_dir, k, v);
    }
    let class_dir = root.join("class/typec");
    fs::create_dir_all(&class_dir).unwrap();
    let symlink_path = class_dir.join(port_name);
    if symlink_path.exists() || symlink_path.symlink_metadata().is_ok() {
        // Best-effort idempotence — tests may call this twice.
        let _ = fs::remove_dir_all(&symlink_path);
        let _ = fs::remove_file(&symlink_path);
    }
    std::os::unix::fs::symlink(&real_dir, &symlink_path).unwrap();
    real_dir
}

/// Helper: write a UCSI source-side power-supply directory at
/// `<root>/class/power_supply/ucsi-source-psy-<controller><port_index>/`.
/// `port_index` is the connector number, which starts at 1 within its
/// controller.
pub fn write_ucsi_source_psy(
    root: &Path,
    controller: &str,
    port_index: u32,
    fields: &[(&str, &str)],
) -> PathBuf {
    let dir = root
        .join("class/power_supply")
        .join(format!("ucsi-source-psy-{controller}{port_index}"));
    fs::create_dir_all(&dir).unwrap();
    for (k, v) in fields {
        write_attr(&dir, k, v);
    }
    dir
}

/// Helper: write a power-supply directory at
/// `<root>/class/power_supply/<name>/` with one file per field (a system
/// battery such as `BAT0`, an AC adapter such as `ACAD`, or a HID battery
/// with `scope` `Device`). Plain directories are enough: the reader
/// follows symlinks either way.
pub fn write_power_supply(root: &Path, name: &str, fields: &[(&str, &str)]) -> PathBuf {
    let dir = root.join("class/power_supply").join(name);
    fs::create_dir_all(&dir).unwrap();
    for (k, v) in fields {
        write_attr(&dir, k, v);
    }
    dir
}

/// Helper: write a Thunderbolt / USB4 router under
/// `<root>/bus/thunderbolt/devices/<route>/` with at minimum a `generation`
/// attribute. Tests can pass extra attrs (vendor_name, device_name, …).
pub fn write_thunderbolt_router(
    root: &Path,
    route: &str,
    generation: u8,
    fields: &[(&str, &str)],
) -> PathBuf {
    let dir = root.join("bus/thunderbolt/devices").join(route);
    fs::create_dir_all(&dir).unwrap();
    write_attr(&dir, "generation", &generation.to_string());
    for (k, v) in fields {
        write_attr(&dir, k, v);
    }
    dir
}

/// Helper: write `usb4_port<adapter>/` under the host router `host_route`
/// (`<root>/bus/thunderbolt/devices/<host>/usb4_port<adapter>/`) and, when
/// `typec_port` is given, its `connector` symlink to
/// `../../../../../class/typec/<port>` the way the kernel links it. Only the
/// target's basename is read.
pub fn write_usb4_port(root: &Path, host_route: &str, adapter: u32, typec_port: Option<&str>) {
    let dir = root
        .join("bus/thunderbolt/devices")
        .join(host_route)
        .join(format!("usb4_port{adapter}"));
    fs::create_dir_all(&dir).unwrap();
    if let Some(port) = typec_port {
        std::os::unix::fs::symlink(
            format!("../../../../../class/typec/{port}"),
            dir.join("connector"),
        )
        .unwrap();
    }
}

/// Helper: write an XDomain (host-to-host) peer under
/// `<root>/bus/thunderbolt/devices/<route>/`: `maxhopid` plus `fields`, and
/// no `generation` (the kernel publishes none for a peer).
pub fn write_xdomain_peer(root: &Path, route: &str, fields: &[(&str, &str)]) -> PathBuf {
    let dir = root.join("bus/thunderbolt/devices").join(route);
    fs::create_dir_all(&dir).unwrap();
    write_attr(&dir, "maxhopid", "15");
    for (k, v) in fields {
        write_attr(&dir, k, v);
    }
    dir
}

/// Helper: write a Type-C cable directory `<port>-cable` with VDOs.
pub fn write_typec_cable(
    root: &Path,
    port_name: &str,
    cable_type: &str,
    plug_type: &str,
    vdos: &[(&str, u32)],
) {
    let dir = root.join("class/typec").join(format!("{port_name}-cable"));
    fs::create_dir_all(&dir).unwrap();
    write_attr(&dir, "type", cable_type);
    write_attr(&dir, "plug_type", plug_type);
    let id = dir.join("identity");
    fs::create_dir_all(&id).unwrap();
    for (name, raw) in vdos {
        write_attr(&id, name, &format!("0x{raw:08x}"));
    }
}

/// Helper: write the cable's `usb_power_delivery_revision` attribute
/// (`<port>-cable/usb_power_delivery_revision`). Kernel ABI: `"X.Y"`, or
/// `"0.0"` when the cable does not support USB Power Delivery. UCSI
/// controllers older than 2.1 leave it out, so "no call" models those.
pub fn write_cable_pd_revision(root: &Path, port_name: &str, rev: &str) {
    let dir = root.join("class/typec").join(format!("{port_name}-cable"));
    write_attr(&dir, "usb_power_delivery_revision", rev);
}

/// Helper: write one partner alternate mode the way the kernel lays it out:
/// a child device of the partner, `<port>-partner/<port>-partner.<index>/`,
/// holding `svid` (4-digit lowercase hex), `mode` (decimal) and `active`
/// (`yes`/`no`). See Documentation/driver-api/usb/typec.rst.
///
/// This is deliberately the kernel location, not the port-sibling location
/// usbeehive 0.12.1 scans, so 0.12.1 shows no transport flags for these
/// fixtures (the bug FIX-08 fixes).
pub fn write_partner_altmode(
    root: &Path,
    port_name: &str,
    index: u32,
    svid: u16,
    mode: u32,
    active: bool,
) {
    let dir = root
        .join("class/typec")
        .join(format!("{port_name}-partner"))
        .join(format!("{port_name}-partner.{index}"));
    write_attr(&dir, "svid", &format!("{svid:04x}"));
    write_attr(&dir, "mode", &mode.to_string());
    write_attr(&dir, "active", if active { "yes" } else { "no" });
}

/// Helper: write the `displayport/` attribute group of a partner DisplayPort
/// altmode the way the kernel lays it out:
/// `<port>-partner/<port>-partner.<index>/displayport/` holding
/// `pin_assignment` and `configuration` (the active choice bracketed, e.g.
/// `C [D]`, `USB [source] sink`) and, when given, `hpd` (`1`/`0`). See the
/// kernel's Documentation/ABI/testing/sysfs-driver-typec-displayport.
/// Pair it with [`write_partner_altmode`] for SVID `0xFF01` at the same index.
pub fn write_partner_dp(
    root: &Path,
    port_name: &str,
    index: u32,
    pin_assignment: &str,
    configuration: &str,
    hpd: Option<&str>,
) {
    let dir = root
        .join("class/typec")
        .join(format!("{port_name}-partner"))
        .join(format!("{port_name}-partner.{index}"))
        .join("displayport");
    write_attr(&dir, "pin_assignment", pin_assignment);
    write_attr(&dir, "configuration", configuration);
    if let Some(hpd) = hpd {
        write_attr(&dir, "hpd", hpd);
    }
}

/// Helper: write one cable plug alternate mode,
/// `class/typec/<port>-plug0/<port>-plug0.<index>/` with `svid` (4-digit
/// lowercase hex), `vdo` (`0x%08x`), `mode` 1 and `active` `no` (the plug
/// advertises the mode; the port enters it).
pub fn write_plug_altmode(root: &Path, port_name: &str, index: u32, svid: u16, vdo: u32) {
    let dir = root
        .join("class/typec")
        .join(format!("{port_name}-plug0"))
        .join(format!("{port_name}-plug0.{index}"));
    write_attr(&dir, "svid", &format!("{svid:04x}"));
    write_attr(&dir, "vdo", &format!("0x{vdo:08x}"));
    write_attr(&dir, "mode", "1");
    write_attr(&dir, "active", "no");
}

/// Helper: write a Type-C partner directory with optional VDOs.
pub fn write_typec_partner(root: &Path, port_name: &str, partner_type: &str, vdos: &[(&str, u32)]) {
    let dir = root
        .join("class/typec")
        .join(format!("{port_name}-partner"));
    fs::create_dir_all(&dir).unwrap();
    write_attr(&dir, "type", partner_type);
    if !vdos.is_empty() {
        let id = dir.join("identity");
        fs::create_dir_all(&id).unwrap();
        for (name, raw) in vdos {
            write_attr(&id, name, &format!("0x{raw:08x}"));
        }
    }
}

/// Helper: link a partner directory to its PD node the way real kernels
/// do — a `usb_power_delivery` symlink inside `<port>-partner/` pointing
/// at the `pdN` entry. Only the target's basename is read by the
/// enumerator, so a relative target suffices.
pub fn link_partner_pd(root: &Path, port_name: &str, pd_name: &str) {
    let partner_dir = root
        .join("class/typec")
        .join(format!("{port_name}-partner"));
    fs::create_dir_all(&partner_dir).unwrap();
    std::os::unix::fs::symlink(
        format!("../../usb_power_delivery/{pd_name}"),
        partner_dir.join("usb_power_delivery"),
    )
    .unwrap();
}

/// Helper: create the USB-device child node in a partner directory the way
/// the kernel exposes it — a plain subdirectory named after the USB
/// bus-port position (e.g. `"2-2"`) directly under `<port>-partner/`.
/// This is the canonical port↔USB-device linkage that the reader scans for;
/// the kernel links both halves of a USB 3 dock, so call it once per half.
pub fn link_partner_usb(root: &Path, port_name: &str, bus_port: &str) {
    let partner_dir = root
        .join("class/typec")
        .join(format!("{port_name}-partner"));
    fs::create_dir_all(partner_dir.join(bus_port)).unwrap();
}

/// Helper: write a USB-PD port with `source-capabilities` PDOs.
pub struct PdoFixture {
    pub voltage_mv: u32,
    pub current_ma: u32,
    pub power_mw: u32,
    pub kind: &'static str, // "fixed_supply", "battery", "variable_supply", "programmable_supply (pps)"
    pub min_voltage_mv: u32,
    pub max_voltage_mv: u32,
}

/// A fixed-supply PDO whose power is voltage times current.
pub fn fixed_pdo(voltage_mv: u32, current_ma: u32) -> PdoFixture {
    PdoFixture {
        voltage_mv,
        current_ma,
        power_mw: voltage_mv * current_ma / 1000,
        kind: "fixed_supply",
        min_voltage_mv: 0,
        max_voltage_mv: 0,
    }
}

pub fn write_pd_port(root: &Path, port_name: &str, parent_port: i32, source_pdos: &[PdoFixture]) {
    let dir = root.join("class/usb_power_delivery").join(port_name);
    let caps = dir.join("source-capabilities");
    fs::create_dir_all(&caps).unwrap();
    if parent_port >= 0 {
        write_attr(&dir, "parent_port_number", &parent_port.to_string());
    }
    // Mirror the kernel's typec pd class output: values carry unit
    // suffixes (`5000mV`, `3000mA`, `45000mW`) and a runtime-PM `power`
    // directory sits next to the PDO entries.
    fs::create_dir_all(caps.join("power")).unwrap();
    for (i, p) in source_pdos.iter().enumerate() {
        let entry = caps.join(format!("{}:fixed_supply", i + 1));
        fs::create_dir_all(&entry).unwrap();
        write_attr(&entry, "type", p.kind);
        if p.voltage_mv > 0 {
            write_attr(&entry, "voltage", &format!("{}mV", p.voltage_mv));
        }
        if p.min_voltage_mv > 0 {
            write_attr(
                &entry,
                "minimum_voltage",
                &format!("{}mV", p.min_voltage_mv),
            );
        }
        if p.max_voltage_mv > 0 {
            write_attr(
                &entry,
                "maximum_voltage",
                &format!("{}mV", p.max_voltage_mv),
            );
        }
        if p.current_ma > 0 {
            write_attr(&entry, "maximum_current", &format!("{}mA", p.current_ma));
        }
        if p.power_mw > 0 {
            write_attr(&entry, "maximum_power", &format!("{}mW", p.power_mw));
        }
    }
}

/// One `class/net/<ifname>` interface. A `None` value leaves its file out,
/// which models a read the kernel refuses (an administratively down
/// interface answers `EINVAL` for `speed`, `duplex` and `carrier`).
pub struct NetdevFixture<'a> {
    pub ifname: &'a str,
    /// `type` (`1` Ethernet, `772` loopback, `65534` none).
    pub net_type: u32,
    pub speed: Option<&'a str>,
    pub duplex: Option<&'a str>,
    pub carrier: Option<&'a str>,
    pub operstate: Option<&'a str>,
    /// `statistics/rx_errors`; `statistics/` exists when either counter is
    /// given.
    pub rx_errors: Option<&'a str>,
    pub tx_errors: Option<&'a str>,
}

impl<'a> NetdevFixture<'a> {
    /// A USB Ethernet interface with link up at `speed` Mbps, full duplex,
    /// and no errors.
    pub fn up(ifname: &'a str, speed: &'a str) -> Self {
        NetdevFixture {
            ifname,
            net_type: 1,
            speed: Some(speed),
            duplex: Some("full"),
            carrier: Some("1"),
            operstate: Some("up"),
            rx_errors: Some("0"),
            tx_errors: Some("0"),
        }
    }
}

/// Write `class/net/<ifname>/` as a real directory with the fixture's
/// attribute files; returns it. No `device` link.
fn write_netdev_dir(root: &Path, f: &NetdevFixture<'_>) -> PathBuf {
    let dir = root.join("class/net").join(f.ifname);
    fs::create_dir_all(&dir).unwrap();
    write_attr(&dir, "type", &f.net_type.to_string());
    let attrs = [
        ("speed", f.speed),
        ("duplex", f.duplex),
        ("carrier", f.carrier),
        ("operstate", f.operstate),
    ];
    for (name, value) in attrs {
        if let Some(v) = value {
            write_attr(&dir, name, v);
        }
    }
    let stats = dir.join("statistics");
    for (name, value) in [("rx_errors", f.rx_errors), ("tx_errors", f.tx_errors)] {
        if let Some(v) = value {
            write_attr(&stats, name, v);
        }
    }
    dir
}

/// Write a USB Ethernet netdev (an `r8152` or `ax88179_178a` adapter):
/// `class/net/<ifname>/` with an absolute `device` link to the USB
/// interface directory `bus/usb/devices/<bus_port>/<iface>`, inside that
/// interface directory a `subsystem` link to `bus/usb`, and the bus's flat
/// listing `bus/usb/devices/<iface>` as a relative link to it, as on
/// `/sys` (both created when missing). The reader reads link text only, so
/// a dangling target is fine.
pub fn write_usb_netdev(
    root: &Path,
    f: &NetdevFixture<'_>,
    bus_port: &str,
    iface: &str,
) -> PathBuf {
    let dir = write_netdev_dir(root, f);
    let if_dir = root.join("bus/usb/devices").join(bus_port).join(iface);
    fs::create_dir_all(&if_dir).unwrap();
    let subsystem = if_dir.join("subsystem");
    if subsystem.symlink_metadata().is_err() {
        std::os::unix::fs::symlink(root.join("bus/usb"), subsystem).unwrap();
    }
    let listed = root.join("bus/usb/devices").join(iface);
    if listed.symlink_metadata().is_err() {
        std::os::unix::fs::symlink(Path::new(bus_port).join(iface), listed).unwrap();
    }
    std::os::unix::fs::symlink(&if_dir, dir.join("device")).unwrap();
    dir
}

/// Write a USB Wi-Fi dongle's netdev (a `wlx…` rtw88 or mt76 dongle): the
/// USB variant plus the `wireless/` directory every cfg80211 netdev has.
pub fn write_wireless_usb_netdev(
    root: &Path,
    f: &NetdevFixture<'_>,
    bus_port: &str,
    iface: &str,
) -> PathBuf {
    let dir = write_usb_netdev(root, f, bus_port, iface);
    fs::create_dir_all(dir.join("wireless")).unwrap();
    dir
}

/// Write a PCIe NIC's netdev (`enp38s0` on igb): the `device` link points
/// at `devices/pci0000:00/<pci_addr>`, whose `subsystem` links to
/// `bus/pci`.
pub fn write_pci_netdev(root: &Path, f: &NetdevFixture<'_>, pci_addr: &str) -> PathBuf {
    let dir = write_netdev_dir(root, f);
    let pci_dir = root.join("devices/pci0000:00").join(pci_addr);
    fs::create_dir_all(&pci_dir).unwrap();
    let subsystem = pci_dir.join("subsystem");
    if subsystem.symlink_metadata().is_err() {
        std::os::unix::fs::symlink(root.join("bus/pci"), subsystem).unwrap();
    }
    std::os::unix::fs::symlink(&pci_dir, dir.join("device")).unwrap();
    dir
}

/// Write a virtual netdev (`docker0`, a bridge or a `veth` pair end): the
/// attributes only, no `device` link.
pub fn write_virtual_netdev(root: &Path, f: &NetdevFixture<'_>) -> PathBuf {
    write_netdev_dir(root, f)
}

/// Helper: write one extra attribute (e.g. `pps_power_limited`) into the
/// `pdo_index`-th source PDO (1-based) of a port written by
/// [`write_pd_port`].
pub fn write_source_pdo_attr(root: &Path, pd_name: &str, pdo_index: u32, name: &str, value: &str) {
    let entry = root
        .join("class/usb_power_delivery")
        .join(pd_name)
        .join("source-capabilities")
        .join(format!("{pdo_index}:fixed_supply"));
    write_attr(&entry, name, value);
}

/// The user's Lenovo laptop (UCSI, kernel 7.0) on its 65 W USB-C charger,
/// without the system battery: `port1` under UCSI controller `USBC000:00`
/// sinking from a PD partner that publishes no identity and PD revision
/// 0.0, linked to `pd2`. The charger offers fixed 5/9/12/15 V at 3 A, fixed
/// 20 V at 3.25 A and a 3.3-21 V × 3.25 A PPS APDO with `pps_power_limited`
/// set and no `maximum_power`. Its UCSI supply reads 5 V × 3 A (the
/// untrustworthy reading); `AC` is online.
///
/// Values reproduced from a real capture, not copied from it.
pub fn lenovo_ucsi_65w_pps_charger(root: &Path) {
    let controller = "USBC000:00";
    write_typec_port_under_ucsi(
        root,
        controller,
        "port1",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("power_operation_mode", "usb_power_delivery"),
            ("usb_power_delivery_revision", "2.0"),
            ("usb_typec_revision", "1.0"),
            ("vconn_source", "no"),
            ("usb_capability", "usb2 [usb3]"),
        ],
    );
    let partner = root.join("class/typec/port1-partner");
    write_attr(&partner, "supports_usb_power_delivery", "yes");
    write_attr(&partner, "usb_power_delivery_revision", "0.0");
    write_attr(&partner, "accessory_mode", "none");
    write_attr(&partner, "number_of_alternate_modes", "0");
    link_partner_pd(root, "port1", "pd2");

    let fixed = |voltage_mv, current_ma| PdoFixture {
        voltage_mv,
        current_ma,
        power_mw: 0,
        kind: "fixed_supply",
        min_voltage_mv: 0,
        max_voltage_mv: 0,
    };
    write_pd_port(
        root,
        "pd2",
        -1,
        &[
            fixed(5_000, 3_000),
            fixed(9_000, 3_000),
            fixed(12_000, 3_000),
            fixed(15_000, 3_000),
            fixed(20_000, 3_250),
            PdoFixture {
                voltage_mv: 0,
                current_ma: 3_250,
                power_mw: 0,
                kind: "programmable_supply",
                min_voltage_mv: 3_300,
                max_voltage_mv: 21_000,
            },
        ],
    );
    write_source_pdo_attr(root, "pd2", 6, "pps_power_limited", "1");

    write_ucsi_source_psy(
        root,
        controller,
        2,
        &[
            ("type", "USB"),
            ("online", "1"),
            ("voltage_now", "5000000"),
            ("current_now", "3000000"),
            ("voltage_max", "20000000"),
            ("current_max", "3250000"),
        ],
    );
    write_power_supply(root, "AC", &[("type", "Mains"), ("online", "1")]);
}

/// [`lenovo_ucsi_65w_pps_charger`] plus `BAT0` charging at 29.076 W
/// (`power_now` 29076000 µW): more power than the 15 W contract the UCSI
/// 5 V reading would imply.
pub fn lenovo_ucsi_65w_pps(root: &Path) {
    lenovo_ucsi_65w_pps_charger(root);
    write_power_supply(
        root,
        "BAT0",
        &[
            ("type", "Battery"),
            ("status", "Charging"),
            ("power_now", "29076000"),
        ],
    );
}

/// [`lenovo_ucsi_65w_pps_charger`] plus `BAT0` held at its charge limit:
/// `Not charging` at 81 % with thresholds 75-80 %, `power_now` 0, charge
/// behaviour `auto` (no user hold). Nothing contradicts the UCSI 5 V × 3 A
/// reading, which is still the stale vSafe5V contract.
///
/// Values reproduced from a real capture, not copied from it.
pub fn lenovo_ucsi_65w_pps_not_charging(root: &Path) {
    lenovo_ucsi_65w_pps_charger(root);
    write_power_supply(
        root,
        "BAT0",
        &[
            ("type", "Battery"),
            ("status", "Not charging"),
            ("capacity", "81"),
            ("power_now", "0"),
            ("charge_control_start_threshold", "75"),
            ("charge_control_end_threshold", "80"),
            ("charge_behaviour", "[auto] inhibit-charge force-discharge"),
        ],
    );
}

/// The user's Lenovo (UCSI, kernel 7.0) on a weak 5 V charger without USB
/// PD: `port1` under UCSI controller `USBC000:00` in `power_operation_mode`
/// `default`, a partner that does not support PD (no PD link), and the
/// UCSI supply online at 5 V with the 100 mA placeholder current. The ACPI
/// `AC` adapter reads offline, and `BAT0` discharges at 7.539 W at 81 %,
/// above its 75-80 % thresholds, charge behaviour `auto`.
///
/// Values reproduced from a real capture, not copied from it.
pub fn lenovo_ucsi_5v_default_power_discharging(root: &Path) {
    let controller = "USBC000:00";
    write_typec_port_under_ucsi(
        root,
        controller,
        "port1",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("power_operation_mode", "default"),
            ("usb_power_delivery_revision", "2.0"),
            ("usb_typec_revision", "1.0"),
            ("vconn_source", "no"),
            ("usb_capability", "usb2 [usb3]"),
        ],
    );
    let partner = root.join("class/typec/port1-partner");
    write_attr(&partner, "supports_usb_power_delivery", "no");
    write_attr(&partner, "usb_power_delivery_revision", "0.0");
    write_attr(&partner, "accessory_mode", "none");

    write_ucsi_source_psy(
        root,
        controller,
        2,
        &[
            ("type", "USB"),
            ("online", "1"),
            ("voltage_now", "5000000"),
            ("voltage_min", "5000000"),
            ("voltage_max", "5000000"),
            ("current_now", "100000"),
            ("current_max", "100000"),
        ],
    );
    write_power_supply(root, "AC", &[("type", "Mains"), ("online", "0")]);
    write_power_supply(
        root,
        "BAT0",
        &[
            ("type", "Battery"),
            ("status", "Discharging"),
            ("capacity", "81"),
            ("power_now", "7539000"),
            ("charge_control_start_threshold", "75"),
            ("charge_control_end_threshold", "80"),
            ("charge_behaviour", "[auto] inhibit-charge force-discharge"),
        ],
    );
}

/// Helper: write a DRM connector `<root>/class/drm/<name>/` with `status`,
/// `enabled` (`disabled`, as on a monitor no CRTC drives), an optional
/// `connector_id` and the EDID bytes (an empty `edid` file when `None`, as
/// the kernel exposes a connector without one).
pub fn write_drm_connector(
    root: &Path,
    name: &str,
    status: &str,
    edid: Option<&[u8]>,
    connector_id: Option<u32>,
) {
    let dir = root.join("class/drm").join(name);
    write_attr(&dir, "status", &format!("{status}\n"));
    write_attr(&dir, "enabled", "disabled\n");
    if let Some(id) = connector_id {
        write_attr(&dir, "connector_id", &format!("{id}\n"));
    }
    fs::write(dir.join("edid"), edid.unwrap_or_default()).unwrap();
}

/// The Samsung LS34A650U EDID fixture (serial bytes zeroed, D-06).
pub fn samsung_edid() -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/edid/samsung-ls34a650u.bin"),
    )
    .unwrap()
}

/// The Apple Studio Display EDID, 512 bytes: upstream WhatCable test vector
/// `displayIDTiledTopologyStudioDisplay` (MIT, see `THIRD_PARTY_NOTICES.md`),
/// a copy of `src/edid/test_vectors.rs` `STUDIO_DISPLAY`, which integration
/// tests cannot reach. Base DTD 3840x2160, a CTA DTD of one 2560x2880 tile, a
/// DisplayID 2x1 tiled topology and a DisplayID Type I 5120x2880 at 60 Hz
/// record flagged preferred. Its base-block checksum is wrong upstream; the
/// parser records that and decodes anyway.
pub fn studio_display_edid() -> Vec<u8> {
    let hex = concat!(
        "00ffffffffffff0006103aae0000000007200104c53c2178000f91ae5243b0260f505400000001010101010101010101",
        "010101010101b7ce0050f0705a800820c800534f2100001ad05c0050a0a03c500820e808534f2100001abc3480507038",
        "2d400820f804534f2100001a000000fc0053747564696f446973706c617903be02030f80e3050000e606010173730070",
        "bc0078a04078b00820a80800000000001a00000000000000000000000000000000000000000000000000000000000000",
        "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "000000000000000000000000000000127012790000290010e9ba8e0815a9426481fad04a261bc2e201000c4017140d00",
        "14400b10784ebb7f81070010fa0401000012001682100000ff093f0b00000000004150503bae4aacebeb7e00053a0292",
        "81007e00100010fa0501010060c0d2ff5500100010000000000000000000000000000000000000000000000000002190",
        "70127900000300149f6d0184ff134f0007801f003f0b7700690007000000000000000000000000000000000000000000",
        "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000009590",
    );
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

/// Helper: the kernel's `typec_connector` link from a DRM connector to the
/// Type-C port carrying it, `class/drm/<connector>/typec_connector ->
/// ../../typec/<port>` (only the basename is read).
pub fn link_drm_typec(root: &Path, connector: &str, port: &str) {
    let dir = root.join("class/drm").join(connector);
    fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(format!("../../typec/{port}"), dir.join("typec_connector")).unwrap();
}
