---
phase: 08-live-events
plan: 04
subsystem: dbus
tags: [rust, zbus, devices6, signals, reconnected, resume, grouping]

# Dependency graph
requires:
  - phase: 08-live-events (08-01)
    provides: "group::entry_parents / Group / group_ids, SnapshotDiff.reenumerated, dock fixture helpers in tests/live_events.rs"
provides:
  - "DevicesChanged kind reconnected with detail previous_ids (as, parallel to members), notable false"
  - "Same-id re-enumerations planned as reconnected (same headline) or changed (headline changed); a consumed set places every id once"
  - "group::location_key, group::Pair, group::pair_groups: a removed and an added group that are one tree under new bus numbers pair into one reconnected event"
  - "Pitfall 6: a raised verdict on a paired new id is skipped when its previous id carried the same family with an equal key"
  - "State.resumed (pub, false from State::new); V6View.resumed; reason resume and notable false on every DevicesChanged of a resumed refresh"
  - "tests/live_events.rs: write_dock_on(r, usb2_bus, ss_bus), bump_devnum, baseline_with_dock, previous_ids helpers; 5 new scenarios"
affects: [08-05, 08-06]

actuals:
  tokens: 10743    # chars/4 over the realized diff (42970 bytes)
  tasks: 3
  commits: 3
plan_head_before: 5561b8909ada08706baed9751c9fb7dcfb24ba9a
plan_head_after: d268e08359617107c2b4e8920d5176880f3c86ed

tech-stack:
  added: []
  patterns:
    - "Planner places each id once per refresh through a consumed set, in emission order removed, reconnected, added, changed"
    - "Pairing is pure and conservative: anything short of a full match stays removed plus added"
    - "Resume is a planner input (V6View.resumed), not an Origin variant"

key-files:
  created: []
  modified:
    - src/dbus/emit.rs
    - src/dbus/group.rs
    - src/dbus/state.rs
    - tests/live_events.rs

key-decisions:
  - "Inferred: a reconnected event outside resume carries the Origin membership reason (hotplug / state_change / refresh), the same as added and removed"
  - "Inferred: SuperSpeed-ness (speed >= 5000, false for non-USB) is part of the member match key, so the two halves of a USB 3 hub, which share a location key and often a name, map SuperSpeed to SuperSpeed; first-fit over equal keys is a valid one to one match"
  - "Inferred (Pitfall 6 skip rule): only a raised change on a paired new id is skipped, and only when the paired previous id carried a verdict of the same family with an equal VerdictRef::key (code, severity, culprit) in the prior snapshot; any other verdict of the new id publishes as usual"
  - "Inferred: same-id reconnects need both headlines present and equal; a missing or changed headline goes to changed"
  - "Inferred: location_key returns None for an empty Type-C port name and for a USB bus_port with no '-' (kernel root hubs); a group with any None key never pairs"
  - "Inferred: same-id reconnected events go out before bus-change pairs inside the reconnected block"

patterns-established:
  - "DevicesChanged detail keys are added per kind (previous_ids only on reconnected); spec 8.2 'absent for other kinds' is asserted in tests"
  - "Dock fixtures are parametrized by bus pair (write_dock_on); root hubs already on disk are kept, since UsbDeviceFixture::write cannot rewrite an existing device"

requirements-completed: [LIVE-01, LIVE-02]

coverage:
  - id: D1
    description: "A device or a whole dock re-enumerated at the same location with the same name inside one refresh is one reconnected event, notable false, previous_ids equal to the member ids; no other event names those ids"
    requirement: LIVE-01
    verification:
      - kind: integration
        ref: "tests/live_events.rs#replug_inside_one_refresh_is_one_reconnected_event"
        status: pass
      - kind: integration
        ref: "tests/live_events.rs#dock_replug_inside_one_refresh_is_one_reconnected_group"
        status: pass
    human_judgment: false
  - id: D2
    description: "A replug spread over two refreshes stays a removed then an added, neither carrying previous_ids"
    requirement: LIVE-01
    verification:
      - kind: integration
        ref: "tests/live_events.rs#replug_across_two_refreshes_is_removed_then_added"
        status: pass
    human_judgment: false
  - id: D3
    description: "A dock whose controller returns on new bus numbers in one refresh is one reconnected group with previous_ids naming the old ids; partial or ambiguous matches stay removed plus added; verdicts the old ids carried are not re-raised"
    requirement: LIVE-01
    verification:
      - kind: unit
        ref: "src/dbus/group.rs#tests (7 pairing tests: location_key, pair, old bus live, headline differs, count differs, SuperSpeed tiebreak, each group once)"
        status: pass
      - kind: integration
        ref: "tests/live_events.rs#dock_returning_on_new_buses_is_one_reconnected_group"
        status: pass
    human_judgment: false
  - id: D4
    description: "With State.resumed set, every DevicesChanged of the refresh carries reason resume and notable false; with it unset the Phase 3 expectations are unchanged; State::new leaves it false"
    requirement: LIVE-02
    verification:
      - kind: unit
        ref: "src/dbus/emit.rs#v6_resumed_refresh_reports_reason_resume_and_nothing_notable"
        status: pass
      - kind: unit
        ref: "src/dbus/state.rs#a_new_state_is_not_resumed"
        status: pass
      - kind: integration
        ref: "tests/live_events.rs#resumed_refresh_reports_reason_resume_and_nothing_notable"
        status: pass
    human_judgment: false

duration: 9min
completed: 2026-12-08
status: complete
---

# Phase 8 Plan 04: Reconnected Events and Resume Reason Summary

**Devices6 `DevicesChanged` now reports a replug inside one settle window as one `reconnected` group with `previous_ids` (same-id re-enumerations, and docks returning on new bus numbers paired by location key, headline and SuperSpeed-ness), places every id in one event per refresh, and reports every event of a resumed refresh as `reason` `resume`, not notable.**

## Performance

- **Duration:** 9 min
- **Started:** 2026-12-08T01:23:57Z
- **Completed:** 2026-12-08T01:32:11Z
- **Tasks:** 3
- **Files modified:** 4

## Accomplishments

- `plan_v6_view` splits `SnapshotDiff.reenumerated` by headline: same headline groups into `reconnected` (root and members from `current`, `previous_ids` = member ids); a changed headline joins `state_changed` as `changed` (D-06, D-07).
- A `consumed` set places every id once; emission order `removed`, `reconnected`, `added`, `changed`, then `VerdictChanged` (D-03). `previous_ids` is only on `reconnected` (spec 8.2).
- `src/dbus/group.rs`: `location_key`, `Pair`, `pair_groups` (D-07 bus-change pairing, conservative per T-08-09; linear scans, no recursion per T-08-08). Paired groups leave `removed` / `added` and plan one `reconnected` with the old ids.
- Pitfall 6: a `raised` verdict on a paired new id is skipped when the previous id carried the same family with an equal key; proven by a mutation check (disabling the skip makes `dock_returning_on_new_buses_is_one_reconnected_group` fail with `usb:3-1 re-raised ("hub_power", "within_budget", "info")`).
- `State.resumed` and `V6View.resumed`; one `reasons(origin, resumed)` helper; `notable` false for every event when resumed (D-04, D-13 planner half). `Origin` and the `plan_v6` signature are unchanged.

## Task Commits

1. **Task 1: same-location replug inside one refresh is one reconnected event (tracer)** - `14f7a89` (feat). Tracer gate: automated verify re-run green, expanded.
2. **Task 2: dock returning on new bus numbers pairs into one reconnected group** - `ca8b131` (feat, TDD: 7 unit tests failed to compile before `location_key` / `Pair` / `pair_groups` existed)
3. **Task 3: resume window reports reason resume, nothing notable** - `d268e08` (feat, TDD: tests failed to compile before `State.resumed` / `V6View.resumed` existed)

## Files Created/Modified

- `src/dbus/emit.rs` - reconnected planning, consumed set, pairing call, Pitfall 6 skip, `V6View.resumed`, `reasons` helper, module / `Signal::DevicesChanged` / `plan_v6` docs, one new unit test; the `plan()` test helper gained only `resumed: false`
- `src/dbus/group.rs` - `location_key`, `Pair`, `pair_groups`, module-doc pairing paragraph, 7 unit tests
- `src/dbus/state.rs` - `pub resumed: bool`, set `false` in `State::new`, one unit test
- `tests/live_events.rs` - `root_hub_pair`, `write_dock_on` (`write_dock` delegates with buses 1 and 2), `bump_devnum`, `baseline_with_dock`, `previous_ids`; 5 new tests

## Test Counts

- Targeted: `dbus::group` 17, `dbus::emit::` 15, `--lib dbus::` 93, `live_events` 9 (all pass)
- `cargo test`: 480 passed, 0 failed (golden 23 passed, no golden file changed)
- `cargo test --no-default-features`: 289 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 573 passed, 0 failed (`dbus_interface` 15 passed, unedited; `live_events` 9 passed)
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`: clean
- `scripts/dbus-smoke.sh`: OK (Devices5 + Devices6 served, Generation 1)
- Guards: `git diff e71d9e2 -- tests/dbus_interface.rs tests/golden` empty; no `#[test]` line removed from `src/dbus/emit.rs`

## Decisions Made

See `key-decisions` (all marked inferred). The three the plan asked to record: the `reconnected` reason outside resume is the `Origin` membership reason; SuperSpeed-ness is the member tiebreak; the Pitfall 6 rule skips only `raised` with an equal `key()` of the same family on the paired previous id.

## Deviations from Plan

None in scope or behavior. Small notes:

- `Origin::membership_reason`'s one-line doc now says "added, removed or reconnected" (it serves `reconnected` too); outside the listed `emit.rs` edit areas but doc-only.
- `tests/live_events.rs` also gained `root_hub_pair`, `bump_devnum` and `baseline_with_dock`; `root_hubs` now delegates to `root_hub_pair(r, 1, 2)` (same tree as before). `write_dock_on` skips root hubs already on disk because `UsbDeviceFixture::write` panics on rewriting a device with a driver link.
- `dock_returning_on_new_buses_is_one_reconnected_group` writes `bmAttributes` 0xa0 on the dock hubs so they carry a `hub_power` verdict; without it the dock carries no verdict and the Pitfall 6 assertion would be vacuous.

**Total deviations:** 0 auto-fixed.
**Impact on plan:** none.

## Issues Encountered

None.

Known limits, by design of the plan (not stubs): for a bus-change pair, a verdict the previous id carried that the new id no longer carries gets no `cleared` (the old id is removed, the new id never had it), and a verdict whose key changed publishes as `raised` on the new id, not `updated`. Spec 12(c) ("compared with its previous self") could read either way; worth a look in 08-06 or UAT.

## Known Stubs

None. `State.resumed` is never set by `State::refresh` yet; setting it from the clocks is 08-05's scope by design (plan objective).

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 08-05 sets `state.resumed` from the resume detector on every refresh; the planner already honors it.
- 08-06 docs: the `Devices6Iface::devices_changed` doc in `src/dbus/v6.rs` still says "added, removed or changed" (left alone here: outside this plan's files); CHANGELOG / README should name `reconnected`, `previous_ids` and `reason` `resume`.

---
*Phase: 08-live-events*
*Completed: 2026-12-08*

## Self-Check: PASSED

- Files: src/dbus/emit.rs, src/dbus/group.rs, src/dbus/state.rs, tests/live_events.rs exist
- Commits: 14f7a89, ca8b131, d268e08 are ancestors of HEAD
