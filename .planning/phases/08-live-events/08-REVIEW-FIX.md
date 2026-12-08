---
phase: 08-live-events
fixed_at: 2026-12-08T02:12:21Z
review_path: .planning/phases/08-live-events/08-REVIEW.md
iteration: 1
findings_in_scope: 11
fixed: 9
skipped: 2
status: partial
---

# Phase 8: Code Review Fix Report

**Fixed at:** 2026-12-08T02:12:21Z
**Source review:** .planning/phases/08-live-events/08-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 11 (WR-01..WR-06, IN-02, IN-05; IN-01, IN-03 and IN-04 only if trivial)
- Fixed: 9 (all six warnings, IN-02, IN-03, IN-05)
- Skipped: 2 (IN-01 and IN-04, not trivial: they change spec-level rules)

Where a context decision produced false fault hints (D-10, D-19), I chose
the conservative fix. A hint is better missed than wrong.

## Fixed Issues

### WR-01: A stale over-current note rebases the baseline down

**Files modified:** `src/fault.rs`
**Commit:** 08e23a6
**Applied fix:** A note may only raise the baseline. A note at or below the
baseline is stale and changes nothing; only a sysfs reading rebases down.
**Test:** `fault::tests::a_stale_note_below_the_baseline_counts_nothing` (the reviewer's probe: prime 2, sysfs 3, late note 2 plus sysfs 3 stays at 1).

### WR-02: Over-current counts outlive the connection

**Files modified:** `src/fault.rs`, `src/sysfs/manager.rs`, `tests/usb_enumeration.rs`, `tests/live_events.rs`, `CHANGELOG.md`
**Commit:** bc4ec46
**Applied fix:** I scoped the state to the connection. This narrows D-19 to a
time allowance:
- Every present USB device has a connection state.
- An absent device's state is kept only for `VANISH_ALLOWANCE` (10 s of
  monotonic time). That covers an over-current power cycle; a short
  absence is still the same connection.
- A state is dropped on a resumed observation while the device is absent.
- A note counts only for a connection seen before this observation. A note
  at an empty port is dropped, and so is a note for a device seen there for
  the first time.

Counting observations instead of time cannot tell "replugged hours later"
from "back after a power cycle", because both are absent at exactly one
refresh. So `FaultTracker::observe` now takes `now: Duration`, and
`DeviceManager` feeds it from an `Instant` taken when tracking is enabled.
New public constant: `fault::VANISH_ALLOWANCE`.
**Tests:**
- `a_count_ends_with_its_connection_on_a_root_port`: replug an hour later,
  exactly at the allowance, past it, and present all along.
- `a_note_at_an_empty_port_is_never_adopted`: the innocent keyboard, a
  device seen for the first time, and resume.
- `a_root_port_location_survives_a_short_absence`.
- `a_note_for_a_known_connection_without_a_baseline_counts_one_event`.

### WR-03: Re-enumeration tracking misses half a USB 3 dock and partners behind internal hubs

**Files modified:** `src/fault.rs`
**Commit:** a1f0aa0
**Applied fix:** A session covers `usb_name` and everything below it. It
also covers the same for the companion twin, found through
`port_id`/`port_peer_id` in either direction. The tops are kept for the
connection. `partner_usb_name` in `sysfs/typec.rs` is unchanged, because it
is serialized and the goldens must not move.
**Tests:** `both_halves_of_a_usb3_partner_count`, `a_partner_behind_an_internal_hub_counts_its_own_tree_only`, `in_tree_needs_a_whole_chain_segment`.

### WR-04: A deliberate replug raises `reenumerated`

**Files modified:** `src/fault.rs`, `src/watch.rs`, `src/sysfs/manager.rs`, `src/dbus/state.rs`, `src/dbus/mod.rs`, `src/bin/usbeehived.rs`, `src/lib.rs`, `tests/live_events.rs`, `CHANGELOG.md`, `AGENTS.md`
**Commit:** 46bf24d
**Applied fix:** I applied both parts of the reviewer's fix:

1. **Partner notes.** Type-C partner `add`/`remove` uevents (`DEVTYPE`
   `typec_partner`, sysname `portN-partner`) become a `PartnerNote` and end
   that port's session at the next observation. They share one bounded
   channel with the over-current notes. That required renaming the new,
   unreleased API:
   - `FaultNote` enum (new)
   - `WatchConfig::fault_notes` (was `over_current`)
   - `Watcher::drain_notes` now returns `Vec<FaultNote>`
   - `DeviceManager::note_fault` (was `note_over_current`)
   - `State::note_faults` (was `note_over_current`)
   - `FaultTracker::note` now takes `impl Into<FaultNote>`
2. **Previous observation only.** A re-enumeration counts only for a device
   present at the previous observation. This drops D-10/D-19's "absent for a
   refresh keeps its record" for sessions. As a result, a genuine flap split
   across two refreshes is missed rather than a later replug being flagged.

**Tests:**
- `a_device_absent_at_the_previous_observe_primes_afresh` (inverted the
  old `a_device_absent_for_one_observe_counts_on_return`)
- `a_partner_note_starts_a_new_connection`
- `partner_notes_parse_only_typec_partners`
- `watch::tests::partner_note_from_takes_typec_partner_adds_and_removes`
- `live_events::dock_replugged_inside_one_window_raises_no_fault`

### WR-05: The port's `reenumeration_count` multiplies one dock event by its device count

**Files modified:** `src/fault.rs`, `src/dbus/v6/kernel.rs`, `CHANGELOG.md`
**Commit:** 03c68b2
**Applied fix:** `Session.events` counts observations in which any device of
the partner's trees was counted. The port hint (`kernel.reenumeration_count`
and the port's verdict fact) publishes it. USB entries keep their
per-device counts.
**Test:** `the_port_counts_events_not_devices` (three devices renumbering together count 1 on the port; a later single-device event makes 2).

### WR-06: The bus-change pairing treats an idle bus as gone

**Files modified:** `src/dbus/group.rs`, `src/dbus/emit.rs`, `tests/live_events.rs`
**Commit:** a0f17a3
**Applied fix:** `V6View` gains `live_root_buses`, the `is_root_hub` bus
numbers of the current snapshot. `pair_groups` requires both of these for
an old bus: no root hub and no entry. The existing
`dock_returning_on_new_buses_is_one_reconnected_group` fixture now removes
root hubs `usb1`/`usb2` with the dock's controller, because it had left
them present, which is exactly the idle-bus case.
**Test:** `no_pair_while_the_old_bus_root_hub_is_present` (stick moved from `2-1` to `4-1`).

### IN-02: A failed clock read can fake a resume

**Files modified:** `src/resume.rs`, `src/dbus/state.rs`
**Commit:** 0d2bbf9
**Applied fix:**
- `resume::sample` returns `Option<(Duration, Duration)>`.
- `State::refresh` skips the detector on `None`, so the next good sample
  compares with the last good one, and that refresh is not resumed.
- `timespec` is built with `std::mem::zeroed()`, so it compiles on libc
  targets that add private padding fields.

**Test:** `dbus::state::tests::a_failed_clock_sample_never_reads_as_resume`.

### IN-05: Impossible-state guard (necessity)

**Files modified:** `src/fault.rs`, `src/dbus/group.rs`
**Commit:** 249bc61
**Status:** fixed: requires human verification (removes code)
**Applied fix:** I dropped the `typec_port.is_none()` filter and the
`(None, Some(d))` matches. Both now read `usb_device` alone.
**Test:** `no_summary_is_both_usb_and_type_c` pins the invariant the removal relies on.

### IN-03: The Type-C link climbs the bus chain above the partner's own device

**Files modified:** `src/dbus/group.rs`
**Commit:** c038a64
**Applied fix:** This is the minimal version. The port link's top is the
partner's own device, or its SuperSpeed twin from link 2. It never climbs
the bus chain. A partner behind an internal hub keeps its bus parent and
gets no port link. Re-parenting it from the internal hub to the port would
be a separate decision and was not made.
**Test:** `a_partner_behind_an_internal_hub_never_claims_the_hub`.

## Skipped Issues

### IN-01: Counter increments after the first raise produce no signal

**File:** `src/verdict.rs:215-221`
**Reason:** Not trivial. The fix needs one of two spec-level changes:
- a fact change of the `fault` family becomes an `updated` transition,
  which conflicts with spec 7.1 (only a code or severity change is a
  transition), and with D-11 and `since_generation`;
- or fault counts enter the Devices6 state fingerprint and bump
  `Generation`.

Either is a design decision for the user, so I left it.
**Original issue:** When `over_current_count` or the port's `reenumeration_count` rises after the first raise, no signal or `Generation` bump follows. A client caching by `Generation` keeps showing the first count.

### IN-04: A different device at the same location within one window is reported as `changed`

**File:** `src/dbus/emit.rs:272-276`
**Reason:** Not trivial. Reporting a `vid:pid` change as `removed` plus
`added` of the same id reverses D-07 ("a re-enumerated id whose name
changed emits `changed`"). That needs a decision, or an entry in the spec's
open points.
**Original issue:** A device swapped at one port inside the window gets no notable event, while the fault tracker treats the swap as a new connection.

## Verification

All gates ran in the phase worktree `.claude/worktrees/agent-p8-9d54fc`
(branch `phase-8`), not in the main checkout:

- `cargo fmt --all --check`: clean
- `cargo clippy --all-targets -- -D warnings`: clean
- `cargo clippy --all-targets --all-features -- -D warnings`: clean
- `cargo test`: 496 passed, 0 failed
- `cargo test --no-default-features`: 298 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 602 passed, 0 failed
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`: clean
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`: clean
- `scripts/dbus-smoke.sh`: OK (Devices5 + Devices6 served, Generation 1, Features lists `verdict:fault`)

These files did not change: goldens, `tests/dbus_interface.rs`,
`Cargo.toml`, STATE/ROADMAP/REQUIREMENTS.

---

_Fixed: 2026-12-08T02:12:21Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
