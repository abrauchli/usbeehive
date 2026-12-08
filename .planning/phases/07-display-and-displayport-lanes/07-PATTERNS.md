# Phase 7: Display and DisplayPort lanes - Pattern Map

**Mapped:** 2026-12-07
**Files analyzed:** 30 (new + modified; the edit points are in 07-RESEARCH.md "Repo seams" #1-#26, not repeated here)
**Analogs found:** 26 / 30 (the `src/edid/*` port has no in-repo analog; its source is upstream Swift)

All analog paths are git-tracked (checked with `git ls-files`).

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match |
|---|---|---|---|---|
| `src/sysfs/drm.rs` (new) | sysfs reader | file-I/O | `src/sysfs/thunderbolt.rs` | exact |
| `src/sysfs/kms.rs` (new, `cfg(feature="drm")`) | ioctl reader | request-response (unsafe) | `src/watch.rs` (the only `#![allow(unsafe_code)]` module) | partial |
| `src/display.rs` (new, pure) | model + join + `summaries()` | transform | `src/summary/typec.rs` builders, `src/topology.rs` | role-match |
| `src/edid/*.rs` (new, 10 files) | parser | transform | none in repo; upstream `whatcable` Swift + 07-RESEARCH Pattern 1 | none |
| `src/dbus/v6/display.rs` (new) | Devices6 section builder | transform | `src/dbus/v6/kernel.rs` | exact |
| `src/dbus/v6.rs` | registry | config | itself (`SECTION_BUILDERS`, `FEATURES`, `category_token`) | - |
| `src/verdict.rs` | verdict producer | transform | `hub_power` (lines 492-531) / `data_rate` (420-433) | exact |
| `src/typec.rs` `TypeCAltMode` | model | - | itself (lines 33-43) | - |
| `src/sysfs/typec.rs` `read_altmodes` | sysfs reader | file-I/O | itself (lines 225-262) | - |
| `src/summary/typec.rs` | summary builder | transform | its transport-flags block (lines 194-216) | - |
| `src/summary/mod.rs` | model (`Category`, `DeviceSummary`) | - | itself | - |
| `src/sysfs/manager.rs` | manager | batch refresh | `refresh()` lines 409-421 | - |
| `src/sysfs/reader.rs` | dir helper | - | `thunderbolt_dir()` (line 86) | exact |
| `src/sysfs/capture.rs` | capture whitelist | file-I/O | `typec()` lines 427-450 | - |
| `src/dbus/v6/topology.rs`, `identity.rs`, `typec.rs` | section builders | transform | themselves | - |
| `src/dbus/v5.rs`, `src/dbus/emit.rs` | Devices5 filter | request-response | themselves (seams #18, #19) | - |
| `src/output.rs` | CLI render | transform | `property_label` + charging verdict line | - |
| `src/bin/usbeehived.rs` | config | - | `DAEMON_SUBSYSTEMS` line 49 | - |
| `tests/fixture_builder.rs` | test helper | file-I/O | `write_partner_altmode` (329-344), `link_partner_pd` (366-376) | exact |
| `tests/golden.rs` | golden scenario | test | `altmode_dp_active_tb_advertised` (972-989), `SCENARIOS` (85-106) | exact |
| `tests/dbus_v6_interface.rs` | test (Devices5 exclusion) | test | existing tests in file | role-match |
| `Cargo.toml`, `.github/workflows/ci.yml`, `AGENTS.md`, `CHANGELOG.md`, `README.md`, `THIRD_PARTY_NOTICES.md` | config/docs | - | `watch = ["dep:udev", "dep:libc", "sysfs"]` (Cargo.toml:54) | - |

## Pattern Assignments

### `src/sysfs/drm.rs` (sysfs reader) - analog `src/sysfs/thunderbolt.rs`

Module doc + imports + `impl Sysfs` entry point (lines 1-16):
```rust
//! Thunderbolt / USB4 router enumeration from `/sys/bus/thunderbolt/devices/`.
use std::path::{Path, PathBuf};
use crate::thunderbolt::ThunderboltRouter;
use super::reader::{self, Sysfs};

impl Sysfs {
    /// ... Empty `Vec` when the subsystem isn't loaded.
    pub fn thunderbolt_routers(&self) -> Vec<ThunderboltRouter> {
        enumerate_in(&self.thunderbolt_dir())
    }
}
```
Enumerate + name filter + sort (lines 54-75): `path_exists` guard, `reader::subdirs`, skip names without `-`, sort by name, `filter_map(from_sysfs)`. Copy this split: `drm_connectors()` -> `enumerate_in(&self.drm_dir())` -> per-dir `from_sysfs(path, name) -> Option<DrmConnector>` returning `None` for `renderD*`, `version`, eDP/LVDS/DSI/Writeback/Virtual, and `status != "connected"`. Body per 07-RESEARCH "sysfs reader" example (`read_attr`, `read_int`, `read_bytes`, `resolve_link(dir.join("typec_connector"))`), `live: LiveMode::NotLive` (manager overwrites).

Tests (lines 77-146): in-module `TmpDir` from `super::super::reader::tempdir_lite::TmpDir::new("...")`, a local `write_file` helper, one test for the missing dir (`enumerate_in(Path::new("/no/such/usbeehive/path")).is_empty()`), one per skip rule.

Dir helper in `src/sysfs/reader.rs` next to line 86: `pub fn drm_dir(&self) -> PathBuf { self.root.join("class/drm") }` with a one-line doc. Register in `src/sysfs/mod.rs`: `pub mod drm;` and `#[cfg(feature = "drm")] mod kms;`.

### `src/sysfs/kms.rs` (unsafe ioctls) - analog `src/watch.rs`

Only module allowed unsafe; `src/lib.rs:51` is `#![deny(unsafe_code)]`, `src/watch.rs:74` overrides:
```rust
#![allow(unsafe_code)]

use std::io;
use std::os::fd::{AsRawFd, RawFd};
```
Feature line to copy (Cargo.toml:54): `watch = ["dep:udev", "dep:libc", "sysfs"]` -> `drm = ["dep:libc", "sysfs"]`; raise `libc` at Cargo.toml:40 to `0.2.172` (D-12a). Struct layouts, `_IOWR`, DROP_MASTER, `count_modes = 1`: 07-RESEARCH "KMS ioctls" (lines 335-408). Unit tests: struct sizes and `live_from_modeinfo` (run under `cargo test --features drm`, seam #26).

### `src/dbus/v6/display.rs` (section builder) - analog `src/dbus/v6/kernel.rs`

Shape (lines 1-29): module doc naming the spec rows, then:
```rust
use super::{put, SectionMap};
use crate::summary::{BuildContext, DeviceSummary};

/// Build the `kernel` section of `s`: USB device and hub entries.
pub(super) fn kernel(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let dev = s.usb_device.as_ref()?;
    ...
    let mut map = SectionMap::new();
    put(&mut map, "quirks", quirks);
    Some(("kernel", map))
}
```
Copy as `pub(super) fn display(...)` with `let d = s.display.as_ref()?;`. Optional keys only when `Some` (absent -> no key). `max_refresh_hz` / `live_refresh_hz` are `f64` (`d`). Token fn pattern for `live_mode_status` (table 4.35 + `not_live`) and `connector_type`: copy `quirk_token` (lines 34-64): `match` to `&'static str`, unmapped -> `"unknown"`.
Tests (lines 66-116): build a `DeviceSummary` literal, call the builder with `&BuildContext::default()`, assert section name and `map["key"]`, plus "a Type-C port has no section" (`assert!(display(&port, &BuildContext::default()).is_none())`).

### `src/dbus/v6.rs` registry lines (lines 114-155)

```rust
pub(crate) const SECTION_BUILDERS: &[SectionBuilder] = &[
    identity::identity, link::link, topology::topology, power::power,
    typec::typec, cable::cable, trust::trust, kernel::kernel,
    // + display::display
];
pub const FEATURES: &[&str] = &[
    "identity", "link", "topology", "power", "typec", "cable", "trust", "kernel",
    "verdicts", "verdict:charging", "verdict:data_rate", "verdict:hub_power",
    // + "display" (after "kernel", before "verdicts") and "verdict:display" (last)
];
fn category_token(c: Category) -> &'static str {
    match c { Category::UsbDevice => "usb_device", Category::TypeCPort => "typec_port",
              Category::Hub => "hub" /* + Category::Display => "display" */ }
}
```
Also `mod display;` beside the other section mods; update the two pinned tests (`features_list_the_phase_3_sections_and_families` incl. `SECTION_BUILDERS.len()` at ~line 453, and `tests/dbus_v6_interface.rs:1087-1114`).

### `src/verdict.rs` producer - analog `hub_power` (lines 488-531)

`Family::Display` already exists (lines 44, 61, 74). Copy the direct-`VerdictRef` style of `hub_power` (no `Verdict` trait impl needed since `DisplayInfo` is not a diagnostic type):
```rust
/// `hub_power` producer (spec 7.2): ...
fn hub_power(s: &DeviceSummary) -> Option<VerdictRef> {
    let dev = s.usb_device.as_ref()?;
    ...
    let (code, severity, culprit, summary, detail) = if committed <= budget {
        ("within_budget", Severity::Info, Culprit::None, format!(...), String::new())
    } else {
        ("over_budget", Severity::Notice, Culprit::Hub, format!(...), "...".to_string())
    };
    Some(VerdictRef { family: Family::HubPower, code, severity, culprit, summary, detail,
        facts: vec![("budget_ma".to_string(), FactValue::UInt(budget)), ...] })
}
```
Registry line (390): `const PRODUCERS: ... = &[charging, data_rate, hub_power];` -> append `display`. `fine` uses `Severity::Info` (D-13a; `Severity::Fine` is filtered out at line 541). Unknown facts omitted, like `known_uint` (lines 413-417); floats as `FactValue::Float`. Thresholds/text: 07-RESEARCH "Verdict producer" (557-584). Tests: copy `hub_power_within_budget` / `_over_budget` (lines 986-1011) with literal `DisplayInfo`s for each code, plus a "no display verdict text contains `cable`" test (Pitfall 11).

If the typed-value route is preferred instead, the trait to implement is `pub trait Verdict { family, code, severity, culprit }` (lines 259-268), as `DataRateAssessment` does (270-) and then `envelope(v, summary, detail, facts)` (394-409).

### `src/sysfs/typec.rs` `read_altmodes` (lines 225-262)

Insert after `active` is read, before the push, for `svid == 0xFF01`:
```rust
let active = reader::read_attr(sub.join("active"))
    .map(|s| matches!(s.as_str(), "yes" | "1"))
    .unwrap_or(false);
// + let dp = sub.join("displayport");
// + dp_pin_assignment: reader::read_bracketed(dp.join("pin_assignment")).map(|b| b.selected)
// + dp_configuration:  reader::read_bracketed(dp.join("configuration")).map(|b| b.selected)
indexed.push((tail.parse().unwrap_or(u64::MAX), TypeCAltMode { svid: (svid & 0xFFFF) as u16, mode, active }));
```
New `TypeCAltMode` fields carry `#[serde(default, skip_serializing_if = "Option::is_none")]` (seam #3); fix struct literals listed in seam #3.

### `src/summary/typec.rs` lanes (transport-flags block, lines 194-216)

Append after the `for (svid, active_key, advertised_key) in flags { ... }` loop, inside `if let Some(partner) = &port.partner`, using the same `s.properties.push((key.into(), value.into()))` form:
```rust
if modes.any(|a| a.active) {
    s.properties.push((active_key.into(), "true".into()));
}
```
-> `transport.dp_lanes` (`"4"`/`"2"`) and `transport.dp_pin_assignment` (lowercase `"c"`) only from the active DP mode via `TypeCAltMode::dp_lanes()` (D-02a: active and configuration != `USB`).

### `src/sysfs/manager.rs` `refresh()` (lines 409-421)

```rust
pub fn refresh(&mut self) {
    let usb_devices = self.sysfs.usb_devices();
    let typec_ports = self.sysfs.typec_ports();
    let pd_ports = self.sysfs.pd_ports();
    let thunderbolt_routers = self.sysfs.thunderbolt_routers();
    let summaries =
        build_summaries(&usb_devices, &typec_ports, &pd_ports, &thunderbolt_routers);
    self.snapshot = Snapshot { usb_devices, typec_ports, pd_ports, thunderbolt_routers, summaries };
}
```
Add `let mut displays = self.sysfs.drm_connectors();`, set `live` per 07-RESEARCH Pattern 3 (root check before the feature), `let mut summaries` + `summaries.extend(crate::display::summaries(&displays, &typec_ports));`, add `displays` to `Snapshot` (struct lines 16-29 and the test literals listed in seam #8). `build_summaries` signature unchanged (D-09).

### `src/dbus/v6/topology.rs` display branch (lines 28-39)

Copy the early-return shape used for Type-C ports:
```rust
let mut map = SectionMap::new();
if let Some(port) = &s.typec_port {
    if let Some(dev) = ctx.topology.and_then(|t| t.usb_for_typec(port)) {
        put(&mut map, "usb_device_id", format!("usb:{}", dev.bus_port));
    }
    return Some(("topology", map));
}
```
-> `if let Some(d) = &s.display { let via = d.typec_port_id.as_ref()?; put(&mut map, "via", via.clone()); return Some(("topology", map)); }`

### `src/sysfs/capture.rs` whitelist (`typec()`, lines 427-450)

```rust
EntryKind::Dir => {
    if e.name == "identity" || is_altmode_child(name, &e.name) {
        self.files(&e.path, &child, &[])?;
    } else if is_bus_port_name(&e.name) {
        self.mkdir(&child)?;
    }
}
```
Inside the altmode branch, additionally copy the `displayport/` subdir's files: `let dp = e.path.join("displayport"); if reader::path_exists(&dp) { self.files(&dp, &child.join("displayport"), &[])?; }` (only `pin_assignment`, `configuration`, `hpd` matter; `files` copies plain files). `class/drm` stays uncaptured. Round-trip test in `tests/capture.rs`.

### `tests/fixture_builder.rs` helpers - analog `write_partner_altmode` (329-344), `link_partner_pd` (366-376)

```rust
pub fn write_partner_altmode(root: &Path, port_name: &str, index: u32, svid: u16, mode: u32, active: bool) {
    let dir = root.join("class/typec").join(format!("{port_name}-partner"))
        .join(format!("{port_name}-partner.{index}"));
    write_attr(&dir, "svid", &format!("{svid:04x}"));
    write_attr(&dir, "mode", &mode.to_string());
    write_attr(&dir, "active", if active { "yes" } else { "no" });
}
```
New helpers (seam #23), same doc style (state the kernel layout):
- `write_partner_dp(root, port, idx, pin: &str /* "C D [E]" */, conf: &str /* "USB [sink] source" */)` writing `<port>-partner.<idx>/displayport/{pin_assignment,configuration}` via `write_attr`.
- `write_drm_connector(root, name /* card1-DP-1 */, status, edid: Option<&[u8]>, connector_id)`: dir `class/drm/<name>`, `write_attr` for text, `fs::write` for `edid` bytes.
- `link_drm_typec(root, connector, port)`: copy `link_partner_pd`'s `std::os::unix::fs::symlink(relative_target, dir.join("typec_connector"))`.

### `tests/golden.rs` scenario - analog `altmode_dp_active_tb_advertised` (972-989)

```rust
#[test]
fn altmode_dp_active_tb_advertised() {
    let root = TempRoot::new("golden-altmode_dp_active_tb_advertised");
    let r = root.path();
    cable_port(r);
    write_typec_partner(r, "port0", "device", &[("id_header", UFP_PERIPHERAL | MODAL_OPERATION | APPLE_VID), ("cert_stat", 0), ("product", 0)]);
    write_partner_altmode(r, "port0", 0, 0xFF01, 1, true);
    write_partner_altmode(r, "port0", 1, 0x8087, 1, false);
    render_scenario("altmode_dp_active_tb_advertised", r, false);
}
```
Add the name to `SCENARIOS` (lines 85-106; `every_golden_file_belongs_to_a_scenario` enforces it). Candidate scenarios: DP pin D 2-lane + linked display (`typec_connector`), display without a Type-C join (HDMI), heuristic join. Generate with `USBEEHIVE_UPDATE_GOLDEN=1`; replay shows `not_live` / `unknown_mode` regardless of the `drm` feature. The EDID fixture comes from `tests/fixtures/edid/` (zeroed serial, fixed checksum, D-06).

## Shared Patterns

- **Absent vs unknown:** absent fact -> no key/property; unmapped value -> `"unknown"` token (`quirk_token` fallback, `known_uint`). Applies to `display.rs`, `v6/display.rs`, `v6/typec.rs` DP keys, verdict facts.
- **Summary carries machine keys, `output.rs` owns English:** properties are `(key, value)` string pairs (`s.properties.push(...)`); labels live in `output.rs::property_label`.
- **Docs:** every `pub` item needs a doc comment (`missing_docs`); module docs cite the spec section/rows like `kernel.rs`.
- **Sysfs reading:** only through `reader::*` (`read_attr`, `read_int`, `read_bytes`, `read_bracketed`, `resolve_link`, `subdirs`, `path_exists`); never `canonicalize` or ad hoc bracket splits.
- **Hand-rolled test temp dirs:** unit tests use `reader::tempdir_lite::TmpDir`, integration tests `fixture_builder::TempRoot`; no new dev-dependencies (random-input EDID tests use an in-test xorshift).
- **Devices5 frozen:** filter `Category::Display` / `drm:` ids at the seams #18-#19; never edit `tests/dbus_interface.rs` or Devices5 doc comments.

## No Analog Found

| File | Role | Data Flow | Reason |
|---|---|---|---|
| `src/edid/{mod,mode,base_block,cta,displayid,displayid_timing,established,formulas,tables,walker}.rs` | parser | transform | No binary-format parser of this kind except `src/bos.rs`/`src/pd.rs` (bit decoders, useful only for doc/test style). Port upstream Swift per 07-RESEARCH Pattern 1 and "Upstream Port Map"; attribution header in every file |
| `THIRD_PARTY_NOTICES.md` | docs | - | New file; copy form from upstream whatcable's `THIRD_PARTY_NOTICES.md` |
| `tests/fixtures/edid/*.bin` | fixture | - | First binary fixture; produce from host EDID with serial zeroed |

## Metadata

**Analog search scope:** `src/sysfs/`, `src/dbus/v6/`, `src/verdict.rs`, `src/summary/typec.rs`, `src/watch.rs`, `tests/fixture_builder.rs`, `tests/golden.rs`
**Files scanned:** 14
**Pattern extraction date:** 2026-12-07
