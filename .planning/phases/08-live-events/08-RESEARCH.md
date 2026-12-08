# Phase 8: Live events - Research

**Researched:** 2026-12-07
**Domain:** Rust daemon signal planning (zbus), libudev uevents, Linux USB hub-port sysfs, suspend detection
**Confidence:** HIGH for the code-shape and kernel findings; MEDIUM for the suspend clock semantics on real hardware (no suspend observed this session)

## Summary

Every CONTEXT.md decision maps onto existing seams, and no new crate is needed. The kernel facts behind LIVE-02 check out against the kernel source and this host's `/sys`. The port attribute is `<dev>/port/over_current_count`. The uevent is a `change` on the **hub interface** (`1-0:1.0`, subsystem `usb`), which the daemon already watches. `OVER_CURRENT_PORT` holds a full kobject path, and its basename is the port name (`usb1-port2`, `1-1-port3`). `udev` 0.9.3 reads the properties through `Event: Deref<Target = Device>` and `property_value()`.

Three problems in CONTEXT.md must be fixed during planning, or the success criteria fail:

1. **(SC1) A USB 3 dock is two USB trees.** It shows up as a SuperSpeed hub on one bus and a USB 2 hub on another (`2-1` and `1-1`). Plain `bus_port` ancestry gives two groups, not "one event per dock". `entry_parents` (D-02) must link the USB 2 half under the SuperSpeed half through the existing `port_id` / `port_peer_id` companion link. D-02 already allows adding links there.
2. **(D-09) `OVER_CURRENT_COUNT` is the port's lifetime counter, not a delta.** As worded, "max(sysfs delta, uevent count)" overstates the count. Rebase the uevent count against the same baseline.
3. **(D-10 vs. "raised only") Baselines must outlive a device's absence and keep accumulated deltas.** An over-current or a re-enumeration usually removes the device for at least one refresh. A tracker that resets per entry primes the evidence away. A rebase (counter drop, resume) that zeroes the delta makes a raised `fault` vanish, as a silent, suppressed `cleared`.

**Primary recommendation:** Build the pure cores in Wave 1: `src/dbus/group.rs`, `src/fault.rs`, `src/resume.rs` and `SnapshotDiff.reenumerated`. Add the `fault` producer, the kernel keys and the `plan_v6` rewrite in Wave 2. Do the daemon, watch and state wiring, `tests/live_events.rs` and the docs in Wave 3, because Phase 8 merges last.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Grouping (LIVE-01)
- **D-01:** New pure module `src/dbus/group.rs` (own file). It groups each kind's id set (`removed`, `added`, `state_changed`, re-enumerated) under the topmost ancestor that is also in the set, skipping unchanged ancestors (upstream `USBDeviceChangeGrouper` rule). `members` = root first, then snapshot order; groups ordered by root position in the snapshot. Removed groups read ancestry from the prior snapshot, the others from the current one. (inferred, from upstream)
- **D-02:** Ancestry comes from one generic `entry_parents(summaries)` map plus the USB bus_port chain (`1-1.2.3` -> `1-1.2` -> `1-1`, stopping at the root hub `usbN`). The map holds explicit links: a USB device directly behind a Type-C partner has parent `typec:<port>`. New entry kinds (`tb:`, `drm:`, network) fold in by adding links to that one function; no kind is special-cased in grouping. A kind with no parent is its own root. (inferred)
- **D-03:** Emission order stays spec 8.2: `removed`, `reconnected`, `added`, `changed`, then `VerdictChanged`. `notable` is `false` for a group whose root is hardwired, for every `changed`, for `reconnected`, and for every event of a resume refresh. (spec)
- **D-04:** `plan_v6` keeps its signature `(state, diff, origin)`. It reads `state.resumed` (D-13) and, when set, reports `reason` `resume` and `notable` false on every event. `Origin` is unchanged except it may gain no variant. (inferred)

#### Reconnected pairing (LIVE-01)
- **D-05:** The settle window is the daemon debounce (about 1.5 s): remove+add inside one refresh pair; a replug across two refreshes is legitimately a remove then an add. No held-back removals, no extra timers. (inferred)
- **D-06:** Because a USB id is its bus_port (the location), a replug inside one refresh keeps the id and bumps `devnum`. `SnapshotDiff` gains `reenumerated: Vec<String>` (ids present in both snapshots whose `bus_num` or `dev_num` changed); the planner treats each as a removal and an addition candidate. `has_generation_events` counts it. (inferred)
- **D-07:** Pairing is group-level, as upstream: a removed group and an added group pair when roots have the same name (headline) and the same location key, and members match one to one by (location key, headline); `previous_ids` is parallel to `members`. Location key: USB = the bus_port with its bus number dropped; Type-C = port name. Different bus numbers pair only when the removed side's bus has no entries left in the current snapshot (a Thunderbolt dock's xHCI returning on a new bus). A group that does not match fully emits plain `removed` + `added`; a re-enumerated id whose name changed emits `changed`. (inferred)

#### Fault hints (LIVE-02)
- **D-08:** New pure module `src/fault.rs` (always compiled): `FaultHint { over_current_count: Option<u32>, reenumeration_count: u32 }` and `FaultTracker`, owned by `DeviceManager` only when enabled (`enable_fault_tracking`); the daemon's `State::new` enables it, the CLI never does, so the one-shot CLI shows no hint. The first observation primes baselines and raises nothing. (inferred)
- **D-09:** `UsbDevice.over_current_count: Option<u32>` is read in `sysfs/usb.rs` from `<dev>/port/over_current_count` through the reader (absent file -> `None`). The count reported is the delta since the connection was first seen (baseline at first sight, rebased if the kernel counter drops); a counter reset never raises. `OVER_CURRENT_PORT` / `OVER_CURRENT_COUNT` uevents (usb subsystem, already watched) are fed through `WatchConfig` as `OverCurrentNote`s, mapped from the port name (`usb1-port2` -> `1-2`, `1-1-port3` -> `1-1.3`) to a device id; effective count = max(sysfs delta, uevent count). (inferred)
- **D-10:** Re-enumeration counts only while the Type-C partner stays attached: the entry's tree top (`bus_port` up to the first `.`) must be `partner.usb_name` of a Type-C port whose partner was present at the previous and the current observation. A partner (re)attach or detach resets that connection's counters. USB-A ports and devices behind no Type-C partner never raise `reenumerated`. The count lands on the re-enumerated USB entry (`facts.reenumeration_count`) and aggregated on the Type-C port entry, which is the only entry that publishes `kernel.reenumeration_count`; `kernel.over_current_count` is published on USB entries whose port object is readable (0 included). (inferred from spec table 5)
- **D-11:** Verdict `fault` is produced by one fn in `verdict.rs` from a new `DeviceSummary.fault: Option<FaultHint>` (`#[serde(skip)]`, so CLI JSON, SnapshotJson and goldens do not change). `over_current`: warning, culprit `unknown`, fact `over_current_count`; `reenumerated`: notice, culprit `unknown`, fact `reenumeration_count`; `over_current` wins when both apply (an `updated`). Wording is hedged and remedy-free ("the connection was re-established during this session", "the hub port reported an over-current condition"), never "dropped N times". Raised only: `plan_v6` suppresses `cleared` for `Family::Fault` (spec 8.1), so the verdict simply disappears with its entry or on partner detach. `FEATURES` gains `verdict:fault`. (spec + inferred wording)
- **D-12:** The `kernel` section builder gains the two keys (USB entries and Type-C ports respectively); no new section.

#### Suspend and resume (LIVE-02 / SC4)
- **D-13:** `src/resume.rs` (feature `watch`): `ResumeDetector` compares CLOCK_BOOTTIME against CLOCK_MONOTONIC deltas between refreshes; a gap above 3 s means a suspend happened, and the following 10 s of monotonic time count as resume too (devices keep re-enumerating after wake). `State::refresh` samples it on every refresh (all refreshers, including `Refresh` method calls) and stores `state.resumed`. While resumed, the tracker rebases every baseline and drops pending uevent notes; no fault is raised. No logind dependency. (inferred)

#### Daemon (LIVE-01)
- **D-14:** `DAEMON_DEBOUNCE` becomes 1500 ms; `DAEMON_MAX_LATENCY` stays 5 s. `State` gains `note_over_current`; the hot-plug closure drains the uevent sink into it before refreshing. (spec: about 1.5 s)

#### Testing
- **D-15:** Pure unit tests per module (grouping, pairing, tracker, resume detector, port-name mapping, fault producer wording). Fixture-driven tests in a new `tests/live_events.rs` (dbus feature) build two snapshots of a dock tree and assert the planned signals (one grouped `added`, one `reconnected`, fault raised, no fault around resume, no hint without tracking). `tests/dbus_interface.rs` stays unedited. No new golden scenarios (CLI output is unchanged); the model goldens must not move.
- **D-16:** Real-hardware checks (dock hot-plug storm, a genuine over-current, suspend/resume on a UCSI laptop) are recorded as pending human UAT.

### Claude's Discretion
Names of private helpers, test fixture shapes, exact summary/detail sentences within D-11's hedging rules.

### Deferred Ideas (OUT OF SCOPE)
- Held-back removals spanning more than one refresh (a longer settle than the debounce): only if hardware UAT shows replugs split across windows.
- logind `PrepareForSleep` as a second resume signal: only if the clock-gap detector misses in UAT.
- usbee-side toast and mute migration: consumer repo, not this phase.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| LIVE-01 | Grouping (one event per dock), `reconnected` pairing within the settle window, debounce 500 ms to about 1.5 s, Devices6 only | Patterns 1-3; Pitfalls 1, 4, 5, 6, 9; the struct-literal inventory; `plan_v6_view` impact |
| LIVE-02 | Fault hints from `over_current_count` deltas, `OVER_CURRENT_*` uevents and re-enumerations under an attached Type-C partner; suppressed around suspend and resume; hedged wording | Kernel findings (K-1..K-4); Patterns 4-6; Pitfalls 2, 3, 7, 8, 10, 11 |
</phase_requirements>

## Project Constraints (from AGENTS.md and the user's CLAUDE.md)

- All sysfs reads go through `crate::sysfs::reader`. A missing path returns `None` or empty and never panics.
- `#![warn(missing_docs)]` together with `clippy -D warnings` turns every undocumented `pub` item into an error. `#![deny(unsafe_code)]` applies crate-wide. `watch.rs` re-allows unsafe locally, and `resume.rs` must do the same for `clock_gettime`.
- MSRV 1.85 on edition 2021: no let-chains (`if let … && …`). Check every lock change with `cargo +1.85 build --locked --all-features`.
- Devices5 is frozen: never edit `tests/dbus_interface.rs` or a Devices5 doc comment, and never add to `DEVICES5_PROPERTY_KEYS`.
- Recipe for a new verdict family: one producer fn, one `PRODUCERS` line, and `verdict:<family>` in `FEATURES`.
- Any change to CLI, CLI JSON or model output lands as a reviewed golden diff in the same commit. Phase 8 should produce **no** golden diff.
- Run `scripts/dbus-smoke.sh` after any change to `src/dbus/` or `usbeehived`.
- Release gate (all nine lines in AGENTS.md "Release"). Both `cargo doc` lines catch public docs that link private items, such as a pub doc linking into the private `group` module.
- From the user's CLAUDE.md: US spelling, conventional commits, path-scoped `git commit -- <paths>`, and no human-pace estimates in plans.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Reading `port/over_current_count` | sysfs backend (`src/sysfs/usb.rs`) | — | The rule that every read goes through `reader` |
| uevent property capture (`OVER_CURRENT_*`) | watch layer (`src/watch.rs`) | daemon (`usbeehived.rs` channel) | Only `watch` sees `udev::Event`s |
| Fault baselines and deltas | pure model (`src/fault.rs`), held by `DeviceManager` | `State` (resume flag, notes) | Pure and testable without a bus; the CLI never enables it |
| Resume detection | `src/resume.rs` (watch feature) | `State::refresh` | Needs `libc` and clocks; daemon only |
| `fault` verdict | `src/verdict.rs` producer | `v6/kernel.rs` keys | Existing family recipe |
| Grouping and pairing | `src/dbus/group.rs` (pure) | `emit::plan_v6_view` | Devices6 signal planning only; Devices5 untouched |
| Re-enumeration diff | `src/sysfs/manager.rs` `Snapshot::diff` | — | `SnapshotDiff` is the one diff channel |

## Standard Stack

No new dependency. Everything uses crates already in `Cargo.lock`.

| Library | Version (lock) | Used for | Source |
|---------|----------------|----------|--------|
| `udev` | 0.9.3 | `Event` derefs to `Device`; `property_value(&self, impl AsRef<OsStr>) -> Option<&OsStr>`; `event_type()` | [VERIFIED: Cargo.lock:864-865; ~/.cargo/registry udev-0.9.3/src/monitor.rs:300-325, device.rs:437] |
| `libc` | 0.2.186 | `clock_gettime`, `CLOCK_BOOTTIME` (= 7), `CLOCK_MONOTONIC` (= 1) | [VERIFIED: libc-0.2.186/src/unix/linux_like/mod.rs:413,419,1882] |
| `zbus` | (existing) | unchanged signal signature `ussa(ss)a{sv}` | [VERIFIED: tests/dbus_v6_interface.rs:200-206] |
| `std::sync::mpsc` | std | uevent note sink from `WatchConfig` into the daemon callback (`Sender` is `Clone + Debug`, so `WatchConfig`'s derives survive) | [ASSUMED] |

## Package Legitimacy Audit

No external packages are installed in this phase.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| (none) | — | — | — | — | — | — |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Kernel findings (verified)

**K-1: Attribute location.** The attribute is `<usb device>/port/over_current_count`, with the `port` link pointing to `<hub iface>/<hub>-portN`. This host shows `/sys/bus/usb/devices/1-1/port -> ../1-0:1.0/usb1-port1 : 0` and `5-2.1.2/port -> ../5-2.1:1.0/5-2.1-port2 : 0`. [VERIFIED: probe of the live `/sys` this session, kernel 7.0.0-44] The ABI document reads: `What: /sys/bus/usb/devices/.../<hub_interface>/port<X>/over_current_count` … "This file will contain an unsigned 32 bit value which wraps to 0 after its maximum is reached." [CITED: Documentation/ABI/testing/sysfs-bus-usb:203-212] `read_port_view` already joins `dev_path.join(&port_link)` (`src/sysfs/usb.rs:88-109`), so add one `reader::read_int(port_dir.join("over_current_count"))` there. [VERIFIED: src/sysfs/usb.rs:94]

**K-2: The uevent.** Verbatim from `drivers/usb/core/hub.c` (torvalds master):
```c
hub_dev = port_dev->dev.parent;
port_dev_path = kobject_get_path(&port_dev->dev.kobj, GFP_KERNEL);
envp[0] = kasprintf(GFP_KERNEL, "OVER_CURRENT_PORT=%s", port_dev_path);
envp[1] = kasprintf(GFP_KERNEL, "OVER_CURRENT_COUNT=%u", port_dev->over_current_count);
kobject_uevent_env(&hub_dev->kobj, KOBJ_CHANGE, envp);
```
[VERIFIED: hub.c:5730-5762]
- **ACTION:** `change`. **Device:** the hub **interface** (`1-0:1.0`, `1-1:1.0`), which is on the `usb` bus, so the existing `match_subsystem("usb")` already delivers it and it already triggers a debounced refresh.
- **`OVER_CURRENT_PORT`:** a kobject path (`/devices/pci…/usb1/1-0:1.0/usb1-port2`, with no `/sys` prefix, although the ABI doc shows one). Use only the basename.
- **`OVER_CURRENT_COUNT`:** the port's lifetime counter (the same value as the sysfs file), not a delta.

**K-3: Port naming.** `dev_set_name(&port_dev->dev, "%s-port%d", dev_name(&hub->hdev->dev), port1);` [VERIFIED: port.c:783-784] This gives `usb1-port2` → device `1-2`, `1-1-port3` → `1-1.3`, and `1-1.2-port3` → `1-1.2.3`. `UsbDevice.port_id` already stores this basename (`src/usb.rs:104-109`), so a present device can also be found by `port_id == basename`.

**K-4: The counter increments per change event, not per episode.** `if (portchange & USB_PORT_STAT_C_OVERCURRENT) { port_dev->over_current_count++; port_over_current_notify(port_dev); … hub_power_on(hub, true); …}` [VERIFIED: hub.c:5805-5818] Two consequences:
- The counter fires on the over-current change bit. Whether one physical episode counts once or twice (onset and clear) is [ASSUMED], so never put the number in prose.
- `hub_power_on` re-powers the port, so the device often disappears and re-enumerates. This is why baselines must survive absence (Pitfall 3).

## Architecture Patterns

### System Architecture Diagram

```
kernel uevent (usb/typec)  ──► udev netlink ──► Watcher::drain_* ──► OverCurrentNote ──mpsc──┐
                                                    │ (any event)                              │
                                                    ▼                                          ▼
                                          Debounce (1.5 s, cap 5 s) ──► daemon callback ── state.note_over_current(notes)
                                                                                 │
                                                                                 ▼
                         State::refresh: ResumeDetector.sample(BOOTTIME, MONOTONIC) → resumed
                                      │
                                      ▼
                         DeviceManager::refresh(resumed, notes)
                           sysfs read (UsbDevice.over_current_count, dev_num, partner.usb_name)
                           → build_summaries → FaultTracker.observe → summary.fault
                                      │
                                      ▼
                         Snapshot::diff → SnapshotDiff {added, removed, state_changed, reenumerated, verdict_*}
                                      │
                  ┌───────────────────┴───────────────────┐
                  ▼                                       ▼
            plan_v5 (unchanged, per id)          plan_v6_view
                                                   group.rs: entry_parents → group per kind
                                                   pair removed/added (+ reenumerated) → reconnected
                                                   resume → reason resume, notable false
                                                   VerdictChanged (Fault cleared suppressed)
                                                          │
                                                          ▼
                                                 emit::send (DevicesChanged, VerdictChanged)
```

### New and changed files

```
src/dbus/group.rs     # NEW pure: entry_parents, group_ids, pair_groups, location_key
src/fault.rs          # NEW pure, always compiled: FaultHint, FaultTracker, OverCurrentNote, port_name_to_bus_port
src/resume.rs         # NEW (watch): ResumeDetector (pure observe) + clock sampling (local allow(unsafe_code))
tests/live_events.rs  # NEW (#![cfg(feature = "dbus")])
src/sysfs/manager.rs  # SnapshotDiff.reenumerated, diff, has_generation_events/is_empty; DeviceManager tracker hook
src/sysfs/usb.rs      # read over_current_count in read_port_view
src/usb.rs            # UsbDevice.over_current_count
src/summary/mod.rs    # DeviceSummary.fault (+ usb.rs:584, typec.rs:68 constructors)
src/verdict.rs        # fault producer + PRODUCERS line + Family::Fault doc line
src/dbus/v6/kernel.rs # over_current_count (USB), reenumeration_count (typec)
src/dbus/v6.rs        # FEATURES "verdict:fault" + exact-list unit test
src/dbus/emit.rs      # plan_v6_view rewrite, V6View.resumed, Signal::DevicesChanged doc
src/dbus/state.rs     # resumed, resume detector, note_over_current, enable tracking in new()
src/watch.rs          # note capture in drain, WatchConfig sink field, doctest literal
src/bin/usbeehived.rs # DAEMON_DEBOUNCE 1500 ms, channel, drain notes before refresh
src/lib.rs, src/dbus/mod.rs  # mod lines + docs
```

### Pattern 1: Group per kind (upstream rule, Linux parents)

This is how upstream `USBDeviceChangeGrouper.group` works [VERIFIED: whatcable origin/main Sources/WhatCableNotifications/USBDeviceChangeGrouper.swift]:
- It walks the parent chain through **all** devices of the snapshot, so it skips unchanged ancestors.
- It stops at a location that has no device.
- The group root is the **topmost** changed ancestor.
- Adds are grouped over `current`, removals over `previous`.

```rust
// Source: port of USBDeviceChangeGrouper.group; parents from entry_parents (D-02)
fn group_root<'a>(id: &'a str, changed: &HashSet<&str>, parent: &HashMap<&'a str, &'a str>) -> &'a str {
    let mut root = id;
    let mut cur = id;
    // Bounded by the number of entries: a parent cycle can never loop forever.
    for _ in 0..parent.len() + 1 {
        let Some(p) = parent.get(cur).copied() else { break };
        if changed.contains(p) { root = p; }
        cur = p;
    }
    root
}
```

The `entry_parents(summaries)` links, each built only to an entry **present in the same summary list**:
1. **USB bus chain:** `UsbDevice::parent_bus_port()` (`src/usb.rs:415-426`, returns `usb<N>` under a root hub). Root hubs are not entries (`build_summaries` skips `is_root_hub`, `manager.rs:500-503`), so a device directly under `usbN` has no USB parent.
2. **Type-C:** for each port with `partner.usb_name` non-empty, `usb:<usb_name>` gets the parent `typec:<port_name>`. Ids use `port_name`, giving `"typec:port0"`. [VERIFIED: src/summary/mod.rs:244-252, `format!("typec:{}", p.port_name)` / `format!("usb:{}", d.bus_port)`]
3. **Companion (required for SC1, see Pitfall 1):** a device X whose `port_peer_id` equals the `port_id` of another present device Y hangs under Y when Y is the SuperSpeed half (`speed >= 5000`) and X is not. This makes a USB 3 dock one group.

Snapshot order: Type-C ports come first, then USB devices sorted by `bus_port` string (`src/sysfs/usb.rs` `enumerate_in` sorts entries by name), so a hub always precedes its children. "Root first, then snapshot order" therefore needs no extra sort.

### Pattern 2: Reconnected sources

There are two sources:
- **(a) `diff.reenumerated`.** These are same-id entries with a changed `(bus_num, dev_num)`. Group them over `current`. A group whose members' headlines all match the prior headline becomes one `reconnected` with `previous_ids == member ids`. An id whose headline changed becomes `changed` (D-07).
- **(b) Removed and added groups with different ids.** These pair by root headline, root location key and a one-to-one member match. This is the Thunderbolt dock xHCI that returns on a new bus.

Exclude every id that went into a `reconnected` event from the `removed`, `added` and `changed` events of the same refresh, so each group is reported once.

### Pattern 3: Thread the resume flag through `V6View`

`V6View` is private (`emit.rs:148-154`). Add `resumed: bool`, set from `state.resumed` in `plan_v6` (`emit.rs:165-177`). `reason` becomes `"resume"` for every event, and `notable` is false. Origin reasons today, verbatim: `Origin::Hotplug => "hotplug", Origin::Timer => "state_change", Origin::Method => "refresh"`, and for change `Origin::Hotplug | Origin::Timer => "state_change", Origin::Method => "refresh"`. [VERIFIED: src/dbus/emit.rs:130-144]

### Pattern 4: FaultTracker keyed by location, not by entry presence

```rust
// Source: inferred from D-08..D-10 plus upstream SessionDelta (clamped rise, nil baseline = 0)
pub struct FaultTracker {
    oc: HashMap<String /* bus_port */, OcState { baseline: u32, accumulated: u32 }>,
    // per Type-C port connection (reset on partner attach/detach)
    sessions: HashMap<String /* typec port_name */, Session {
        seen: HashMap<String /* bus_port */, (u32 bus, u32 dev, u16 vid, u16 pid)>,
        counts: HashMap<String /* bus_port */, u32>,
    }>,
    notes: Vec<OverCurrentNote>,
}
```

Rules:
- Over-current: `accumulated += now.saturating_sub(baseline)`, then `baseline = now`. A counter drop (wrap or hub reset) sets `baseline = now` and **keeps** `accumulated`. A uevent note sets `accumulated = max(accumulated, note.count.saturating_sub(baseline) + already-counted)`. In practice, apply notes by moving them through the same baseline.
- Resume rebases baselines and devnum records **without touching `accumulated` or `counts`**.
- Drop a location's over-current state when its parent hub leaves the snapshot, or when a device with a different `vid:pid` appears there.
- Re-enumeration counts only when the `vid:pid` is unchanged (Pitfall 8).

### Pattern 5: The `fault` producer (template: `hub_power`, `verdict.rs:492-530`)

`PRODUCERS` today, verbatim: `const PRODUCERS: &[fn(&DeviceSummary) -> Option<VerdictRef>] = &[charging, data_rate, hub_power];` [VERIFIED: src/verdict.rs:390] Add `fault`. When a summary carries no fault, or both counts are 0, the producer returns `None`. The facts are `("over_current_count", FactValue::UInt(n))` or `("reenumeration_count", FactValue::UInt(n))`.

### Pattern 6: Resume detector, pure core plus a thin clock read

```rust
// Source: clock_gettime(2): CLOCK_BOOTTIME "identical to CLOCK_MONOTONIC, except it also includes any time that the system is suspended" [CITED: man7.org clock_gettime(2)]
pub struct ResumeDetector { last: Option<(Duration, Duration)>, until_mono: Option<Duration> }
impl ResumeDetector {
    /// `boot`, `mono` from CLOCK_BOOTTIME / CLOCK_MONOTONIC. Returns `true` while resumed.
    pub fn observe(&mut self, boot: Duration, mono: Duration) -> bool {
        if let Some((b0, m0)) = self.last {
            let gap = boot.saturating_sub(b0).saturating_sub(mono.saturating_sub(m0));
            if gap > Duration::from_secs(3) { self.until_mono = Some(mono + Duration::from_secs(10)); }
        }
        self.last = Some((boot, mono));
        self.until_mono.is_some_and(|u| mono <= u)
    }
}
#[allow(unsafe_code)]
pub fn sample() -> (Duration, Duration) { /* two libc::clock_gettime calls into libc::timespec */ }
```

`State::refresh` must be testable without real clocks. Add `pub fn refresh_at(&mut self, clocks: (Duration, Duration)) -> SnapshotDiff`, marked `#[doc(hidden)]` or documented. `refresh()` calls it with `resume::sample()`. `tests/live_events.rs` uses `refresh_at` to simulate a 60 s BOOTTIME gap.

## Struct-literal inventory (what a new field breaks)

These are the literals without a `..` base, found by a brace-matching scan of `src/`, `tests/` and `examples/` this session:

| Type | Breaking literals | Notes |
|---|---|---|
| `UsbDevice` (+ `over_current_count`) | `src/sysfs/usb.rs:179` only | The other 128 literals use `..Default::default()`. Public type without `#[non_exhaustive]`, so this is a semver break for downstream literals (0.13.0, note in CHANGELOG) |
| `WatchConfig` (+ note sink) | `src/watch.rs:315` (Default), `src/watch.rs:379` (**rustdoc `no_run` doctest, still compiled**), `src/bin/usbeehived.rs:156` | `watch.rs:60` and `:348` use `..`. Public, so a semver break as well |
| `SnapshotDiff` (+ `reenumerated`) | `src/sysfs/manager.rs:271` (inside `diff`) | Test literals in `emit.rs` and `state.rs` use `..Default::default()` |
| `DeviceSummary` (+ `fault`) | `src/summary/usb.rs:584`, `src/summary/typec.rs:68` | Every test builds through `from_usb_device` / `from_typec_port` |
| `V6View` (+ `resumed`) | `src/dbus/emit.rs:167` (`plan_v6`), `src/dbus/emit.rs:812` (test `plan()`) | Private |
| `State` (+ `resumed`, detector) | `src/dbus/state.rs:42` only | Every caller uses `State::new` (v5.rs:568, 696; usbeehived.rs:117; tests/dbus_v6_interface.rs:141; tests/dbus_interface.rs:23) |
| `DeviceManager` (+ tracker) | `src/sysfs/manager.rs:403` (`with_sysfs`) | Derives `Debug, Default`, so `FaultTracker` needs both |

Serialization: `UsbDevice` is serialized into the `model.json` goldens (e.g. `dock_companion_only.model.json:190-197` shows `"ports_used": null`). Give `over_current_count` the attribute `#[serde(skip_serializing_if = "Option::is_none")]` (or `skip`). No fixture writes the file, so the goldens stay byte-identical. CLI `--json` does not include `usb_device`, so it is unaffected. `--capture-sysfs` copies every regular file except a strip list (`capture.rs:73-79`), so captures carry the counter and replay consistently.

## Impact on existing tests (`plan_v6_view`, `FEATURES`)

- **`emit.rs` v6 unit tests (lines 841-980):** every fixture group has one member (`usb:3-3` under `usb3`, `usb:1-1` under `usb1`, Type-C ports without `usb_name`), so the planned signals stay identical. Only the test helper `plan()` needs `resumed: false`. Keep these tests unmodified as regression guards for the "group of one" case.
- **`tests/dbus_v6_interface.rs:430-474` (`plan_v6_over_a_real_refresh…`):** verdict-only diff, so it is unaffected.
- **Two exact `FEATURES` lists must both gain `"verdict:fault"`:** `src/dbus/v6.rs:436-451` and `tests/dbus_v6_interface.rs:1093-1107`. Insert it before `"verdict:hub_power"` to keep `Family::ALL` order (`…, Fault, HubPower`, `verdict.rs:55-64`). `FEATURES` today, verbatim: `"identity", "link", "topology", "power", "typec", "cable", "trust", "kernel", "verdicts", "verdict:charging", "verdict:data_rate", "verdict:hub_power"` [VERIFIED: src/dbus/v6.rs:130-143]. Phases 4-7 append here too; rebase at merge.
- **`v6/kernel.rs:97-101`:** this test asserts a default `TypeCPort` (no partner) has no `kernel` section. That stays true if `reenumeration_count` needs a partner plus a `fault` hint.
- **Devices6 introspection pin `DEVICES6_INTROSPECTION` (`tests/dbus_v6_interface.rs` ~600-700):** it includes the rendered doc comment `A group of entries was added, removed or changed.` Editing the `devices_changed` doc in `v6.rs:361` (for example to add "reconnected") requires updating the pin in the same commit. Leaving it alone is also acceptable.
- **`tests/dbus_interface.rs` (frozen) uses `State::new`, which now enables tracking.** It stays green because Devices5 reads no `fault` and no kernel section, and fixtures have no counter file.
- **`watch::tests::watch_config_defaults`:** the default stays 500 ms (only `DAEMON_DEBOUNCE` changes), so it is untouched.

## Don't Hand-Roll

| Problem | Don't build | Use instead | Why |
|---|---|---|---|
| Reading uevent properties | netlink parsing | `udev::Event` → `property_value("OVER_CURRENT_PORT")` | Already the watch dependency |
| Port → device mapping | a sysfs walk at event time | pure basename parse (K-3) plus `UsbDevice.port_id` | The device may already be gone when the event is read |
| Suspend detection | logind D-Bus, `/proc/uptime` | `clock_gettime(CLOCK_BOOTTIME)` vs `clock_gettime(CLOCK_MONOTONIC)` | Deferred by CONTEXT; no new dependency |
| Monotonic side of the detector | `std::time::Instant` | explicit `CLOCK_MONOTONIC` | Rust documents suspend behavior of `Instant` as unspecified and version-dependent [CITED: doc.rust-lang.org/std/time/struct.Instant.html] |

## Common Pitfalls

### Pitfall 1: A USB 3 dock is two trees, so SC1 fails
**What goes wrong:** the SuperSpeed hub (`2-1`) and its USB 2 companion hub (`1-1`) sit on different buses, and both are roots after `parent_bus_port`. The result is two `added` events per dock.
**How to avoid:** add the companion link in `entry_parents` (Pattern 1, link 3). `topology.rs:15-22` says the peer link is "fact only, never a culprit". Grouping names no culprit, so using it here is consistent.
**Test:** `tests/live_events.rs` dock fixture with both halves, using `write_hub_port` and `link_port_peer` from `tests/fixture_builder.rs:163-209`.

### Pitfall 2: `OVER_CURRENT_COUNT` is absolute (D-09 wording)
**What goes wrong:** `max(sysfs delta, uevent count)` reports a lifetime count, which might include another device's history.
**How to avoid:** subtract the same baseline before taking the max. With no baseline for the location yet, a note only marks "at least one since the note", or is dropped. Choose explicitly and test it.

### Pitfall 3: Evidence lost when the device disappears
**What goes wrong:** an over-current power-cycles the port (K-4), and a link drop can take longer than one refresh to re-enumerate. If baselines live on the entry, the re-added device is primed fresh and nothing is raised.
**How to avoid:** keep over-current state per location while the parent hub exists. Keep re-enumeration state per Type-C partner connection (Pattern 4).

### Pitfall 4: `has_generation_events` versus a suppressed Fault `cleared`
**What goes wrong:** a `fault` verdict that disappears from a still-present Type-C entry (partner detach) lands in `diff.verdict_cleared`. If `plan_v6` only drops the signal, `Generation` still increments with nothing emitted, which breaks spec 2.3 (it increments "only on a refresh that emits at least one of the two signals"). In practice the partner detach also emits a `changed`, so this is an edge case.
**How to avoid:** leave `Family::Fault` out of `verdict_cleared` in `Snapshot::diff`, or out of `has_generation_events`. Keep `advance_since` removing the stale `since` entry.

### Pitfall 5: Double reporting of paired ids
**What goes wrong:** an id in a `reconnected` group can also be in `state_changed` (fingerprint moved) or in `removed`/`added` (bus-changed pair), and gets reported twice.
**How to avoid:** collect a `consumed: HashSet<id>` while planning `reconnected`, and filter the other kinds against it.

### Pitfall 6: Bus-changed pairs re-raise verdicts
**What goes wrong:** `Snapshot::diff` lists every verdict of a new id as `raised`. For a Thunderbolt dock returning on a new bus, a `data_rate` warning would toast again, against spec 12(c) ("a `reconnected` entry is compared with its previous self").
**How to avoid:** in `plan_v6_view`, drop `raised` for a paired new id when the previous id carried the same `(family, code, severity)`. Same-id re-enumeration needs nothing.

### Pitfall 7: "Raised only" broken by rebasing
**What goes wrong:** a counter drop, a resume rebase or the next refresh resets the delta to 0. The verdict vanishes, and because `cleared` is suppressed for `fault`, it vanishes silently.
**How to avoid:** rebase moves `baseline` and never `accumulated`. Test: raise, then rebase, then the verdict is still present.

### Pitfall 8: A user replug inside a dock counts as `reenumerated`
**What goes wrong:** the partner stays attached, the user swaps or replugs a stick in the dock, and a new devnum appears at the same location. Upstream learned this the hard way: a user unplug and a fault are "electrically identical" [CITED: whatcable ConnectionDiagnostic.swift, `ConnectionCounters.plugEvents` doc]. Upstream sets its bar at 4 events.
**How to avoid:** count only when the same `vid:pid` (and headline) returns. Keep `notice` severity, which never toasts (consumer spec: toasts only on `warning`). Use the hedged wording ("the connection was re-established during this session"). Whether one re-enumeration is enough is an open question for UAT.

### Pitfall 9: Debounce versus resume window
**What goes wrong:** the post-resume burst is capped at 5 s max latency, so it spans at most two refreshes inside the 10 s window. Thunderbolt docks can take longer than 10 s to come back after wake [ASSUMED], which would make late arrivals look like faults or `notable` adds.
**How to avoid:** record it as UAT item D-16 and keep the 10 s window a named const.

### Pitfall 10: Type-C to USB linkage is often missing
**What goes wrong:** `partner.usb_name` comes from the partner's USB child directory (`src/sysfs/typec.rs:173`, `partner_usb_name`). This host has no `/sys/class/typec`, so that could not be checked here. On hardware without the link, `reenumerated` never fires. That is a safe failure (it never raises), but the link is also the anchor of D-10.
**How to avoid:** record it as a UAT item. Never fall back to guessing the partner by bus.

### Pitfall 11: Notes from a no-device port
**What goes wrong:** an over-current on an empty port, or on a device that never returns, has no entry to land on.
**How to avoid:** keep the note in the tracker per location until the parent hub leaves. Drop it on resume (D-13). Bound the note list, for example to the last note per location, so a flood cannot grow memory.

### Pitfall 12: Public docs and private links, missing docs
New `pub` items in `fault.rs` and `resume.rs` need doc comments (clippy `-D warnings` together with `warn(missing_docs)`). `group.rs` can stay private (`mod group;`). Never intra-doc-link into it from a public item, or the rustdoc gate fails.

## Code Examples

### Port name → bus_port (pure, `fault.rs`)
```rust
// Source: kernel port.c:783 "%s-port%d" with dev_name(hub) (K-3)
pub fn port_name_to_bus_port(path_or_name: &str) -> Option<String> {
    let name = path_or_name.rsplit('/').next()?;
    let (hub, n) = name.rsplit_once("-port")?;
    let n: u32 = n.parse().ok()?;
    if hub.is_empty() { return None; }
    match hub.strip_prefix("usb") {
        Some(bus) if !bus.is_empty() && bus.bytes().all(|b| b.is_ascii_digit()) => Some(format!("{bus}-{n}")),
        Some(_) => None,
        None => Some(format!("{hub}.{n}")),
    }
}
```

### Capturing notes during drain (`watch.rs`)
```rust
// Source: udev 0.9.3 monitor.rs (SocketIter yields Event; Event: Deref<Target = Device>)
pub fn drain_notes(&mut self) -> (usize, Vec<crate::fault::OverCurrentNote>) {
    let mut n = 0;
    let mut notes = Vec::new();
    for ev in self.socket.iter() {
        n += 1;
        let port = ev.property_value("OVER_CURRENT_PORT").and_then(|v| v.to_str());
        let count = ev.property_value("OVER_CURRENT_COUNT").and_then(|v| v.to_str()?.parse::<u32>().ok());
        if let (Some(p), Some(c)) = (port, count) {
            if let Some(note) = crate::fault::OverCurrentNote::from_uevent(p, c) { notes.push(note); }
        }
    }
    (n, notes)
}
```
Keep `drain()` (public, returns `usize`) as a wrapper. `run_loop_with` calls `drain_notes` and sends into `config` (for example `over_current: Option<std::sync::mpsc::Sender<OverCurrentNote>>`).

### Daemon constants today (to change)
`const DAEMON_SUBSYSTEMS: &[&str] = &["usb", "typec"];`, `const DAEMON_DEBOUNCE: Duration = Duration::from_millis(500);`, `const DAEMON_MAX_LATENCY: Duration = Duration::from_secs(5);` [VERIFIED: src/bin/usbeehived.rs:49-55]. Only `DAEMON_DEBOUNCE` changes, to `Duration::from_millis(1500)`. Phases 6 and 7 append to `DAEMON_SUBSYSTEMS`.

### `has_generation_events` today
```rust
!self.added.is_empty() || !self.removed.is_empty() || !self.state_changed.is_empty()
    || !self.verdict_raised.is_empty() || !self.verdict_updated.is_empty() || !self.verdict_cleared.is_empty()
```
[VERIFIED: src/sysfs/manager.rs:123-130] Add `|| !self.reenumerated.is_empty()` (D-06). Also add it to `is_empty` (`manager.rs:104-115`); nothing outside tests consumes `is_empty`.

### Kernel section builder today
`let dev = s.usb_device.as_ref()?;` … `put(&mut map, "quirks", quirks); Some(("kernel", map))` [VERIFIED: src/dbus/v6/kernel.rs:15-29]. Restructure it into a USB branch (quirks, plus `over_current_count` from `s.fault` when `Some`) and a Type-C branch (`reenumeration_count` only when the partner is present and `s.fault` is `Some`). Return `None` when the map would be empty: spec 2.2 never publishes an empty section.

## State of the Art

| Old | New | Impact |
|---|---|---|
| One `DevicesChanged` per id (Phase 3 skeleton, spec 8.2) | One per group, plus `reconnected` and `previous_ids` | Clients already treat members as a list (spec 8.2: "Clients written against the skeleton keep working") |
| 500 ms daemon debounce | 1500 ms | Devices5 signals arrive up to about 1 s later (spec section 9 ledger row "Debounce") |
| `SchemaVersion` | stays `1` | All of it ships in 0.13.0 (spec 2.3: one increment per released daemon) |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | `mpsc::Sender` in `WatchConfig` is the right sink shape | Standard Stack | Low; any `Clone + Debug` sink works |
| A2 | `C_OVERCURRENT` fires on onset and on clear, so one episode can count as 2 | K-4 | Low; the wording never quotes the number |
| A3 | `CLOCK_MONOTONIC` stops across s2idle and deep sleep while `CLOCK_BOOTTIME` runs (could not be falsified: no suspend this session; the host's BOOTTIME−MONOTONIC was −2 µs) | Pattern 6 | Medium; if wrong, SC4 fails. UAT D-16 |
| A4 | Thunderbolt docks finish re-enumerating within 10 s of wake | Pitfall 9 | Medium; late devices read as non-resume. UAT |
| A5 | `partner.usb_name` is populated on UCSI laptops | Pitfall 10 | Medium; `reenumerated` never fires (fail-safe) |
| A6 | Requiring the same `vid:pid` for a re-enumeration matches the spec's intent ("a new device number at the same location") | Pitfall 8 | Low; it narrows false positives only |
| A7 | The companion-peer link is an acceptable `entry_parents` link under D-02 | Pitfall 1 | Low; D-02 explicitly invites links |

## Open Questions

1. **Does one re-enumeration raise `reenumerated`, or two (upstream's bar is about 2 reconnects)?**
   - What we know: SC3 and spec 7.2 say "a re-enumeration". Severity is `notice`, so no toast.
   - Recommendation: raise on 1, as the spec says. Revisit after UAT.
2. **A re-enumerated id whose name changed: `changed` (D-07) or `removed` + `added`?**
   - What we know: D-07 locks `changed`, which is never notable, so a swapped device does not toast.
   - Recommendation: keep D-07. Record it as UAT feedback.
3. **What does a note for a location with no baseline mean?**
   - Recommendation: create the baseline from `count − 1` (one over-current certainly happened). Apply it only if a device with the same `vid:pid` appears within the same hub lifetime. Otherwise drop it. Planner's choice; test it either way.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo / rustc stable | build, tests | ✓ | cargo 1.99.1 | — |
| rustc 1.85 toolchain | MSRV gate | ✓ | 1.85 installed | — |
| libudev | `watch` / `dbus` builds | ✓ | pkg-config 259 | — |
| dbus-run-session, gdbus | `scripts/dbus-smoke.sh` | ✓ | /usr/bin | — |
| `/sys/class/typec` | real Type-C checks | ✗ on this host | — | fixtures; hardware UAT (D-16) |
| over-current, suspend hardware events | SC3/SC4 on hardware | ✗ (not reproducible here) | — | pure tests plus `refresh_at`; UAT |

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | `cargo test` (libtest), fixtures via `tests/fixture_builder.rs` |
| Config file | none (`Cargo.toml` features) |
| Quick run command | `cargo test --no-default-features --features dbus --lib -- group fault resume emit kernel verdict` |
| Full suite command | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus` |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| LIVE-01 | Dock (SS + USB 2 halves plus children) adds as one group rooted at the dock | integration | `cargo test --no-default-features --features dbus --test live_events` | ❌ Wave 0/3 |
| LIVE-01 | Same-id devnum bump → one `reconnected`, `previous_ids == members` | unit + integration | `… --lib dbus::group` / `--test live_events` | ❌ |
| LIVE-01 | Bus-changed pair → `reconnected` with different `previous_ids` | unit | `… --lib dbus::group` | ❌ |
| LIVE-01 | Devices5 plan unchanged (per id) | existing | `cargo test --no-default-features --features dbus --test dbus_interface` | ✅ |
| LIVE-01 | Debounce 1500 ms | unit (const) | `… --bin usbeehived` | ❌ (add a const assert) |
| LIVE-02 | Port-name mapping, delta, rebase, counter drop | unit | `… --lib fault` | ❌ |
| LIVE-02 | Producer wording hedged, remedy-free, no "dropped" | unit | `… --lib verdict` (reuse `assert_remedy_free`) | ❌ |
| LIVE-02 | Fault raised under a partner; nothing without tracking (plain `DeviceManager`) | integration | `--test live_events` | ❌ |
| LIVE-02 | No fault, reason `resume` after a simulated 60 s BOOTTIME gap | unit + integration | `… --lib resume`, `--test live_events` | ❌ |
| LIVE-02 | Goldens unchanged | existing | `cargo test --test golden` | ✅ |

### Sampling Rate
- **Per task commit:** the module's `--lib` filter above.
- **Per plan:** the three full suites, plus `cargo clippy --all-targets --all-features -- -D warnings`.
- **Phase gate:** the full AGENTS.md release gate plus `scripts/dbus-smoke.sh`.

### Wave 0 Gaps
- [ ] `tests/live_events.rs`: needs a dock fixture helper that writes SS and USB 2 hubs, peer links, `devnum` (`UsbDeviceFixture` already writes `busnum`/`devnum`, `fixture_builder.rs:105-106`), and a typec partner with a `usb_name` child dir.
- [ ] A fixture helper to write `over_current_count` into a port dir (one line; `write_hub_port` returns the dir).

## Security Domain

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V5 Input Validation | yes | Strict parse of `OVER_CURRENT_PORT` (basename, `-port<u32>`, `usb<digits>`) and `OVER_CURRENT_COUNT` (`u32::from_str`); reject anything else |
| V2/V3/V4/V6 | no | Session-bus daemon, no auth or crypto in scope |

| Pattern | STRIDE | Mitigation |
|---------|--------|-----------|
| uevent flood grows the note queue | DoS | Coalesce to the last note per location; drain every refresh |
| Signal storm from a flapping dock | DoS | Grouping plus the 1.5 s debounce and 5 s cap (spec T-02-04 bound) |
| Raw kernel strings on the wire | Tampering/Info | Only numeric facts and fixed tokens are published; headlines already flow as today |

## Recommended plan split

| Wave | Plan | Files (owned / shared) | Depends |
|---|---|---|---|
| 1 | 08-01 Grouping core: `group.rs` (entry_parents with typec and companion links, group, pair, location key) + `SnapshotDiff.reenumerated` | `src/dbus/group.rs`, `src/dbus/mod.rs`; `src/sysfs/manager.rs` (diff region) | — |
| 1 | 08-02 Fault and resume cores: `fault.rs` (tracker, notes, port parser), `resume.rs`, `UsbDevice.over_current_count` + sysfs read, `DeviceSummary.fault` | `src/fault.rs`, `src/resume.rs`, `src/lib.rs`, `src/usb.rs`, `src/sysfs/usb.rs`, `src/summary/{mod,usb,typec}.rs` | — |
| 2 | 08-03 Verdict and wire: `fault` producer, `PRODUCERS`, `FEATURES` + both exact lists, kernel keys, `DeviceManager` tracker hook (`enable_fault_tracking`, refresh inputs) | `src/verdict.rs`, `src/dbus/v6.rs`, `src/dbus/v6/kernel.rs`, `tests/dbus_v6_interface.rs` (features list), `src/sysfs/manager.rs` (DeviceManager region) | 08-02 |
| 2 | 08-04 `plan_v6_view` rewrite: grouping, reconnected, consumed set, resume reason/notable, Fault-cleared suppression (with the Pitfall 4 choice), bus-pair verdict suppression | `src/dbus/emit.rs` | 08-01 |
| 3 | 08-05 Daemon wiring and end-to-end: `watch.rs` notes + `WatchConfig` sink + doctest, `state.rs` (resumed, detector, `refresh_at`, `note_over_current`, tracking on), `usbeehived.rs` (1500 ms, channel), `tests/live_events.rs`, docs (CHANGELOG, README, AGENTS.md layout/key files, `dbus/mod.rs`), smoke script, full gate | as listed | 08-03, 08-04 |

Both 08-01 and 08-03 edit `src/sysfs/manager.rs`, in different regions. With `use_worktrees: false`, Wave 1 plans share one tree, so run 08-01 and 08-02 sequentially, or keep 08-01's edit to the `SnapshotDiff` region only.

## Sources

### Primary (HIGH confidence)
- Codebase, read this session: `src/dbus/emit.rs`, `src/dbus/state.rs`, `src/watch.rs`, `src/bin/usbeehived.rs`, `src/sysfs/manager.rs`, `src/sysfs/usb.rs`, `src/usb.rs`, `src/verdict.rs`, `src/dbus/v6.rs`, `src/dbus/v6/kernel.rs`, `src/topology.rs`, `src/typec.rs`, `src/summary/mod.rs`, `tests/dbus_v6_interface.rs`, `tests/fixture_builder.rs`
- Linux `drivers/usb/core/hub.c` (port_over_current_notify, port_event), `drivers/usb/core/port.c` (naming, attribute), `Documentation/ABI/testing/sysfs-bus-usb` (torvalds master, fetched this session)
- Live `/sys` on this host (kernel 7.0.0-44): `port/over_current_count` present and reading `0`
- `udev` 0.9.3 and `libc` 0.2.186 sources in `~/.cargo/registry`
- Upstream WhatCable `origin/main`: `USBDeviceChangeGrouper.swift`, `ConnectionFaultTracker.swift`, `ConnectionDiagnostic.swift`

### Secondary (MEDIUM confidence)
- doc.rust-lang.org `std::time::Instant` (CLOCK_MONOTONIC; suspend behavior unspecified)
- clock_gettime(2) semantics of CLOCK_BOOTTIME [CITED from the man page, not fetched]

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH. No new dependency; APIs read from the vendored sources.
- Architecture and code impact: HIGH. Every literal and test was located by scan.
- Kernel and uevent shape: HIGH (source plus live sysfs). Suspend semantics: MEDIUM (UAT).
- Pitfalls: HIGH for 1-7 and 12 (derived from code and kernel); MEDIUM for 8-11 (hardware behavior).

**Research date:** 2026-12-07
**Valid until:** 2027-01-06 (stable domain; recheck if Phases 4-7 reshape `manager.rs` or `FEATURES` before this merges)
