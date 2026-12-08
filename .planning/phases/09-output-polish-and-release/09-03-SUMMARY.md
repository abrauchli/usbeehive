---
phase: 09-output-polish-and-release
plan: 03
subsystem: battery, diagnostic, verdict, dbus-devices6
tags: [rust, battery, charging-verdict, dbus, devices6, golden-tests, changelog]
status: complete

requires:
  - phase: 09-02
    provides: clean cable trust baselines in the battery goldens
provides:
  - BatteryState::charge_start_threshold_pct read from charge_control_start_threshold, aggregated with .min(), in the Devices6 battery fingerprint
  - Devices6 battery.charge_start_threshold_pct (u)
  - Bottleneck::ChargePaused and the charging code charge_paused (info, battery)
  - Golden scenario battery_charge_paused
affects: [09-05, 09-07]

actuals:
  tokens: 13452
  tasks: 3
  commits: 3
plan_head_before: 977be7c447047fd85776c8399f46c54db47f9b41
plan_head_after: 6180fb9c7cc2d2ebe66321ac4165bf87e1588c4d

tech-stack:
  added: []
  patterns:
    - "One crate-private rule (diagnostic::usable_start_threshold) decides both the band and whether the verdict publishes the start-threshold fact"
    - "A new optional model field is skip_serializing_if None, so existing model.json goldens stay byte-identical"

key-files:
  created:
    - tests/golden/battery_charge_paused.list.txt
    - tests/golden/battery_charge_paused.tree.txt
    - tests/golden/battery_charge_paused.json
    - tests/golden/battery_charge_paused.model.json
  modified:
    - src/sysfs/battery.rs
    - src/battery.rs
    - src/sysfs/manager.rs
    - src/dbus/v6/battery.rs
    - src/diagnostic.rs
    - src/verdict.rs
    - tests/battery_scenarios.rs
    - tests/golden.rs
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
    - CHANGELOG.md

key-decisions:
  - "F2 (inferred): a start threshold of 0 counts as unknown like one at or above the end threshold (thinkpad_acpi reads 0 when the firmware default applies); the hedged five-point band applies then, so a 0 never silences on_battery_with_charger below the end threshold"
  - "F2: the charge_paused verdict publishes charge_start_threshold_pct only when that threshold bounds the band; the Devices6 battery section publishes any read value in 0..=100"
  - "F2: Charge limit reached needs capacity >= end (< 100); the band below it is charge_paused for Discharging and Not charging alike, and on_battery_with_charger stays suppressed inside it (D-14, D-29)"

requirements-completed: []  # WIRE-05 is marked by the orchestrator after 09-07

duration: 7min
completed: 2026-12-07
---

# Phase 9 Plan 03: F2 battery restart threshold and charge_paused Summary

**usbeehive reads the battery's `charge_control_start_threshold`, publishes it as Devices6 `battery.charge_start_threshold_pct`, and reports a battery held between its start and end thresholds as "Charging paused" (`charge_paused`) instead of "Charge limit reached".**

## Performance

- **Duration:** about 7 min
- **Completed:** 2026-12-07
- **Tasks:** 3
- **Files modified:** 14 (4 new golden files)

## Accomplishments

- Reader `percent(dir, "charge_control_start_threshold")` fills `charge_start_threshold_pct` (0..=100, else `None`); several batteries give the lowest known value; the Devices6 battery fingerprint carries it, so a user edit fires `changed` (Devices5 sees nothing).
- Devices6 `battery` section publishes `charge_start_threshold_pct` as `u32` when known.
- `Bottleneck::ChargePaused` with verdict code `charge_paused`, severity `info`, culprit `battery`, facts `capacity_pct`, `charge_start_threshold_pct` (when it bounds the band), `charge_end_threshold_pct`.
- Spec tables 4.8, 5, 7.1, 7.2 and the section 13 Phase 9 list; CHANGELOG wire, Added and Changed entries.

## Band rule as implemented

`end_limit` = end threshold when below 100 (WR-03). `usable_start_threshold` = start threshold when above 0 and below the end limit.

- `at_limit`: capacity >= end limit -> `charge_limit_reached` (Discharging or Not charging).
- `in_hold_band`: capacity < end limit and capacity >= low, where low = usable start threshold, else end minus `AT_LIMIT_TOLERANCE_PCT` (5) -> `charge_paused` (Discharging or Not charging).
  - With a start threshold: "The battery is at 78%; charging resumes below 75% and stops at 80%".
  - Without: "The battery is at 79%, just under its 80% limit; charging usually resumes a few points lower".
- `on_battery_with_charger` is suppressed by `at_limit || in_hold_band`.
- A hold-setting `charge_behaviour` still wins over both; `Full` is unaffected.

## Task Commits

1. **Task 1: read charge_control_start_threshold, publish battery.charge_start_threshold_pct** - `d38885f` (feat)
2. **Task 2: charge_paused between the start and end thresholds, golden battery_charge_paused** - `1f535f2` (feat)
3. **Task 3: spec and CHANGELOG** - `6180fb9` (docs)

## Renamed and changed tests

- `src/diagnostic.rs` `five_point_tolerance_below_the_threshold` -> `five_points_below_the_threshold_without_a_start_is_charge_paused` (75/80 now `ChargePaused`).
- `src/diagnostic.rs` `discharging_at_the_limit_is_charge_limit_reached` -> `discharging_just_under_the_limit_is_charge_paused` (79/80 `ChargePaused`, 80/80 `ChargeLimitReached`).
- `src/diagnostic.rs` `a_100_percent_end_threshold_is_no_limit`: the "real limit just below 100" case now pins 99/99 as `ChargeLimitReached` and 95/99 as `ChargePaused`.
- `tests/battery_scenarios.rs` `discharging_at_the_threshold_is_charge_limit_reached` -> `discharging_just_under_the_threshold_is_charge_paused`.
- New: six diagnostic band tests, `charging_charge_paused` (verdict), `start_threshold_is_read_and_range_checked`, `the_lowest_known_start_threshold_wins`, `a_start_threshold_change_on_an_idle_port_is_a_devices6_state_change`, `thinkpad_between_its_thresholds_is_charge_paused`, devices6 `a_known_start_threshold_is_a_u32_key` and `charge_paused_is_the_devices6_charging_verdict`.

## Golden review

Only the four new `battery_charge_paused.*` files; no existing golden changed (`git diff --name-only -- tests/golden` empty before the commit).
- `list.txt`: "Charging paused" with the start-threshold detail.
- `json`: summary and detail as above; otherwise identical to `battery_charge_limit_reached.json`.
- `model.json`: `bottleneck` `ChargePaused`, `capacity_pct` 78, `charge_start_threshold_pct` 75.
- `tree.txt`: identical to `battery_charge_limit_reached.tree.txt`; the tree view shows no charging verdict line in either (the plan expected one there; the view never had it).

## Verification

- Task 1: `battery_scenarios` 53, `devices6` 14, `--lib battery::` 16, `--lib dbus::v6::battery` 3, golden 63 passed; golden tree clean.
- Task 2: `--lib diagnostic::` 36, `--lib verdict::` 53, `battery_scenarios` 54, `devices6` 15, golden 64 passed.
- Plan suites: `cargo test`, `cargo test --no-default-features --features dbus`, `cargo test --features drm`, `cargo fmt --all --check`, both clippy lines, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` and `scripts/dbus-smoke.sh` (OK) all exit 0. `tests/dbus_interface.rs` unchanged.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A start threshold of 0 is ignored**
- **Found during:** Task 2
- **Issue:** the plan ignores only a start threshold at or above the end threshold. A 0 (what thinkpad_acpi reads when the firmware default applies) would have made every capacity below the end threshold `charge_paused`, hiding `on_battery_with_charger` at, say, 30 %.
- **Fix:** `usable_start_threshold` also requires start > 0; the hedged five-point band applies then. Pinned in `a_start_threshold_at_or_above_the_end_or_zero_is_ignored`.
- **Files modified:** src/diagnostic.rs
- **Commit:** 1f535f2

**2. [Rule 2 - Completeness] Spec facts table 7.1 and section 13**
- **Found during:** Task 3
- **Issue:** the plan named tables 4.8, 7.2 and the key table; the new fact key also needs its row in the 7.1 facts table.
- **Fix:** added the `charge_start_threshold_pct` facts row and an F2 line in the section 13 Phase 9 list.
- **Commit:** 6180fb9

Otherwise the plan executed as written.

## Pending

- Hardware UAT on the UCSI ThinkPad (78 % with a 75 % start and an 80 % end threshold, on AC) stays pending per D-21: it must read "Charging paused" with the start-threshold detail, and Devices6 must publish `battery.charge_start_threshold_pct` 75.

## Self-Check: PASSED

- FOUND: src/sysfs/battery.rs, src/battery.rs, src/sysfs/manager.rs, src/dbus/v6/battery.rs, src/diagnostic.rs, src/verdict.rs, tests/battery_scenarios.rs, tests/golden.rs, the four tests/golden/battery_charge_paused.* files, .planning/specs/DBUS-V6-DESIGN-SPEC.md, CHANGELOG.md
- FOUND commits: d38885f, 1f535f2, 6180fb9 (ancestors of HEAD)
