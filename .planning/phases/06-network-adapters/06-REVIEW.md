---
phase: 06-network-adapters
reviewed: 2026-12-07T00:00:00Z
depth: standard
files_reviewed: 23
files_reviewed_list:
  - Cargo.toml
  - src/bin/usbeehived.rs
  - src/dbus/mod.rs
  - src/dbus/v6.rs
  - src/dbus/v6/network.rs
  - src/lib.rs
  - src/net.rs
  - src/net/ethtool.rs
  - src/output.rs
  - src/summary/context.rs
  - src/summary/mod.rs
  - src/summary/typec.rs
  - src/summary/usb.rs
  - src/sysfs/ethtool.rs
  - src/sysfs/manager.rs
  - src/sysfs/mod.rs
  - src/sysfs/net.rs
  - src/sysfs/reader.rs
  - src/verdict.rs
  - tests/net_adapters.rs
  - tests/fixture_builder.rs
  - tests/dbus_v6_interface.rs
  - tests/golden.rs
findings:
  critical: 0
  warning: 2
  info: 5
  total: 7
status: issues_found
---

# Phase 6: Code Review Report

**Reviewed:** 2026-12-07
**Depth:** standard
**Files Reviewed:** 23
**Status:** issues_found

## Summary

Reviewed the phase 6 diff (`git diff master...HEAD`) of the network adapter model, the sysfs join, the
generic-netlink ethtool codec and socket shell, the `network` verdict, the Devices6 `network` section, the
Devices6-only fingerprint change and the daemon timer wiring. `cargo test --all-features`, `cargo clippy
--all-features --all-targets`, `cargo doc` with `-D warnings` and the `--no-default-features` build are all clean.

The netlink codec holds up: every length is checked before it slices, every attribute and message header
advances by at least 4 and 16 bytes (no infinite loop), the `u32` index arithmetic is checked, the link-mode
table matches `linux/ethtool.h` bit for bit (verified against `/usr/include/linux/ethtool.h`, bits 0 to 124),
there is no `unsafe` in the phase, the probe runs only on `Sysfs::linux()`, and the Devices5 allowlist keeps
`net.*` out of Devices5. The verdict ordering (USB limit wins, strict `>`, carrier up, both speeds known) is
correct. No Critical issue found.

The two warnings concern robustness of the live probe: it can block inside the kernel while the daemon holds
its state mutex, and a single failed probe flaps the `below_adapter_maximum` verdict. The necessity pass
(`necessity-review.md`) was not run for this review.

## Warnings

### WR-01: The ethtool probe can block unboundedly inside `send()`, under the daemon's state mutex

**File:** `src/sysfs/ethtool.rs:9-13,75-78`, `src/sysfs/net.rs:51-59`, `src/dbus/emit.rs:506`
**Issue:** The module docs promise "a probe never hangs" because of the 200 ms `SO_RCVTIMEO` and the 4-datagram
cap. Neither bounds the dangerous step. A generic-netlink `doit` handler runs synchronously in the context of
the sender's `sendmsg()`, so the work that can stall (taking `rtnl_lock`, the driver's
`get_link_ksettings`, which on `r8152`/`ax88179`/`cdc_ether` does USB control transfers and can do an
autopm resume, with USB control timeouts of seconds on a wedged or just-unplugged adapter) happens inside
`send(fd, request, ...)` where `SO_RCVTIMEO` does not apply. The same probe runs from
`Sysfs::usb_net_adapters`, which `DeviceManager::refresh` calls, which the daemon runs inside
`refresh_and_send`'s `state.lock()` (`emit.rs:506`). While it blocks, every D-Bus method that takes the
state mutex (`GetAll`, `Refresh`, ...) and every other refresher blocks behind it, and the plain-hotplug loop
cannot service its shutdown pipe. It runs every 5 s while an adapter is present, and every `net` uevent now
triggers it too, so a flaky adapter makes this likely rather than theoretical. Probes are also serial, one
fresh socket plus two round trips per adapter.
**Fix:** Do not probe under the state lock or on the refresh path's critical section. Either run the probes on
a helper thread with a deadline (join with `recv_timeout`; on expiry keep the previous value and abandon the
thread), or probe before taking the lock and pass the results in. At minimum, set `SO_SNDTIMEO` too (it does
not help for a handler that runs in `send`, so the thread approach is the real fix) and correct the doc claim:

```rust
// in usb_net_adapters: probe off-thread with a deadline
let (tx, rx) = std::sync::mpsc::channel();
let name = a.ifname.clone();
std::thread::spawn(move || { let _ = tx.send(super::ethtool::link_modes(&name)); });
let modes = rx.recv_timeout(Duration::from_millis(500)).ok().flatten();
```

### WR-02: One failed or timed-out probe makes `below_adapter_maximum` flap and emits spurious verdict signals

**File:** `src/sysfs/net.rs:53-58`, `src/verdict.rs:610-613`, `src/dbus/state.rs:94-105`
**Issue:** `adapter_max_mbps` and `advertised_max_mbps` are refilled from scratch on every refresh and left
`None` whenever `link_modes` returns `None`. `None` covers permanent causes (no ethtool family, `EOPNOTSUPP`)
but also transient ones: the 200 ms receive timeout on a busy machine, `EBUSY`/`EAGAIN` from a device
mid-resume, a probe racing a rename (`ENODEV`). In a transient failure `below_adapter_maximum`'s
`n.advertised_max_mbps.filter(...)?` returns `None`, the verdict is `cleared`, and the next good probe
`raised` it again. Each flap is a `VerdictChanged` signal plus a Devices6 generation bump, and resets the
verdict's `since_generation`. With a 5 s timer this can produce noise on any loaded host. Probing is the only
data source of this verdict, so "unknown this round" is being treated the same as "no verdict".
**Fix:** Carry the last known maxima forward while the adapter (same `ifname`, same `usb_bus_port`) stays in
the snapshot, and only clear them when the adapter leaves or the probe reports a definitive failure. For
example, have `DeviceManager::refresh` pass the previous snapshot's `net_adapters` into the fill step:

```rust
if let Some(modes) = link_modes(&a.ifname) { /* set */ }
else if let Some(prev) = previous.iter().find(|p| p.ifname == a.ifname && p.usb_bus_port == a.usb_bus_port) {
    a.adapter_max_mbps = prev.adapter_max_mbps;
    a.advertised_max_mbps = prev.advertised_max_mbps;
}
```

## Info

### IN-01: `below_adapter_maximum` facts omit the advertised value its summary quotes

**File:** `src/verdict.rs:610-640`
**Issue:** The summary compares the link with `advertised` ("below the 2.5 Gbps the adapter advertises"), but
the facts carry only `net_speed_mbps` and `adapter_max_mbps` (the supported maximum). When the adapter
supports 5 Gbps but advertises 2.5 Gbps, the prose says 2.5 and the only max fact says 5000, so a consumer
cannot reproduce the comparison from the facts. D-19 fixed the fact set for `usb_link_limits`, but nothing
fixed it here.
**Fix:** Add an `advertised_max_mbps` fact to this verdict (and publish the same key in the spec fact table),
or phrase the summary from `adapter_max_mbps`.

### IN-02: `net.ifname` and other changes are invisible to the Devices6 fingerprint, so a rename gets no signal

**File:** `src/sysfs/manager.rs:379-383`, `src/bin/usbeehived.rs:48-51`
**Issue:** The daemon now subscribes to `net` uevents "for add, remove and rename", but
`DEVICES6_NET_PROPERTY_KEYS` holds only `net.carrier` and `net.speed_mbps`. A rename (`eth0` to `enx...`, a
udev rename race at plug-in) triggers a refresh, changes `network.ifname` in the section, and produces no
`DevicesChanged` because no fingerprinted key moved; clients that cache the `network` section keep the stale
name until another change. Same for `net.adapter_max_mbps` appearing after the first refresh.
**Fix:** Add `net.ifname` (and, if the probe result should be signaled, `net.adapter_max_mbps`) to
`DEVICES6_NET_PROPERTY_KEYS`; neither ticks with traffic.

### IN-03: Module docs claim captures work, but `class/net` is not captured (D-20)

**File:** `src/sysfs/net.rs:5-9,19-21`, `src/sysfs/capture.rs:94-101`
**Issue:** `sysfs/net.rs` says the qualification "works the same on `/sys`, on a capture and on a fixture
with dangling links", and `Sysfs::capture_into` documents that the capture "enumerates the same way" under
`with_root`. `TREES` in `capture.rs` still has no `class/net`, so a capture taken on a machine with a USB
Ethernet adapter silently loses the `network` section and the `usb_link_limits` verdict (D-20 deferred this on
purpose, and README notes it). The two module docs now contradict that.
**Fix:** State the deferral in `capture_into`'s docs and drop "a capture" from the `sysfs/net.rs` claim until
`class/net` is whitelisted.

### IN-04: `device/subsystem` is resolved through the `device` link, and the fixtures hide that real sysfs links are relative

**File:** `src/sysfs/net.rs:78-82`, `tests/fixture_builder.rs` (`write_usb_netdev`)
**Issue:** The module docs say "link text only, never a canonical path", but `dir.join("device/subsystem")`
makes the kernel follow `device` during lookup. Under `--sysfs-root`, a tree whose `device` link is
absolute (the fixture builder writes absolute links) is followed into the host's filesystem; only the
`subsystem` link text is read, so exposure is limited to letting a crafted root influence qualification, but it
does touch host paths in a mode documented as hermetic. Real sysfs uses relative links (`../../../2-1:1.0`),
which the fixtures never exercise; a relative `device` link whose target is not in the copied tree (any future
capture) fails the `subsystem` read with `ENOENT` and drops the adapter without a trace.
**Fix:** Derive the bus from the link text instead of the lookup (`read_link(dir/device)` then
`read_link(root/bus/usb/devices/<iface>/subsystem)` joined against `self.root()`), and add one fixture with a
relative `device` link.

### IN-05: Probe tests assert only `None`, so they pass when the probe never works

**File:** `src/sysfs/ethtool.rs:107-123`
**Issue:** All three tests expect `None` (`lo`, a missing interface, invalid names). A sandbox that denies
`socket(AF_NETLINK, ..., NETLINK_GENERIC)`, or a bug that fails before the request is sent, passes them all;
none pins a `Some`. The `< 1 s` bound is also a wall-clock assertion that can flake on a loaded CI box.
**Fix:** Add an `#[ignore]`d or capability-gated test that probes a real interface found under
`/sys/class/net/*/speed` and expects `Some`, and treat the elapsed bound as a soft check (or drop it).

---

_Reviewed: 2026-12-07_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

## Fix report

**Fixed:** 2026-12-07 · **Scope:** all 7 findings · **Status:** all fixed (WR-01 partially, by design)

| Finding | Status | Commit | What changed |
|---|---|---|---|
| WR-01 | fixed (partial, documented) | `da97e67` | `SO_SNDTIMEO` (200 ms) set next to `SO_RCVTIMEO`. The "a probe never hangs" claim is gone: the module docs now say both timeouts bound only buffer and reply waits, that the generic-netlink handler (`rtnl_lock`, the driver's `get_link_ksettings`, possibly USB control transfers) runs inside `send()` where no socket option applies, and that the daemon refreshes under its state mutex, so such a stall delays its D-Bus replies. The off-thread probe with a deadline was not built (per the fix brief). |
| WR-02 | fixed | `69eb9c6` | `DeviceManager::refresh` carries `adapter_max_mbps` and `advertised_max_mbps` forward from the previous snapshot for the same adapter (same `ifname` on the same `usb_bus_port`) when this round's probe gave neither; an adapter that leaves starts fresh. Tests: the pure helper, and an end-to-end refresh on a fixture that keeps `below_adapter_maximum` raised across probe-less refreshes (fails without the fix). |
| IN-01 | fixed | `9e160fa` | `below_adapter_maximum` facts are now `net_speed_mbps`, `advertised_max_mbps`, `adapter_max_mbps` (the last when known); spec 7.1 fact table and 7.2 code row updated. |
| IN-02 | fixed | `6be2088` | `net.ifname` joins `DEVICES6_NET_PROPERTY_KEYS` (Devices6 fingerprint only; Devices5 still reads no `net.*` key). `net.adapter_max_mbps` left out: it is probed in the same refresh that adds the adapter and no longer flaps (WR-02). CHANGELOG line updated. |
| IN-03 | fixed | `59b8918` | `capture_into` docs state that `class/net` is not captured (D-20); `sysfs/net.rs` no longer claims captures work. |
| IN-04 | fixed | `639e6cd` | Qualification takes the interface name from the `device` link's text and the bus from this root's `bus/usb/devices/<iface>/subsystem`, never following `device`. The fixture builder lists the interface there with a relative link, as `/sys` does. New tests: a relative `device` link qualifies; an interface the root's USB bus does not list is skipped. Goldens unchanged. |
| IN-05 | fixed | `cc2ee1f` | Probe split into `open_socket` / `family_id`; a new test pins one full round trip (the ethtool family id resolves; skipped only where the host refuses a netlink socket). An `#[ignore]`d test probes every wired Ethernet interface on the host and expects link modes (passes here on `igb` and `r8152`). The < 1 s wall-clock assertion is removed. |

Gate after the fixes: `cargo fmt --all --check`, both clippy lines, `cargo test` (496 passed),
`--no-default-features` (280), `--no-default-features --features dbus` (559), `--features ethtool` (501 passed,
1 ignored), both rustdoc lines and `scripts/dbus-smoke.sh` all pass. No golden file changed;
`tests/dbus_interface.rs` is untouched.
