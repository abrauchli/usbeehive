---
phase: 04-battery-aware-charging
plan: 04
subsystem: PD parsing, Type-C summary, battery model
tags: [rust, usb-pd, pps, ucsi, battery, charging, golden]

requires:
  - phase: 04-battery-aware-charging
    provides: "04-01: BatteryState, BuildContext.battery, write_power_supply; 04-02: evaluate_with_battery, DeviceSummary.charging"
provides:
  - "PPS/variable/battery APDO power from the maximum voltage when maximum_power is absent; pps_power_limited caps it at the highest fixed PDO"
  - "BatteryState.charge_power_mw (power into Charging batteries, mW)"
  - "Battery-aware distrust of the UCSI voltage for active-PDO inference in from_typec_port_in"
  - "fixture_builder: write_source_pdo_attr, lenovo_ucsi_65w_pps_charger, lenovo_ucsi_65w_pps"
  - "golden scenario lenovo_ucsi_65w_pps"
affects: [04-03]

actuals:
  tokens: 10660
  tasks: 2
  commits: 2
plan_head_before: 22d180149786f5fc6e4b234916b88d717be80a51
plan_head_after: 63b808a7ed48a7445e57543382ebb32c8de0ff66

tech-stack:
  added: []
  patterns:
    - "Physical-impossibility check: a kernel battery reading vetoes an inference drawn from another kernel reading, never a measurement of our own"

key-files:
  created:
    - tests/golden/lenovo_ucsi_65w_pps.{tree.txt,list.txt,json,model.json}
  modified:
    - src/sysfs/power.rs
    - src/battery.rs
    - src/sysfs/battery.rs
    - src/summary/typec.rs
    - src/dbus/v6/battery.rs
    - tests/fixture_builder.rs
    - tests/battery_scenarios.rs
    - tests/golden.rs
    - tests/typec_pd_scenarios.rs
    - CHANGELOG.md

key-decisions:
  - "PPS power fix and UCSI distrust are bug fixes that knowingly change Devices5-visible values on the affected hardware (inferred, from the plan)"
  - "charge_power_mw from power_now, current_now x voltage_now only as fallback; set per battery only while Charging, summed over Charging batteries (inferred, from the plan)"
  - "A distrusted UCSI voltage also drops the UCSI operating power (requested_mw) and the pd_contract property; otherwise sink_limit would still claim 15 W (inferred)"
  - "Devices6 power section keeps publishing the raw UCSI contract_mv / requested_mw / requested_ma readings (inferred, scope)"
  - "The 100 W PPS fixture in typec_pd_scenarios sets pps_power_limited (a 21 V x 5 A APDO exceeds a 100 W PDP) (inferred)"

patterns-established:
  - "Extra PDO attributes in fixtures go through write_source_pdo_attr after write_pd_port"

requirements-completed: [CHG-02]

coverage:
  - id: D1
    description: "PPS APDO without maximum_power rated from its maximum voltage (68 W), capped at the highest fixed PDO (65 W) when pps_power_limited is 1; explicit maximum_power and fixed PDOs unchanged; max_source_power_mw 65 W for the Lenovo set"
    requirement: CHG-02
    verification:
      - kind: unit
        ref: "src/sysfs/power.rs#tests (5 new tests)"
        status: pass
      - kind: integration
        ref: "tests/golden.rs#lenovo_ucsi_65w_pps"
        status: pass
      - kind: integration
        ref: "tests/typec_pd_scenarios.rs#typec_charging_with_pps_charger_and_5a_active_cable"
        status: pass
    human_judgment: false
  - id: D2
    description: "A battery charging at 29 W on a UCSI port reading 5 V x 3 A infers no 15 W contract: no active PDO, contract_mw 0, verdict fine 'Charging at up to 65W'; 9 W charging, no battery, discharging or full keep today's inference"
    requirement: CHG-02
    verification:
      - kind: integration
        ref: "tests/battery_scenarios.rs (5 new lenovo_* / charge_power tests)"
        status: pass
      - kind: unit
        ref: "src/battery.rs#tests (charge_power_*, microwatts_convert_to_milliwatts)"
        status: pass
      - kind: integration
        ref: "tests/golden.rs#lenovo_ucsi_65w_pps"
        status: pass
    human_judgment: false
  - id: D3
    description: "The fix on the user's real Lenovo with the 65 W charger connected"
    verification: []
    human_judgment: true
    rationale: "Hardware UAT: needs the user's UCSI laptop and charger; the reference capture has no BAT0"

duration: 8min
completed: 2026-12-08
status: complete
---

# Phase 4 Plan 04: Real-hardware findings (PPS power, UCSI voltage distrust) Summary

**A PPS charger profile without `maximum_power` is now rated from its maximum voltage and capped at the charger's highest fixed PDO when `pps_power_limited` is set (65W, not 11W), and a battery charging faster than the PDO the UCSI voltage points at clears that bogus active PDO, so the user's Lenovo reads "Charging at up to 65W" instead of "Contract limited to 15W".**

## Performance

- **Duration:** about 8 min
- **Started:** 2026-12-08T01:28:08Z
- **Completed:** 2026-12-08T01:36:00Z
- **Tasks:** 2 of 2
- **Files modified:** 14 (4 golden files created, 10 modified)

## Accomplishments

- `parse_pdos` (`src/sysfs/power.rs`): a non-fixed APDO without `maximum_power` is rated from `max_voltage_mv`. `voltage_mv` stays the minimum, which range matching relies on. A `pps_power_limited` value of 1 caps the computed figure at the highest fixed-PDO power in the same set. There is no new public field.
- `BatteryState.charge_power_mw` (`#[serde(skip_serializing_if = "Option::is_none")]`, so no existing golden changed). The reader reads `power_now`, falls back to `current_now × voltage_now` (i128, saturating), and only reads it while the battery is `Charging`. The aggregate sums the charging batteries.
- `from_typec_port_in`: after `infer_active_source_pdo` marks a PDO, a battery whose `charge_power_mw` is strictly greater than that PDO's `power_mw` clears every `is_active` and `active_source_pdo_index`. The UCSI operating power (`requested_mw`) and the `pd_contract` property are dropped for that port. `contract_mw` is then 0, and both verdicts fall back to the charger's highest offer.
- The Lenovo scenario reproduces the values from the capture in `tests/fixture_builder.rs`. The capture itself is not committed. The scenario is pinned by a golden and by five scenario tests.
- CHANGELOG `[Unreleased]`: one wire-visible bullet and two Fixed entries.

## Task Commits

1. **Task 1: PPS power from the maximum voltage, capped by `pps_power_limited`** - `5700950` (fix)
2. **Task 2: Distrust the UCSI voltage when the battery charges faster than the inferred contract** - `63b808a` (fix)

## Reviewed golden diffs

- Task 1: only the 4 new `lenovo_ucsi_65w_pps.*` files were added. They match the capture replay, except that the PPS line now reads `3.3-21.0V @ 3.25A — 65W` (11W before). No other golden changed.
- Task 2: only the `lenovo_ucsi_65w_pps.*` files changed. "Charging in" is now up to 65W (was 15W). `PD contract: 5.0V @ 3.00A` is gone. The verdict reads `✓ Charging at up to 65W` instead of "Contract limited to 15W". The 5 V PDO lost `◀ active`. `contract_mw` is now 0 (was 15000) and `active_source_pdo_index` is null. `charging_diag` and `charging` are both `Fine`. The battery shows `charge_power_mw: 29076`.
- `grep "3.3-21.0V.*11W" tests/golden/*` finds nothing.

## Files Created/Modified

- `src/sysfs/power.rs`: the fallback, the cap, and 5 unit tests with a `PdDir` helper
- `src/battery.rs`: the `charge_power_mw` field, `charge_power_sum`, `microwatts_to_mw` (pub(crate)), and 3 unit tests
- `src/sysfs/battery.rs`: `charge_power_mw(dir)`
- `src/summary/typec.rs`: the distrust check, the `requested_mw` filter and the `pd_contract` removal
- `src/dbus/v6/battery.rs`: test struct literal; also asserts that the Devices6 section never publishes `charge_power_mw`
- `tests/fixture_builder.rs`: `write_source_pdo_attr`, `lenovo_ucsi_65w_pps_charger`, `lenovo_ucsi_65w_pps`
- `tests/battery_scenarios.rs`: 5 Lenovo tests and the bare-battery literal
- `tests/golden.rs`: the `lenovo_ucsi_65w_pps` scenario
- `tests/typec_pd_scenarios.rs`: the PPS APDO is marked power limited, and the test asserts 100 W
- `CHANGELOG.md`: the entries above

## Decisions Made

Inferred decisions. All are reversible and marked here, as the plan asks:

- Both fixes are bug fixes and knowingly change values Devices5 can see, but only on the affected hardware. These are the PDO `power_mw` of a power-limited PPS APDO, and `is_active`, `contract_mw`, `pd_contract` and `charging_diag` on a UCSI port whose battery proves the voltage wrong. Every other golden and `tests/dbus_interface.rs` are unchanged.
- `charge_power_mw` comes from `power_now`. `current_now × voltage_now` is used only when `power_now` is absent. Negative, zero and sub-milliwatt readings give `None`.
- A distrusted UCSI voltage also makes the UCSI operating power unknown, because it is the same voltage times the current. See deviation 1.
- The Devices6 `power` section still publishes the raw UCSI `contract_mv`, `requested_ma` and `requested_mw` on the Lenovo. They are labelled as the UCSI operating point. Gating them would need a new summary flag, which this plan does not scope. Candidate follow-up: publish no `contract_mv` / `requested_mw` when the active PDO was distrusted.
- CHG-02 is marked complete here. 04-02 deferred it until this plan, and no other plan declares it.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Clearing the active PDO alone left a false "Device is limiting its draw to 15W"**
- **Found during:** Task 2
- **Issue:** With no active PDO, `classify` falls back to the charger's 65 W. The UCSI `requested_mw` (5 V × 3 A = 15 W) then fires `SinkLimit` with "Device is limiting its draw to 15W", which contradicts the plan's behavior and must_haves.
- **Fix:** When the reading is distrusted, `requested_mw` is `None`. This affects the `power_in_mw` display, which falls back to the PDO estimate (65 W), and the inputs of both `evaluate` and `evaluate_with_battery`. The `pd_contract` property ("5.0V @ 3.00A") is removed for that port.
- **Files modified:** `src/summary/typec.rs`
- **Committed in:** `63b808a`

**2. [Rule 3 - Blocking] An existing PPS fixture changed verdict under the new fallback**
- **Found during:** Task 1
- **Issue:** `typec_pd_scenarios`' 100 W charger has a 3.3-21 V × 5 A APDO with no `maximum_power`. It now rates 105 W, so the 100 W cable raised `CableLimit`.
- **Fix:** A real 100 W charger must mark that APDO as power limited. The fixture now sets `pps_power_limited=1` through the new `write_source_pdo_attr`, and the test asserts the 100 W cap. `tests/typec_pd_scenarios.rs` was not in `files_modified`.
- **Committed in:** `5700950`

**3. [Rule 3 - Blocking] A struct literal in `src/dbus/v6/battery.rs` tests lacked the new field**
- **Fix:** added `charge_power_mw: Some(29_076)` and an assertion that the section never publishes it.
- **Committed in:** `63b808a`

**Total deviations:** 3 (1 bug, 2 blocking). **Impact:** no scope creep. `src/power.rs` (in `files_modified`) needed no change.

## TDD Note

Task 1 is the tracer. Its implementation and tests were written together, and they were green on the first targeted run. The tracer gate reran the `<verify>` commands (`--lib sysfs::power`, `--test golden`, `--test battery_scenarios`) after formatting, and they passed before Task 2 began. No separate RED failure was observed. The pre-fix behavior is shown by the capture replay, which reads 11W and "Contract limited to 15W", and by the Task 1 golden, which kept the 15 W verdict until Task 2.

## Verification

- Targeted runs after each task: `cargo test --lib sysfs::power` (8), `--lib battery` (21), `--test battery_scenarios` (34; 39 with dbus), `--test golden` (31), `--test typec_pd_scenarios` (5).
- Full suites, once for this plan:
  - `cargo test`: 522 passed (lib 386, main 19, battery_scenarios 34, capture 8, cli_smoke 7, golden 31, typec_pd 5, usb_enumeration 18, doctests 14)
  - `cargo test --no-default-features`: 294 passed (lib 287, doctests 7)
  - `cargo test --no-default-features --features dbus`: 582 passed (lib 460, usbeehived 5, battery_scenarios 39, dbus_interface 15, dbus_v6_interface 26, typec_pd 5, usb_enumeration 18, doctests 14)
- These were also clean: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo clippy --all-targets --all-features -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` with default and all features.
- Acceptance: `pps_power_limited` appears 9 times in `src/sysfs/power.rs`. `charge_power_mw` appears 10 times in `battery.rs` and once in `typec.rs`. No Lenovo golden contains "Contract limited to 15W". `git diff --quiet 4b4c409 -- tests/dbus_interface.rs` returns 0, and `Cargo.toml` and `Cargo.lock` are unchanged.
- Plan-level replay: `usbeehive --sysfs-root <capture> --list` now shows the PPS line at 65W. The capture has no `BAT0`, so it still shows the 15 W contract, as the plan expects. The battery-aware path is pinned by the fixture scenario. The capture was not committed.

## Shared files edited (small, additive)

`tests/fixture_builder.rs` (3 new fns), `tests/golden.rs` (1 scenario, 1 `SCENARIOS` entry), `tests/typec_pd_scenarios.rs` (1 attribute, 1 assert), `src/dbus/v6/battery.rs` (test only), `CHANGELOG.md`.

## Issues Encountered

None.

## Pending UAT

- Hardware UAT on the user's Lenovo with the 65 W charger connected: does `usbeehive --list` show the PPS profile at 65W, and does the charging line read "Charging at up to 65W" instead of "Contract limited to 15W" while BAT0 charges above 15 W? This needs the laptop and the user.
- CHG-05 (charger hold-back by VID/PID) stays deferred. This UCSI exposes no partner `identity/` and a partner PD revision of 0.0. That is a user decision.

## User Setup Required

None.

## Next Phase Readiness

04-03 (5 s on-battery hold, `power_supply` subscriptions, docs and the release gate) is the last plan in Phase 4. Two points for it:

- The battery is not in the state fingerprint today, so `charge_power_mw` adds no churn. If 04-03's fingerprint adds battery facts, it should leave `charge_power_mw` out as well, because `power_now` changes continuously.
- Risk, not fixed: the fingerprint does include the active PDO index. If a battery charges at about the inferred PDO's power, the distrust can flip on and off between polls. That would toggle the active PDO, and with it the `device_limit` / `fine` verdict, so `DeviceChanged` / `VerdictChanged` would fire repeatedly. On the reported hardware the gap is wide (29 W against 15 W). Hysteresis, for example a margin, would be a small follow-up if hardware UAT shows flapping.

## Self-Check: PASSED

- FOUND: src/sysfs/power.rs, src/battery.rs, src/summary/typec.rs, tests/golden/lenovo_ucsi_65w_pps.list.txt
- FOUND commits: 5700950, 63b808a

---
*Phase: 04-battery-aware-charging*
*Completed: 2026-12-08*
