---
phase: 04-battery-aware-charging
fixed_at: 2026-12-08T02:10:06Z
review_path: .planning/phases/04-battery-aware-charging/04-REVIEW.md
iteration: 1
findings_in_scope: 6
fixed: 6
skipped: 0
status: all_fixed
---

# Phase 4: Code Review Fix Report

**Fixed at:** 2026-12-08T02:10:06Z
**Source review:** .planning/phases/04-battery-aware-charging/04-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 6 (CR-01, CR-02, WR-01..WR-04)
- Fixed: 6
- Skipped: 0
- Info findings fixed as adjacent: IN-01, IN-04 (out of scope, done because each is a one-line bug fix next to an in-scope change)
- Info findings left open: IN-02, IN-03, IN-05

Every fix has a regression test. Each test fails with the source change reverted and passes with it; this was checked for every fix except WR-04, which only changes docs and has pin tests instead. The `lenovo_ucsi_65w_pps` behavior is unchanged: 65 W charger, no 15 W contract, "Charging at up to 65W". No golden file changed (`git diff a528fff -- tests/golden` is empty), and `tests/dbus_interface.rs` was not edited.

## Fixed Issues

### CR-01: PPS rated at its maximum voltage inflates `charger_max` and raises false `CableLimit` warnings

**Files modified:** `src/sysfs/power.rs`, `src/power.rs`, `tests/typec_pd_scenarios.rs`, `CHANGELOG.md`
**Commit:** 048614a
**Applied fix:** `max_source_power_mw` now comes from a new `charger_rating_mw`: the highest fixed PDO, or the highest PDO of any type when there is no fixed PDO. The profile list keeps each PDO's own figure. The `pps_power_limited` workaround is gone from the 100 W PPS scenario, which now asserts that the APDO reads 105 W, the charger reads 100 W and the verdict is `Fine`. New tests: the 60 W charger with an unlimited 21 V × 3 A PPS profile and a 3 A cable (Devices5 `charging_diag` and `charging` are both `Fine`, "Charging at up to 60W"), unit tests for the rating with the flag absent, `0` and `1`, the fallback when there is no fixed PDO, and Lenovo at 65 W with or without the flag.
**Inferred decision:** the charger used in the cable comparison is rated from its highest fixed profile. A PDO from the profile list counts only when the charger has no fixed PDO.

### CR-02: `on_battery_with_charger` fires while the laptop is the power source

**Files modified:** `src/summary/typec.rs`, `src/diagnostic.rs`, `tests/battery_scenarios.rs`, `CHANGELOG.md`
**Commit:** 5bceafc
**Applied fix:** `port_has_charger` is now `status == Charging && power_role != source`. The new battery scenario uses a `[source] sink` port with a DRP partner that publishes a 5 V × 1.5 A source capability, a battery discharging at 61 % and AC offline. It asserts that the port does not get `on_battery_with_charger` and gets no warning severity. With the same port switched to sink, the warning still fires.
**Inferred decision:** the port must be sinking. Only the battery rules' input is gated. The older bug, where source capabilities make the status read `Charging` even while the port sources, is left alone, because fixing it would change the frozen Devices5 status.

### WR-01: The UCSI distrust compares the whole system's charge power with one port's PDO

**Files modified:** `src/battery.rs`, `src/sysfs/battery.rs`, `src/summary/context.rs`, `src/summary/typec.rs`, `src/sysfs/manager.rs`, `tests/battery_scenarios.rs`, `CHANGELOG.md`, `AGENTS.md`
**Commit:** 562c21e
**Applied fix:** a charging battery proves a reading wrong, and a latched entry applies, only while this port can be the battery's only feed:
1. No online external supply other than `Mains` and this port's own UCSI supply. The new field `PowerSupplies::online_feeds` exposes these supplies, and the new `BuildContext::online_feeds` carries them (`with_online_feeds`).
2. The charge power does not exceed `max_source_power_mw`, the most this charger offers at all.

When either condition fails, the reading is judged on its own, so the next refresh drops the latch. `build_summaries_with` now takes a private `PowerContext` struct, which stays under clippy's argument limit.

Regression tests:
- Proof C: barrel AC with a correct 5 V × 3 A reading at 40 W and at 10 W. The 5 V PDO stays active and `pd_contract` stays "5.0V @ 3.00A".
- A second online USB-C supply keeps the Lenovo reading. With that supply offline, Lenovo is distrusted again.
- A second feed drops a latched distrust.
- `online_feeds` lists every online supply except `Mains`, skips `scope=Device` supplies, and stays sorted.

**Inferred decision:** an online `Mains` supply does not count as a second feed. The `lenovo_ucsi_65w_pps` capture itself has `AC` (Mains) online for its USB-C charger, so counting Mains would have broken the required Lenovo behavior. The charger-capacity check covers the barrel-adapter case from the review. **Remaining gap:** a barrel adapter plus a USB-C charger that could carry the battery's charge power, sitting at a correct low-voltage contract, is still distrusted. sysfs cannot tell that barrel adapter's ACPI AC supply from one that mirrors USB-C.
**Status:** fixed: requires human verification (logic change; please confirm that ignoring Mains is acceptable)
**Not addressed:** the latch key still says nothing about which partner is attached (the review's side note): a different charger plugged in at the same voltage within one debounce window would inherit the distrust.

### WR-02: The Devices6 `charging` verdict publishes the distrusted UCSI figure as `requested_mw`

**Files modified:** `src/verdict.rs`, `src/summary/mod.rs`, `src/summary/typec.rs`, `tests/battery_scenarios.rs`, `CHANGELOG.md`
**Commit:** 28ba4e4
**Applied fix:** the `charging` producer drops the power supply's request figures (`requested_mw` and `requested_ma`) whenever `distrusted_ucsi_reading(s)` reports the summary's reading as distrusted. That helper's re-export and its dead-code allowance are no longer gated on the `sysfs` feature. The regression test reproduces proof D: Lenovo latched at 29 W, then discharging at 50 %. It gets `on_battery_with_charger` with `charger_max_mw=65000` and no `requested_mw` or `requested_ma`. A trusted reading still publishes `requested_mw=15000`.
**Inferred decision:** the distrusted value is applied the same way in every verdict fact. The summary's own judgment is reused through the existing helper instead of adding a field to `PowerSummary`, which would have changed the model and JSON goldens.

### WR-03: `at_limit` treats the kernel's default end threshold of 100 % as a limit

**Files modified:** `src/diagnostic.rs`, `tests/battery_scenarios.rs`, `CHANGELOG.md`
**Commit:** 62a1d81
**Applied fix:** `at_limit` now requires `end < 100`. A unit test covers three cases: 97 % discharging with end 100 is `OnBatteryWithCharger`, 97 % not charging with end 100 is `NotCharging`, and a real 99 % limit still counts. An integration test reproduces the thinkpad_acpi case, and no text says "charge limit of 100%".
**Inferred decision:** an end threshold of 100 % means no limit. The 5-point tolerance below the threshold is unchanged.
**Status:** fixed: requires human verification (condition change)

### WR-04: The docs say Devices5 never sees battery state, but the distrust makes Devices5 values depend on it

**Files modified:** `src/sysfs/manager.rs`, `src/battery.rs`, `src/summary/mod.rs`, `tests/battery_scenarios.rs`, `CHANGELOG.md`
**Commit:** ce1fca6
**Applied fix:** these docs and the CHANGELOG entry were corrected:
- the `SnapshotDiff::state_changed` docs
- the `battery` module docs
- the docs of the `DeviceSummary::battery` and `charging` fields
- the CHANGELOG "Wire and JSON-visible changes" entry

They now say that on affected UCSI hardware, a charging battery that proves the UCSI voltage wrong changes these Devices5 values: `active_pdo_index`, `pd_contract`, `charging_diag` (for example "Contract limited to 15W" becomes "Charging at up to 65W") and `power_in_mw`. They also say that a charge power crossing the inferred PDO's power sends a Devices5 `DeviceChanged`. Two tests pin this behavior. One checks that Lenovo at 9 W then 29 W lists the port in `changed` and `state_changed` and that `charging_diag` reads "Charging at up to 65W". The other, built with the `dbus` feature, checks that `plan_v5` is not empty. The doc comment on the test module `devices5_isolation` names the exception.
**Inferred decision:** the docs were corrected instead of keeping Devices5 on the inference made before the distrust (option 1 of the review). This follows plan 04-04's accepted decision that Devices5 values may change. No Devices5 interface doc comment was touched, so the introspection XML is unchanged.

### IN-01 (adjacent): Saturating the i128 power product flips the sign of a negative overflow

**Files modified:** `src/sysfs/battery.rs`, `tests/battery_scenarios.rs`
**Commit:** 709d1ba
**Applied fix:** an out-of-range product now saturates toward its own sign, so `microwatts_to_mw` drops a negative one. The test uses a `current_now` of -9e18 and a `voltage_now` of 9e18 on the Lenovo charger. The battery reports no charge power, and the 5 V reading is not disproved.

### IN-04 (adjacent): The maximum-voltage rating also applies to `PdoType::Unknown`

**Files modified:** `src/sysfs/power.rs`
**Commit:** 79faef6
**Applied fix:** only `Pps`, `VariableSupply` and `Battery` PDOs are rated at their maximum voltage. A unit test checks that an unknown `adjustable_voltage_supply` PDO is rated at 15 V × 5 A, and that a variable supply is still rated at its maximum voltage.

## Skipped Issues

None in scope. IN-02 (sanitizing `battery.name` on the wire), IN-03 (a loop timer for a hold started by D-Bus `Refresh`) and IN-05 (filtering `scope=Device` uevents) are out of scope (Info) and need design or wire decisions, so they remain open in REVIEW.md.

## Verification

All gates ran in the main session's working tree, `.claude/worktrees/agent-p4-2f85e5` on branch `phase-4`, the tree these commits are in. The fixer did not create a separate fixer worktree.

| Gate | Result |
|---|---|
| `cargo test` | 547 passed, 0 failed (12 test binaries; the 533 baseline plus 14 new tests) |
| `cargo test --no-default-features` | 298 passed, 0 failed |
| `cargo test --no-default-features --features dbus` | 611 passed, 0 failed |
| `cargo fmt --all --check` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo clippy --all-targets --all-features -- -D warnings` | clean |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]` | clean |
| Golden diffs | none; no regeneration needed |
| `tests/dbus_interface.rs` | unedited, green |

Not run: `scripts/dbus-smoke.sh` (no change under `src/dbus/` or `src/bin/usbeehived.rs`) and the MSRV 1.85 build (`Cargo.lock` unchanged).

---

_Fixed: 2026-12-08T02:10:06Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
