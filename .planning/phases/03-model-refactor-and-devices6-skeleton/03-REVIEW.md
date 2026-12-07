---
phase: 03-model-refactor-and-devices6-skeleton
reviewed: 2026-12-07T23:43:44Z
depth: standard
files_reviewed: 33
files_reviewed_list:
  - examples/print_changes.rs
  - scripts/dbus-smoke.sh
  - src/bin/usbeehived.rs
  - src/bos.rs
  - src/dbus/emit.rs
  - src/dbus/mod.rs
  - src/dbus/state.rs
  - src/dbus/v5.rs
  - src/dbus/v6.rs
  - src/dbus/v6/cable.rs
  - src/dbus/v6/identity.rs
  - src/dbus/v6/kernel.rs
  - src/dbus/v6/link.rs
  - src/dbus/v6/power.rs
  - src/dbus/v6/topology.rs
  - src/dbus/v6/trust.rs
  - src/dbus/v6/typec.rs
  - src/dbus/v6/verdicts.rs
  - src/lib.rs
  - src/output.rs
  - src/summary/context.rs
  - src/summary/mod.rs
  - src/summary/typec.rs
  - src/summary/usb.rs
  - src/sysfs/manager.rs
  - src/sysfs/reader.rs
  - src/sysfs/typec.rs
  - src/sysfs/usb.rs
  - src/topology.rs
  - src/verdict.rs
  - src/watch.rs
  - tests/dbus_v6_interface.rs
  - tests/golden.rs
findings:
  critical: 1
  warning: 5
  info: 7
  total: 13
  necessity: 2
status: issues_found
---

# Phase 3: Code Review Report

**Reviewed:** 2026-12-07T23:43:44Z
**Depth:** standard
**Files Reviewed:** 33
**Status:** issues_found

## Summary

I reviewed the Phase 3 diff `4b4c409..HEAD` over the scoped files. The focus areas were hub depth and FIX-11 attribution, the Topology joins, the verdict diff and signal planning, Generation counting, the Devices5 allowlist, watch timing, sysfs robustness, locking and zbus value conversion.

Checks that passed:

- **Moved summary code.** `summary/usb.rs` and `summary/typec.rs` match the old `src/summary.rs` line for line, apart from the additions. The only changed line is `let data_rate` becoming `let mut data_rate`. The order of property pushes is unchanged; the new keys `usb_link_limited_by`, `usb_link_companion_missing` and `topology.hub_depth_*` are only inserted between existing ones.
- **Devices5 allowlist.** The 54-key `DEVICES5_PROPERTY_KEYS` list equals the set of keys the pre-phase code could emit. That covers the dynamic `transport.dp_*`/`transport.tb*` keys and the `transport.usb4` key from the manager. No pre-existing key is dropped and no new key leaks.
- **Hub-chain termination.** The `hub_chain` walk cannot loop.
- **Sysfs refactor.** The routing through `reader` keeps the old behavior. Interface order is now sorted before the stable `sort_by_key`, so it is deterministic.
- **Locking.** No `std::sync::Mutex` guard is held across an `.await`.

Problems found:

- **Critical:** FIX-11 misattribution (CR-01). The attribution names the USB 2 half of a SuperSpeed hub as a "USB 2.0 hub" whenever that half's own BOS lacks the SuperSpeed capability. It does this even when the hub's SuperSpeed twin is provably enumerated.
- **Warnings:**
  - A signal-ordering race, new this phase now that both `Refresh` methods emit (WR-01).
  - `since_generation` resets on a culprit-only change, against the spec (WR-02).
  - Wrong "480 Mbps"/"USB 2.0" prose for full-speed hubs (WR-03).
  - Hub blamed when the root port itself is USB 2-only (WR-04).
  - `Instant` overflow panics in the public `Debounce`/`WatchConfig` (WR-05).

## Critical Issues

### CR-01: FIX-11 blames a SuperSpeed hub's USB 2 half as a "USB 2.0 hub" even when its SuperSpeed twin is enumerated

**File:** `src/bos.rs:962-990` (with `hub_has_superspeed_evidence` at `:879-891` and `superspeed_twin_present` at `:906-922`)
**Issue:** `attribute` checks whether the SuperSpeed twin is present (`superspeed_twin_present`) only inside the `hub_has_superspeed_evidence(hub)` branch. That evidence comes only from the hub's own BOS SuperSpeed capability or `version >= 3`. The USB 2 half of a USB 3 hub enumerates with bcdUSB `2.10` (so `version` major is 2), and many of these halves publish only a USB 2.0 Extension and a Container ID in their BOS. Take such a hub with:

- its twin enumerated on the SuperSpeed bus (same non-zero Container ID on `3-x`), or
- its upstream peer port `configured`.

`hub_has_superspeed_evidence` returns `false` for it, so the walk falls through to `Culprit::Hub` and `limiting_hub_id`. For a Degraded device it also replaces `detail` with "Limited by the USB 2.0 hub it is connected through…". The hub is not the limit: its SuperSpeed half is up, so the shortfall is the cable or port between the hub and the device. This is the exact class of wrong advice FIX-11 exists to remove. It reaches the Devices5 `DataRateDegraded` detail, the Devices6 verdict (`culprit: hub`, `limiting_hub_id`) and the CLI `Limited by:` line. The function's own logic treats a Container-ID twin on another bus as proof of a SuperSpeed hub, but never uses that proof as SuperSpeed evidence.
**Fix:** Evaluate twin presence first and treat it as SuperSpeed evidence:
```rust
for hub in chain {
    if !(1..=480).contains(&hub.speed) {
        continue;
    }
    let twin = superspeed_twin_present(hub, topology);
    if twin {
        // Its SuperSpeed half is up: this hub is not the limit.
        continue;
    }
    if hub_has_superspeed_evidence(hub) {
        a.culprit = Culprit::Unknown;
        a.companion_missing = true;
        /* … existing detail … */
        return;
    }
    a.culprit = Culprit::Hub;
    /* … existing … */
    return;
}
```
Add a unit test: a hub at 480 Mbps whose BOS has only USB 2.0 Extension + Container ID, a twin hub on bus 3 with the same Container ID, and a SuperSpeed-floor LAN adapter behind it. Expect `culprit == Unknown`, `limiting_hub_id == None` and `companion_missing == false`.

## Warnings

### WR-01: Signals from concurrent refreshes can reach the bus out of order

**File:** `src/bin/usbeehived.rs:159-175`, `src/dbus/v6.rs:278-292`, `src/dbus/v5.rs:371-382`
**Issue:** Each refresher (the hot-plug thread, Devices6 `Refresh`, and now Devices5 `Refresh`) refreshes and plans under the state lock, releases it, and only then sends. Nothing orders the sends. Suppose the hot-plug thread produces generation N (for example `DeviceRemoved X`, or `VerdictChanged … raised`) and releases the lock. A `Refresh` call can then take the lock, produce N+1 (`DeviceAdded X`, or `cleared`) and send it before the hot-plug thread's `block_on(send)` runs. Subscribers then see the N+1 signals first and the stale N signals last:

- A Devices5 client ends up believing X is absent while it is present.
- A Devices6 client sees `raised` after `cleared`, with a notification for a verdict that no longer exists. `VerdictChanged` carries no generation to discard it by.
- Spec 8.2 says a client learns of an entry before any verdict on it. That guarantee breaks.

Before this phase neither `Refresh` method emitted signals, so the race is new.
**Fix:** Serialize emission in planning order. One option: while still holding the state lock, push the planned `Vec<Signal>` into a single FIFO (`std::sync::mpsc::Sender<Vec<Signal>>`) drained by one emitter thread that does `block_on(emit::send(...))`. The method handlers then return without awaiting the send. The other option is a dedicated emission mutex, taken before the state lock and held through `send`. Do not hold the `std` mutex across `.await` on the zbus executor.

### WR-02: `since_generation` (and `updated`) move on a culprit-only change, against spec 7.1 and 8.1

**File:** `src/dbus/state.rs:99-101`, `src/sysfs/manager.rs:257-261`, `src/verdict.rs:207-213`
**Issue:** The spec 7.1 row (repeated in the `state.rs:25-27` and `verdicts.rs:17` docs) says `since_generation` is "the Generation in which this `code` and `severity` began". Spec 8.1 says `updated` fires when "`code` or `severity` changed". `VerdictKey` includes `culprit` (D-10). So a culprit-only transition, such as `unknown`↔`hub` when a hub's twin appears or disappears, publishes an `updated` and resets `since_generation` in `advance_since`. Clients that age or mute verdicts by `since_generation` see a fresh warning that is really the same code and severity. The code, its docs and the spec disagree.
**Fix:** Choose one rule and apply it everywhere:
- Either keep culprit in the transition key (D-10) but reset `since` only when code or severity changed. Carry the previous key on `VerdictChange` (`previous: Option<VerdictKey>`) and compare it in `advance_since`.
- Or amend spec 7.1 and 8.1 and the two doc comments to say culprit counts.

### WR-03: Hub attribution prose states the wrong rate and USB version for a full-speed hub

**File:** `src/verdict.rs:300-308`, `src/bos.rs:980-989`
**Issue:** `attribute` accepts any hub with `1..=480` Mbps, a 12 Mbps USB 1.1 hub included. `data_rate_v6_detail` then always says "sits behind the USB 2.0 hub …, which carries at most 480 Mbps". The Devices5 Degraded detail says "Limited by the USB 2.0 hub …, which runs at 12 Mbps". Both name the wrong USB version, and the Devices6 text also states the wrong rate, against spec 7.1's "facts, not guesses" rule.
**Fix:** Record the limiting hub's negotiated rate on the assessment (for example `limiting_hub_mbps: Option<u32>`, also exposed as a fact). Render it with `rate_str(...)`, and word the version from that rate (`"USB 1.1 hub"` at or below 12 Mbps, `"USB 2.0 hub"` otherwise).

### WR-04: The hub is named sole culprit even when the host port above it is USB 2-only

**File:** `src/bos.rs:959-990`
**Issue:** The walk never looks at the root port the chain starts from. Consider a SuperSpeed device behind a USB 2.0 hub plugged into a USB 2-only receptacle (the root port has no SuperSpeed companion, `chain[0].port_peer_id` is empty, or no SuperSpeed root hub exists). It gets `Culprit::Hub` and "Limited by the USB 2.0 hub". But removing the hub would still leave it at 480 Mbps: the host port is an equal limit. The verdict points the user at the wrong part.
**Fix:** Withhold `Culprit::Hub` (leave `Unknown`) when the root-side port has no SuperSpeed companion. For example, `chain.first().is_some_and(|h| h.port_peer_id.is_empty())` together with a root hub whose speed is 480 Mbps or less. Using the firmware peer link only to *withhold* a culprit is consistent with D-06, because peer facts may clear a culprit but never name one.

### WR-05: `Debounce` panics on `Instant` overflow for large public `WatchConfig` durations

**File:** `src/watch.rs:249-254`
**Issue:** `now + self.debounce` and `first + self.max_latency` use `Instant + Duration`, which panics on overflow. `WatchConfig` and `Debounce::new` are public. A caller that passes `Duration::MAX` (or any very large value) as `max_latency` to mean "no cap" makes the first uevent panic the watch thread. In `usbeehived` that ends the daemon through the hot-plug thread.
**Fix:**
```rust
let trailing = now.checked_add(self.debounce);
let cap = first.checked_add(self.max_latency);
self.deadline = match (trailing, cap) {
    (Some(t), Some(c)) => Some(t.min(c)),
    (t, c) => t.or(c).or(Some(now)),
};
```

## Info

### IN-01: `State::headline_for` is dead after the emit refactor

**File:** `src/dbus/state.rs:68-77`
**Issue:** Its only caller (the old daemon loop, `4b4c409:src/bin/usbeehived.rs:134`) was replaced by `plan_v5`'s own lookup. Nothing in `src`, `tests` or `examples` calls it now.
**Fix:** Remove it, or mark it deprecated if external users of `dbus::State` are expected.

### IN-02: Generality without instantiation: the timer-wake path is never driven

**File:** `src/watch.rs:256-259,282-285`, `src/bin/usbeehived.rs:148-153,172-177`, `src/dbus/emit.rs:117-118`, `examples/print_changes.rs:25-27`
**Category:** necessity
**Issue:** `Debounce::set_timer`, `RefreshReason::Timer` and `Origin::Timer` have no producer. The daemon always returns `Ok(None)` (its own comment at `usbeehived.rs:148-149` says so), and `run_loop` maps every return to `None`. So the `Timer` arm in `print_changes` and the `Origin::Timer` mapping never run. The code is there for Phase 8 (resume and battery polling), so this rests on judgment, not a lapsed requirement.
**Fix:** Keep it if Phase 8 is committed; otherwise defer `set_timer` and the `Timer` variants until a producer exists.

### IN-03: Public helpers with no non-test caller

**File:** `src/sysfs/reader.rs:148-195` (`BracketedAttr`, `parse_bracketed`, `read_bracketed`), `src/topology.rs:145-154` (`root_hub`), `src/topology.rs:259-275` (`tb_parent_route`, `tb_depth`)
**Issue:** These are only exercised by unit tests, and their consumers are later phases (power supply, Thunderbolt). Because they are `pub`, they become API surface before their semantics have been validated against a real caller. One example: `tb_parent_route` is tagged `[ASSUMED: kernel route encoding]`.
**Fix:** Make them `pub(crate)` until their phase lands, or note them in CHANGELOG as unstable.

### IN-04: Impossible-state guards that would publish invalid tokens if ever reached

**File:** `src/verdict.rs:81-86`, `src/dbus/v6/verdicts.rs:29`
**Category:** necessity
**Issue:**
- `Family::index` falls back to `ALL.len()`. Every variant is in `ALL`, which the test `family_tokens_in_spec_order` proves.
- `verdict_map` maps `Severity::Fine` to `"unknown"`. `DeviceSummary::verdicts` filters `Fine` out (`verdict.rs:524`), and `"unknown"` is not a token in table 4.42.

So the guard can never fire, and if a future caller of the `pub` `verdict_map` did reach it, it would put an off-spec token on the wire.
**Fix:** Use `.expect("every family is in ALL")` and `debug_assert!(v.severity != Severity::Fine)` (or skip the verdict) instead of silent fallbacks.

### IN-05: The `hub_chain` doc claims each parent step is strictly shorter, which is false

**File:** `src/topology.rs:119-120`
**Issue:** `parent_bus_port("1-1")` is `"usb1"`, which is longer. The walk still terminates: `usb<bus>` contains neither `-` nor `.`, so its parent is `None`, and bus-number names end the loop. Only the stated reason is wrong.
**Fix:** Reword: "every step either drops a `.N` suffix or reaches a `usb<bus>` name, which has no parent, so the walk terminates."

### IN-06: `Debounce::due` drops a not-yet-due timer when a hot-plug refresh fires

**File:** `src/watch.rs:275-281` (doc at `:48-51`, `:217-219`)
**Issue:** The docs say a timer "that is due" when an event-driven refresh fires is absorbed. The code clears the timer even when it is still in the future. `run_loop_with` hides this, because the callback's return replaces the timer. A standalone `Debounce` user (the type is `pub` and documented as reusable) silently loses the future wake.
**Fix:** Clear the timer only if `self.timer.is_some_and(|t| now >= t)`, or change the docs to say that any pending timer is cancelled.

### IN-07: Array append errors are silently swallowed

**File:** `src/dbus/v6.rs:91`, `src/dbus/v6/verdicts.rs:79`
**Issue:** `let _ = list.append(...)` throws away a signature-mismatch error, so an element would vanish from `pdos`, `altmodes`, `trust.flags` or `verdicts` without a trace. It is unreachable by construction today, but a future section type change would fail silently instead of loudly.
**Fix:** Use `debug_assert!(list.append(...).is_ok())`, or log through `eprintln!` like `emit::send` does.

---

_Reviewed: 2026-12-07T23:43:44Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
