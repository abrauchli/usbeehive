# Phase 3: Model refactor and Devices6 skeleton - Research

**Researched:** 2026-12-07
**Domain:** Rust module refactor, pure topology model, zbus 5 D-Bus interface serving, udev watch loop timing
**Confidence:** HIGH for code facts and zbus/zvariant APIs (read from source this session); MEDIUM for the FIX-11 and external-hub-depth rules (derived from kernel source plus fixtures, not from hardware)

## Summary

Phase 3 is mostly a seam-cutting refactor of a codebase that already has every fact it needs. `UsbDevice` carries `bus_port`, `parent_bus_port()`, `is_root_hub`, `removable`, `port_connect_type`, `port_peer_state` and a BOS; `DataRateAssessment` and `ChargingDiagnostic` are the two verdict families to wrap; `SnapshotDiff` and a fingerprint already drive Devices5 signals. Nothing new needs to be read from sysfs except through the two new reader helpers, and no new crate is needed: zbus 5.13.2 / zvariant 5.9.2 already serve two interfaces on one path and build `a{sv}` / `aa{sv}` values from `BTreeMap<String, OwnedValue>`.

The risky parts are not the new code but the invariants around it: (1) Devices5 must stay byte-identical while new properties (hub depth) enter the shared `properties` bag, which makes the spec's Devices5 key allowlist mandatory, not optional; (2) the frozen `tests/dbus_interface.rs` constructs `DevicesIface { state }` as a struct literal and calls `State::new`, `refresh()`, `snapshot_entries`, `diagnose_port`, so those names, field sets and paths must survive the split; (3) zbus 5.13.2 has no interface-level annotation, so the `org.freedesktop.DBus.Deprecated` annotation on Devices5 cannot be emitted by the macro and the spec's documented fallback applies; (4) `removable == "fixed"` is relative to the parent port, so a literal per-hub reading of D-07 miscounts hubs inside docks and monitors.

Four CONTEXT statements conflict with code or the design spec and are flagged in Open Questions: the claimed five-subsystem watch default (the real default is `usb`, `typec`), the `hub_power` family and `trust` section (design spec section 13 puts both in Phase 3; CONTEXT defers/omits them, and ROADMAP Phase 8 does not list `hub_power`), the per-hub `removable` rule of D-07, and the 1.5 s debounce (spec section 10 ties it to LIVE-01 in Phase 8).

**Primary recommendation:** Land the two pure module splits first (goldens byte-identical), then `Topology`/`BuildContext` + hub depth + FIX-11 (one reviewed golden diff commit), then the verdict envelope + generic diff, then Devices6 as a second `#[interface]` struct sharing `Arc<Mutex<State>>`, served with a second `.serve_at(OBJECT_PATH, ...)` call; reader helpers and the clock-injected `Debounce` are independent and can land in parallel with the splits.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

### Module split (MODEL-03, no behavior change)
- **D-01:** `src/summary.rs` becomes `src/summary/{mod,usb,typec}.rs` (+ `context.rs`). `mod.rs` keeps the public types (`DeviceSummary`, `Category`, `Status`, `DeviceClass`, `PowerRole`, `PowerSummary`) and re-exports so every existing `usbeehive::summary::*` path compiles. `usb.rs` holds `classify_usb`, helpers and the USB builder; `typec.rs` holds the Type-C builder. Existing unit tests move with the code they cover. The split lands first, as its own commits, with goldens unchanged. (inferred; ARCHITECTURE.md layout)
- **D-02:** `src/dbus.rs` becomes `src/dbus/{mod,state,v5,v6,emit}.rs`. `v5.rs` holds the frozen Devices5 types and interface; `v6.rs` the Devices6 interface and wire types; `state.rs` the shared `State`; `emit.rs` signal emission moved out of the binary so tests can cover it. Re-exports keep `usbeehive::dbus::*` Devices5 paths intact. (inferred)
- **D-03:** The feature-phase seam: per-family builder code lives in its own file called from one line in the USB or Type-C builder. Phases 4-8 add `src/<family>.rs` (pure verdict module), a reader in `src/sysfs/`, and one `src/dbus/v6/<family>`-style wire-projection function registered in a single table, instead of editing shared match arms. (inferred)

### Topology and BuildContext (MODEL-01)
- **D-04:** `src/topology.rs` (pure, always compiled): `Topology::build(&[UsbDevice], &[TypeCPort], &[PowerDeliveryPort], &[ThunderboltRouter])` indexes bus_port -> device, parent chain, root hub, hub depth, TB route tree and the Type-C/USB/TB joins that exist today. Phases 5-7 extend it with their own join accessors (additive methods in separate `impl` blocks per file is not needed: they append methods under a section header). (inferred)
- **D-05:** `BuildContext<'a>` (`src/summary/context.rs`) holds `&Topology` and is the only extra argument to the new `from_usb_device_in(dev, ctx)` / `from_typec_port_in(..., ctx)` constructors; later phases add fields (`vendors`, `power`, `displays`, `net`) with `Default`-able empty values so constructing an empty context stays a one-liner. Old constructors (`from_usb_device`, `from_typec_port`, `build_summaries`) stay as thin wrappers over an empty/derived context. (inferred; ARCHITECTURE Pattern 1)
- **D-06:** Two-pass: `DeviceManager::refresh` collects raw structs, builds `Topology` + `BuildContext` once, then builds all summaries. No constructor reads sysfs. Firmware-derived joins (`port_peer_id`, `_PLD` connectors) attach facts but never alone name a culprit (MODEL-01, Pattern 6).

### Hub depth and hub-aware advice (MODEL-06, FIX-11)
- **D-07:** Per USB device: `hub_depth_raw` = number of hub ancestors excluding the root hub; `hub_depth_external` = hub ancestors excluding hubs built into the host (non-removable / `removable == "fixed"` hub, or hub whose `port_connect_type` is `hardwired`; unknown counts as external). Both are `Option`-like: root hubs and unresolved cases publish nothing. Properties `topology.hub_depth_raw` / `topology.hub_depth_external` in CLI JSON (a reviewed golden diff) and `topology` section on Devices6. CLI tree text still shows every hub, unchanged. (inferred; DESIGN-SPEC D-14, "exact derivation is Phase 3 research")
- **D-08:** FIX-11 rule: when a device's negotiated speed is below its BOS capability and an ancestor hub (non-root) runs at <= 480 Mbps while the device could do more, the culprit is `hub` and the advice names the hub ("limited by hub X, which runs at 480 Mbps"), not "use a faster port or cable". Companion case: when a dock's USB 2 companion hub enumerated but the SuperSpeed hub did not (hub at <= 480 Mbps and it is a SuperSpeed-capable hub per its own BOS/`usb_version`, or a USB 3 hub exists as a sibling-less USB 2 twin), the verdict points at the missing SuperSpeed link (cable or host port), never at the hub. Firmware joins are not used to name the culprit; the rule uses only the ancestor chain and BOS. A new `DataRateVerdict` culprit field is additive and Devices5 keeps its existing strings unchanged except the intended reviewed text change. (inferred)

### Verdict envelope and diff (MODEL-02)
- **D-09:** `src/verdict.rs`: `Severity { Fine, Info, Notice, Warning }` (wire `info|notice|warning`; `Fine` means no verdict emitted), `Culprit` enum with the DESIGN-SPEC D-08 token set, `VerdictRef { family, code, severity, culprit, summary, detail, facts }` and `trait Verdict`. `DeviceSummary::verdicts()` returns the envelope view for present families: this phase wires `charging` (from `ChargingDiagnostic`) and `data_rate` (from `DataRateAssessment`). Typed per-family fields stay on `DeviceSummary`. Facts are `Vec<(String, FactValue)>` with `FactValue { Str, Bool, UInt, Int, Float }` mapping 1:1 to wire `s b u i d`. (inferred)
- **D-10:** `SnapshotDiff` gains a generic `verdict_raised` / `verdict_updated` / `verdict_cleared` channel keyed by `(id, family)`. The existing `newly_degraded`, `resolved`, `newly_rate_degraded`, `rate_restored` channels stay populated for Devices5. The fingerprint is computed from the envelope (code + severity + culprit), so a later family needs no diff change.
- **D-11:** Wire code tokens use DESIGN-SPEC D-05/D-09 lower_snake_case tables (explicit `fn wire_token`), never `Debug` names.

### Devices6 skeleton (WIRE-04)
- **D-12:** Served on the same object path and bus name as Devices5, in the same daemon `State`. Implemented exactly per DBUS-V6-DESIGN-SPEC: typed core `(ssssssa{sv})`, properties `Version`, `DeviceCount`, `SchemaVersion` (1), `Generation`, `Features`; methods `ListDevices`, `GetDevice`, `Refresh`, `SnapshotJson`; signals `VerdictChanged(s id, s family, s change, a{sv})` and `DevicesChanged(u generation, s kind, s root_id, a(ss) members, a{sv} detail)`. Sections populated this phase: `identity`, `link`, `topology`, `power` (as far as the design spec lists existing facts), `typec`, `cable`, `kernel`, `verdicts`; sections owned by later phases are absent and `Features` lists only what is populated. `DevicesChanged` kinds this phase: `added|removed|changed`; `reconnected` and grouping are Phase 8. The signal's `detail` carries `notable` (best effort, see spec). (inferred; spec-locked shape)
- **D-13:** One `section builders` registry in `dbus/v6.rs`: an ordered table of `fn(&DeviceSummary, &BuildContext) -> Option<(&'static str, SectionMap)>`; each feature phase adds one file `dbus/v6_<family>.rs` and one table line. `verdicts` is generated entirely from `DeviceSummary::verdicts()`, so it never needs editing per family.
- **D-14:** Devices5 emits exactly what it emits today (byte-identical signatures; only the intended bug-fix value changes already in goldens). `tests/dbus_interface.rs` is not edited; Devices6 gets its own `tests/dbus_v6_interface.rs`. Devices5 is marked deprecated in introspection via the `org.freedesktop.DBus.Deprecated` annotation only if zbus supports it without changing introspection bytes the v5 tests compare; otherwise skipped (inferred).

### Reader helpers and watch loop (MODEL-04, MODEL-05)
- **D-15:** `sysfs::reader::read_bracketed(path) -> Option<BracketedAttr { selected: String, options: Vec<String> }>` for `[x] y z` attributes, and `resolve_link(path) -> Option<String>` returning the symlink target basename, both Option-returning, panic-free and unit-tested. The "all reads through reader" rule is kept. Neither needs a consumer in this phase beyond tests (phases 4,6,7 use them). (inferred)
- **D-16:** `watch::run_loop_with(WatchConfig { subsystems, debounce, max_latency }, cb)` where the callback returns an `Option<Instant>` timer wake; `run_loop` remains as the old-shape wrapper. Debounce restarts on every event but a refresh is forced once `max_latency` (default 5 s, daemon passes 5 s with a 1.5 s debounce... values inferred) has elapsed since the first pending event. A requested timer wake triggers a refresh with no udev event. The time logic is a pure clock-injected `Debounce` struct unit-tested without udev. The default subsystem list is unchanged (`usb`, `typec`, `usb_power_delivery`, `thunderbolt`, `power_supply`), so behavior is unchanged until phases add subsystems (`drm`, `net`).

### Test and gate policy
- **D-17:** Golden diffs are expected only for hub depth properties and the hub-attribution text; each lands in the same commit as its cause. Full suites once per plan; targeted test per task.

### Claude's Discretion
- Module-internal names, exact `Topology` accessor names, internal fact keys, wire key names not listed in DBUS-V6-DESIGN-SPEC.
- Number and order of plans, provided the module split lands first and Devices6 comes after Topology/verdict.

### Deferred Ideas (OUT OF SCOPE)
- `reconnected` events, grouping, `ChangeSequencer` (Phase 8); `HoldFilter` (Phase 4); `VendorDb` injection (Phase 5); fault/hub_power families (Phases 8 and later); Devices5 removal (0.14.0 at earliest, U-03).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| MODEL-01 | Summaries are built in two passes from a pure `Topology` + `BuildContext` (ancestors, root hub, hub depth, TB route tree, Type-C/USB/DRM joins); old constructors remain as thin wrappers; firmware-derived joins attach facts but never alone name a culprit | Pattern 2 (Topology), Pattern 3 (BuildContext wrappers); `parent_bus_port()` already gives the parent chain; `build_summaries` call site in `DeviceManager::refresh` is the single two-pass hook |
| MODEL-02 | A verdict envelope and one generic snapshot-diff channel serve all verdict families | Pattern 4 (envelope derived from typed fields, `wire_token`), Pattern 5 (generic diff keyed `(id, family)`, fingerprint code+severity+culprit, `since_generation` map in `State`) |
| MODEL-03 | `summary.rs` and `dbus.rs` are split into modules with no behavior change (goldens unchanged) | Pattern 1 (split seams), Pitfalls 1-4 (struct literal, `super::*` tests, `#![allow(missing_docs)]`, public paths) |
| MODEL-04 | Sysfs reader gains `read_bracketed` and `resolve_link` helpers (all sysfs reads still go through `sysfs::reader`) | Code Examples (pure `parse_bracketed`); six raw `fs::` bypasses in `sysfs/usb.rs` and `sysfs/typec.rs` to route through the reader |
| MODEL-05 | `watch::run_loop` accepts a configurable subsystem list and a timer wake, and the debounce has a maximum-latency cap so chatty events cannot starve refresh | Pattern 7 (clock-injected `Debounce`), the starvation line `dirty = Some(Instant::now() + debounce)`, `RefreshReason` exhaustive-match call sites |
| MODEL-06 | Hub depth ("via N hubs", raw and external) is exposed per device for consumers; the CLI keeps the full tree | Hub-depth derivation (kernel `set_usb_port_removable`), recommended prefix rule, golden impact list |
| WIRE-04 | The daemon serves Devices6 (skeleton in the refactor phase, then every verdict family as it lands) next to Devices5 on one object path | Pattern 6 (two `serve_at` calls, shared state, `emits_changed_signal`, `DBusError` prefix), zvariant section building, Deprecated-annotation fallback |
| FIX-11 | A device behind a hub running at 480 Mbps or less has its limit attributed to the hub, not "use a faster port/cable"; when only the USB 2 companion of a dock enumerated, the verdict points at the missing SuperSpeed link/cable/host port, not the hub | FIX-11 decision procedure (ancestor chain + BOS + peer state + container id), two new golden scenarios |
</phase_requirements>

## Project Constraints (from AGENTS.md)

No `CLAUDE.md` exists in the repo; `AGENTS.md` is the project instruction file.

- Crate-level `#![warn(missing_docs)]` and `#![deny(unsafe_code)]`; only `watch` allows `unsafe` locally. New modules (`topology`, `verdict`, `summary/*`, `dbus/*`) need doc comments on every public item; the zbus-macro modules keep `#![allow(missing_docs)]`.
- All sysfs reads go through `crate::sysfs::reader`. Missing paths return `None`/empty and never panic.
- Prefer `Option`/`Result` over sentinels; serde derive for anything that reaches JSON.
- Keep attribution headers on moved files (copy the header block into every new `summary/*.rs`, `dbus/*.rs`).
- Goldens are regenerated only with `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden`; every golden diff lands in the same commit as its cause and is reviewed.
- Gate commands (all must pass per plan): `cargo fmt --all --check`; `cargo clippy --all-targets -- -D warnings`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test`; `cargo test --no-default-features`; `cargo test --no-default-features --features dbus`; `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` and the same with `--all-features`; `cargo +1.85 build --locked --all-features`.
- CI runs only `""` and `--no-default-features` test matrices plus lint and MSRV jobs, so `--features dbus` tests (the Devices6 tests) are a local gate only. The plan must run them explicitly.
- Global user rules that bind this phase: US spelling; never `git add -A` (path-scoped commits); `yogi-charging*.json` captures stay untracked; no human-pace time estimates in plans.

## Architectural Responsibility Map

This is a Rust library plus CLI plus session-bus daemon, so the tiers are crate layers, not web tiers.

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Raw sysfs reads (`read_bracketed`, `resolve_link`) | IO layer `src/sysfs/reader.rs` | — | AGENTS rule: every read goes through the reader; parsing kept pure and testable |
| Topology (parent chain, root hub, depth, joins) | Pure model `src/topology.rs` | `src/usb.rs` (`parent_bus_port`) | Always compiled, no IO; consumed by builders and the Devices6 projection |
| Summary building (two pass) | Pure model `src/summary/*` | `src/sysfs/manager.rs` (orchestrates) | Constructors take raw structs + `BuildContext`; the manager only collects and calls |
| Verdict envelope, FIX-11 culprit | Pure model `src/verdict.rs`, `src/bos.rs` | `src/summary/usb.rs` | Pure decision logic; wire tokens live with the enums |
| Snapshot diff (generic verdict channel) | `src/sysfs/manager.rs` | `src/verdict.rs` | Diff needs two snapshots; envelope fingerprint is pure |
| Generation counter, `since_generation` | Daemon state `src/dbus/state.rs` | — | Spec: `Generation` belongs to the daemon snapshot and is not persisted |
| Devices5 wire (frozen) | `src/dbus/v5.rs` | — | Byte-identical; allowlist projection |
| Devices6 wire (sections, entry, signals) | `src/dbus/v6.rs` (+ `v6_<family>.rs`) | `src/dbus/emit.rs` | Registry of section builders; emission testable outside the binary |
| Watch timing (debounce, max latency, timer) | `src/watch.rs` (pure `Debounce` + poll loop) | `src/bin/usbeehived.rs` (config) | Clock-injected struct unit-tested without udev |
| CLI JSON hub depth | `src/output.rs` | — | CLI JSON is hand-built in `device_json`; tree text unchanged |

## Standard Stack

### Core (already locked; no change)
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| zbus | 5.13.2 (Cargo.lock) | D-Bus interface serving, signals, errors | Already the project's D-Bus stack; `#[interface]`, `connection::Builder::serve_at`, `SignalEmitter`, `DBusError` cover every Devices6 need [VERIFIED: ~/.cargo/registry/src/.../zbus-5.13.2/src/blocking/connection/builder.rs:156-162] |
| zvariant | 5.9.2 (Cargo.lock) | `a{sv}` / `aa{sv}` / `(ssssssa{sv})` encoding | `OwnedValue`, `Type` derive, `BTreeMap` dict support [VERIFIED: zvariant-5.9.2/src/dict.rs:268,300; type/libstd.rs:217] |
| serde / serde_json | 1.0.228 / 1.0.150 | Model and CLI JSON | Existing |
| udev | 0.9.3 | Hotplug monitor | Existing; only the subscription list becomes configurable |
| libc | (existing) | `poll` in `watch` | Existing |

`Cargo.toml` facts: `rust-version = "1.85"`, `resolver = "3"` [VERIFIED: Cargo.toml:11-12]; `zbus = { version = "5", optional = true }` [VERIFIED: Cargo.toml:41]; `dbus = ["dep:zbus", "dep:serde_json", "watch"]` [VERIFIED: Cargo.toml:58]. The `p2p` zbus feature is not enabled, so in-process peer-to-peer bus tests are not available without a Cargo change; tests use `Interface::introspect_to_writer` and direct method calls instead.

### Supporting
None new.

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| Second `#[interface]` struct for Devices6 | One struct with two `#[interface]` impl blocks | zbus registers one interface per type at a path; two impl blocks on one type cannot both be served. A separate `Devices6Iface { state }` is required. [ASSUMED] |
| Hand-written `impl Interface` for a Devices5 wrapper to inject the Deprecated annotation | Docs-only deprecation (spec fallback 3) | zbus documents manual `Interface` implementation as not recommended; a wrapper would have to delegate every method, property and signal and risks changing Devices5 introspection bytes. Use docs-only. |
| Enabling zbus `p2p` for bus-level tests | `dbus-run-session` manual smoke + introspection-XML unit tests | Adds a feature to the lock and the MSRV check; not needed to meet SC4 |

**Installation:** none.

## Package Legitimacy Audit

No new packages are installed in this phase. All dependencies (zbus 5.13.2, zvariant 5.9.2, serde, serde_json, udev, libc, clap) are already locked in `Cargo.lock` from Phase 1.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| (none new) | — | — | — | — | — | — |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Architecture Patterns

### System Architecture Diagram

```
 udev uevents (usb, typec, + per-phase subsystems)      timer wake (Option<Instant> from callback)
            |                                                        |
            v                                                        v
   watch::run_loop_with ── Debounce{debounce, max_latency} ──> RefreshReason {Initial, Hotplug, Timer}
            |
            v
   DeviceManager::refresh
     pass 0: sysfs::* readers ──> raw Vec<UsbDevice>, Vec<TypeCPort>, Vec<PowerDeliveryPort>, Vec<ThunderboltRouter>
     pass 1: Topology::build(raw) ──> parent chain, root hub, hub depth (raw/external), joins
             BuildContext { topology: &Topology, (later: vendors, power, displays, net) }
     pass 2: DeviceSummary::from_usb_device_in / from_typec_port_in (ctx)
               ├─ data_rate: bos::evaluate + FIX-11 attribution (ancestor chain + BOS only)
               └─ charging_diag: diagnostic::evaluate
            |
            v
   Snapshot { raw..., summaries }  ── previous.diff(new) ──> SnapshotDiff
                                                               ├─ Devices5 channels (added, removed, newly_degraded, ...)  (unchanged)
                                                               └─ generic verdict channel (id, family): raised/updated/cleared
            |
            v
   dbus::State { manager, previous, generation, since: (id,family)->gen }
            |                                   |
            v                                   v
   Devices5Iface (frozen wire)          Devices6Iface (core + sections registry + verdicts)
     ListDevices/... + 7 signals          ListDevices/GetDevice/Refresh/SnapshotJson + 5 properties
            \                                   /
             '--- dbus::emit::{emit_v5, emit_v6} (order: Generation++, DevicesChanged*, VerdictChanged*)
                          |
                          v
            session bus: org.usbeehive.Devices  /org/usbeehive/Devices
```

### Recommended Project Structure (after Phase 3)
```
src/
├── topology.rs          # NEW pure: Topology::build, parent chain, depth, joins (append-only sections per phase)
├── verdict.rs           # NEW pure: Severity, Culprit, Family, VerdictRef, FactValue, trait Verdict, wire_token fns
├── summary/
│   ├── mod.rs           # public types + DeviceSummary::id/verdicts + re-exports (classify_usb)
│   ├── context.rs       # BuildContext<'a>
│   ├── usb.rs           # classify_usb, USB helpers, from_usb_device(_in), its unit tests
│   └── typec.rs         # from_typec_port(_in), negotiated_cable_speed, its unit tests
├── dbus/
│   ├── mod.rs           # #![allow(missing_docs)], module docs (Devices5 table + Devices6 pointer), pub use v5::*, BUS_NAME, OBJECT_PATH
│   ├── state.rs         # State { manager, previous, generation, verdict_since }
│   ├── v5.rs            # DevicesIface, DeviceEntry..., Devices5 allowlist, frozen unit tests
│   ├── v6.rs            # Devices6Iface, Entry, SectionMap, SECTION_BUILDERS registry, Features
│   ├── v6_core.rs       # identity/link/topology/power/typec/cable/kernel builders (or one file per section)
│   └── emit.rs          # emit_v5, emit_v6 (moved from usbeehived.rs)
├── sysfs/reader.rs      # + read_bracketed, resolve_link (+ pure parse_bracketed)
└── watch.rs             # + WatchConfig, Debounce, run_loop_with, RefreshReason::Timer
tests/
├── dbus_interface.rs    # FROZEN, unedited
├── dbus_v6_interface.rs # NEW
└── golden.rs            # + 2 scenarios (SS device degraded behind USB 2 hub; dock companion-only)
```

### Pattern 1: Behavior-free module split (MODEL-03)

**What:** Move code verbatim into submodules, keep every public path through `pub use`, and move unit tests with the code.

**Facts the split must preserve:**
- External users of `summary::` paths: `src/sysfs/manager.rs` (`DeviceSummary`, `Category`, `Status`), `src/output.rs` (`Category, DeviceSummary, PowerSummary`, `Status`), `src/lib.rs` (`summary::{Category, DeviceSummary, Status}`), `src/dbus.rs` (`DeviceSummary, PowerSummary`, `Category, PowerRole, Status`), `tests/typec_pd_scenarios.rs` (`summary::Status`) [VERIFIED: grep this session]. `classify_usb` is `pub fn` at `src/summary.rs:405` and must stay reachable as `usbeehive::summary::classify_usb`.
- External users of `dbus::` paths: `src/bin/usbeehived.rs:34` `use usbeehive::dbus::{DevicesIface, State, BUS_NAME, OBJECT_PATH};`, `tests/dbus_interface.rs:18` the same four, `tests/dbus_interface.rs:272` `usbeehive::dbus::DeviceEntry::from`, `examples/dbus_client.rs:17` `use usbeehive::dbus::{DeviceEntry, DiagnosticEntry, BUS_NAME, OBJECT_PATH};` [VERIFIED: grep this session].
- `tests/dbus_interface.rs:81` builds `let iface = DevicesIface { state };` [VERIFIED: tests/dbus_interface.rs:81]. `DevicesIface` must keep exactly one public field named `state` (no added fields, or the literal stops compiling). A Devices6 generation counter therefore goes into `State`, not into `DevicesIface`.
- `src/dbus.rs:5` is `#![allow(missing_docs)]` [VERIFIED: src/dbus.rs:5]; zbus's macro generates undocumented items, so `dbus/mod.rs` keeps it as an inner attribute (it applies to all child modules).
- Devices5 interface attribute: `#[interface(name = "org.usbeehive.Devices5")]` [VERIFIED: src/dbus.rs:457]; constants `pub const BUS_NAME: &str = "org.usbeehive.Devices";` and `pub const OBJECT_PATH: &str = "/org/usbeehive/Devices";` [VERIFIED: src/dbus.rs:576,578].

**When to use:** Plans 1 and 2 (first commits of the phase).

**Mechanics:**
- `summary.rs` -> `summary/mod.rs` via `git mv` first (keeps blame), then cut sections into `usb.rs` / `typec.rs`. Private helpers used across files become `pub(super)` or `pub(crate)`, never `pub`.
- Unit tests in `summary.rs` start at line 1287 and use `super::*` plus private fns (`canonical_usb_version`, `adds_nothing_over_product`, `negotiated_cable_speed`, `power_contract_string`) and a local `prop()` helper. Split the test module along the same lines; put `prop()` in a `#[cfg(test)] pub(crate) mod test_util` inside `summary/mod.rs` so both files use it.
- `src/dbus.rs` unit tests (lines 580-690) are frozen per spec section 10 ("Test freeze point: `tests/dbus_interface.rs` and the `src/dbus.rs` unit tests") [VERIFIED: DBUS-V6-DESIGN-SPEC.md section 10]. They move into `v5.rs` unedited; `v5.rs` must import (under `#[cfg(test)]` if otherwise unused) every name the tests reach through `super::*`: `DeviceManager`, `State`, `Arc`, `Mutex`, `PowerSummary`, `DeviceSummary`.
- Doc links (`[`crate::summary::PowerSummary`]`) in moved docs still resolve through re-exports; run both `cargo doc` gates.

### Pattern 2: Pure `Topology` built once (MODEL-01, MODEL-06)

**What:** An index over the raw `UsbDevice` list (flat list from the sysfs reader, not the cloned `children` tree), keyed by `bus_port`.

**Existing parent derivation:**
```rust
// Source: src/usb.rs:415-426 [VERIFIED]
pub fn parent_bus_port(&self) -> Option<String> {
    if self.is_root_hub {
        return None;
    }
    if let Some((head, _)) = self.bus_port.rsplit_once('.') {
        return Some(head.to_string());
    }
    if let Some((bus, _)) = self.bus_port.split_once('-') {
        return Some(format!("usb{bus}"));
    }
    None
}
```

**Recommended shape (names are Claude's discretion):**
```rust
// src/topology.rs (pure, always compiled) [ASSUMED shape]
pub struct Topology<'a> {
    usb_by_id: BTreeMap<&'a str, &'a UsbDevice>,      // bus_port -> device
    // ... Type-C <-> USB joins that build_summaries computes today (partner.usb_name)
}
impl<'a> Topology<'a> {
    pub fn build(usb: &'a [UsbDevice], ports: &'a [TypeCPort],
                 pd: &'a [PowerDeliveryPort], tb: &'a [ThunderboltRouter]) -> Self { .. }
    pub fn usb(&self, bus_port: &str) -> Option<&'a UsbDevice>;
    /// Non-root ancestor hubs, nearest-to-root first. None when a parent is missing (orphan).
    pub fn hub_chain(&self, bus_port: &str) -> Option<Vec<&'a UsbDevice>>;
    pub fn hub_depth(&self, bus_port: &str) -> Option<HubDepth>; // { raw: u32, external: u32 }
    pub fn root_hub(&self, bus_port: &str) -> Option<&'a UsbDevice>;
    pub fn parent_id(&self, bus_port: &str) -> Option<String>;   // "usb:<hub>"; None under a root hub
    pub fn typec_port_for_usb(&self, bus_port: &str) -> Option<&'a str>; // reverse of partner.usb_name join
    // ---- Phase 5: Thunderbolt joins ----   (append-only section headers per phase)
}
```
A borrowed `Topology<'a>` keeps the build allocation-free; if borrow plumbing through `DeviceManager::refresh` gets awkward, an owned index of `bus_port -> usize` into the slice is equivalent. `Topology` lives in the always-compiled core, so it must not use `sysfs` types behind a feature gate: check that `TypeCPort`, `PowerDeliveryPort` and `ThunderboltRouter` are core types available under `--no-default-features` (the existing `build_summaries` is in `sysfs/manager.rs`, which is gated) [ASSUMED: types are in core modules; planner must confirm with `cargo test --no-default-features`].

**Hub depth derivation (MODEL-06):**
- `hub_depth_raw` = number of non-root ancestors on the parent chain. A device directly on a root port gets `0`. Root hubs and devices whose chain breaks (a parent `bus_port` not in the list) get `None`. This matches the spec key "count of hub ancestors excluding the root hub" [VERIFIED: DBUS-V6-DESIGN-SPEC.md:1003 `| topology.hub_depth_raw | u | count of hub ancestors excluding the root hub (MODEL-06) |`].
- What the kernel's `removable` means: `set_usb_port_removable` decides from the PARENT port: hotplug -> removable; hardwired or not used -> fixed; otherwise unknown unless the parent hub is a compound device, in which case its hub descriptor DeviceRemovable bit decides [CITED: github.com/torvalds/linux drivers/usb/core/hub.c `set_usb_port_removable`]. So a hub's `removable == "fixed"` means "built into whatever its parent is", which is the host only when the parent is the root hub (or itself host-internal).
- Recommended `hub_depth_external` rule (prefix rule, a faithful reading of D-07's "hubs built into the host"): walk the hub chain from the root down; a hub counts as host-internal only while it and every hub above it are `removable == "fixed"` or `port_connect_type == "hardwired"`; the first hub that is removable, hotplug or unknown, and every hub below it, counts as external. `hub_depth_external = raw - (length of the host-internal prefix)`. A literal per-hub reading of D-07 would count the internal hubs of a dock or monitor (fixed relative to the dock's upstream hub) as host hubs and under-count. Both rules give identical results on every existing fixture; the difference only shows on real docks. See Open Question 2.
- Fixture expectations: `usb_behind_hub` hub `2-1` (golden list shows `Mount: removable`, `Connector: hotplug`, `Port: usb2-port1` [VERIFIED: tests/golden/usb_behind_hub.list.txt]) gets raw 0 / external 0; its child `2-1.1` gets raw 1 / external 1; `hostile_strings` device `1-1` on root `usb1` gets 0 / 0.

**Exposure:** D-07 says "Properties `topology.hub_depth_raw` / `topology.hub_depth_external` in CLI JSON". Putting them in the shared `properties` bag makes them appear in the CLI list view (output.rs prints every property, `src/output.rs:241` / `:344` `for (key, value) in &dev.properties`), in `json` and `model.json`, AND in Devices5 `ListDevices` unless filtered. Therefore the Devices5 key allowlist (spec section 10) must land in the same plan as, or before, the first new property. The Devices6 `topology` section reads depth from `ctx.topology` directly, not by parsing strings back out of `properties`. Add list labels in `output.rs` (e.g. "Hubs above" / "External hubs above") so the list diff reads well.

### Pattern 3: `BuildContext` with wrapper constructors (MODEL-01)

```rust
// src/summary/context.rs [ASSUMED shape, per D-05]
#[derive(Default)]
pub struct BuildContext<'a> {
    pub topology: Option<&'a Topology<'a>>,  // None = legacy wrapper path (no ancestor facts)
    // Phase 4: pub power: Option<&'a PowerSupplySnapshot>,
    // Phase 5: pub vendors: Option<&'a VendorDb>,
    // Phase 6: pub net: Option<&'a NetIndex>,
    // Phase 7: pub displays: Option<&'a DisplayIndex>,
}
impl DeviceSummary {
    pub fn from_usb_device(dev: &UsbDevice) -> Self { Self::from_usb_device_in(dev, &BuildContext::default()) }
    pub fn from_usb_device_in(dev: &UsbDevice, ctx: &BuildContext<'_>) -> Self { .. }
}
```
Making `topology` an `Option` keeps `BuildContext::default()` a one-liner and keeps the old constructors byte-identical in behavior (no ancestor => FIX-11 cannot fire => old text). Unit tests calling `DeviceSummary::from_usb_device` today therefore keep passing. `build_summaries(usb, ports, pd, tb)` builds a `Topology` itself and calls the `_in` constructors, so its callers (tests, examples) get the new behavior, which is intended.

The two-pass hook is one call site:
```rust
// Source: src/sysfs/manager.rs:302-316 [VERIFIED]
pub fn refresh(&mut self) {
    let usb_devices = self.sysfs.usb_devices();
    let typec_ports = self.sysfs.typec_ports();
    let pd_ports = self.sysfs.pd_ports();
    let thunderbolt_routers = self.sysfs.thunderbolt_routers();
    let summaries =
        build_summaries(&usb_devices, &typec_ports, &pd_ports, &thunderbolt_routers);
    ...
```
`build_summaries` already receives all four raw lists, so passes 1-2 can live entirely inside it.

### Pattern 4: Verdict envelope derived from typed fields (MODEL-02)

**What:** `DeviceSummary::verdicts() -> Vec<VerdictRef>` computed on demand from `charging_diag` and `data_rate`, never stored. `sysfs/manager.rs` unit tests mutate `summaries[0].charging_diag` directly, so a stored envelope would go stale; a derived one cannot.

**Token tables (D-11, explicit `match`):**
- Family order and tokens from spec table 4.41: `charging`, `data_rate`, `data_link`, `cable_trust`, `network`, `display`, `fault`, `hub_power` [VERIFIED: DBUS-V6-DESIGN-SPEC.md 4.41].
- Severity tokens `info`, `notice`, `warning` (table 4.42); `Fine` in D-09 maps to "no verdict" [VERIFIED: spec 4.42].
- Culprit tokens: `none`, `host`, `cable`, `device`, `hub`, `charger`, `sink`, `battery`, `adapter`, `monitor`, `unknown` [VERIFIED: spec 7.1 `culprit` row].
- `data_rate` codes: `at_capability` info/none; `below_capability` info, culprit `hub` with `limiting_hub_id` / `unknown` with `companion_missing` / else `unknown`; `degraded` warning, culprit as `below_capability`. Devices5 `Unknown` publishes no verdict [VERIFIED: spec 4.7 and 7.2 `data_rate` table].
- `charging` codes populated by Phase 3: `cable_limit` warning/cable (facts `cable_max_mw`, `charger_max_mw`); `cable_no_emarker` warning/cable (`contract_ma`, `requested_ma`); `device_limit` notice/device (`contract_mw`, `charger_max_mw`); `sink_limit` info/sink (`requested_mw`, `contract_mw`); `fine` info/none (`contract_mw`). `no_charger` and `charger_limit` are reserved, not produced [VERIFIED: spec 7.2 `charging` table].
- Envelope keys: `family`, `code`, `severity`, `culprit`, `summary`, `detail` (absent when empty), `facts` (`a{sv}`, never absent), `since_generation` (`u`) [VERIFIED: spec 7.1].

**Facts:** `ChargingDiagnostic` carries no numbers (`{bottleneck, summary, detail, is_warning}`), so charging facts are recomputed from the `DeviceSummary` fields that `evaluate` used (cable max watts, PD max source power, active PDO, requested mA) inside the envelope builder. Facts the builder cannot read are omitted, never sent as `0` (spec 7.1 "absence means unknown").

**Prose:** Devices6 text states findings without remedies ("Linked at 480 Mbps behind a USB 2.0 hub", not "move it to a faster port") [VERIFIED: spec 7.1]. The existing Degraded detail contains a remedy: `"Device advertises up to {}{}; move it to a faster port or use a cable that supports it"` [VERIFIED: src/bos.rs:824]. Keep the typed `detail` for Devices5 and generate the Devices6 `detail` separately (a `fn v6_detail(&DataRateAssessment) -> String` in `verdict.rs` or `bos.rs`).

### Pattern 5: Generic diff channel and generations (MODEL-02, WIRE-04)

- Add to `SnapshotDiff` (derives `Default, PartialEq, Eq`): `verdict_raised`, `verdict_updated`, `verdict_cleared: Vec<VerdictTransition>` where `VerdictTransition { id: String, family: Family, verdict: VerdictRef }` (for `cleared`, the last verdict before clearing, spec 8.1). Extend `is_empty()` with the three. `VerdictRef` holds `f64` facts, so it cannot derive `Eq`; either store a `FactValue` without `f64` in the diff, or drop `Eq` from `SnapshotDiff` (check that no caller uses `Eq` beyond `PartialEq` comparisons; `tests/dbus_interface.rs` only reads fields and `is_empty()`). Recommend storing only `(id, family, code, severity, culprit)` in the diff and re-deriving the full envelope from the new/previous snapshot at emit time; that keeps `Eq`.
- Rules (spec 8.1): `raised` includes verdicts on newly added entries (after their `DevicesChanged`); `updated` only on a `code` or `severity` change (D-10 adds culprit to the fingerprint; a culprit-only change therefore fires `updated` too, an inferred extension the planner should keep since FIX-11 can flip culprit with no code change); removed entries emit no `cleared`.
- `Generation` (spec 2.3): 0 before the first enumeration, 1 after the initial one, then +1 only on a refresh that emits at least one Devices6 signal; not persisted. Store `generation: u32` and `verdict_since: BTreeMap<(String, &'static str), u32>` in `State`. `since_generation` is the generation in which the current `code`+`severity` began; verdicts present at start carry `1`.
- `DevicesChanged changed` uses a fingerprint WITHOUT verdict codes (spec 8.2: "a verdict-only change is a `VerdictChanged`, not also a `changed`"), while Devices5's fingerprint includes `usb_link_verdict` [VERIFIED: src/sysfs/manager.rs:212-218 `const FINGERPRINTED_PROPERTY_KEYS: [&str; 5] = [ "data_role", "usb_link_verdict", "port.peer_state", "power.source", "kernel.quirks", ];`]. Compute a second id list (e.g. `state_changed`) with `usb_link_verdict` excluded, and leave Devices5's `changed` as is.

### Pattern 6: Two interfaces on one path with zbus 5.13.2 (WIRE-04)

- `connection::Builder::serve_at` "will replace any previously added interface with the same name at the same path" [VERIFIED: zbus-5.13.2/src/blocking/connection/builder.rs:156-161]; different interface names coexist. So: `.serve_at(OBJECT_PATH, DevicesIface { state: state.clone() })?.serve_at(OBJECT_PATH, Devices6Iface { state })?`.
- Property change-signal annotations come from `#[zbus(property(emits_changed_signal = "const"))]` / `"false"`; zbus documents `"true"`, `"invalidates"`, `"const"`, `"false"` [VERIFIED: zbus_macros-5.13.2/src/lib.rs:69-77]. Spec section 11 wants `Version`, `SchemaVersion`, `Features` = `const` and `DeviceCount`, `Generation` = `false`.
- zbus 5.13.2 `#[interface]` has no interface-level annotation argument (only `name`, `spawn`, `proxy`, `introspection_docs`, `crate`) [VERIFIED: zbus_macros-5.13.2 source, read before compaction]. The Deprecated annotation cannot be emitted by the macro. Spec section 10 fallback order: hand-written introspection override, else docs-only [VERIFIED: DBUS-V6-DESIGN-SPEC.md section 10 "If it cannot, Phase 3 records the alternative it uses, in this order of preference (inferred): a hand-written introspection override for the Devices5 element, else the deprecation stated in the `src/dbus.rs` module docs, the README and the CHANGELOG only."]. Recommend docs-only (see Alternatives); record it in the CHANGELOG and module docs. This also satisfies D-14 ("otherwise skipped").
- `GetDevice` unknown id -> `org.usbeehive.Error.NoSuchDevice`: use `#[derive(zbus::DBusError)] #[zbus(prefix = "org.usbeehive.Error")] enum Devices6Error { #[zbus(error)] ZBus(zbus::Error), NoSuchDevice(String) }` [VERIFIED: zbus_macros-5.13.2/src/lib.rs:418-440 documents `prefix` and `#[zbus(error)]`].
- Signals: `#[zbus(signal)] async fn verdict_changed(emitter: &SignalEmitter<'_>, id: &str, family: &str, change: &str, verdict: BTreeMap<String, OwnedValue>) -> zbus::Result<()>;` and `devices_changed(emitter, generation: u32, kind: &str, root_id: &str, members: Vec<(String, String)>, detail: BTreeMap<String, OwnedValue>)`. Signal method names map to `VerdictChanged` / `DevicesChanged` by zbus's PascalCase conversion, which the Devices5 signals already rely on.
- Emission today: `emit_signals` resolves `object_server.interface::<_, DevicesIface>(OBJECT_PATH)` [VERIFIED: src/bin/usbeehived.rs:170] and calls the generated signal fns with `block_on`. Moving it to `dbus/emit.rs` (D-02) makes it testable; the binary keeps only connection setup. Order per spec 8.2: `Generation` increments, then `DevicesChanged` (`removed`, then `added`, then `changed`), then `VerdictChanged` in snapshot order. `RefreshReason::Initial` sets generation 1 and emits nothing (the daemon already skips signals on Initial: `if matches!(reason, RefreshReason::Initial)` [VERIFIED: src/bin/usbeehived.rs:139]).
- `Refresh()` on Devices6 returns the generation; it must run the same diff/emission path as the watch loop, or a manual refresh would swallow transitions. Simplest: the method calls `state.refresh()` and then `emit::emit_all(...)` with the interface's own `SignalEmitter` (`#[zbus(signal_emitter)] emitter: SignalEmitter<'_>` parameter). Check how Devices5 `Refresh` handles this today and mirror it; Devices5's must not change behavior.
- `Features` this phase: section names actually populated (`identity`, `link`, `topology`, `power`, `typec`, `cable`, `kernel`, `verdicts`, plus `trust` if Open Question 1 resolves that way) and `verdict:charging`, `verdict:data_rate` [VERIFIED: spec 2.3 `Features` row naming scheme].
- `notable` (spec 8.2 skeleton): from `topology.connect_type`: `false` when the entry's port is `hardwired`, and `false` for every `changed` event; `reason`: `hotplug` for watch refreshes, `refresh` for the `Refresh()` method, `state_change` for a `changed` event without hotplug (best effort).

### Pattern 7: Clock-injected debounce (MODEL-05)

The starvation bug is one line: every event pushes the deadline out.
```rust
// Source: src/watch.rs:244-252 [VERIFIED]
if (pfds[0].revents & libc::POLLIN) != 0 {
    watcher.drain();
    dirty = Some(Instant::now() + debounce);
}
if let Some(deadline) = dirty {
    if Instant::now() >= deadline {
        on_refresh(RefreshReason::Hotplug)?;
        dirty = None;
    }
}
```
Replace `dirty` with a pure struct:
```rust
// src/watch.rs [ASSUMED shape]
pub struct Debounce { debounce: Duration, max_latency: Duration, first: Option<Instant>, last: Option<Instant>, timer: Option<Instant> }
impl Debounce {
    pub fn on_event(&mut self, now: Instant) { self.first.get_or_insert(now); self.last = Some(now); }
    pub fn set_timer(&mut self, at: Option<Instant>) { self.timer = at; }
    /// Earliest instant at which `due` can become Some; drives the poll timeout.
    pub fn next_deadline(&self) -> Option<Instant> { /* min(last+debounce, first+max_latency, timer) */ }
    /// Returns the reason to refresh now and resets state.
    pub fn due(&mut self, now: Instant) -> Option<RefreshReason> { /* Hotplug if pending and (now>=last+debounce || now>=first+max_latency); else Timer if now>=timer */ }
}
```
Unit tests feed synthetic `Instant`s (`base + Duration::from_millis(n)`), so they never sleep. Required cases: a single event refreshes after `debounce`; events every `debounce/2` for longer than `max_latency` still refresh at `first + max_latency`; a timer wake with no events yields `Timer`; an event before a pending timer yields one `Hotplug` refresh (not two).

Signature: today's callback is `F: FnMut(RefreshReason) -> io::Result<()>` [VERIFIED: src/watch.rs:191-193]. `run_loop_with` takes `FnMut(RefreshReason) -> io::Result<Option<Instant>>`; `run_loop(debounce, f)` becomes `run_loop_with(WatchConfig { subsystems: WatcherConfig::default().subsystems, debounce, max_latency: <cap> }, |r| f(r).map(|()| None))`. `Watcher::new()` is hard-coded inside `run_loop`; `run_loop_with` constructs the watcher from the config's subsystem list.

`RefreshReason` is a public exhaustive enum `{ Initial, Hotplug }` [VERIFIED: src/watch.rs:260-265]. Adding `Timer` breaks the exhaustive `match` in `examples/print_changes.rs:18-25` (`RefreshReason::Initial => ...`, `RefreshReason::Hotplug => ...`) [VERIFIED]; update the example in the same commit and mark the enum `#[non_exhaustive]` so Phase 8 can add reasons. `src/main.rs:160` uses `matches!(reason, RefreshReason::Hotplug | RefreshReason::Initial)` [VERIFIED] and compiles unchanged; whether the CLI `--watch` screen clear should also happen on `Timer` is moot because the CLI never requests a timer.

### Anti-Patterns to Avoid
- **Storing verdict envelopes on `DeviceSummary`:** goes stale when tests or later phases mutate typed fields; derive on demand.
- **Parsing `properties` strings back into Devices6 typed values:** the Devices6 builders get `&DeviceSummary` plus `&BuildContext`; read typed fields and `Topology`, and only fall back to properties for keys that exist nowhere else.
- **`format!("{:?}")` for wire tokens:** D-11 forbids it; Debug names are PascalCase and change with refactors.
- **Adding fields to `DevicesIface`:** breaks the frozen struct literal in `tests/dbus_interface.rs:81`.
- **Naming a culprit from `port_peer_id` / `_PLD` joins:** D-06/MODEL-01. Peer links may only attach facts; FIX-11 uses the ancestor chain, BOS, and the companion port's state as evidence that the SuperSpeed half is missing (state is a fact about the link, not a join).
- **Putting `HashMap` into wire values:** nondeterministic order breaks golden-style assertions; use `BTreeMap`.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| D-Bus `a{sv}` / `aa{sv}` / struct encoding | Manual signature strings or byte packing | `zvariant::{OwnedValue, Value, Type}` with `BTreeMap<String, OwnedValue>` and `#[derive(Serialize, Deserialize, Type)]` on the entry struct | zvariant computes signatures from types; `BTreeMap` has a `Type` impl and a dict conversion [VERIFIED: zvariant-5.9.2/src/type/libstd.rs:217, dict.rs:268,300] |
| D-Bus error names | Returning `zbus::fdo::Error::Failed("no such device")` | `#[derive(DBusError)]` with `prefix = "org.usbeehive.Error"` | Gives the exact spec error name `org.usbeehive.Error.NoSuchDevice` |
| Introspection XML for tests | String-building expected XML | `zbus::object_server::Interface::introspect_to_writer(&iface, &mut s, 0)` | Exercises the macro output the daemon serves [VERIFIED: zbus-5.13.2/src/object_server/interface/mod.rs:140] |
| Bracketed choice parsing | A second parser next to `typec::bracketed` | One pure `parse_bracketed(&str) -> Option<BracketedAttr>` in `sysfs/reader.rs`; keep `typec::bracketed` as is (its "raw string when no brackets" fallback is relied on) | Two parsers drift |
| Hub chain walking | Recursion over the cloned `children` tree | `Topology` index over the flat list + `parent_bus_port()` | The cloned tree is for output; parent lookups are O(1) in the index |

**Key insight:** every hard part of this phase (signatures, error names, introspection) is already solved by the locked zbus/zvariant versions; hand-rolled versions would diverge silently from what `gdbus introspect` shows.

## FIX-11 Decision Procedure

Inputs per USB device D: `D.data_rate` (from `bos::evaluate`), `Topology::hub_chain(D)` (nearest-to-root first), each hub's `speed`, `version`, `bos`, `port_peer_state`, and the container ids of all hubs.

1. Applies only when D's verdict is `BelowCapability` or `Degraded`, D negotiated <= 480 Mbps, and D's BOS capability >= 5000 Mbps. Otherwise culprit `none` (AtCapability) or `unknown`, as today. A `no_bos` quirk on D already yields `Unknown`.
2. Walk the hub chain top-down. For each hub H with negotiated speed <= 480 Mbps:
   a. **H shows SuperSpeed evidence** (H's BOS `max_capable_mbps() >= 5000`, or H's `version` >= 3.0): H is the USB 2 half of a SuperSpeed hub. If its SuperSpeed twin is NOT enumerated, result: culprit `unknown`, `companion_missing = true`; Devices5/Devices6 text points at the missing SuperSpeed link (cable or host port), never the hub. Twin evidence, any one suffices: another hub on a different bus with the same nonzero BOS container id; H's own port peer in state `configured` or `suspended` (the SuperSpeed half attached on the companion port). A port peer in `not attached` state is positive evidence of a missing twin. If the twin IS enumerated, H is not the limiter: continue to the next hub down.
   b. **H shows no SuperSpeed evidence:** H is a USB 2.0 hub. Result: culprit `hub`, `limiting_hub_id = "usb:<H.bus_port>"`. Stop.
3. No hub matched: culprit `unknown` (the existing "faster port or cable" text stays for Degraded).

Kernel basis for peer evidence: an external hub's downstream ports get a `peer` link only when the hub's upstream port has a peer whose child is an enumerated hub; root ports are paired via the HCD's shared HCD regardless of attachment [CITED: github.com/torvalds/linux drivers/usb/core/port.c `find_and_link_peer`]. So a peer on a root port proves nothing by itself; its `state` does.

Why BOS identifies the USB 2 half: USB 3.x devices, including USB 3 hubs operating at high speed, report a BOS with a SuperSpeed USB Device Capability; a USB 2.0-only hub reports at most a USB 2.0 Extension [ASSUMED: from USB 3.x spec knowledge, not re-read this session]. The `usb_behind_hub` hub has no BOS and `version` 2.10 (golden list `USB 2.1`, `VID:PID 0bda:5411` [VERIFIED: tests/golden/usb_behind_hub.list.txt]), so it is a USB 2.0 hub and step 2b applies: culprit hub. The real RTS5411 is the USB 2 half of a USB 3 hub [ASSUMED]; the fixture models a plain USB 2.0 hub, matching its doc comment and the spec's worked example.

Text (Devices5 typed `detail`, a reviewed change): for culprit hub, replace the Degraded remedy with e.g. "Limited by the USB 2.0 hub it is connected through (<hub name>), which runs at 480 Mbps"; for companion-missing, "Only the USB 2 half of the hub enumerated; the SuperSpeed link (cable or host port) is not connected". `BelowCapability` detail ("Vendor declares full functionality from {} — not a fault" [VERIFIED: src/bos.rs:842]) carries no remedy; recommend leaving it unchanged on Devices5 and expressing the hub only through `culprit`/`limiting_hub_id` (smallest golden diff). The current golden `usb_behind_hub.json` `dataRate` is BelowCapability with that detail [VERIFIED: tests/golden/usb_behind_hub.json:85-94], so SC2 ("is told the hub limits it, not 'use a faster port or cable'") is NOT exercised by any existing fixture. Add a Degraded scenario.

`DataRateAssessment` gains additive fields (`culprit`, `limiting_hub_id: Option<String>`, `companion_missing: bool`). It derives `Serialize` and the CLI JSON embeds it via `serde_json::to_value` (output.rs:615-619), and `model.json` embeds the whole summary, so every scenario with a `dataRate` shows the new fields. Use `#[serde(skip_serializing_if = "Option::is_none")]` on `limiting_hub_id` and `skip_serializing_if` on a false `companion_missing` to keep the diff to `culprit` plus the hub fields where they apply. `evaluate()` itself stays topology-free; attribution is a second function `bos::attribute(assessment, chain) -> DataRateAssessment` called from the `_in` constructor only.

## Golden Impact (what will and will not change)

16 scenarios; views `tree.txt`, `list.txt`, `json`, `model.json`, plus `list-raw.txt` / `json-raw.json` for `hostile_strings` [VERIFIED: ls tests/golden]. USB-carrying scenarios: only `usb_behind_hub` and `hostile_strings`; all 14 Type-C scenarios have `"data_rate": null` [VERIFIED: grep tests/golden/*.model.json].

| Cause | Files that change | Files that must NOT change |
|-------|-------------------|----------------------------|
| Module splits (plans 1-2) | none | all 67 golden files |
| Hub depth in `properties` (D-07) | `usb_behind_hub.{json,model.json,list.txt}`, `hostile_strings.{json,model.json,list.txt,list-raw.txt,json-raw.json}` | every `tree.txt`; all Type-C scenarios |
| FIX-11 culprit fields | `usb_behind_hub.{json,model.json}` (`dataRate` / `data_rate`), `hostile_strings` json/model only if its device has a `dataRate` | `list.txt` (list prints the property `usb_link_verdict`, not the culprit) |
| New scenarios | new files only: e.g. `ss_degraded_behind_usb2_hub.*`, `dock_companion_only.*` | — |
| Envelope / Devices6 | none (Devices6 is not a golden view) | all |

The fixture builder already has what the new scenarios need: `UsbDeviceFixture`, `write_hub_port`, `link_port_peer`, `link_device_port`, `write_maxchild`, `write_bos`, `TempRoot` [VERIFIED: tests/golden.rs, read before compaction]. `dock_companion_only`: hub `2-1` at 480 Mbps with a BOS carrying a SuperSpeed capability and a container id, its upstream port `usb2-port1` peered to `usb3-port1` in state `not attached`, no `3-1` hub, and a SuperSpeed-capable device `2-1.1` behind it.

## Common Pitfalls

### Pitfall 1: The struct literal in the frozen test
**What goes wrong:** Adding a `generation` field to `DevicesIface` or making `state` private breaks `tests/dbus_interface.rs`, which may not be edited.
**How to avoid:** Generation and `verdict_since` live in `State`. Keep `pub state: Arc<Mutex<State>>` as the only field. `State::new(mgr)` keeps its signature; new fields initialize in `new`.
**Warning signs:** Any diff to `tests/dbus_interface.rs`; compile error E0063 in that file.

### Pitfall 2: `super::*` in moved unit tests
**What goes wrong:** Tests moved into `dbus/v5.rs` or `summary/usb.rs` reference names that are now in a sibling module; adding the imports at module level triggers unused-import warnings in non-test builds, and clippy `-D warnings` fails.
**How to avoid:** Add `#[cfg(test)] use ...;` lines, or `use super::super::...` inside the test module. Run the gate under all three feature sets because `dbus` modules compile only with `--features dbus`.

### Pitfall 3: New properties leaking into Devices5
**What goes wrong:** `topology.hub_depth_*` in `properties` appears in Devices5 `ListDevices` output; no frozen test may catch it (they use Type-C fixtures), but it breaks the "byte-identical except FIX values" contract.
**How to avoid:** Implement the spec's 54-key allowlist constant next to the Devices5 conversion, plus a unit test that builds a summary with an extra key and asserts it does not reach `DeviceEntry`, and a test that all 54 keys pass through. The 54 keys are exactly the first-column keys of spec table 6.2 (30 USB + 19 Type-C + `transport.usb4` + the four Phase 1 keys) [VERIFIED: DBUS-V6-DESIGN-SPEC.md 6.2, 54 rows counted this session; source pushes in src/summary.rs:642-1234]. `transport.*` keys are pushed through computed `active_key` / `advertised_key` variables (summary.rs:995-997), so list them explicitly rather than by prefix.
**Warning signs:** A Devices5 test or `examples/dbus_client.rs` output showing a `topology.` key.

### Pitfall 4: `#![allow(missing_docs)]` scope after the split
**What goes wrong:** The zbus macro generates items without docs; once `dbus.rs` becomes `dbus/mod.rs` + children, an `allow` only in one child leaves the others warning (and `cargo doc -D warnings` / clippy fail).
**How to avoid:** Keep `#![allow(missing_docs)]` as the inner attribute of `dbus/mod.rs`; inner attributes on a module apply to its children.

### Pitfall 5: Watch default subsystems
**What goes wrong:** D-16 asserts the default is five subsystems "so behavior is unchanged". The code's default is two: `subsystems: vec!["usb".into(), "typec".into()],` [VERIFIED: src/watch.rs:64-70]. Changing the default to five would make the CLI `--watch` and the daemon refresh on every `power_supply` battery uevent, which is a behavior change in a "no behavior change" refactor.
**How to avoid:** Keep `WatcherConfig::default()` at `usb`, `typec`. Let the daemon pass its own list; Phase 4 adds `power_supply`, Phase 5 `thunderbolt`, Phase 6 `net`, Phase 7 `drm` to the daemon's list (one line each). See Open Question 3.

### Pitfall 6: Signals on the initial refresh and on manual `Refresh()`
**What goes wrong:** Spec forbids replay on start; Devices6 `Generation` must become 1 silently. A `Refresh()` call that refreshes state without running the diff/emit path loses transitions.
**How to avoid:** One `State::refresh_and_diff()` used by both the watch loop and both `Refresh` methods; emission in `emit.rs`, skipped only for `Initial`.

### Pitfall 7: Lock held across signal emission
**What goes wrong:** Holding the `State` mutex while calling `block_on(signal(...))` can deadlock if a client's method call (which locks `State`) is dispatched on the same executor.
**How to avoid:** Compute everything needed for emission (entries, envelopes, generation) while locked, drop the guard, then emit. Mirror what `usbeehived::emit_signals` does today and keep that structure in `emit.rs`.

### Pitfall 8: `OwnedValue` construction is fallible
**What goes wrong:** zvariant 5 has no `From<u32> for OwnedValue`; the conversion is `Value::from(x).try_into_owned()`, which "can currently only fail on Unix platforms for [`Value::Fd`] variant" [VERIFIED: zvariant-5.9.2/src/value.rs:215-262]. Unwrapping in library code violates the panic-free rule in spirit.
**How to avoid:** A helper `fn ov(v: impl Into<Value<'static>>) -> Option<OwnedValue>` that drops the key on error (absence = unknown is the spec rule anyway). No fds are ever built.

### Pitfall 9: Nested dict deserialization in tests
**What goes wrong:** zbus/zvariant issue with nested `DeserializeDict` (zbus#1819) bites tests that try to deserialize sections into typed structs.
**How to avoid:** Tests read sections as `BTreeMap<String, OwnedValue>` and convert leaf values with `u32::try_from(&ov)` / `<&str>::try_from(&ov)`.

### Pitfall 10: FIX-11 firing on the legacy path
**What goes wrong:** If `from_usb_device` (no topology) builds an empty chain and treats "no hub" as "culprit unknown, new text", old unit tests change.
**How to avoid:** With `ctx.topology == None`, skip attribution entirely and keep today's assessment byte-for-byte.

## Code Examples

### Pure bracketed parser + reader helpers (MODEL-04)
```rust
// src/sysfs/reader.rs [ASSUMED shape; pattern mirrors typec::bracketed at src/typec.rs:198-205]
/// A sysfs choice list such as `[fixed] variable` or `none [usb] dp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BracketedAttr { pub selected: String, pub options: Vec<String> }

/// Parse a choice list. `None` when no token is bracketed.
pub fn parse_bracketed(s: &str) -> Option<BracketedAttr> {
    let mut selected = None;
    let mut options = Vec::new();
    for tok in s.split_whitespace() {
        if let Some(inner) = tok.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            if selected.is_none() { selected = Some(inner.to_string()); }
            options.push(inner.to_string());
        } else {
            options.push(tok.to_string());
        }
    }
    selected.map(|selected| BracketedAttr { selected, options })
}

/// Read a bracketed attribute through the reader.
pub fn read_bracketed(path: impl AsRef<Path>) -> Option<BracketedAttr> {
    read_attr(path).and_then(|s| parse_bracketed(&s))
}

/// Basename of a symlink's target (`driver` -> "xhci_hcd"). `None` if missing or not a link.
pub fn resolve_link(path: impl AsRef<Path>) -> Option<String> {
    read_link(path)?.file_name()?.to_str().map(str::to_owned)
}
```
`read_link` already exists: `pub fn read_link(path: impl AsRef<Path>) -> Option<PathBuf> { fs::read_link(path).ok() }` [VERIFIED: src/sysfs/reader.rs:173-175]. Confirm `read_attr`'s exact signature and trimming before relying on it [ASSUMED]. Tests use the existing `tempdir_lite` module and `std::os::unix::fs::symlink`. Raw bypasses to reroute through the reader in the same plan (MODEL-04 says all reads go through it): `src/sysfs/usb.rs` lines 40 (`fs::read_dir`), 53, 104, 117 (`fs::read_link`), `src/sysfs/typec.rs` lines 82 (`std::fs::canonicalize`), 151 (`std::fs::read_link`) [VERIFIED: read before compaction]. Each is a mechanical swap to `reader::subdirs`/`entries`/`read_link`/`resolve_link`/`canonicalize`; goldens must stay identical.

### Devices6 entry and section building (WIRE-04)
```rust
// src/dbus/v6.rs [ASSUMED shape; types verified to exist in zvariant 5.9.2]
use std::collections::BTreeMap;
use zbus::zvariant::{OwnedValue, Type, Value};
use serde::{Deserialize, Serialize};

pub type SectionMap = BTreeMap<String, OwnedValue>;

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct Entry {
    pub id: String, pub category: String, pub status: String,
    pub headline: String, pub subtitle: String, pub icon: String,
    pub sections: BTreeMap<String, OwnedValue>,   // a{sv}
}
// unit test: assert_eq!(<Entry as Type>::SIGNATURE.to_string(), "(ssssssa{sv})");

pub(crate) fn ov(v: impl Into<Value<'static>>) -> Option<OwnedValue> { v.into().try_into_owned().ok() }

type SectionBuilder = fn(&DeviceSummary, &BuildContext<'_>) -> Option<(&'static str, SectionMap)>;
pub(crate) const SECTION_BUILDERS: &[SectionBuilder] = &[
    v6_core::identity, v6_core::link, v6_core::topology, v6_core::power,
    v6_core::typec, v6_core::cable, v6_core::kernel,
    // Phase 4: v6_battery::battery,
    // Phase 6: v6_network::network,
    // Phase 7: v6_display::display,
    verdicts_section,   // always last; built from DeviceSummary::verdicts()
];
```
Sections that build an empty map return `None` (spec 2.2: absent, not empty). `verdicts` is `aa{sv}`: `Vec<SectionMap>` wrapped with `ov(Value::from(vec))`. Every enum value goes through an explicit `match` to its section-4 token (spec section 13 Phase 3: "with every enum as an explicit `match` to the tokens of section 4"). Which keys each section carries this phase: every row of spec section 5 whose "since" column says Phase 3 (86 rows tagged `| 1 | Phase 3`, a superset including the deferred `hub_power` and `trust` rows) [VERIFIED: grep count this session].

### Devices6 interface skeleton
```rust
// src/dbus/v6.rs [ASSUMED shape; attribute syntax VERIFIED in zbus_macros-5.13.2 docs]
pub struct Devices6Iface { pub state: Arc<Mutex<State>> }

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.usbeehive.Error")]
pub enum Devices6Error { #[zbus(error)] ZBus(zbus::Error), NoSuchDevice(String) }

#[zbus::interface(name = "org.usbeehive.Devices6")]
impl Devices6Iface {
    fn list_devices(&self) -> Vec<Entry> { .. }
    fn get_device(&self, id: &str) -> Result<Entry, Devices6Error> { .. }
    fn refresh(&self /* + #[zbus(signal_emitter)] emitter */) -> u32 { .. }
    fn snapshot_json(&self) -> String { .. }
    #[zbus(property(emits_changed_signal = "const"))] fn version(&self) -> String { env!("CARGO_PKG_VERSION").into() }
    #[zbus(property(emits_changed_signal = "false"))] fn device_count(&self) -> u32 { .. }
    #[zbus(property(emits_changed_signal = "const"))] fn schema_version(&self) -> u32 { 1 }
    #[zbus(property(emits_changed_signal = "false"))] fn generation(&self) -> u32 { .. }
    #[zbus(property(emits_changed_signal = "const"))] fn features(&self) -> Vec<String> { .. }
    #[zbus(signal)] async fn verdict_changed(e: &SignalEmitter<'_>, id: &str, family: &str, change: &str, verdict: SectionMap) -> zbus::Result<()>;
    #[zbus(signal)] async fn devices_changed(e: &SignalEmitter<'_>, generation: u32, kind: &str, root_id: &str, members: Vec<(String, String)>, detail: SectionMap) -> zbus::Result<()>;
}
```
Argument names in introspection come from the Rust parameter names; spec section 11 names them `id`, `family`, `change`, `verdict`, `generation`, `kind`, `root_id`, `members`, `detail`, and the method out-args `entries`, `entry`, `generation`, `json`. Out-arg names need `#[zbus(out_args("entries"))]` [ASSUMED: attribute name; confirm against zbus_macros-5.13.2 docs before relying on it]; the introspection test pins whatever is produced against spec section 11.

### Introspection test (no bus needed)
```rust
// tests/dbus_v6_interface.rs [ASSUMED shape; method VERIFIED at zbus-5.13.2/src/object_server/interface/mod.rs:140]
use zbus::object_server::Interface;
let mut xml = String::new();
iface.introspect_to_writer(&mut xml, 0);
assert!(xml.contains(r#"<interface name="org.usbeehive.Devices6">"#));
assert!(xml.contains(r#"<property name="Generation" type="u" access="read">"#));
```

### Manual daemon smoke (SC4)
```bash
dbus-run-session -- sh -c 'target/debug/usbeehived & sleep 1; \
  gdbus introspect --session --dest org.usbeehive.Devices --object-path /org/usbeehive/Devices; \
  busctl --user call org.usbeehive.Devices /org/usbeehive/Devices org.usbeehive.Devices6 ListDevices'
```
(`usbeehived` CLI flags for "run in foreground" must be checked against `src/bin/usbeehived.rs` before writing the plan step; `busctl --user` inside `dbus-run-session` may need `--address=$DBUS_SESSION_BUS_ADDRESS`.)

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| Positional D-Bus tuples, interface bump per field (Devices1..5) | Typed core `(ssssssa{sv})` + `a{sv}` sections, additive `SchemaVersion` | Devices6 design, Phase 2 | No new interface for later phases; they add keys |
| Per-family signal pairs (`CapabilityDegraded`, `DataRateDegraded`) | One `VerdictChanged` keyed `(id, family)` | Phase 3 | Phases 4-8 add families with no signal or diff change |
| Trailing-only debounce | Debounce with max-latency cap + timer wake | Phase 3 | Chatty hubs cannot starve refresh; Phase 4 HoldFilter can schedule re-checks |

**Deprecated/outdated:**
- `zbus::SignalContext` (zbus 4) is `SignalEmitter` in zbus 5; the code already uses `signal_emitter()` [VERIFIED: usbeehived.rs uses `signal_emitter()`, read before compaction].

## Proposed File-Touch Map for Phases 4-8

Goal: after Phase 3, each feature phase owns its own files and touches shared files with one line each. Shared hot spots are listed so the merge order (one worktree at a time, per ROADMAP parallelism notes) is planned, not discovered.

| Phase | Owned files (new) | One-line touches in shared files |
|-------|-------------------|----------------------------------|
| 4 Battery charging | `src/battery.rs` (pure codes, precedence), `src/sysfs/battery.rs` (uses `read_bracketed` for `charge_behaviour`/`charge_types`), `src/live/hold.rs` (HoldFilter, uses the timer wake), `src/dbus/v6_battery.rs`, fixtures + goldens of its own | `summary/typec.rs` (one call), `diagnostic.rs` / `verdict.rs` (charging precedence), `summary/context.rs` (`power` field), `sysfs/manager.rs` (read power_supply once per refresh), `dbus/v6.rs` (registry line), `Features`, daemon subsystem list (`power_supply`) |
| 5 TB link, data_link, trust | `src/thunderbolt.rs` additions, `src/sysfs/thunderbolt.rs` additions, `src/datalink.rs`, `src/trust.rs`, `src/emarker.rs`, `src/vendor.rs` + `src/sysfs/hwdata.rs`, `src/summary/tb.rs`, `src/dbus/v6_link_tb.rs`, `src/dbus/v6_trust.rs` | `topology.rs` (TB section: route tree, `via`), `summary/context.rs` (`vendors`), `summary/mod.rs` (`Category`/id prefix `tb:` if TB becomes entries), `verdict.rs` (families `data_link`, `cable_trust`), registry lines, `Features`, daemon subsystem list (`thunderbolt`) |
| 6 Network | `src/net.rs`, `src/sysfs/net.rs` (uses `resolve_link`), `src/sysfs/probe.rs` (ethtool), `src/dbus/v6_network.rs` | `summary/usb.rs` (one call), `summary/context.rs` (`net`), `verdict.rs` (family `network`), registry line, `Features`, daemon subsystem list (`net`) |
| 7 Display | `src/edid/*`, `src/sysfs/drm.rs`, `src/summary/display.rs`, `src/dbus/v6_display.rs` | `topology.rs` (DRM join section), `summary/typec.rs` (DP lanes line), `summary/context.rs` (`displays`), `verdict.rs` (family `display`), registry line, `Features`, daemon subsystem list (`drm`) |
| 8 Live grouping, fault | `src/live/{group,sequence,history}.rs` | `dbus/emit.rs` (grouping, `reconnected`), `bin/usbeehived.rs` (debounce 1.5 s per LIVE-01), `verdict.rs` (family `fault`), `sysfs/manager.rs` diff (`reconnected` pairing) |

Every phase also touches: `tests/golden/` (its own new scenarios; existing goldens only for reviewed diffs), `CHANGELOG.md` `[Unreleased]`, the spec key table if it adds keys, `src/lib.rs` (one `pub mod` line), and `src/output.rs` `device_json` / list labels. To cut collisions further, Phase 3 can pre-create these hot spots as append-friendly lists: the registry table with one line per section and a trailing `verdicts_section`; `Family` enum and `wire_token` with all eight spec families already present (tokens are spec-locked, so adding them early is not a scope change, only `verdicts()` decides what is produced); `BuildContext` with commented placeholders; and the daemon's subsystem list as a `const` slice.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | A separate struct is needed for Devices6 (two `#[interface]` impls on one type cannot both be served) | Alternatives | Low: a separate struct is correct either way |
| A2 | `TypeCPort`, `PowerDeliveryPort`, `ThunderboltRouter` are core (non-`sysfs`-gated) types usable by the always-compiled `topology.rs` | Pattern 2 | Medium: if gated, `Topology` needs `#[cfg(feature = "sysfs")]` parts or the types move |
| A3 | USB 3.x hubs' USB 2 halves report a SuperSpeed capability in BOS; USB 2.0-only hubs do not | FIX-11 | Medium: if some docks' USB 2 halves omit it, companion-missing falls back to the peer-state and container-id evidence, else to culprit hub (wrong party). Hardware UAT needed |
| A4 | Real RTS5411 (0bda:5411) is the USB 2 half of a USB 3 hub | FIX-11 | Low: the fixture is a modeled USB 2.0 hub either way |
| A5 | `#[zbus(out_args(...))]` is the attribute for out-arg names in zbus 5.13.2 | Code Examples | Low: introspection test catches it; arg names are cosmetic for clients using signatures |
| A6 | `read_attr` trims and returns `Option<String>` | Code Examples | Low: compile error reveals it |
| A7 | Shapes of `Topology`, `BuildContext`, `Debounce`, `Entry` | Patterns | Low: Claude's discretion per CONTEXT |
| A8 | A culprit-only change fires `VerdictChanged updated` (D-10 adds culprit to the fingerprint; spec 8.1 says code or severity) | Pattern 5 | Low: an extra `updated`; clients notify only on `warning` |
| A9 | Holding the State lock across `block_on(signal)` can deadlock | Pitfall 7 | Low: the recommended structure avoids it regardless |

## Open Questions (RESOLVED)

1. (RESOLVED, CONTEXT D-21) **`hub_power` family and `trust` section: spec says Phase 3, CONTEXT does not.**
   - What we know: design spec section 13 lists for Phase 3 "the `charging`, `data_rate` and `hub_power` families" and the `trust` section "(existing flags as `trust.flags`)", plus `topology.parent_id`, `topology.typec_port_id` and the Devices5 allowlist. U-01 (a user decision) says the daemon owns `hub_power`. CONTEXT D-12 says "Implemented exactly per DBUS-V6-DESIGN-SPEC" yet lists sections without `trust`; the CONTEXT deferred list moves `hub_power` to "Phases 8 and later", and ROADMAP Phase 8 does not mention it, so it can be dropped silently.
   - Recommendation: include `topology.parent_id`, `topology.typec_port_id` and the allowlist (spec keys, cheap from `Topology`, and the allowlist is required by Pitfall 3). Escalate `hub_power` and `trust` to the orchestrator as a scope question: either add them to Phase 3 (both are small: `hub_power` is a comparison of two existing numbers; `trust.flags` maps three existing flags), or record them explicitly in the ROADMAP for Phases 5 (`trust`) and 8 (`hub_power`) so they are not lost. Pre-registering the `hub_power` family token (no producer) is harmless either way.

2. (RESOLVED, CONTEXT D-20) **External hub depth rule.**
   - What we know: kernel `removable` is relative to the parent port, so a per-hub "fixed means host-internal" rule miscounts dock-internal hubs; fixtures cannot tell the rules apart.
   - Recommendation: implement the prefix rule (host-internal only while the whole chain from the root down is fixed/hardwired) as the faithful reading of D-07's "hubs built into the host"; mark it inferred; verify on real hardware at UAT (a laptop with an internal hub plus an external dock).

3. (RESOLVED, CONTEXT D-18) **Default watch subsystems.**
   - What we know: code default is `usb`, `typec`; D-16 claims five.
   - Recommendation: keep the code default; the daemon passes its own list, extended by each feature phase. This keeps D-16's stated intent ("behavior is unchanged").

4. (RESOLVED, CONTEXT D-19) **Debounce value in Phase 3.**
   - What we know: D-16 suggests the daemon passes 1.5 s debounce with a 5 s cap; spec section 10 ties the 500 ms to 1.5 s change to LIVE-01 (Phase 8) and calls it "the only Devices5 behavior change that is not a value fix".
   - Recommendation: Phase 3 keeps the 500 ms debounce everywhere and adds the 5 s max-latency cap (a pure safety bound); Phase 8 switches to 1.5 s with its settle window.

5. (RESOLVED, CONTEXT D-21 (no via)) **`topology.via`.**
   - What we know: spec section 13 lists resolving `via` for a Thunderbolt dock's own xHCI and display joins as Phase 3 research; there are no `tb:` or `drm:` entries until Phases 5 and 7.
   - Recommendation: no `via` in Phase 3 (no target entry exists to point at); Phase 5 adds it in the `topology.rs` TB section.

6. **Devices5 Deprecated annotation.**
   - Resolved: zbus 5.13.2 cannot emit it; use the docs-only fallback (module docs, README, CHANGELOG) and say so in the CHANGELOG, per spec section 10 and D-14.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo / rustc (stable) | all gates | yes | 1.99.1 | — |
| Rust 1.85 toolchain | MSRV gate | yes | 1.85 (also 1.87-1.89, nightly) | — |
| libudev | `watch` feature | yes | 259 | — |
| dbus-run-session, dbus-daemon | Devices6 manual smoke | yes | — | Introspection unit tests |
| gdbus, busctl | Devices6 manual smoke | yes | — | — |
| USB dock / USB 3 hub hardware | FIX-11 and external depth UAT | not on the dev box (no Type-C/PD/TB hardware per STATE.md) | — | Fixture goldens; human UAT |

Versions were probed earlier in this session [VERIFIED: command probes, before compaction].

**Missing dependencies with no fallback:** none for automated gates.
**Missing dependencies with fallback:** dock hardware for FIX-11 and external-depth UAT (human checkpoint).

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust built-in test harness (`cargo test`), golden harness `tests/golden.rs` |
| Config file | none (Cargo) |
| Quick run command | `cargo test --lib <module>::` or `cargo test --test golden` |
| Full suite command | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus` plus fmt, both clippy lines, both rustdoc lines, `cargo +1.85 build --locked --all-features` |

### Phase Requirements -> Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| MODEL-03 | Splits change nothing | golden + existing unit | `cargo test --test golden && cargo test --all-features` (goldens byte-identical, no `USBEEHIVE_UPDATE_GOLDEN`) | yes |
| MODEL-03 | Frozen Devices5 tests pass unedited | integration | `cargo test --no-default-features --features dbus --test dbus_interface` and `git diff --exit-code tests/dbus_interface.rs` | yes |
| MODEL-01 | Two-pass build, wrappers unchanged | unit | `cargo test --lib topology::` and `cargo test --lib summary::` | Wave 0: `topology` tests |
| MODEL-01 | No firmware join names a culprit | unit | test: peer link present, no hub on chain -> culprit not hub | Wave 0 |
| MODEL-06 | Raw/external depth per device | unit + golden | `cargo test --lib topology::tests::hub_depth`; `cargo test --test golden` (reviewed diff) | Wave 0 |
| MODEL-06 | Tree text unchanged | golden | `git diff --exit-code tests/golden/*.tree.txt` after regeneration | yes |
| FIX-11 | Degraded SS device behind USB 2 hub -> culprit hub, no remedy text | unit + golden | `cargo test --lib bos::` / new scenario `ss_degraded_behind_usb2_hub` | Wave 0 |
| FIX-11 | Dock companion-only -> `companion_missing`, culprit unknown | golden | new scenario `dock_companion_only` | Wave 0 |
| MODEL-02 | Envelope tokens and facts per code | unit | `cargo test --lib verdict::` | Wave 0 |
| MODEL-02 | Generic diff raised/updated/cleared; no cleared for removed ids | unit | `cargo test --lib sysfs::manager::` | extend existing |
| MODEL-04 | `read_bracketed`, `resolve_link` Option/no panic | unit | `cargo test --lib sysfs::reader::` | extend existing |
| MODEL-05 | Max-latency cap under continuous events; timer wake | unit (clock-injected) | `cargo test --lib watch::tests::debounce` | Wave 0 |
| WIRE-04 | Devices6 introspection, signatures, properties annotations | integration | `cargo test --no-default-features --features dbus --test dbus_v6_interface` | Wave 0 |
| WIRE-04 | Entry signature `(ssssssa{sv})` | unit | `cargo test --features dbus --lib dbus::v6::` | Wave 0 |
| WIRE-04 | Devices5 allowlist blocks new keys, passes all 54 | unit | `cargo test --features dbus --lib dbus::v5::` (new test in v5, not in the frozen block) | Wave 0 |
| WIRE-04 | One `VerdictChanged` when a verdict appears/clears; emission order | unit on `emit.rs` with a recording sink | `cargo test --features dbus --lib dbus::emit::` | Wave 0 |
| WIRE-04 | Both interfaces on one path on a live bus | manual | `dbus-run-session` smoke above | manual-only (needs a bus) |

`emit.rs` testability: make emission go through a small trait (`trait SignalSink { fn devices_changed(..); fn verdict_changed(..); /* v5 signals */ }`) implemented by the zbus emitter and by a `Vec`-recording test sink, so order and counts are asserted without a bus [ASSUMED design; within Claude's discretion].

### Sampling Rate
- **Per task commit:** the targeted test for the touched module (commands above), plus `cargo test --test golden` for any summary or output change.
- **Per plan:** full gate list from AGENTS.md, including `--features dbus` tests (CI does not run them).
- **Phase gate:** full gate green, `git diff --exit-code tests/dbus_interface.rs`, manual `dbus-run-session` smoke, before `/gsd:verify-work`.

### Wave 0 Gaps
- [ ] `src/topology.rs` unit tests (parent chain, orphans, depth raw/external, prefix rule)
- [ ] `src/verdict.rs` unit tests (tokens, facts per code, severity mapping)
- [ ] `src/watch.rs` `Debounce` tests (no udev, synthetic instants)
- [ ] `src/sysfs/reader.rs` tests for the two helpers (use `tempdir_lite`)
- [ ] `tests/dbus_v6_interface.rs` (introspection, list/get/no-such-device, generation)
- [ ] `src/dbus/emit.rs` recording-sink tests
- [ ] Golden scenarios `ss_degraded_behind_usb2_hub`, `dock_companion_only` in `tests/golden.rs`

## Security Domain

`security_enforcement` is absent from `.planning/config.json`, so it is enabled.

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | Session bus, per-user; no auth surface added |
| V3 Session Management | no | — |
| V4 Access Control | limited | Session bus policy only; Devices6 adds read methods and `Refresh` (same as Devices5) |
| V5 Input Validation | yes | sysfs and descriptor strings are untrusted (hostile_strings fixture); parse with Option, never panic; Devices6 publishes them raw as `s` and documents them as untrusted (spec T-02-01); CLI escaping stays in output (FIX-09) |
| V6 Cryptography | no | — |
| V12 Files and Resources | yes | `resolve_link` returns a basename only and never follows the link for reading; capture-side link checks unchanged |

### Known Threat Patterns for this stack

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Markup injection via device strings in `headline`/`summary`/`detail` | Tampering / Spoofing | Publish raw, document untrusted (spec 2.1, 7.1); clients escape; covered by `hostile_strings` golden |
| Signal flood from a chatty or malicious USB device (rapid re-enumeration) | Denial of service | Debounce with max-latency cap bounds refresh rate; `VerdictChanged` only on code/severity/culprit transitions; `DevicesChanged` once per id per refresh (spec T-02-04) |
| Panic on malformed sysfs (crash the daemon) | Denial of service | Option-returning reader helpers, no `unwrap` on device data; unit tests with malformed choice lists (`[`, `]]`, empty) |
| Deadlock via lock held during emission | Denial of service | Drop the `State` guard before `block_on(signal)` (Pitfall 7) |
| Serial numbers exposed on the bus | Information disclosure | Unchanged from Devices5 (`identity.serial` only for USB, spec T-02-02); no new identifiers |

## Sources

### Primary (HIGH confidence)
- Repository source read this session: `src/watch.rs`, `src/typec.rs`, `src/sysfs/reader.rs`, `src/bos.rs`, `src/usb.rs`, `src/dbus.rs`, `src/sysfs/manager.rs`, `src/bin/usbeehived.rs`, `src/main.rs`, `examples/print_changes.rs`, `tests/dbus_interface.rs`, `tests/golden/*`, `Cargo.toml`
- `.planning/specs/DBUS-V6-DESIGN-SPEC.md` sections 2, 4.7, 4.8, 4.41-4.43, 5, 6.2, 7, 8, 10, 11, 13
- zbus 5.13.2 / zbus_macros 5.13.2 / zvariant 5.9.2 sources in `~/.cargo/registry` (builder `serve_at`, `Interface::introspect_to_writer`, `emits_changed_signal` values, `DBusError` prefix, `OwnedValue` conversions, `BTreeMap` dict/Type impls)

### Secondary (MEDIUM confidence)
- Linux kernel `drivers/usb/core/hub.c` (`set_usb_port_removable`) and `drivers/usb/core/port.c` (`find_and_link_peer`), fetched from github.com/torvalds/linux

### Tertiary (LOW confidence)
- USB 3.x BOS behavior of hub USB 2 halves (training knowledge, A3)

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH - locked versions, APIs read from the registry sources
- Architecture: HIGH - seams and call sites read from the code; shapes are discretionary
- FIX-11 / external depth: MEDIUM - kernel semantics cited, BOS behavior of hub halves assumed, no hardware
- Pitfalls: HIGH - each tied to a specific line or frozen test

**Research date:** 2026-12-07
**Valid until:** 2027-01-06 (stable: locked dependencies, frozen spec)
