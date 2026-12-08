---
phase: 08-live-events
plan: 03
subsystem: dbus
tags: [rust, devices6, verdicts, fault-hints, kernel-section, live-02]

# Dependency graph
requires:
  - phase: 08-live-events (08-02)
    provides: "FaultTracker (observe, apply, note), FaultHint, OverCurrentNote, DeviceSummary.fault"
  - phase: 08-live-events (08-01)
    provides: "raised-only cleared suppression for Family::Fault in SnapshotDiff"
provides:
  - "DeviceManager::enable_fault_tracking (idempotent), note_over_current (no-op without tracking), refresh_with_resume(resumed); refresh() delegates with false"
  - "fault verdict producer in PRODUCERS: over_current (warning) and reenumerated (notice), culprit unknown"
  - "kernel.over_current_count on USB entries with a readable hub-port counter; kernel.reenumeration_count on Type-C ports with a partner (fault tracking only)"
  - "Features lists verdict:fault between verdict:data_rate and verdict:hub_power"
affects: [08-04, 08-05, 08-06]

actuals:
  tokens: 5300     # chars/4 over the realized diff (21027 bytes)
  tasks: 2
  commits: 2
plan_head_before: 63c65d68aa966203d24aab4dd81c0c6573a2be1a
plan_head_after: 117e95396b36b7959212660d890d91a763eca6be

tech-stack:
  added: []
  patterns:
    - "Optional stateful tracker owned by DeviceManager, applied to fresh summaries before the Snapshot is stored"
    - "One producer serves both entry kinds: the FaultHint already carries the Type-C port's aggregate"

key-files:
  created: []
  modified:
    - src/sysfs/manager.rs
    - src/verdict.rs
    - src/dbus/v6/kernel.rs
    - src/dbus/v6.rs
    - tests/dbus_v6_interface.rs

key-decisions:
  - "over_current wins over reenumerated when both counts are above 0; the verdict then carries only the over_current_count fact"
  - "Inferred: a hint with a readable but unchanged counter (over_current_count Some(0)) and a re-enumeration still yields the reenumerated notice"
  - "Inferred: a Type-C port's kernel section publishes reenumeration_count 0 too (the port is being watched), mirroring over_current_count 0 on USB entries (D-10)"

patterns-established:
  - "Fault wording is fixed, hedged and digit-free; the counts travel only as facts and kernel keys"

requirements-completed: [LIVE-02]

coverage:
  - id: D1
    description: "With tracking on, a hub-port over_current_count rise 0 to 2 raises one fault over_current warning (culprit unknown, fact over_current_count 2) on the device behind the port and publishes kernel.over_current_count; a port without a counter file gets no key"
    requirement: LIVE-02
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs#over_current_rise_raises_a_fault_warning_and_the_kernel_count"
        status: pass
      - kind: unit
        ref: "src/verdict.rs#fault_over_current_is_a_warning_with_an_unknown_culprit, fault_publishes_nothing_without_a_rise; src/dbus/v6/kernel.rs#over_current_count_is_published_only_with_a_readable_counter"
        status: pass
    human_judgment: false
  - id: D2
    description: "A re-enumeration under an attached Type-C partner raises a fault reenumerated notice on usb:1-1 and typec:port0 and the port publishes kernel.reenumeration_count 1"
    requirement: LIVE-02
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs#reenumeration_under_the_partner_raises_a_notice_on_device_and_port"
        status: pass
      - kind: unit
        ref: "src/verdict.rs#fault_reenumerated_is_a_notice_with_an_unknown_culprit, fault_over_current_wins_over_a_reenumeration; src/dbus/v6/kernel.rs#reenumeration_count_is_published_on_a_port_with_a_partner"
        status: pass
    human_judgment: false
  - id: D3
    description: "Fault wording is hedged, remedy-free, never says dropped and states no number"
    requirement: LIVE-02
    verification:
      - kind: unit
        ref: "src/verdict.rs#fault_wording_is_hedged_remedy_free_and_states_no_number"
        status: pass
    human_judgment: false
  - id: D4
    description: "Without enable_fault_tracking (the one-shot CLI path) no summary carries a hint or a fault verdict; goldens unchanged"
    requirement: LIVE-02
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs#over_current_rise_raises_a_fault_warning_and_the_kernel_count (bare DeviceManager half)"
        status: pass
      - kind: integration
        ref: "cargo test --test golden (23 pass)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Features lists verdict:fault between verdict:data_rate and verdict:hub_power"
    verification:
      - kind: unit
        ref: "src/dbus/v6.rs#features_list_the_phase_3_sections_and_families; tests/dbus_v6_interface.rs#features_lists_exactly_the_populated_sections_and_families"
        status: pass
    human_judgment: false

duration: 4min
completed: 2026-12-08
status: complete
---

# Phase 8 Plan 03: Fault Verdict and Kernel Counters Summary

**`DeviceManager` now owns an optional `FaultTracker` (observe then apply on every refresh, with a `resumed` flag), the Devices6 `fault` family has its producer (`over_current` warning, `reenumerated` notice, culprit `unknown`, hedged fixed wording), the `kernel` section publishes `over_current_count` on USB entries and `reenumeration_count` on Type-C ports with a partner, and `Features` lists `verdict:fault`. Tracking stays off by default, so the CLI and goldens are unchanged.**

## Performance

- **Duration:** 4 min
- **Started:** 2026-12-08T01:19:15Z
- **Completed:** 2026-12-08T01:22:46Z
- **Tasks:** 2
- **Files modified:** 5

## Accomplishments

- `src/sysfs/manager.rs` (`DeviceManager` region only): field `fault: Option<FaultTracker>` (`None` from `with_sysfs`); `enable_fault_tracking` (keeps an existing tracker), `note_over_current` (dropped without tracking), `refresh_with_resume(resumed)` (builds summaries, then `observe(&summaries, resumed)` and `apply(&mut summaries)` when tracking is on); `refresh()` calls `refresh_with_resume(false)`.
- `src/verdict.rs`: `Family::Fault` doc rewritten; private producer `fn fault(s: &DeviceSummary)` registered as `&[charging, data_rate, fault, hub_power]`. Final strings:
  - `over_current` (warning): summary "The hub port reported an over-current condition during this session"; detail "Read from the kernel's over-current counter for this hub port since the connection was first seen"; fact `over_current_count`.
  - `reenumerated` (notice): summary "The connection was re-established during this session"; detail "The device enumerated again at the same location while the Type-C partner stayed attached"; fact `reenumeration_count`.
- `src/dbus/v6/kernel.rs`: `over_current_count` after `quirks` when the hint carries a readable count (0 included); new `typec_port_kernel` returns a section holding only `reenumeration_count` for a Type-C port with a partner and a hint; every other non-USB entry still gets no section. Module doc describes both keys.
- `src/dbus/v6.rs` and `tests/dbus_v6_interface.rs`: `"verdict:fault"` in `FEATURES` and both pinned lists.

## Task Commits

1. **Task 1: over-current rise to a Devices6 fault warning (tracer)** - `fcea0be` (feat). Tracer gate: automated verify re-run green, expanded.
2. **Task 2: re-enumeration under an attached partner as a notice on device and port** - `117e953` (feat, TDD: the three new verdict tests and the kernel port test were written first; 2 verdict tests and the kernel test failed before the implementation, `fault_over_current_wins_over_a_reenumeration` already held from Task 1)

## Files Created/Modified

- `src/sysfs/manager.rs` - fault tracking hook on `DeviceManager`
- `src/verdict.rs` - `fault` producer, `PRODUCERS` entry, 5 unit tests
- `src/dbus/v6/kernel.rs` - `over_current_count`, Type-C `reenumeration_count`, 2 unit tests
- `src/dbus/v6.rs` - `verdict:fault` in `FEATURES` and its unit test
- `tests/dbus_v6_interface.rs` - `verdict:fault` in the pinned list, `facts_of` helper, 2 end-to-end tests

## Test Counts

- `cargo test`: 480 passed, 0 failed (golden: 23 passed, no golden file changed)
- `cargo test --no-default-features`: 289 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 559 passed, 0 failed (`dbus_interface` unedited; `dbus_v6_interface`: 28 passed)
- Targeted: `verdict::` 25, `dbus::v6` 47, `summary::` 70
- Gates: `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`, `cargo +1.85 build --locked --all-features`: clean
- `git diff --quiet e71d9e2 -- tests/dbus_interface.rs tests/golden Cargo.toml Cargo.lock`: exit 0

## Decisions Made

See `key-decisions` in the frontmatter; the inferred ones are marked there (a readable unchanged counter does not block the `reenumerated` notice; a watched Type-C port publishes `reenumeration_count` 0).

## Deviations from Plan

None - plan executed exactly as written. Small additions within scope:

- The kernel unit test for Type-C ports also asserts that a port with a partner but no hint (tracking off) and a partnerless port with a hint get no section.
- `fault_reenumerated_is_a_notice_with_an_unknown_culprit` also checks that `over_current_count: Some(0)` leaves the notice in place.

**Total deviations:** 0 auto-fixed.
**Impact on plan:** none.

## Issues Encountered

None.

## Known Stubs

None. Tracking is off unless a caller enables it; 08-05 turns it on in the daemon by design.

## Threat Flags

None beyond the plan's register. T-08-06: only counts (`u`) and fixed tokens reach the wire. T-08-07: fixed hedged wording pinned by `fault_wording_is_hedged_remedy_free_and_states_no_number`; culprit always `unknown`; nothing raised with tracking off.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 08-04 (same wave) shares no file with this plan.
- 08-05 can call `DeviceManager::enable_fault_tracking` from `State::new`, feed `OverCurrentNote`s through `note_over_current`, and pass the `ResumeDetector` result to `refresh_with_resume`.
- Pending human UAT (D-16): a real over-current event and a real re-enumeration under a UCSI partner.

---
*Phase: 08-live-events*
*Completed: 2026-12-08*

## Self-Check: PASSED

- Commits: fcea0be, 117e953 are ancestors of HEAD
- Modified files exist: src/sysfs/manager.rs, src/verdict.rs, src/dbus/v6/kernel.rs, src/dbus/v6.rs, tests/dbus_v6_interface.rs
