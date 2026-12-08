---
phase: 08-live-events
verified: 2026-12-08T00:00:00Z
status: human_needed
score: 4/4 must-haves verified
covered_files:
  - .planning/phases/08-live-events/08-01-PLAN.md
  - .planning/phases/08-live-events/08-01-SUMMARY.md
  - .planning/phases/08-live-events/08-02-PLAN.md
  - .planning/phases/08-live-events/08-02-SUMMARY.md
  - .planning/phases/08-live-events/08-03-PLAN.md
  - .planning/phases/08-live-events/08-03-SUMMARY.md
  - .planning/phases/08-live-events/08-04-PLAN.md
  - .planning/phases/08-live-events/08-04-SUMMARY.md
  - .planning/phases/08-live-events/08-05-PLAN.md
  - .planning/phases/08-live-events/08-05-SUMMARY.md
  - .planning/phases/08-live-events/08-06-PLAN.md
  - .planning/phases/08-live-events/08-06-SUMMARY.md
  - src/bin/usbeehived.rs
  - src/dbus/emit.rs
  - src/dbus/group.rs
  - src/dbus/state.rs
  - src/dbus/v6/kernel.rs
  - src/fault.rs
  - src/resume.rs
  - src/sysfs/manager.rs
  - src/verdict.rs
  - src/watch.rs
  - tests/live_events.rs
covered_digest: "v4:sha256:029ccfe8dec0aa37e30f156f257d7eb2c50cbc539bdf0aac51e8496d8f22dd57"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "Dock hot-plug storm on a real USB 3 dock behind a Type-C port; watch `gdbus monitor --session --dest org.usbeehive.Devices`"
    expected: "One grouped Devices6 `added` on plug, one `removed` on unplug, a quick replug as one `reconnected` with `previous_ids`; Devices5 still sends per-device signals"
    why_human: "Needs real dock hardware and kernel uevent timing against the 1.5 s debounce; fixtures replay only two snapshots"
  - test: "Genuine hub-port over-current (faulty load or overdrawn bus-powered hub) with the daemon running"
    expected: "`fault` `over_current` verdict (warning, hedged text, no 'dropped') and `kernel.over_current_count` on the device behind the port"
    why_human: "Needs a real over-current event; also confirms the kernel's `OVER_CURRENT_PORT` uevent reaches the usb-subsystem udev monitor and the port-name mapping matches"
  - test: "Suspend and resume on a UCSI laptop with a dock attached"
    expected: "No `fault` verdict; every `DevicesChanged` of the wake refreshes has `reason` `resume` and `notable` false; CLOCK_BOOTTIME runs and CLOCK_MONOTONIC stops across the host's sleep state; Thunderbolt docks slower than RESUME_SETTLE (10 s) may need the threshold retuned"
    why_human: "Real clocks and device wake behavior; tests use synthetic clock samples. The detector samples only at refreshes (documented, no polling timer), so how often a wake passes without a refresh needs hardware"
  - test: "Check whether the target laptop populates `TypeCPartner.usb_name`"
    expected: "Re-enumeration hints (`reenumerated`) need it; confirm it is set when a dock is attached"
    why_human: "Depends on platform sysfs exposure; the dev box has no Type-C hardware"
---

# Phase 8: Live events Verification Report

**Phase Goal:** The daemon reports one grouped event per dock and pairs quick replugs as reconnections. It flags a connection that misbehaved mid-session without overstating the evidence.
**Verified:** 2026-12-08
**Status:** human_needed (all code-checkable truths verified; only real-hardware UAT remains)
**Re-verification:** No, initial verification
**Worktree:** `.claude/worktrees/agent-p8-9d54fc`, branch `phase-8`, merge-base `ac5b8a2`

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Plugging or unplugging a dock with several children emits one grouped Devices6 change event rooted at the dock; Devices5 keeps per-device signals | VERIFIED | `plan_v6_view` (`src/dbus/emit.rs:218`) groups each kind through `group::group_ids` over `group::entry_parents` (bus chain, USB 2 companion under its SuperSpeed twin, Type-C partner tree under the port). Tests `usb3_dock_on_two_buses_adds_as_one_group`, `usb3_dock_unplug_removes_as_one_group`, `hub_with_two_children_adds_as_one_group` assert exactly one `added`/`removed` event rooted at `usb:2-1` with root-first members; they also assert the Devices5 per-entry `DeviceAdded`/`DeviceRemoved` set from `plan_v5`. `two_devices_into_an_unchanged_dock_are_two_groups` pins that unchanged ancestors do not merge siblings. `tests/dbus_interface.rs` is byte-untouched vs the merge-base. |
| 2 | Remove + re-add at the same location and name inside the settle window emits one `reconnected`, not remove + add; daemon debounce about 1.5 s | VERIFIED | `SnapshotDiff.reenumerated` (`src/sysfs/manager.rs:106,299-308`, counted by `has_generation_events`) feeds `reconnected` events with `previous_ids` (`emit.rs:271-329`); `group::pair_groups` pairs a dock returning on new bus numbers. `DAEMON_DEBOUNCE = 1500 ms` (`src/bin/usbeehived.rs:53`, used at :163, asserted in a unit test); library `WatchConfig` default stays 500 ms. Tests: `replug_inside_one_refresh_is_one_reconnected_event`, `dock_replug_inside_one_refresh_is_one_reconnected_group`, `dock_returning_on_new_buses_is_one_reconnected_group` (also checks verdicts are not re-raised on paired ids), `replug_across_two_refreshes_is_removed_then_added` (window boundary). |
| 3 | Over-current count rise, `OVER_CURRENT_*` uevent or re-enumeration while the Type-C partner stays attached gives a hedged hint, never "dropped N times"; one-shot CLI shows no hint | VERIFIED (fixture level) | Sources: `<dev>/port/over_current_count` read via `reader` (`src/sysfs/usb.rs:99`); `Watcher::drain_notes` parses uevents into `OverCurrentNote`s (`src/watch.rs:157`), forwarded through a bounded non-blocking channel (`:368`), drained in the daemon before `state.refresh()` (`usbeehived.rs:181`); `FaultTracker` (`src/fault.rs`) applies baseline/rebase/partner-session rules. Producer `verdict::fault` (`src/verdict.rs:449`) emits `over_current` (warning) or `reenumerated` (notice), culprit `unknown`, summary "…re-established during this session", no number, no remedy; a unit test asserts no text contains "dropped". `kernel.over_current_count` / `kernel.reenumeration_count` published (`src/dbus/v6/kernel.rs`); `verdict:fault` in `FEATURES` (`v6.rs:142`). Tests `over_current_uevent_raises_a_warning_fault`, `reenumeration_under_an_attached_partner_raises_a_hedged_notice`, `usb_a_dock_never_raises_reenumerated`, `partner_detach_ends_a_fault_without_cleared`, `no_hint_without_fault_tracking` (CLI path: `DeviceManager` alone gives `fault == None`; `DeviceSummary.fault` is `#[serde(skip)]`, goldens untouched). |
| 4 | No fault hint around suspend and resume | VERIFIED (fixture level) | `ResumeDetector` (`src/resume.rs`) compares BOOTTIME vs MONOTONIC gaps (3 s threshold, 10 s settle); `State::refresh_at` sets `state.resumed` on every refresh from every refresher and calls `refresh_with_resume`, which rebases baselines, drops pending notes and counts nothing. `plan_v6` forces `reason` `resume` and `notable` false. Test `no_fault_hint_around_suspend_and_resume` drives a counter rise, a devnum bump and a queued uevent inside the window (no fault, all events `resume`) and proves a post-window rise counts exactly one. Detector unit tests cover window, re-arm and backwards clocks. |

**Score:** 4/4 truths verified by code and test evidence. 0 present-but-behavior-unverified (every state-transition and ordering truth is exercised by a passing test).

### Plan must-haves not covered by a roadmap criterion (spot-checked)

| Truth | Status | Evidence |
|-------|--------|----------|
| Emission order `removed`, `reconnected`, `added`, `changed`, then `VerdictChanged`; no id in two events | VERIFIED | `consumed` set and ordered loops in `emit.rs:292-339` |
| A raised-only `fault` that disappears neither advances Generation nor emits `cleared` | VERIFIED | `Family::is_raised_only`, filter at `emit.rs:364`, `has_generation_events` at `manager.rs:143`; `partner_detach_ends_a_fault_without_cleared` |
| Goldens, `tests/dbus_interface.rs`, Cargo.toml/lock unchanged | VERIFIED | `git diff ac5b8a2..HEAD` over those paths is empty |
| `scripts/dbus-smoke.sh` checks `verdict:fault` on the live daemon | VERIFIED | Ran it: `dbus-smoke: OK (... Features lists verdict:fault)` |
| CHANGELOG, README, AGENTS, `dbus/mod.rs` document the changes | VERIFIED | CHANGELOG lines 67-82 and 178-189; AGENTS lists the new modules and test |

### Required Artifacts

| Artifact | Status | Details |
|----------|--------|---------|
| `src/dbus/group.rs` (669 lines) | VERIFIED | `entry_parents`, `group_ids`, `location_key`, `pair_groups`, with cycle-bound walks and unit tests; wired from `emit.rs` |
| `src/fault.rs` (958 lines) | VERIFIED | `FaultTracker`, `FaultHint`, `OverCurrentNote`, `port_name_to_bus_port`; wired via `DeviceManager::refresh_with_resume` |
| `src/resume.rs` (157 lines) | VERIFIED | `ResumeDetector`, `sample()` over libc; wired via `State::refresh_at` |
| `src/watch.rs`, `src/dbus/state.rs`, `src/bin/usbeehived.rs` | VERIFIED | `drain_notes`, `WatchConfig.over_current`, `State::note_over_current`, `refresh_at`, 1500 ms debounce, channel drained before refresh |
| `src/sysfs/manager.rs`, `src/verdict.rs`, `src/dbus/v6/kernel.rs` | VERIFIED | `SnapshotDiff.reenumerated`, `enable_fault_tracking`, `fault` in `PRODUCERS`, both kernel keys |
| `tests/live_events.rs` (1043 lines, 15 tests) | VERIFIED | Real `State` refreshes over fixture trees, asserts planned signals |

### Data-Flow Trace (Level 4)

| Data | Source | Real data | Status |
|------|--------|-----------|--------|
| `fault` verdict | sysfs counter / uevent note / devnum change, through `FaultTracker.apply` into `DeviceSummary.fault`, then `verdict::fault` | Yes (fixture sysfs files rewritten between refreshes) | FLOWING |
| `reconnected` `previous_ids` | prior snapshot ids via `pair_groups` / same-id re-enumeration | Yes | FLOWING |
| `resumed` | `resume::sample()` libc clocks in `State::refresh` | Yes (synthetic clocks injected in tests via `refresh_at`) | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Phase integration tests | `rtk bypass cargo test --no-default-features --features dbus --test live_events` | 15 passed, 0 failed | PASS |
| Library tests incl. group, fault, resume, verdict, kernel, state, watch | `cargo test --no-default-features --features dbus,watch --lib` | 485 passed | PASS |
| Frozen Devices5 interface test | `--features dbus --test dbus_interface` | 15 passed | PASS |
| Full suites | `cargo test --all-features` | all `test result: ok`, no failure | PASS |
| fmt / clippy | `cargo fmt --check`; `cargo clippy --all-features --all-targets -- -D warnings` | clean | PASS |
| Live daemon on private bus | `bash scripts/dbus-smoke.sh` | OK, Features lists `verdict:fault` | PASS |

### Probe Execution

SKIPPED: no phase-declared probes besides `scripts/dbus-smoke.sh`, which was run above.

### Requirements Coverage

| Requirement | Source Plans | Status | Evidence |
|-------------|--------------|--------|----------|
| LIVE-01 | 08-01, 08-04, 08-05, 08-06 | SATISFIED (fixture level) | Grouping, `reconnected` with `previous_ids`, 1.5 s debounce, additive `DevicesChanged` kinds; Devices5 untouched |
| LIVE-02 | 08-02, 08-03, 08-04, 08-05, 08-06 | SATISFIED (fixture level) | `fault` family, both kernel keys, uevent and counter sources, resume suppression, CLI shows none |

No orphaned requirements (REQUIREMENTS.md maps only LIVE-01 and LIVE-02 to Phase 8; both claimed).

### Anti-Patterns Found

None. No TBD/FIXME/XXX/TODO/HACK markers in the phase's files; no stubs, no `unimplemented!`, no hardcoded-empty data on rendered paths.

### Warnings and Notes (non-blocking)

- **Merge-time conflicts.** The branch forked at `ac5b8a2`, before phases 4-7 merged. `git merge-tree` against `master` reports content conflicts in AGENTS.md, CHANGELOG.md, README.md, `src/bin/usbeehived.rs`, `src/dbus/v6.rs`, `src/lib.rs`, `src/summary/{mod,typec,usb}.rs`, `src/sysfs/manager.rs`, `src/verdict.rs`, `tests/dbus_v6_interface.rs`. These are the additive shared-file hot spots predicted in CONTEXT; resolve by hand and re-run the gate on the merged tree. In particular, phase 6 network entries are not covered by `entry_parents`/fixtures (grouping is designed to take new kinds as one added link in that function), and the `FEATURES`/`PRODUCERS` ordering must keep `verdict:fault` between `data_rate` and `hub_power`. The goldens must stay unchanged after the merge.
- **Accepted under-count.** A re-enumeration on the USB 2 half of a dock whose partner links the SuperSpeed half is not counted (tree-top rule, fail-safe). A Type-C replug faster than the 1.5 s window keeps the connection and reads as a re-enumeration. Both are recorded in 08-06-SUMMARY for user confirmation.
- **Clock sampling limitation.** Suspend detection samples only at refreshes (no polling timer), so a wake with no refresh before the next genuine event makes that event read as resume once. Documented in `src/resume.rs` and the SUMMARY; a timer or logind sample is deferred.
- **Spec 12(c) drift.** The spec example shows `notable` true on `reconnected` and Devices5 signals for a same-id replug; code and D-03 send false and no Devices5 signal. Flagged in the SUMMARY for the spec owner.

### Human Verification Required

See the frontmatter list: dock hot-plug storm, genuine over-current, suspend and resume on a UCSI laptop with a dock, and whether the platform populates the partner's `usb_name`. These need real hardware and are the only items outstanding.

### Gaps Summary

No gaps. Every roadmap success criterion and every plan must-have resolves to VERIFIED on code and passing-test evidence, and the full automated release gate is green on the phase branch. The status is `human_needed` solely because the roadmap itself assigns live-event behavior on real docks, over-current and suspend to hardware UAT.

---

_Verified: 2026-12-08_
_Verifier: Claude (gsd-verifier)_
