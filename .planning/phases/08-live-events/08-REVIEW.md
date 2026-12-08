---
phase: 08-live-events
reviewed: 2026-12-07T00:00:00Z
depth: standard
files_reviewed: 22
files_reviewed_list:
  - scripts/dbus-smoke.sh
  - src/bin/usbeehived.rs
  - src/dbus/emit.rs
  - src/dbus/group.rs
  - src/dbus/mod.rs
  - src/dbus/state.rs
  - src/dbus/v6.rs
  - src/dbus/v6/kernel.rs
  - src/fault.rs
  - src/lib.rs
  - src/resume.rs
  - src/summary/mod.rs
  - src/summary/typec.rs
  - src/summary/usb.rs
  - src/sysfs/manager.rs
  - src/sysfs/usb.rs
  - src/usb.rs
  - src/verdict.rs
  - src/watch.rs
  - tests/dbus_v6_interface.rs
  - tests/live_events.rs
  - tests/usb_enumeration.rs
findings:
  critical: 0
  warning: 6
  info: 5
  total: 11
  necessity: 1
status: issues_found
---

# Phase 8: Code Review Report

**Reviewed:** 2026-12-07
**Depth:** standard
**Files Reviewed:** 22
**Status:** issues_found

## Summary

I reviewed the phase 8 diff (`ac5b8a2..HEAD`): grouping and pairing (`group.rs`, `emit.rs` `plan_v6_view`), the fault tracker and uevent parsing (`fault.rs`, `watch.rs`), the clock code (`resume.rs`), state and daemon wiring, the verdict producer and the kernel section.

What holds up:
- Nothing in the code under review can panic or overflow. Every index is bounded, every counter saturates, and the parent walks are capped at `parents.len() + 1`.
- The uevent parsing is strict: digits only, at most 10 characters, a non-zero port and a UTF-8 check.
- The note channel never blocks.
- Devices5 signal planning is unchanged.
- The `fault` wording is hedged and never says "dropped".
- Devices6 emission order is `removed`, `reconnected`, `added`, `changed`, then `VerdictChanged`.

The defects are in the fault tracker's counting. A scratch probe against the real `FaultTracker` confirmed three of them:
- A stale or lower over-current note is counted twice: the count went from 1 to 2 with no new event.
- An over-current count survives an unplug forever on root ports. It comes back on a later replug of the same model, and a note at an empty port is adopted by whatever device is plugged in next.
- Re-enumeration tracking misses half of a USB 3 dock, and all of a partner that sits behind an internal hub.

Three further gaps:
- A deliberate Type-C replug inside one settle window raises `reenumerated`.
- The port's `reenumeration_count` multiplies one dock event by the number of devices in its tree.
- The bus-change pairing treats a bus that is merely idle as "gone".

Necessity rubric (`necessity-review.md`) was read and applied.

## Warnings

### WR-01: A stale over-current note rebases the baseline down, so the same event is counted twice

**File:** `src/fault.rs:159-166`, `src/fault.rs:245-253` (fed by `src/watch.rs` `forward_notes`, `src/bin/usbeehived.rs:184`)
**Issue:** Notes go through `OcState::reading`, which treats any count below the baseline as a counter drop and rebases to it. A note carries the kernel's lifetime counter at the time of its event, and it can arrive after the sysfs counter has already moved past it, for three reasons:
- udev delivers uevents late.
- The bounded channel drops the *newest* notes when it is full, so an older, lower count is the one that survives.
- A D-Bus `Refresh` reads sysfs without draining the channel.

When that happens, the note lowers the baseline, and the next sysfs reading counts the gap again. Probe: prime at 2, sysfs reads 3 (count 1), then `note(count: 2)` plus sysfs 3. The hint reads `over_current_count: Some(2)` although only one event happened.
**Fix:** A note may only raise the baseline, never lower it. Only a sysfs reading may rebase down:
```rust
for (loc, count) in notes {
    let st = self.over_current.entry(loc).or_default();
    match st.baseline {
        None => { st.baseline = Some(count.saturating_sub(1)); st.reading(count); }
        Some(b) if count > b => st.reading(count),
        Some(_) => {} // stale or duplicate note: already counted
    }
}
```

### WR-02: Over-current counts outlive the connection, so later devices inherit a `fault` `over_current` warning

**File:** `src/fault.rs:231-240`, `src/fault.rs:247-251`, `src/fault.rs:276-278`, `src/fault.rs:390-396`
**Issue:** A root-port location (`B-P`) is never forgotten (`parent_hub_present` returns `true`), and `accumulated` only resets when a *different* `vid:pid` is seen there. This breaks in two ways (probe output in brackets):
1. The device is unplugged, and the same model is plugged into that port hours later. It gets `over_current_count: Some(1)` again and a fresh `raised` warning, although this connection never saw an over-current. [`replug same model: Some(1)`]
2. A note arrives for an empty port (for example a shorted cable that never enumerates). It creates a state with `vid_pid: None`, and step (a) lets the next device to appear adopt it. A keyboard plugged in later carries the warning. [`innocent device: Some(1)`]

This contradicts the module doc ("since the connection was first seen") and the verdict detail text.
**Fix:**
- Track absence per location. Record the monotonic time (or observation index) at which a location was last present, and drop state that has been absent for longer than the vanish allowance D-19 needs (for example one observation, or a few seconds).
- Do not let a note-created state (`vid_pid == None`) be adopted unless a device appears at that location within the same allowance.

### WR-03: Re-enumeration tracking misses half of a USB 3 dock, and every partner behind an internal hub

**File:** `src/fault.rs:139-142`, `src/fault.rs:310-317`, `src/fault.rs:367-372`; root cause `src/sysfs/typec.rs:173-181`
**Issue:** Session membership is `tree_top(loc) == partner.usb_name`. This fails in two ways:
1. The kernel (`typec_partner_link_device`) links the partner to *both* the USB 2 and the USB 3 device. `partner_usb_name` sorts the links and keeps the first, usually the USB 2 half (`1-1` sorts before `2-1`). As a result, the SuperSpeed tree, where docks' NICs and storage live, is never counted. 08-06-SUMMARY assumes the opposite half is linked, so the "fail-safe under-count" it accepts is the larger half.
2. `partner_usb_name` returns hub chains verbatim (`2-2.1.4`, its own test). `tree_top` cuts at the first `.`, so a partner behind an internal hub never matches any location, and re-enumeration hints never fire.

`group.rs` already solves both cases with `top_of` and the companion link.
**Fix:**
- Match by prefix: `loc == usb_name || loc.starts_with(&format!("{usb_name}."))`.
- Make a session cover both halves: collect every bus-port link of the partner, or add the `port_peer_id` twin as `group::entry_parents` does, and match each device against all of the session's tree tops.

### WR-04: A partner re-attach inside one settle window is not detected, so a deliberate replug raises `reenumerated`

**File:** `src/fault.rs:299-308`, `src/fault.rs:319-326`
**Issue:** D-10 says "A partner (re)attach or detach resets that connection's counters". The tracker only sees the partner's presence at each observation. If the user unplugs and replugs a dock within one debounce window (1.5 s, stretched up to 5 s by the burst), the partner looks continuously attached. Every device then comes back with a new `devnum` and the same `vid:pid`, so each one counts, and a `fault` `reenumerated` notice is raised on every dock device and on the port for an intentional action.

The same happens when a device inside a still-attached dock is unplugged and replugged hours later: its `seen` record is kept indefinitely (Pitfall 8). 08-06-SUMMARY lists both as "accepted, confirm with user". They remain false fault notices.
**Fix:**
- Forward `typec` partner `add`/`remove` uevents (the `typec` subsystem is already watched) through the same note channel as a "partner epoch" note, and reset the session when one is seen.
- Count a re-enumeration only when the `seen` record was present at the immediately previous observation, so a later replug of an absent device does not count.

### WR-05: The Type-C port's `reenumeration_count` multiplies one dock event by its device count

**File:** `src/fault.rs:344-353`
**Issue:** The port hint sums the per-device counts over the session. One re-enumeration of a dock carrying N devices (they all renumber together) publishes `kernel.reenumeration_count = N`, and the same N in the verdict fact. The spec row (`DBUS-V6-DESIGN-SPEC.md:1102`) defines the key as a "count of USB re-enumerations while the Type-C partner stayed attached", which is a count of events.
**Fix:** Keep the per-device counts for USB entries. Give the `Session` its own `events: u32`, increment it once per observation in which any device in its tree was counted, and publish that on the port.

### WR-06: The bus-change pairing treats an idle bus as gone

**File:** `src/dbus/group.rs:285-310`
**Issue:** The "old bus gone" test checks that no *entry* in `current` sits on the old bus. Root hubs are not entries (`src/sysfs/manager.rs:576`), so a bus that is still present but has nothing plugged in passes the test. That is common for a laptop's SuperSpeed bus with one stick on it.

Consider two controllers whose ports share a number, for example a PCH bus `2-1` and a TCSS bus `4-1`. Moving a USB 3 stick from one port to the other within one window produces `removed usb:2-1` and `added usb:4-1`, with the same location key `1`, the same headline and the same SuperSpeed-ness. These pair into a non-notable `reconnected` with `previous_ids: [usb:2-1]`. The client maps the old id onto a different physical port and never sees a notable `added`, which contradicts the module doc ("a client never maps a different device onto an old id").
**Fix:** Pass the bus numbers of the current root hubs into `pair_groups`, for example from `state.manager.snapshot().usb_devices` filtered on `is_root_hub`, through `V6View`. Then require the old bus's root hub `usbN` to have disappeared:
```rust
let live_root_buses: BTreeSet<u32> = usb_devices.iter().filter(|d| d.is_root_hub).map(|d| d.bus_num).collect();
let old_bus_gone = r.members.iter()
    .filter_map(|id| find(prior, id).and_then(|i| usb_bus(&prior[i])))
    .all(|b| !live_root_buses.contains(&b));
```

## Info

### IN-01: Counter increments after the first raise produce no signal

**File:** `src/verdict.rs:215-221` (`VerdictRef::key`), `src/sysfs/manager.rs:364-409` (fingerprint), `src/dbus/v6/kernel.rs:42-44`
**Issue:** The `fault` verdict key is `(code, severity, culprit)`, and the counts live only in facts and in the `kernel` section, neither of which enters a diff. When `over_current_count` goes from 1 to 3 (or the port's `reenumeration_count` from 1 to 2), the entry changes with no `VerdictChanged` `updated`, no `DevicesChanged` `changed` and no `Generation` bump. A client caching by `Generation` keeps showing the first count.
**Fix:** Either fingerprint `DeviceSummary::fault` counts into the Devices6 `state_changed` judgment, or treat a changed fault fact as `updated` for `Family::Fault`.

### IN-02: `resume::sample` doc claim is false: a failed clock read can produce a false resume

**File:** `src/resume.rs:76-95`, `src/resume.rs:62-70`
**Issue:** The doc says "A failed read yields `Duration::ZERO` for that clock, which can only ever read as no suspend". But if one read of BOOTTIME fails and the next succeeds, `boot - 0` is the whole uptime, the gap check passes, and the window opens: `reason` `resume` and no fault counting. A real failure is very unlikely on Linux, but the guarantee in the doc is wrong. Separately, the `libc::timespec { tv_sec, tv_nsec }` struct literal does not compile on libc targets that add private padding fields (32-bit `gnu_time_bits64`).
**Fix:** Return `Option<(Duration, Duration)>` from `sample`, and skip `observe` (keeping `last`) on `None`. Build `ts` with `std::mem::MaybeUninit::zeroed()` or `unsafe { std::mem::zeroed() }`.

### IN-03: The Type-C link climbs the bus chain above the partner's own device

**File:** `src/dbus/group.rs:104-111`
**Issue:** `top_of(start, &usb_links)` follows link 1 (the bus chain) as well as link 2 (the companion link). For a partner behind an internal hub (`usb_name` `1-3.2`), the internal hub `1-3`, along with unrelated devices on it such as a webcam, hangs under `typec:port0`. A second Type-C port on the same internal hub then finds `1-3` already claimed, and its partner tree gets no port link. This only affects `changed` grouping, since ports are never added or removed.
**Fix:** Climb only through companion (link 2) edges. Starting from `usb_name`, go to the SuperSpeed twin if one exists, and stop there.

### IN-04: A different device at the same location within one window is reported as `changed`, never as a notable addition

**File:** `src/dbus/emit.rs:272-276`
**Issue:** A re-enumerated id whose headline changed (the user swaps a mouse for a keyboard on one port inside the window) goes to `changed`. That is per D-07, but the new device never gets a notable event, while the fault tracker treats the same swap as a new connection (`vid:pid`).
**Fix:** Consider classifying a re-enumerated id whose `vid:pid` changed as `removed` (from `prior`) plus `added` (from `current`) of the same id. Otherwise, record the decision in the spec's open points.

### IN-05: Impossible-state guard: `typec_port.is_none()` filter on USB summaries

**File:** `src/fault.rs:218-221` (also `src/dbus/group.rs:55-58`, `src/dbus/group.rs:252-256`)
**Category:** necessity
**Issue:** Type-C summaries are always built with `usb_device: None` (`src/summary/typec.rs:90`), and USB summaries with `typec_port: None` (`src/summary/usb.rs`). A summary carrying both cannot occur, so the extra `typec_port.is_none()` filter and the `(None, Some(d))` tuple match guard nothing. 08-02-SUMMARY calls the fault.rs filter "defensive".
**Fix:** Filter on `s.usb_device` alone, or record the invariant once (for example a `DeviceSummary::usb_entry()` helper) instead of repeating the guard.

---

_Reviewed: 2026-12-07_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
