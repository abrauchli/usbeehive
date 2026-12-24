---
phase: quick-261223-lio
plan: 01
status: partial
subsystem: sysfs
tags: [sysfs, typec, usb, power, snapshot-diff]
requirements: [QUICK-261223-lio]
key-files:
  created:
    - tests/golden/usb_low_speed_keyboard.{tree.txt,list.txt,json,model.json}
    - tests/golden/typec_dock_both_halves.{tree.txt,list.txt,json,model.json}
  modified:
    - src/sysfs/{reader,usb,typec,power,thunderbolt,net,capture,manager}.rs
    - src/{usb,bos,datalink,output,typec,topology,fault,power}.rs
    - tests/{usb_enumeration,typec_pd_scenarios,dbus_v6_interface,golden,battery_scenarios,fixture_builder}.rs
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
    - CHANGELOG.md
plan_head_before: e20cf9b
plan_head_after: 3b732eb
commits: 11
---

# Quick 261223-lio: sysfs readers, Type-C joins and snapshot diff

All code changes of the three tasks are committed. The final verification run of
Task 3 was stopped in the queue, before it started, because of a machine shutdown.

## Missing

Run at `3b732eb` (the Task 3 verify command):

- `cargo test --lib --test typec_pd_scenarios --test golden`
- `cargo test --no-default-features --features dbus --lib --test live_events --test dbus_v6_interface`
- `cargo fmt --all --check`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` (not run at all in this item)

What did run on the last code change: `--lib` (823), `golden` (76), and with only
`dbus` `--lib` (956), `dbus_v6_interface` (48) and `live_events` (17), all passed.
After that run only a comment in `src/sysfs/manager.rs` was rewrapped.
`typec_pd_scenarios` (9) last passed at `e1bc21b`. Clippy over all features was
last clean on the tree of `55c3049`, so the four code commits after it have not
been linted.

The release gate and `scripts/dbus-smoke.sh` were not run either; the gate is
planned once, after the batch.

## Commits

| Commit | Findings | What |
|---|---|---|
| `2166d7b` | 2, 7 | Low-Speed devices report speed 2, prose says 1.5 Mbps |
| `36bdb15` | 12 | Attributes only from regular files up to 64 KiB |
| `51c8c6c` | 8 | Each USB attribute read once |
| `89fedc1` | 15 | Shared `named_subdirs` |
| `c6f0a59` | 1 | Port joined to the fastest enumerated half of a dock |
| `55c3049` | 6 | UCSI supply by the port's rank within its controller |
| `e979968` | 13 | One bus-port name check |
| `63470f2` | 14 | `altmode_dirs` |
| `e1bc21b` | 5 | Sink PDOs read their operational values |
| `0613239` | 4 | `verdict_updated` docs |
| `3b732eb` | 9, 10, 11 | One id map in `Snapshot::diff`, duplicate check removed |

Finding 3 is not fixed here: 261223-lin did it. `Topology::usb4_active` exists and
feeds Devices6, its change fingerprint and the CLI; Devices5 stays system-wide.

## Major findings, seen failing first

- `low_speed_device_reports_its_speed`: `left: 0, right: 2`.
- `dock_port_is_judged_by_its_superspeed_half`:
  `left: Some((Degraded, 480)), right: Some((Fine, 10000))`.
  `dock_without_its_superspeed_half_stays_degraded` passed before and after.

The tests for findings 5 and 6 were also seen failing; `port1` read its
neighbor's 20 V.

## Verification that ran

- Task 1 command, complete: passed (lib 816, capture 10, golden 75,
  typec_pd_scenarios 7, usb_enumeration 20, `cargo check` over all features).
- Task 2 command, complete: passed (lib 822, capture 10, golden 76,
  net_adapters 17, typec_pd_scenarios 9; with `dbus`: lib 955,
  battery_scenarios 85, dbus_interface 15, dbus_v6_interface 48, live_events 17).
- `strace` on the host: `idVendor` is opened once per device.
- `tests/dbus_interface.rs`, `src/dbus/`, `Cargo.toml` and `Cargo.lock` are
  unchanged; the only golden files touched are the eight new ones.

## Deviations from the plan

- `tests/battery_scenarios.rs` was edited, which the plan did not list. Two
  scenarios brought a second UCSI supply online without its port, so the rank
  rule gave that supply to `port1`. The fixture now writes `port0` too, and the
  two tests look up `typec:port1` by id. Their assertions are unchanged.
- The CHANGELOG entry for sink PDOs names `SnapshotJson` as well: the plan said
  library users only, but the serialized model carries `sink_capabilities`.

## Not confirmed on hardware

UCSI controllers without an ACPI name (`pmic_glink`, I2C) are covered by a
fixture only.
