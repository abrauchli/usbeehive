---
phase: 08-live-events
plan: 01
subsystem: dbus
tags: [rust, zbus, devices6, signals, grouping, sysfs]

# Dependency graph
requires:
  - phase: 03-devices6
    provides: "plan_v6 / plan_v6_view skeleton, SnapshotDiff verdict channel, State generation bookkeeping"
provides:
  - "src/dbus/group.rs: entry_parents (bus chain, USB 2 companion, Type-C links), Group, group_ids"
  - "plan_v6_view emits one DevicesChanged per group (root = topmost changed ancestor)"
  - "SnapshotDiff.reenumerated, counted by is_empty and has_generation_events"
  - "Family::is_raised_only; cleared fault verdicts advance nothing and plan nothing"
  - "tests/live_events.rs with the reusable dock fixture helpers"
affects: [08-02, 08-03, 08-04, 08-05, 08-06]

actuals:
  tokens: 10930    # chars/4 over the realized diff (43718 bytes)
  tasks: 3
  commits: 3
plan_head_before: 296104d31dac52c028d5144229ad59417e0062d0
plan_head_after: 78ac3d41f4c1445c0764cd57df91aa14a91c6b9e

tech-stack:
  added: []
  patterns:
    - "Pure grouping module over summary slices (no I/O), every parent walk bounded by parents.len() + 1"
    - "Parent links are grouping facts, never verdict culprits"

key-files:
  created:
    - src/dbus/group.rs
    - tests/live_events.rs
  modified:
    - src/dbus/emit.rs
    - src/dbus/mod.rs
    - src/sysfs/manager.rs
    - src/verdict.rs

key-decisions:
  - "entry_parents link order: bus chain, then USB 2 companion, then Type-C (plan-specified)"
  - "Inferred: Type-C tree tops are read from the bus-chain + companion links only, so a second port that names the same tree (either half) finds the top already parented and is skipped (first port in summaries order wins)"
  - "Inferred: members are root first, then snapshot order; groups ordered by the root's snapshot position; ids missing from the snapshot trail as single-member groups in input order"
  - "Inferred: notable of a group = is_notable(root summary); changed groups stay notable=false as before"
  - "Inferred: reenumerated compares (bus_num, dev_num) of entries carrying a usb_device on both sides; Type-C entries carry none and are never listed"

patterns-established:
  - "New entry kinds fold into grouping by adding one link in entry_parents; group_ids never branches on id kind"
  - "Raised-only verdict families stay in verdict_cleared (since bookkeeping) but are filtered from Generation and from VerdictChanged cleared"

requirements-completed: [LIVE-01]

coverage:
  - id: D1
    description: "A hub plugged with two children in one refresh plans one grouped DevicesChanged added event rooted at the hub"
    requirement: LIVE-01
    verification:
      - kind: integration
        ref: "tests/live_events.rs#hub_with_two_children_adds_as_one_group"
        status: pass
    human_judgment: false
  - id: D2
    description: "A USB 3 dock on two buses behind a Type-C port is one added and one removed group rooted at the SuperSpeed hub; Devices5 keeps one signal per entry"
    requirement: LIVE-01
    verification:
      - kind: integration
        ref: "tests/live_events.rs#usb3_dock_on_two_buses_adds_as_one_group"
        status: pass
      - kind: integration
        ref: "tests/live_events.rs#usb3_dock_unplug_removes_as_one_group"
        status: pass
      - kind: unit
        ref: "src/dbus/group.rs#tests (10 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Two devices plugged into an unchanged dock in one refresh are two separate groups"
    requirement: LIVE-01
    verification:
      - kind: integration
        ref: "tests/live_events.rs#two_devices_into_an_unchanged_dock_are_two_groups"
        status: pass
    human_judgment: false
  - id: D4
    description: "SnapshotDiff.reenumerated lists same-location re-enumerations and drives Generation"
    verification:
      - kind: unit
        ref: "src/sysfs/manager.rs#reenumeration_at_the_same_location_is_listed"
        status: pass
      - kind: unit
        ref: "src/sysfs/manager.rs#same_dev_num_is_not_a_reenumeration_and_type_c_is_never_listed"
        status: pass
    human_judgment: false
  - id: D5
    description: "A cleared fault verdict advances no Generation and plans no VerdictChanged cleared"
    verification:
      - kind: unit
        ref: "src/sysfs/manager.rs#a_cleared_raised_only_verdict_does_not_advance_the_generation"
        status: pass
      - kind: unit
        ref: "src/verdict.rs#only_fault_is_raised_only"
        status: pass
      - kind: unit
        ref: "src/dbus/emit.rs#v6_cleared_raised_only_verdict_plans_no_verdict_changed"
        status: pass
    human_judgment: false

duration: 7min
completed: 2026-12-08
status: complete
---

# Phase 8 Plan 01: Grouped DevicesChanged and Diff Field Summary

**Devices6 `DevicesChanged` now folds every changed entry under its topmost changed ancestor, with a USB 3 dock's SuperSpeed hub, its USB 2 companion hub and the Type-C port it is plugged into joined in one parent map; `SnapshotDiff` gains `reenumerated`, and `fault` verdicts are raised-only.**

## Performance

- **Duration:** 7 min
- **Started:** 2026-12-08T01:02:56Z
- **Completed:** 2026-12-08T01:09:29Z
- **Tasks:** 3
- **Files modified:** 6

## Accomplishments

- New private `src/dbus/group.rs`:
  - `pub(super) fn entry_parents(summaries: &[DeviceSummary]) -> BTreeMap<String, String>`: child id to parent id. Links in order: (1) USB bus chain via `parent_bus_port`; (2) USB 2 companion: a USB entry with no bus-chain parent, speed < 5000 and a `port_peer_id` naming the `port_id` of an entry with speed >= 5000 hangs under it; (3) Type-C: the top of the partner's `usb_name` tree (tops from links 1-2) hangs under the port, first port wins.
  - `pub(super) struct Group { root: String, members: Vec<String> }`
  - `pub(super) fn group_ids(ids, summaries, parents) -> Vec<Group>`: topmost ancestor in `ids` is the root; unchanged ancestors are skipped, not stops; walks bounded by `parents.len() + 1` (T-08-01).
- `plan_v6_view` emits one `DevicesChanged` per group for `removed` (prior snapshot and parents), `added` and `changed` (current); module and field docs rewritten for grouped events. Phase 3 single-member unit tests pass unmodified.
- `SnapshotDiff::reenumerated` (ids whose USB `bus_num` / `dev_num` changed), counted by `is_empty` and `has_generation_events`.
- `Family::is_raised_only` (only `Fault`); a cleared raised-only verdict stays in `verdict_cleared` (so `State::advance_since` drops its `since`), but neither advances `Generation` nor plans `VerdictChanged` `cleared`.
- `tests/live_events.rs` (`#![cfg(feature = "dbus")]`) with helpers later plans reuse: `make_state`, `root_hub`, `root_hubs` (usb1 + usb2 root hubs, peered `usb1-port1` / `usb2-port1`, empty Type-C `port0`), `root_port`, `write_hub`, `write_leaf`, `write_dock` (`2-1` + `2-1.1` on bus 2, `1-1` + `1-1.2` on bus 1), `attach_partner` (`port0-partner` with USB child `2-1`), `remove_dock`, `state_with_dock` (bare refresh, then dock refresh), `DOCK_MEMBERS`, `devices_changed_events`, `string`, `boolean`.

## Task Commits

1. **Task 1: group DevicesChanged under the topmost changed ancestor (tracer)** - `3cd8131` (feat)
2. **Task 2: fold a USB 3 dock's two bus trees and its Type-C port into one group** - `7f5a036` (feat, TDD: unit tests written first, 4 of 10 failed before the links)
3. **Task 3: SnapshotDiff.reenumerated and raised-only fault clearing** - `78ac3d4` (feat, TDD: tests failed to compile before the field and method existed)

## Files Created/Modified

- `src/dbus/group.rs` - grouping module and its 10 unit tests
- `src/dbus/mod.rs` - `mod group;` and one "Where things live" row
- `src/dbus/emit.rs` - grouped `plan_v6_view`, raised-only `cleared` filter, docs, one new test
- `src/sysfs/manager.rs` - `reenumerated` field and computation, `is_empty` / `has_generation_events` updates, 3 new tests
- `src/verdict.rs` - `Family::is_raised_only` and a test
- `tests/live_events.rs` - dock fixture helpers and 4 integration tests

## Test Counts

- `cargo test`: 445 passed, 0 failed (golden: 23 passed, no golden file changed)
- `cargo test --no-default-features`: 261 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 520 passed, 0 failed (`dbus_interface`: 15 passed, unedited; `live_events`: 4 passed)
- Targeted: `dbus::group` 10, `dbus::emit::` 14, `sysfs::manager::` 31, `verdict::` 20
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `cargo doc --no-deps [--all-features]` with `-D warnings`: clean

## Decisions Made

See `key-decisions` in the frontmatter. Inferred (reversible) choices, marked as such there: how "first port wins" is realized (tops read from the USB-only links), group and member ordering details, `notable` from the root, and `reenumerated` read from `usb_device` only.

## Deviations from Plan

None in scope or behavior. Two small notes:

- `tests/live_events.rs` also defines `root_hub`, `root_port`, `write_hub`, `write_leaf`, `state_with_dock` and `DOCK_MEMBERS` beyond the helpers the plan named, to keep the four tests short.
- The emit test `v6_cleared_raised_only_verdict_plans_no_verdict_changed` cannot fail without the filter today: no `fault` producer exists yet, so a `fault` cleared change finds no prior verdict to publish. It pins the plan output and the diff-only case; the end-to-end proof with a real `fault` verdict stays in 08-05 as planned. The generation side is proven by the manager test, which does fail without the change.

**Total deviations:** 0 auto-fixed.
**Impact on plan:** none.

## Issues Encountered

None.

## Known Stubs

None. `SnapshotDiff.reenumerated` advances `Generation` but plans no Devices6 event yet; the `reconnected` / `changed` planning for it is 08-04's scope by design.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 08-02 to 08-05 can build on `group::entry_parents` / `group_ids`, `SnapshotDiff.reenumerated`, `Family::is_raised_only` and the dock helpers in `tests/live_events.rs`.
- `src/verdict.rs`, `src/dbus/emit.rs` and `src/sysfs/manager.rs` edits are small and additive for the merge with Phases 4-7.

---
*Phase: 08-live-events*
*Completed: 2026-12-08*

## Self-Check: PASSED

- Files: src/dbus/group.rs, tests/live_events.rs exist
- Commits: 3cd8131, 7f5a036, 78ac3d4 are ancestors of HEAD
