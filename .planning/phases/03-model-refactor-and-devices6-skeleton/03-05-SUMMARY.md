---
phase: 03-model-refactor-and-devices6-skeleton
plan: 05
subsystem: model
tags: [rust, topology, summary, hub-depth, two-pass]

requires:
  - phase: 03-01
    provides: "summary split into src/summary/{mod,usb,typec}.rs"
  - phase: 03-02
    provides: "Devices5 property allowlist (new keys never reach Devices5)"
provides:
  - "src/topology.rs: pure Topology<'a> index with USB tree, Type-C/PD/USB joins, USB4 link check, Thunderbolt route tree; HubDepth"
  - "summary::BuildContext<'a> { topology: Option<&'a Topology<'a>> } (#[non_exhaustive], Default, with_topology)"
  - "DeviceSummary::from_usb_device_in / from_typec_port_in; old constructors are thin wrappers"
  - "build_summaries builds one Topology and one BuildContext per call"
  - "Properties topology.hub_depth_raw / topology.hub_depth_external (CLI and JSON only), labels Hubs above / External hubs above"
affects: [03-07, 03-08, 03-09, 04, 05, 06, 07]

actuals:
  tokens: 9500
  tasks: 3
  commits: 3
plan_head_before: 83a15c95a5d22b0a72ef73cf4369d0e2797b71e0
plan_head_after: df2e924cc2f318fddf58b260129573ba95073b84

tech-stack:
  added: []
  patterns:
    - "Two-pass build: Topology::build over the raw slices, then every summary from its raw struct plus BuildContext"
    - "Topology accessors grouped under section headers (USB tree; Type-C, PD and USB joins; Thunderbolt route tree; DRM joins); later phases append a section"

key-files:
  created:
    - src/topology.rs
    - src/summary/context.rs
  modified:
    - src/lib.rs
    - src/summary/mod.rs
    - src/summary/usb.rs
    - src/summary/typec.rs
    - src/sysfs/manager.rs
    - src/output.rs
    - tests/golden/usb_behind_hub.json
    - tests/golden/usb_behind_hub.model.json
    - tests/golden/usb_behind_hub.list.txt
    - tests/golden/hostile_strings.json
    - tests/golden/hostile_strings.model.json
    - tests/golden/hostile_strings.list.txt
    - tests/golden/hostile_strings.list-raw.txt
    - tests/golden/hostile_strings.json-raw.json

key-decisions:
  - "03-05: BuildContext is #[non_exhaustive] with a with_topology constructor, so Phases 4-7 can add fields without a semver break (inferred, reversible)"
  - "03-05: hub_chain ordered root side first; a parent named usb<N> ends the chain even when the root hub is not enumerated; any other missing parent gives None (no property); hub depth is published on hubs too (inferred, per plan)"
  - "03-05: Thunderbolt route = hex, one byte per hop, nearest hop in the lowest byte; tb_parent_route drops the highest non-zero byte; unparseable names give None [ASSUMED kernel encoding]"
  - "03-05: Topology keeps the first device when two share a bus_port, matching the old find()-based USB join"

patterns-established:
  - "New cross-device facts are read from ctx.topology inside the _in constructors; absent context or unresolved fact publishes nothing"

requirements-completed: [MODEL-01, MODEL-06]

coverage:
  - id: D1
    description: "Raw and external hub depth per the prefix rule; orphans and root hubs unresolved"
    requirement: MODEL-06
    verification:
      - kind: unit
        ref: "topology::tests (8 USB-tree tests) and summary::usb::tests::hub_depth_keys_come_from_the_context_topology"
        status: pass
    human_judgment: false
  - id: D2
    description: "Hub depth in CLI json, model.json and list views; tree views and other scenarios unchanged"
    requirement: MODEL-06
    verification:
      - kind: golden
        ref: "cargo test --test golden (19 passed); git diff 83a15c9 -- tests/golden limited to usb_behind_hub and hostile_strings json/model/list views"
        status: pass
    human_judgment: false
  - id: D3
    description: "Summaries built in two passes from one Topology and BuildContext; Type-C joins, reverse join, USB4 check and TB route tree are Topology accessors"
    requirement: MODEL-01
    verification:
      - kind: unit
        ref: "topology::tests (4 join and route tests); existing build_summaries tests unchanged and passing"
        status: pass
    human_judgment: false

duration: 15min
completed: 2026-12-07
status: complete
---

# Phase 3 Plan 05: Topology, BuildContext and hub depth Summary

**A pure `Topology` index and a `BuildContext` now feed every summary in a two-pass build, the Type-C/PD/USB joins and the Thunderbolt route tree live in `Topology`, and every non-root USB device publishes `topology.hub_depth_raw` / `topology.hub_depth_external` in CLI JSON and list views.**

## Performance

- **Duration:** about 15 min
- **Completed:** 2026-12-07
- **Tasks:** 3
- **Files modified:** 16 (8 source, 8 golden)

## API as shipped (for 03-07, 03-08, 03-09 and Phases 4-7)

```rust
// src/topology.rs (always compiled; `usbeehive::topology`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HubDepth { pub raw: u32, pub external: u32 }

#[derive(Debug, Clone)]
pub struct Topology<'a> { /* private: usb_by_id, ports, pd, tb */ }
impl<'a> Topology<'a> {
    pub fn build(usb: &'a [UsbDevice], ports: &'a [TypeCPort],
                 pd: &'a [PowerDeliveryPort], tb: &'a [ThunderboltRouter]) -> Self;
    // USB tree
    pub fn usb(&self, bus_port: &str) -> Option<&'a UsbDevice>;
    pub fn hub_chain(&self, bus_port: &str) -> Option<Vec<&'a UsbDevice>>; // non-root hubs, root side first
    pub fn root_hub(&self, bus_port: &str) -> Option<&'a UsbDevice>;     // usb<N> if enumerated; a root hub returns itself
    pub fn hub_depth(&self, bus_port: &str) -> Option<HubDepth>;
    pub fn parent_id(&self, bus_port: &str) -> Option<String>;           // "usb:<hub>"; None under a root hub
    // Type-C, PD and USB joins
    pub fn pd_for_typec(&self, port: &TypeCPort) -> Option<&'a PowerDeliveryPort>;
    pub fn usb_for_typec(&self, port: &TypeCPort) -> Option<&'a UsbDevice>;
    pub fn typec_port_for_usb(&self, bus_port: &str) -> Option<&'a TypeCPort>;
    pub fn system_has_usb4_link(&self) -> bool;
    // Thunderbolt route tree (associated functions)
    pub fn tb_parent_route(route: &str) -> Option<String>; // "0-301" -> "0-1" -> "0-0" -> None
    pub fn tb_depth(route: &str) -> Option<u32>;           // "0-0" 0, "0-1" 1, "0-301" 2
    // DRM joins: doc section only, owned by Phase 7 (DISP-01)
}

// src/summary/context.rs (re-exported as usbeehive::summary::BuildContext)
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct BuildContext<'a> {
    pub topology: Option<&'a Topology<'a>>,   // only field today
}
impl<'a> BuildContext<'a> { pub fn with_topology(t: &'a Topology<'a>) -> Self; }

// src/summary/{usb,typec}.rs
impl DeviceSummary {
    pub fn from_usb_device_in(dev: &UsbDevice, ctx: &BuildContext<'_>) -> DeviceSummary;
    pub fn from_typec_port_in(port: &TypeCPort, pd: Option<PowerDeliveryPort>,
        cable_info: Option<CableInfo>, usb: Option<&UsbDevice>, ctx: &BuildContext<'_>) -> DeviceSummary;
    // from_usb_device / from_typec_port: unchanged signatures, wrap with BuildContext::default()
}
```

`from_typec_port_in` does not read `ctx` yet (bound as `_ctx`); 03-09 reads it.

## Hub depth per golden device

| Scenario | Device | raw | external |
|---|---|---|---|
| usb_behind_hub | 2-1 (removable hub, hotplug) | 0 | 0 |
| usb_behind_hub | 2-1.1 | 1 | 1 |
| hostile_strings | 1-1 | 0 | 0 |

Keys are pushed right after the `port.*` keys. Devices5 never sees them (03-02 allowlist; `dbus::v5` test `UNLISTED` already names `topology.hub_depth_raw`).

## Task Commits

1. **Task 1: Topology, BuildContext and from_usb_device_in wired from build_summaries, zero golden diff** - `8268dc7` (feat)
2. **Task 2: Publish raw and external hub depth with its reviewed golden diff** - `12103cc` (feat)
3. **Task 3: from_typec_port_in, Type-C/PD/USB joins and Thunderbolt route tree in Topology, full suites** - `df2e924` (refactor)

## Files Created/Modified

- `src/topology.rs` - `Topology`, `HubDepth`, route parsing helpers, 12 unit tests
- `src/summary/context.rs` - `BuildContext`
- `src/summary/mod.rs`, `src/lib.rs` - module wiring and re-export
- `src/summary/usb.rs` - `from_usb_device_in`, hub-depth keys, 1 unit test
- `src/summary/typec.rs` - `from_typec_port_in`
- `src/sysfs/manager.rs` - `build_summaries` on `Topology` + `BuildContext`; pairing comments moved to `Topology`
- `src/output.rs` - labels `Hubs above`, `External hubs above`
- `tests/golden/usb_behind_hub.{json,model.json,list.txt}`, `tests/golden/hostile_strings.{json,model.json,list.txt,list-raw.txt,json-raw.json}` - reviewed hub-depth diff

## Decisions Made

See frontmatter `key-decisions`.

## Deviations from Plan

### Auto-fixed / additive

**1. [Additive] `BuildContext` is `#[non_exhaustive]` with `with_topology`**
- **Found during:** Task 1
- **Issue:** A public struct with public fields would make every later `BuildContext` field (Phases 4-7, D-23) a semver break for downstream struct literals.
- **Fix:** `#[non_exhaustive]` plus `BuildContext::with_topology`; `build_summaries` uses the constructor instead of the literal `BuildContext { topology: Some(&topo) }` (the key-link pattern `Topology::build` still holds).
- **Files modified:** src/summary/context.rs, src/sysfs/manager.rs
- **Commit:** 8268dc7

**2. [Additive] Task 1 `Topology` stored only the USB index**
- **Found during:** Task 1
- **Issue:** Storing the Type-C, PD and TB slices before Task 3 read them would have tripped dead-code warnings (clippy `-D warnings`).
- **Fix:** Task 1 accepted the four slices in `build` and stored the USB index only; Task 3 added the three fields with their accessors.
- **Commit:** 8268dc7, df2e924

**Total deviations:** 2. **Impact:** none on output; golden diff exactly the expected list.

## Issues Encountered

None.

## TDD Gate Compliance

- Task 1 (tracer, tdd): behavior tests and implementation landed in the single commit the plan prescribes; the tracer verify (`topology::` 8 passed, `summary::` 68 passed, golden 19 passed, zero golden diff) ran end to end before Task 2.
- Task 3 (tdd): join and route tests landed with the accessors in the plan's single commit; the existing `build_summaries` tests (PD precedence, USB join, `transport.usb4`) passed unchanged against the rerouted manager.

## Verification

- Task 1: `cargo test --lib topology::` 8 passed; `--lib summary::` 68 passed; `--test golden` 19 passed with no golden diff.
- Task 2: `--lib summary::` 69 passed; golden regenerated, diff reviewed (8 files, 64 added lines, only the listed keys), then 19 passed without the variable; tree-view and other-scenario guards print 0.
- Task 3 full suites: `cargo test` 388 passed, `cargo test --no-default-features` 223 passed, `cargo test --no-default-features --features dbus` 370 passed, 0 failed (+13 over 03-04: 12 `topology::` tests, 1 summary test). `topology::` 12 passed.
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]` clean.
- Acceptance greps all hold; `tests/dbus_interface.rs` unchanged since 4b4c409.

## Threat Surface

T-03-08 mitigated: module docs state firmware joins attach facts only; no accessor returns a culprit. T-03-09 mitigated: the parent walk follows strictly shorter names and stops at `usb<N>` or a missing parent; route parsing is checked (digits, at most 16 hex digits) and returns `None`, unit-tested with malformed names. T-03-SC: no dependency added. No new surface.

## Next Phase Readiness

Ready for 03-06. 03-07 walks `Topology::hub_chain`; 03-08/03-09 read `parent_id`, `typec_port_for_usb` and `hub_depth` from `ctx.topology` inside the `_in` constructors.

## Self-Check: PASSED

- FOUND: src/topology.rs, src/summary/context.rs
- FOUND: 8268dc7, 12103cc, df2e924 (ancestors of HEAD)
