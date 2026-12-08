---
phase: 09-output-polish-and-release
plan: 02
subsystem: golden-fixtures, dbus-devices6
tags: [rust, golden-tests, cable-trust, dbus, devices6, ucsi, changelog]
status: complete

requires:
  - phase: 09-01
    provides: goldens without the trailing blank line (one cause per golden diff)
provides:
  - Synthetic PD 3.x cable fixtures with a realistic 1 m latency; only zero_vid_cable and reserved_values_cable pin the reserved latency 0
  - Devices6 power.contract_trusted (b) and a trust gate on requested_mw / contract_mv / requested_ma
affects: [09-03, 09-05, 09-07]

actuals:
  tokens: 17434
  tasks: 2
  commits: 2
plan_head_before: b6ab83a00e4845f9f58ff76e0e987a6bfccf4ccc
plan_head_after: dcff6dac51b5b083c480a792684261d56ce68108

tech-stack:
  added: []
  patterns:
    - "One distrust rule (crate::summary::distrusted_ucsi_reading) shared by the charging verdict and the Devices6 power section"
    - "A trust flag published true or false whenever the graded reading exists, absent only without it (spec section 3 rule 5)"

key-files:
  created: []
  modified:
    - tests/golden.rs
    - tests/golden/ (80 files, 20 scenarios)
    - tests/dbus_v6_interface.rs (comments only)
    - src/dbus/v6/power.rs
    - tests/battery_scenarios.rs
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
    - CHANGELOG.md

key-decisions:
  - "F7: active_usb4_cable gets latency 1 but keeps its termination field, so it stays the one golden pinning invalid_termination and still reads warned"
  - "F1: contract_trusted is published exactly when the ungated builder would publish requested_mw, contract_mv or requested_ma; the CLI JSON typec.powerSupply block keeps the raw kernel readings"
  - "F1: the spec's absent-when cells of power.requested_mw / contract_mv / requested_ma now also name the distrusted case"

requirements-completed: [OUT-03, WIRE-05]  # OUT-01 is delivered by 09-05; this plan only prepares it

duration: 4min
completed: 2026-12-07
---

# Phase 9 Plan 02: F7 realistic cable latency, F1 Devices6 UCSI trust gate Summary

**Twenty synthetic cable and battery goldens drop the reserved-latency warning no real cable carries (two goldens keep pinning it), and Devices6 `power` stops publishing a UCSI operating point the summary distrusts, saying so with the new `power.contract_trusted` key.**

## Performance

- **Duration:** about 4 min
- **Completed:** 2026-12-07
- **Tasks:** 2
- **Files modified:** 86 (80 of them goldens)

## Accomplishments

- F7: `| LATENCY_1M` ORed into the Cable VDO at 17 fixture sites in `tests/golden.rs` (no other bit touched); `zero_vid_cable` and `reserved_values_cable` keep latency 0 and their doc comments name them as the two reserved-latency pins.
- F7: CHANGELOG `reserved_latency` bullet reworded, an Internal bullet added; four comments in `tests/dbus_v6_interface.rs` that cited the goldens as carrying latency 0 now say their own fixtures keep it (no assertion changed).
- F1: `power()` computes `trusted = crate::summary::distrusted_ucsi_reading(s).is_none()`, gates the three UCSI keys on it and publishes `contract_trusted` whenever one of them would have been published.
- F1: spec section 5 row `power.contract_trusted`; CHANGELOG Fixed bullet and a Devices6 key line.

## Task Commits

1. **Task 1: F7 realistic cable latency** - `42bf356` (test)
2. **Task 2: F1 Devices6 UCSI trust gate** - `dcff6da` (fix)

## F7: the 20 scenarios and their trust-state transitions

Every scenario changed exactly four views (`list.txt`, `tree.txt`, `json`, `model.json`); 80 files.

| Transition | Scenarios |
|---|---|
| warned -> clean (15) | battery_charge_limit_reached, battery_firmware_long_life, battery_full, battery_on_hold, hid_battery_only, on_battery_with_charger, cable_contradicts_active, epr_charger_epr_cable, epr_charger_spr_cable, kernel_active_passive_vdo, passive_vdo_bit3, usb_degraded_link, usb_device_limit, usb_host_limit_usb2_capability, usb_hub_limit |
| proven -> proven, yellow -> green (4) | gen2x2_over_gen2_cable (20 Gbps), tb3_cable_20g_link (40 Gbps), tb_dock_joined_port (40 Gbps), usb_cable_limit_gen1_cable (5 Gbps) |
| warned -> warned (1) | active_usb4_cable (keeps `invalid_termination`) |

Per view:
- Text (`list.txt`, `tree.txt`): the "warning: the e-marker uses a reserved latency value 0" sub-line goes; the trust line reads "clean, no flags" (15) or turns green (4).
- CLI JSON: `trust.flags` loses the `reserved_latency` entry (19 become `[]`); `trust.code` / `trust.state` go `warned` -> `clean` for the 15.
- `model.json`: the raw Cable VDO integer grows by 8192 (`1 << 13`) in all 20. `latency_max_ns` is not serialized in `model.json`, so the plan's expected `null` -> `10` line does not occur; it is not a surprise, just absent from that view.
- No verdict wording changed in any scenario. No other kind of diff.

After the change `grep -l 'reserved latency value 0' tests/golden/*.list.txt` lists exactly `reserved_values_cable` and `zero_vid_cable`; `active_usb4_cable.list.txt` still carries "termination value 0".

## F1: Devices6 power keys on the Lenovo fixtures

| Fixture | Before | After |
|---|---|---|
| `lenovo_ucsi_65w_pps` (battery at 29 W, 5 V reading distrusted) | role sink, requested_mw 15000, contract_mv 5000, requested_ma 3000, charger_max_mw 65000, pdos | role sink, contract_trusted false, charger_max_mw 65000, pdos |
| `lenovo_with_bat0(r, "Charging", "9000000")` (trusted) | requested_mw 15000, contract_mv 5000, requested_ma 3000, contract_mw, charger_max_mw, pdos | same plus contract_trusted true |
| Port without a UCSI supply (`write_laptop_at_limit`) | no UCSI keys | no UCSI keys, no contract_trusted |

## Verification

- Task 1: `cargo test --test golden` clean after regeneration; `cargo test --no-default-features --features dbus --test dbus_v6_interface` 44 passed; reserved-latency pin count 2; `LATENCY_1M` count 25 (>= 24).
- Task 2: the two new `devices6` tests failed before the gate (requested_mw published; contract_trusted missing) and pass after; `cargo test --features dbus --test battery_scenarios devices6` 12 passed; `cargo test --no-default-features --features dbus --lib dbus::v6::` 73 passed. The lib unit test `charging_port_publishes_the_contract_and_the_pdo_list` now also pins `contract_trusted` true.
- Plan suites: `cargo test`, `cargo test --no-default-features --features dbus`, `cargo test --features drm`, `cargo fmt --all --check`, both clippy lines and `scripts/dbus-smoke.sh` (OK) all exit 0. Golden tree clean after Task 2; `tests/dbus_interface.rs` unchanged since `bcdce2b`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Correctness] Spec absent-when cells of the three gated keys**
- **Found during:** Task 2
- **Issue:** the spec rows for `power.requested_mw`, `power.contract_mv` and `power.requested_ma` listed only "offline / no reading" as absent cases, which the gate made incomplete.
- **Fix:** each cell now also names the distrusted case (`contract_trusted` false).
- **Files modified:** .planning/specs/DBUS-V6-DESIGN-SPEC.md
- **Commit:** dcff6da

**2. [Rule 1 - Accuracy] Two more stale fixture docs in tests/dbus_v6_interface.rs**
- **Found during:** Task 1
- **Issue:** besides the two comments the research named, the doc comments of `write_epr_charger_epr_cable` and `write_cable_limit` call themselves "the golden ... setup", which no longer matches the golden's latency.
- **Fix:** one added sentence each saying the helper keeps the reserved latency 0 the golden no longer carries. Comments only; no assertion changed.
- **Commit:** 42bf356

Otherwise the plan executed as written.

## Issues Encountered

None.

## Next Phase Readiness

The cable goldens now show realistic trust states and Devices6 cannot contradict the summary's UCSI distrust, so 09-03 (F2) and 09-05 (OUT-01 source labels) start from clean baselines.

## Self-Check: PASSED

- FOUND: tests/golden.rs, src/dbus/v6/power.rs, tests/battery_scenarios.rs, .planning/specs/DBUS-V6-DESIGN-SPEC.md, CHANGELOG.md
- FOUND commits: 42bf356, dcff6da (ancestors of HEAD)
