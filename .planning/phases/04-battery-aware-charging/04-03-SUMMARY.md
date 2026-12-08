---
phase: 04-battery-aware-charging
plan: 03
subsystem: daemon loop, --watch, change fingerprints, docs
tags: [rust, battery, hold, uevent, power_supply, fingerprint, devices6, watch, docs]

requires:
  - phase: 04-battery-aware-charging
    provides: "04-01: BatteryState, BuildContext.battery, write_power_supply; 04-02: Bottleneck::OnBatteryWithCharger, BuildContext::with_on_battery_pending, DeviceSummary.charging; 04-04: BatteryState.charge_power_mw, the UCSI distrust check"
provides:
  - "battery::BatteryHold + ON_BATTERY_HOLD (5 s), pure, fed with Instants"
  - "DeviceManager::refresh_with_hold (one sysfs read, rebuild with on_battery_pending while the hold runs, returns the wake)"
  - "dbus::State.battery_hold / battery_wake; usbeehived returns the wake to run_loop_with"
  - "power_supply in DAEMON_SUBSYSTEMS and in the CLI's WATCH_SUBSYSTEMS"
  - "Devices6 fingerprint = verdict-free state + battery_fingerprint (no capacity, no charge power); state_changed independent of changed; is_empty counts it"
  - "--watch on run_loop_with with its own BatteryHold; repaints on Initial, Timer or changed output"
  - "BuildContext.ucsi_distrusted latch: a distrusted UCSI reading stays distrusted while it reads the same"
  - "Phase 4 docs: CHANGELOG, README, AGENTS.md, dbus and sysfs module docs"
affects: [phase-4 verification, phase 5-8 (shared usbeehived.rs, manager.rs, main.rs, CHANGELOG)]

actuals:
  tokens: 15400
  tasks: 3
  commits: 4
plan_head_before: 3c3eb8a79a1e279aba3a32ae14521955537e36ef
plan_head_after: 2938849e3986da0c045a99039ef985d903856361

tech-stack:
  added: []
  patterns:
    - "Pure time-based hold: observe(condition, now) -> (elapsed, wake); the caller owns the clock and schedules the wake"
    - "Rebuild from one raw read (RawRead) instead of a second sysfs read when a build input changes"
    - "Two independent change fingerprints: Devices5 (frozen) and Devices6 (adds battery, drops the verdict key)"
    - "Cross-refresh latch derived from the previous snapshot, passed in through BuildContext; the manager keeps no extra field"

key-files:
  created: []
  modified:
    - src/battery.rs
    - src/sysfs/manager.rs
    - src/dbus/state.rs
    - src/bin/usbeehived.rs
    - src/main.rs
    - src/summary/context.rs
    - src/summary/mod.rs
    - src/summary/typec.rs
    - tests/battery_scenarios.rs
    - CHANGELOG.md
    - README.md
    - AGENTS.md
    - src/dbus/mod.rs
    - src/sysfs/mod.rs

key-decisions:
  - "The hold lives with the callers (State, --watch); the manager stays stateless (inferred, D-11 discretion)"
  - "One hold for all ports; the condition is any summary whose battery-aware charging is OnBatteryWithCharger (inferred)"
  - "A D-Bus Refresh call updates State.battery_wake, but the hot-plug loop picks it up only at its own next refresh (inferred, RESEARCH Pitfall 8)"
  - "--watch repaints on Initial or Timer, or when the rendered bytes differ from the last paint (plan-check revision, binding)"
  - "04-04 flapping risk fixed with a latch, not a margin: a distrusted (port, mV) UCSI reading stays distrusted until the reading changes or the supply goes offline (inferred, Rule 1)"
  - "The battery fingerprint also leaves out charge_power_mw (04-04 hand-off), not only capacity"

patterns-established:
  - "New uevent subsystem for the CLI: one entry in WATCH_SUBSYSTEMS (src/main.rs) next to DAEMON_SUBSYSTEMS"

requirements-completed: [CHG-03]

coverage:
  - id: D1
    description: "BatteryHold: 5 s hold, reset on a false condition, zero hold at once, overflowing deadline counts as elapsed"
    requirement: CHG-03
    verification:
      - kind: unit
        ref: "src/battery.rs#tests (hold_reports_only_after_five_seconds, zero_hold_reports_at_once, an_overflowing_deadline_counts_as_elapsed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "refresh_with_hold holds OnBatteryWithCharger for 5 s, resets on Charging, re-waits the full hold; one-shot refresh answers at once; charging_diag identical in every step"
    requirement: CHG-03
    verification:
      - kind: integration
        ref: "tests/battery_scenarios.rs#on_battery_verdict_waits_for_the_hold, one_shot_refresh_never_holds, no_condition_means_no_wake"
        status: pass
    human_judgment: false
  - id: D3
    description: "State::refresh holds the Devices6 verdict and sets battery_wake; a zero hold publishes on_battery_with_charger"
    requirement: CHG-03
    verification:
      - kind: integration
        ref: "tests/battery_scenarios.rs#devices6::the_daemon_state_holds_the_on_battery_verdict, an_elapsed_hold_publishes_the_on_battery_verdict"
        status: pass
    human_judgment: false
  - id: D4
    description: "Capacity tick: empty diff; status and threshold changes reach state_changed only; plan_v5 empty; a data_role change is in both lists"
    requirement: CHG-03
    verification:
      - kind: integration
        ref: "tests/battery_scenarios.rs#a_capacity_tick_alone_changes_nothing, a_battery_status_change_reaches_devices6_only, an_end_threshold_change_on_an_idle_port_is_a_devices6_state_change, a_devices5_visible_change_is_in_both_lists, devices6::a_battery_status_change_plans_no_devices5_signal"
        status: pass
      - kind: integration
        ref: "tests/dbus_interface.rs (unedited, 15 passed)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Distrusted UCSI reading stays distrusted through a taper to 16/14/9 W and a full battery, with an empty diff; unplug and replug at 9 W re-infers 15 W"
    requirement: CHG-02
    verification:
      - kind: integration
        ref: "tests/battery_scenarios.rs#a_distrusted_ucsi_reading_stays_distrusted_while_it_reads_the_same"
        status: pass
    human_judgment: false
  - id: D6
    description: "Real UCSI laptop: battery verdicts, the 5 s hold on the bus and in --watch, no repaint on capacity ticks"
    verification: []
    human_judgment: true
    rationale: "Hardware UAT: the dev box has no battery or UCSI port"

duration: 11min
completed: 2026-12-08
status: complete
---

# Phase 4 Plan 03: On-battery hold, power_supply subscriptions, capacity-free fingerprint and docs Summary

**`usbeehived` and `usbeehive --watch` follow `power_supply` uevents and report "Charger connected but running on battery" only after it has held for 5 s, through a pure `BatteryHold` and a timer wake at its deadline. A battery capacity tick changes nothing, and battery state changes reach Devices6 only. A UCSI reading the battery proved wrong now stays distrusted, which closes the flapping risk 04-04 flagged. The phase is documented and the full AGENTS.md gate is green.**

## Performance

- **Duration:** about 11 min
- **Started:** 2026-12-08T01:37:32Z
- **Completed:** 2026-12-08T01:48:00Z
- **Tasks:** 3 of 3, plus one Rule 1 fix
- **Files modified:** 14

## Contracts

`BatteryHold::observe(condition, now) -> (elapsed, wake)`:

- A false condition clears the start, giving `(false, None)`.
- A true condition records its start on first sight. The deadline is `since.checked_add(hold)`. Before the deadline the result is `(false, Some(deadline))`. At or after it the result is `(true, None)`. An overflowing deadline counts as elapsed, so a returned wake always lies after `now` and the loop cannot spin on it (T-04-07).

`DeviceManager::refresh_with_hold(&mut hold, now) -> Option<Instant>`:

1. One raw read (`RawRead`) covers USB, Type-C, PD and Thunderbolt, `power_supplies().battery_state()`, and the UCSI readings the previous snapshot distrusted.
2. Build the summaries with `on_battery_pending = false`.
3. The condition is that any summary's `charging` bottleneck is `OnBatteryWithCharger`.
4. Call `hold.observe(condition, now)`. If the condition holds and the hold has not elapsed, rebuild from the same raw read with `on_battery_pending = true`.
5. Store the snapshot and return the wake.

`refresh()` is steps 1, 2 and 5 only, so it answers at once.

The fingerprints are split in `Snapshot::diff`:

- `changed` uses the unchanged Devices5 `state_fingerprint`.
- `state_changed` compares its own `devices6_fingerprint`, which is `state_fingerprint_with(s, false)` plus `battery_fingerprint(s)`.
- `battery_fingerprint` is `status|behaviour|type|end threshold|ac_online` as wire tokens. It never includes the capacity or `charge_power_mw`.
- `is_empty` now counts `state_changed`.

## Task Commits

1. **Task 1: the 5 s hold end to end (tracer)**: `a01afd2` (feat)
2. **Task 2: capacity-free fingerprint, Devices5-free battery changes, `--watch` on `power_supply`**: `d7020f6` (feat)
3. **Rule 1 fix: latch a distrusted UCSI voltage**: `0170055` (fix)
4. **Task 3: Phase 4 docs and the gate**: `2938849` (docs)

## Decisions Made

All are inferred and reversible:

- The hold lives with the callers (`State`, `--watch`), and the manager stays stateless. One hold covers every port.
- A D-Bus `Refresh` updates `State.battery_wake`. The hot-plug loop only picks it up at its own next refresh. That happens within 5 s at most if a uevent arrives, and otherwise when the timer it set earlier fires.
- `--watch` renders every refresh into a buffer. It paints only on `Initial` or `Timer`, or when the bytes differ from the last paint (binding plan-check revision). Text mode clears the screen before every paint. JSON mode prints the new document without clearing.
- `WATCH_SUBSYSTEMS` (`usb`, `typec`, `power_supply`) lives in `src/main.rs`. The library `WatchConfig::default` and `src/watch.rs` are unchanged (M-0004).
- 04-04's flapping risk is fixed with a latch rather than a margin. A margin only moves the flip point, while a latch removes it. See deviation 1.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A battery tapering through the inferred PDO's power flipped the 04-04 distrust on every refresh**
- **Found during:** the review of 04-04's hand-off before Task 3. The new `power_supply` subscription makes refreshes frequent, which makes the flip visible.
- **Issue:** On the Lenovo (5 V UCSI reading, 15 W PDO), a battery charging at 29 W distrusts the reading. Near full, the charge power tapers through 15 W. Each refresh on either side of 15 W toggled the active PDO, `contract_mw`, `pd_contract` and the charging verdict. Each toggle fired Devices5 `DeviceChanged` (the active PDO is in that fingerprint) and Devices6 `VerdictChanged`.
- **Fix:** `BuildContext::ucsi_distrusted` (`&[(port_number, mV)]`, default empty, plus `with_ucsi_distrusted`). The manager fills it from the previous snapshot through `summary::distrusted_ucsi_reading`, which matches a summary whose UCSI voltage points at a PDO while it carries no active PDO. `from_typec_port_in` distrusts a reading that is proven wrong now or that is in the latch. The latch clears when the voltage changes or the supply goes offline. One-shot refreshes and every golden are unchanged.
- **Files modified:** `src/summary/context.rs`, `src/summary/mod.rs`, `src/summary/typec.rs`, `src/sysfs/manager.rs`, `tests/battery_scenarios.rs`
- **Commit:** `0170055`
- **Trade-off:** if a real contract later drops to the very voltage the wrong reading showed, the latch keeps distrusting it until that reading changes or the charger is replugged.

**2. [Plan adjustment] `--watch` no longer diffs snapshots**
- The binding plan-check revision replaces "repaint only on a non-empty diff" with comparing the rendered output, so `run_watch` keeps no previous `Snapshot`.

**3. [Docs scope] CHANGELOG capture sentence corrected**
- The Phase 3 `--capture-sysfs` entry said batteries are left out. 04-01 changed that, so the sentence now says system batteries and AC supplies are copied and only `scope=Device` supplies are left out.

**Total deviations:** 3 (1 bug fix, 1 binding revision, 1 doc correction). **Impact:** none on scope. `src/watch.rs`, `Cargo.toml`, `Cargo.lock` and `tests/dbus_interface.rs` are unchanged.

## TDD Note

Task 1 is the tracer. Its implementation and tests were written together and were green on the first run, after one test-only compile fix (`ChargingDiagnostic` has no `PartialEq`, so the test compares the `Debug` output). The tracer gate passed before Task 2: `--lib battery` 24, `--test battery_scenarios` 37 (dbus 44), and the daemon built. In Task 2, one test fixture was corrected: an unconnected port publishes no `data_role`, so the test now uses the charger port. No product code changed for that.

## Verification

Gate (AGENTS.md, 10 commands plus the smoke script), all exit 0:

| Command | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo clippy --all-targets --all-features -- -D warnings` | clean |
| `cargo test` | 533 passed (lib 389, main 19, battery_scenarios 42, capture 8, cli_smoke 7, golden 31, typec_pd 5, usb_enumeration 18, doctests 14) |
| `cargo test --no-default-features` | 297 passed (lib 290, doctests 7) |
| `cargo test --no-default-features --features dbus` | 596 passed (lib 463, usbeehived 5, battery_scenarios 50, dbus_interface 15, dbus_v6_interface 26, typec_pd 5, usb_enumeration 18, doctests 14) |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | clean |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` | clean |
| `cargo +1.85 build --locked --all-features` | built |
| `scripts/dbus-smoke.sh` | `OK (Devices5 + Devices6 served, Generation 1)` |

Other checks:

- Every acceptance grep in the three tasks matches its expected value.
- `git diff --quiet 4b4c409 -- tests/dbus_interface.rs`, `git diff --quiet 9bd6564 -- src/watch.rs` and `git diff --quiet 9bd6564 -- Cargo.toml Cargo.lock` all return 0.
- No golden changed.
- Manual check: `usbeehive --watch --json` on the dev box painted once and exited cleanly on SIGINT.

## Shared files edited (small, additive)

- `src/bin/usbeehived.rs`: one `DAEMON_SUBSYSTEMS` entry, the closure returns the wake, and a new comment.
- `src/sysfs/manager.rs`: `RawRead`, `refresh_with_hold`, the fingerprint split and the latch input.
- `src/main.rs`: `WATCH_SUBSYSTEMS` and `run_watch`.
- `CHANGELOG.md`: new bullets under the existing `[Unreleased]` headings, plus one corrected capture sentence and one sentence appended to the 04-04 Fixed entry.
- `README.md`, `AGENTS.md`, `src/dbus/mod.rs` (one table cell), `src/sysfs/mod.rs` (header).

## Issues Encountered

None.

## Pending human UAT (for the phase VERIFICATION)

These need the user's UCSI laptop with a USB-C charger. The dev box has no battery or UCSI port.

1. At the charge limit, full, and with `charge_behaviour` set to inhibit-charge, `usbeehive` shows the matching battery verdict.
2. With the charger connected while the system discharges (for example an underpowered charger under load), `gdbus monitor --system --dest org.usbeehive` shows the Devices6 `on_battery_with_charger` verdict about 5 s after the condition starts. `usbeehive --watch` shows it after the same delay.
3. `usbeehive --watch` does not repaint on capacity ticks.
4. Carried from 04-04: on the Lenovo with the 65 W charger, the PPS line reads 65W and "Charging at up to 65W" stays as the battery tapers toward full. The latch should keep the 15 W contract from returning.

CHG-05 (charger hold-back) stays deferred per D-16 and needs a user decision.

## User Setup Required

None.

## Next Phase Readiness

All four Phase 4 plans are executed, and the phase is ready for verification. The hardware UAT above is the remaining human step.

## Self-Check: PASSED

- FOUND: src/battery.rs (`pub struct BatteryHold`), src/sysfs/manager.rs (`pub fn refresh_with_hold`), src/bin/usbeehived.rs (`"power_supply"`), src/main.rs (`run_loop_with`)
- FOUND commits: a01afd2, d7020f6, 0170055, 2938849

---
*Phase: 04-battery-aware-charging*
*Completed: 2026-12-08*
