---
phase: 06-network-adapters
plan: 02
subsystem: dbus, sysfs manager, daemon
tags: [rust, dbus, devices6, usb-ethernet, fingerprint, daemon, timer]

requires:
  - phase: 06-network-adapters
    provides: "06-01: DeviceSummary.network, Snapshot.net_adapters, the network verdict producer, net.* properties, NetdevFixture / write_usb_netdev"
provides:
  - Devices6 `network` section (src/dbus/v6/network.rs) with duplex_token / operstate_token
  - "`network` and `verdict:network` in FEATURES; 9 SECTION_BUILDERS"
  - Devices6-only fingerprint over net.carrier and net.speed_mbps (SnapshotDiff.state_changed independent of changed)
  - net::NET_REFRESH_INTERVAL and net::next_refresh
  - usbeehived watches `net` uevents and refreshes every 5 s while a USB NIC exists
affects: [06-03 ethtool capability name in FEATURES and adapter_max_mbps, phases 4/5/7/8 merges of SECTION_BUILDERS, FEATURES, DAEMON_SUBSYSTEMS and src/sysfs/manager.rs]

actuals:
  tokens: 7200
  tasks: 2
  commits: 3
plan_head_before: 628595ec01e966fd157c368fe849efedf10207fe
plan_head_after: 4b9e751ded88d88a7d09438006865806e5d438fd

tech-stack:
  added: []
  patterns:
    - "A per-interface fingerprint enum (Devices5 / Devices6) instead of a boolean flag"
    - "A pure next-wake helper (net::next_refresh) that the daemon closure returns to run_loop_with"

key-files:
  created:
    - src/dbus/v6/network.rs
  modified:
    - src/dbus/v6.rs
    - src/dbus/mod.rs
    - tests/dbus_v6_interface.rs
    - src/sysfs/manager.rs
    - src/net.rs
    - src/bin/usbeehived.rs

key-decisions:
  - "network sits between trust and kernel in SECTION_BUILDERS and FEATURES; verdict:network between verdict:data_rate and verdict:hub_power (inferred, from the plan)"
  - "The 5 s timer helper lives in src/net.rs as a pure fn and the daemon closure calls it; WatchConfig is unchanged (inferred, from the plan)"
  - "CLI --watch keeps run_loop with no timer; 06-03 documents its staleness (inferred, from the plan)"
  - "Devices6 fingerprints net.carrier and net.speed_mbps only; operstate and error counters stay out of both fingerprints (D-20)"
  - "NET-01 marked complete here; NET-02 stays pending because its ethtool half is 06-03 (inferred)"

patterns-established:
  - "Devices6 state change can exceed Devices5 changed: state_changed and changed are separate fingerprints"

requirements-completed: [NET-01]

coverage:
  - id: D1
    description: "Devices6 network section with spec types and tokens 4.33/4.34; absent facts publish no key, unmapped values publish unknown"
    requirement: NET-01
    verification:
      - kind: unit
        ref: "src/dbus/v6/network.rs tests (8)"
        status: pass
    human_judgment: false
  - id: D2
    description: "verdicts.network on a NIC behind a USB 2.0 hub: usb_link_limits, notice, culprit hub, facts net_speed_mbps 1000, usb_speed_mbps 480, limiting_hub_id usb:2-1, since_generation 1"
    requirement: NET-01
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs nic_behind_a_usb2_hub_publishes_its_network_section_and_verdict"
        status: pass
    human_judgment: false
  - id: D3
    description: "Devices5 untouched: no net.* key in DeviceEntry, no DeviceChanged for a net-only change, tests/dbus_interface.rs unchanged"
    requirement: NET-01
    verification:
      - kind: unit
        ref: "devices5_entries_never_carry_a_net_key, ethernet_carrier_or_speed_change_is_state_changed_only"
        status: pass
      - kind: integration
        ref: "cargo test --no-default-features --features dbus --test dbus_interface (15)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Carrier or speed change reaches Devices6 as changed; counters and operstate send nothing; the daemon refreshes every 5 s while a USB NIC is present and watches net uevents"
    requirement: NET-02
    verification:
      - kind: unit
        ref: "src/sysfs/manager.rs ethernet_* tests, src/net.rs next_refresh_only_while_an_adapter_is_present, usbeehived daemon_watches_usb_typec_and_net"
        status: pass
      - kind: integration
        ref: "scripts/dbus-smoke.sh"
        status: pass
    human_judgment: false
  - id: D5
    description: "A real USB NIC: pulling or plugging the cable shows network.carrier and DevicesChanged changed within about 5 s"
    requirement: NET-02
    verification: []
    human_judgment: true
    rationale: "Needs a USB Ethernet adapter and a cable to toggle the link; the daemon was only smoke-tested on a private bus"

duration: 6min
completed: 2026-12-08
status: complete
---

# Phase 6 Plan 02: Devices6 network section and the 5 s refresh Summary

**Devices6 serves a `network` section and `verdicts.network` on the USB adapter's entry, a carrier or Ethernet speed change sends `DevicesChanged` `changed` without touching Devices5, and `usbeehived` watches `net` uevents and refreshes every 5 s while a USB network adapter is present.**

## Performance

- **Duration:** about 6 min
- **Started:** 2026-12-08T00:50Z
- **Completed:** 2026-12-08T00:57Z
- **Tasks:** 2 of 2
- **Files:** 1 created, 6 modified

## Accomplishments

- `src/dbus/v6/network.rs`: the section reads `DeviceSummary.network` only (the wire `BuildContext` is topology-only), publishes `ifname`, `speed_mbps`, `duplex`, `carrier`, `operstate`, `rx_errors_count`, `tx_errors_count`, and `adapter_max_mbps` when known, each only when known.
- `duplex_token` (table 4.33) and `operstate_token` (table 4.34) as explicit `match` arms: `""` and the kernel `unknown` give no key, anything else unmapped gives `unknown`.
- The tracer runs a 1 GbE fixture NIC behind the USB 2.0 hub through `Devices6Iface::entries()` and reads the section and the verdict off the wire.
- The Devices6 fingerprint now covers carrier and speed, the daemon watches `net`, and its refresh closure returns the next wake.

## Final `FEATURES` list

`identity`, `link`, `topology`, `power`, `typec`, `cable`, `trust`, `network`, `kernel`, `verdicts`, `verdict:charging`, `verdict:data_rate`, `verdict:network`, `verdict:hub_power`. `SECTION_BUILDERS` has 9 builders (`network::network` after `trust::trust`). 06-03 appends the cfg-gated `ethtool` name.

## Fingerprints

| Interface | Keys besides `transport.*` and the typed fields |
|---|---|
| Devices5 (`changed`, `DeviceChanged`) | `data_role`, `usb_link_verdict`, `port.peer_state`, `power.source`, `kernel.quirks`. Unchanged, reads no `net.*` key. |
| Devices6 (`state_changed`, `DevicesChanged` `changed`) | the same minus `usb_link_verdict`, plus `net.carrier` and `net.speed_mbps` (`DEVICES6_NET_PROPERTY_KEYS`) |

`net.operstate`, `net.rx_errors` and `net.tx_errors` are in neither: a counter ticks with traffic and operstate follows carrier, so either would turn `changed` into a heartbeat on the 5 s timer.

## How `state_changed` relates to `changed` now

They are computed independently. Before, `state_changed` was always a subset of `changed`. Now:
- a `usb_link_verdict`-only change is in `changed` only (unchanged behavior)
- a `net.carrier` or `net.speed_mbps`-only change is in `state_changed` only
- any other curated change is in both.

`SnapshotDiff::is_empty` now also checks `state_changed`, so a net-only refresh is not treated as empty. `has_generation_events` already read `state_changed`. `plan_v6` already sends `changed` from `state_changed`, and `plan_v5` from `changed`, so neither planner needed an edit.

## Daemon refresh

`DAEMON_SUBSYSTEMS` = `usb`, `typec`, `net`. After each `state.refresh()`, the closure computes `usbeehive::net::next_refresh(&snapshot.net_adapters, Instant::now())`. That is `now + 5 s` while the snapshot holds a USB network adapter and `None` otherwise. The closure returns it on both paths, including the `Initial` baseline, so the timer starts at daemon start when an adapter is already plugged in. `Timer` refreshes plan signals with `Origin::Timer`, as before.

## Task Commits

1. **Task 1: Devices6 network section and verdicts.network** - `98ad4fc` (feat)
2. **Task 2a: Devices6-only fingerprint of carrier and speed** - `da7b19f` (feat)
3. **Task 2b: daemon net uevents and the 5 s timer** - `4b9e751` (feat)

## Decisions Made

All are inferred and reversible until 0.13.0 ships:
- the four listed in the plan objective: section and feature order, the timer helper in `src/net.rs`, CLI `--watch` without a timer, and the fingerprint keys
- the requirement status below

## Deviations from Plan

None. The plan allowed Task 2 as two commits, and it was committed that way. The Devices5 fingerprint filter is written as a `match` on the new `Fingerprint` enum, and its key set is unchanged byte for byte.

## Verification

- Targeted after Task 1: `--lib dbus::v6` 53 passed, of which `dbus::v6::network` was 8. `--test dbus_v6_interface` 27 passed and `--test dbus_interface` 15 passed (all on the `dbus` feature).
- Targeted after Task 2: `--lib sysfs::manager::` 30 passed, `--lib net::` 10 passed, `--bin usbeehived` 6 passed, and `--no-default-features --lib net::` 4 passed.
- Full suites, once at the end: `cargo test` 480 passed, `cargo test --no-default-features` 269 passed, `cargo test --no-default-features --features dbus` 543 passed, 0 failed in each.
- `scripts/dbus-smoke.sh`: `dbus-smoke: OK (Devices5 + Devices6 served, Generation 1)`.
- `cargo fmt --all --check`, clippy (default and `--all-features`, `-D warnings`) and `cargo doc --no-deps --all-features` with `-D warnings` are all clean.
- Guards: `tests/dbus_interface.rs` is unchanged since `b2e6148`, no 06-02 commit touches `tests/golden`, and `DEVICES5_PROPERTY_KEYS` is unchanged.

## Pending human UAT

- With `usbeehived` running and a USB Ethernet adapter plugged in, pull and replug the cable (or force 100 Mbps on the link partner). `Devices6.GetDevice("usb:<port>")` should show `network.carrier` / `network.speed_mbps` follow within about 5 s, and a `DevicesChanged` `changed` signal should arrive for that id, with no Devices5 `DeviceChanged`.
- 06-01's UAT still applies on the wire. A gigabit or faster adapter on a 480 Mbps USB link should publish `verdicts.network` `usb_link_limits`, naming the hub when one is in the path.

## Known Stubs

None. `adapter_max_mbps` publishes only once 06-03's `ethtool` probe fills it, which is by design.

## Threat Flags

None beyond the plan's threat model:
- T-06-06 is covered by the token tests.
- T-06-07 is covered by the `ethernet_counters_and_operstate_change_nothing` test and by `next_refresh` returning `None` without an adapter.

## Requirement status

NET-01 is marked complete. Both halves are done: the sysfs model, verdict and CLI from 06-01, and the Devices6 section and verdict from this plan. NET-02 stays pending (inferred). This plan delivers its staleness clause, the timer refresh. Its `ethtool` / `below_adapter_maximum` half is 06-03.

## Next Phase Readiness

06-03 can append `ethtool` to `FEATURES` after `verdict:hub_power`, or wherever spec 2.3 places capability names. It can fill `NetAdapter.adapter_max_mbps`, which the `network` section already publishes when it is set, and document CLI `--watch` staleness in the README.

## Self-Check: PASSED

Files: `src/dbus/v6/network.rs` is present. Commits `98ad4fc`, `da7b19f` and `4b9e751` are ancestors of HEAD.
