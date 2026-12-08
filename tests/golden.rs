//! Golden output tests: every scenario's rendered output, byte for byte.
//!
//! Each scenario builds a sysfs tree with `fixture_builder` helpers and
//! renders it four ways:
//!
//! | View | Source |
//! |---|---|
//! | `<scenario>.tree.txt` | `usbeehive --sysfs-root <root>` (default tree) |
//! | `<scenario>.list.txt` | `usbeehive --list` |
//! | `<scenario>.json` | `usbeehive --json` |
//! | `<scenario>.model.json` | in-process `mgr.devices()` without `display` entries, pretty-printed: the Devices5 `SnapshotJson` payload (a `dbus` build checks it against `DevicesIface::snapshot_json_string`) |
//!
//! Scenarios with hostile device strings also pin `<scenario>.list-raw.txt`
//! (`--list --raw`) and `<scenario>.json-raw.json` (`--json --raw`). Each view
//! is compared with `tests/golden/<scenario>.<view>`.
//!
//! The model view is the only place where some facts (partner product ID,
//! DFP product type, VPD fields, classification source) are visible, so it
//! is what makes those fixes reviewable.
//!
//! # Normalization
//!
//! The CLI child runs with a cleared environment, so no host variable can
//! leak into a golden. Host databases stay out because usbeehive reads
//! none on a fixture root: vendor names come from the compiled-in
//! `vendor.rs` table, and the udev hwdb lookup behind `product_db` fails on
//! a non-`/sys` path (each USB device in a `model.json` golden pins
//! `"product_db": ""`).
//!
//! The child also gets `USBEEHIVE_USB_IDS` pointing at the pinned
//! `tests/golden/usb.ids`. Nothing reads that variable yet: it is a harness
//! pin for the planned `usb.ids` reader (LINK-07), so the goldens stay
//! host-independent once vendor names come from a `usb.ids` file.
//!
//! The output is then normalized:
//!
//! - the fixture root (and its canonical form) becomes `<ROOT>`;
//! - the crate version becomes `<VERSION>`;
//! - the 12 SGR sequences the formatter owns (`src/output.rs`) become
//!   readable tags (`⟨yellow⟩`, `⟨/⟩`, ...). Only those exact sequences are
//!   mapped; a generic ANSI strip would hide a device-supplied escape;
//! - every other C0 (except LF), C1 or bidi control becomes a visible
//!   `⟦U+XXXX⟧` marker, so no committed golden carries a raw control.
//!
//! # Regenerating
//!
//! ```text
//! USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden   # rewrites, then fails on purpose
//! git diff tests/golden                                # review every change
//! cargo test --test golden                             # must pass
//! ```

#![cfg(feature = "cli")]

mod fixture_builder;
use fixture_builder::*;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use usbeehive::{DeviceManager, Sysfs};

/// Set to any value to rewrite the goldens instead of comparing (D-02).
const UPDATE_ENV: &str = "USBEEHIVE_UPDATE_GOLDEN";

/// Formatter-owned SGR sequences (`src/output.rs` color constants) and the
/// readable tag each one becomes in a golden.
const SGR_TAGS: &[(&str, &str)] = &[
    ("\x1b[0m", "⟨/⟩"),
    ("\x1b[1m", "⟨bold⟩"),
    ("\x1b[2m", "⟨dim⟩"),
    ("\x1b[3m", "⟨italic⟩"),
    ("\x1b[32m", "⟨green⟩"),
    ("\x1b[33m", "⟨yellow⟩"),
    ("\x1b[34m", "⟨blue⟩"),
    ("\x1b[36m", "⟨cyan⟩"),
    ("\x1b[35m", "⟨magenta⟩"),
    ("\x1b[90m", "⟨gray⟩"),
    ("\x1b[94m", "⟨bright-blue⟩"),
    ("\x1b[95m", "⟨bright-magenta⟩"),
];

/// Every scenario with goldens under `tests/golden/`.
const SCENARIOS: &[&str] = &[
    "empty_port",
    "epr_charger_epr_cable",
    "epr_charger_spr_cable",
    "active_usb4_cable",
    "pd20_cable",
    "pd20_cable_unknown_rev",
    "reserved_values_cable",
    "passive_vdo_bit3",
    "zero_vid_cable",
    "kernel_active_passive_vdo",
    "vpd_identity",
    "usb_behind_hub",
    "ss_degraded_behind_usb2_hub",
    "usb2_hub_on_usb2_only_port",
    "dock_companion_only",
    "ss_hub_twin_up_without_usb2_half_ss_cap",
    "dfp_host_partner",
    "power_brick_partner",
    "altmode_dp_active_tb_advertised",
    "dp_altmode_pin_d_two_lanes",
    "dp_altmode_pin_unconfigured",
    "display_hdmi_monitor",
    "display_dp_altmode_via_typec_link",
    "hostile_strings",
    "net_2g5_on_usb2_port",
    "net_1g_on_5g_link",
    "net_link_down",
    "net_wireless_dongle",
    "net_pcie_nic",
    "net_behind_usb2_hub",
    "battery_full",
    "battery_charge_limit_reached",
    "battery_firmware_long_life",
    "battery_on_hold",
    "on_battery_with_charger",
    "hid_battery_only",
    "lenovo_ucsi_65w_pps",
];

/// Every view file suffix a golden may carry.
const VIEWS: &[&str] = &[
    "tree.txt",
    "list.txt",
    "json",
    "model.json",
    "list-raw.txt",
    "json-raw.json",
];

/// Files in `tests/golden/` that are harness inputs, not rendered views.
const INPUT_FILES: &[&str] = &["usb.ids"];

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn update_mode() -> bool {
    std::env::var_os(UPDATE_ENV).is_some()
}

/// Run the CLI against `root` with a cleared environment and return stdout.
fn run_cli(root: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new(env!("CARGO_BIN_EXE_usbeehive"))
        .env_clear()
        // Read by nothing yet: pinned for the future usb.ids reader (LINK-07).
        .env("USBEEHIVE_USB_IDS", golden_dir().join("usb.ids"))
        .args(args)
        .arg("--sysfs-root")
        .arg(root)
        .output()
        .expect("usbeehive binary runs");
    assert!(
        out.status.success(),
        "usbeehive {args:?} failed ({}); stderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// The in-process model snapshot: what D-Bus `SnapshotJson` returns,
/// pretty-printed. Devices5 is frozen and never lists display entries
/// (D-08), so neither does this view. With the `dbus` feature the filter
/// here is checked against the real one, so a regression in Devices5's own
/// filter cannot hide behind this copy.
fn model_json(root: &Path) -> Vec<u8> {
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
    mgr.refresh();
    let devices: Vec<&usbeehive::DeviceSummary> = mgr
        .devices()
        .iter()
        .filter(|s| s.category != usbeehive::Category::Display)
        .collect();
    // Devices5 additionally clears the later `battery` and `charging`
    // fields (D-17), which the model view and `--json` keep.
    #[cfg(feature = "dbus")]
    {
        let frozen: Vec<usbeehive::DeviceSummary> = devices
            .iter()
            .map(|s| {
                let mut s = (*s).clone();
                s.battery = None;
                s.charging = None;
                s
            })
            .collect();
        assert_eq!(
            serde_json::to_string(&frozen).expect("summaries serialize"),
            devices5_snapshot_json(root),
            "the model view must match Devices5 SnapshotJson"
        );
    }
    let mut s = serde_json::to_string_pretty(&devices).expect("summaries serialize");
    s.push('\n');
    s.into_bytes()
}

/// The real Devices5 `SnapshotJson` payload over `root`.
#[cfg(feature = "dbus")]
fn devices5_snapshot_json(root: &Path) -> String {
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
    mgr.refresh();
    let state = usbeehive::dbus::State::new(mgr);
    let iface = usbeehive::dbus::DevicesIface {
        state: std::sync::Arc::new(std::sync::Mutex::new(state)),
    };
    iface
        .snapshot_json_string()
        .expect("SnapshotJson serializes")
}

/// True for a scalar that must never appear raw in a golden: C0 except LF,
/// DEL and C1, and the bidi controls (ALM, LRM/RLM, LRE..RLO, LRI..PDI).
fn is_marked_control(c: char) -> bool {
    matches!(
        c as u32,
        0x00..=0x09 | 0x0B..=0x1F | 0x7F..=0x9F | 0x061C | 0x200E..=0x200F
            | 0x202A..=0x202E | 0x2066..=0x2069
    )
}

/// Normalize raw rendered bytes into golden text (see module docs).
fn normalize(raw: &[u8], root: &Path) -> String {
    let mut s = String::from_utf8(raw.to_vec()).expect("rendered output is UTF-8");
    if let Ok(canon) = fs::canonicalize(root) {
        s = s.replace(canon.to_str().expect("UTF-8 root"), "<ROOT>");
    }
    s = s.replace(root.to_str().expect("UTF-8 root"), "<ROOT>");
    s = s.replace(env!("CARGO_PKG_VERSION"), "<VERSION>");
    for (seq, tag) in SGR_TAGS {
        s = s.replace(seq, tag);
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if is_marked_control(c) {
            out.push_str(&format!("⟦U+{:04X}⟧", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// Compare `actual` with `tests/golden/<name>`. In update mode write the file
/// and return true instead; the caller fails the run once all views are
/// written.
fn check(name: &str, actual: &str) -> bool {
    let path = golden_dir().join(name);
    if update_mode() {
        fs::create_dir_all(golden_dir()).expect("create tests/golden");
        fs::write(&path, actual).expect("write golden");
        return true;
    }
    let expected = fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "missing golden tests/golden/{name}; run `{UPDATE_ENV}=1 cargo test --test golden` \
             and review the new file"
        )
    });
    if expected == actual {
        return false;
    }
    let first_diff = expected
        .lines()
        .zip(actual.lines())
        .enumerate()
        .find(|(_, (e, a))| e != a);
    match first_diff {
        Some((i, (e, a))) => panic!(
            "tests/golden/{name} differs at line {}:\n  golden: {e}\n  actual: {a}\n\
             (if the change is intended, rerun with {UPDATE_ENV}=1 and review the diff)",
            i + 1
        ),
        None => panic!(
            "tests/golden/{name} differs in length: golden has {} lines, actual has {} \
             (if the change is intended, rerun with {UPDATE_ENV}=1 and review the diff)",
            expected.lines().count(),
            actual.lines().count()
        ),
    }
}

/// Render every view of one scenario and compare (or regenerate) them.
fn render_scenario(name: &str, root: &Path, raw_views: bool) {
    let mut views: Vec<(&str, Vec<u8>)> = vec![
        ("tree.txt", run_cli(root, &[])),
        ("list.txt", run_cli(root, &["--list"])),
        ("json", run_cli(root, &["--json"])),
        ("model.json", model_json(root)),
    ];
    if raw_views {
        views.push(("list-raw.txt", run_cli(root, &["--list", "--raw"])));
        views.push(("json-raw.json", run_cli(root, &["--json", "--raw"])));
    }
    let mut regenerated = false;
    for (view, raw) in &views {
        regenerated |= check(&format!("{name}.{view}"), &normalize(raw, root));
    }
    if regenerated {
        panic!(
            "{name}: goldens regenerated; review `git diff tests/golden` and rerun without \
             {UPDATE_ENV}"
        );
    }
}

/// Golden view files currently on disk (harness inputs excluded).
fn golden_view_files() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(golden_dir())
        .expect("tests/golden exists")
        .map(|e| e.expect("readable dir entry").path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            p.is_file() && !INPUT_FILES.contains(&name)
        })
        .collect();
    files.sort();
    files
}

// ---------------------------------------------------------------------
// Harness self-tests
// ---------------------------------------------------------------------

#[test]
fn normalizer_tags_formatter_sgr_and_marks_device_controls() {
    let root = Path::new("/tmp/golden-fixture-root");
    let raw = format!(
        "\x1b[1m{}/class/typec\x1b[0m v{} \x1b[33mwarn\x1b[0m \x1b[95mx\x1b[0m\n\
         Evil\x1b]0;pwned\x07\r\u{9b}31m\u{202E}gpj\u{2066}\u{061C}\u{200F}\t\x7f\n",
        root.display(),
        env!("CARGO_PKG_VERSION")
    );
    let got = normalize(raw.as_bytes(), root);
    assert_eq!(
        got,
        "⟨bold⟩<ROOT>/class/typec⟨/⟩ v<VERSION> ⟨yellow⟩warn⟨/⟩ ⟨bright-magenta⟩x⟨/⟩\n\
         Evil⟦U+001B⟧]0;pwned⟦U+0007⟧⟦U+000D⟧⟦U+009B⟧31m⟦U+202E⟧gpj⟦U+2066⟧⟦U+061C⟧\
         ⟦U+200F⟧⟦U+0009⟧⟦U+007F⟧\n"
    );
    // An escape the formatter does not own is marked, not stripped or tagged.
    assert_eq!(
        normalize(b"\x1b[2J\x1b[31m", root),
        "⟦U+001B⟧[2J⟦U+001B⟧[31m"
    );
    // Every formatter constant maps to a tag.
    for (seq, tag) in SGR_TAGS {
        assert_eq!(normalize(seq.as_bytes(), root), *tag);
    }
}

#[test]
fn committed_goldens_contain_no_raw_controls() {
    for path in golden_view_files() {
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} is not UTF-8 text: {e}", path.display()));
        for (i, line) in text.lines().enumerate() {
            if let Some(c) = line.chars().find(|&c| is_marked_control(c)) {
                panic!(
                    "{}:{} carries raw control U+{:04X}",
                    path.display(),
                    i + 1,
                    c as u32
                );
            }
        }
    }
}

/// CHG-04 (D-13): UCSI figures are negotiated, offered or requested, never
/// "delivered" or "measured". No committed golden view says either word.
#[test]
fn goldens_never_claim_delivered_or_measured() {
    for path in golden_view_files() {
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} is not UTF-8 text: {e}", path.display()))
            .to_lowercase();
        for word in text.split(|c: char| !c.is_alphanumeric()) {
            assert!(
                word != "delivered" && word != "measured",
                "{} says '{word}'",
                path.display()
            );
        }
    }
}

#[test]
fn every_golden_file_belongs_to_a_scenario() {
    for path in golden_view_files() {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some((scenario, view)) = name.split_once('.') else {
            panic!("tests/golden/{name} is not named <scenario>.<view>");
        };
        assert!(
            SCENARIOS.contains(&scenario),
            "tests/golden/{name}: unknown scenario {scenario:?} (orphaned golden?)"
        );
        assert!(
            VIEWS.contains(&view),
            "tests/golden/{name}: unknown view {view:?}"
        );
    }
}

// ---------------------------------------------------------------------
// Scenarios (D-04)
// ---------------------------------------------------------------------

/// A laptop Type-C port with nothing plugged in.
#[test]
fn empty_port() {
    let root = TempRoot::new("golden-empty_port");
    write_typec_port(
        root.path(),
        "port0",
        &[
            ("data_role", "[host] device"),
            ("power_role", "[source] sink"),
            ("port_type", "dual"),
            ("orientation", "unknown"),
        ],
    );
    render_scenario("empty_port", root.path(), false);
}

// --- Cable decode scenarios ---------------------------------------------
//
// Vectors come from the kernel `pd_vdo.h` layouts (ID header bits 29..27 =
// UFP/cable product type, Cable VDO fields), not from the current decoder.
// Apple's VID 0x05AC keeps `cable.trust.vid_unknown` quiet.

/// Apple's USB-IF vendor ID.
const APPLE_VID: u32 = 0x05AC;
/// ID header product type (bits 29..27): passive cable.
const PASSIVE_CABLE: u32 = 3 << 27;
/// ID header product type (bits 29..27): active cable.
const ACTIVE_CABLE: u32 = 4 << 27;
/// ID header product type (bits 29..27): VCONN-powered USB device (VPD).
const VPD: u32 = 6 << 27;

/// The sink-side laptop port every cable scenario plugs into.
fn cable_port(root: &Path) {
    write_typec_port(
        root,
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("port_type", "dual"),
            ("orientation", "normal"),
            ("usb_power_delivery_revision", "3.1"),
            ("power_operation_mode", "usb_power_delivery"),
        ],
    );
}

/// Write `port0-cable` of the given kernel `type` with an ID header, zero
/// cert stat and product, the Cable/VPD VDO, and (if given) the cable's PD
/// revision.
fn cable(root: &Path, kind: &str, id_header: u32, vdo: u32, rev: Option<&str>) {
    write_typec_cable(
        root,
        "port0",
        kind,
        "type-c",
        &[
            ("id_header", id_header),
            ("cert_stat", 0),
            ("product", 0),
            ("product_type_vdo1", vdo),
        ],
    );
    if let Some(rev) = rev {
        write_cable_pd_revision(root, "port0", rev);
    }
}

/// A fixed-supply PDO.
fn fixed(voltage_mv: u32, current_ma: u32) -> PdoFixture {
    PdoFixture {
        voltage_mv,
        current_ma,
        power_mw: voltage_mv * current_ma / 1000,
        kind: "fixed_supply",
        min_voltage_mv: 0,
        max_voltage_mv: 0,
    }
}

/// A 140 W EPR charger (5/9/15 V at 3 A, 20/28 V at 5 A) as partner of port0.
fn epr_charger(root: &Path) {
    write_typec_partner(root, "port0", "device", &[]);
    write_pd_port(
        root,
        "pd0",
        0,
        &[
            fixed(5000, 3000),
            fixed(9000, 3000),
            fixed(15_000, 3000),
            fixed(20_000, 5000),
            fixed(28_000, 5000),
        ],
    );
}

/// A 140 W EPR charger with a 240 W EPR cable (50 V, 5 A, EPR-capable bit 17).
#[test]
fn epr_charger_epr_cable() {
    let root = TempRoot::new("golden-epr_charger_epr_cable");
    let r = root.path();
    cable_port(r);
    epr_charger(r);
    let vdo = 2 | (2 << 5) | (3 << 9) | (1 << 17);
    cable(r, "passive", PASSIVE_CABLE | APPLE_VID, vdo, Some("3.1"));
    render_scenario("epr_charger_epr_cable", r, false);
}

/// A laptop left on its 140 W charger at 100 %: the EPR charger and cable of
/// `epr_charger_epr_cable` plus a full `BAT0` and an online `AC`.
#[test]
fn battery_full() {
    let root = TempRoot::new("golden-battery_full");
    let r = root.path();
    cable_port(r);
    epr_charger(r);
    let vdo = 2 | (2 << 5) | (3 << 9) | (1 << 17);
    cable(r, "passive", PASSIVE_CABLE | APPLE_VID, vdo, Some("3.1"));
    write_power_supply(
        r,
        "BAT0",
        &[("type", "Battery"), ("status", "Full"), ("capacity", "100")],
    );
    write_power_supply(r, "AC", &[("type", "Mains"), ("online", "1")]);
    render_scenario("battery_full", r, false);
}

/// The UCSI sink-limit layout: `port0` under a UCSI controller with the
/// 140 W EPR charger and a 240 W EPR cable, its UCSI supply online at
/// 28 V / 0.25 A, so the 140 W contract is active and the laptop requests
/// 7 W (`SinkLimit` without a battery).
fn ucsi_sink_limit(root: &Path) {
    let controller = "USBC000:00";
    write_typec_port_under_ucsi(
        root,
        controller,
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("port_type", "dual"),
            ("orientation", "normal"),
            ("usb_power_delivery_revision", "3.1"),
            ("power_operation_mode", "usb_power_delivery"),
        ],
    );
    epr_charger(root);
    write_ucsi_source_psy(
        root,
        controller,
        1,
        &[
            ("online", "1"),
            ("voltage_now", "28000000"),
            ("current_now", "250000"),
        ],
    );
    let vdo = 2 | (2 << 5) | (3 << 9) | (1 << 17);
    cable(root, "passive", PASSIVE_CABLE | APPLE_VID, vdo, Some("3.1"));
}

/// The `battery_full` layout without the battery: `cable_port`, the 140 W
/// EPR charger and the 240 W EPR cable.
fn epr_charger_epr_cable_layout(root: &Path) {
    cable_port(root);
    epr_charger(root);
    let vdo = 2 | (2 << 5) | (3 << 9) | (1 << 17);
    cable(root, "passive", PASSIVE_CABLE | APPLE_VID, vdo, Some("3.1"));
}

/// An online `AC` adapter.
fn ac_online(root: &Path) {
    write_power_supply(root, "AC", &[("type", "Mains"), ("online", "1")]);
}

/// A ThinkPad held at an 80 % charge threshold on a USB-C dock: the UCSI
/// sink-limit layout plus `BAT0` not charging at 80 % with an end threshold
/// of 80 %, on AC.
#[test]
fn battery_charge_limit_reached() {
    let root = TempRoot::new("golden-battery_charge_limit_reached");
    let r = root.path();
    ucsi_sink_limit(r);
    write_power_supply(
        r,
        "BAT0",
        &[
            ("type", "Battery"),
            ("status", "Not charging"),
            ("capacity", "80"),
            ("charge_control_end_threshold", "80"),
        ],
    );
    ac_online(r);
    render_scenario("battery_charge_limit_reached", r, false);
}

/// A laptop whose firmware battery-saver shows only as the Long Life charge
/// type (an IdeaPad in conservation mode): `BAT0` not charging at 79 % with
/// no numeric threshold, on the 140 W charger.
#[test]
fn battery_firmware_long_life() {
    let root = TempRoot::new("golden-battery_firmware_long_life");
    let r = root.path();
    epr_charger_epr_cable_layout(r);
    write_power_supply(
        r,
        "BAT0",
        &[
            ("type", "Battery"),
            ("status", "Not charging"),
            ("capacity", "79"),
            ("charge_types", "Fast Standard [Long_Life]"),
        ],
    );
    ac_online(r);
    render_scenario("battery_firmware_long_life", r, false);
}

/// A power manager set `charge_behaviour` to inhibit charging: `BAT0` not
/// charging at 55 % on the 140 W charger.
#[test]
fn battery_on_hold() {
    let root = TempRoot::new("golden-battery_on_hold");
    let r = root.path();
    epr_charger_epr_cable_layout(r);
    write_power_supply(
        r,
        "BAT0",
        &[
            ("type", "Battery"),
            ("status", "Not charging"),
            ("capacity", "55"),
            ("charge_behaviour", "auto [inhibit-charge] force-discharge"),
        ],
    );
    ac_online(r);
    render_scenario("battery_on_hold", r, false);
}

/// An underpowered or failing charger while the system drains: `BAT0`
/// discharging at 60 % with the 140 W charger on the port and AC online.
/// One-shot `usbeehive` shows the warning at once (no hold).
#[test]
fn on_battery_with_charger() {
    let root = TempRoot::new("golden-on_battery_with_charger");
    let r = root.path();
    epr_charger_epr_cable_layout(r);
    write_power_supply(
        r,
        "BAT0",
        &[
            ("type", "Battery"),
            ("status", "Discharging"),
            ("capacity", "60"),
        ],
    );
    ac_online(r);
    render_scenario("on_battery_with_charger", r, false);
}

/// A Bluetooth mouse battery on a desktop: only a `scope=Device` HID
/// battery, which is never the system battery, so every view equals the
/// charger port without supplies.
#[test]
fn hid_battery_only() {
    let root = TempRoot::new("golden-hid_battery_only");
    let r = root.path();
    epr_charger_epr_cable_layout(r);
    write_power_supply(
        r,
        "hid-00:00:00:00:00:00-battery",
        &[
            ("scope", "Device"),
            ("type", "Battery"),
            ("status", "Discharging"),
            ("capacity", "40"),
        ],
    );
    render_scenario("hid_battery_only", r, false);
}

/// The user's Lenovo (UCSI, kernel 7.0) on its 65 W USB-C charger with a
/// power-limited 3.3-21 V × 3.25 A PPS APDO that publishes no
/// `maximum_power`, and `BAT0` charging at 29 W while the UCSI supply reads
/// 5 V × 3 A. Pins the PPS rating (65 W, not 11 W).
#[test]
fn lenovo_ucsi_65w_pps() {
    let root = TempRoot::new("golden-lenovo_ucsi_65w_pps");
    let r = root.path();
    fixture_builder::lenovo_ucsi_65w_pps(r);
    render_scenario("lenovo_ucsi_65w_pps", r, false);
}

/// The same 140 W charger with a 50 V 5 A cable that lacks the EPR bit, so it
/// cannot carry more than 100 W.
#[test]
fn epr_charger_spr_cable() {
    let root = TempRoot::new("golden-epr_charger_spr_cable");
    let r = root.path();
    cable_port(r);
    epr_charger(r);
    let vdo = 2 | (2 << 5) | (3 << 9);
    cable(r, "passive", PASSIVE_CABLE | APPLE_VID, vdo, Some("3.1"));
    render_scenario("epr_charger_spr_cable", r, false);
}

/// An active USB4 Gen 3 cable with an SOP'' controller and VBUS through the
/// cable, plugged in with nothing at the far end.
#[test]
fn active_usb4_cable() {
    let root = TempRoot::new("golden-active_usb4_cable");
    let r = root.path();
    cable_port(r);
    let vdo = 3 | (1 << 3) | (1 << 4) | (2 << 5);
    cable(r, "active", ACTIVE_CABLE | APPLE_VID, vdo, Some("3.1"));
    render_scenario("active_usb4_cable", r, false);
}

/// The PD 2.0 e-marker vector `0x00402FB2` (directionality bits 8..7 set),
/// on a controller that reports cable revision 2.0.
#[test]
fn pd20_cable() {
    let root = TempRoot::new("golden-pd20_cable");
    let r = root.path();
    cable_port(r);
    cable(
        r,
        "passive",
        PASSIVE_CABLE | APPLE_VID,
        0x0040_2FB2,
        Some("2.0"),
    );
    render_scenario("pd20_cable", r, false);
}

/// The same PD 2.0 cable on a UCSI controller that reports no cable revision.
#[test]
fn pd20_cable_unknown_rev() {
    let root = TempRoot::new("golden-pd20_cable_unknown_rev");
    let r = root.path();
    cable_port(r);
    cable(r, "passive", PASSIVE_CABLE | APPLE_VID, 0x0040_2FB2, None);
    render_scenario("pd20_cable_unknown_rev", r, false);
}

/// An e-marker programmed with reserved speed 5 and reserved current 3.
#[test]
fn reserved_values_cable() {
    let root = TempRoot::new("golden-reserved_values_cable");
    let r = root.path();
    cable_port(r);
    cable(
        r,
        "passive",
        PASSIVE_CABLE | APPLE_VID,
        5 | (3 << 5),
        Some("3.0"),
    );
    render_scenario("reserved_values_cable", r, false);
}

/// A cable whose header says passive but which sets bit 3, the active-only
/// SOP'' controller field.
#[test]
fn passive_vdo_bit3() {
    let root = TempRoot::new("golden-passive_vdo_bit3");
    let r = root.path();
    cable_port(r);
    let vdo = 2 | (1 << 3) | (1 << 5);
    cable(r, "passive", PASSIVE_CABLE | APPLE_VID, vdo, Some("3.1"));
    render_scenario("passive_vdo_bit3", r, false);
}

/// A blank e-marker: vendor ID 0 with an otherwise clean Cable VDO.
#[test]
fn zero_vid_cable() {
    let root = TempRoot::new("golden-zero_vid_cable");
    let r = root.path();
    cable_port(r);
    cable(r, "passive", PASSIVE_CABLE, 1 | (1 << 5), Some("3.0"));
    render_scenario("zero_vid_cable", r, false);
}

/// A UCSI PPM reports the cable as active while its e-marker header says
/// passive.
#[test]
fn kernel_active_passive_vdo() {
    let root = TempRoot::new("golden-kernel_active_passive_vdo");
    let r = root.path();
    cable_port(r);
    cable(
        r,
        "active",
        PASSIVE_CABLE | APPLE_VID,
        2 | (2 << 5),
        Some("3.0"),
    );
    render_scenario("kernel_active_passive_vdo", r, false);
}

/// A VCONN-powered device answering on SOP' (VPD VDO: HW 1, FW 2, max VBUS
/// 20 V, charge-through 5 A, VBUS impedance 10, ground impedance 15,
/// charge-through supported).
#[test]
fn vpd_identity() {
    let root = TempRoot::new("golden-vpd_identity");
    let r = root.path();
    cable_port(r);
    cable(r, "passive", VPD | APPLE_VID, 0x1200_451F, Some("3.0"));
    render_scenario("vpd_identity", r, false);
}

// --- Partner, altmode, hub and hostile-string scenarios -----------------

/// ID header product type (bits 29..27): UFP peripheral.
const UFP_PERIPHERAL: u32 = 2 << 27;
/// ID header bit 26: the partner supports alternate modes.
const MODAL_OPERATION: u32 = 1 << 26;
/// ID header bit 31: USB communications capable as a USB host.
const USB_HOST_CAPABLE: u32 = 1 << 31;
/// ID header DFP product type (bits 25..23): 2 = Host, 3 = Power Brick.
const DFP_HOST: u32 = 2 << 23;
/// ID header DFP product type (bits 25..23): Power Brick.
const DFP_POWER_BRICK: u32 = 3 << 23;

/// A USB hub interface bound to the `hub` driver.
const HUB_IFACE: &[InterfaceFixture] = &[InterfaceFixture {
    number: 0,
    class: 0x09,
    sub_class: 0,
    protocol: 0,
    driver: "hub",
}];

/// A Linux root hub `usb<bus>` with the given link speed and USB version.
fn root_hub(root: &Path, bus: u32, speed_mbps: u32, version: &str, product: u16) {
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

/// BOS blob of a "USB 10/100/1000 LAN" adapter that advertises SuperSpeed
/// (copy of `BOS_LAN_SUPERSPEED` in `tests/usb_enumeration.rs`).
const BOS_LAN_SUPERSPEED: &[u8] = &[
    0x05, 0x0f, 0x16, 0x00, 0x02, //
    0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, //
    0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07,
];

/// `BOS_LAN_SUPERSPEED` with bFunctionalitySupport 0x03: the adapter declares
/// full function only from SuperSpeed (5 Gbps), so 480 Mbps is Degraded.
const BOS_LAN_SS_FLOOR: &[u8] = &[
    0x05, 0x0f, 0x16, 0x00, 0x02, //
    0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, //
    0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x03, 0x0a, 0xff, 0x07,
];

/// A SuperSpeed-capable USB 3.2 Ethernet adapter stuck at 480 Mbps because
/// it hangs off a USB 2.0 hub; the root port's SuperSpeed companion never
/// trained. The verdict names the hub (FIX-11).
#[test]
fn usb_behind_hub() {
    let root = TempRoot::new("golden-usb_behind_hub");
    write_adapter_behind_usb2_hub(root.path(), BOS_LAN_SUPERSPEED, true);
    render_scenario("usb_behind_hub", root.path(), false);
}

/// The same adapter declaring SuperSpeed as its functional floor, so its
/// 480 Mbps link behind the USB 2.0 hub is Degraded: the detail names the
/// hub and carries no port-or-cable advice (FIX-11, D-08).
#[test]
fn ss_degraded_behind_usb2_hub() {
    let root = TempRoot::new("golden-ss_degraded_behind_usb2_hub");
    write_adapter_behind_usb2_hub(root.path(), BOS_LAN_SS_FLOOR, true);
    render_scenario("ss_degraded_behind_usb2_hub", root.path(), false);
}

/// Root hubs usb2/usb3, a USB 2.0 hub `2-1` and an ASIX adapter `2-1.1` at
/// 480 Mbps carrying `adapter_bos`. With `root_port_peered` the first ports
/// of the two root hubs are SuperSpeed companions; without it `usb2-port1`
/// is a USB 2-only port.
fn write_adapter_behind_usb2_hub(r: &Path, adapter_bos: &[u8], root_port_peered: bool) {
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

/// The Degraded adapter behind the USB 2.0 hub, but on a USB 2-only root
/// port (`usb2-port1` has no SuperSpeed companion): removing the hub would
/// still leave it at 480 Mbps, so the hub is not named and the
/// port-or-cable detail stays (WR-04).
#[test]
fn usb2_hub_on_usb2_only_port() {
    let root = TempRoot::new("golden-usb2_hub_on_usb2_only_port");
    write_adapter_behind_usb2_hub(root.path(), BOS_LAN_SS_FLOOR, false);
    render_scenario("usb2_hub_on_usb2_only_port", root.path(), false);
}

/// BOS of the USB 2 half of a SuperSpeed hub: a USB 2.0 Extension, a
/// SuperSpeed USB Device capability advertising 5 Gbps and a Container ID
/// with a fixed non-zero UUID.
const BOS_HUB_SS_CONTAINER: &[u8] = &[
    0x05, 0x0f, 0x2a, 0x00, 0x03, //
    0x07, 0x10, 0x02, 0x1e, 0xf4, 0x00, 0x00, //
    0x0a, 0x10, 0x03, 0x00, 0x0e, 0x00, 0x01, 0x0a, 0xff, 0x03, //
    0x14, 0x10, 0x04, 0x00, //
    0x5e, 0xb1, 0x0c, 0x4d, 0x0c, 0x4b, 0x4e, 0x11, 0x9a, 0x7d, 0x00, 0x03, 0x07, 0xd0, 0xc4, 0x01,
];

/// A dock whose SuperSpeed half never enumerated: only the USB 2 half of its
/// USB 3 hub (`2-1`, BOS with a 5 Gbps capability and a Container ID) came
/// up, the root port's SuperSpeed companion `usb3-port1` is not attached and
/// no `3-1` exists. The Degraded adapter below points at the missing
/// SuperSpeed link (cable or host port), never at the hub (FIX-11, D-08).
#[test]
fn dock_companion_only() {
    let root = TempRoot::new("golden-dock_companion_only");
    let r = root.path();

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
    link_port_peer(&usb2_port1, &usb3_port1);
    link_port_peer(&usb3_port1, &usb2_port1);

    UsbDeviceFixture {
        bus_port: "2-1",
        vendor: 0x0BDA,
        product: 0x5411,
        product_name: "USB3.0 Hub",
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
    write_bos(r, "2-1", BOS_HUB_SS_CONTAINER);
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
    write_bos(r, "2-1.1", BOS_LAN_SS_FLOOR);
    link_device_port(r, "2-1.1", &hub_port1);

    render_scenario("dock_companion_only", r, false);
}

/// BOS of the USB 2 half of a SuperSpeed hub that publishes no SuperSpeed
/// capability: a USB 2.0 Extension and the Container ID of
/// `BOS_HUB_SS_CONTAINER`.
const BOS_HUB_USB2_HALF_CONTAINER: &[u8] = &[
    0x05, 0x0f, 0x20, 0x00, 0x02, //
    0x07, 0x10, 0x02, 0x1e, 0xf4, 0x00, 0x00, //
    0x14, 0x10, 0x04, 0x00, //
    0x5e, 0xb1, 0x0c, 0x4d, 0x0c, 0x4b, 0x4e, 0x11, 0x9a, 0x7d, 0x00, 0x03, 0x07, 0xd0, 0xc4, 0x01,
];

/// A USB 3 hub with both halves up: its USB 2 half `2-1` (bcdUSB 2.10, a BOS
/// with only a USB 2.0 Extension and a Container ID) and its SuperSpeed half
/// `3-1` with the same Container ID on the configured companion port. The
/// Degraded adapter behind it is not blamed on the hub: its SuperSpeed half
/// is up, so the shortfall lies between the hub and the adapter (CR-01).
#[test]
fn ss_hub_twin_up_without_usb2_half_ss_cap() {
    let root = TempRoot::new("golden-ss_hub_twin_up_without_usb2_half_ss_cap");
    let r = root.path();

    root_hub(r, 2, 480, " 2.00", 0x0002);
    root_hub(r, 3, 5000, " 3.10", 0x0003);
    let usb2_port1 = write_hub_port(r, "usb2", "2-0:1.0", "usb2-port1", "configured", "hotplug");
    let usb3_port1 = write_hub_port(r, "usb3", "3-0:1.0", "usb3-port1", "configured", "hotplug");
    link_port_peer(&usb2_port1, &usb3_port1);
    link_port_peer(&usb3_port1, &usb2_port1);

    for (bus_port, speed_mbps, version, bus_num, port) in [
        ("2-1", 480, " 2.10", 2, &usb2_port1),
        ("3-1", 5000, " 3.20", 3, &usb3_port1),
    ] {
        UsbDeviceFixture {
            bus_port,
            vendor: 0x0BDA,
            product: if bus_num == 2 { 0x5411 } else { 0x0411 },
            product_name: "USB3.0 Hub",
            manufacturer: "Generic",
            serial: "",
            speed_mbps,
            max_power_ma: 0,
            version,
            device_class: 0x09,
            bus_num,
            dev_num: 2,
            removable: "removable",
            interfaces: HUB_IFACE,
        }
        .write(r);
        link_device_port(r, bus_port, port);
        write_maxchild(r, bus_port, 4);
    }
    write_bos(r, "2-1", BOS_HUB_USB2_HALF_CONTAINER);
    write_bos(r, "3-1", BOS_HUB_SS_CONTAINER);
    let hub_port1 = write_hub_port(r, "2-1", "2-1:1.0", "2-1-port1", "configured", "");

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
    write_bos(r, "2-1.1", BOS_LAN_SS_FLOOR);
    link_device_port(r, "2-1.1", &hub_port1);

    render_scenario("ss_hub_twin_up_without_usb2_half_ss_cap", r, false);
}

/// A laptop attached as USB host (laptop-to-laptop): the partner's ID header
/// says DFP Host, and its Product VDO carries PID 0x12A8 and bcdDevice 0x0001.
#[test]
fn dfp_host_partner() {
    let root = TempRoot::new("golden-dfp_host_partner");
    let r = root.path();
    cable_port(r);
    write_typec_partner(
        r,
        "port0",
        "device",
        &[
            ("id_header", USB_HOST_CAPABLE | DFP_HOST | APPLE_VID),
            ("cert_stat", 0),
            ("product", 0x12A8_0001),
        ],
    );
    render_scenario("dfp_host_partner", r, false);
}

/// An Apple USB-C power adapter: DFP product type Power Brick, UFP undefined,
/// offering 5/9/15/20 V at 3 A.
#[test]
fn power_brick_partner() {
    let root = TempRoot::new("golden-power_brick_partner");
    let r = root.path();
    cable_port(r);
    write_typec_partner(
        r,
        "port0",
        "device",
        &[
            ("id_header", DFP_POWER_BRICK | APPLE_VID),
            ("cert_stat", 0),
            ("product", 0),
        ],
    );
    write_pd_port(
        r,
        "pd0",
        0,
        &[
            fixed(5000, 3000),
            fixed(9000, 3000),
            fixed(15_000, 3000),
            fixed(20_000, 3000),
        ],
    );
    render_scenario("power_brick_partner", r, false);
}

/// A dock with the VESA DisplayPort alt mode entered and Thunderbolt
/// advertised but not entered. The altmodes sit where the kernel puts them,
/// under the partner, so 0.12.1 shows no transport flag (FIX-08).
#[test]
fn altmode_dp_active_tb_advertised() {
    let root = TempRoot::new("golden-altmode_dp_active_tb_advertised");
    let r = root.path();
    cable_port(r);
    write_typec_partner(
        r,
        "port0",
        "device",
        &[
            ("id_header", UFP_PERIPHERAL | MODAL_OPERATION | APPLE_VID),
            ("cert_stat", 0),
            ("product", 0),
        ],
    );
    write_partner_altmode(r, "port0", 0, 0xFF01, 1, true);
    write_partner_altmode(r, "port0", 1, 0x8087, 1, false);
    render_scenario("altmode_dp_active_tb_advertised", r, false);
}

/// A USB-C dock or adapter that keeps USB 3 data next to DisplayPort, so it
/// picks pin assignment D: two DisplayPort lanes, the other two SuperSpeed
/// pairs stay with USB (LINK-09).
#[test]
fn dp_altmode_pin_d_two_lanes() {
    let root = TempRoot::new("golden-dp_altmode_pin_d_two_lanes");
    let r = root.path();
    cable_port(r);
    write_typec_partner(
        r,
        "port0",
        "device",
        &[
            ("id_header", UFP_PERIPHERAL | MODAL_OPERATION | APPLE_VID),
            ("cert_stat", 0),
            ("product", 0),
        ],
    );
    write_partner_altmode(r, "port0", 0, 0xFF01, 1, true);
    write_partner_dp(r, "port0", 0, "C [D]", "USB [source] sink", Some("1"));
    render_scenario("dp_altmode_pin_d_two_lanes", r, false);
}

/// The kernel ABI lets a pin assignment be chosen before the connector is
/// configured: the DisplayPort altmode is entered and pin C is bracketed,
/// but `configuration` still reads `[USB]`, so no lane count shows (the
/// bracketed pin alone is not enough).
#[test]
fn dp_altmode_pin_unconfigured() {
    let root = TempRoot::new("golden-dp_altmode_pin_unconfigured");
    let r = root.path();
    cable_port(r);
    write_typec_partner(
        r,
        "port0",
        "device",
        &[
            ("id_header", UFP_PERIPHERAL | MODAL_OPERATION | APPLE_VID),
            ("cert_stat", 0),
            ("product", 0),
        ],
    );
    write_partner_altmode(r, "port0", 0, 0xFF01, 1, true);
    write_partner_dp(r, "port0", 0, "[C] D", "[USB] source sink", None);
    render_scenario("dp_altmode_pin_unconfigured", r, false);
}

/// A malicious USB device whose descriptor strings carry an OSC title escape,
/// a clear-screen plus forged row, a C1 CSI and bidi overrides. The Type-C
/// partner has no identity, so the port subtitle comes from these strings.
#[test]
fn hostile_strings() {
    let root = TempRoot::new("golden-hostile_strings");
    let r = root.path();
    UsbDeviceFixture {
        bus_port: "usb1",
        vendor: 0x1D6B,
        product: 0x0002,
        product_name: "xHCI Host Controller",
        manufacturer: "Linux xhci-hcd",
        serial: "0000:00:14.0",
        speed_mbps: 480,
        max_power_ma: 0,
        version: " 2.00",
        device_class: 0x09,
        bus_num: 1,
        dev_num: 1,
        removable: "unknown",
        interfaces: HUB_IFACE,
    }
    .write(r);
    UsbDeviceFixture {
        bus_port: "1-1",
        vendor: 0x05AC,
        product: 0x1234,
        // C1 is written as valid UTF-8 (U+009B) because the reader decodes
        // attributes with `read_to_string`.
        product_name: "Evil\u{1b}]0;pwned\u{7}Cable\u{202E}gpj.exe",
        manufacturer: "ACME\u{1b}[2J\r\nFAKE ROW\u{9b}31m",
        serial: "SN\u{2066}123",
        speed_mbps: 480,
        max_power_ma: 100,
        version: " 2.00",
        device_class: 0x00,
        bus_num: 1,
        dev_num: 2,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x03,
            sub_class: 0,
            protocol: 0,
            driver: "usbhid",
        }],
    }
    .write(r);
    cable_port(r);
    write_typec_partner(r, "port0", "device", &[]);
    link_partner_usb(r, "port0", "1-1");
    render_scenario("hostile_strings", r, true);
}

// ---- USB network adapters (Phase 6, NET-01) ---------------------------------

/// An RTL8156 2.5 GbE adapter (`0bda:8156`, `r8152`) at `bus_port` that
/// negotiated `speed_mbps` and advertises SuperSpeed in its BOS.
fn rtl8156_adapter(r: &Path, bus_port: &str, bus: u32, speed_mbps: u32) {
    UsbDeviceFixture {
        bus_port,
        vendor: 0x0BDA,
        product: 0x8156,
        product_name: "USB 10/100/1G/2.5G LAN",
        manufacturer: "Realtek",
        serial: "",
        speed_mbps,
        max_power_ma: 288,
        version: " 3.20",
        device_class: 0x00,
        bus_num: bus,
        dev_num: 2,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0xFF,
            sub_class: 0xFF,
            protocol: 0,
            driver: "r8152",
        }],
    }
    .write(r);
    write_bos(r, bus_port, BOS_LAN_SUPERSPEED);
}

/// The roadmap case: a 2.5 GbE RTL8156 adapter in a USB 2.0-only port
/// linked at 480 Mbps while its Ethernet side came up at 2.5 Gbps. The USB
/// link limits throughput (`usb_link_limits`, culprit unknown).
#[test]
fn net_2g5_on_usb2_port() {
    let root = TempRoot::new("golden-net_2g5_on_usb2_port");
    let r = root.path();
    root_hub(r, 2, 480, " 2.00", 0x0002);
    rtl8156_adapter(r, "2-1", 2, 480);
    write_usb_netdev(
        r,
        &NetdevFixture::up("enp0s20f0u1", "2500"),
        "2-1",
        "2-1:1.0",
    );
    render_scenario("net_2g5_on_usb2_port", r, false);
}

/// A 1 GbE AX88179 adapter on a 5 Gbps USB link with a gigabit Ethernet
/// link: the USB link has headroom, so facts only and no verdict.
#[test]
fn net_1g_on_5g_link() {
    let root = TempRoot::new("golden-net_1g_on_5g_link");
    let r = root.path();
    root_hub(r, 3, 5000, " 3.10", 0x0003);
    UsbDeviceFixture {
        bus_port: "3-1",
        vendor: 0x0B95,
        product: 0x1790,
        product_name: "AX88179A",
        manufacturer: "ASIX",
        serial: "",
        speed_mbps: 5000,
        max_power_ma: 248,
        version: " 3.20",
        device_class: 0xFF,
        bus_num: 3,
        dev_num: 2,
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
    write_usb_netdev(
        r,
        &NetdevFixture::up("enp0s20f0u3", "1000"),
        "3-1",
        "3-1:1.0",
    );
    render_scenario("net_1g_on_5g_link", r, false);
}

/// The 2.5 GbE adapter on a 5 Gbps link with no cable in its RJ45 port:
/// the kernel reports `speed` -1, `duplex` unknown, `carrier` 0 and
/// `operstate` down. The interface shows, with no speed, no duplex and no
/// verdict.
#[test]
fn net_link_down() {
    let root = TempRoot::new("golden-net_link_down");
    let r = root.path();
    root_hub(r, 3, 5000, " 3.10", 0x0003);
    rtl8156_adapter(r, "3-1", 3, 5000);
    let f = NetdevFixture {
        ifname: "enp0s20f0u3",
        net_type: 1,
        speed: Some("-1"),
        duplex: Some("unknown"),
        carrier: Some("0"),
        operstate: Some("down"),
        rx_errors: Some("0"),
        tx_errors: Some("0"),
    };
    write_usb_netdev(r, &f, "3-1", "3-1:1.0");
    render_scenario("net_link_down", r, false);
}

/// A USB Wi-Fi dongle (RTL8811CU on `rtw88_8821cu`): its netdev is type 1
/// and hangs off a USB interface, but its `wireless/` directory marks it
/// Wi-Fi, so no network facts appear.
#[test]
fn net_wireless_dongle() {
    let root = TempRoot::new("golden-net_wireless_dongle");
    let r = root.path();
    root_hub(r, 2, 480, " 2.00", 0x0002);
    UsbDeviceFixture {
        bus_port: "2-1",
        vendor: 0x0BDA,
        product: 0xC811,
        product_name: "802.11ac NIC",
        manufacturer: "Realtek",
        serial: "",
        speed_mbps: 480,
        max_power_ma: 500,
        version: " 2.00",
        device_class: 0x00,
        bus_num: 2,
        dev_num: 2,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0xFF,
            sub_class: 0xFF,
            protocol: 0xFF,
            driver: "rtw88_8821cu",
        }],
    }
    .write(r);
    let f = NetdevFixture {
        ifname: "wlp0s20f0u1",
        net_type: 1,
        speed: None,
        duplex: None,
        carrier: Some("1"),
        operstate: Some("up"),
        rx_errors: Some("0"),
        tx_errors: Some("0"),
    };
    write_wireless_usb_netdev(r, &f, "2-1", "2-1:1.0");
    render_scenario("net_wireless_dongle", r, false);
}

/// A desktop's onboard PCIe NIC (`enp38s0` on igb) at 1 Gbps next to an
/// ordinary USB mouse: the PCIe NIC is not USB, so no network facts appear
/// anywhere.
#[test]
fn net_pcie_nic() {
    let root = TempRoot::new("golden-net_pcie_nic");
    let r = root.path();
    root_hub(r, 1, 480, " 2.00", 0x0002);
    UsbDeviceFixture {
        bus_port: "1-1",
        vendor: 0x046D,
        product: 0xC077,
        product_name: "USB Optical Mouse",
        manufacturer: "Logitech",
        serial: "",
        speed_mbps: 12,
        max_power_ma: 100,
        version: " 2.00",
        device_class: 0x00,
        bus_num: 1,
        dev_num: 2,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x03,
            sub_class: 0x01,
            protocol: 0x02,
            driver: "usbhid",
        }],
    }
    .write(r);
    write_pci_netdev(r, &NetdevFixture::up("enp38s0", "1000"), "0000:26:00.0");
    render_scenario("net_pcie_nic", r, false);
}

/// The SuperSpeed AX88179A adapter behind a USB 2.0 hub at 480 Mbps with a
/// gigabit Ethernet link: the hub holds the USB link below the Ethernet
/// link, so `usb_link_limits` names the hub (`limiting_hub_id` `usb:2-1`).
#[test]
fn net_behind_usb2_hub() {
    let root = TempRoot::new("golden-net_behind_usb2_hub");
    let r = root.path();
    write_adapter_behind_usb2_hub(r, BOS_LAN_SUPERSPEED, true);
    write_usb_netdev(
        r,
        &NetdevFixture::up("enp0s20f0u1u1", "1000"),
        "2-1.1",
        "2-1.1:1.0",
    );
    render_scenario("net_behind_usb2_hub", r, false);
}

/// A desktop with one USB keyboard and a Samsung LS34A650U ultrawide on
/// HDMI (DISP-02): the monitor is its own display entry after the USB tree.
/// The laptop's internal eDP panel and a disconnected DP connector are not
/// listed, nor are the card node, the render node and the `version` file.
#[test]
fn display_hdmi_monitor() {
    let root = TempRoot::new("golden-display_hdmi_monitor");
    let r = root.path();
    root_hub(r, 1, 480, " 2.00", 0x0002);
    UsbDeviceFixture {
        bus_port: "1-1",
        vendor: 0x046D,
        product: 0xC31C,
        product_name: "USB Keyboard",
        manufacturer: "Logitech",
        serial: "",
        speed_mbps: 12,
        max_power_ma: 90,
        version: " 1.10",
        device_class: 0x00,
        bus_num: 1,
        dev_num: 2,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x03,
            sub_class: 1,
            protocol: 1,
            driver: "usbhid",
        }],
    }
    .write(r);
    fs::create_dir_all(r.join("class/drm/card1")).unwrap();
    fs::create_dir_all(r.join("class/drm/renderD128")).unwrap();
    fs::write(r.join("class/drm/version"), "drm 1.1.0 20060810\n").unwrap();
    let edid = samsung_edid();
    write_drm_connector(r, "card1-HDMI-A-1", "connected", Some(&edid), Some(129));
    write_drm_connector(r, "card1-eDP-1", "connected", Some(&edid), Some(95));
    write_drm_connector(r, "card1-DP-1", "disconnected", None, Some(110));
    render_scenario("display_hdmi_monitor", r, false);
}

/// A USB-C monitor (or a USB-C to DisplayPort adapter) on a laptop whose
/// firmware pairs the DRM connector with its Type-C port: the kernel's
/// `typec_connector` link joins `card0-DP-1` to `port0`, whose DisplayPort
/// altmode runs pin assignment C on all four lanes (DISP-02, D-10a).
#[test]
fn display_dp_altmode_via_typec_link() {
    let root = TempRoot::new("golden-display_dp_altmode_via_typec_link");
    let r = root.path();
    cable_port(r);
    write_typec_partner(
        r,
        "port0",
        "device",
        &[
            ("id_header", UFP_PERIPHERAL | MODAL_OPERATION | APPLE_VID),
            ("cert_stat", 0),
            ("product", 0),
        ],
    );
    write_partner_altmode(r, "port0", 0, 0xFF01, 1, true);
    write_partner_dp(r, "port0", 0, "[C] D E", "USB [source] sink", Some("1"));
    let edid = samsung_edid();
    write_drm_connector(r, "card0-DP-1", "connected", Some(&edid), Some(98));
    link_drm_typec(r, "card0-DP-1", "port0");
    render_scenario("display_dp_altmode_via_typec_link", r, false);
}
