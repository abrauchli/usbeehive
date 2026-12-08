# Phase 8: Live events - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** `--auto` (unattended). Decisions restate DBUS-V6-DESIGN-SPEC (sections 4.45, 4.46, 7.2 `fault`, 8.1, 8.2; user decisions U-01..U-04) or are `(inferred)`. Sibling phases 4-7 run in parallel worktrees and merge first; this phase merges last, so shared-file edits stay small and additive (03-10-SUMMARY file-touch map).

<domain>
## Phase Boundary

LIVE-01: `usbeehived` folds changed entries into one Devices6 `DevicesChanged` event per dock (root = topmost changed ancestor), pairs a quick remove+add at the same location with the same name into `kind` `reconnected` (with `detail.previous_ids`), and widens the hot-plug debounce from 500 ms to about 1.5 s. Devices5 per-device signals are untouched.

LIVE-02: mid-session fault hints, the `fault` verdict family (`over_current`, `reenumerated`), fed by hub-port `over_current_count` deltas, `OVER_CURRENT_*` uevents and re-enumerations (new device number at the same location) while the Type-C partner stays attached. Raised only, hedged wording, nothing around suspend/resume, nothing in the one-shot CLI.

Out of scope: new subsystems, per-device Devices5 changes, toast logic in usbee, any new verdict family.
</domain>

<decisions>
## Implementation Decisions

### Grouping (LIVE-01)
- **D-01:** New pure module `src/dbus/group.rs` (own file). It groups each kind's id set (`removed`, `added`, `state_changed`, re-enumerated) under the topmost ancestor that is also in the set, skipping unchanged ancestors (upstream `USBDeviceChangeGrouper` rule). `members` = root first, then snapshot order; groups ordered by root position in the snapshot. Removed groups read ancestry from the prior snapshot, the others from the current one. (inferred, from upstream)
- **D-02:** Ancestry comes from one generic `entry_parents(summaries)` map plus the USB bus_port chain (`1-1.2.3` -> `1-1.2` -> `1-1`, stopping at the root hub `usbN`). The map holds explicit links: a USB device directly behind a Type-C partner has parent `typec:<port>`. New entry kinds (`tb:`, `drm:`, network) fold in by adding links to that one function; no kind is special-cased in grouping. A kind with no parent is its own root. (inferred)
- **D-03:** Emission order stays spec 8.2: `removed`, `reconnected`, `added`, `changed`, then `VerdictChanged`. `notable` is `false` for a group whose root is hardwired, for every `changed`, for `reconnected`, and for every event of a resume refresh. (spec)
- **D-04:** `plan_v6` keeps its signature `(state, diff, origin)`. It reads `state.resumed` (D-13) and, when set, reports `reason` `resume` and `notable` false on every event. `Origin` is unchanged except it may gain no variant. (inferred)

### Reconnected pairing (LIVE-01)
- **D-05:** The settle window is the daemon debounce (about 1.5 s): remove+add inside one refresh pair; a replug across two refreshes is legitimately a remove then an add. No held-back removals, no extra timers. (inferred)
- **D-06:** Because a USB id is its bus_port (the location), a replug inside one refresh keeps the id and bumps `devnum`. `SnapshotDiff` gains `reenumerated: Vec<String>` (ids present in both snapshots whose `bus_num` or `dev_num` changed); the planner treats each as a removal and an addition candidate. `has_generation_events` counts it. (inferred)
- **D-07:** Pairing is group-level, as upstream: a removed group and an added group pair when roots have the same name (headline) and the same location key, and members match one to one by (location key, headline); `previous_ids` is parallel to `members`. Location key: USB = the bus_port with its bus number dropped; Type-C = port name. Different bus numbers pair only when the removed side's bus has no entries left in the current snapshot (a Thunderbolt dock's xHCI returning on a new bus). A group that does not match fully emits plain `removed` + `added`; a re-enumerated id whose name changed emits `changed`. (inferred)

### Fault hints (LIVE-02)
- **D-08:** New pure module `src/fault.rs` (always compiled): `FaultHint { over_current_count: Option<u32>, reenumeration_count: u32 }` and `FaultTracker`, owned by `DeviceManager` only when enabled (`enable_fault_tracking`); the daemon's `State::new` enables it, the CLI never does, so the one-shot CLI shows no hint. The first observation primes baselines and raises nothing. (inferred)
- **D-09:** `UsbDevice.over_current_count: Option<u32>` is read in `sysfs/usb.rs` from `<dev>/port/over_current_count` through the reader (absent file -> `None`). The count reported is the delta since the connection was first seen (baseline at first sight, rebased if the kernel counter drops); a counter reset never raises. `OVER_CURRENT_PORT` / `OVER_CURRENT_COUNT` uevents (usb subsystem, already watched) are fed through `WatchConfig` as `OverCurrentNote`s, mapped from the port name (`usb1-port2` -> `1-2`, `1-1-port3` -> `1-1.3`) to a device id; effective count = max(sysfs delta, uevent count). (inferred)
- **D-10:** Re-enumeration counts only while the Type-C partner stays attached: the entry's tree top (`bus_port` up to the first `.`) must be `partner.usb_name` of a Type-C port whose partner was present at the previous and the current observation. A partner (re)attach or detach resets that connection's counters. USB-A ports and devices behind no Type-C partner never raise `reenumerated`. The count lands on the re-enumerated USB entry (`facts.reenumeration_count`) and aggregated on the Type-C port entry, which is the only entry that publishes `kernel.reenumeration_count`; `kernel.over_current_count` is published on USB entries whose port object is readable (0 included). (inferred from spec table 5)
- **D-11:** Verdict `fault` is produced by one fn in `verdict.rs` from a new `DeviceSummary.fault: Option<FaultHint>` (`#[serde(skip)]`, so CLI JSON, SnapshotJson and goldens do not change). `over_current`: warning, culprit `unknown`, fact `over_current_count`; `reenumerated`: notice, culprit `unknown`, fact `reenumeration_count`; `over_current` wins when both apply (an `updated`). Wording is hedged and remedy-free ("the connection was re-established during this session", "the hub port reported an over-current condition"), never "dropped N times". Raised only: `plan_v6` suppresses `cleared` for `Family::Fault` (spec 8.1), so the verdict simply disappears with its entry or on partner detach. `FEATURES` gains `verdict:fault`. (spec + inferred wording)
- **D-12:** The `kernel` section builder gains the two keys (USB entries and Type-C ports respectively); no new section.

### Suspend and resume (LIVE-02 / SC4)
- **D-13:** `src/resume.rs` (feature `watch`): `ResumeDetector` compares CLOCK_BOOTTIME against CLOCK_MONOTONIC deltas between refreshes; a gap above 3 s means a suspend happened, and the following 10 s of monotonic time count as resume too (devices keep re-enumerating after wake). `State::refresh` samples it on every refresh (all refreshers, including `Refresh` method calls) and stores `state.resumed`. While resumed, the tracker rebases every baseline and drops pending uevent notes; no fault is raised. No logind dependency. (inferred)

### Daemon (LIVE-01)
- **D-14:** `DAEMON_DEBOUNCE` becomes 1500 ms; `DAEMON_MAX_LATENCY` stays 5 s. `State` gains `note_over_current`; the hot-plug closure drains the uevent sink into it before refreshing. (spec: about 1.5 s)

### Testing
- **D-15:** Pure unit tests per module (grouping, pairing, tracker, resume detector, port-name mapping, fault producer wording). Fixture-driven tests in a new `tests/live_events.rs` (dbus feature) build two snapshots of a dock tree and assert the planned signals (one grouped `added`, one `reconnected`, fault raised, no fault around resume, no hint without tracking). `tests/dbus_interface.rs` stays unedited. No new golden scenarios (CLI output is unchanged); the model goldens must not move.
- **D-16:** Real-hardware checks (dock hot-plug storm, a genuine over-current, suspend/resume on a UCSI laptop) are recorded as pending human UAT.

### Amendments from research (08-RESEARCH.md), resolving its open questions
- **D-17:** `entry_parents` also links a USB 2 hub tree under its SuperSpeed twin through `port_id` / `port_peer_id`, so a USB 3 dock on two buses folds into one event (SC1). (inferred, research)
- **D-18:** `OVER_CURRENT_COUNT` is a lifetime counter: effective count = max(sysfs counter - baseline, uevent count - baseline), same baseline. A uevent for a location with no baseline sets baseline = count - 1 (counts as one event). (supersedes D-09's formula)
- **D-19:** Tracker baselines are kept per location (bus_port) and per Type-C connection, surviving a device vanishing for a refresh (over-current cuts port power). A rebase (counter drop, resume) keeps the count accumulated so far, so a raised `fault` never vanishes without a connection end. (research)
- **D-20:** One re-enumeration raises `reenumerated` (notice, hedged wording). Suspend time is read from CLOCK_MONOTONIC and CLOCK_BOOTTIME via libc, not `Instant`. Re-enumeration counts only when the same vendor:product comes back at the location. (research, upstream lesson)
- **D-21:** Plan split suggested by research: wave 1 grouping+diff field, fault+resume modules and fields; wave 2 verdict/kernel/manager hook, plan_v6 rewrite; wave 3 watcher/state/daemon wiring, `tests/live_events.rs`, docs, gate. Plans in one wave share this worktree, so same-file edits go sequentially.

### Claude's Discretion
Names of private helpers, test fixture shapes, exact summary/detail sentences within D-11's hedging rules.
</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

- `AGENTS.md` - conventions, release gate, "Adding a Devices6 section or verdict family" recipe
- `.planning/specs/DBUS-V6-DESIGN-SPEC.md` - user decisions block; 4.41, 4.44-4.47, section 5 rows `kernel.over_current_count` / `kernel.reenumeration_count` / `verdicts.fault`; 7.2 `fault`; 8.1, 8.2 (grouping, reconnected, no replay, emission order)
- `.planning/specs/DBUS-V6-CONSUMER-SPEC.md` - how usbee consumes `DevicesChanged` (`reconnected` never toasts, `previous_ids` migration), plug/unplug grouping
- `.planning/phases/03-model-refactor-and-devices6-skeleton/03-10-SUMMARY.md` - file-touch map and merge hot spots for phases 4-8
- `.planning/ROADMAP.md` Phase 8 success criteria; `.planning/REQUIREMENTS.md` LIVE-01, LIVE-02
- Upstream reference (MIT, read only): `git -C /home/blk/projects/oss/whatcable show origin/main:Sources/WhatCableNotifications/{USBDeviceChangeGrouper,DeviceDiffSequencer,NotificationDecision}.swift`
</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `src/dbus/emit.rs` `plan_v6_view`, `V6View`, `Origin`, `is_notable`: the per-id event builder to replace with grouped events
- `src/sysfs/manager.rs` `Snapshot::diff`, `SnapshotDiff`, `DeviceManager::refresh`, `build_summaries`
- `src/topology.rs` `Topology::typec_port_for_usb`, `UsbDevice::parent_bus_port`
- `src/verdict.rs` `Family::Fault` (exists, no producer), `PRODUCERS`, `VerdictRef`, `hub_power` as a producer template
- `src/dbus/v6/kernel.rs` section builder; `FEATURES` in `src/dbus/v6.rs`
- `src/watch.rs` `Watcher`, `WatchConfig`, `Debounce`; `src/dbus/state.rs` `State`

### Established Patterns
- Pure planning fns tested without a bus; verdict producers pure on `&DeviceSummary`; sysfs reads only through `reader`
- One-line registration tables (`PRODUCERS`, `FEATURES`, `DAEMON_SUBSYSTEMS`)

### Integration Points
- `State::refresh` -> `plan_v5` + `plan_v6` in `usbeehived.rs`; `WatchConfig` literal in the daemon
</code_context>

<specifics>
No specific requirements beyond the spec and the SC wording ("the connection was re-established during this session").
</specifics>

<deferred>
## Deferred Ideas

- Held-back removals spanning more than one refresh (a longer settle than the debounce): only if hardware UAT shows replugs split across windows.
- logind `PrepareForSleep` as a second resume signal: only if the clock-gap detector misses in UAT.
- usbee-side toast and mute migration: consumer repo, not this phase.
</deferred>

---

*Phase: 08-live-events*
*Context gathered: 2026-12-07*
