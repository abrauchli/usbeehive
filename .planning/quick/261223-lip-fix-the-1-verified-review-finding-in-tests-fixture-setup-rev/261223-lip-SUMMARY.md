---
phase: quick-261223-lip
plan: 01
status: complete
subsystem: tests
tags: [tests, fixtures, golden, devices6]
requirements: [QUICK-261223-lip]
key-files:
  created: []
  modified:
    - tests/{fixture_builder,golden,dbus_v6_interface,live_events,usb_enumeration,battery_scenarios}.rs
plan_head_before: 9307ed5
plan_head_after: 1b960ad
commits: 2
---

# Quick 261223-lip: shared test fixtures in one place

The `usb_behind_hub` golden and the Devices6 adapter-behind-hub tests now build
their sysfs tree with the same function from `tests/fixture_builder.rs`. The six
test files are 170 lines shorter in total (177 added, 347 removed).

## Commits

| Commit | What |
|---|---|
| `8b5b218` | `HUB_IFACE`, `root_hub`, `BOS_LAN_SUPERSPEED`, `BOS_LAN_SS_FLOOR` and `write_adapter_behind_usb2_hub` shared |
| `1b960ad` | `fixed_pdo` shared; the Devices6 EPR charger tree is now `write_epr_charger_with_ucsi` |

The copies were compared by exact text before removal. They were identical apart
from doc comments, names and the two parameters of the adapter tree, and no
earlier item of the batch had added another copy.

Kept on purpose: the frozen `tests/dbus_interface.rs` with its own
`BOS_LAN_SUPERSPEED`, the EPR tree without a UCSI supply in
`tests/battery_scenarios.rs`, and the two `fixed` closures that write 0 mW.

## Verification

- Task 1: `golden` 76, `dbus_v6_interface` 48, `live_events` 17,
  `usb_enumeration` 20, `dbus_interface` 15 and `battery_scenarios` 85 passed.
- Task 2: `golden` 76, `dbus_v6_interface` 48 and `battery_scenarios` 85 passed;
  `cargo fmt --all --check` and clippy over all targets and features are clean.
- No change under `tests/golden`, `tests/dbus_interface.rs` or `src`.

The release gate runs once, after the batch.

## Deviations from Plan

- The passing counts were not measured before the change. The baseline is the
  number of `#[test]` functions per file at `466a103`; it equals the passing
  count of every suite, before and after.
- `9307ed5`, a CI-only commit from another session, landed on `master` before
  the first commit of this item. It touches none of these files.

## Self-Check: PASSED
