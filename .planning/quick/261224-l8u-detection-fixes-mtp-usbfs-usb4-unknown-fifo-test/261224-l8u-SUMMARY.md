---
phase: quick-261224-l8u
plan: 01
status: complete
subsystem: detection
tags: [usb, mtp, usb4, devices6, sysfs]
requires: []
provides:
  - "MTP phone rule that accepts no driver or `usbfs`"
  - "`Topology::usb4_active` is `None` where an unplaced USB4 dock could sit"
  - "A test with a real named pipe for the regular-file check"
affects: [typec.usb4_active, device_class, icon]
key-files:
  created: []
  modified:
    - src/summary/usb.rs
    - src/topology.rs
    - src/sysfs/reader.rs
    - tests/dbus_v6_interface.rs
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
    - CHANGELOG.md
decisions:
  - "A port with its own connector link and no router behind it keeps a certain false; only ports without a link become unknown"
  - "No guess by elimination: a single unlinked port with a partner stays unknown, not true"
  - "No changelog entry for the MTP fix: only unreleased code had the fault"
requirements: [QUICK-261224-l8u]
plan_head_before: 6bb00e5
plan_head_after: 8af97e9
commits: 3
completed: 2026-12-24
---

# Quick 261224-l8u: Detection fixes (MTP through usbfs, unplaced USB4 dock, FIFO test) Summary

A phone stays a phone while a program holds its MTP interface through `usbfs`, Devices6 leaves
`typec.usb4_active` out where an unplaced USB4 dock could sit, and the named-pipe protection has a
test that fails without it.

| Task | Finding | Commit | Files |
|---|---|---|---|
| 1 | Phone lost while MTP is open (Major) | c4f70ed | src/summary/usb.rs |
| 2 | `usb4_active` a certain `false` for an unplaced dock (Minor) | ce9d6b7 | src/topology.rs, tests/dbus_v6_interface.rs, spec, CHANGELOG |
| 3 | FIFO protection without a test that can fail (Nit) | 8af97e9 | src/sysfs/reader.rs |

## Each test seen failing first

**Task 1**, new rows on the unfixed code, exit 101:

```
a_phone_vendor_with_a_vendor_interface_is_not_a_phone_by_itself ... FAILED
  left: Unknown
 right: Phone
```

This is the first new row (MTP alone on `usbfs`). The assertion stops there, so the row with the
extra `cdc_acm` interface was not seen failing on its own. The printer row is a guard that holds
before and after.

**Task 2**, unfixed code, both exit 101:

```
usb4_active_is_true_only_on_the_port_with_the_usb4_router ... FAILED
  left: [Some(false), Some(false), None]
 right: [Some(false), None, None]
usb4_active_is_left_out_when_the_kernel_does_not_place_the_dock ... FAILED
  assertion failed: !typec("typec:port1").contains_key("usb4_active")
```

The library test stopped at the two-domain case, which comes first. The case with the dock on
adapter 3 was seen failing through the Devices6 test, which uses the same setup.

**Task 3**, with the regular-file check in `read_capped` replaced by a check that the metadata
exists, under `timeout 60`: exit 101 after 5 s, no hang.

```
only_regular_files_are_attributes ... FAILED
  left: Err(Timeout)
 right: Ok((None, None))
```

The mutation is gone; the committed `read_capped` is unchanged.

## Verification

All on the final code, exit 0:

- `cargo test --no-default-features --features cli,sysfs` (all targets)
- `cargo test --features dbus --lib --test dbus_v6_interface --test dbus_interface --test golden --test live_events`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `cargo doc --no-deps --all-features` with `-D warnings`
- `cargo fmt --all --check`
- `tests/dbus_interface.rs`, `tests/golden`, `Cargo.toml` and `Cargo.lock` are unchanged since 6bb00e5

Not run: `scripts/gate.sh` (runs once for the whole batch) and `scripts/dbus-smoke.sh`
(no change under `src/dbus/`).

## Deviations from Plan

- The tests for all three tasks ran in one queued job, and the commits followed it. The Task 3
  mutation therefore ran before its commit instead of after. The green runs cover the three
  changes together, not each commit by itself.
- `scripts/gate.sh` from the plan's verification is left to the batch.

No D-Bus name, member, signature, key or token changed. No stubs, no new dependency.

## Self-Check: PASSED
