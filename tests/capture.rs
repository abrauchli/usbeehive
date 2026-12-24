//! `--capture-sysfs` end to end: capture a fixture tree with the real
//! binary, replay the capture with `--sysfs-root`, and compare.

#![cfg(feature = "cli")]

mod fixture_builder;
use fixture_builder::*;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const REFERENCE: &str = "usbeehive-reference.json";
const USB_SERIAL: &str = "SN-SECRET-42";

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_usbeehive"))
        .env_clear()
        .args(args)
        .output()
        .expect("spawn usbeehive")
}

fn path_str(p: &Path) -> &str {
    p.to_str().expect("utf-8 temp path")
}

fn json_of(root: &Path) -> Vec<u8> {
    let out = run(&["--sysfs-root", path_str(root), "--json"]);
    assert!(out.status.success(), "{out:?}");
    out.stdout
}

fn capture(src: &Path, dest: &Path) -> Output {
    run(&[
        "--sysfs-root",
        path_str(src),
        "--capture-sysfs",
        path_str(dest),
    ])
}

/// One fixture exercising every whitelist kind: root hubs with port
/// objects and `peer` links, a hub with a port object, a device with a
/// serial and a driver-bound interface, a UCSI Type-C port with partner
/// (identity, altmode with its `displayport/` group, USB and PD links) and
/// cable, a PD node, a UCSI
/// power supply with a serial, and a Thunderbolt router with a unique_id.
fn build_fixture(root: &Path, usb_serial: &str) {
    let hub_if = [InterfaceFixture {
        number: 0,
        class: 0x09,
        sub_class: 0,
        protocol: 0,
        driver: "hub",
    }];
    for (bus, name) in [(1u32, "usb1"), (2, "usb2")] {
        UsbDeviceFixture {
            bus_port: name,
            vendor: 0x1d6b,
            product: 0x0002 + bus as u16 - 1,
            product_name: "xHCI Host Controller",
            manufacturer: "Linux xhci-hcd",
            serial: "0000:00:14.0",
            speed_mbps: if bus == 1 { 480 } else { 10000 },
            max_power_ma: 0,
            version: if bus == 1 { "2.00" } else { "3.20" },
            device_class: 0x09,
            bus_num: bus,
            dev_num: 1,
            interfaces: &hub_if,
            removable: "unknown",
        }
        .write(root);
        write_maxchild(root, name, 2);
    }
    let p1 = write_hub_port(
        root,
        "usb1",
        "usb1:1.0",
        "usb1-port2",
        "not attached",
        "hotplug",
    );
    let p2 = write_hub_port(
        root,
        "usb2",
        "usb2:1.0",
        "usb2-port2",
        "configured",
        "hotplug",
    );
    link_port_peer(&p2, &p1);
    link_port_peer(&p1, &p2);

    UsbDeviceFixture {
        bus_port: "2-2",
        vendor: 0x05e3,
        product: 0x0626,
        product_name: "USB3.1 Hub",
        manufacturer: "GenesysLogic",
        serial: "",
        speed_mbps: 10000,
        max_power_ma: 0,
        version: "3.20",
        device_class: 0x09,
        bus_num: 2,
        dev_num: 2,
        interfaces: &hub_if,
        removable: "removable",
    }
    .write(root);
    write_maxchild(root, "2-2", 4);
    link_device_port(root, "2-2", &p2);
    let hp = write_hub_port(root, "2-2", "2-2:1.0", "2-2-port1", "configured", "");

    UsbDeviceFixture {
        bus_port: "2-2.1",
        vendor: 0x0781,
        product: 0x5583,
        product_name: "Ultra Fit",
        manufacturer: "SanDisk",
        serial: usb_serial,
        speed_mbps: 5000,
        max_power_ma: 896,
        version: "3.20",
        device_class: 0x00,
        bus_num: 2,
        dev_num: 3,
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x08,
            sub_class: 0x06,
            protocol: 0x50,
            driver: "usb-storage",
        }],
        removable: "removable",
    }
    .write(root);
    write_bm_attributes(root, "2-2.1", 0x80);
    link_device_port(root, "2-2.1", &hp);

    let controller = "USBC000:00";
    write_typec_port_under_ucsi(
        root,
        controller,
        "port0",
        &[
            ("data_role", "[host] device"),
            ("power_role", "[source] sink"),
            ("port_type", "dual"),
            ("orientation", "normal"),
            ("usb_power_delivery_revision", "3.0"),
        ],
    );
    write_typec_partner(
        root,
        "port0",
        "hub",
        &[
            ("id_header", 0x6c00_05e3),
            ("cert_stat", 0x0000_0000),
            ("product", 0x0626_0001),
        ],
    );
    write_attr(
        &root.join("class/typec/port0-partner/port0-partner.0"),
        "svid",
        "ff01",
    );
    write_attr(
        &root.join("class/typec/port0-partner/port0-partner.0"),
        "mode",
        "1",
    );
    write_attr(
        &root.join("class/typec/port0-partner/port0-partner.0"),
        "active",
        "yes",
    );
    write_partner_dp(root, "port0", 0, "C [D]", "USB [source] sink", Some("1"));
    link_partner_usb(root, "port0", "2-2");
    link_partner_pd(root, "port0", "pd0");
    write_typec_cable(
        root,
        "port0",
        "passive",
        "type-c",
        &[
            ("id_header", 0x1800_20c2),
            ("product", 0x0001_0000),
            ("product_type_vdo1", 0x0008_2052),
        ],
    );
    write_pd_port(
        root,
        "pd0",
        0,
        &[
            PdoFixture {
                voltage_mv: 5_000,
                current_ma: 3_000,
                power_mw: 15_000,
                kind: "fixed_supply",
                min_voltage_mv: 0,
                max_voltage_mv: 0,
            },
            PdoFixture {
                voltage_mv: 20_000,
                current_ma: 3_250,
                power_mw: 65_000,
                kind: "fixed_supply",
                min_voltage_mv: 0,
                max_voltage_mv: 0,
            },
        ],
    );
    let psy = write_ucsi_source_psy(
        root,
        controller,
        1,
        &[
            ("online", "1"),
            ("voltage_now", "20000000"),
            ("current_now", "3000000"),
            ("voltage_max", "20000000"),
        ],
    );
    write_attr(&psy, "serial_number", "PSY-SERIAL-7");
    write_attr(
        &psy,
        "uevent",
        "POWER_SUPPLY_NAME=ucsi-source-psy-USBC000:001\n\
         POWER_SUPPLY_SERIAL_NUMBER=PSY-SERIAL-7\n\
         POWER_SUPPLY_ONLINE=1\n",
    );
    write_thunderbolt_router(
        root,
        "0-0",
        4,
        &[
            ("vendor_name", "Intel"),
            ("unique_id", "d6010000-0080-7708-2363-c11c3016b01e"),
        ],
    );
}

/// Blank `usb.serial` and drop `["serial", ...]` property pairs, the only
/// JSON the capture changes on purpose.
fn redact_serials(v: &mut Value) {
    match v {
        Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                if k == "serial" {
                    *val = Value::String(String::new());
                } else {
                    redact_serials(val);
                }
            }
        }
        Value::Array(items) => {
            items.retain(|item| {
                !matches!(item.as_array().and_then(|a| a.first()), Some(Value::String(s)) if s == "serial")
            });
            items.iter_mut().for_each(redact_serials);
        }
        _ => {}
    }
}

/// Every entry under `dir` (no symlink is followed), with its content or
/// link text, sorted.
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let ft = e.file_type().unwrap();
            let rel = e.path().strip_prefix(dir).unwrap().to_path_buf();
            if ft.is_symlink() {
                let t = fs::read_link(e.path()).unwrap();
                out.push((rel, t.into_os_string().into_encoded_bytes()));
            } else if ft.is_dir() {
                out.push((rel, b"<dir>".to_vec()));
                stack.push(e.path());
            } else {
                out.push((rel, fs::read(e.path()).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn round_trip_without_usb_serial_is_byte_identical() {
    let src = TempRoot::new("capture-src");
    let out = TempRoot::new("capture-out");
    build_fixture(src.path(), "");
    let dest = out.path().join("c");

    let cap = capture(src.path(), &dest);
    assert!(cap.status.success(), "{cap:?}");
    let stderr = String::from_utf8_lossy(&cap.stderr);
    assert!(
        stderr.contains("Replay: usbeehive --sysfs-root"),
        "{stderr}"
    );
    assert!(cap.stdout.is_empty());

    let live = json_of(src.path());
    let replay = json_of(&dest);
    assert_eq!(
        String::from_utf8_lossy(&replay),
        String::from_utf8_lossy(&live)
    );
    // Not vacuous: hubs, the storage device and the Type-C port all render.
    let parsed: Value = serde_json::from_slice(&live).unwrap();
    let cats: Vec<&str> = parsed
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["category"].as_str())
        .collect();
    for want in ["typec", "hub", "usb"] {
        assert!(cats.contains(&want), "{want} missing from {cats:?}");
    }
    // Keys that only render when links and canonical paths replay: the
    // UCSI power supply (canonical USBC000:00 path), the `port` and `peer`
    // links, hub port objects and the PD node.
    let live_text = String::from_utf8_lossy(&live);
    for want in [
        "Ultra Fit",
        "voltageNowUV",
        "port.peer_state",
        "hub.ports_used",
        "usb2-port2",
        "2-2-port1",
        "65000",
    ] {
        assert!(live_text.contains(want), "{want} missing from {live_text}");
    }

    // The stored reference is the replay's output, byte for byte.
    assert_eq!(fs::read(dest.join(REFERENCE)).unwrap(), replay);
}

/// The `transport.dp_lanes` values of every device in a `--json` output.
fn dp_lanes_of(json: &[u8]) -> Vec<String> {
    let parsed: Value = serde_json::from_slice(json).unwrap();
    parsed
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|d| d["properties"].as_array().cloned().unwrap_or_default())
        .filter(|kv| kv[0] == "transport.dp_lanes")
        .map(|kv| kv[1].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn capture_copies_displayport_attributes() {
    let src = TempRoot::new("capture-dp-src");
    let out = TempRoot::new("capture-dp-out");
    build_fixture(src.path(), "");
    let dest = out.path().join("c");
    let cap = capture(src.path(), &dest);
    assert!(cap.status.success(), "{cap:?}");

    let dp_files = |dir: &Path| -> Vec<(PathBuf, Vec<u8>)> {
        snapshot(dir)
            .into_iter()
            .filter(|(p, _)| p.parent().is_some_and(|d| d.ends_with("displayport")))
            .collect()
    };
    let source = dp_files(src.path());
    let names: Vec<_> = source
        .iter()
        .filter_map(|(p, _)| p.file_name()?.to_str())
        .collect();
    assert_eq!(names, ["configuration", "hpd", "pin_assignment"]);
    assert_eq!(dp_files(&dest), source);

    let live = dp_lanes_of(&json_of(src.path()));
    assert_eq!(live, ["2"]);
    assert_eq!(dp_lanes_of(&json_of(&dest)), live);
}

#[test]
fn round_trip_strips_usb_serial_only() {
    let src = TempRoot::new("capture-src");
    let out = TempRoot::new("capture-out");
    build_fixture(src.path(), USB_SERIAL);
    let dest = out.path().join("c");
    assert!(capture(src.path(), &dest).status.success());

    let live_raw = json_of(src.path());
    let replay_raw = json_of(&dest);
    assert!(String::from_utf8_lossy(&live_raw).contains(USB_SERIAL));
    assert!(!String::from_utf8_lossy(&replay_raw).contains(USB_SERIAL));

    let mut live: Value = serde_json::from_slice(&live_raw).unwrap();
    let replay: Value = serde_json::from_slice(&replay_raw).unwrap();
    let mut replay_redacted = replay.clone();
    redact_serials(&mut replay_redacted);
    assert_eq!(replay_redacted, replay, "replay must carry no serial");
    redact_serials(&mut live);
    assert_eq!(live, replay);
    assert_eq!(fs::read(dest.join(REFERENCE)).unwrap(), replay_raw);
}

#[test]
fn capture_holds_no_serial_files_or_lines() {
    let src = TempRoot::new("capture-src");
    let out = TempRoot::new("capture-out");
    build_fixture(src.path(), USB_SERIAL);
    let dest = out.path().join("c");
    assert!(capture(src.path(), &dest).status.success());

    let snap = snapshot(&dest);
    assert!(snap.len() > 20, "capture looks empty: {snap:?}");
    for (rel, content) in &snap {
        let name = rel.file_name().unwrap().to_string_lossy();
        assert!(
            !matches!(name.as_ref(), "serial" | "serial_number" | "unique_id"),
            "{} leaked into the capture",
            rel.display()
        );
        if name == "uevent" {
            let text = String::from_utf8_lossy(content);
            assert!(
                !text
                    .lines()
                    .any(|l| l.starts_with("POWER_SUPPLY_SERIAL_NUMBER=")),
                "{}: {text}",
                rel.display()
            );
        }
        let text = String::from_utf8_lossy(content);
        for secret in [USB_SERIAL, "PSY-SERIAL-7", "d6010000-0080"] {
            assert!(!text.contains(secret), "{} holds {secret}", rel.display());
        }
    }
    // The filtered uevent keeps its other lines.
    let uevent =
        fs::read_to_string(dest.join("class/power_supply/ucsi-source-psy-USBC000:001/uevent"))
            .unwrap();
    assert_eq!(
        uevent,
        "POWER_SUPPLY_NAME=ucsi-source-psy-USBC000:001\nPOWER_SUPPLY_ONLINE=1\n"
    );
}

/// The BOS Container ID is a per-unit UUID: the capture zeroes it, so the
/// replay drops the `usb_bos_container_id` property and nothing else.
#[test]
fn capture_zeroes_bos_container_id() {
    const UUID: &str = "f1adf5ec-1150-0540-91ec-71ca7101b6a2";
    let src = TempRoot::new("capture-src");
    let out = TempRoot::new("capture-out");
    build_fixture(src.path(), "");
    // BOS header + SuperSpeed cap + Container ID cap (real hub layout).
    let mut blob = vec![0x05, 0x0f, 0x23, 0x00, 0x02];
    blob.extend_from_slice(&[0x0a, 0x10, 0x03, 0x00, 0x0e, 0x00, 0x01, 0x0a, 0xff, 0x07]);
    blob.extend_from_slice(&[0x14, 0x10, 0x04, 0x00]);
    let uuid_bytes: Vec<u8> = (0..16)
        .map(|i| u8::from_str_radix(&UUID.replace('-', "")[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    blob.extend_from_slice(&uuid_bytes);
    write_bos(src.path(), "2-2.1", &blob);
    let dest = out.path().join("c");
    assert!(capture(src.path(), &dest).status.success());

    let live_raw = json_of(src.path());
    let replay_raw = json_of(&dest);
    assert!(String::from_utf8_lossy(&live_raw).contains(UUID));
    assert!(!String::from_utf8_lossy(&replay_raw).contains(UUID));
    for (rel, content) in snapshot(&dest) {
        assert!(
            !content.windows(16).any(|w| w == uuid_bytes.as_slice()),
            "{} holds the Container ID",
            rel.display()
        );
    }

    let mut live: Value = serde_json::from_slice(&live_raw).unwrap();
    let replay: Value = serde_json::from_slice(&replay_raw).unwrap();
    redact_container_id(&mut live);
    assert_eq!(live, replay);
}

/// What the capture changes on purpose for a Container ID: the decoded
/// `uuid` bytes become zero and the `usb_bos_container_id` property pair
/// disappears.
fn redact_container_id(v: &mut Value) {
    match v {
        Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                if k == "uuid" {
                    *val = Value::Array(vec![Value::from(0); 16]);
                } else {
                    redact_container_id(val);
                }
            }
        }
        Value::Array(items) => {
            items.retain(|item| {
                !matches!(item.as_array().and_then(|a| a.first()),
                    Some(Value::String(s)) if s == "usb_bos_container_id")
            });
            items.iter_mut().for_each(redact_container_id);
        }
        _ => {}
    }
}

/// A printer's IEEE 1284 ID (which `usblp` publishes in the interface
/// directory, serial number included) and the hostname of a computer on a
/// Thunderbolt cable never enter a capture, nor its reference JSON.
#[test]
fn capture_holds_no_printer_serial_and_no_peer_hostname() {
    const PRINTER_SERIAL: &str = "PRN-SECRET-1";
    const PEER_HOST: &str = "alices-laptop";
    let src = TempRoot::new("capture-src");
    let out = TempRoot::new("capture-out");
    let r = src.path();
    build_fixture(r, "");
    UsbDeviceFixture {
        bus_port: "1-1",
        vendor: 0x04f9,
        product: 0x0042,
        product_name: "Laser Printer",
        manufacturer: "Example",
        serial: "",
        speed_mbps: 480,
        max_power_ma: 2,
        version: "2.00",
        device_class: 0x00,
        bus_num: 1,
        dev_num: 5,
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x07,
            sub_class: 0x01,
            protocol: 0x02,
            driver: "usblp",
        }],
        removable: "removable",
    }
    .write(r);
    let iface = r.join("bus/usb/devices/1-1/1-1:1.0");
    assert!(iface.join("bInterfaceClass").exists(), "fixture layout");
    write_attr(
        &iface,
        "ieee1284_id",
        &format!("MFG:Example;MDL:Laser;SN:{PRINTER_SERIAL};"),
    );
    write_xdomain_peer(
        r,
        "0-3",
        &[("device_name", PEER_HOST), ("vendor_name", "Linux")],
    );
    let dest = out.path().join("c");
    assert!(capture(r, &dest).status.success());

    assert!(dest.join(REFERENCE).exists());
    for (rel, content) in snapshot(&dest) {
        assert!(!rel.ends_with("ieee1284_id"), "{}", rel.display());
        let text = String::from_utf8_lossy(&content);
        for secret in [PRINTER_SERIAL, PEER_HOST] {
            assert!(!text.contains(secret), "{} holds {secret}", rel.display());
        }
    }
    // Both entries still replay.
    let replay = String::from_utf8(json_of(&dest)).unwrap();
    assert!(replay.contains("Laser Printer"), "{replay}");
    assert!(replay.contains("Thunderbolt peer"), "{replay}");
}

/// Bluetooth peripheral battery, kernel-shaped: the class entry links to a
/// uhid device whose directory name and `uevent` carry the MAC address.
const BT_MAC: &str = "ec:3a:11:22:33:44";

fn write_bt_battery(root: &Path) {
    let name = format!("hid-{BT_MAC}-battery");
    let dev = Path::new("devices/virtual/misc/uhid/0005:046D:B023.0001/power_supply").join(&name);
    let dir = root.join(&dev);
    write_attr(&dir, "model_name", "MX Keys");
    write_attr(&dir, "capacity", "70");
    write_attr(
        &dir,
        "uevent",
        &format!("POWER_SUPPLY_NAME={name}\nPOWER_SUPPLY_MODEL_NAME=MX Keys\n"),
    );
    std::os::unix::fs::symlink(
        Path::new("../..").join(&dev),
        root.join("class/power_supply").join(&name),
    )
    .unwrap();
    let bat = root.join("class/power_supply/BAT0");
    write_attr(&bat, "model_name", "5B10W51867");
    write_attr(&bat, "manufacturer", "Sunwoda");
}

#[test]
fn capture_leaves_out_non_ucsi_power_supplies() {
    let src = TempRoot::new("capture-src");
    let out = TempRoot::new("capture-out");
    build_fixture(src.path(), "");
    write_bt_battery(src.path());
    let dest = out.path().join("c");
    let cap = capture(src.path(), &dest);
    assert!(cap.status.success(), "{cap:?}");

    for (rel, content) in snapshot(&dest) {
        let both = format!("{} {}", rel.display(), String::from_utf8_lossy(&content));
        for secret in [BT_MAC, "uhid", "BAT0", "Sunwoda"] {
            assert!(!both.contains(secret), "{} holds {secret}", rel.display());
        }
    }
    // The UCSI supply the Type-C port reads is still there, and the replay
    // matches the live output (nothing renders the skipped supplies).
    assert!(dest
        .join("class/power_supply/ucsi-source-psy-USBC000:001/online")
        .exists());
    assert_eq!(json_of(&dest), json_of(src.path()));
}

#[test]
fn second_capture_into_non_empty_dir_fails_and_changes_nothing() {
    let src = TempRoot::new("capture-src");
    let out = TempRoot::new("capture-out");
    build_fixture(src.path(), USB_SERIAL);
    let dest = out.path().join("c");
    assert!(capture(src.path(), &dest).status.success());
    let before = snapshot(&dest);

    let again = capture(src.path(), &dest);
    assert_eq!(again.status.code(), Some(2), "{again:?}");
    let stderr = String::from_utf8_lossy(&again.stderr);
    assert!(stderr.contains("not empty"));
    // The refused DIR was not written by this run: no partial-capture hint.
    assert!(!stderr.contains("partial capture"), "{stderr}");
    assert_eq!(snapshot(&dest), before);
}

/// A write failure mid-walk leaves the files written so far; the CLI says
/// so, because the next attempt would refuse the non-empty DIR. The failure
/// is forced with a destination so deep that the second device's directory
/// path exceeds PATH_MAX while the first device still fits.
#[test]
fn mid_walk_failure_reports_the_partial_capture() {
    const PATH_MAX: usize = 4096;
    let src = TempRoot::new("capture-src");
    let out = TempRoot::new("capture-out");
    let devs = src.path().join("bus/usb/devices");
    write_attr(&devs.join("1-1"), "idVendor", "046d");
    let long_name = format!("2-{}", "1".repeat(60));
    write_attr(&devs.join(&long_name), "idVendor", "046d");

    // dest/bus/usb/devices/1-1/idVendor fits, dest/bus/usb/devices/2-111...
    // does not.
    let target = PATH_MAX - 30 - "/bus/usb/devices/1-1/idVendor".len();
    let mut dest = out.path().to_path_buf();
    while dest.as_os_str().len() + 201 < target {
        dest.push("d".repeat(200));
    }
    let pad = target - dest.as_os_str().len() - 1;
    dest.push("p".repeat(pad));
    assert!(dest.join("bus/usb/devices/1-1/idVendor").as_os_str().len() < PATH_MAX);
    assert!(
        dest.join("bus/usb/devices")
            .join(&long_name)
            .as_os_str()
            .len()
            >= PATH_MAX
    );

    let r = capture(src.path(), &dest);
    assert_eq!(r.status.code(), Some(2), "{r:?}");
    let stderr = String::from_utf8_lossy(&r.stderr);
    assert!(stderr.contains("cannot capture into"), "{stderr}");
    assert!(
        stderr.contains("partial capture left in") && stderr.contains("remove it before retrying"),
        "{stderr}"
    );
    assert!(dest.join("bus/usb/devices/1-1/idVendor").exists());
}

#[test]
fn capture_conflicts_with_render_flags() {
    let out = TempRoot::new("capture-out");
    let dest = out.path().join("c");
    for flag in ["--watch", "--json", "--list", "--tree", "--raw"] {
        let r = run(&["--capture-sysfs", path_str(&dest), flag]);
        assert_eq!(r.status.code(), Some(2), "{flag}: {r:?}");
        assert!(
            String::from_utf8_lossy(&r.stderr).contains("cannot be used with"),
            "{flag}: {r:?}"
        );
        assert!(!dest.exists(), "{flag} must not create the capture");
    }
}
