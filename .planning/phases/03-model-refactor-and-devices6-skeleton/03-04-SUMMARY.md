---
phase: 03-model-refactor-and-devices6-skeleton
plan: 04
subsystem: watch
tags: [rust, udev, debounce, daemon, timer]

requires:
  - phase: 03-02
    provides: "daemon watch callback restructured (lock, refresh, emit::plan_v5, drop, emit::send)"
provides:
  - "watch::Debounce: pure, clock-injected trailing debounce capped at max_latency, plus a callback-requested timer"
  - "watch::WatchConfig { subsystems, debounce, max_latency } with Default (usb + typec, 500 ms, 5 s)"
  - "watch::run_loop_with(config, FnMut(RefreshReason) -> io::Result<Option<Instant>>)"
  - "watch::RefreshReason::Timer; RefreshReason is #[non_exhaustive]"
  - "run_loop(debounce, cb) kept with its old signature as a wrapper"
  - "usbeehived: DAEMON_SUBSYSTEMS, DAEMON_DEBOUNCE (500 ms), DAEMON_MAX_LATENCY (5 s)"
affects: [04, 06, 07, 08, 03-08, 03-10]

actuals:
  tokens: 4529
  tasks: 2
  commits: 2
plan_head_before: 90f7acc51ae3a23cfed209e5895444e9a223ccb7
plan_head_after: 7d782e54a29d984ac359502d63051c33d9114566

tech-stack:
  added: []
  patterns:
    - "Time logic as a pure struct taking `now: Instant`; the I/O loop only feeds it and polls until next_deadline()"
    - "Callback returns its next wake (Option<Instant>); each return replaces the previous request"

key-files:
  created: []
  modified:
    - src/watch.rs
    - src/bin/usbeehived.rs
    - examples/print_changes.rs

key-decisions:
  - "03-04: WatchConfig::default() is usb + typec, 500 ms debounce, 5 s max latency; a timer that is due when an event-driven refresh fires is absorbed by that Hotplug refresh (inferred, reversible)"
  - "03-04: the callback's returned wake replaces any earlier request, so returning None after a Hotplug cancels a pending timer; run_loop's wrapper always returns None"
  - "03-04: a due timer with an event pending but not yet due fires Timer; the pending burst still refreshes at its own deadline (plan's literal due() order)"
  - "03-04: poll timeout rounds the remaining time up to the next millisecond (the old loop truncated and spun through the final sub-millisecond)"

patterns-established:
  - "Feature phases add a subsystem by appending to DAEMON_SUBSYSTEMS in src/bin/usbeehived.rs; Phase 8 retunes DAEMON_DEBOUNCE"

requirements-completed: [MODEL-05]

coverage:
  - id: D1
    description: "Continuous events every debounce/2 still refresh no later than max_latency after the first pending event"
    requirement: MODEL-05
    verification:
      - kind: unit
        ref: "watch::tests::debounce_continuous_events_refresh_at_the_max_latency_cap; fails (with debounce_next_event_after_a_refresh_starts_a_fresh_window) when on_event is mutated back to the reset-on-every-event rule"
        status: pass
    human_judgment: false
  - id: D2
    description: "A callback-requested timer refreshes with reason Timer and no udev event; set_timer(None) cancels it"
    requirement: MODEL-05
    verification:
      - kind: unit
        ref: "watch::tests::debounce_timer_fires_without_an_event, debounce_set_timer_none_cancels_the_wake"
        status: pass
    human_judgment: false
  - id: D3
    description: "An event and a due timer in the same window produce one Hotplug refresh"
    requirement: MODEL-05
    verification:
      - kind: unit
        ref: "watch::tests::debounce_event_and_due_timer_coalesce_into_one_hotplug"
        status: pass
    human_judgment: false
  - id: D4
    description: "Daemon runs on run_loop_with with DAEMON_SUBSYSTEMS, 500 ms debounce and 5 s cap; run_loop keeps its signature; example compiles"
    requirement: MODEL-05
    verification:
      - kind: build
        ref: "cargo build --examples; cargo build --no-default-features --features dbus --bin usbeehived; full suites 375 / 210 / 357"
        status: pass
    human_judgment: false

duration: 2min
completed: 2026-12-07
status: complete
---

# Phase 3 Plan 04: Watch loop max-latency cap and timer wakes Summary

**`watch::run_loop_with` drives refreshes from a pure, clock-injected `Debounce` that caps the trailing debounce at `max_latency` after the first pending event and fires callback-requested `Timer` wakes; the daemon runs on it with `DAEMON_SUBSYSTEMS`, 500 ms debounce and a 5 s cap.**

## Performance

- **Duration:** about 2 min of measured execution (plan start recorded after reading the context)
- **Completed:** 2026-12-07
- **Tasks:** 2
- **Files modified:** 3

## API as shipped (for Phases 4, 6, 7, 8 and 03-08)

```rust
// src/watch.rs
#[non_exhaustive]
pub enum RefreshReason { Initial, Hotplug, Timer }

pub struct Debounce { /* private */ }
impl Debounce {
    pub fn new(debounce: Duration, max_latency: Duration) -> Self;
    pub fn on_event(&mut self, now: Instant);
    pub fn set_timer(&mut self, at: Option<Instant>);
    pub fn next_deadline(&self) -> Option<Instant>;
    pub fn due(&mut self, now: Instant) -> Option<RefreshReason>;
}

pub struct WatchConfig { pub subsystems: Vec<String>, pub debounce: Duration, pub max_latency: Duration }
impl Default for WatchConfig; // usb + typec, 500 ms, 5 s

pub fn run_loop_with<F>(config: WatchConfig, on_refresh: F) -> io::Result<()>
where F: FnMut(RefreshReason) -> io::Result<Option<Instant>>;

pub fn run_loop<F>(debounce: Duration, on_refresh: F) -> io::Result<()>   // unchanged signature
where F: FnMut(RefreshReason) -> io::Result<()>;
```

**CHANGELOG note for 03-10:** `RefreshReason` is now `#[non_exhaustive]` and gained `Timer`. Exhaustive `match`es outside the crate need a `_` arm (a breaking change for downstream code that matched both variants without a wildcard). `WatchConfig`, `Debounce` and `run_loop_with` are new public API.

## Accomplishments

- `Debounce::on_event` sets the deadline to `min(now + debounce, first_pending + max_latency)`; `due` returns `Hotplug` (clearing the pending burst and the timer) or `Timer`, never reading the clock itself.
- `run_loop_with` keeps `run_loop`'s signal handling, shutdown self-pipe and `poll(2)` structure; the timeout comes from `Debounce::next_deadline`, and the `Initial` call's returned wake is honored.
- `usbeehived`: `const DAEMON_SUBSYSTEMS: &[&str] = &["usb", "typec"]` (Phase 6 `net`, Phase 7 `drm` append here), `DAEMON_DEBOUNCE` 500 ms, `DAEMON_MAX_LATENCY` 5 s. The 03-02 callback body is unchanged; `Timer` refreshes like `Hotplug`; every call returns `Ok(None)`.
- `examples/print_changes.rs` handles `Timer` and the non-exhaustive `_` arm.
- Module docs describe `run_loop_with`, the cap and the timer contract, with a `no_run` example; the `run_loop` doc example still compiles.
- Eight new unit tests in `watch.rs` (10 total).

## Task Commits

1. **Task 1: Debounce, WatchConfig and run_loop_with, driven end to end by the daemon** - `d36be94` (feat)
2. **Task 2: Debounce test matrix for starvation and timer coalescing, docs, full suites** - `7d782e5` (test)

## Files Created/Modified

- `src/watch.rs` - `Debounce`, `WatchConfig`, `run_loop_with`, `poll_timeout_ms`, `RefreshReason::Timer` + `#[non_exhaustive]`, `run_loop` wrapper, module docs, 8 tests
- `src/bin/usbeehived.rs` - `DAEMON_SUBSYSTEMS` / `DAEMON_DEBOUNCE` / `DAEMON_MAX_LATENCY`, watch thread on `run_loop_with`
- `examples/print_changes.rs` - `Timer` and `_` arms

## Decisions Made

See frontmatter `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Poll timeout rounded up instead of truncated**
- **Found during:** Task 1
- **Issue:** The old loop computed the poll timeout with `as_millis()`, which truncates; with under 1 ms left it polled with timeout 0 and spun until the deadline passed. The same code moved into `run_loop_with` would have kept the spin.
- **Fix:** `poll_timeout_ms` rounds up with `div_ceil(1_000_000)` on nanoseconds; unit test `poll_timeout_rounds_up_and_waits_forever_without_deadline`.
- **Files modified:** src/watch.rs
- **Commit:** d36be94

**2. [Additive] Daemon debounce and cap as named consts**
- **Found during:** Task 1
- **Issue:** The plan inlined `Duration::from_millis(500)` / `from_secs(5)` in the `WatchConfig` literal; named consts next to `DAEMON_SUBSYSTEMS` make the Phase 8 retune a one-line edit. Acceptance greps (`from_millis(500)`, `max_latency`, `DAEMON_SUBSYSTEMS` x2) still hold.
- **Files modified:** src/bin/usbeehived.rs
- **Commit:** d36be94

**Total deviations:** 2. **Impact:** none on output; goldens unchanged.

## Issues Encountered

None.

## TDD Gate Compliance

- Task 1 (tracer): behavior tests and implementation landed in the single commit the plan prescribes; the automated verify re-ran end to end before expansion and passed (5 `watch::` tests, examples and daemon build).
- Task 2: the starvation and fresh-window tests were run RED against the old rule (temporarily mutating `on_event` to `deadline = now + debounce`: 2 failed, 8 passed), then GREEN after restoring (10 passed).

## Verification

- Task 1: `cargo test --lib watch::` 5 passed; `cargo build --examples`; `cargo build --no-default-features --features dbus --bin usbeehived`.
- Task 2 full suites: `cargo test` 375 passed, `cargo test --no-default-features` 210 passed, `cargo test --no-default-features --features dbus` 357 passed, 0 failed (+10 over 03-03 where `watch` is on: 8 unit tests, 2 doc tests).
- `cargo fmt --all --check`, `cargo clippy --all-targets --all-features -- -D warnings` and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` clean.
- Acceptance: `#[test]` count 10 in `watch.rs`; `max_latency` count 17; `git rev-list --count --grep='(03-04)' HEAD -- tests/golden` 0; `tests/dbus_interface.rs` unchanged since 4b4c409.

## Threat Surface

T-03-06 mitigated as planned (cap in `Debounce::on_event`, pinned by the starvation test). T-03-07 accepted: the daemon returns `None` for every call. No new surface.

## Next Phase Readiness

Ready for 03-05. 03-08 maps `RefreshReason::Timer` to the Devices6 `state_change` reason. Phase 4 can request battery polling wakes by returning `Some(instant)` from the daemon callback.

## Self-Check: PASSED

- FOUND: src/watch.rs, src/bin/usbeehived.rs, examples/print_changes.rs
- FOUND: d36be94, 7d782e5 (ancestors of HEAD)
