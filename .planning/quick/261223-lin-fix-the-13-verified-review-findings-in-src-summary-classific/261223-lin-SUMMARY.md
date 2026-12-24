---
phase: quick-261223-lin
plan: 01
subsystem: summary, classification, topology, capture
tags: [typec, pd, usb4, usb-class, capture, dbus]
status: complete
completed: 2026-12-24
requires: []
provides:
  - "`DeviceSummary::is_sourcing`, `live_status`, `live_power`, `charging_verdict`"
  - "`Topology::usb4_active`, `DeviceSummary::usb4_active`"
  - "`UsbDevice::function_class_names`"
affects: [CLI text and JSON, Devices6 values, Devices5 values of ports without USB PD, device classes, captures]
key-files:
  created:
    - tests/golden/dual_role_partner_sourcing.tree.txt
    - tests/golden/dual_role_partner_sourcing.list.txt
    - tests/golden/dual_role_partner_sourcing.json
    - tests/golden/dual_role_partner_sourcing.model.json
  modified:
    - src/summary/mod.rs
    - src/summary/typec.rs
    - src/summary/usb.rs
    - src/summary/thunderbolt.rs
    - src/display.rs
    - src/topology.rs
    - src/thunderbolt.rs
    - src/usb.rs
    - src/output.rs
    - src/sources.rs
    - src/verdict.rs
    - src/main.rs
    - src/dbus/v6.rs
    - src/dbus/v6/power.rs
    - src/dbus/v6/typec.rs
    - src/dbus/v6/trust.rs
    - src/sysfs/capture.rs
    - src/sysfs/manager.rs
    - src/sysfs/thunderbolt.rs
    - tests/battery_scenarios.rs
    - tests/capture.rs
    - tests/dbus_v6_interface.rs
    - tests/golden.rs
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
    - README.md
    - AGENTS.md
    - CHANGELOG.md
decisions:
  - "The kernel's power role decides the direction for Devices6 and the CLI; the frozen Devices5 fields stay as they were"
  - "USB4 on a port is unknown, and the Devices6 key absent, when the kernel ties no router to a port and several ports have a partner"
  - "USB interface files are captured by whitelist, not by strip list"
plan_head_before: b3df099
plan_head_after: e20cf9b
commits: 9
---

# Quick 261223-lin: summary, classification, topology and capture Summary

A phone or power bank the laptop powers no longer reads as a charger, a port
without USB PD reports its Type-C current level instead of an invented
contract, and USB4 is reported on the port that carries it. All 13 findings
are fixed, none skipped.

## Commits

| Commit | Findings |
|---|---|
| e0dea1d refactor(summary): drop the cable speed trigger that could never fire | 4, 13 |
| 5f59c93 fix(summary): never show a partner the laptop powers as a charger | 1 (Major) |
| b56ff6f fix(summary): infer no contract while a port runs without USB PD | 3 |
| 79d9d84 fix(topology): report USB4 only on the port that carries the link | 2 |
| 31a3e6f fix(usb): classify dongles, NCM and RNDIS adapters and gaming mice | 5, 6, 7 |
| f4e3b93 fix(usb): name the functions of a class 0xEF composite device | 8 |
| 0b793ac fix(capture): leave out printer serial numbers and peer hostnames | 9, 10, 11 |
| 9141dc5 refactor(dbus): take the trust tokens from one place | 12 |
| e20cf9b style(capture): drop a needless borrow in a test | clippy fix for 0b793ac |

## Seen failing on the unfixed code

- **Finding 1**: `a_power_role_swap_reaches_devices6_only`,
  `a_port_that_powers_a_dual_role_partner_is_published_as_the_source`
  (`"charging"` instead of `"sourcing"`) and
  `source_role_port_on_battery_is_not_on_battery_with_charger`
  (verdict "Charging at up to 7W").
- **Finding 3**: `a_pd_charger_without_a_contract_reports_the_typec_current_level`
  (`contract_mw` 15000 instead of 0).

The tests of the other findings were only run with their fix in place.

## Golden changes

- New scenario `dual_role_partner_sourcing` (4 files). Its model file shows
  the unchanged Devices5 fields (`Charging`, `Sink`), its JSON the live ones.
- `one_port_own_pd_node.json`: `powerRole` `DualRole` to `Source`; that port
  powers its partner.
- `hub_over_budget` (list, JSON, model): "Genesys Logic · Miscellaneous" to
  "Genesys Logic · Video".

## D-Bus

No interface member, key or token changed, and `tests/dbus_interface.rs` is
unmodified. Published values change:

- Devices5: finding 3 corrects `power_in_mw`, `contract_mw`, the active
  profile index and `charging_diag` of a port without USB PD, and its status
  and role when it powers the partner. Findings 5 to 8 change device classes,
  icons, subtitles and some headlines.
- Devices6: the same, plus the live direction (finding 1) and the per-port
  `typec.usb4_active` (finding 2).

## Deviations from Plan

- The `hub_over_budget` goldens change with finding 8. The plan expected no
  golden change there, but an earlier item had added a class 0xEF webcam.
- The tasks were split into eight commits, one per subject.
- The first run of the commit script put the new golden files into the first
  commit. The eight local, unpushed commits were rebuilt with
  `git reset --soft` so that the files sit with their scenario. The final tree
  did not change.

## Verification

- Each of the eight states was tested before it was committed: library,
  binaries, `battery_scenarios`, `typec_pd_scenarios`, `dbus_interface`,
  `dbus_v6_interface`, `usb_enumeration`, `net_adapters`, `capture`,
  `cli_smoke`, `live_events` and `golden`. All passed. In the run of the first
  state no new golden file existed yet.
- On the final code: `cargo test --all-features` (1332 passed), `cargo fmt
  --check`, clippy with `-D warnings` for all features, `dbus` only and the
  defaults.
- `cargo test --no-default-features`, rustdoc with `-D warnings` for all
  features and `scripts/dbus-smoke.sh` on a private bus passed before the last
  commit, which changes one line of a unit test.
- Clippy did not run on the intermediate commits; 0b793ac and 9141dc5 fail it
  with `-D warnings` on the borrow the last commit removes.
- Fixtures only: no real dual-role partner, USB4 dock or USB printer was used.
- The full release gate was not run; it runs once for the whole batch.

## Noticed, not changed

The CLI list still titles the profiles of a partner the laptop powers "Charger
profiles". The values are what the partner advertises, but it is no charger
at that moment.

## Self-Check: PASSED
