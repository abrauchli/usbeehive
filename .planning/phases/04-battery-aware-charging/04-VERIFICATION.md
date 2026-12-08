---
phase: 04-battery-aware-charging
verified: 2026-12-08T03:00:00Z
status: human_needed
score: 8/9 must-haves verified
covered_files:
  - ".planning/phases/04-battery-aware-charging/04-01-PLAN.md"
  - ".planning/phases/04-battery-aware-charging/04-01-SUMMARY.md"
  - ".planning/phases/04-battery-aware-charging/04-02-PLAN.md"
  - ".planning/phases/04-battery-aware-charging/04-02-SUMMARY.md"
  - ".planning/phases/04-battery-aware-charging/04-03-PLAN.md"
  - ".planning/phases/04-battery-aware-charging/04-03-SUMMARY.md"
  - ".planning/phases/04-battery-aware-charging/04-04-PLAN.md"
  - ".planning/phases/04-battery-aware-charging/04-04-SUMMARY.md"
  - "AGENTS.md"
  - "CHANGELOG.md"
  - "README.md"
  - "src/battery.rs"
  - "src/bin/usbeehived.rs"
  - "src/dbus/mod.rs"
  - "src/dbus/state.rs"
  - "src/dbus/v5.rs"
  - "src/dbus/v6.rs"
  - "src/dbus/v6/battery.rs"
  - "src/diagnostic.rs"
  - "src/lib.rs"
  - "src/main.rs"
  - "src/output.rs"
  - "src/summary/context.rs"
  - "src/summary/mod.rs"
  - "src/summary/typec.rs"
  - "src/summary/usb.rs"
  - "src/sysfs/battery.rs"
  - "src/sysfs/capture.rs"
  - "src/sysfs/manager.rs"
  - "src/sysfs/mod.rs"
  - "src/sysfs/power.rs"
  - "src/verdict.rs"
  - "tests/battery_scenarios.rs"
  - "tests/dbus_v6_interface.rs"
  - "tests/fixture_builder.rs"
  - "tests/golden.rs"
  - "tests/typec_pd_scenarios.rs"
covered_digest: "v4:sha256:8c95178e37e33dd448721ca82078f0bc5dbbe6eaf9a6d668a9a6e562d0282191"
behavior_unverified: 1
overrides_applied: 0
deferred:
  - truth: "ROADMAP criterion 5: the hedged 'cable may be limiting charging' hint for a charger whose offers are all 3 A or less, whose partner VID/PID is in the rating table, and whose cable had no e-marker read (CHG-05)"
    addressed_in: "Not scheduled: pending user decision (D-16)"
    evidence: "CONTEXT D-16, REQUIREMENTS.md CHG-05 'pending user decision', ROADMAP 'CHG-05 (criterion 5) is not planned'. No trustworthy VID/PID rating data. The CHARGING_RULES list carries a documented empty slot for the rule (src/diagnostic.rs lines 120-130)."
behavior_unverified_items:
  - truth: "`usbeehive --watch` does not repaint on a battery capacity tick (04-03 must-have)"
    test: "On a laptop with a battery, run `usbeehive --watch` with the charger connected and let the capacity move by 1 %"
    expected: "The screen is not cleared or repainted for the tick; it repaints for a status, threshold, behavior or AC change and at the 5 s hold deadline"
    why_human: "`run_watch` (src/main.rs) compares the rendered frame with the last painted one. No test runs the loop, so presence of the comparison does not prove the behavior. (Frame text for a limit-reached verdict also quotes the percentage, so a tick can legitimately repaint there.)"
human_verification:
  - test: "Hardware UAT 1: at the charge limit, full, and with `charge_behaviour` set to inhibit-charge, run `usbeehive`"
    expected: "The matching battery verdict line per state (Charge limit reached with the percentage, Battery full, Charging on hold); no 'cable', 'charger' or 'sink' complaint"
    why_human: "Needs a real laptop battery and UCSI Type-C port with a charger; this dev box has no /sys/class/power_supply entries"
  - test: "Hardware UAT 2: with the charger connected while the system discharges (underpowered charger under load), watch `gdbus monitor --system --dest org.usbeehive` and `usbeehive --watch`"
    expected: "Devices6 `on_battery_with_charger` verdict and the --watch line appear about 5 s after the condition starts, not before; a dip shorter than 5 s raises nothing"
    why_human: "The live daemon and watch loop, udev power_supply uevents and real time cannot be run here"
  - test: "Hardware UAT 3: `usbeehive --watch` on the laptop while the battery capacity ticks"
    expected: "No repaint on a capacity tick alone"
    why_human: "See behavior_unverified_items"
  - test: "Hardware UAT 4 (04-04): on the user's Lenovo with the 65 W PPS charger connected, run `usbeehive --list` while BAT0 charges above 15 W and again as it tapers toward full"
    expected: "The PPS profile reads 65W; the charging line reads 'Charging at up to 65W', never 'Contract limited to 15W'; the line does not flip back to a 15 W contract near full (latch, 0170055). The capture used for the fixture has no BAT0, so the real combination has never run"
    why_human: "Needs the laptop, the charger and a charging battery"
  - test: "Hardware UAT 5: on the live bus, check the Devices6 `battery` section on the Type-C entry (`gdbus call --system ... GetDevice`) and run `usbeehive --capture-sysfs` on the laptop"
    expected: "Section keys per spec 5 with real BAT0/AC values; capture copies BAT0 and AC without a serial and no HID battery"
    why_human: "Needs a real battery and a running daemon on the system bus"
---

# Phase 4: Battery-aware charging Verification Report

**Phase Goal:** Charging verdicts know the system battery state. A laptop at its charge limit, on hold or full is no longer reported as a charger, cable or sink problem.
**Verified:** 2026-12-08
**Status:** human_needed (no code gaps; hardware UAT cannot run on this box)
**Re-verification:** No, initial verification

## Goal Achievement

Verified against the code in the `phase-4` worktree, not the SUMMARY files. The phase goal holds in code and tests: a battery that is full, at its limit, on hold, firmware-limited or discharging now reaches the `charging` verdict through an ordered rule list (`CHARGING_RULES`, src/diagnostic.rs) that runs after cable warnings and replaces `device_limit`, `sink_limit` and `fine`. Everything that fixtures can prove is proven. The live behaviors that need a real laptop are listed as human items.

### Observable Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| R1 | ROADMAP 1: each battery fixture gets the right charging verdict; numeric threshold gives "charge limit reached" with the percentage; `[Long_Life]` with no threshold gives the hedged firmware limit; `inhibit-charge` gives "charging on hold"; `Full` gives "battery full"; `Unknown` is not a fault; no battery keeps the previous verdict; old hedge gone | VERIFIED | `tests/battery_scenarios.rs`: `thinkpad_at_its_threshold_on_a_dock_is_charge_limit_reached` (80 of 80, was SinkLimit), `ideapad_conservation_mode_is_firmware_charge_limit` (`Fast Standard [Long_Life]`), `inhibit_charge_is_charging_on_hold`, `force_discharge_is_charging_on_hold_not_on_battery`, `full_battery_on_a_charger_port_is_battery_full`, `unknown_and_charging_status_keep_the_base_verdict`, `no_battery_keeps_the_previous_verdict`, `hid_battery_alone_changes_nothing`. Goldens `battery_charge_limit_reached`, `battery_firmware_long_life` ("Likely a battery-saver limit set by firmware"), `battery_full`, `battery_on_hold`, `on_battery_with_charger` and the Lenovo one carry the text; `charge_limit_reached` detail reads "The battery is at 80% with a charge limit of 80%". Hedge removed from CLI text, CLI `--json` (`charging` object) and Devices6 (`text()` in diagnostic.rs; unit tests at diagnostic.rs 1037/1045 assert its absence). It survives only in the frozen Devices5 `charging_diag` string (`legacy_text`) and its historical README/CHANGELOG entries, by design (D-17, Phase 2 criterion 4). Not a gap, but note it: a Devices5 client still reads the old hedge. |
| R2 | ROADMAP 2: supplies chosen by `type` and `scope`; HID mouse (`scope=Device`) skipped without reading other attributes; `ACAD`, `macsmc-battery`, two-battery ThinkPad handled | VERIFIED | `supply_kind` in src/sysfs/battery.rs reads `scope` first and returns `None` for `Device` before `type`; no name globs. Tests: `hid_device_scope_battery_is_never_the_system_battery` (all other attributes say "discharging battery", result `None`), `device_scope_usb_supply_is_not_ac`, `system_unknown_and_absent_scope_keep_the_battery`, `acad_offline_on_battery`, `macsmc_battery_and_ac`, `two_battery_thinkpad_aggregates`, `out_of_range_capacity_is_dropped`, `zero_end_threshold_is_kept`. Capture uses the same predicate (src/sysfs/capture.rs:318; `tests/capture.rs` BT battery case passes). "Without reading other attributes" is proven by the code order, not by a read trace. |
| R3 | ROADMAP 3: "Charger connected but running on battery" only after 5 s in `usbeehived` and `--watch`, at once in one-shot; a capacity change alone emits no change signal; battery state and new verdicts on Devices6 | VERIFIED | Hold: pure `BatteryHold` (src/battery.rs, 5 s `ON_BATTERY_HOLD`), `DeviceManager::refresh_with_hold` (manager.rs:477) rebuilds the summaries from the same read with the verdict held back. Tests: `on_battery_verdict_waits_for_the_hold` (wake at t0+5 s, clear resets, full hold again), `one_shot_refresh_never_holds`, `no_condition_means_no_wake`, daemon-state tests `the_daemon_state_holds_the_on_battery_verdict` and `an_elapsed_hold_publishes_the_on_battery_verdict`, BatteryHold unit tests. Wiring read in code: `State::refresh` feeds the hold (src/dbus/state.rs), `usbeehived` returns `state.battery_wake` to `run_loop_with`, `--watch` owns its own hold (src/main.rs), `power_supply` in `DAEMON_SUBSYSTEMS` and `WATCH_SUBSYSTEMS`. Capacity: `battery_fingerprint` omits capacity and charge power; `a_capacity_tick_alone_changes_nothing` asserts an empty diff, `a_battery_status_change_reaches_devices6_only`, `verdict_text_or_facts_change_alone_fires_nothing`. Devices6: `battery` section (src/dbus/v6/battery.rs, `SECTION_BUILDERS`, `FEATURES` has `battery`), tests in `mod devices6` and `tests/dbus_v6_interface.rs` pass. The live loops are a human item. |
| R4 | ROADMAP 4: no output says UCSI power figures are "delivered" or "measured" | VERIFIED | `goldens_never_claim_delivered_or_measured` (tests/golden.rs:326) scans every committed golden view; `new_texts_never_say_delivered_or_measured_and_carry_no_remedy` (diagnostic.rs:1118) scans all 11 bottleneck texts incl. the battery ones; `hub_power_never_says_delivered_or_measured` (verdict.rs:1247). My own grep over `src/`, README and AGENTS: the only hits are negations ("never measured flow") and Devices5's frozen "charger can deliver {N}W", which describes the charger's advertised PDO, not a UCSI figure. CLI and Devices6 say "offers". |
| R5 | ROADMAP 5: hedged "cable may be limiting charging" hint (CHG-05) | DEFERRED BY DESIGN | Not implemented, as instructed (D-16, pending user decision: no trustworthy VID/PID rating data). No `charger_ratings.rs`, no `charger_held_back` code. The rule slot is documented in `CHARGING_RULES`. ROADMAP criterion 5 is therefore unmet by design; not counted in the score and not a gap. |
| P1 | Devices5 byte-identical | VERIFIED | `git diff --quiet 4b4c409 -- tests/dbus_interface.rs` exits 0 (unedited since the Phase 3 base and the Phase 4 base `9bd6564`). All 15 `dbus_interface` tests pass; `devices5_isolation::a_battery_changes_nothing_on_devices5` passes. `snapshot_json_string` strips `battery` and `charging`; `legacy_text` keeps the frozen strings; battery fingerprint feeds Devices6 only. One honest caveat, see Warnings: 04-04 knowingly changes Devices5-visible values on affected hardware. |
| P2 | 04-04: no bogus 15 W contract from a UCSI voltage a battery proves wrong | VERIFIED | src/summary/typec.rs:349-420: a charging battery with `charge_power_mw` above the inferred PDO's power clears `is_active`, `active_source_pdo_index`, the `pd_contract` property and the UCSI `requested_mw`; a reading proven wrong stays distrusted while it reads the same (`ctx.ucsi_distrusted`, filled by `read_raw` from the previous snapshot). Tests: `lenovo_battery_charging_at_29w_distrusts_the_5v_ucsi_reading`, `lenovo_battery_charging_below_the_contract_keeps_the_15w_inference`, `a_distrusted_ucsi_reading_stays_distrusted_while_it_reads_the_same`, `lenovo_without_a_battery_is_unchanged`, `lenovo_discharging_or_full_battery_never_distrusts`, `charge_power_falls_back_to_current_times_voltage`; golden `lenovo_ucsi_65w_pps` reads "Charging at up to 65W" and no committed golden contains "Contract limited to 15W". |
| P3 | 04-04: PPS APDO without `maximum_power` rated from its maximum voltage, capped by `pps_power_limited` | VERIFIED | `parse_pdos` in src/sysfs/power.rs (5 unit tests, golden PPS line `3.3-21.0V @ 3.25A - 65W`); `typec_charging_with_pps_charger_and_5a_active_cable` passes. |
| P4 | `--capture-sysfs` copies system batteries and AC but never a `scope=Device` supply | VERIFIED | `supply_kind` shared with the capture filter; `tests/capture.rs` (8 pass, includes the HID BT battery fixture). |
| P5 | `--watch` does not repaint on a capacity tick | PRESENT_BEHAVIOR_UNVERIFIED | Frame-vs-painted comparison exists in `run_watch`, but no test runs the loop. See `behavior_unverified_items`. |

**Score:** 8/9 truths verified (1 present, behavior-unverified); criterion 5 deferred and excluded.

### Requirements Coverage

| Requirement | Status | Evidence |
|-------------|--------|----------|
| CHG-01 power-supply reader by `type`/`scope` | SATISFIED | R2; `Sysfs::power_supplies`, `BatteryState`, Devices6 `battery` section |
| CHG-02 battery-aware verdicts, hedge replaced, Unknown never a fault | SATISFIED | R1, P2, P3 |
| CHG-03 5 s hold in daemon and `--watch` only, `power_supply` subscription, capacity-free fingerprint | SATISFIED in code and tests; live loops need UAT | R3, P5 |
| CHG-04 never "delivered"/"measured" for UCSI figures | SATISFIED | R4 |
| CHG-05 charger hold-back hint | DEFERRED, pending user decision | R5. REQUIREMENTS.md leaves it unchecked on purpose |

No orphaned requirement: REQUIREMENTS.md maps CHG-01..05 to Phase 4 and the plans claim CHG-01..04.

### Behavioral Spot-Checks and Test Runs (run in this worktree)

| Check | Command | Result |
|-------|---------|--------|
| All features | `cargo test --all-features` | pass: lib 463, main 19, usbeehived 5, battery_scenarios 50, capture 8, cli_smoke 7, dbus_interface 15, dbus_v6_interface 26, golden 31, typec_pd 5, usb_enumeration 18, doctests 14 |
| Default features | `cargo test` | pass (lib 389, battery_scenarios 42, golden 31, others) |
| No default features | `cargo test --no-default-features` | pass (290 lib, 7 doctests) |
| Format and lint | `cargo fmt --all --check`; `cargo clippy --all-targets --all-features -- -D warnings` | clean |
| Devices5 test frozen | `git diff --quiet 4b4c409 -- tests/dbus_interface.rs` | exit 0 |
| Probes | none declared by the phase | skipped |

### Anti-Patterns

Scan of every `src/` and `tests/*.rs` file changed in the phase for TBD/FIXME/XXX/TODO/HACK: only a `⟦U+XXXX⟧` golden marker comment, which is not a debt marker. No stubs: all new modules are substantive and wired (data flows from `Sysfs::power_supplies` through `RawRead` and `BuildContext.battery` to `DeviceSummary.battery`/`charging`, the verdict producer, the CLI line and the Devices6 section). `.planning/config.json` is modified in the worktree (`use_worktrees` true to false); unrelated to the phase, not committed here.

### Warnings (not gaps)

1. **Devices5 values change on affected hardware (04-04).** The plan deliberately fixes two real-hardware bugs that Devices5 can see: the PDO `power_mw` of a power-limited PPS APDO, and `is_active`, `contract_mw`, `pd_contract` and `charging_diag` on a UCSI port whose battery proves the voltage wrong. The frozen test and every other fixture are unchanged, so "byte-identical" holds for the contract tests and for every non-affected case, not for the Lenovo case. It is documented in the CHANGELOG. The Devices6 `power` section still publishes the raw UCSI `contract_mv`/`requested_mw` on that port (labelled as the UCSI operating point); 04-04 lists gating it as a candidate follow-up.
2. **Devices5 clients still read the old hedge** in `charging_diag` ("often a battery charge limit"), and "charger can deliver". Intentional (D-17). ROADMAP criterion 1 "the hedge is gone" holds for the CLI and Devices6 only.
3. **D-19 inference.** A battery within 5 points below its end threshold counts as "at the limit", and Discharging there counts as "limit reached" without an explicit AC check beyond the charger port. Wording is not hedged. Reasonable, but UAT 1 should confirm no misleading line on a weak charger under load.
4. **Flapping risk** noted in 04-04 (distrust near equal power) is latched by 0170055 and tested, but only on fixtures.

## Human Verification Required

Hardware UAT cannot be done on this box (no `/sys/class/power_supply` entries, no UCSI port). Items 1 to 5 are in the frontmatter `human_verification` list:

1. **Battery verdicts on the real laptop** at limit, full and inhibit-charge (`usbeehive`).
2. **5 s hold live** in `usbeehived` (`gdbus monitor`) and `usbeehive --watch`.
3. **`--watch` capacity ticks** do not repaint (the behavior-unverified truth).
4. **Lenovo 65 W PPS charger** while BAT0 charges and tapers: 65W line, no return of the 15 W contract.
5. **Devices6 `battery` section and `--capture-sysfs`** on the live bus with real BAT0/AC.

CHG-05 stays open until the user decides how to source rating data.

## Gaps Summary

No gaps. ROADMAP criteria 1 to 4 are met in code and tests; criterion 5 (CHG-05) is deferred by design. The status is `human_needed` because the real-hardware checks above are outstanding and one truth (`--watch` repaint suppression) has no behavioral test.

---

_Verified: 2026-12-08_
_Verifier: Claude (gsd-verifier)_
