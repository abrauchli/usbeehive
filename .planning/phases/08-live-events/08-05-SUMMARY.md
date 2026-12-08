---
phase: 08-live-events
plan: 05
subsystem: daemon
tags: [udev, uevent, over-current, suspend, resume, clock_boottime, debounce, dbus, fault]

requires:
  - phase: 08-02
    provides: "FaultTracker, OverCurrentNote::from_uevent, MAX_PENDING_NOTES, ResumeDetector, resume::sample"
  - phase: 08-03
    provides: "DeviceManager::enable_fault_tracking / note_over_current / refresh_with_resume, fault verdict, kernel.over_current_count"
  - phase: 08-04
    provides: "State.resumed honored by plan_v6 (reason resume, notable false), reconnected events"
provides:
  - "Watcher::drain_notes and WatchConfig.over_current (bounded, try_send) in src/watch.rs"
  - "State::new enables fault tracking; State::note_over_current; State::refresh_at; State::refresh samples CLOCK_BOOTTIME / CLOCK_MONOTONIC"
  - "usbeehived: DAEMON_DEBOUNCE 1500 ms, sync_channel(MAX_PENDING_NOTES) drained into State before every refresh"
  - "tests/live_events.rs: six end-to-end fault and resume scenarios over real State refreshes"
affects: [08-06]

actuals:
  tokens: 7400     # chars/4 over the realized diff (29590 bytes)
  tasks: 2
  commits: 2
plan_head_before: eada55467dbddaa12c1730354840b6b5537b03b0
plan_head_after: 7e142f1214f27cb2ca1f125d648812b31358147e

tech-stack:
  added: []
  patterns:
    - "A bounded std::sync::mpsc::sync_channel from the udev loop to the refresh closure on the same thread, fed with try_send so the loop never blocks"
    - "State::refresh_at as a clock-injected test seam; tests that do not test resume refresh on steady synthetic clocks"

key-files:
  created: []
  modified:
    - src/watch.rs
    - src/dbus/state.rs
    - src/bin/usbeehived.rs
    - tests/live_events.rs

key-decisions:
  - "No timer wake to sample the clocks (inferred, per plan): the daemon's run_loop_with callback keeps returning Ok(None); the first-refresh-after-sleep limitation stays documented in src/resume.rs for 08-06 UAT"
  - "The existing 08-04 resume test now drives a real BOOTTIME/MONOTONIC gap through refresh_at instead of setting State::resumed, because refresh now overwrites the flag (inferred)"
  - "Fault scenario tests compare the raised ids order-independently: plan_v6 emits typec:port0 before usb:2-1.1 (inferred)"

patterns-established:
  - "Steady test clock: both clocks advance 1.5 s per refresh and assert !state.resumed, so a host suspend mid-run cannot flip a non-resume test"

requirements-completed: [LIVE-01, LIVE-02]

coverage:
  - id: D1
    description: "Daemon settles hot-plug bursts for 1.5 s (max latency still 5 s); library WatchConfig default stays 500 ms"
    requirement: LIVE-01
    verification:
      - kind: unit
        ref: "src/bin/usbeehived.rs#daemon_debounce_is_about_one_and_a_half_seconds"
        status: pass
      - kind: unit
        ref: "src/watch.rs#watch_config_defaults"
        status: pass
    human_judgment: false
  - id: D2
    description: "OVER_CURRENT_PORT / OVER_CURRENT_COUNT uevents become OverCurrentNotes forwarded without blocking through a bounded channel"
    requirement: LIVE-02
    verification:
      - kind: unit
        ref: "src/watch.rs#note_from_parses_a_valid_pair, note_from_needs_both_values, note_from_rejects_non_utf8_and_malformed_values"
        status: pass
      - kind: unit
        ref: "src/watch.rs#forward_notes_stops_at_a_full_channel, forward_notes_survives_a_dropped_receiver, forward_notes_without_a_sink_is_a_no_op"
        status: pass
    human_judgment: false
  - id: D3
    description: "An over-current note plus counter rise fed through State raises exactly one fault over_current warning counting one event; an unseen location counts one"
    requirement: LIVE-02
    verification:
      - kind: integration
        ref: "tests/live_events.rs#over_current_uevent_raises_a_warning_fault"
        status: pass
    human_judgment: false
  - id: D4
    description: "Every State refresh samples the suspend clocks; inside the resume window no fault is raised, notes are dropped, events carry reason resume and notable false; after the window a new rise counts one"
    requirement: LIVE-02
    verification:
      - kind: integration
        ref: "tests/live_events.rs#no_fault_hint_around_suspend_and_resume"
        status: pass
      - kind: integration
        ref: "tests/live_events.rs#resumed_refresh_reports_reason_resume_and_nothing_notable"
        status: pass
      - kind: unit
        ref: "src/dbus/state.rs#refresh_at_follows_the_resume_window"
        status: pass
    human_judgment: false
  - id: D5
    description: "Re-enumeration under the attached partner raises a hedged reenumerated notice on the device and the Type-C port; a partner detach ends it without cleared; a dock without a partner never raises it; the CLI path never shows a hint"
    requirement: LIVE-02
    verification:
      - kind: integration
        ref: "tests/live_events.rs#reenumeration_under_an_attached_partner_raises_a_hedged_notice"
        status: pass
      - kind: integration
        ref: "tests/live_events.rs#partner_detach_ends_a_fault_without_cleared"
        status: pass
      - kind: integration
        ref: "tests/live_events.rs#usb_a_dock_never_raises_reenumerated"
        status: pass
      - kind: integration
        ref: "tests/live_events.rs#no_hint_without_fault_tracking"
        status: pass
    human_judgment: false
  - id: D6
    description: "Real hardware: an over-current event, a real suspend and resume on a UCSI laptop, and a dock burst settling into one refresh at 1.5 s"
    verification: []
    human_judgment: true
    rationale: "Needs physical hardware and a real sleep cycle (D-16); fixtures cannot raise a kernel uevent or suspend the host"

duration: 5min
completed: 2026-12-08
status: complete
---

# Phase 8 Plan 05: Live-event daemon wiring Summary

**The daemon now settles hot-plug bursts for 1.5 s, carries `OVER_CURRENT_*` uevents from the udev loop into the fault tracker through a bounded non-blocking channel, tracks faults in every `State`, and samples CLOCK_BOOTTIME / CLOCK_MONOTONIC on every refresh so a suspend raises no fault and its events read `reason` `resume`.**

## Performance

- **Duration:** about 5 min
- **Started:** 2026-12-08T01:34:02Z
- **Completed:** 2026-12-08T01:38:43Z
- **Tasks:** 2 of 2
- **Files modified:** 4

## Accomplishments

- `Watcher::drain_notes` counts every event and returns a note for each one that carries both `OVER_CURRENT_PORT` and `OVER_CURRENT_COUNT` (via a pure `note_from` helper over `OverCurrentNote::from_uevent`); `drain` delegates to it.
- `WatchConfig.over_current: Option<SyncSender<OverCurrentNote>>` (`None` by default); `run_loop_with` forwards drained notes with `try_send` before `timing.on_event`, stopping at the first full or closed send (T-08-10).
- `State::new` turns on fault tracking (D-08); `State::note_over_current` queues notes for the next refresh.
- `State::refresh_at(clocks)` sets `resumed` from a `ResumeDetector` and refreshes through `DeviceManager::refresh_with_resume`; `State::refresh` calls it with `resume::sample()`, so every refresher (hot-plug, timer, both `Refresh` methods) feeds the detector (D-13).
- `usbeehived`: `DAEMON_DEBOUNCE` 1500 ms, `DAEMON_MAX_LATENCY` 5 s unchanged; `sync_channel(fault::MAX_PENDING_NOTES)` whose receiver the hot-plug closure drains into `State::note_over_current` right before `state.refresh()`.

### End-to-end scenarios (`tests/live_events.rs`)

| Test | Proves |
|---|---|
| `over_current_uevent_raises_a_warning_fault` | Pre-existing count 2 never raises; note `3` + counter `3` raise one `over_current` warning on `usb:2-1.1` with `over_current_count` 1 (D-18); a note for counter-less `1-1-port2` raises one on `usb:1-1.2` with count 1 |
| `no_fault_hint_around_suspend_and_resume` | Clocks (100,100), (101.5,101.5) awake; (163.5,103.5), (168.5,108.5) resumed: counter rises to 4 and 5, a devnum bump under the partner and a queued note raise no `fault`, every `DevicesChanged` is `resume` / not notable; (175.5,115.5) clears and a rise to 6 counts exactly one |
| `no_hint_without_fault_tracking` | A bare `DeviceManager` (the CLI path) shows `fault == None` and no `Family::Fault` verdict after a note, a counter rise and a re-enumeration |
| `reenumeration_under_an_attached_partner_raises_a_hedged_notice` | A devnum bump of `2-1.1` raises `reenumerated` `notice` on `usb:2-1.1` and `typec:port0`, summary "re-established during this session", `reenumeration_count` 1 |
| `partner_detach_ends_a_fault_without_cleared` | Removing only the partner directory emits no `fault` `VerdictChanged` at all, and neither entry carries a `fault` verdict afterwards |
| `usb_a_dock_never_raises_reenumerated` | The same bump without a partner gives one `reconnected` event and no `fault` |

Non-resume scenarios refresh on steady synthetic clocks (`Steady`, +1.5 s on both clocks per refresh), so a host suspend during the run cannot flip them.

## Task Commits

1. **Task 1 (tracer): over-current uevent from the watcher through State into a fault warning** - `c67cef0` (feat)
2. **Task 2: suspend and resume detection on every State refresh, remaining fault scenarios** - `7e142f1` (feat)

Tracer gate: automated-only `<verify>`, end-of-phase mode, re-run green before Task 2.

## Files Created/Modified

- `src/watch.rs` - `drain_notes`, `note_from`, `forward_notes`, `WatchConfig.over_current`, seven new unit tests
- `src/dbus/state.rs` - fault tracking in `State::new`, `note_over_current`, `refresh_at`, private `resume` detector, unit test `refresh_at_follows_the_resume_window`
- `src/bin/usbeehived.rs` - 1500 ms debounce, note channel, test `daemon_debounce_is_about_one_and_a_half_seconds`
- `tests/live_events.rs` - fault helpers (`FaultChange`, `Steady`, `primed_dock`, `has_fault_verdict`), six fault/resume scenarios, the 08-04 resume test reworked onto real clock gaps

## Test Counts

- `cargo test`: 486 passed, 0 failed
- `cargo test --no-default-features`: 289 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 587 passed, 0 failed (`live_events` 15, `dbus_interface` 15, `dbus_v6_interface` 28)
- `cargo test --test golden`: 23 passed, goldens unchanged; `git diff --quiet e71d9e2 -- tests/dbus_interface.rs tests/golden Cargo.toml Cargo.lock` exits 0
- `scripts/dbus-smoke.sh`: OK (Devices5 + Devices6 served, Generation 1)
- Also green: `cargo fmt --all --check`, both clippy gates, both rustdoc gates, `cargo +1.85 build --locked --all-features`
- Mutation check: with `refresh_with_resume(false)` hard-coded, `no_fault_hint_around_suspend_and_resume` fails, so the resume test is not vacuous

## Decisions Made

- [inferred] No timer wake samples the clocks; the daemon callback still returns `Ok(None)`. The limitation (the first refresh after a sleep reads as resume even when a genuine event triggered it) is documented in `src/resume.rs` and is 08-06 pending UAT.
- [inferred] The 08-04 test `resumed_refresh_reports_reason_resume_and_nothing_notable` now proves resume end to end through `refresh_at` with a 60 s BOOTTIME gap instead of setting `State::resumed` by hand (see deviation 1).
- [inferred] The `reenumerated` scenario compares raised ids sorted: `plan_v6` emits `typec:port0` before `usb:2-1.1`, and the order is not part of the contract.

### Thresholds

The tests gave no reason to question `SUSPEND_GAP` (3 s) or `RESUME_SETTLE` (10 s). The new 1.5 s debounce is well below the 3 s gap (the gap compares clocks, not refresh spacing, so they do not interact), and a post-resume burst capped at the 5 s max latency still lands inside the 10 s settle window. Real values remain a hardware UAT question (D-16).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] 08-04 resume test would break once `refresh` samples the clocks**
- **Found during:** Task 2
- **Issue:** `resumed_refresh_reports_reason_resume_and_nothing_notable` set `state.resumed = true` and then called `state.refresh()` for its second half; with `refresh` now overwriting `resumed` from real clocks, that half would read `hotplug`.
- **Fix:** The test builds its dock on steady clocks (`primed_dock`) and drives `refresh_at(165, 105)` / `refresh_at(170, 110)`, asserting `state.resumed` from the detector. Same assertions on the events.
- **Files modified:** tests/live_events.rs
- **Verification:** live_events 15/15 green
- **Committed in:** 7e142f1

---

**Total deviations:** 1 auto-fixed (1 bug)
**Impact on plan:** Needed for correctness, and the test is now stronger. No scope creep.

## Issues Encountered

- The first run of `reenumeration_under_an_attached_partner_raises_a_hedged_notice` asserted the id order; fixed by sorting (see Decisions).

## Known Stubs

None.

## Threat Flags

None beyond the plan's register. T-08-10: `sync_channel(MAX_PENDING_NOTES)` plus `try_send` that stops at the first refusal, tested with a full channel and a dropped receiver. T-08-11: only `State::refresh` feeds real clocks; `refresh_at` is the documented test seam, and `ResumeDetector` saturates.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 08-06: CHANGELOG must record the `WatchConfig` struct-literal break (`over_current` field) and the 1.5 s daemon debounce; the smoke step and docs can name `State::refresh_at` / `note_over_current`.
- Pending human UAT (D-16): a real over-current event, a real suspend and resume on a UCSI laptop, a dock burst settling at 1.5 s, and the first-refresh-after-sleep limitation.

---
*Phase: 08-live-events*
*Completed: 2026-12-08*

## Self-Check: PASSED
