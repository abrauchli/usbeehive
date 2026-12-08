---
phase: 07-display-and-displayport-lanes
plan: 01
subsystem: typec
tags: [typec, displayport, altmode, sysfs, devices6, capture, golden]

requires:
  - phase: 03-model-refactor-and-devices6-skeleton
    provides: Devices6 typec section, put/token conventions, golden harness, capture walker
provides:
  - "TypeCAltMode.dp_pin_assignment / dp_configuration / dp_hpd read from the partner altmode's displayport/ group (SVID 0xFF01 only)"
  - "TypeCAltMode::dp_entered_pin, TypeCAltMode::dp_lanes, free fn typec::dp_pin_token (table 4.40)"
  - "Summary properties transport.dp_lanes and transport.dp_pin_assignment with output.rs labels"
  - "Devices6 typec.dp_lanes (u) and typec.dp_pin_assignment (s)"
  - "--capture-sysfs copies displayport/ inside altmode dirs"
  - "fixture_builder::write_partner_dp; goldens dp_altmode_pin_d_two_lanes, dp_altmode_pin_unconfigured"
affects: [07-04 Type-C join (reads dp_hpd), 07-05 display verdict adapter_limit (reads dp_lanes)]

actuals:
  tokens: 10106
  tasks: 3
  commits: 3
plan_head_before: dd802049bf452cddfd9cc8fb75e33fe5e037c876
plan_head_after: 6d82757ed084b0de8d06a01bb0436630fa41b80f

tech-stack:
  added: []
  patterns:
    - "One derivation (TypeCAltMode::dp_lanes / dp_pin_token) feeds both the CLI summary and Devices6"

key-files:
  created:
    - tests/golden/dp_altmode_pin_d_two_lanes.{tree.txt,list.txt,json,model.json}
    - tests/golden/dp_altmode_pin_unconfigured.{tree.txt,list.txt,json,model.json}
  modified:
    - src/typec.rs
    - src/sysfs/typec.rs
    - src/summary/typec.rs
    - src/output.rs
    - src/dbus/v6/typec.rs
    - src/sysfs/capture.rs
    - tests/fixture_builder.rs
    - tests/golden.rs
    - tests/capture.rs
    - tests/dbus_v6_interface.rs

key-decisions:
  - "An unreadable displayport/configuration gives no lane count (treated as not configured; inferred, the safe direction)"
  - "transport.dp_pin_assignment is pushed for any entered, configured pin (also A/B/F, which carry no lane count)"
  - "New TypeCAltMode fields are skip_serializing_if None, so every pre-existing model.json golden stays byte-identical"

patterns-established:
  - "DP facts read only for SVID 0xFF01; other SVIDs leave the three fields None even if a displayport/ dir exists"

requirements-completed: [LINK-09]

coverage:
  - id: D1
    description: "Lane count from the bracketed pin of an entered, configured DP altmode (C/E=4, D=2, A/B/F none)"
    requirement: LINK-09
    verification:
      - kind: unit
        ref: "src/typec.rs#dp_lanes_by_pin, dp_lanes_none_unless_entered_and_configured, dp_pin_token_maps_table_4_40"
        status: pass
    human_judgment: false
  - id: D2
    description: "CLI list/tree/JSON show DisplayPort lanes and pin assignment on the Type-C port; unconfigured pin shows none"
    requirement: LINK-09
    verification:
      - kind: integration
        ref: "tests/golden.rs#dp_altmode_pin_d_two_lanes, dp_altmode_pin_unconfigured"
        status: pass
    human_judgment: false
  - id: D3
    description: "Devices6 typec.dp_lanes / typec.dp_pin_assignment"
    requirement: LINK-09
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs#dp_lanes_on_entered_pin_d, dp_lanes_absent_when_configuration_is_usb"
        status: pass
    human_judgment: false
  - id: D4
    description: "--capture-sysfs replay keeps the lane count"
    requirement: LINK-09
    verification:
      - kind: integration
        ref: "tests/capture.rs#capture_copies_displayport_attributes"
        status: pass
    human_judgment: false
  - id: D5
    description: "Real USB-C DisplayPort adapter or dock shows its lane count"
    verification: []
    human_judgment: true
    rationale: "Needs a physical DP alt-mode adapter on this host; fixtures model the kernel layout only"

duration: 5min
completed: 2026-12-08
status: complete
---

# Phase 7 Plan 01: DisplayPort lanes Summary

**Type-C ports report `DisplayPort lanes: 2|4` and the pin assignment token from the partner altmode's bracketed `displayport/` attributes, only when the DP mode is entered and configured, on CLI text/JSON, Devices6 and capture replays.**

## Performance

- **Duration:** about 5 min (measured from the plan ledger)
- **Started:** 2026-12-08T01:08:14Z
- **Completed:** 2026-12-08T01:12:54Z
- **Tasks:** 3
- **Files modified:** 18 (10 source/test files, 8 new golden views)

## Accomplishments
- `TypeCAltMode` carries `dp_pin_assignment`, `dp_configuration`, `dp_hpd`; `read_altmodes` fills them for SVID 0xFF01 through `reader::read_bracketed` / `read_int`.
- `dp_entered_pin` / `dp_lanes` implement D-02 and D-02a (active AND configuration not USB AND a bracketed pin); `dp_pin_token` is the single table 4.40 mapping.
- Summary pushes `transport.dp_lanes` and `transport.dp_pin_assignment`; `output.rs` labels them "DisplayPort lanes" / "DisplayPort pin assignment".
- Devices6 `typec` publishes `dp_lanes` (u) and `dp_pin_assignment` (s) from the same helpers.
- `--capture-sysfs` copies `displayport/` inside altmode dirs; replay JSON keeps `transport.dp_lanes`.

## Task Commits

1. **Task 1: Pin D partner shows "DisplayPort lanes: 2" (tracer)** - `0684a7c` (feat)
2. **Task 2: Devices6 dp_lanes / dp_pin_assignment** - `7d0e12b` (feat)
3. **Task 3: Capture displayport attributes; unconfigured pin shows no lanes** - `6d82757` (feat)

## Files Created/Modified
- `src/typec.rs` - new fields, `dp_entered_pin`, `dp_lanes`, `dp_pin_token`, unit tests
- `src/sysfs/typec.rs` - `read_displayport_group` for 0xFF01 altmodes, tempdir tests
- `src/summary/typec.rs` - lane and pin properties after the transport flags, tests
- `src/output.rs` - two `property_label` rows and a render test
- `src/dbus/v6/typec.rs` - `dp_lanes` / `dp_pin_assignment` keys, module doc, unit tests
- `src/sysfs/capture.rs` - `displayport/` copy in altmode children
- `tests/fixture_builder.rs` - `write_partner_dp`
- `tests/golden.rs` + 8 new golden views - two scenarios
- `tests/capture.rs` - fixture carries the DP group; `capture_copies_displayport_attributes`
- `tests/dbus_v6_interface.rs` - two integration tests (appended at the end)

## Decisions Made
- Unreadable `configuration` means no lane count (inferred in the plan; kept).
- The pin token is published for any entered, configured pin, also A/B/F, as the plan's behavior list requires.

## Deviations from Plan

None - plan executed exactly as written. (Added one small `output.rs` render test for the two labels; within the task's files.)

## Verification
- `cargo test`: 454 passed, 0 failed
- `cargo test --no-default-features`: 266 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 515 passed, 0 failed
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`: clean
- `tests/dbus_interface.rs` unchanged vs `4b4c409`; only this plan's two scenario commits touch `tests/golden`; `Cargo.toml` / `Cargo.lock` unchanged

## Pending Human UAT
- Plug a real USB-C DisplayPort adapter or dock (ideally one pin D dock with USB 3 and one 4-lane adapter) and check `usbeehive` shows `DisplayPort lanes: 2` / `4` on the port, and that `--capture-sysfs` of that host replays the same line. Not blocking.

## Next Phase Readiness
- 07-04 can read `TypeCAltMode::dp_hpd` for the heuristic join; 07-05's `adapter_limit` rule can read `dp_lanes()`.
- CHANGELOG note on the three new public `TypeCAltMode` fields (semver: struct literals downstream) lands in 07-05 per plan.

## Self-Check: PASSED
- All listed files exist; commits 0684a7c, 7d0e12b, 6d82757 are ancestors of HEAD.
