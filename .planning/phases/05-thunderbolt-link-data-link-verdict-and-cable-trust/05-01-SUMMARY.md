---
phase: 05-thunderbolt-link-data-link-verdict-and-cable-trust
plan: 01
subsystem: thunderbolt
status: complete
tags: [thunderbolt, usb4, xdomain, devices6, devices5-freeze, cli, goldens]
requires: []
provides:
  - "tb:<route> entries (Category::ThunderboltDevice / ThunderboltPeer) built by DeviceSummary::from_thunderbolt_router_in"
  - "summary::is_devices5_id, the single Devices5 membership test"
  - "thunderbolt::parse_tb_lane_speed_mbps, TbClass, tb_class, ThunderboltRouter::link_mbps / class"
  - "ThunderboltRouter link fields: rx/tx lane speed, rx/tx lanes, authorized, key_present, xdomain"
  - "Devices6 link.rx_lanes/tx_lanes/rx_lane_speed_mbps/tx_lane_speed_mbps/tb_generation/tb_class/xdomain, topology.tb_route/tb_depth/tb: parent_id, Features thunderbolt"
  - "reader::read_all_attrs_except; sysfs::thunderbolt::PRIVATE_ATTRS shared with capture"
affects: [05-02, 05-03, 05-04, 05-05]
tech-stack:
  added: []
  patterns:
    - "Devices6-only entry kinds filtered off Devices5 through is_devices5_id (Phase 7 drm: can reuse it)"
    - "New DeviceSummary fields reachable from Serialize get #[serde(skip)]"
key-files:
  created:
    - src/summary/thunderbolt.rs
    - tests/golden/tb_dock_gen3_40g.{tree.txt,list.txt,json,model.json,list-raw.txt,json-raw.json}
    - tests/golden/tb_xdomain_peer.{tree.txt,list.txt,json,model.json}
    - tests/golden/tb_chain_two_routers.{tree.txt,list.txt,json,model.json}
  modified:
    - src/thunderbolt.rs
    - src/sysfs/thunderbolt.rs
    - src/sysfs/reader.rs
    - src/sysfs/capture.rs
    - src/sysfs/manager.rs
    - src/summary/mod.rs
    - src/summary/typec.rs
    - src/summary/usb.rs
    - src/topology.rs
    - src/output.rs
    - src/dbus/v5.rs
    - src/dbus/emit.rs
    - src/dbus/v6.rs
    - src/dbus/v6/link.rs
    - src/dbus/v6/topology.rs
    - src/dbus/v6/identity.rs
    - src/bin/usbeehived.rs
    - tests/fixture_builder.rs
    - tests/golden.rs
    - tests/dbus_v6_interface.rs
decisions:
  - "Thunderbolt private attributes (key, unique_id, boot_acl) are skipped before reading via reader::read_all_attrs_except, so the key file is never opened (stronger than read-then-retain)"
  - "is_host is now route 0 from the checked route grammar (parse_tb_route made pub(crate)); an XDomain peer is never a host"
  - "TB entries print in the tree view right after the Type-C block, before the blank line and the USB tree"
  - "CLI JSON thunderbolt object omits generation for XDomain peers (absent fact, kernel publishes none)"
metrics:
  duration: "~9 min"
  completed: 2026-12-08
  tasks: 3
  files: 35
actuals:
  tokens: 19000
  tasks: 3
  commits: 3
plan_head_before: 24041dc13d94692fbc90666a8dbb7f86581aed7b
plan_head_after: 1dba4297ff3ec3f41d993e77429c24eaff5eaef6
---

# Phase 5 Plan 01: Thunderbolt routers and XDomain peers as tb: entries Summary

Non-host Thunderbolt/USB4 routers and XDomain peers are now `tb:<route>` entries with per-lane speed, lane count, aggregate Mbps and a "class" label (never a bare "Thunderbolt 4/5"), rendered in the CLI tree, list and JSON views and published on Devices6 with link and route-derived chain keys, while every Devices5 surface filters them out and stays byte-identical.

## Tasks

| Task | Name | Commit | Key files |
|------|------|--------|-----------|
| 1 (tracer) | Depth-1 router becomes a `tb:0-1` entry end to end | cbd1233 | src/thunderbolt.rs, src/sysfs/thunderbolt.rs, src/summary/thunderbolt.rs, src/output.rs, src/dbus/v5.rs, src/dbus/emit.rs, tests/golden/tb_dock_gen3_40g.* |
| 2 | Keep XDomain peers, skip services and retimers | e8a7203 | src/sysfs/thunderbolt.rs, src/topology.rs, tests/fixture_builder.rs, tests/golden/tb_xdomain_peer.* |
| 3 | Devices6 TB link and chain keys, Features `thunderbolt`, daemon watches the subsystem | 1dba429 | src/dbus/v6/{link,topology,identity}.rs, src/dbus/v6.rs, src/bin/usbeehived.rs, tests/dbus_v6_interface.rs, tests/golden/tb_chain_two_routers.* |

Tracer feedback gate: interactive mode, `human_verify_mode` default `end-of-phase`, automated-only `<verify>`; re-ran it after Task 1 (all four commands green), then expanded.

## What was built

- `ThunderboltRouter` gains `rx/tx_lane_speed_mbps`, `rx/tx_lanes` (1..=255 only), `authorized: Option<bool>` (absent is not false), `key_present` (presence only) and `xdomain`; `link_mbps()` uses `checked_mul`. `parse_tb_lane_speed_mbps` is tolerant (non-finite, <= 0, >= 1000 Gb/s, missing unit give `None`). `tb_class` follows RESEARCH Pattern 2; labels: "Thunderbolt 1/2 class", "USB4 20 Gbps class", "USB4 40 Gbps (Thunderbolt 4 class)", "USB4 80 Gbps (Thunderbolt 5 class)", "unknown class".
- Enumeration checks the kernel name grammar first, so `0-1.1` services and `0-0:1.1` retimers never become entries; a generation-less entry is kept as an XDomain peer when `maxhopid` exists or `uevent` has the exact line `DEVTYPE=thunderbolt_xdomain`.
- `build_summaries` pushes one entry per non-host router after the USB loop; `transport.usb4` logic untouched.
- Devices5 filter (D-26): `ListDevices`, `SnapshotJson`, `DeviceCount`, `Refresh`'s count and `plan_v5` (added/removed/changed and the two data-rate id loops) skip `tb:` ids. Devices6 lists everything.
- CLI: magenta headline, "Thunderbolt link: 2 × 20 Gb/s (USB4 40 Gbps (Thunderbolt 4 class))", "Route 0-301, depth 2", "Host-to-host (XDomain) link"; raw list view falls back to the router's raw attributes; JSON `thunderbolt` object (route, depth, generation, lanes, lane speeds, class, xdomain, raw).
- Devices6: link keys (spec 4.37 tokens through `tb_class_token`), topology `tb_route`/`tb_depth`/`parent_id` (`tb:` parent only when the parent is not a host router), `identity.device_class` only for USB devices and hubs, Features appends `thunderbolt`, `DAEMON_SUBSYSTEMS` gains `thunderbolt`.

## Tests

- `cargo test`: 456 passed, 0 failed
- `cargo test --no-default-features`: 266 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 518 passed, 0 failed
- New tests: thunderbolt.rs (lane-speed parse, tb_class, labels, link_mbps), sysfs/thunderbolt.rs (`key_content_is_never_in_raw_attributes`, `reads_lanes_speed_and_authorized`, `xdomain_peers_are_kept`, `xdomain_detected_from_uevent_devtype`, `services_and_retimers_are_skipped`), summary/thunderbolt.rs (2), manager.rs `non_host_routers_become_tb_entries`, emit.rs `plan_v5_skips_tb_ids`, v6/link.rs (3), v6.rs category tokens and features list, dbus_v6_interface `thunderbolt_entries_carry_link_and_chain_keys`, goldens `tb_dock_gen3_40g`, `tb_xdomain_peer`, `tb_chain_two_routers`.
- Also green: `cargo clippy --all-targets [--all-features] -- -D warnings`, `cargo fmt --all --check`, both rustdoc lines with `-D warnings`, `cargo +1.85 build --locked --all-features`, `scripts/dbus-smoke.sh` ("dbus-smoke: OK").
- Guards: `tests/dbus_interface.rs` unchanged since f19f754 and green (15 passed); no existing `*.model.json` golden modified; no `SHOULD-NOT-SHOW` sentinel in any golden; no "Thunderbolt 4/5" without "class" in any text golden.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Security] The `key` file is skipped before reading, not read and then dropped**
- **Found during:** Task 1
- **Issue:** The plan's `read_all_attrs` + `retain` still opens and reads `key` (as root it holds the secure-connect key), contradicting the must-have "the key file content is never read".
- **Fix:** New `reader::read_all_attrs_except(dir, skip)`; `read_all_attrs` delegates to it. `from_sysfs` uses it with `PRIVATE_ATTRS`. The acceptance mutation "drop the retain" maps to "drop the skip list".
- **Files:** src/sysfs/reader.rs, src/sysfs/thunderbolt.rs
- **Commit:** cbd1233

**2. [Rule 1 - Bug] Stale `0-1-1` route in the enumeration unit test**
- **Found during:** Task 2
- **Issue:** `enumerates_host_and_device_routers` used `0-1-1`, not a kernel name (`"%u-%llx"`); the route grammar check rightly rejects it.
- **Fix:** Test uses `0-301`; doc examples on `ThunderboltRouter` fixed the same way.
- **Commit:** e8a7203

**3. [Rule 3 - Blocking] `parse_tb_route` made `pub(crate)`**
- **Found during:** Task 2
- **Issue:** The plan wants the domain from the same checked grammar; the parser was private to `topology.rs`.
- **Fix:** One-word visibility change plus a doc line (shared file kept to a minimal, additive edit).
- **Commit:** e8a7203

**4. [Rule 3] `DeviceManager` import in `src/dbus/v5.rs` was `#[cfg(test)]`**
- **Found during:** Task 1 (the Devices5 filter helper needs it in non-test builds). Made unconditional. Commit cbd1233.

### Acceptance-criterion notes (no code change)

- Task 2 `grep -c "U+202E" tests/golden/tb_xdomain_peer.tree.txt` expects >= 1, but CLI text escapes bidi controls through `term()` as `\u{202E}` (same as the existing `hostile_strings` golden); the `⟦U+202E⟧` form only appears where the harness normalizes raw output (the JSON view). The tree view carries `Example\u{202E}Corp` (marked, not raw), so the intent holds; the literal grep returns 0.
- Task 1 GUARD MUTATION "remove `#[serde(skip)]` from `tb_router`": `model.json` now serializes only Devices5 entries, so this mutation no longer changes any golden; the skip still keeps `ThunderboltRouter` (which carries `unique_id`) out of any serialized `DeviceSummary`.
- TDD tasks 2 and 3 committed RED and GREEN together (one commit per task, as the plan's commit instructions say); RED was observed for Task 2 (3 failing tests before the implementation).

## Inferred decisions

- Tree view: TB entries follow the Type-C block without blank lines between them, mirroring Type-C ports.
- Lane speeds that are not whole Gb/s render with one decimal ("12.5 Gb/s").
- CLI JSON omits `generation` when it is 0 (XDomain), matching the Devices6 `tb_generation` rule.
- `plan_v5` also filters the two data-rate id loops (TB entries carry no data-rate assessment today, so this only future-proofs the freeze).
- CHANGELOG is left to plan 05-05, which owns the Phase 5 CHANGELOG entry.

## Known Stubs

None. `from_thunderbolt_router_in` takes an unused `_ctx` on purpose: plan 05-03 reads it for the Thunderbolt data link.

## Pending human UAT

- Hardware: on a machine with a Thunderbolt 3/4 dock, check the dock renders as its own entry with the right lanes, speed and class, and that `tb:` entries appear on Devices6 only (`gdbus call ... Devices6.ListDevices` vs `Devices5.ListDevices`).
- Hardware: with two laptops linked over Thunderbolt (XDomain), check the peer appears as `thunderbolt_peer` and no `0-1.1` service entry appears.
- Hardware: a daisy chain (dock + downstream device) shows depth 2 and `parent_id tb:0-1`; the one-hex-byte-per-hop route assumption stays unverified until then.
- Hot-plug: plugging a TB device refreshes `usbeehived` via the new `thunderbolt` udev subsystem.

## Self-Check: PASSED

- Files: src/summary/thunderbolt.rs, all 14 new golden files present.
- Commits cbd1233, e8a7203, 1dba429 are ancestors of HEAD.
