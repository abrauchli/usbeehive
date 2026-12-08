---
phase: 03-model-refactor-and-devices6-skeleton
verified: 2026-12-07T23:59:00Z
status: human_needed
score: 5/5 must-haves verified
covered_files:
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-01-PLAN.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-01-SUMMARY.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-02-PLAN.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-02-SUMMARY.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-03-PLAN.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-03-SUMMARY.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-04-PLAN.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-04-SUMMARY.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-05-PLAN.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-05-SUMMARY.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-06-PLAN.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-06-SUMMARY.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-07-PLAN.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-07-SUMMARY.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-08-PLAN.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-08-SUMMARY.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-09-PLAN.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-09-SUMMARY.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-10-PLAN.md"
  - ".planning/phases/03-model-refactor-and-devices6-skeleton/03-10-SUMMARY.md"
  - "Cargo.toml"
  - "examples/print_changes.rs"
  - "scripts/dbus-smoke.sh"
  - "src/bin/usbeehived.rs"
  - "src/bos.rs"
  - "src/dbus/emit.rs"
  - "src/dbus/mod.rs"
  - "src/dbus/state.rs"
  - "src/dbus/v5.rs"
  - "src/dbus/v6.rs"
  - "src/dbus/v6/cable.rs"
  - "src/dbus/v6/identity.rs"
  - "src/dbus/v6/kernel.rs"
  - "src/dbus/v6/link.rs"
  - "src/dbus/v6/power.rs"
  - "src/dbus/v6/topology.rs"
  - "src/dbus/v6/trust.rs"
  - "src/dbus/v6/typec.rs"
  - "src/dbus/v6/verdicts.rs"
  - "src/lib.rs"
  - "src/output.rs"
  - "src/summary/context.rs"
  - "src/summary/mod.rs"
  - "src/summary/typec.rs"
  - "src/summary/usb.rs"
  - "src/sysfs/manager.rs"
  - "src/sysfs/reader.rs"
  - "src/sysfs/typec.rs"
  - "src/sysfs/usb.rs"
  - "src/topology.rs"
  - "src/verdict.rs"
  - "src/watch.rs"
  - "tests/dbus_v6_interface.rs"
  - "tests/golden.rs"
covered_digest: "v4:sha256:f4c728aa95242f0fea9da0a5357baf69b5c5f3560ff4ddf51b5a8360658422cb"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "On a real Thunderbolt or USB-C dock with a SuperSpeed hub inside (FIX-11): plug a USB 3 device (for example a USB Ethernet adapter) behind it, then deliberately break only the hub's SuperSpeed link (a USB 2-only cable or host port) and run `usbeehive --list` and `usbeehive --json`."
    expected: "With the full SuperSpeed link up, a device negotiating 480 Mbps behind a genuine USB 2.0 hub reads `Limited by: <hub>` (culprit `hub`). With only the dock's USB 2 companion enumerated, the device reads 'Only the USB 2 half of the hub above came up; its SuperSpeed link (cable or host port) did not' (`companion_missing`, culprit `unknown`), and the hub is not named."
    why_human: "The fixtures encode the kernel layout (Container ID twin, `port/peer` state, `port_id`) as the code reads it. Only a real dock confirms those on-disk facts and that real BOS blobs of dock hub halves classify as the fixtures assume (CR-01 and WR-04 both came from real-device BOS shapes the first implementation missed)."
  - test: "Plug a device through one external hub and another through two chained external hubs on a machine whose own USB tree has an internal hub (laptop keyboard or webcam hub). Compare `usbeehive --list` and `--json` (`topology.hub_depth_raw`, `topology.hub_depth_external`) with the Devices6 `topology` section (`busctl --user introspect` / `gdbus call ... GetDevice`)."
    expected: "Raw depth counts every hub above the device; external depth excludes hubs built into the host or the dock's `hardwired` ports. JSON and Devices6 agree, and `usbeehive` (tree view) still lists every hub."
    why_human: "`external` hinges on the kernel's per-port `connect_type` (`hardwired` vs `hotplug`) on real hardware; fixtures only write the values the code expects."
  - test: "On a real session bus run `usbeehived`, then `busctl --user monitor org.usbeehive.Devices` (or `examples/dbus_client.rs`) while plugging and unplugging a USB device that triggers a data-rate or charging verdict (for example a SuperSpeed device behind a USB 2.0 hub)."
    expected: "One Devices6 `VerdictChanged` per raised, updated or cleared verdict, and one `DevicesChanged` per membership change, in that order; `Generation` increments once per signaling refresh; the Devices5 per-device signals are unchanged; no signal arrives out of planning order."
    why_human: "`scripts/dbus-smoke.sh` checks introspection, `Generation >= 1` and method replies on a private bus, but states that signal delivery needs a real hot-plug. Signal planning and ordering are unit-tested with recording sinks; delivery over a live bus with real udev events is not."
  - test: "Run `usbeehived` under a hot-plug storm (a flaky hub or cable that re-enumerates continuously) and watch refresh timestamps."
    expected: "A refresh runs at least every 5 s while events keep arriving (the max-latency cap), not only after the stream goes quiet."
    why_human: "The cap is proven on `Debounce` with an injected clock, and `run_loop_with` wires `Debounce::next_deadline` into `poll(2)`. No test drives the real poll loop with live udev events."
  - test: "On a machine with a Thunderbolt/USB4 port, `usbeehive --list` with a TB dock attached, then `--json`."
    expected: "The Thunderbolt route tree joins (`Topology::tb_parent_route`, `tb_depth`) resolve without panic, and a USB device behind a Thunderbolt dock with its own xHCI reports hub depth counted from that controller's root."
    why_human: "Thunderbolt route-string parsing and the xHCI-behind-TB-dock tree only exist as synthetic fixtures; the join is firmware-derived and must attach facts only (MODEL-01), never name a culprit."
---

# Phase 3: Model refactor and Devices6 skeleton Verification Report

**Phase Goal:** Every summary is built from one shared topology context with one verdict envelope. Hub-limited devices get the right culprit, and the daemon serves Devices6 next to Devices5. The feature phases that follow can then run in parallel without editing the same builder.
**Verified:** 2026-12-07
**Status:** human_needed (all automated checks pass; the only open items need a real dock, a live bus with hot-plug, or Thunderbolt hardware)
**Re-verification:** No, initial verification

## Goal Achievement

### Observable Truths (ROADMAP Success Criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | `summary.rs` and `dbus.rs` are split; summaries are built in two passes from `Topology` and `BuildContext`; goldens and tests pass unchanged apart from reviewed hub-attribution diffs; old constructors are thin wrappers; `read_bracketed` and `resolve_link` live in `sysfs::reader` and all new reads go through it | VERIFIED | `src/summary.rs` and `src/dbus.rs` no longer exist. `src/summary/{mod,usb,typec,context}.rs` and `src/dbus/{mod,state,v5,v6,emit}.rs` plus `src/dbus/v6/*.rs` (9 section files) exist. `sysfs::manager::build_summaries` builds `Topology::build(usb, ports, pd, tb)` first (pass 1), then `BuildContext::with_topology(&topo)` and `from_usb_device_in` / `from_typec_port_in` per device (pass 2). `from_usb_device` and `from_typec_port` are one-line wrappers over `BuildContext::default()`; `BuildContext` is `#[non_exhaustive]`. `reader::{parse_bracketed, read_bracketed, resolve_link}` exist at `src/sysfs/reader.rs:166/193/234`, are used by `sysfs/usb.rs:48` and `sysfs/typec.rs:151`; a grep for `std::fs` outside `reader`/`capture` finds only `#[cfg(test)]` code. Golden diff `4b4c409..HEAD` over existing scenarios touches only `usb_behind_hub.{json,list.txt,model.json}` and `hostile_strings.*`; every change is an added line (hub depth keys, `usb_link_limited_by`, `culprit`/`limiting_hub_*` in `dataRate`) except one `is_warning` line that gained a trailing comma. No `tree.txt` of an existing scenario changed. |
| 2 | A SuperSpeed device behind a USB 2.0 hub is told the hub limits it. In a dock fixture where only the USB 2 companion hub enumerated, the verdict points at the missing SuperSpeed link, not the hub | VERIFIED | `bos::attribute` (`src/bos.rs:989`): a hub at 480 Mbps or less with an enumerated twin (same non-zero Container ID on another bus, or `port_peer_state` configured/suspended) is skipped; one with SuperSpeed evidence and no twin sets `companion_missing`, culprit `unknown`; otherwise culprit `hub`, `limiting_hub_id`, `limiting_hub_mbps`. Goldens: `ss_degraded_behind_usb2_hub.json` has `culprit: hub`, detail "Limited by the USB 2.0 hub it is connected through, 4-Port USB 2.0 Hub (2-1), which runs at 480 Mbps"; `usb_behind_hub.json` has `culprit: hub`, `limiting_hub_id: usb:2-1`; `dock_companion_only.json` has `companion_missing: true`, `culprit: unknown`, detail "Only the USB 2 half of USB3.0 Hub (2-1) enumerated; its SuperSpeed link (cable or host port) did not come up", and the list text reads "Only the USB 2 half of the hub above came up; its SuperSpeed link (cable or host port) did not". Review findings CR-01 (twin ignored when BOS lacks a SuperSpeed cap, fixed in `e51f485`, golden `ss_hub_twin_up_without_usb2_half_ss_cap` shows culprit `unknown`, no hub) and WR-04 (USB 2-only root port, `c72a0da`, golden `usb2_hub_on_usb2_only_port` shows culprit `unknown` with the port-or-cable advice kept) are fixed and pinned. The peer-link join only clears or withholds, never names (D-06). Real-dock behavior is human UAT. |
| 3 | Every USB device reports its hub depth, raw and external, in JSON and on Devices6, and the CLI tree still shows every hub | VERIFIED (hardware part deferred) | `src/summary/usb.rs:539-541` pushes `topology.hub_depth_raw` and `topology.hub_depth_external` from `ctx.topology.hub_depth(...)`; goldens show them on every USB device (0/0 for top-level, 1/1 behind `2-1`). `src/dbus/v6/topology.rs:47-49` publishes `hub_depth_raw` and `hub_depth_external` as `u32` in the Devices6 `topology` section; tests `hub_fixture_topology_carries_hub_depth_parent_and_occupancy` and `hub_depth_keys_come_from_the_context_topology` pass, and 4 `Topology::hub_depth` unit tests cover internal, external and chained hubs. No `tree.txt` golden of an existing scenario changed; the new scenarios' trees list the hub (`dock_companion_only.tree.txt`: `usb2` -> italic `USB3.0 Hub` -> `AX88179A`). External depth on real hardware is human UAT. |
| 4 | Introspecting the running daemon shows `org.usbeehive.Devices5` and `org.usbeehive.Devices6` on the same path. Devices6 lists the charging and data-rate verdicts through the generic envelope and emits one verdict signal when a verdict appears or clears. Unedited Devices5 tests pass | VERIFIED (live signal delivery deferred) | `scripts/dbus-smoke.sh` run here: `dbus-smoke: OK (Devices5 + Devices6 served, Generation 1)`; it introspects `/org/usbeehive/Devices` for both interfaces, calls both `ListDevices` and checks `GetDevice` of an unknown id fails with `NoSuchDevice`. `tests/dbus_interface.rs` is byte-identical to `4b4c409` (`git diff --quiet 4b4c409 -- tests/dbus_interface.rs` exit 0) and its 15 tests pass under `--features dbus`. `tests/dbus_v6_interface.rs` (26 tests) pins the Devices6 introspection XML against spec 11 and the verdict section for the `data_rate` family (`adapter_behind_the_hub_publishes_a_below_capability_data_rate_verdict`, `since_generation_moves_on_update_and_leaves_on_clear`); `verdict::Family` has `Charging`, `DataRate`, `HubPower` producers. `emit::plan_v6` plans one `DevicesChanged` per membership change and one `VerdictChanged` per raised/updated/cleared verdict in snapshot then family order; `refresh_and_send` serializes sends in planning order across the hot-plug thread and both `Refresh` methods (WR-01, `992f7f3`, test `sends_follow_planning_order_across_refreshers`). A culprit-only change fires no `updated` and keeps `since_generation` (WR-02, spec 7.1/8.1). |
| 5 | Under a continuous stream of udev events the watch loop still refreshes within its maximum-latency cap. A requested timer wake triggers a refresh even with no udev event | VERIFIED (live-loop part deferred) | `watch::Debounce` (`src/watch.rs:223-298`): `on_event` sets the deadline to `min(now + debounce, first_pending + max_latency)` with `checked_add` (WR-05); `due` yields `Timer` for a passed timer with no event; `run_loop_with` feeds `next_deadline()` into `poll(2)` via `poll_timeout_ms` and re-arms from the callback's returned `Option<Instant>`. Tests (all pass): `debounce_continuous_events_refresh_at_the_max_latency_cap` (fires exactly at `t0 + MAX_LATENCY`), `debounce_next_event_after_a_refresh_starts_a_fresh_window`, `debounce_timer_fires_without_an_event`, `debounce_event_and_due_timer_coalesce_into_one_hotplug`, `debounce_hotplug_keeps_a_timer_that_is_not_due_yet` (IN-06), `debounce_huge_durations_never_panic`, `poll_timeout_rounds_up_and_waits_forever_without_deadline`. The daemon runs on `run_loop_with` with `DAEMON_MAX_LATENCY`, default `WatchConfig` cap is 5 s. The daemon requests no timer today (kept for Phase 8, accepted as IN-02), so the timer path is exercised by unit tests only. |

**Score:** 5/5 truths verified (0 behavior-unverified). The state-machine invariants (cap, timer, signal order, since-generation) each have a named passing test; the live-bus and live-udev variants are listed as human UAT, not counted against the score.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `src/summary/{mod,usb,typec,context}.rs` | Split summary module, `BuildContext` | VERIFIED | 254 / 1322 / 1532 / 36 lines; `summary.rs` removed |
| `src/dbus/{mod,state,v5,v6,emit}.rs`, `src/dbus/v6/*.rs` | Split dbus module, Devices6 sections | VERIFIED | Nine section files (cable, identity, kernel, link, power, topology, trust, typec, verdicts), `SECTION_BUILDERS` wired in `v6.rs`; `dbus.rs` removed |
| `src/topology.rs` | `Topology`: hub chain, depth, joins | VERIFIED | 571 lines, wired from `build_summaries` and `bos::attribute` |
| `src/verdict.rs` | Envelope, `Family`, producers | VERIFIED | 1036 lines; consumed by `sysfs::manager` diff, `dbus::emit`, `dbus::v6::verdicts` |
| `src/watch.rs` | `Debounce`, `run_loop_with`, `WatchConfig`, `RefreshReason::Timer` | VERIFIED | 644 lines; `usbeehived` calls `run_loop_with` |
| `src/sysfs/reader.rs` | `read_bracketed`, `resolve_link` | VERIFIED | Used by `sysfs/usb.rs` and `sysfs/typec.rs`; `read_bracketed` and `parse_bracketed` have no non-test caller yet (kept `pub` for later phases, accepted as IN-03) |
| `tests/dbus_v6_interface.rs`, `scripts/dbus-smoke.sh` | Devices6 tests and live-bus smoke | VERIFIED | 26 tests pass; script exits 0 |
| New goldens | `ss_degraded_behind_usb2_hub`, `dock_companion_only`, `ss_hub_twin_up_without_usb2_half_ss_cap`, `usb2_hub_on_usb2_only_port` | VERIFIED | Four views plus model JSON each, all asserted by `cargo test --test golden` |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| `sysfs::manager::build_summaries` | `Topology` / `BuildContext` | Pass 1 index, pass 2 builders | WIRED | `manager.rs:476-504` |
| `summary::usb::from_usb_device_in` | `bos::attribute` | `usb.rs:437` with `ctx.topology` | WIRED | Culprit and `companion_missing` reach summary properties and JSON |
| `DeviceSummary::verdicts()` | `dbus::v6::verdicts` and `emit::plan_v6` | `verdict_map` | WIRED | Same envelope feeds the snapshot diff, `VerdictChanged` and the Devices6 section |
| `dbus::emit::plan_v6/plan_v5` | `refresh_and_send` | Both `Refresh` methods and the hot-plug thread | WIRED | `Signal::VerdictChanged` and `DevicesChanged` mapped to bus signals in `send` |
| `usbeehived` | `watch::run_loop_with` | `RefreshReason` to `emit::Origin` | WIRED | `usbeehived.rs:159-165` |
| Devices5 and Devices6 | one object path | `dbus::mod` serving both | WIRED | Smoke script introspection |

### Data-Flow Trace (Level 4)

| Artifact | Data Variable | Source | Produces Real Data | Status |
|----------|---------------|--------|--------------------|--------|
| Devices6 `topology` section | `hub_depth_raw` / `_external` | `Topology::hub_depth` over the manager's `UsbDevice` list from sysfs | Yes (golden and `dbus_v6_interface` tests over fixture trees) | FLOWING |
| Devices6 `verdicts` section | data-rate envelope | `DataRateAssessment` from BOS plus `bos::attribute` | Yes | FLOWING |
| `VerdictChanged` | `since_generation` | `State::verdict_since`, advanced per refresh | Yes (tests `since_generation_moves_on_update_and_leaves_on_clear`, `plan_v6_over_a_real_refresh_updates_the_verdict_at_the_new_generation`) | FLOWING |

### Behavioral Spot-Checks

Raw output (`rtk bypass`) of the gate commands, run in the main checkout on branch `master`:

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Default-feature suite | `cargo test` | lib 347, golden 19, and the other binaries all ok, 0 failed | PASS |
| No features | `cargo test --no-default-features` | 253 lib + 7 ok, 0 failed | PASS |
| dbus without defaults | `cargo test --no-default-features --features dbus` | lib 418, `dbus_interface` 15, `dbus_v6_interface` 26, others ok, 0 failed | PASS |
| Formatting | `cargo fmt --all --check` | exit 0 | PASS |
| Clippy default | `cargo clippy --all-targets -- -D warnings` | exit 0 | PASS |
| Clippy all features | `cargo clippy --all-targets --all-features -- -D warnings` | exit 0 | PASS |
| Devices5 tests frozen | `git diff --quiet 4b4c409 -- tests/dbus_interface.rs` | exit 0 | PASS |
| Live-bus smoke | `scripts/dbus-smoke.sh` | `dbus-smoke: OK (Devices5 + Devices6 served, Generation 1)` | PASS |
| Hub chain termination | `cargo test --lib hub_chain` | 4 passed | PASS |

I did not re-run the rustdoc and MSRV 1.85 builds; the fix report claims they pass.

### Probe Execution

`scripts/dbus-smoke.sh` is the phase's declared probe; it ran above and exited 0. No `scripts/*/tests/probe-*.sh` exist.

| Probe | Command | Result | Status |
|-------|---------|--------|--------|
| `scripts/dbus-smoke.sh` | `bash scripts/dbus-smoke.sh` | exit 0, `dbus-smoke: OK ... Generation 1` | PASS |

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| MODEL-01 | 03-05, 03-07, 03-09, 03-10 | Two-pass build from pure `Topology` + `BuildContext`; old constructors thin wrappers; firmware joins never alone name a culprit | SATISFIED | See SC1. D-06 enforced in `bos::attribute` (peer link only clears or withholds); tests `usb2_only_root_port_names_no_hub`, `container_id_twin_counts_without_a_superspeed_capability` |
| MODEL-02 | 03-06, 03-08, 03-10 | Verdict envelope and one generic snapshot-diff channel | SATISFIED | `verdict.rs` plus `SnapshotDiff` `verdict_raised/updated/cleared`; SC4 |
| MODEL-03 | 03-01, 03-02, 03-10 | `summary.rs` and `dbus.rs` split, no behavior change | SATISFIED | SC1; the review confirmed the moved code is line-for-line equal apart from additions |
| MODEL-04 | 03-03, 03-10 | `read_bracketed` and `resolve_link` in `sysfs::reader` | SATISFIED | SC1 |
| MODEL-05 | 03-04, 03-10 | `run_loop` subsystem list, timer wake, max-latency cap | SATISFIED | SC5 |
| MODEL-06 | 03-05, 03-09, 03-10 | Hub depth per device; CLI keeps the full tree | SATISFIED | SC3 |
| WIRE-04 | 03-02, 03-08, 03-09, 03-10 | Daemon serves Devices6 next to Devices5 on one path | SATISFIED | SC4; skeleton verdict families only, later phases add theirs as the requirement says |
| FIX-11 | 03-07, 03-10 | Hub-attributed limit; companion-only dock names the missing SuperSpeed link | SATISFIED (hardware UAT open) | SC2 |

No orphaned requirements: every Phase 3 ID in REQUIREMENTS.md (MODEL-01..06, WIRE-04, FIX-11) is claimed by at least one plan frontmatter (03-01..03-10).

### Phase Hygiene Checks

| Check | Result |
|-------|--------|
| SUMMARY.md for plans 03-01..03-10 | All 10 exist; code review (`03-REVIEW.md`, 1 critical, 5 warnings, 7 info) and fix report (`03-REVIEW-FIX.md`, 10 fixed, IN-02/03/04 accepted) exist; the fix commits `e51f485`..`a0723de` are in history, each with its own test |
| `tests/dbus_interface.rs` | Identical to `4b4c409` |
| Version | `Cargo.toml` still `0.12.1`; CHANGELOG has `[Unreleased]` with the wire ledger entries (including the `State::headline_for` removal and `limiting_hub_mbps`) |
| Debt markers (`TBD`/`FIXME`/`XXX`) | None in phase-modified source (two grep hits are `U+XXXX` in a doc comment and a `mktemp` template) |
| Working tree | Clean apart from untracked or modified files unrelated to this phase (`.planning/config.json`, `.planning/quick/...`, `.planning/state.json`, two `yogi-*.json`) |

### Anti-Patterns Found

None blocking. Informational only:

| File | Pattern | Severity | Impact |
|------|---------|----------|--------|
| `src/watch.rs` (`Debounce::set_timer`, `RefreshReason::Timer`) | Timer path has no production caller today | Info | Kept for Phase 8; unit-tested (IN-02, accepted) |
| `src/sysfs/reader.rs` (`read_bracketed`, `parse_bracketed`), `Topology::root_hub`, `tb_parent_route`, `tb_depth` | `pub` helpers with no non-test caller | Info | Kept for Phases 4, 5, 7 (IN-03, accepted) |
| `03-VALIDATION.md` | Still `status: draft`, `nyquist_compliant: false`, Wave 0 boxes unticked | Info | The listed Wave 0 tests all exist now (topology, verdict, Debounce, reader, `dbus_v6_interface`, the two golden scenarios); the file is simply not updated |
| `03-CONTEXT.md` D-10 | Still says the verdict fingerprint includes the culprit | Info | Code (WR-02) now counts only code or severity as a transition; the fix report records this |
| `limiting_hub_mbps` | Appears in `--json` and the model JSON but is deliberately not a Devices6 verdict fact | Info | Spec 7.2 lists no such fact; adding it needs a spec update (WR-03 decision) |
| `.planning/ROADMAP.md` line 28 | Phase 3 checkbox still `[ ]` although the detail block shows 10/10 plans executed | Info | Orchestrator bookkeeping |

### Human Verification Required

See the `human_verification` frontmatter list: five checks that need a real dock (FIX-11 and external hub depth), a live session bus with real hot-plug (signal delivery and ordering), a hot-plug storm on the real poll loop, and Thunderbolt hardware (route-string parsing). None is a code defect observed here.

### Gaps Summary

No gaps. All 5 roadmap success criteria and all 8 Phase 3 requirements (MODEL-01..06, WIRE-04, FIX-11) are backed by code, goldens and passing tests, and every Phase 3 review finding in scope was fixed with a regression test. Status is `human_needed` solely because hardware and live-bus UAT cannot be run in this environment.

---

_Verified: 2026-12-07_
_Verifier: Claude (gsd-verifier)_
