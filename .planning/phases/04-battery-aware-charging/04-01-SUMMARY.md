---
phase: 04-battery-aware-charging
plan: 01
subsystem: power-supply reader, summary model, Devices6
tags: [rust, sysfs, power_supply, battery, dbus, devices6, capture]

requires:
  - phase: 03-model-refactor-and-devices6-skeleton
    provides: BuildContext, SECTION_BUILDERS/FEATURES seams, reader::read_bracketed, capture power_supply copier
provides:
  - src/battery.rs pure model (BatteryState, BatteryStatus, ChargeBehaviour, ChargeType, SupplyKind, PowerSupplies + D-03 aggregation)
  - Sysfs::power_supplies and pub(crate) supply_kind (scope first, then type)
  - BuildContext.battery + with_battery; DeviceSummary.battery on every typec_port summary
  - Devices6 battery section, "battery" in FEATURES
  - --capture-sysfs copies system batteries and external supplies, never scope=Device
affects: [04-02, 04-03, 04-04]

actuals:
  tokens: 17260
  tasks: 3
  commits: 4
plan_head_before: 476de69448947644f9e17d1b26eaf7d2db6cb9ec
plan_head_after: aa08e76a7ba1f6645ea9f21f2e1ea39cdcc92d18

tech-stack:
  added: []
  patterns:
    - "Supply selection by type and scope through one predicate (supply_kind) shared by reader and capture"
    - "Devices5 SnapshotJson clone-and-clear of Devices6-only DeviceSummary fields"

key-files:
  created:
    - src/battery.rs
    - src/sysfs/battery.rs
    - src/dbus/v6/battery.rs
    - tests/battery_scenarios.rs
  modified:
    - src/lib.rs
    - src/sysfs/mod.rs
    - src/summary/context.rs
    - src/summary/mod.rs
    - src/summary/typec.rs
    - src/summary/usb.rs
    - src/sysfs/manager.rs
    - src/dbus/v6.rs
    - src/dbus/v5.rs
    - src/sysfs/capture.rs
    - tests/fixture_builder.rs
    - tests/dbus_v6_interface.rs

key-decisions:
  - "PowerSupplies = per-battery BatteryState list + one ac_online from external supplies (inferred)"
  - "ucsi-source-psy-* (type USB) counts as an external supply for ac_online (inferred, D-04)"
  - "Two batteries: first known charge_behaviour and charge_type win; capacity mean rounded half up (inferred)"
  - "DeviceSummary.battery serializes with skip_serializing_if = Option::is_none; Devices5 SnapshotJson clears it (plan-check revision)"

patterns-established:
  - "New Devices6-only DeviceSummary fields are cleared in DevicesIface::snapshot_json_string so Devices5 stays byte-identical"

requirements-completed: [CHG-01]

coverage:
  - id: D1
    description: "System battery and AC supplies read by type and scope; scope=Device skipped before other reads; ACAD, macsmc, two batteries, charge type variants"
    requirement: CHG-01
    verification:
      - kind: integration
        ref: "tests/battery_scenarios.rs (16 default-feature tests)"
        status: pass
      - kind: unit
        ref: "src/battery.rs#tests (9 tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Devices6 battery section on typec_port entries with spec 4.26-4.28 tokens; FEATURES lists battery"
    requirement: CHG-01
    verification:
      - kind: integration
        ref: "tests/battery_scenarios.rs#devices6 (3 tests, dbus feature)"
        status: pass
      - kind: unit
        ref: "src/dbus/v6/battery.rs#tests"
        status: pass
    human_judgment: false
  - id: D3
    description: "--capture-sysfs copies batteries and AC supplies without serials, never scope=Device supplies"
    requirement: CHG-01
    verification:
      - kind: unit
        ref: "src/sysfs/capture.rs#power_supply_copies_ucsi_battery_and_ac_but_not_device_scope"
        status: pass
    human_judgment: false
  - id: D4
    description: "Battery state on the user's UCSI laptop (real power_supply tree)"
    verification: []
    human_judgment: true
    rationale: "Hardware UAT: the dev box has no laptop battery; needs the user's UCSI laptop"

duration: 7min
completed: 2026-12-08
status: complete
---

# Phase 4 Plan 01: Power-supply reader and Devices6 battery section Summary

**The system battery and AC supplies are read from `class/power_supply` by `type` and `scope` (HID `scope=Device` batteries skipped before any other read), aggregated into one `BatteryState` on every Type-C port summary, published as the Devices6 `battery` section, and copied by `--capture-sysfs` without serials.**

## Performance

- **Duration:** about 7 min
- **Started:** 2026-12-08T01:08:00Z
- **Completed:** 2026-12-08T01:15:00Z
- **Tasks:** 3 of 3
- **Files modified:** 16 (4 created, 12 modified)

## Accomplishments

- `src/battery.rs`: the pure model, built in every feature configuration. Each kernel string maps through an explicit `match`, and each Devices6 token comes from `wire_token`.
- `Sysfs::power_supplies` and the shared `supply_kind` predicate. Every read goes through `crate::sysfs::reader`, and nothing is written.
- `DeviceSummary.battery` on every `typec_port` summary, connected or not. USB summaries never carry it.
- The Devices6 `battery` section, and `"battery"` after `"kernel"` in `FEATURES`. `SECTION_BUILDERS` now has 9 entries.
- The capture filter keeps UCSI supplies plus every supply that `supply_kind` accepts.
- No golden file changed, and `tests/dbus_interface.rs` is unchanged. Devices5 `SnapshotJson` stays byte-identical.

## Shapes for 04-02 / 04-03

```rust
pub struct BatteryState {
    pub name: String,
    pub status: BatteryStatus,               // Charging | Discharging | NotCharging | Full | Unknown (default)
    pub capacity_pct: Option<u8>,            // 0..=100 only
    pub charge_end_threshold_pct: Option<u8>,// 0..=100 only, 0 kept
    pub charge_behaviour: Option<ChargeBehaviour>, // Auto | InhibitCharge | InhibitChargeAwake | ForceDischarge | Unknown; holds_charge()
    pub charge_type: Option<ChargeType>,     // Trickle | Fast | Standard | Adaptive | Custom | LongLife | Bypass | Unknown; N/A = None
    pub ac_online: Option<bool>,             // None on per-battery entries, filled by battery_state()
}
pub struct PowerSupplies { pub batteries: Vec<BatteryState>, pub ac_online: Option<bool> } // fn battery_state(&self) -> Option<BatteryState>
pub enum SupplyKind { Battery, External }   // from_type(&str) -> Option<Self>

// src/summary/context.rs
pub battery: Option<&'a BatteryState>;      // BuildContext field
pub fn with_battery(mut self, battery: Option<&'a BatteryState>) -> Self;
// with_topology now fills the rest from ..Default::default()

// src/sysfs/manager.rs (private)
fn build_summaries_with(usb: &[UsbDevice], ports: &[TypeCPort], pd: &[PowerDeliveryPort],
                        tb: &[ThunderboltRouter], battery: Option<&BatteryState>) -> Vec<DeviceSummary>;
// pub build_summaries(usb, ports, pd, tb) delegates with None
```

All types derive `Debug, Clone, PartialEq, Eq` (and `Copy` on the enums). Every type except `SupplyKind` and `PowerSupplies` also derives `Serialize` with snake_case variants. `BatteryState` and `BatteryStatus` derive `Default`.

## Task Commits

1. **Task 1: One laptop battery end to end** - `99200a1` (feat)
2. **Task 2: Selection and parsing matrix** - `6d20e2c` (test)
3. **Task 3: Capture batteries and AC supplies; full suites** - `aa08e76` (feat)

`commits: 4` is measured from the ledger base `476de69`. It includes `862a440` (`docs(04): add plan 04-04 ...`), which another session committed on `phase-4` while this plan ran. That commit is not part of this plan.

## Files Created/Modified

- `src/battery.rs`: the model, the token maps, the aggregation and 9 unit tests
- `src/sysfs/battery.rs`: `supply_kind`, `Sysfs::power_supplies`
- `src/dbus/v6/battery.rs`: the section builder and 3 unit tests
- `tests/battery_scenarios.rs`: the CHG-01 fixture matrix and the `devices6` module
- `src/lib.rs`, `src/sysfs/mod.rs`: module registration (one line each)
- `src/summary/context.rs`: the `battery` field and `with_battery`
- `src/summary/mod.rs`, `typec.rs`, `usb.rs`: the `battery` field and the struct literals
- `src/sysfs/manager.rs`: `refresh` reads the supplies and calls `build_summaries_with`
- `src/dbus/v6.rs`: `mod battery`, `SECTION_BUILDERS`, `FEATURES`, the renamed exact-list test
- `src/dbus/v5.rs`: `snapshot_json_string` clears `battery` (plan-check revision)
- `src/sysfs/capture.rs`: the filter, the module doc and the renamed or extended test
- `tests/fixture_builder.rs`: `write_power_supply`
- `tests/dbus_v6_interface.rs`: `"battery"` in the exact `FEATURES` list

## Decisions Made

Inferred decisions. Each is reversible and marked here, as the plan asks:

- `PowerSupplies` holds the per-battery list plus one `ac_online` value: `Some(true)` if any external supply is online, `Some(false)` if external supplies exist and none is online, `None` if no external supply exists. A `ucsi-source-psy-*` supply of type `USB` counts as external.
- With two batteries, the first battery (by name) that has a `charge_behaviour` or `charge_type` supplies that value. The plan prescribes this; the research suggested taking the "strongest" behaviour instead. The capacity mean rounds half up: 80.5 becomes 81.
- `DeviceSummary.battery` uses `skip_serializing_if = "Option::is_none"`. The CLI model dump gains the key only on machines with a battery. 04-03 documents this in the CHANGELOG.
- The plain `charge_type` is read only when `charge_types` is missing or malformed.
- `build_summaries_with` builds one context, with the battery, and the Type-C and USB builders share it. The USB builder ignores the battery, so the plan's "Type-C context" is the same object.
- The Devices6 section keys have no prefix inside the section (`name`, `status`, ...). On the wire they are `battery.name` etc., the same convention as `kernel.quirks`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Plan-check revision, binding] Devices5 SnapshotJson clone-and-clear**
- **Found during:** Task 1
- **Issue:** Devices5 `SnapshotJson` serializes `DeviceSummary`. With a battery present, the new field would have reached the frozen Devices5 payload.
- **Fix:** `DevicesIface::snapshot_json_string` (the one source of the wire payload) clones the summaries and sets `battery` to `None`. No doc comment and no zbus member changed. 04-02 adds `charging` to the same closure and the `devices5_isolation` test.
- **Files modified:** `src/dbus/v5.rs` (not in the plan's `files_modified`)
- **Committed in:** `99200a1`

**2. [Rule 3 - Blocking] clippy `needless_lifetimes` in a test helper**
- **Found during:** Task 2
- **Fix:** removed the explicit lifetimes on `plain_battery`.
- **Committed in:** `6d20e2c`

**Total deviations:** 2 (1 binding revision, 1 lint fix). **Impact:** none on scope.

## TDD Note

Task 1 is the tracer task. It built the full implementation, so the Task 2 tests (written against the behavior list) passed on their first run. No RED failure was observed, and no fix to `src/battery.rs` or `src/sysfs/battery.rs` was needed. The tests pin the behavior from here on.

## Verification

- After each task: `cargo test --lib battery`, `cargo test --test battery_scenarios` with default and dbus features, `--test dbus_v6_interface` and `--test golden` (23 passed, no `USBEEHIVE_UPDATE_GOLDEN`).
- Full suites, once per plan:
  - `cargo test`: 466 passed (lib 356, main 19, battery_scenarios 16, capture 8, cli_smoke 7, golden 23, typec_pd 5, usb_enumeration 18, doctests 14)
  - `cargo test --no-default-features`: 269 passed (lib 262, doctests 7)
  - `cargo test --no-default-features --features dbus`: 532 passed (lib 430, usbeehived 5, battery_scenarios 19, dbus_interface 15, dbus_v6_interface 26, typec_pd 5, usb_enumeration 18, doctests 14)
- Also clean: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo clippy --all-targets --all-features -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` with both default and all features.
- Guards: `git diff --quiet 4b4c409 -- tests/dbus_interface.rs` gives 0, `git diff --quiet 9bd6564 -- Cargo.toml Cargo.lock` gives 0, and no 04-01 commit touches `tests/golden`.

## Issues Encountered

None.

## Pending UAT

- Hardware UAT on the user's UCSI laptop: is the real `BAT0`/`AC` read correctly, does `usbeehive --capture-sysfs` copy them without a serial, and does Devices6 publish the `battery` section on the live bus? This needs the laptop and the user.

## User Setup Required

None.

## Next Phase Readiness

04-02 can build `ChargingInputs` / `evaluate_with_battery` on `DeviceSummary.battery` and `BuildContext.battery`. It should extend the `snapshot_json_string` closure in `src/dbus/v5.rs` to clear `charging` as well.

## Self-Check: PASSED

- FOUND: src/battery.rs, src/sysfs/battery.rs, src/dbus/v6/battery.rs, tests/battery_scenarios.rs
- FOUND commits: 99200a1, 6d20e2c, aa08e76

---
*Phase: 04-battery-aware-charging*
*Completed: 2026-12-08*
