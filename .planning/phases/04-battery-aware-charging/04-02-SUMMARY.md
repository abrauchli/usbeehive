---
phase: 04-battery-aware-charging
plan: 02
subsystem: charging verdict, summary model, CLI, Devices6
tags: [rust, battery, charging, verdict, devices6, golden, wording]

requires:
  - phase: 04-battery-aware-charging
    provides: "04-01: BatteryState, BuildContext.battery, DeviceSummary.battery, the Devices5 SnapshotJson clone-and-clear"
provides:
  - "ChargingInputs + ChargingDiagnostic::evaluate_with_battery over an ordered CHARGING_RULES list"
  - "Bottleneck variants BatteryFull, ChargeLimitReached, FirmwareChargeLimit, ChargingOnHold, NotCharging, OnBatteryWithCharger"
  - "DeviceSummary.charging (battery-aware, CLI + Devices6); charging_diag stays the frozen Devices5 value"
  - "BuildContext.on_battery_pending + with_on_battery_pending (the 04-03 hold sets it)"
  - "AT_LIMIT_TOLERANCE_PCT = 5"
  - "six battery goldens and the golden-wide delivered/measured scan"
affects: [04-03, 04-04]

actuals:
  tokens: 32773
  tasks: 3
  commits: 3
plan_head_before: cb5089f3ab965fc56fd9f03af0a3d4c812f26e1e
plan_head_after: d410c6b7fce60b2edd2724a38317a3049221d8ec

tech-stack:
  added: []
  patterns:
    - "Ordered rule list (const slice of fn pointers) over a base classification; first Some wins"
    - "One shared classify() with two text renderers: legacy_text (frozen Devices5) and text (CLI/Devices6)"
    - "Battery-aware sibling field (DeviceSummary.charging) next to a frozen one, read with charging.or(charging_diag)"

key-files:
  created:
    - tests/golden/battery_full.{tree.txt,list.txt,json,model.json}
    - tests/golden/battery_charge_limit_reached.{tree.txt,list.txt,json,model.json}
    - tests/golden/battery_firmware_long_life.{tree.txt,list.txt,json,model.json}
    - tests/golden/battery_on_hold.{tree.txt,list.txt,json,model.json}
    - tests/golden/on_battery_with_charger.{tree.txt,list.txt,json,model.json}
    - tests/golden/hid_battery_only.{tree.txt,list.txt,json,model.json}
  modified:
    - src/diagnostic.rs
    - src/summary/context.rs
    - src/summary/mod.rs
    - src/summary/typec.rs
    - src/summary/usb.rs
    - src/verdict.rs
    - src/output.rs
    - src/dbus/v5.rs
    - tests/battery_scenarios.rs
    - tests/golden.rs
    - tests/golden/epr_charger_epr_cable.model.json
    - tests/golden/epr_charger_spr_cable.{list.txt,json,model.json}
    - tests/golden/power_brick_partner.model.json

key-decisions:
  - "DeviceSummary.charging is a second field next to the frozen charging_diag, skip_serializing_if None (inferred)"
  - "Battery rules only run on a port whose own status is Charging (port_has_charger) (inferred)"
  - "Battery status Charging or Unknown adds no battery code (inferred for Charging; D-07 for Unknown)"
  - "charge_behaviour holds win over limit-reached and full (inferred)"
  - "Producer and CLI fall back to charging_diag when charging is unset (inferred)"
  - "capacity_pct / charge_end_threshold_pct keep a real 0; charger_max_mw / requested_mw drop 0 as unknown (inferred)"
  - "A UCSI-only charger port (status Charging, no PD port) still gets battery codes; without a PD port there is no base (inferred)"

patterns-established:
  - "New charging rule = one fn plus one entry in CHARGING_RULES; new rule input = one field on #[non_exhaustive] ChargingInputs"
  - "Devices6-only DeviceSummary fields are cleared in DevicesIface::snapshot_json_string (battery, charging)"

requirements-completed: [CHG-04]  # CHG-02 delivered here; left Pending in REQUIREMENTS.md until 04-04 (also CHG-02) lands

coverage:
  - id: D1
    description: "Every CHG-02 code fires on its fixture with spec 7.2 severity, culprit and facts; precedence per D-07; Unknown/Charging add no code; no battery keeps the verdict"
    requirement: CHG-02
    verification:
      - kind: unit
        ref: "src/diagnostic.rs#tests (14 new evaluate_with_battery tests)"
        status: pass
      - kind: unit
        ref: "src/verdict.rs#tests (charging_battery_full .. charging_zero_percent_facts_are_kept)"
        status: pass
      - kind: integration
        ref: "tests/battery_scenarios.rs (13 new charging fixture tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Devices6 carries the battery-aware charging verdict; Devices5 ListDevices, Diagnose and SnapshotJson byte-identical with and without a battery"
    requirement: CHG-02
    verification:
      - kind: integration
        ref: "tests/battery_scenarios.rs#devices6::charge_limit_reached_is_the_devices6_charging_verdict"
        status: pass
      - kind: integration
        ref: "tests/battery_scenarios.rs#devices5_isolation::a_battery_changes_nothing_on_devices5"
        status: pass
      - kind: integration
        ref: "tests/dbus_interface.rs (unedited, 15 passed)"
        status: pass
    human_judgment: false
  - id: D3
    description: "No verdict text or golden view says delivered or measured; CLI and Devices6 say the charger offers, without the battery-charge-limit hedge"
    requirement: CHG-04
    verification:
      - kind: integration
        ref: "tests/golden.rs#goldens_never_claim_delivered_or_measured"
        status: pass
      - kind: unit
        ref: "src/diagnostic.rs#new_texts_never_say_delivered_or_measured_and_carry_no_remedy; src/verdict.rs#hub_power_never_says_delivered_or_measured"
        status: pass
    human_judgment: false
  - id: D4
    description: "Battery verdicts on the user's real UCSI laptop (at limit, full, on hold, on battery with charger)"
    verification: []
    human_judgment: true
    rationale: "Hardware UAT: needs the user's UCSI laptop and charger"

duration: 9min
completed: 2026-12-08
status: complete
---

# Phase 4 Plan 02: Battery-aware charging verdict Summary

**The `charging` verdict now knows the system battery: an ordered rule list behind `ChargingDiagnostic::evaluate_with_battery` reports `battery_full`, `charge_limit_reached`, `firmware_charge_limit`, `charging_on_hold`, `not_charging` and `on_battery_with_charger` in the CLI and on Devices6. The text there says "the charger offers" and drops the charge-limit hedge. Devices5 keeps every string byte for byte.**

## Performance

- **Duration:** about 9 min
- **Started:** 2026-12-08T01:17:12Z
- **Completed:** 2026-12-08T01:26:00Z
- **Tasks:** 3 of 3
- **Files modified:** 39 (24 golden files created, 15 modified)

## Accomplishments

- `src/diagnostic.rs`: one shared `classify()`. `legacy_text()` keeps the frozen Devices5 strings, and `text()` produces the CLI/Devices6 wording. `evaluate()` keeps its signature and output, and its existing unit tests are unedited.
- `ChargingInputs` (`#[non_exhaustive]`, `Default`, `Copy`) and `evaluate_with_battery`: the base classification, then `CHARGING_RULES`, where the first rule that answers wins.
- `DeviceSummary.charging` is filled in `from_typec_port_in` after the status is final. The `charging` verdict producer, the CLI charging line and the CLI `--json` `charging` object read it, and fall back to `charging_diag` when it is unset.
- Devices5 `SnapshotJson` clears `charging` next to `battery`. `ListDevices`, `Diagnose` and `SnapshotJson` are pinned byte-identical with and without a battery.
- The `hub_power` detail now says "the children's declared maxima (bMaxPower), not their actual draw".
- Six new goldens, plus a scan over every committed golden view for the words "delivered" and "measured".

## Final shapes (for 04-03 / 04-04)

```rust
pub const AT_LIMIT_TOLERANCE_PCT: u8 = 5;

#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct ChargingInputs<'a> {
    pub pd_port: Option<&'a PowerDeliveryPort>,
    pub cable: Option<&'a CableInfo>,
    pub requested_mw: u32,          // 0 = unknown
    pub requested_ma: u32,          // 0 = unknown
    pub battery: Option<&'a BatteryState>,
    pub port_has_charger: bool,     // typec.rs: s.status == Status::Charging
    pub on_battery_pending: bool,   // typec.rs: ctx.on_battery_pending
}
pub fn ChargingDiagnostic::evaluate_with_battery(&ChargingInputs<'_>) -> Option<ChargingDiagnostic>;

// src/summary/context.rs
pub on_battery_pending: bool;                                   // BuildContext field, default false
pub fn with_on_battery_pending(self, pending: bool) -> Self;

// src/summary/mod.rs
#[serde(skip_serializing_if = "Option::is_none")]
pub charging: Option<ChargingDiagnostic>;                       // right after charging_diag
```

`CHARGING_RULES` order (each rule is a private fn in `src/diagnostic.rs`):

1. `cable_warning_wins`: a base of `CableLimit` or `CableNoEMarker` wins.
2. `on_battery_with_charger`: the battery is gated (see below) and `Discharging`, no `charge_behaviour` holds charge, it is not `at_limit`, and `on_battery_pending` is false. Result: `OnBatteryWithCharger`, `is_warning` true.
3. `battery_explains`, gated. In order: a `charge_behaviour` that holds charge gives `ChargingOnHold`. `Discharging` or `NotCharging` while `at_limit` gives `ChargeLimitReached`. `Full` gives `BatteryFull`. `NotCharging` with no end threshold and charge type `LongLife` gives `FirmwareChargeLimit`.
4. Comment-only slot for the CHG-05 charger hold-back rule (D-16). No code exists for it.
5. `not_charging`, gated: `NotCharging` gives `NotCharging`.
6. If no rule answers, the base stands (`device_limit`, `sink_limit`, `fine`). Without a PD port there is no base, so the result is `None`.

The gate (`battery_on_charger`) requires a battery that is present, `port_has_charger`, and a status that is neither `Unknown` nor `Charging`. `at_limit` requires a known capacity and a known end threshold, with capacity >= threshold minus 5 (saturating).

For 04-04's battery-aware distrust of UCSI voltage, extend `ChargingInputs` with a field and add one rule or one `classify` input. Nothing needs reshaping.

## New text (CLI and Devices6 only)

| Code | Summary | Detail |
|---|---|---|
| `cable_limit` | Cable is limiting charging speed | Cable rated for {c}W; the charger offers {m}W |
| `cable_no_emarker` | Cable may be limiting current to 3A | Contract offers {x.x}A but the device requests 3.0A and no cable e-marker is visible — cables without an e-marker are limited to 3A |
| `device_limit` | Contract limited to {a}W | Negotiated {a}W of the {m}W the charger offers; the device sets its own draw |
| `sink_limit` | Device is limiting its draw to {r}W | Contract allows {a}W; the device requests up to {r}W and sets its own draw |
| `fine` | Charging at up to {a}W | (empty) |
| `battery_full` | Battery full | The battery is full at {p}%; the charger keeps it topped up (without "at {p}%" when the capacity is unknown) |
| `charge_limit_reached` | Charge limit reached | The battery is at {p}% with a charge limit of {t}%; charging pauses at the limit |
| `firmware_charge_limit` | Likely a battery-saver limit set by firmware | The battery is not charging[ at {p}%] and reports the Long Life charge type; that usually means firmware caps the charge |
| `charging_on_hold` | Charging on hold | The battery charge behavior is set to {inhibit charge \| inhibit charge while awake \| force discharge}, so the battery does not charge |
| `not_charging` | Not charging | The battery is not charging[ at {p}%] and no charge limit or hold setting explains it; usually firmware or thermal policy |
| `on_battery_with_charger` | Charger connected but running on battery | The battery is discharging[ at {p}%] while {the charger offers {m}W \| a charger is connected} |

Severities, culprits and facts follow spec 7.2:

- `battery_full`: info, culprit battery; facts `battery_status`, `capacity_pct`.
- `charge_limit_reached`: info, culprit battery; facts `capacity_pct`, `charge_end_threshold_pct`.
- `firmware_charge_limit`: info, culprit battery; facts `charge_type`, `capacity_pct`.
- `charging_on_hold`: notice, culprit battery; fact `charge_behaviour`.
- `not_charging`: info, culprit battery; facts `battery_status`, `capacity_pct`.
- `on_battery_with_charger`: warning, culprit unknown; facts `battery_status`, `charger_max_mw`, `requested_mw`.

## Task Commits

1. **Task 1: battery_full end to end (tracer)**: `1e07b64` (feat)
2. **Task 2: full rule list, honest base text, facts, Devices5 isolation**: `5853af3` (feat)
3. **Task 3: five goldens, word scan, hub_power wording**: `d410c6b` (test)

## Reviewed golden diffs

- Task 1: four new `battery_full.*` files. A `charging` object equal to `charging_diag` was added to `epr_charger_epr_cable.model.json`, `epr_charger_spr_cable.model.json` and `power_brick_partner.model.json`. Nothing else changed.
- Task 2: in `epr_charger_spr_cable.list.txt`, `.json` and the `charging` object of `.model.json`, the CableLimit detail changed to "Cable rated for 100W; the charger offers 140W". `charging_diag` in the model.json keeps "but charger can deliver 140W". Nothing else changed.
- Task 3: 20 new files only. I checked every `list.txt` charging line against the plan's behavior list. Every `hid_battery_only` view is byte-identical to `epr_charger_epr_cable`, and its model.json has no `battery` key. `tests/golden` now holds 107 files.

## Decisions Made

Inferred decisions, all reversible:

- `DeviceSummary.charging` sits directly after `charging_diag` and serializes with `skip_serializing_if = "Option::is_none"`. The CLI model dump therefore gains a `charging` object on charger ports.
- The battery rules only run when the port's own status is `Charging`. A laptop on barrel AC gets no battery code on an idle Type-C port.
- A battery status of `Charging` adds no battery code, the same as `Unknown`.
- A hold setting in `charge_behaviour` wins over a reached limit and over a full battery.
- The producer and the CLI read `charging`, and fall back to `charging_diag` only when `charging` is unset (summaries built by hand in tests).
- `capacity_pct` and `charge_end_threshold_pct` keep a real 0. `charger_max_mw` and `requested_mw` treat 0 as unknown and leave it out (`known_uint`).
- A charger port without a PD port (UCSI supply only) still gets a battery code. It has no base verdict to fall back to.
- In `firmware_charge_limit`, a numeric end threshold takes precedence: with a threshold and no limit reached, the code is `not_charging`.
- `OnBatteryWithCharger` says "a charger is connected" when no charger maximum is known.
- REQUIREMENTS.md marks only CHG-04 complete. CHG-02 stays Pending because plan 04-04 (real-hardware findings) also covers CHG-02.
- `ChargingOnHold` is a notice, but the CLI shows it with the green check mark. The CLI marks only `is_warning` codes in yellow, as before.

## Deviations from Plan

### Auto-fixed Issues

**1. [Plan-check revision, binding] Devices5 SnapshotJson clears `charging`**
- **Found during:** Task 1
- **Fix:** `DevicesIface::snapshot_json_string` sets `charging` to `None` next to `battery`. The `devices5_isolation` test also compares the `SnapshotJson` string.
- **Files modified:** `src/dbus/v5.rs` (not in the plan's `files_modified`)
- **Commit:** `1e07b64`

**2. [Plan adjustment] Task 1 unit test reworded in Task 2**
- **Issue:** Task 1's "no battery gives exactly what `evaluate` gives" cannot hold once Task 2 rewords the base text.
- **Fix:** the test became `no_battery_gives_the_legacy_classification`. It checks the same bottleneck, summary and `is_warning` for every base code, and the same detail for `Fine`.
- **Commit:** `5853af3`

**Total deviations:** 2 (1 binding revision, 1 test adjustment). **Impact:** none on scope.

## TDD Note

Task 1 is the tracer. The gate check reran its `<verify>` end to end and it passed before expansion. In Tasks 2 and 3, each implementation was written together with its tests and green on the first targeted run. No RED failure was observed separately.

## Verification

- After each task, the targeted tests: `cargo test --lib diagnostic`, `--lib verdict`, `--test battery_scenarios` (default and dbus features), `--test golden` (without `USBEEHIVE_UPDATE_GOLDEN`).
- Full suites, after Task 2 and again after Task 3 (final counts):
  - `cargo test`: 508 passed (lib 378, main 19, battery_scenarios 29, capture 8, cli_smoke 7, golden 30, typec_pd 5, usb_enumeration 18, doctests 14)
  - `cargo test --no-default-features`: 291 passed (lib 284, doctests 7)
  - `cargo test --no-default-features --features dbus`: 569 passed (lib 452, usbeehived 5, battery_scenarios 34, dbus_interface 15, dbus_v6_interface 26, typec_pd 5, usb_enumeration 18, doctests 14)
- These were also clean: `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo clippy --all-targets --all-features -- -D warnings`, and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` with both default and all features.
- Guards: `git diff --quiet 4b4c409 -- tests/dbus_interface.rs` returns 0. `Cargo.toml` and `Cargo.lock` are unchanged. `charger_held_back` does not appear in `src/diagnostic.rs` or `src/verdict.rs`. Exactly 1 golden contains "can deliver" (the frozen `charging_diag` in `epr_charger_spr_cable.model.json`), and 3 contain "charger offers".

## Shared files edited (small, additive)

`src/verdict.rs`, `src/output.rs`, `src/summary/context.rs`, `src/summary/mod.rs`, `tests/golden.rs`, `src/dbus/v5.rs` (one line).

## Issues Encountered

None.

## Pending UAT

- Hardware UAT on the user's UCSI laptop: does a real 80 % threshold, a full battery, an inhibit-charge setting and a discharging-on-charger state each give the expected CLI line and Devices6 `charging` verdict? This needs the laptop and the user.

## User Setup Required

None.

## Next Phase Readiness

- 04-04: real-hardware findings (PPS power fix, battery-aware distrust of UCSI voltage). Add the new input to `ChargingInputs`, and add a rule to `CHARGING_RULES` or an input to `classify`.
- 04-03: the 5 s hold sets `BuildContext::with_on_battery_pending(true)` while the hold has not elapsed. `Bottleneck::OnBatteryWithCharger` is the code the hold suppresses. The CHANGELOG should note the new `charging` key in the CLI model dump and `--json` (Devices5 unchanged).

## Self-Check: PASSED

- FOUND: src/diagnostic.rs, tests/battery_scenarios.rs, tests/golden.rs, tests/golden/battery_full.list.txt, tests/golden/hid_battery_only.model.json
- FOUND commits: 1e07b64, 5853af3, d410c6b

---
*Phase: 04-battery-aware-charging*
*Completed: 2026-12-08*
