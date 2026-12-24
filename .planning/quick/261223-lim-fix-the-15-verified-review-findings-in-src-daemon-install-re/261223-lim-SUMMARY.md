---
phase: quick-261223-lim
plan: 01
subsystem: daemon, installer, report, D-Bus docs
tags: [dbus, systemd, typec, pd, report]
status: complete
completed: 2026-12-23
requires: []
provides:
  - "`Topology::pd_for_typec` with two pairing rules"
  - "`power::watts_label`"
  - "`dbus::State::set_fault_notes`"
affects: [CLI text, cable report, usbeehived startup and exit status, --install-service]
key-files:
  created:
    - tests/golden/one_port_own_pd_node.tree.txt
    - tests/golden/one_port_own_pd_node.list.txt
    - tests/golden/one_port_own_pd_node.json
    - tests/golden/one_port_own_pd_node.model.json
  modified:
    - src/topology.rs
    - src/sysfs/manager.rs
    - src/power.rs
    - src/output.rs
    - src/report.rs
    - src/usb.rs
    - src/vendor.rs
    - src/bin/usbeehived.rs
    - src/dbus/state.rs
    - src/dbus/emit.rs
    - src/dbus/mod.rs
    - src/dbus/v6.rs
    - src/watch.rs
    - src/typec.rs
    - src/thunderbolt.rs
    - systemd/usbeehived.service
    - scripts/dbus-smoke.sh
    - tests/typec_pd_scenarios.rs
    - tests/live_events.rs
    - tests/golden.rs
    - README.md
    - AGENTS.md
    - CHANGELOG.md
decisions:
  - "An unlinked PD node pairs with no port, not even as the only node of a one-port machine"
  - "The bus name is exclusive in both directions; a second daemon exits with an error"
  - "A binary path with quotes, backslashes, control characters or invalid UTF-8 is refused, because systemd rejects it even when escaped"
plan_head_before: 41e3851
plan_head_after: b3df099
commits: 5
---

# Quick 261223-lim: daemon, installer, report and D-Bus docs Summary

usbeehived enumerates before it takes an exclusive bus name and exits non-zero
on failure, a port's own PD node is no longer shown as a charger, and
`--install-service` writes a quoted `ExecStart=`. All 15 findings are fixed,
none skipped.

## Commits

| Commit | Findings |
|---|---|
| d8fd30f fix(topology): pair a PD node with a port only through a kernel link | 1 |
| 1964229 fix(power): print exact watts and amps everywhere, drop two vendor IDs | 3, 8, 9 |
| 53cea33 fix(daemon): enumerate before taking an exclusive bus name, fail visibly | 2, 4, 5, 13, 14 |
| 0bba51f fix(install): quote the binary path in the unit and restart on an update | 6, 7, 12 |
| b3df099 docs: match the module docs to one crate and add SAFETY comments in watch | 10, 11, 15 |

## Seen failing on the unfixed code

- **Finding 1**, `a_ports_own_pd_node_is_not_its_partners_charger`:
  `left: Some(PowerDeliveryPort { ... name: "pd0", ... max_source_power_mw: 15000 ... })`,
  `right: None`.
- **Finding 2**, a GLib client that reads `Generation` and `ListDevices` in its
  name-appeared callback, on a private bus: `Generation` was 0 in 15 of 30
  starts, and 2 of those listed 0 entries. With the fix: 0 of 30, always 15
  entries.
- **Finding 4**, smoke script, 5 of 5 runs: `FAIL a second usbeehived kept
  running or exited cleanly (status 124)`.

The new `Generation` check in `scripts/dbus-smoke.sh` did not fail on the
unfixed daemon here (5 script runs, plus 30 starts with the same `gdbus` calls):
starting a `gdbus` process takes longer than the enumeration. It catches the
race only on a slow or loaded machine. The deterministic guard is the unit test
`the_served_state_starts_complete_at_generation_one`; it covers `primed_state`,
not the order inside `run_daemon`.

## Golden changes

Only the four new files of `one_port_own_pd_node`. No existing golden changed,
neither from the pairing fix nor from the watts rule.

## Deviations from Plan

- **[Rule 1] A second test pinned the removed fallback.**
  `single_port_pd_pairs_with_single_typec` in `src/sysfs/manager.rs` (not in
  the plan's file list) now asserts that an unlinked node pairs with no port.
- **`write_unit` split out of `install_service`**, so a test can show that a
  refused path creates no file or directory.
- The RUST_LOG line (finding 12) went into the installer commit, because it is
  in the same file.

## Verification

- `cargo test --all-features`: passed.
- `cargo test --no-default-features --features dbus` for the library, the
  daemon, `live_events`, `dbus_v6_interface` and `dbus_interface`: passed.
- `cargo fmt --check`; clippy with `-D warnings` for all features, `dbus` only
  and the defaults; rustdoc with `-D warnings` for the defaults and all
  features: clean.
- `scripts/dbus-smoke.sh`: OK. SIGTERM ends the daemon with status 0.
- `systemd-analyze --user verify` accepts a unit whose path holds a space, `%%`
  and a single `$`, and the reference unit.
- `tests/dbus_interface.rs` is unmodified and passes. No interface member, key
  or token changed.
- Not run end to end: `--install-service` itself (it reloads the real user
  manager) and a daemon whose hot-plug thread fails. Unit tests cover the unit
  text, the refusal, the printed steps and the exit mapping.
- The full release gate was not run; it runs once for the whole batch.

## Noticed, not changed

`cargo doc --no-deps --no-default-features` with `-D warnings` fails on links
to feature-gated items in `src/lib.rs`, `src/fingerprints.rs` and
`src/usbids.rs`. This item did not touch those files, and neither the gate nor
CI builds that configuration's docs.

## Self-Check: PASSED
