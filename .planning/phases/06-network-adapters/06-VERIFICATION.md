---
phase: 06-network-adapters
verified: 2026-12-07T12:00:00Z
status: human_needed
score: 3/3 must-haves verified
covered_files:
  - ".planning/phases/06-network-adapters/06-01-PLAN.md"
  - ".planning/phases/06-network-adapters/06-01-SUMMARY.md"
  - ".planning/phases/06-network-adapters/06-02-PLAN.md"
  - ".planning/phases/06-network-adapters/06-02-SUMMARY.md"
  - ".planning/phases/06-network-adapters/06-03-PLAN.md"
  - ".planning/phases/06-network-adapters/06-03-SUMMARY.md"
  - "CHANGELOG.md"
  - "Cargo.toml"
  - "README.md"
  - "src/bin/usbeehived.rs"
  - "src/dbus/v6.rs"
  - "src/dbus/v6/network.rs"
  - "src/net.rs"
  - "src/net/ethtool.rs"
  - "src/output.rs"
  - "src/sysfs/ethtool.rs"
  - "src/sysfs/manager.rs"
  - "src/sysfs/net.rs"
  - "src/sysfs/reader.rs"
  - "src/verdict.rs"
  - "tests/dbus_v6_interface.rs"
  - "tests/golden.rs"
  - "tests/net_adapters.rs"
covered_digest: "v4:sha256:864eea4e0f2cec434d5e7d26e91fc3534b08399d9ff4ba3ade26f75b7fca9a4a"
behavior_unverified: 1
behavior_unverified_items:
  - truth: "The daemon requests a 5 s timer refresh while a USB network adapter is present, so a carrier or speed change reaches Devices6 (SC 3)"
    test: "Run usbeehived on a session bus with a USB Ethernet adapter attached, watch Devices6 with busctl/dbus-monitor, plug and unplug the Ethernet cable"
    expected: "DevicesChanged kind changed arrives within about 5 s of the carrier flip, with no USB event; Devices5 DeviceChanged does not fire"
    why_human: "next_refresh() and the SnapshotDiff.state_changed fingerprint are unit-tested, and the run_loop_with closure returns next_refresh(...), but no test drives the real daemon loop end to end"
human_verification:
  - test: "USB Ethernet adapter on a USB 2 port with carrier up (2.5 GbE or 1 GbE)"
    expected: "usbeehive --list / --json show speed, duplex, carrier, operstate; the network verdict usb_link_limits (notice) appears in the CLI, JSON and Devices6 (busctl)"
    why_human: "The dev box adapter (r8152 0bda:8153 on 5-2.1.1) has no cable, so carrier is 0 and no verdict can fire. Assumption A4 (every USB NIC driver binds its netdev to a USB interface) needs several real drivers."
  - test: "`cargo run --features ethtool` as an unprivileged user with a cabled adapter linked below its maximum (for example 1 GbE adapter on a 100 Mbps switch port)"
    expected: "below_adapter_maximum (notice, culprit unknown) naming cable, switch and router together; adapter_max_mbps on the Devices6 network section"
    why_human: "Needs a real link partner. The probe itself was confirmed live here (see Behavioral Spot-Checks), but only on a no-carrier adapter."
  - test: "Daemon timer staleness (see behavior_unverified_items)"
    expected: "Carrier change reaches Devices6 within about 5 s"
    why_human: "End-to-end daemon loop is not covered by an automated test"
---

# Phase 6: Network adapters Verification Report

**Phase Goal:** USB Ethernet adapters report whether the USB link is what limits their throughput.
**Verified:** 2026-12-07
**Status:** human_needed (no gaps; only hardware-only checks remain)
**Re-verification:** No, initial verification

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A USB Ethernet adapter shows speed, duplex, carrier and operstate next to its USB device. A 2.5 GbE adapter on a 480 Mbps link gets `usb_link_limits` from sysfs alone in CLI, JSON and Devices6. A down interface (`speed` -1), wireless and PCIe/Thunderbolt NICs get no USB verdict. | VERIFIED | `Sysfs::usb_net_adapters` (`src/sysfs/net.rs`) qualifies by `type`==1, no `wireless/`/`phy80211`, `device` link basename `<bus_port>:<c>.<i>` and `device/subsystem`==usb. Golden `net_2g5_on_usb2_port` pins tree (`enp0s20f0u1: 2.5 Gbps Ethernet`), list (`Ethernet speed (Mbps): 2500`, Duplex, Carrier, Interface state, `Network: Ethernet linked at 2.5 Gbps over a 480 Mbps USB link`) and JSON (`network.verdict.code = usb_link_limits`). Devices6: `tests/dbus_v6_interface.rs::nic_behind_a_usb2_hub_publishes_its_network_section_and_verdict` (1 GbE on 480, culprit hub, facts net_speed_mbps/usb_speed_mbps/limiting_hub_id; same producer code path). Negatives: goldens `net_link_down` (no verdict), `net_wireless_dongle`, `net_pcie_nic` (no network at all); `speed_minus_one_zero_garbage_or_missing_is_none`, `pcie_thunderbolt_and_virtual_netdevs_are_skipped`, `usb_wifi_dongles_are_skipped` tests pass. Verdict unit tests cover 100 on 480, 1G on 5G, equal speeds, carrier down, unknown speed. |
| 2 | With the optional `ethtool` feature, an adapter linked below its supported maximum gets `belowAdapterMaximum` without root, naming cable, switch and router together. The probe is skipped under `--sysfs-root`, and `--no-default-features --features cli,sysfs` still builds. | VERIFIED (hardware leg is UAT) | `src/net/ethtool.rs` pure genetlink codec and `src/sysfs/ethtool.rs` rustix shell (no `unsafe` anywhere in the phase files, 200 ms recv timeout, 4 datagram cap, every failure gives `None`). Gate `#[cfg(feature = "ethtool")] if self.is_live()` in `usb_net_adapters`; `Sysfs::is_live` is true only for `Sysfs::linux()` (test `only_the_linux_handle_is_live`). `below_adapter_maximum` in `src/verdict.rs`: notice, culprit unknown, detail "The cable, the switch or router port, or the link partner can each hold an Ethernet link below the adapter's maximum"; tests cover below, equal-to-capped-advertised (nothing), USB wins. Goldens pass byte-identically with and without `--features ethtool`. `cargo build --no-default-features --features cli,sysfs` (with and without `ethtool`), `--all-features`, `--features dbus`, and `cargo +1.85 build --locked --all-features` all succeed. `Cargo.lock` gains one `rustix` line in usbeehive's own dependency list. |
| 3 | A carrier or speed change reaches the daemon through the timer refresh, or the README documents how stale the network verdict can get. | VERIFIED (daemon loop end to end is UAT) | Both paths delivered. `usbeehived` watches `net` uevents and the `run_loop_with` closure returns `net::next_refresh(&snapshot.net_adapters, now)` (5 s, only while an adapter exists, also after the initial refresh). `manager` tests `ethernet_carrier_or_speed_change_is_state_changed_only` and `ethernet_counters_and_operstate_change_nothing` pin the Devices6-only fingerprint. README "Network facts can lag" documents daemon, `--watch` and capture staleness. |

**Score:** 3/3 roadmap criteria verified; 1 behavior-dependent leg (daemon loop timing) present and wired but not exercised end to end (routed to human verification).

### Plan must-haves (spot check beyond the roadmap)

| Truth | Status | Evidence |
|-------|--------|----------|
| Kernel values folded: speed -1/0 none, duplex only with a negotiated link, counters saturate, missing files never panic (D-01, D-04) | VERIFIED | `fold_*` in `src/sysfs/net.rs`; 15 tests in `tests/net_adapters.rs` pass |
| Hub culprit only from the entry's own `data_rate` attribution (D-07); remedy-free text | VERIFIED | `network_hub_culprit_follows_data_rate`, `assert_remedy_free` |
| Deterministic pick with two netdevs on one USB device | VERIFIED | `pick_for_usb_is_deterministic`, `two_netdevs_on_one_usb_device_pick_carrier_up` |
| `build_summaries` signature kept; `build_summaries_with_net` and `Snapshot.net_adapters` exist | VERIFIED | `build_summaries_without_net_carries_no_network`; `net_adapters` on `Snapshot` (`manager.rs:31`) |
| Devices6 tokens via explicit match arms (4.33, 4.34), no raw kernel strings; `Features` has `network`, `verdict:network`, `ethtool` only when built with it | VERIFIED | `src/dbus/v6/network.rs`; cfg-aware exact-list test in `dbus_v6_interface.rs` |
| Devices5 frozen | VERIFIED | `git diff master -- tests/dbus_interface.rs` empty |
| Pre-existing goldens unchanged | VERIFIED | `git diff master --name-status -- tests/golden` shows only added files: 24 = 6 `net_*` scenarios x 4 renderings; no modified or deleted golden |
| Docs: README, CHANGELOG `[Unreleased]`, AGENTS.md updated; version stays 0.12.1 | VERIFIED | diff reviewed; `Checking usbeehive v0.12.1` |

### Required Artifacts

| Artifact | Status | Details |
|----------|--------|---------|
| `src/net.rs` | VERIFIED | `NetAdapter`, `pick_for_usb`, `speed_label`, `NET_REFRESH_INTERVAL`, `next_refresh`; used by manager, summary, output, daemon |
| `src/sysfs/net.rs` | VERIFIED | `usb_net_adapters`, called from `manager.rs:450` |
| `src/net/ethtool.rs` | VERIFIED | 8 codec tests (request layout, nested family reply, bad replies, bit table) |
| `src/sysfs/ethtool.rs` | VERIFIED | live loopback (EOPNOTSUPP), missing interface (ENODEV), invalid name tests pass |
| `src/dbus/v6/network.rs` | VERIFIED | registered via `SECTION_BUILDERS` and `FEATURES` |
| `src/verdict.rs` network producer | VERIFIED | in `PRODUCERS` |
| `tests/net_adapters.rs`, six `tests/golden/net_*` scenarios | VERIFIED | all present and passing |

### Key Link Verification

| From | To | Status |
|------|----|--------|
| `sysfs/manager.rs` | `usb_net_adapters` -> `build_summaries_with_net` -> `Snapshot.net_adapters` | WIRED (`manager.rs:450-464`, `:531`) |
| `usbeehived.rs` | `net::next_refresh` and `DAEMON_SUBSYSTEMS = ["usb","typec","net"]` | WIRED (test asserts the list) |
| `sysfs/net.rs` | `sysfs/ethtool.rs` via `is_live` | WIRED |
| `sysfs/ethtool.rs` | `net/ethtool.rs` codec | WIRED |
| `verdict.rs` | `NetAdapter.advertised_max_mbps` | WIRED |
| `manager` fingerprint | `SnapshotDiff.state_changed` -> `plan_v6` `DevicesChanged changed` | WIRED, unit-tested |

### Data-Flow Trace (Level 4)

Netdev sysfs files -> `read_adapter` -> `NetAdapter` -> `DeviceSummary.network` (joined by `pick_for_usb` on bus_port) -> CLI/JSON, `network` verdict and the Devices6 section. All produced from fixtures with real values in the goldens (FLOWING). Live run on this machine (`./target/debug/usbeehive --json`) emitted a real `network` object for the r8152 adapter: `ifname enxd0c24e46d390`, `operstate down`, `carrier false`, `adapterMaxMbps 1000` (from the live ethtool probe), with `speed` -1 and the no-link `half` duplex correctly suppressed.

### Behavioral Spot-Checks

| Check | Command | Result |
|-------|---------|--------|
| NET-01 integration | `cargo test --test net_adapters` | 15 passed |
| Lib net tests | `cargo test --lib net` | 28 passed |
| Lib net tests with ethtool | `cargo test --features ethtool --lib net` | 28 passed; `--lib ethtool`: 11 passed (incl. live-kernel socket tests) |
| Goldens | `cargo test --test golden`, same with `--features ethtool` | 29 passed both |
| Full suites | `cargo test --features dbus`; `cargo test --features ethtool` | all pass (455 and 379 lib tests, no failures) |
| Gate | `cargo fmt --check`; `cargo clippy --all-targets` and `--all-features -D warnings`; `RUSTDOCFLAGS=-D warnings cargo doc --all-features`; MSRV `cargo +1.85 build --locked --all-features` | clean |
| Live ethtool probe | `./target/debug/usbeehive --json` built with `--features ethtool` on a real r8152 adapter | `adapterMaxMbps: 1000` returned without root |

### Requirements Coverage

| Requirement | Status | Evidence |
|-------------|--------|----------|
| NET-01 | SATISFIED | sysfs join, `usb_link_limits`, CLI/JSON/Devices6, goldens |
| NET-02 | SATISFIED in code, hardware UAT pending | ethtool feature, `below_adapter_maximum`, live-root gate, staleness timer plus README |

No orphaned requirements for Phase 6.

### Anti-Patterns Found

None. No TBD/FIXME/XXX/TODO markers added; the only `unwrap()` hits are inside test code; no `unsafe` in the new files.

### Human Verification Required

1. **Cabled USB 2.5 GbE (or 1 GbE) adapter on a USB 2 port.** Run `usbeehive --list`, `--json` and read Devices6 with `busctl`. Expected: speed/duplex/carrier/operstate shown, `usb_link_limits` notice in all three. Why human: the only adapter here has no carrier; also confirms assumption A4 across real drivers.
2. **`--features ethtool` with a cabled adapter linked below its maximum** (for example a 1 GbE adapter on a 100 Mbps port). Expected: `below_adapter_maximum` naming cable, switch and router together, no root. The probe itself works live (see spot-check), but a below-maximum link needs a partner.
3. **Daemon refresh while a cable is plugged and unplugged.** Expected: Devices6 `DevicesChanged` `changed` within about 5 s, Devices5 silent.

### Gaps Summary

No gaps. Every roadmap success criterion is delivered in code, wired, and pinned by passing tests and goldens. Devices5 test file and all pre-existing goldens are untouched. Only real-hardware confirmation (carrier-up adapter, below-maximum link, daemon timing) remains.

---

_Verified: 2026-12-07_
_Verifier: Claude (gsd-verifier)_
