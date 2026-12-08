# Phase 9: Output polish and release - Pattern Map

**Mapped:** 2026-12-07
**Files analyzed:** 22 (4 new, 18 modified)
**Analogs found:** 21 / 22

RESEARCH.md already pins most line numbers for modified files (F1-F8). This map adds the copyable analogs for the new files and the seams they plug into. All paths below are git-tracked.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|---|---|---|---|---|
| `src/sources.rs` (NEW) | model/utility (pure) | transform | `src/battery.rs` `BatteryStatus::wire_token` (enum→token) + `src/dbus/v6/battery.rs` (per-fact presence guards) | role-match |
| `src/report.rs` (NEW) | utility (pure) | transform | `src/output.rs` `term()` (33-57) and `print_text_iter`; upstream `~/projects/oss/whatcable/Sources/WhatCableCore/CableReport.swift` (external) | partial |
| `src/dbus/v6/sources.rs` (NEW) | D-Bus section builder | transform | `src/dbus/v6/battery.rs` | exact |
| `.github/ISSUE_TEMPLATE/cable-report.yml` (NEW) | config | static | upstream `~/projects/oss/whatcable/.github/ISSUE_TEMPLATE/cable-report.yml` (other repo) | partial (drop `render:`, id `report`) |
| `src/text.rs` (NEW, optional) | utility | transform | `src/output.rs:26-57` `term()` (move verbatim) | exact |
| `src/lib.rs` | module root | - | `src/lib.rs:53-75` `pub mod …;` list (always-compiled, alphabetical) | exact |
| `src/dbus/v6.rs` | registry | - | itself: `SECTION_BUILDERS` 117-129, `FEATURES` 144-168, `put` 82 | exact |
| `src/output.rs` | CLI renderer | request-response | itself: `write_property` 177, `device_json` 1031, `print_text_iter` 254/378, `print_tree` 409-447 | exact |
| `src/main.rs` | CLI dispatch | request-response | itself: `capture_sysfs` arg 49-57 + early dispatch 69-72; `WATCH_SUBSYSTEMS` 148 | exact |
| `src/watch.rs` | config const | - | `src/bin/usbeehived.rs:53` `DAEMON_SUBSYSTEMS` | exact |
| `src/bin/usbeehived.rs` | daemon | event-driven | itself :53 | exact |
| `src/battery.rs` | model | transform | `charge_end_threshold_pct` field + `battery_state` aggregation 345-388 | exact |
| `src/sysfs/battery.rs` | sysfs reader | file-I/O | line 65 `percent(dir, "charge_control_end_threshold")` | exact |
| `src/sysfs/manager.rs` | fingerprint | transform | `battery_fingerprint` 530-545 | exact |
| `src/diagnostic.rs` | rules | transform | `battery_explains` 229-233, `at_limit` 143-149, tests 862-900 | exact |
| `src/verdict.rs` | verdict mapping | transform | `code()` 367, `severity()` 384, `culprit()` 402, facts 563-580, `battery_facts` 631-648; distrust filter :545 | exact |
| `src/dbus/v6/power.rs` | section builder | transform | `verdict.rs:545` `distrusted_ucsi_reading` filter | exact |
| `src/dbus/v6/battery.rs` | section builder | transform | its own `charge_end_threshold_pct` lines 29-31 | exact |
| `src/edid/mod.rs`, `src/edid/walker.rs` | parser rule | transform | `EdidInfo::top_mode` 252-262, `walker.rs` 54-78 / 99-100 | exact |
| `src/dbus/group.rs` | pure grouping | event-driven | `location_key` 242-251, `pair_groups` 314-337 (doc + test only) | exact |
| `tests/golden.rs` (+ `tests/golden/*`, `tests/fixture_builder.rs`) | test | batch | `battery_charge_limit_reached` 630-651, `VIEWS` 152-159, CHG-04 scan 414-428 | exact |
| `tests/dbus_v6_interface.rs`, `tests/battery_scenarios.rs` `mod devices6`, `tests/cli_smoke.rs` | test | - | `features_lists_exactly_…` 1331-1366; `port_entry`/`uint`/`boolean` 1455-1490 | exact |
| `CHANGELOG.md`, `Cargo.toml`, `README.md`, `AGENTS.md`, spec | docs/config | - | CHANGELOG 0.12.1 heading :791, links :1644-1645 | exact |

## Pattern Assignments

### `src/dbus/v6/sources.rs` (section builder, transform)

**Analog:** `src/dbus/v6/battery.rs` (whole file, 42 lines + tests)

Module doc + imports (lines 1-14):
```rust
//! The Devices6 `battery` section (DBUS-V6-DESIGN-SPEC section 2.1 and the
//! `battery.*` rows of section 5): ...
use super::{put, SectionMap};
use crate::summary::{BuildContext, DeviceSummary};
```
Builder shape (lines 18-41):
```rust
pub(super) fn battery(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let b = s.battery.as_ref()?;
    let mut map = SectionMap::new();
    put(&mut map, "name", b.name.as_str());
    put(&mut map, "status", b.status.wire_token());
    if let Some(pct) = b.capacity_pct {
        put(&mut map, "capacity_pct", u32::from(pct));
    }
    ...
    Some(("battery", map))
}
```
For `sources`: iterate `crate::sources::sources_for(s)`, `put(&mut map, key, src.wire_token())`, return `None` when the map is empty (v6.rs drops empty maps anyway, `SectionBuilder` doc at v6.rs:110-111).

Tests (lines 44-60): `port_with(...)` via `DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None)` then mutate fields; `value(map, key)` helper `map[key].try_clone().unwrap().into()`.

Registration (`src/dbus/v6.rs`): add `mod sources;` beside `mod trust; mod typec; mod verdicts;` (~40-42), append `sources::sources,` after `display::display,` in `SECTION_BUILDERS` (117-129, bump the `len(), 11` test at 534-538 to 12), add `"sources",` right after `"verdicts",` in `FEATURES` (144-168), update both exact-list tests in the same commit.

---

### `src/sources.rs` (pure model, transform)

**Analog for the enum:** `src/battery.rs:120-128`
```rust
pub fn wire_token(self) -> &'static str {
    match self {
        BatteryStatus::Charging => "charging",
        BatteryStatus::Discharging => "discharging",
        BatteryStatus::NotCharging => "not_charging",
        BatteryStatus::Full => "full",
        BatteryStatus::Unknown => "unknown",
    }
}
```
Copy: `#[non_exhaustive]` `Source` enum with explicit `match` in `wire_token()` (spec 4.21 tokens) and `label()` (`token.replace('_', " ")` semantics, but a `match` per AGENTS.md "every enum through an explicit match"); `impl Display` writing `wire_token()`. Derive `Debug, Clone, Copy, PartialEq, Eq` (no `Serialize` field on `DeviceSummary` — anti-pattern).

**Analog for guards:** every Devices6 builder's own `if` (e.g. `v6/battery.rs:26-31`, `v6/power.rs:32-56`, `v6/cable.rs`, `v6/network.rs`, `v6/display.rs`). `sources_for` must mirror each guard exactly; skeleton in RESEARCH.md "Code Examples". Distrust: `crate::summary::distrusted_ucsi_reading(s).is_none()` (pattern from `verdict.rs:545`):
```rust
.filter(|_| crate::summary::distrusted_ucsi_reading(s).is_none())
```
Register in `src/lib.rs` among the always-compiled `pub mod` list (53-75), alphabetical: `pub mod report;` after `pub mod power;`, `pub mod sources;` after `pub mod summary;`? (alphabetically `sources` < `summary`, place before it). Crate has `#![warn(missing_docs)]`: doc every pub item; no intra-doc links to private items (Pitfall 7).

---

### `src/report.rs` (pure utility, transform)

**Analog for terminal escaping:** `src/output.rs:26-57` `term()` — move into lib as `pub fn escape_controls(&str) -> Cow<str>` (new `src/text.rs` or inside `report.rs`), keep `output.rs` calling it; goldens stay byte-identical. Excerpt:
```rust
fn term(s: &str) -> Cow<'_, str> {
    fn needs_escape(c: char) -> bool {
        matches!(c as u32, 0x00..=0x1F | 0x7F..=0x9F | 0x061C
            | 0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069)
    }
    if !s.chars().any(needs_escape) { return Cow::Borrowed(s); }
    ... out.push_str(&format!("\\u{{{:X}}}", c as u32)); ...
}
```
Move its unit tests (`output.rs:1632` `term_escapes_upstream_ranges`, `:1653` `term_leaves_clean_and_emoji_strings`) with it.

**Content shape:** upstream `CableReport.swift` (external, read-only reference): sections "Cable e-marker fingerprint" table, "Raw VDOs" (`0x%08X`), "Environment". Helpers `pct()` and `fence_for()` verbatim from RESEARCH.md "Code Examples". Data sources: `dev.typec_port`, `TrustReport::state_sentence`/`flags`, `power_delivery.source_capabilities`, `dev.verdicts()`, `sources_for`. Never touch `UsbDevice.serial`, `bos.container_id_string()`, TB `unique_id`/`key`, raw attribute maps.

URL: `concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new?template=cable-report.yml")` + `&title=` + `&report=` (D-22: not `body=`, no `labels=`), cap 7500.

---

### `src/main.rs` (CLI dispatch)

**Analog:** `capture_sysfs` arg + early dispatch (lines 49-57, 69-72):
```rust
#[arg(
    long,
    value_name = "DIR",
    conflicts_with_all = ["watch", "json", "list", "tree", "raw"]
)]
capture_sysfs: Option<PathBuf>,
```
```rust
if let Some(dir) = cli.capture_sysfs.as_deref() {
    run_capture(&sysfs, dir);
    return Ok(());
}
```
For `--report`: `#[arg(long, conflicts_with_all = ["json", "list", "tree", "watch", "raw", "capture_sysfs"])] report: bool`; dispatch after `mgr.refresh();` (line 85) before the json/list/tree branch, using `let mut out = stdout.lock();` as lines 86-88. Doc comment on the field is the `--help` text (style of lines 24-47).

F3: replace `const WATCH_SUBSYSTEMS: &[&str] = &["usb", "typec", "power_supply"];` (148, used at 169 `.iter().map(|s| s.to_string())`) with `usbeehive::watch::HOTPLUG_SUBSYSTEMS`; same in `src/bin/usbeehived.rs:53`.

---

### `src/output.rs` (renderer)

- `write_property` (177): add trailing `Option<Source>` param; tag printed after `term(value)`, outside it, as `{DIM}[{label}]{RESET}` (see the existing `{DIM}• {RESET}` style at the flag branch). Update direct callers in tests (`render_property_string` ~1369-1375).
- `device_json` (1031): add `sources` exactly like the other inserts:
```rust
obj.insert("category".into(), Value::String(category.into()));
```
→ `if !map.is_empty() { obj.insert("sources".into(), Value::Object(...)); }` (serde_json Map is sorted, no `preserve_order`).
- F6: `print_text_iter` line 378 `writeln!(w)?;` → separator before every entry but the first; `print_tree` 409/429/435/447 gap logic per RESEARCH Pattern 7.
- F1 optional: `typec.powerSupply` block ~1195 adds `"contractTrusted"`.

---

### `src/dbus/v6/battery.rs`, `src/dbus/v6/power.rs` (F1/F2 builders)

Copy the sibling key verbatim (battery.rs 29-31):
```rust
if let Some(pct) = b.charge_end_threshold_pct {
    put(&mut map, "charge_end_threshold_pct", u32::from(pct));
}
```
→ `charge_start_threshold_pct`, type `u` (D-23). Power: `let trusted = crate::summary::distrusted_ucsi_reading(s).is_none();` gates `requested_mw`/`contract_mv`/`requested_ma`; `put(&mut map, "contract_trusted", trusted)` whenever a UCSI reading exists (bool `put` like `ac_online` at battery.rs:38-40).

### `src/battery.rs`, `src/sysfs/battery.rs`, `src/sysfs/manager.rs`, `src/diagnostic.rs`, `src/verdict.rs` (F2)

Mirror every `charge_end_threshold_pct` occurrence (`grep -n charge_end_threshold_pct src/`), with `#[serde(skip_serializing_if = "Option::is_none")]` on the new field so `model.json` goldens do not change. New `Bottleneck::ChargePaused` must be added to every exhaustive match listed in RESEARCH Pattern 3.

---

### `.github/ISSUE_TEMPLATE/cable-report.yml` (config)

No in-repo analog (`.github/` holds only `workflows/`). Reference: `~/projects/oss/whatcable/.github/ISSUE_TEMPLATE/cable-report.yml` (separate repo). Deviations: textarea `id: report`, no `render:`, keep `labels: ["cable-report"]`, inputs `cable` (required), `host`, `charger`, `device`, textarea `notes`; no `config.yml`.

---

### `tests/golden.rs` (golden scenario)

**Analog:** `battery_charge_limit_reached` (630-651):
```rust
/// A ThinkPad held at an 80 % charge threshold on a USB-C dock: ...
#[test]
fn battery_charge_limit_reached() {
    let root = TempRoot::new("golden-battery_charge_limit_reached");
    let r = root.path();
    ucsi_sink_limit(r);
    write_power_supply(r, "BAT0", &[
        ("type", "Battery"), ("status", "Not charging"),
        ("capacity", "80"), ("charge_control_end_threshold", "80"),
    ]);
    ac_online(r);
    render_scenario("battery_charge_limit_reached", r, false);
}
```
`battery_charge_paused`: capacity 78, end 80, `("charge_control_start_threshold", "75")`; add to `SCENARIOS`. `display_studio_display_5k`: hex in `tests/fixture_builder.rs` next to `samsung_edid()`.
`VIEWS` (152-159) gains `"report.md"`; render through `run_cli(root, &["--report"])`.
CHG-04 scan (414-428) narrowed per Pitfall 1: strip `"measured"` source values / `[measured]` tags before the word split; add positive check that `measured` only labels `battery.*` / `network.*_errors_count`.

## Shared Patterns

### Devices6 key publication
**Source:** `src/dbus/v6.rs:82` `pub(crate) fn put<'a>(map: &mut SectionMap, key: &str, value: impl Into<Value<'a>>)`
**Apply to:** `v6/sources.rs`, `v6/power.rs`, `v6/battery.rs`. Absent fact = no key; `u32` not `u8`; flags `true`/`false` when known.

### Enum → wire token via explicit match
**Source:** `src/battery.rs:120-128` (`BatteryStatus::wire_token`)
**Apply to:** `Source`, new `Bottleneck::ChargePaused` code mapping.

### UCSI distrust (one rule)
**Source:** `src/summary/typec.rs:642` `distrusted_ucsi_reading`, re-exported `src/summary/mod.rs:38`, used at `src/verdict.rs:545`
**Apply to:** `v6/power.rs`, `sources.rs`, optional `output.rs` JSON.

### Terminal escaping of device strings
**Source:** `src/output.rs:26-57` `term()`
**Apply to:** `output.rs` (unchanged), `report.rs` (after moving into lib).

### Golden regeneration
`USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden`, review `git diff -- tests/golden`, rerun without. One cause per commit (F6 → F7 → F1/F2 → F5 → OUT-01 → OUT-02).

## No Analog Found

| File | Role | Data Flow | Reason |
|---|---|---|---|
| `.github/ISSUE_TEMPLATE/cable-report.yml` | config | static | No issue templates in this repo; use upstream WhatCable file (other repo) plus RESEARCH Pattern 10 |

(Percent-encoding and fence helpers in `report.rs` also have no in-repo analog; use RESEARCH.md "Code Examples".)

## Metadata

**Analog search scope:** `src/`, `src/dbus/v6/`, `tests/`, `.github/`, upstream whatcable checkout (reference only)
**Files scanned:** ~12
**Pattern extraction date:** 2026-12-07
