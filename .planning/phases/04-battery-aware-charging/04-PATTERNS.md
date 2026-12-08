# Phase 4: Battery-aware charging - Pattern Map

**Mapped:** 2026-12-07
**Files analyzed:** 20 (4 new, 16 modified)
**Analogs found:** 20 / 20
**Scope note:** D-16 removes CHG-05: no `src/charger_ratings.rs`, no `charger_held_back`. D-17: Devices5 byte-identical (`charging_diag`, its strings, `changed` fingerprint, `tests/dbus_interface.rs` untouched). D-18: "charger can deliver" -> "charger offers" in CLI/Devices6 text only. D-20: add `"battery"` to `FEATURES`.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|---|---|---|---|---|
| `src/battery.rs` (NEW) | model (pure) + timing utility | transform | `src/bos.rs` `DataRateAssessment` (pure, serde) + `src/watch.rs` `Debounce` (clock-injected) | role-match |
| `src/sysfs/battery.rs` (NEW) | reader (`impl Sysfs`) | file-I/O | `src/sysfs/typec.rs` `read_ucsi_power_supply` (l.72-105) | exact |
| `src/dbus/v6/battery.rs` (NEW) | section builder | transform | `src/dbus/v6/kernel.rs` (+ `power.rs` for `Option` puts) | exact |
| `tests/battery_scenarios.rs` (NEW) | test | file-I/O fixtures | `tests/typec_pd_scenarios.rs` | exact |
| `src/diagnostic.rs` | classifier | transform | itself, `ChargingDiagnostic::evaluate` (l.60-140) | exact |
| `src/verdict.rs` | producer | transform | itself, `charging` (l.443-482), mappings l.357-382 | exact |
| `src/summary/context.rs` | context | - | itself, `BuildContext` (l.20-36) | exact |
| `src/summary/mod.rs` | model | - | `DeviceSummary::data_rate` field (l.222-231) | exact |
| `src/summary/typec.rs` | builder | transform | itself, `from_typec_port_in` struct literal (l.60-94) | exact |
| `src/summary/usb.rs` | builder | - | struct literal gets `battery: None`, `charging: None` | exact |
| `src/sysfs/manager.rs` | manager | batch refresh | itself, `refresh` (l.410-425), `build_summaries` (l.468+), `state_fingerprint_with` (l.332+) | exact |
| `src/sysfs/capture.rs` | capture | file-I/O | itself, `power_supply` (l.470) + name filter (l.312) | exact |
| `src/dbus/v6.rs` | registry | - | `SECTION_BUILDERS` (l.114), `FEATURES` (l.130), tests ~l.437-453 | exact |
| `src/dbus/state.rs` | state | event-driven | itself (`State::refresh`) | exact |
| `src/bin/usbeehived.rs` | daemon | event-driven | itself, l.49, l.156-185 | exact |
| `src/watch.rs` | watcher | event-driven | `WatcherConfig` default l.105 | exact |
| `src/main.rs` | CLI | event-driven | `run_watch` l.144-174 -> switch to `run_loop_with` (daemon l.163) | exact |
| `src/output.rs` | renderer | transform | `charging_diag` render l.256, l.716 | exact |
| `tests/fixture_builder.rs` | test helper | file-I/O | `write_ucsi_source_psy` l.259-275 | exact |
| `tests/golden.rs`, `tests/dbus_v6_interface.rs` | test | - | existing scenarios / FEATURES list test ~l.1091-1106 | exact |

## Pattern Assignments

### `src/sysfs/battery.rs` (reader, file-I/O)

**Analog:** `src/sysfs/typec.rs` l.72-105. All reads via `reader::*`; missing -> `None`:
```rust
pub(super) const UCSI_PSY_PREFIX: &str = "ucsi-source-psy-";
...
        online: reader::read_int(psy_path.join("online")).unwrap_or(0) != 0,
        voltage_now_uv: reader::read_int(psy_path.join("voltage_now")),
        charge_type: reader::read_attr(psy_path.join("charge_type")).unwrap_or_default(),
```
Bracketed attrs: `reader::read_bracketed` (`src/sysfs/reader.rs` l.190-195) returns `Option<BracketedAttr { selected, options }>`; `charge_type` (plain, "Long Life" with a space) must use `read_attr`, never `read_bracketed`. Dir list: `reader::subdirs(self.power_supply_dir())` (`reader.rs` l.81). Use the skeleton in RESEARCH.md "Reader skeleton" (lines 484-521): read `scope` first, `Device` -> `continue`, then match `type`. Register the module in `src/sysfs/mod.rs` next to `typec`/`power`.

### `src/battery.rs` (pure model + `BatteryHold`)

**Analog A (serde pure type):** `src/bos.rs` l.742-746:
```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DataRateAssessment {
```
Must build under `--no-default-features` (no `sysfs` imports); every pub item doc-commented. Token fns follow `src/dbus/v6/kernel.rs::quirk_token` (explicit `match`, `other => "unknown"`), but kernel-string -> enum `from_kernel` belongs here; normalize `Long_Life`/`Long Life`; `N/A` -> `None`.

**Analog B (clock-injected timing):** `src/watch.rs` l.222-268 `Debounce`:
```rust
/// No method reads the clock; callers pass `now`.
#[derive(Debug, Clone)]
pub struct Debounce { ... first_pending: Option<Instant>, ... }
    pub fn on_event(&mut self, now: Instant) {
        let first = *self.first_pending.get_or_insert(now);
        let trailing = now.checked_add(self.debounce);
```
`BatteryHold::observe(cond, now) -> (bool, Option<Instant>)` per RESEARCH Pattern 3 (l.348-367), `checked_add` never panics.
Register `pub mod battery;` in `src/lib.rs` among the always-on modules.

### `src/dbus/v6/battery.rs` (section builder)

**Analog:** `src/dbus/v6/kernel.rs` l.1-29 (full):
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
Optional keys: `src/dbus/v6/power.rs` l.25-51 style, `if let Some(x) = ... { put(&mut map, "key", x); }` (absent fact -> no key). `put` is `src/dbus/v6.rs` l.79. Read `s.battery` (from summary, not ctx). Keys: `name`, `status`, `capacity_pct` (u32), `charge_end_threshold_pct`, `charge_behaviour`, `charge_type`, `ac_online` (bool). Token tables 4.26-4.28 (RESEARCH l.397-400).

### `src/dbus/v6.rs` (registry)

Lines 114-123 add `battery::battery,` (and `mod battery;`); lines 130-143 add `"battery"` (D-20). Update `SECTION_BUILDERS.len()` assert `8 -> 9` (~l.453), the exact FEATURES test in this file (~l.437-450) and in `tests/dbus_v6_interface.rs` (~l.1091-1106).

### `src/diagnostic.rs` (classifier)

**Analog:** `ChargingDiagnostic::evaluate` l.67-140: struct-literal returns with `bottleneck`, `summary`, `detail`, `is_warning`:
```rust
            Some(ChargingDiagnostic {
                bottleneck: Bottleneck::CableLimit,
                summary: "Cable is limiting charging speed".into(),
                detail: format!(
                    "Cable rated for {cable_max_w}W, but charger can deliver {charger_max_w}W"
                ),
                is_warning: true,
            })
```
Add sibling `evaluate_with_battery(base, inputs)` implementing the RESEARCH Pattern 2 ladder (l.291-315) minus the CHG-05 row; structure it as an ordered rule list so `charger_held_back` slots in later (D-16). New `Bottleneck` variants: `BatteryFull`, `ChargeLimitReached`, `FirmwareChargeLimit`, `ChargingOnHold`, `NotCharging`, `OnBatteryWithCharger`. Leave `evaluate`'s strings untouched (they feed Devices5, D-17); the reworded text ("offers", no hedge) is produced in the battery-aware path. Rule constants: `at_limit = capacity >= end.saturating_sub(5)` (D-19). Unit test `device_limit_detail_carries_benign_hint` (~l.327-335) stays unless Devices5 text changes.

### `src/verdict.rs` (charging producer)

**Analog:** l.357-382 mapping matches (extend each `match self.bottleneck` arm: code, severity, culprit) and `charging` l.443-482 (`wanted` table + `known_uint`). Switch the producer source from `s.charging_diag` to the new battery-aware field. Token facts use `FactValue::Str` (see `data_rate` l.426-428 pushing `FactValue::Str`). Severities/culprits/facts from spec 7.2 (RESEARCH l.320-327). Reword `hub_power` "not a measured draw" (~l.514) for CHG-04. Remedy guard `REMEDY_WORDS` (~l.553) applies. Test helper `charging_verdict` l.824 is the model for new tests; `uint_facts` panics on Str facts, write a separate helper.

### `src/summary/context.rs`

**Analog:** itself l.20-36:
```rust
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct BuildContext<'a> {
    pub topology: Option<&'a Topology<'a>>,
}
impl<'a> BuildContext<'a> {
    pub fn with_topology(topology: &'a Topology<'a>) -> Self { ... }
}
```
Add `pub battery: Option<&'a BatteryState>`, `pub on_battery_held: bool`, and builder-style `with_battery(self, ..) -> Self`; change `with_topology` to `..Default::default()`.

### `src/summary/mod.rs` / `typec.rs` / `usb.rs`

**Analog field:** `mod.rs` l.222-231 `data_rate` (doc explains separation from `charging_diag`). New fields use `#[serde(default, skip_serializing_if = "Option::is_none")]` so all existing `model.json` goldens stay byte-identical. Struct literals: `typec.rs` l.68-94 (rename `_ctx` -> `ctx`, fill `battery: ctx.battery.cloned()` and the battery-aware diagnostic after `charging_diag` is computed) and the literal in `usb.rs` (`None`, `None`).

### `src/sysfs/manager.rs`

- `refresh` l.410-425: add `let supplies = self.sysfs.power_supplies();`, store `battery` in `Snapshot`; add `refresh_with_hold(&mut self, hold: &mut BatteryHold, now: Instant) -> Option<Instant>`; one-shot `refresh` uses `held = condition`.
- `build_summaries` l.468-477: keep public signature; add `build_summaries_with(.., battery, held)` and build ctx via `BuildContext::with_topology(&topo).with_battery(..)`.
- Fingerprint l.311-360: append battery component (`status|end|behaviour|type|ac_online`, never `capacity`) only when `include_verdict == false` (Devices6 path); Devices5 fingerprint unchanged; update the "`state_changed` subset of `changed`" doc (l.92-97).
- Test vector "charger can deliver 100W" (~l.732) stays (Devices5 text).

### `src/sysfs/capture.rs`

Name filter l.312 (`!e.name.starts_with(UCSI_PSY_PREFIX)`) becomes: keep UCSI, or any entry whose `scope` != `Device` and `type` is Battery/external supply. Reuse `power_supply` copier l.470-490 (`PSY_STRIP`, `strip_uevent_serial`). Update test `power_supply_copies_only_ucsi_source_supplies` (l.761-801) to add a battery and keep HID excluded.

### `src/bin/usbeehived.rs` + `src/dbus/state.rs`

l.49: `const DAEMON_SUBSYSTEMS: &[&str] = &["usb", "typec", "power_supply"];`. l.163-185: closure returns `(signals, state.battery_wake)` instead of `(signals, ())` (also on the `Initial` early return), and `Ok(wake)` to `run_loop_with` (generic `R` in `emit::refresh_and_send`, `src/dbus/emit.rs` l.482-486). Update the comment "the daemon requests no timer wakes yet". `State` gets `battery_hold: BatteryHold`, `battery_wake: Option<Instant>`; `State::refresh` calls `refresh_with_hold`.

### `src/main.rs` (`run_watch`) + `src/watch.rs`

`run_watch` l.144-174 uses `run_loop(Duration, |reason| ...)`; switch to `run_loop_with(WatchConfig { subsystems: [usb, typec, power_supply], .. }, ..)` like the daemon block, own a `BatteryHold`, keep the prior snapshot and repaint only on `Initial` or non-empty `diff` (Pitfall 9). `watch.rs` l.105 default `vec!["usb".into(), "typec".into()]` gains `"power_supply"`.

### `src/output.rs`

Render sites l.256 and l.716 read `dev.charging_diag`; switch to the battery-aware field (fallback to `charging_diag` when absent) and add a battery line/JSON object. Test literal l.1037 shows how to construct a diagnostic in tests.

### `tests/fixture_builder.rs`

**Analog:** l.259-275 `write_ucsi_source_psy`:
```rust
    let dir = root
        .join("class/power_supply")
        .join(format!("ucsi-source-psy-{controller}{port_index}"));
    fs::create_dir_all(&dir).unwrap();
    for (k, v) in fields {
        write_attr(&dir, k, v);
    }
    dir
```
Add `pub fn write_power_supply(root, name, fields) -> PathBuf` identically with a plain name.

### `tests/battery_scenarios.rs` / `tests/golden.rs`

Follow `tests/typec_pd_scenarios.rs` (gated on `sysfs`, `mod fixture_builder;`, `DeviceManager::with_sysfs(Sysfs::with_root(..))`, assert `mgr.snapshot()`). Fixture matrix: RESEARCH l.536. Golden: one `#[test]` fn with real-world doc comment + name in `SCENARIOS` (l.85); regenerate with `USBEEHIVE_UPDATE_GOLDEN=1`. Add a Devices5-isolation test (Pitfall 6) and the CHG-04 word test (no whole-word `delivered`/`measured` in CLI/verdict text).

## Shared Patterns

- **Sysfs access:** only `crate::sysfs::reader` (`read_attr`, `read_int`, `read_bracketed`, `subdirs`); missing -> `None`.
- **Wire tokens:** explicit `match` -> spec token, unmapped -> `"unknown"`, absent -> no key (`kernel.rs::quirk_token`); spec 4.26/4.28 map kernel `Unknown` -> `unknown`, `N/A` -> no key.
- **Facts:** `known_uint` for numbers (0 dropped), `FactValue::Str` for tokens.
- **Devices5 freeze:** never touch `charging_diag` semantics, `DEVICES5_PROPERTY_KEYS`, `tests/dbus_interface.rs`, Devices5 doc comments, or the v5 fingerprint.
- **Timing:** pure types take `now: Instant`; wakes flow out through the `run_loop_with` callback's `Ok(Option<Instant>)`.
- **Docs:** `#![warn(missing_docs)]` + rustdoc `-D warnings`: doc every pub item, no links to private items.

## No Analog Found

None. CHG-05 (`src/charger_ratings.rs`) is out of scope per D-16.

## Metadata

**Analog search scope:** `src/`, `src/sysfs/`, `src/dbus/v6/`, `src/summary/`, `tests/`
**Files scanned:** ~20
**Pattern extraction date:** 2026-12-07
