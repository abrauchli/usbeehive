#![cfg(feature = "cli")]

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
//! | `<scenario>.model.json` | in-process `serde_json::to_string_pretty(mgr.devices())`, the D-Bus `SnapshotJson` payload |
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
//! The CLI child runs with a cleared environment and a pinned
//! `USBEEHIVE_USB_IDS` (`tests/golden/usb.ids`), so no host database or
//! variable can leak into a golden. Its output is then normalized:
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
    "dfp_host_partner",
    "power_brick_partner",
    "altmode_dp_active_tb_advertised",
    "hostile_strings",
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

/// The in-process model snapshot: exactly what D-Bus `SnapshotJson` returns.
fn model_json(root: &Path) -> Vec<u8> {
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
    mgr.refresh();
    let mut s = serde_json::to_string_pretty(mgr.devices()).expect("summaries serialize");
    s.push('\n');
    s.into_bytes()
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
