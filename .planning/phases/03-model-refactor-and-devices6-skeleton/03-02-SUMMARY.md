---
phase: 03-model-refactor-and-devices6-skeleton
plan: 02
subsystem: dbus
tags: [rust, refactor, dbus, zbus, module-split, signals, allowlist]

requires:
  - phase: 03-model-refactor-and-devices6-skeleton
    provides: "summary/ directory module (03-01)"
provides:
  - "src/dbus/ directory module: mod.rs (docs, re-exports, BUS_NAME, OBJECT_PATH), state.rs (State), v5.rs (Devices5 interface and wire types), emit.rs (signal planning and sending)"
  - "emit::Signal, emit::plan_v5 (pure), emit::send (async); the daemon sends after dropping the state lock"
  - "DEVICES5_PROPERTY_KEYS: the 54-key section 6.2 allowlist filtering every Devices5 entry"
  - "Devices5 introspection XML pinned by introspection_guard"
affects: [03-05, 03-07, 03-08, 03-09, 03-10]

actuals:
  tokens: 15958
  tasks: 3
  commits: 4
plan_head_before: 5e30683e9a13bd6130a3b93fd91a68133a7078e4
plan_head_after: 65248627d56e75dd7bb3e8cce18bef72c4a7e69c

tech-stack:
  added: []
  patterns:
    - "Pure signal plan computed under the lock, async send after the guard drops"
    - "Characterization test pinning the zbus introspection XML (includes the doc comments zbus emits)"
    - "Wire allowlist as a pub const array checked with .contains in the From impl"

key-files:
  created:
    - src/dbus/state.rs
    - src/dbus/v5.rs
    - src/dbus/emit.rs
  modified:
    - src/dbus/mod.rs (was src/dbus.rs)
    - src/bin/usbeehived.rs

key-decisions:
  - "03-02: The introspection XML pin includes the doc comments zbus renders into Introspect; editing a doc comment on a Devices5 member changes wire-visible XML and must update the pin deliberately (inferred)"
  - "03-02: send_signals in the daemon returns early on an empty plan, so a no-op refresh no longer resolves the interface (inferred, log-only difference)"
  - "03-02: CapabilityDegraded and DataRateDegraded text now comes from the same snapshot as the diff (one lock), not a later re-lock (inferred; same text sources)"

patterns-established:
  - "dbus/<interface>.rs per wire interface; emit.rs holds one Signal enum for all interfaces (03-08 appends Devices6 variants)"

requirements-completed: [MODEL-03]
requirements-advanced: [WIRE-04]  # Devices5 half only; Devices6 is served from 03-08, so WIRE-04 stays Pending

coverage:
  - id: D1
    description: "src/dbus.rs split into src/dbus/{mod,state,v5,emit}.rs; every usbeehive::dbus path used by tests/dbus_interface.rs and the daemon compiles"
    requirement: MODEL-03
    verification:
      - kind: integration
        ref: "cargo test --no-default-features --features dbus --test dbus_interface (15 passed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Six frozen Devices5 unit tests in v5.rs, mod tests block byte-identical to 4b4c409, plus introspection XML pinned before and after the move"
    requirement: MODEL-03
    verification:
      - kind: unit
        ref: "cargo test --no-default-features --features dbus --lib dbus:: (7 passed after task 1); cmp of the sed-extracted mod tests block = 0"
        status: pass
    human_judgment: false
  - id: D3
    description: "Devices5 signals planned purely (emit::plan_v5) and sent after the lock drops (emit::send); seven signals, same order, same log lines"
    requirement: WIRE-04
    verification:
      - kind: unit
        ref: "cargo test --no-default-features --features dbus --lib dbus::emit:: (5 passed)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Devices5 properties restricted to the 54 section 6.2 keys; unlisted keys dropped"
    requirement: WIRE-04
    verification:
      - kind: unit
        ref: "cargo test --lib dbus::v5::allowlist_tests (3 passed); source-key gate missing=0; every property key in tests/golden/*.json is on the list"
        status: pass
    human_judgment: false

duration: 4min
completed: 2026-12-07
status: complete
---

# Phase 3 Plan 02: D-Bus module split, emit module and Devices5 allowlist Summary

**`src/dbus.rs` became `src/dbus/{mod,state,v5,emit}.rs`; the daemon now plans Devices5 signals with a pure `emit::plan_v5` under the lock and sends them with `emit::send` after releasing it; Devices5 `properties` are filtered through the 54-key `DEVICES5_PROPERTY_KEYS` allowlist; the introspection XML is pinned by a test written before the move.**

## Performance

- **Duration:** about 4 min
- **Started:** 2026-12-07T22:29Z
- **Completed:** 2026-12-07T22:33Z
- **Tasks:** 3
- **Files modified:** 5 (src/dbus.rs moved to src/dbus/mod.rs; state.rs, v5.rs, emit.rs created; usbeehived.rs)

## Accomplishments

- `introspection_guard` renders `DevicesIface` over an empty `State` with `zbus::object_server::Interface::introspect_to_writer` and compares it with a 3471-byte raw-string constant captured from the unmoved code; it passed before and after the split.
- `mod.rs` keeps the `#![allow(missing_docs)]` header and the full wire-surface docs, declares `pub mod emit; mod state; mod v5;`, re-exports `State` and `DeviceEntry, DevicesIface, DiagnosticEntry, PdoEntry, PowerEntry, DEVICES5_PROPERTY_KEYS`, and holds `BUS_NAME` / `OBJECT_PATH`.
- The frozen `mod tests` block in `v5.rs` is byte-identical to `4b4c409:src/dbus.rs` (111 lines, `cmp` exit 0); `tests/dbus_interface.rs` is unchanged.
- The daemon's `emit_signals` (seven inline `block_on(DevicesIface::...)` calls and two re-locks) is gone; the watch callback locks, refreshes, plans and drops the guard, keeps the `RefreshReason::Initial` early return, then calls `send_signals`, which resolves the emitter and runs `block_on(emit::send(..))`.
- `DeviceEntry::from` keeps only allowlisted keys, preserving the summary's order. The module docs now state the Devices5 key set is frozen.

### `use` lines `v5.rs` needed for the frozen block's `use super::*;`

```rust
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::Type;

use super::State;
use crate::diagnostic::ChargingDiagnostic;
use crate::summary::{DeviceSummary, PowerSummary};
#[cfg(test)]
use crate::sysfs::manager::DeviceManager;
```

`DeviceManager` is test-only in `v5.rs` (only the frozen test and the guard build a manager), hence the `#[cfg(test)]` import. `state.rs` imports `crate::sysfs::manager::{DeviceManager, Snapshot, SnapshotDiff}`.

### `emit::Signal` variants (03-08 appends the Devices6 ones)

`#[derive(Debug, Clone, PartialEq)] pub enum Signal`:

- `DeviceAdded { id: String, headline: String }`
- `DeviceRemoved { id: String }`
- `DeviceChanged { id: String }`
- `CapabilityDegraded { port: i32, summary: String, detail: String }`
- `CapabilityRestored { port: i32 }`
- `DataRateDegraded { id: String, summary: String, detail: String }`
- `DataRateRestored { id: String }`

`emit::send` matches exhaustively on `Signal`, so adding a variant forces a send arm. Each arm prints the daemon's historical `eprintln!` line and yields `(name, result)`; a failure logs `usbeehived: {name} emit failed: {e}` and the loop continues.

## Task Commits

1. **Task 1a: Pin the Devices5 introspection XML** - `d8aebcf` (test)
2. **Task 1b: Split dbus.rs into dbus/{mod,state,v5}.rs** - `f4dfee1` (refactor)
3. **Task 2: Plan Devices5 signals in dbus::emit, send outside the lock** - `69b3eea` (refactor)
4. **Task 3: Restrict Devices5 properties to the section 6.2 allowlist** - `6524862` (feat)

## Files Created/Modified

- `src/dbus/mod.rs` - module docs, submodule declarations, re-exports, `BUS_NAME`, `OBJECT_PATH` (186 lines)
- `src/dbus/state.rs` - `State`, `new`, `refresh`, `headline_for` (44 lines)
- `src/dbus/v5.rs` - Devices5 wire types, `DEVICES5_PROPERTY_KEYS`, `DevicesIface` and its interface, frozen tests, `introspection_guard`, `allowlist_tests` (750 lines)
- `src/dbus/emit.rs` - `Signal`, `plan_v5`, `send`, 5 unit tests (396 lines)
- `src/bin/usbeehived.rs` - watch callback rewritten; `emit_signals` replaced by `send_signals`; module docs list all seven signals

## Decisions Made

- The introspection pin keeps the doc comments zbus renders as XML comments. They are part of what `Introspect` returns, so they belong to the byte-identical wire.
- `State::headline_for` stays public (it is library API) though the daemon no longer calls it; `plan_v5` does the same lookup over `&[DeviceSummary]`.
- See frontmatter `key-decisions` for the two inferred behavior notes on the daemon.

## Deviations from Plan

None - plan executed as written. Small additions inside the plan's scope: a module-docs paragraph in `mod.rs` naming the frozen key set, and the daemon's module docs updated to list `DataRateDegraded` / `DataRateRestored`, which they had omitted.

**Total deviations:** 0. **Impact:** none.

## Issues Encountered

- `requirements.mark-complete` marked WIRE-04 complete; it was reverted to Pending because the daemon does not serve Devices6 until 03-08 (03-08, 03-09 and 03-10 also list WIRE-04). MODEL-03 is complete now that both `summary.rs` and `dbus.rs` are split.
- `state.update-progress` declined (STATE.md names milestone `v0.13`, ROADMAP.md has no milestone headings; pre-existing). The STATE.md progress line was set by hand to 13/21 = 62%.

- `AGENTS.md` still names `src/dbus.rs` in its layout tree, key files table and release gate comment; plan 03-10 rewrites `AGENTS.md`, so it was left for that plan.

## TDD Gate Compliance

- Task 2: the five `emit` tests ran RED against a stubbed `plan_v5` (4 failed, the empty-diff test passed trivially), then GREEN with the real body. Single commit per the plan.
- Task 3: the three `allowlist_tests` ran RED against a placeholder constant (3 failed), then GREEN. Single commit per the plan.

## Verification

- Task 1: `cargo test --no-default-features --features dbus --lib dbus::` 7 passed (before and after the move); `--test dbus_interface` 15 passed.
- Task 2: `--lib dbus::emit::` 5 passed; `cargo build --no-default-features --features dbus --bin usbeehived` clean; daemon unit tests 5 passed.
- Task 3 full suites: `cargo test` 359 passed, `cargo test --no-default-features` 210 passed, `cargo test --no-default-features --features dbus` 341 passed (277 + 9 new lib tests over 03-01's 332), 0 failed.
- `cargo fmt --all --check`, both clippy lines and both `RUSTDOCFLAGS="-D warnings" cargo doc` lines clean.
- Acceptance: frozen block `cmp` 0; `git diff --quiet 4b4c409 -- tests/dbus_interface.rs` 0; source-key gate 0 missing (44 literal keys found); `git rev-list --count --grep='(03-02)' HEAD -- tests/golden` 0; `emit::send` 1, `block_on(DevicesIface::` 0, `fn emit_signals` 0 in the daemon.

## Next Phase Readiness

Ready for 03-03. 03-05, 03-07 and 03-09 can add model properties without touching Devices5; 03-08 adds `dbus/v6.rs`, appends Devices6 variants to `emit::Signal` and adds a `plan_v6` next to `plan_v5`.

## Self-Check: PASSED

- FOUND: src/dbus/mod.rs, src/dbus/state.rs, src/dbus/v5.rs, src/dbus/emit.rs; src/dbus.rs absent
- FOUND: d8aebcf, f4dfee1, 69b3eea, 6524862 (ancestors of HEAD)
