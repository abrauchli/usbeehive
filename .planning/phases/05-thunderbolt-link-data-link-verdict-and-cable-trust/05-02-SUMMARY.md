---
phase: 05-thunderbolt-link-data-link-verdict-and-cable-trust
plan: 02
subsystem: datalink
status: complete
tags: [data-link, verdict, usb, devices6, cli, goldens]
requires: ["05-01"]
provides:
  - "src/datalink.rs: Ceilings, LinkPath, DataLinkCode, DataLinkVerdict, classify, assess_port, cable_ceiling_mbps, caps_host_to_usb2, same_tier, meaningfully_slower, producer"
  - "DeviceSummary.data_link (serde-skipped) on the Type-C port entry and on the USB device its partner enumerated as"
  - "Topology::companion_root_hub; TypeCPort.usb_capability (serde-skipped)"
  - "Devices6 verdict family data_link (Features verdict:data_link), link.host_max_mbps / link.cable_max_mbps on the attached entry"
  - "CLI 'Data link' line under the port (tree and list views), CLI JSON dataLink object on the port"
affects: [05-03, 05-04, 05-05]
tech-stack:
  added: []
  patterns:
    - "Outcome computed from raw data through Topology at build time, stored on both the port and the attached entry; only the attached entry publishes it (D-04)"
    - "LinkPath carries the Thunderbolt inputs (live_tb, multi_hop, xdomain, authorized, lanes) that 05-03 fills; USB leaves them default"
key-files:
  created:
    - src/datalink.rs
    - tests/golden/usb_cable_limit_gen1_cable.{tree.txt,list.txt,json,model.json}
    - tests/golden/usb_host_limit_usb2_capability.{tree.txt,list.txt,json,model.json}
    - tests/golden/gen2x2_over_gen2_cable.{tree.txt,list.txt,json,model.json}
    - tests/golden/usb_device_limit.{tree.txt,list.txt,json,model.json}
    - tests/golden/usb_hub_limit.{tree.txt,list.txt,json,model.json}
    - tests/golden/usb_degraded_link.{tree.txt,list.txt,json,model.json}
    - tests/golden/unknown_cable_no_emarker.{tree.txt,list.txt,json,model.json}
    - tests/golden/cable_contradicts_active.{tree.txt,list.txt,json,model.json}
  modified:
    - src/lib.rs
    - src/verdict.rs
    - src/summary/mod.rs
    - src/summary/typec.rs
    - src/summary/usb.rs
    - src/summary/thunderbolt.rs
    - src/topology.rs
    - src/typec.rs
    - src/sysfs/typec.rs
    - src/output.rs
    - src/dbus/v6.rs
    - src/dbus/v6/link.rs
    - tests/fixture_builder.rs
    - tests/golden.rs
    - tests/dbus_v6_interface.rs
    - tests/golden/hostile_strings.{tree.txt,list.txt,list-raw.txt,json,json-raw.json}
decisions:
  - "CLI JSON dataLink sits on the Type-C port entry only (like the CLI line); the attached entry carries the Devices6 verdict"
  - "Fine prose names only the parties with a known ceiling ('at the full rate of the host'), never claims an unknown cable or device"
  - "Host ceiling companion lookup starts at the device on the root port (top of the hub chain), so a device behind a hub still sees the SuperSpeed half"
  - "A hub ceiling enters the comparison only when bos::attribute named the hub; culprit order device, hub, host, cable"
  - "degraded always carries companion_missing as a Bool fact (false is a known value)"
metrics:
  duration: "~35 min"
  completed: 2026-12-07
  tasks: 3
  files: 53
actuals:
  tokens: 50000
  tasks: 3
  commits: 4
plan_head_before: cb1e40a58009fa7d5292efb9a3bcf6d4c48582fa
plan_head_after: 4863a7d54709d8e50ce4a6631025cc79d35a59f9
---

# Phase 5 Plan 02: Per-port USB data-link verdict Summary

A pure classifier (`src/datalink.rs`, rule order ported from upstream WhatCable `DataLinkDiagnostic.swift`) compares host, cable, hub and device ceilings with the active USB rate and names the limiting party, shown as a "Data link" line under the Type-C port, a `dataLink` JSON object, and a Devices6 `data_link` verdict plus `link.host_max_mbps`/`cable_max_mbps` on the attached USB entry; every USB-reachable code is pinned by a golden.

## Tasks

| Task | Name | Commit | Key files |
|------|------|--------|-----------|
| 1 (tracer) | One USB port end to end on the cable_limit fixture | e35eb9f | src/datalink.rs, src/verdict.rs, src/summary/{mod,typec,usb,thunderbolt}.rs, src/output.rs, src/dbus/v6.rs, tests/golden/usb_cable_limit_gen1_cable.* |
| 2 | Table test per rule; host ceiling from both root hubs and usb_capability; Gen 2x2 lanes | bfd5014 | src/datalink.rs, src/topology.rs, src/typec.rs, src/sysfs/typec.rs, tests/fixture_builder.rs, tests/golden/{usb_host_limit_usb2_capability,gen2x2_over_gen2_cable}.* |
| 3 | hub_limit from bos::attribute, Devices6 path ceilings, per-code goldens | d4dfe9b | src/datalink.rs, src/dbus/v6/link.rs, tests/dbus_v6_interface.rs, tests/golden/{usb_device_limit,usb_hub_limit,usb_degraded_link,unknown_cable_no_emarker,cable_contradicts_active}.* |
| fix | rustdoc gate (private link, stray HTML tag) | 4863a7d | src/datalink.rs |

Tracer feedback gate: automated-only `<verify>`, `human_verify_mode` default; re-ran all four verify commands after Task 1 (green), then expanded.

## What was built

- `classify`: blocked_by_security (authorized `Some(false)` only), host_to_host, drop a host or direct-device ceiling meaningfully below the active rate (a multi-hop terminal device is kept), floor the cable on a live TB link, cable_contradicts_active, empty caps give unknown_cable, meaningfully slower gives unknown_cable or degraded (upstream `deviceExceedsActive`), then the floor with culprit order device, hub, host, cable. Named constants `SAME_TIER_LOW`, `SAME_TIER_HIGH`, `MEANINGFUL_RATIO`; no panic path on zero (zero ceilings are unknown).
- `assess_port`: active = device `speed`; host = max(own root hub, companion root hub via the root-port device's `port_peer_id`), capped at 480 by a USB 2-only `usb_capability`; cable = e-marker per-lane rate times lanes in use (`checked_mul`); device = BOS maximum; hub/limiting_hub_id/companion_missing from `bos::attribute`.
- Producer: one `PRODUCERS` line; facts per spec 7.2 row, unknown ones omitted; summary "Data link 5 Gbps: the cable's e-marker caps it at 5 Gbps; the host and device can do 10 Gbps"; detail lists the known ceilings, no remedy.
- Devices5 untouched: `data_link` and `usb_capability` are `#[serde(skip)]`; no `*.model.json` golden changed since f19f754; `tests/dbus_interface.rs` unedited and green.

## Tests

- `cargo test`: 478 passed, 0 failed
- `cargo test --no-default-features`: 280 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 535 passed, 0 failed
- New: datalink.rs (13: table test with 26 rows, same-tier band, lane-aware cable ceiling, usb_capability, companion host ceiling, producer, remedy-free prose), topology `companion_root_hub_follows_the_port_peer`, v6/link `path_ceilings_come_from_the_data_link_on_the_attached_entry`, dbus_v6_interface `data_link_verdict_and_path_ceilings_on_attached_entry` and `data_link_absent_without_a_type_c_join`, 8 golden scenarios.
- Also green: `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, both rustdoc lines with `-D warnings`, `cargo +1.85 build --locked --all-features`, `scripts/dbus-smoke.sh` ("dbus-smoke: OK").

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] CLI JSON `dataLink` duplicated on two entries**
- **Found during:** Task 3 (acceptance `grep -c '"code": "hub_limit"' usb_hub_limit.json` expects 1)
- **Issue:** Task 1's "a `dataLink` object when `data_link` is Some on any entry" put the same object on the port and on the USB device, contradicting the Task 3 count.
- **Fix:** `dataLink` only on the Type-C port entry, matching the CLI line (D-13). The 5 JSON goldens from Tasks 1-2 lost the duplicate object in the Task 3 commit.
- **Commit:** d4dfe9b

**2. [Rule 1 - Bug] "Fine" prose would claim unknown parties**
- **Found during:** Task 1 (hostile_strings knows only the host ceiling)
- **Issue:** the planned text "at the full rate of host, cable and device" is false when the cable or device ceiling is unknown.
- **Fix:** names only the known parties ("at the full rate of the host").
- **Commit:** e35eb9f

**3. [Rule 3 - Blocking] rustdoc gate**
- Public doc linked the private `host_ceiling_mbps` and wrote `<finding>` (unclosed HTML tag). Fixed in 4863a7d.

### Notes

- TDD tasks 2 and 3: the plan put the full rule order into Task 1, so the Task 2 table rows passed on first run (no porting bug found); RED was not observable for them. The companion/usb_capability tests and the Devices6 tests were written with their implementation in the same commit.
- `usb_hub_limit` models the Type-C partner's USB child as `1-1.1` behind an internal hub (the plan's fixture shape).
- `hostile_strings` (the only pre-existing golden whose partner joins a USB device) gained one "Data link: 480 Mbps — at the full rate of the host" line per text view and a port `dataLink` object.

## Inferred decisions

- Notice-severity Data link lines render yellow; info and fine lines in the normal style.
- `FEATURES` lists `verdict:data_link` after `verdict:data_rate` (family order).
- The hub finding reads "the USB 2.0 hub 1-1 caps it at 480 Mbps" (id without `usb:`, version from the hub rate).
- CHANGELOG left to plan 05-05, which owns the Phase 5 entry.

## Known Stubs

None. `LinkPath` fields `live_tb`, `multi_hop`, `xdomain`, `authorized`, `lanes` stay default on USB paths by design; plan 05-03 fills them from the Thunderbolt join. The TB entry builder sets `data_link: None` until then.

## Pending human UAT

- Hardware: a 10 Gbps USB-C SSD through a known USB 3.2 Gen 1 e-marked cable shows "Data link: 5 Gbps — the cable's e-marker caps it…" and Devices6 `usb:<dev>` carries `data_link`/`cable_limit`.
- Hardware: on a real xHCI controller, a USB 3 device that enumerates on the USB 2 root hub is not reported as host_limit (companion via `port/peer`), and a port whose `usb_capability` lists `usb2` only reads host_limit.
- Hardware: the `usb_capability` attribute format on a live UCSI/TCPM port ("usb2 [usb3] usb4") matches the token parser.

## Self-Check: PASSED

- Files: src/datalink.rs and all 32 new golden files present.
- Commits e35eb9f, bfd5014, d4dfe9b, 4863a7d are ancestors of HEAD.
