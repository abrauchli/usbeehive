---
phase: 03-model-refactor-and-devices6-skeleton
fixed_at: 2026-12-07T00:00:00Z
review_path: .planning/phases/03-model-refactor-and-devices6-skeleton/03-REVIEW.md
iteration: 1
findings_in_scope: 10
fixed: 10
skipped: 0
status: all_fixed
---

# Phase 3: Code Review Fix Report

**Fixed at:** 2026-12-07
**Source review:** .planning/phases/03-model-refactor-and-devices6-skeleton/03-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 10 (CR-01, WR-01..WR-05, IN-01, IN-05, IN-06, IN-07)
- Fixed: 10
- Skipped: 0
- Accepted as-is: IN-02, IN-03, IN-04

Each fix has its own commit and a test that fails on the pre-fix code and
passes after it. I checked each "fails before" by temporarily reverting the
fix. The exception is IN-01, which only removes code. Golden files were
regenerated only with `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden`,
the diff was reviewed, and the test was re-run without the variable. Each
golden diff is in the same commit as its cause.

## Fixed Issues

### CR-01: FIX-11 blames a SuperSpeed hub's USB 2 half as a "USB 2.0 hub" even when its SuperSpeed twin is enumerated

**Status:** fixed: requires human verification (attribution logic)
**Files modified:** `src/bos.rs`, `tests/golden.rs`, `tests/golden/ss_hub_twin_up_without_usb2_half_ss_cap.{tree.txt,list.txt,json,model.json}`
**Commit:** e51f485
**Applied fix:** `attribute` now checks for the SuperSpeed twin before it
looks for SuperSpeed evidence. The twin is a hub with the same non-zero
Container ID on another bus, or an upstream peer that is `configured` or
`suspended`. If the twin is present, the walk skips the hub whatever the hub's
own BOS says. The docs now state that the peer link may keep a hub from being
named but never names one (D-06).
**Tests:** unit test `container_id_twin_counts_without_a_superspeed_capability`
and the new golden scenario `ss_hub_twin_up_without_usb2_half_ss_cap`. That
scenario is a USB 2 half with a BOS that has only a USB 2.0 Extension and a
Container ID, plus a twin `3-1`. The Degraded adapter gets culprit `unknown`
and keeps its port-or-cable detail.

### WR-01: Signals from concurrent refreshes can reach the bus out of order

**Files modified:** `src/dbus/emit.rs`, `src/dbus/v5.rs`, `src/dbus/v6.rs`, `src/bin/usbeehived.rs`, `Cargo.toml`, `Cargo.lock`
**Commit:** 992f7f3
**Applied fix:** added `emit::refresh_and_send`. It takes a process-wide
async emission mutex (`async_lock::Mutex`), then the state lock for refresh
and planning. It drops the state lock and sends, still holding the emission
mutex. The hot-plug thread (`block_on`) and both `Refresh` methods use it, so
sends follow planning order. The `std` state lock is never held across an
`.await`. `async-lock` is a new optional dependency of the `dbus` feature. It
was already in the lock file through zbus, so it adds no new crate. The daemon
now resolves its signal emitter once, when the hot-plug thread starts.
**Tests:** `sends_follow_planning_order_across_refreshers` (an injected slow
first send, and a second refresher that plans after it). Without the mutex
it fails with `["sent 2", "sent 1"]`. I also ran `scripts/dbus-smoke.sh` and
made six concurrent Devices5 and Devices6 `Refresh` calls against a live
daemon on a private bus. All returned and none deadlocked.

### WR-02: `since_generation` (and `updated`) move on a culprit-only change, against spec 7.1 and 8.1

**Status:** fixed: requires human verification (transition rule)
**Files modified:** `src/sysfs/manager.rs`, `src/verdict.rs`
**Commit:** a24565d
**Applied fix:** this follows spec 7.1 and 8.1. The new
`VerdictKey::is_transition_from` counts only a change of code or severity. The
snapshot diff uses it, so a culprit-only change fires no `updated` and leaves
`since_generation` alone. `VerdictKey` still carries the culprit. The
published envelope is derived on demand, so its culprit and facts stay
current. The `VerdictRef::key` and `VerdictKey` docs were updated. The
planning note D-10 in `03-CONTEXT.md` still says the fingerprint includes the
culprit. That file is a planning artifact and was left unchanged.
**Tests:** `culprit_only_change_fires_nothing`, which covers hub to unknown
with the same code and severity. It also checks that the envelope has the
current culprit and no `limiting_hub_id`.

### WR-03: Hub attribution prose states the wrong rate and USB version for a full-speed hub

**Files modified:** `src/bos.rs`, `src/verdict.rs`, `src/sysfs/manager.rs`, `src/dbus/v6/verdicts.rs`, `src/dbus/emit.rs`, `CHANGELOG.md`, `tests/golden/{usb_behind_hub,ss_degraded_behind_usb2_hub}.{json,model.json}`
**Commit:** 4c64e57
**Applied fix:** `attribute` now stores the hub's negotiated rate in
`DataRateAssessment.limiting_hub_mbps`. It appears in `--json` and
SnapshotJson and is left out when `None`. Both detail texts take the version
word from that rate: `USB 1.1` at 12 Mbps or less, otherwise `USB 2.0`. They
show the rate with `rate_str`. When the hub's rate is unknown, the Devices6
detail does not state one.
**Decision I made:** the rate is not published as a Devices6 verdict fact,
because spec 7.2 lists no such fact for `data_rate`. Adding one would change
the wire contract, so that is left to a spec update.
**Golden diff:** the two hub scenarios gain `"limiting_hub_mbps": 480` in
`json` and `model.json`. The text views are unchanged.
**Tests:** `degraded_detail_names_a_full_speed_hub_as_usb_1_1` (bos) and an
extended `data_rate_hub_culprit_and_limiting_hub_fact` (verdict, covering 12
Mbps and an unknown rate).

### WR-04: The hub is named sole culprit even when the host port above it is USB 2-only

**Status:** fixed: requires human verification (attribution logic)
**Files modified:** `src/bos.rs`, `tests/golden.rs`, `tests/golden/usb2_hub_on_usb2_only_port.{tree.txt,list.txt,json,model.json}`, `CHANGELOG.md`
**Commit:** c72a0da
**Applied fix:** the culprit `hub` is now withheld when two things hold. First,
no hub above the candidate showed SuperSpeed: none ran faster than 480 Mbps
and none had a SuperSpeed twin present. Second, `root_port_usb2_only` holds.
That means one of:
- the kernel published the top hub's root port (`port_id` is set) with no
  `port_peer_id`;
- root hubs are enumerated and none of them is SuperSpeed (a USB 2-only host).

In that case `a` is left unchanged: culprit `unknown`, and the port-or-cable
detail stays. If the port is unknown (`port_id` is empty), the hub is still
named as before. The peer link is used only to withhold a culprit (D-06).
**Decision I made:** I chose this evidence rule. `port_id` must be set so that
a missing `port` link is never read as a USB 2-only port.
**Tests:** unit test `usb2_only_root_port_names_no_hub` (unpeered, peered,
unknown port, USB 2-only host, and a SuperSpeed hub above). There is also a
new golden scenario `usb2_hub_on_usb2_only_port`. I added a
`root_port_peered` flag to the shared `write_adapter_behind_usb2_hub` helper;
the existing goldens are byte-identical.

### WR-05: `Debounce` panics on `Instant` overflow for large public `WatchConfig` durations

**Files modified:** `src/watch.rs`
**Commit:** 3ead934
**Applied fix:** `on_event` now uses `checked_add` for both bounds. A bound
that `Instant` cannot represent is dropped. If both are dropped, the burst is
due at once (the reviewer's fallback).
**Tests:** `debounce_huge_durations_never_panic`. The pre-fix code panics with
"overflow when adding duration to instant".

### IN-01: `State::headline_for` is dead after the emit refactor

**Files modified:** `src/dbus/state.rs`, `CHANGELOG.md`
**Commit:** 7e32efb
**Applied fix:** removed the method. It was public in v0.12.1, so the
CHANGELOG lists the removal as a breaking change for 0.13. That matches how
the other 0.13 breaks are listed. There is no behavior test because nothing
calls the method; the all-target, all-features build is the check.

### IN-05: The `hub_chain` doc claims each parent step is strictly shorter, which is false

**Files modified:** `src/topology.rs`
**Commit:** 670a8a0
**Applied fix:** reworded the doc. Each step either drops the part after the
last `.` or reaches a `usb<bus>` name, which has no parent. The doc notes
that `1-1` becomes `usb1`.
**Tests:** `hub_chain_terminates_on_names_that_grow`. It pins the crafted
chain `usb1-2.3` -> `usb1-2` -> `usbusb1`, which ends with `None`. This is a
doc fix, so the test pins the behavior rather than failing before the change.

### IN-06: `Debounce::due` drops a not-yet-due timer when a hot-plug refresh fires

**Files modified:** `src/watch.rs`
**Commit:** 712fa9e
**Applied fix:** an event-driven refresh now clears the timer only if the
timer is due by then. A future wake stays set. The method doc was updated to
match.
**Tests:** `debounce_hotplug_keeps_a_timer_that_is_not_due_yet`.

### IN-07: Array append errors are silently swallowed

**Files modified:** `src/dbus/v6.rs`, `src/dbus/v6/verdicts.rs`
**Commit:** a0723de
**Applied fix:** added `append_or_report`, used by `dict_list` (`pdos`,
`altmodes`, `trust.flags`) and `verdicts_section`. A signature mismatch
panics in debug builds and is logged in release builds. The append runs in
both. I did not use the suggested `debug_assert!(list.append(..).is_ok())`,
because it would skip the append entirely in release builds.
**Tests:** `append_or_report_appends_matching_elements` and
`append_or_report_is_loud_on_a_signature_mismatch` (`should_panic`). The
second one does not panic when the mismatch is silent.

## Accepted as-is (out of scope by decision)

- **IN-02** (necessity): the timer-wake path (`Debounce::set_timer`,
  `RefreshReason::Timer`, `Origin::Timer`) is kept for Phase 8 (resume and
  battery polling).
- **IN-03**: public helpers with no non-test caller (`BracketedAttr`,
  `parse_bracketed`, `read_bracketed`, `Topology::root_hub`,
  `tb_parent_route`, `tb_depth`) stay `pub` for their later phases.
- **IN-04** (necessity): the impossible-state guards in `Family::index` and
  `verdict_map` stay.

## Verification

All gates ran in the **main checkout** (`/home/blk/projects/oss/usbeehive`,
branch `master`, no worktree). I used `rtk bypass` for raw output. Every gate
passed:

| Gate | Result |
|---|---|
| `cargo fmt --all --check` | pass |
| `cargo clippy --all-targets -- -D warnings` | pass |
| `cargo clippy --all-targets --all-features -- -D warnings` | pass |
| `cargo test` | pass |
| `cargo test --no-default-features` | pass |
| `cargo test --no-default-features --features dbus` | pass |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | pass |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` | pass |
| `cargo +1.85 build --locked --all-features` | pass |
| `git diff --quiet 4b4c409 -- tests/dbus_interface.rs` | unchanged |
| `scripts/dbus-smoke.sh` (live private bus) | OK, Generation 1 |

Across the three test runs, 1202 tests passed and 0 failed.

---

_Fixed: 2026-12-07_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
