---
phase: 08-live-events
plan: 02
subsystem: model
tags: [rust, sysfs, fault-hints, suspend-resume, libc, live-02]

# Dependency graph
requires:
  - phase: 03-devices6
    provides: "DeviceSummary model, Topology / parent_bus_port, reader helpers"
provides:
  - "UsbDevice.over_current_count read from <dev>/port/over_current_count (serde-skipped when None)"
  - "src/fault.rs: FaultHint, FaultTracker (observe, hint, apply, note), OverCurrentNote::from_uevent, port_name_to_bus_port, MAX_PENDING_NOTES"
  - "DeviceSummary.fault (#[serde(skip)], None from both builders)"
  - "src/resume.rs (watch feature): ResumeDetector, sample, SUSPEND_GAP, RESUME_SETTLE"
affects: [08-03, 08-04, 08-05, 08-06]

actuals:
  tokens: 12100    # chars/4 over the realized diff (48402 bytes)
  tasks: 3
  commits: 3
plan_head_before: 91d30965c0871bdf48a715f8290dec04e6eed2f7
plan_head_after: 223ab1637fa1b4e80e94da683e2f7b77aef80e9b

tech-stack:
  added: []
  patterns:
    - "Pure tracker over summary slices, state keyed by location (bus_port) rather than entry presence"
    - "Clock-injected pure state machine (observe(boot, mono)) plus one thin unsafe clock read"

key-files:
  created:
    - src/fault.rs
    - src/resume.rs
  modified:
    - src/usb.rs
    - src/sysfs/usb.rs
    - src/lib.rs
    - src/summary/mod.rs
    - src/summary/usb.rs
    - src/summary/typec.rs
    - tests/usb_enumeration.rs

key-decisions:
  - "Over-current state per location: first observe primes, a rise counts, a drop rebases and keeps the count, a different vid:pid resets, a location is forgotten when its parent hub entry leaves (root-port locations keep state)"
  - "Uevent notes move through the counter baseline (no baseline = count - 1), so note + sysfs reading of one event counts once"
  - "Inferred: notes coalesce per location to the highest count; the queue holds at most MAX_PENDING_NOTES (256) distinct locations, a queued location still coalesces past the cap"
  - "Inferred: a resumed observe sets absent locations' over-current baseline to None and drops session seen-records of absent devices, keeping every count"
  - "Inferred: a note-created location (vid_pid unknown) adopts the first device seen there without a reset"
  - "Inferred: a session whose partner usb_name changes from one non-empty value to another resets (a different tree is a new connection); empty to non-empty just follows"
  - "Inferred: no polling timer for clock samples; the first refresh after a sleep reads as resume even when a genuine event triggered it (documented as a # Limitations section; logind PrepareForSleep deferred)"
  - "Inferred: sample() also maps a negative tv_sec or out-of-range tv_nsec to Duration::ZERO"

patterns-established:
  - "Fault evidence lives in FaultTracker; summaries only carry the computed FaultHint (serde skip)"

requirements-completed: [LIVE-02]

coverage:
  - id: D1
    description: "A hub port's over_current_count reads through sysfs into UsbDevice and a 0 to 2 rise becomes a FaultHint of 2; a device without a port link has None"
    requirement: LIVE-02
    verification:
      - kind: integration
        ref: "tests/usb_enumeration.rs#over_current_counter_flows_into_a_fault_hint"
        status: pass
      - kind: unit
        ref: "src/fault.rs#tests (10 over-current tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "OVER_CURRENT_* uevent parsing (strict port name and count) and note folding: unseen location counts one, note + counter count once, dropped on first and resumed observes, queue capped"
    requirement: LIVE-02
    verification:
      - kind: unit
        ref: "src/fault.rs#port_names_map_to_the_device_location, uevent_counts_are_strict_u32_digits, a_note_*, notes_are_dropped_*, the_note_queue_is_capped_per_location"
        status: pass
    human_judgment: false
  - id: D3
    description: "Re-enumerations count only under an attached Type-C partner for the same vid:pid; detach/re-attach resets; resume counts nothing; apply fills DeviceSummary.fault"
    requirement: LIVE-02
    verification:
      - kind: unit
        ref: "src/fault.rs#a_new_device_number_under_an_attached_partner_counts_once (+6 session/apply tests)"
        status: pass
    human_judgment: false
  - id: D4
    description: "ResumeDetector reads a >3 s BOOTTIME/MONOTONIC gap as suspend and stays resumed for 10 s of monotonic time"
    requirement: LIVE-02
    verification:
      - kind: unit
        ref: "src/resume.rs#tests (6 tests)"
        status: pass
    human_judgment: false
  - id: D5
    description: "No visible output change: goldens, CLI JSON and SnapshotJson unchanged; Devices5 test unedited"
    verification:
      - kind: integration
        ref: "cargo test --test golden (23 pass); git diff --quiet e71d9e2 -- tests/golden tests/dbus_interface.rs Cargo.toml Cargo.lock"
        status: pass
    human_judgment: false
  - id: D6
    description: "CLOCK_MONOTONIC stops across real s2idle/deep sleep while CLOCK_BOOTTIME runs (assumption A3)"
    verification: []
    human_judgment: true
    rationale: "Needs a real suspend/resume on hardware; recorded as pending human UAT (D-16)"

duration: 7min
completed: 2026-12-08
status: complete
---

# Phase 8 Plan 02: Fault Tracker and Resume Detector Summary

**Hub-port `over_current_count` is now read into `UsbDevice`, a pure `FaultTracker` turns counter rises, `OVER_CURRENT_*` uevent notes and same-device re-enumerations under an attached Type-C partner into per-entry `FaultHint`s, and a `ResumeDetector` recognizes suspend from the CLOCK_BOOTTIME / CLOCK_MONOTONIC gap; nothing is enabled yet, so no output changes.**

## Performance

- **Duration:** 7 min
- **Started:** 2026-12-08T01:10:46Z
- **Completed:** 2026-12-08T01:17:48Z
- **Tasks:** 3
- **Files modified:** 9 (2 created)

## Accomplishments

- `UsbDevice.over_current_count: Option<u32>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`), read in `read_port_view` via `reader::read_int(port_dir.join("over_current_count"))` narrowed to `u32`.
- `src/fault.rs` (always compiled), rules as implemented:
  - **Over-current, per location (`bus_port`):** (a) a present device whose `vid:pid` differs from the recorded one resets the location; notes are applied next (non-rebase observes only); (b) a counter rise adds `c - b`, a drop sets the baseline and keeps `accumulated`; (c) the first and every resumed observe only rebase (present: baseline = reading, absent: `None`), counting nothing and keeping `accumulated`; (d) a location whose parent hub entry (`bus_port` before the last `.`) is absent is forgotten, root-port locations are kept.
  - **Notes:** `OverCurrentNote::from_uevent` parses `OVER_CURRENT_PORT` (basename through `port_name_to_bus_port`) and `OVER_CURRENT_COUNT` (1 to 10 ASCII digits within `u32`). `note()` coalesces to the highest count per location, at most `MAX_PENDING_NOTES` (256) locations. A note moves through the baseline like a counter reading (no baseline: `count - 1`), so a note alone counts one and a note plus the matching sysfs reading count once. The queue is cleared on every observe, unapplied on first and resumed ones.
  - **Re-enumerations:** one session per Type-C `port_name` with a partner; a port without a partner, or gone, drops its session (re-attach starts fresh). A USB entry belongs to the session whose non-empty `usb_name` equals its tree top. A seen `bus_port` with a new `(bus_num, dev_num)` and the same `vid:pid` counts one, except on first and resumed observes. Absent devices keep their record, except a resumed observe drops them.
  - **Hints:** every USB entry gets `Some(FaultHint)` (`over_current_count` is `Some(accumulated)` when the counter is readable or the location counted anything, else `None`; `reenumeration_count` from its session); a Type-C port with a partner gets `Some` with the session sum and `over_current_count: None`; a Type-C port without a partner gets `None`. `apply` writes `hint()` into `DeviceSummary.fault`.
- `DeviceSummary.fault: Option<FaultHint>` (`#[serde(skip)]`), `None` from both builders.
- `src/resume.rs` (`watch` feature): `SUSPEND_GAP` 3 s, `RESUME_SETTLE` 10 s, `ResumeDetector::observe` with saturating arithmetic throughout, `sample()` as the one `#[allow(unsafe_code)]` fn. Module and type docs carry the `# Limitations` paragraph (refresh-only sampling, logind `PrepareForSleep` deferred).
- `src/lib.rs`: `pub mod fault;`, `#[cfg(feature = "watch")] pub mod resume;`, `pub use fault::{FaultHint, FaultTracker, OverCurrentNote};`.

## Task Commits

1. **Task 1: hub-port over-current counter to a fault hint (tracer)** - `19c02c0` (feat). Tracer gate: automated verify re-run green, expanded.
2. **Task 2: re-enumerations under a Type-C partner and uevent notes** - `6f60ee2` (feat, TDD: tests written first, failed to compile on the missing `note` / `apply` / `OverCurrentNote` / `port_name_to_bus_port` / `MAX_PENDING_NOTES`)
3. **Task 3: suspend and resume from the clock gap** - `223ab16` (feat, TDD: with `observe` stubbed to `false`, 2 of 6 tests failed)

## Files Created/Modified

- `src/fault.rs` - fault hint model and tracker, 23 unit tests
- `src/resume.rs` - resume detector and clock sampler, 6 unit tests
- `src/usb.rs` - `over_current_count` field
- `src/sysfs/usb.rs` - `PortView.over_current_count`, read and copied into `UsbDevice`
- `src/summary/mod.rs` - `DeviceSummary.fault`
- `src/summary/usb.rs`, `src/summary/typec.rs` - `fault: None` in the literals
- `src/lib.rs` - module and re-export lines only
- `tests/usb_enumeration.rs` - `over_current_counter_flows_into_a_fault_hint` and an `oc_leaf` helper

## Test Counts

- `cargo test`: 475 passed, 0 failed (golden: 23 passed, no golden file changed)
- `cargo test --no-default-features`: 284 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 550 passed, 0 failed (`dbus_interface`: 15 passed, unedited)
- Targeted: `fault::` 23 (default and `--no-default-features`), `resume::` 6, `usb_enumeration` 19, `summary::` 70
- Gates: `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`, `cargo +1.85 build --locked --all-features`: clean
- `git diff --quiet e71d9e2 -- tests/golden tests/dbus_interface.rs Cargo.toml Cargo.lock`: exit 0

## Decisions Made

See `key-decisions` in the frontmatter; the inferred (reversible) ones are marked there: resume handling of absent records, note coalescing by highest count, the queue cap and its coalesce-past-cap rule, note-created locations adopting the first device, session reset on a changed `usb_name`, no polling timer and the limitation that follows, and the extra `timespec` range check in `sample()`.

## Deviations from Plan

None - plan executed exactly as written. Small additions within the plan's scope:

- `FaultTracker::observe` ignores `usb_device` on Type-C summaries when collecting present USB devices (today's builders never set it there; defensive).
- `port_name_to_bus_port` tests cover extra malformed shapes (`usb1-port0`, an 11-digit port, `1-1.-port2`, `1.1-port2`, `-1-port2`, a trailing `/`).

**Total deviations:** 0 auto-fixed.
**Impact on plan:** none.

## Issues Encountered

- One of my own new tests (`the_note_queue_is_capped_per_location`) first expected the wrong value: a note of 2 at an unprimed location correctly counts one event, not two. The test now primes the location so the coalesced count is observable.

## Known Stubs

None. The tracker is not yet wired: `DeviceManager` gains the hook in 08-03 and the daemon enables it in 08-05, by design.

## Threat Flags

None beyond the plan's register. T-08-03 (strict parse), T-08-04 (coalesce + cap) and T-08-05 (one unsafe fn, zero-initialized locals, return value checked) are implemented. Note: root-port locations are never forgotten (their root hub has no summary entry), so a note naming a root port that does not exist keeps a small state entry; notes arrive only from the udev netlink monitor (kernel / udevd), so this is accepted rather than capped.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 08-03 can add `DeviceManager::enable_fault_tracking` (call `observe` then `apply` after each refresh), the `fault` verdict producer reading `DeviceSummary.fault`, and the two kernel keys.
- 08-05 can feed `OverCurrentNote::from_uevent` results into `FaultTracker::note` and `resume::sample()` into a `ResumeDetector` in `State::refresh`.
- Pending human UAT (D-16): real over-current, suspend/resume on a UCSI laptop (assumption A3), `partner.usb_name` population (A5).

---
*Phase: 08-live-events*
*Completed: 2026-12-08*

## Self-Check: PASSED

- Files: src/fault.rs, src/resume.rs exist
- Commits: 19c02c0, 6f60ee2, 223ab16 are ancestors of HEAD
