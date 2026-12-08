# Phase 8: Live events - Pattern Map

**Mapped:** 2026-12-07
**Files analyzed:** 20 (4 new, 16 modified)
**Analogs found:** 20 / 20 (all paths git-tracked)

## File Classification

| File | New/Mod | Role | Data Flow | Closest Analog | Match |
|------|---------|------|-----------|----------------|-------|
| `src/dbus/group.rs` | new | pure utility | transform | `src/topology.rs` (pure index over snapshot slices) | role-match |
| `src/fault.rs` | new | pure model + stateful tracker | transform / event | `src/topology.rs` (module docs, pure), `src/dbus/state.rs` (baseline maps) | partial |
| `src/resume.rs` | new | utility (feature `watch`) | event | `src/watch.rs` `Debounce` (time-window state machine, `new(debounce, max_latency)` at :237) | role-match |
| `tests/live_events.rs` | new | integration test (`dbus`) | request-response | `tests/dbus_v6_interface.rs` | exact |
| `src/dbus/mod.rs` | mod | module root | - | itself, lines 201-210 | exact |
| `src/lib.rs` | mod | module root | - | itself, lines 53-81 (`pub mod` + `pub use`) | exact |
| `src/sysfs/manager.rs` | mod | service | CRUD/diff | itself: `SnapshotDiff` :50, `diff` :140, `DeviceManager::new/refresh` :396/:410 | exact |
| `src/usb.rs` | mod | model | - | existing `UsbDevice` Option fields | exact |
| `src/sysfs/usb.rs` | mod | sysfs reader | file-I/O | `read_port_view` :88-109 | exact |
| `src/summary/{mod,usb,typec}.rs` | mod | model/builder | transform | existing `DeviceSummary` fields | exact |
| `src/verdict.rs` | mod | producer | transform | `hub_power` :492-531, `PRODUCERS` :390 | exact |
| `src/dbus/v6.rs` | mod | config list | - | `FEATURES` :130-143 | exact |
| `src/dbus/v6/kernel.rs` | mod | section builder | transform | itself (+ test :97-101) | exact |
| `src/dbus/emit.rs` | mod | planner | event-driven | `plan_v6_view` :179, `V6View` :148, `Origin` :118, `is_notable` :270 | exact |
| `src/watch.rs` | mod | watcher | event-driven | `WatchConfig` :302-321 | exact |
| `src/dbus/state.rs` | mod | state | event | `State` :15-96 | exact |
| `src/bin/usbeehived.rs` | mod | daemon entry | event | `WatchConfig` literal :156-160 | exact |
| `tests/dbus_v6_interface.rs` | mod | test | - | FEATURES list :1093-1107 only | exact |

## Pattern Assignments

### `src/dbus/group.rs`, `src/fault.rs` (pure modules)

**Analog:** `src/topology.rs` lines 1-30. Copy the shape: a `//!` doc block stating "pure, no I/O, borrows from the slices", a "Facts, not culprits" note (grouping uses the companion `port_peer_id` link, which is allowed because grouping names no culprit), `use std::collections::BTreeMap;`, `use crate::...` imports, and `#[cfg(test)] mod tests` at the bottom (topology.rs:310). Prefer `BTreeMap`/ordered output for deterministic signal order.

`fault.rs` is always compiled: register as `pub mod fault;` in `src/lib.rs` beside `pub mod diagnostic;` (alphabetical, lines 53-65) and add a `pub use fault::{FaultHint, ...};` line among lines 73-81. `resume.rs` goes under the `#[cfg(feature = "watch")]` block next to `pub mod watch;` (line 71). `group.rs`: `pub mod group;` in `src/dbus/mod.rs` next to `pub mod emit;` (line 201).

### `src/sysfs/usb.rs` (over_current_count read)

**Analog:** `read_port_view` lines 88-109; the port dir is already resolved there:
```rust
let Some(port_link) = reader::read_link(dev_path.join("port")) else {
    return view;
};
view.id = reader::link_target_name(&port_link).unwrap_or_default();
let port_dir = dev_path.join(&port_link);
view.connect_type = reader::read_attr(port_dir.join("connect_type"))
    .filter(|s| s != "unknown")
    .unwrap_or_default();
```
Add `PortView.over_current_count: Option<u32>` via `reader::read_int(port_dir.join("over_current_count")).and_then(|n| u32::try_from(n).ok())` (reader.rs:104). Absent file -> `None`.

### `src/verdict.rs` (fault producer)

**Analog:** `hub_power` lines 492-531, registration at line 390:
```rust
const PRODUCERS: &[fn(&DeviceSummary) -> Option<VerdictRef>] = &[charging, data_rate, hub_power];
...
fn hub_power(s: &DeviceSummary) -> Option<VerdictRef> {
    let dev = s.usb_device.as_ref()?;
    ...
    Some(VerdictRef {
        family: Family::HubPower, code, severity, culprit, summary, detail,
        facts: vec![("budget_ma".to_string(), FactValue::UInt(budget)), ...],
    })
}
```
`fault`: `let hint = s.fault.as_ref()?;` then `over_current` (Warning, `Culprit::Unknown`, fact `over_current_count`) wins over `reenumerated` (Notice, fact `reenumeration_count`). Order in `PRODUCERS` does not matter (`verdicts()` sorts by `family.index()`, :538-545). Tests: copy `hub_power_within_budget` (:986-996), asserting code, severity, culprit, `fact(..)`, and hedged wording via `summary.contains(..)`.

### `src/summary/mod.rs` (`DeviceSummary.fault`)

Add `#[serde(skip)] pub fault: Option<FaultHint>` so CLI JSON / goldens do not move (D-11). Builders in `summary/usb.rs` / `summary/typec.rs` leave it `None`; `DeviceManager` fills it after `build_summaries`.

### `src/sysfs/manager.rs`

**Analog:** `SnapshotDiff` lines 50-75: every field is `pub Vec<String>` with a `///` doc explaining semantics and why. Add `pub reenumerated: Vec<String>` in the same style (derive `Default, PartialEq, Eq` already covers it). Per Pitfall 4, exclude `Family::Fault` from `verdict_cleared` in `diff` (:140) or from `has_generation_events`. `DeviceManager` (new :396, refresh :410): add `fault: Option<FaultTracker>` + `pub fn enable_fault_tracking(&mut self)`; default `None` so the CLI shows no hint. 08-01 edits only the `SnapshotDiff`/`diff` region, 08-03 only the `DeviceManager` region.

### `src/dbus/emit.rs` (plan_v6_view rewrite)

**Analog:** itself, lines 148-200. Keep the `V6View` borrow struct pattern, add `resumed: bool`:
```rust
struct V6View<'a> {
    current: &'a [DeviceSummary],
    prior: &'a [DeviceSummary],
    generation: u32,
    since: &'a BTreeMap<(String, Family), u32>,
    prior_since: &'a BTreeMap<(String, Family), u32>,
}
```
`plan_v6` (:165) fills it from `State`; add `resumed: state.resumed`. Reasons come from `Origin::membership_reason` / `change_reason` (:128-143): add a resume override there rather than at call sites. The `event` closure (:186-) already builds `detail` with `notable`/`reason`; pass `members` from `group::group(..)` instead of a single id. Keep a `consumed: HashSet<String>` (Pitfall 5). Existing tests (:841-980) stay; only the `plan()` helper gains `resumed: false`.

### `src/dbus/state.rs`

**Analog:** `State` lines 15-96. New fields documented with `///` like `prior_since`; initialized in `State::new` (:41-50), where `manager.enable_fault_tracking()` is called. In `refresh` (:58-67), sample the `ResumeDetector` before `self.manager.refresh()` and store `self.resumed`. Pure helpers (`next_generation`, `advance_since` :71-96) are free fns with their own unit tests under `#[cfg(test)]` (:99); follow that for any new helper.

### `src/watch.rs`

**Analog:** `WatchConfig` lines 302-321: add a field with `///` docs and set it in `Default` (keep 500 ms debounce; `watch_config_defaults` test untouched). The over-current sink (`Option<Sender<OverCurrentNote>>` or callback) defaults to `None`. Read uevent props via `udev::Event::property_value("OVER_CURRENT_PORT")`.

### `src/bin/usbeehived.rs`

**Analog:** lines 156-160:
```rust
let config = WatchConfig {
    subsystems: DAEMON_SUBSYSTEMS.iter().map(|s| s.to_string()).collect(),
    debounce: DAEMON_DEBOUNCE,
    max_latency: DAEMON_MAX_LATENCY,
};
```
Change `DAEMON_DEBOUNCE` to 1500 ms; add the note channel field here, draining it into `state.note_over_current(..)` before refresh.

### `src/dbus/v6.rs` + `tests/dbus_v6_interface.rs`

Insert `"verdict:fault"` before `"verdict:hub_power"` in both `FEATURES` (v6.rs:130-143) and the pinned list (tests :1093-1107), same commit. Leave the `devices_changed` doc (v6.rs:361) alone unless the introspection pin is updated too.

### `tests/live_events.rs`

**Analog:** `tests/dbus_v6_interface.rs` header lines 1-25:
```rust
#![cfg(feature = "dbus")]
mod fixture_builder;
use fixture_builder::*;
use usbeehive::dbus::{Devices6Iface, State};
use usbeehive::{DeviceManager, Sysfs};
```
Build the dock with `write_hub_port` / `link_port_peer` (`tests/fixture_builder.rs:163-209`), refresh `State` twice, call `emit::plan_v6`, assert signals. Reference the over-real-refresh test at `tests/dbus_v6_interface.rs:430-474` for the two-snapshot flow. Do not edit `tests/dbus_interface.rs`.

## Shared Patterns

- **Pure core, thin I/O shell:** pure modules (`topology.rs`, `emit.rs` planner, `state.rs` helpers) carry unit tests in-file; sysfs reads only in `src/sysfs/*` through `reader::` helpers returning `Option` (absent = `None`, never an error).
- **Doc comments on every pub field** explaining intent and spec section (see `SnapshotDiff`, `State`).
- **Feature gating:** `fault.rs` always; `resume.rs` with `watch`; `group.rs` under `dbus`.
- **Golden stability:** new summary data is `#[serde(skip)]`; model goldens must not move.
- **Ordering:** `Family::ALL` order governs FEATURES and verdict order.

## No Analog Found

| File | Reason |
|------|--------|
| clock sampling in `src/resume.rs` | No `libc::clock_gettime` use yet; follow RESEARCH.md (CLOCK_BOOTTIME vs CLOCK_MONOTONIC, not `Instant`). |

## Metadata

**Search scope:** `src/`, `tests/`, `src/bin/`
**Files scanned:** ~15
