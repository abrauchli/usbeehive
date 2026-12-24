---
phase: quick-261223-lik
plan: 01
subsystem: datalink, battery, fault, ci, packaging, docs
tags: [data-link, usb2, thunderbolt5, fault-hints, ci, release, crate-packaging]
status: complete
requires: []
provides:
  - "device_ceiling_mbps: a 480 Mbps ceiling for USB 2.0-only devices"
  - "scripts/gate.sh: the pre-release gate as one command"
affects: [Devices6 data_link verdicts, published crate contents, release workflow]
key-files:
  created:
    - scripts/gate.sh
    - tests/golden/usb2_phone_over_usb2_cable.json
    - tests/golden/usb2_phone_over_usb2_cable.list.txt
    - tests/golden/usb2_phone_over_usb2_cable.model.json
    - tests/golden/usb2_phone_over_usb2_cable.tree.txt
  modified:
    - src/datalink.rs
    - src/trust.rs
    - src/battery.rs
    - src/fault.rs
    - src/diagnostic.rs
    - src/summary/typec.rs
    - src/dbus/v6.rs
    - tests/golden.rs
    - tests/dbus_v6_interface.rs
    - .github/workflows/ci.yml
    - .github/workflows/release.yml
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
    - AGENTS.md
    - CHANGELOG.md
    - Cargo.toml
    - README.md
    - examples/cable_info.rs
    - examples/dbus_client.rs
    - examples/snapshot_diff.rs
key-decisions:
  - "A cable is also proven by a device_limit verdict when the link ran at its rating, so the corrected verdict does not take the proof away"
  - "The passive Gen 3 rule ignores the TBT3 mode VDO; active Gen 3 cables still contradict an 80 Gbps link"
  - "The local git exclude file was left alone, so the root-level captures still show as untracked; the include allowlist keeps them out of the crate"
actuals:
  tokens: 23166
  tasks: 3
  commits: 11
plan_head_before: b567aae38893d0268edd4bdcae72028038262645
plan_head_after: 20370ad6167fa19935aeb5d3524afa9a1bf99a3e
completed: 2026-12-23
---

# Quick 261223-lik: Review findings in docs, CI, packaging and verdicts Summary

USB 2.0-only devices are named as the limit instead of their cable, three smaller verdict bugs are fixed, and CI, crate packaging, the release workflow and the docs match what the code does. All 16 findings are fixed.

## Commits

| Commit | Subject | Findings |
|---|---|---|
| 9b91dd4 | fix(datalink): name a USB 2.0-only device, not its cable, as the limit | 1 |
| 6deab71 | fix(datalink): accept passive 40 Gbps cables on 80 Gbps links | 2 |
| bf0f4ff | fix(battery): take the charge behaviour from the battery that sets the status | 3 |
| d86a45a | fix(fault): keep re-enumeration counts while the partner stays attached | 4 |
| c5ce5bc | build: add scripts/gate.sh and run every feature in CI | 5, 6 |
| 93db917 | build: pack the crate from an allowlist | 7 |
| 6905381 | ci(release): give only the release job a write token and pin its action | 8 |
| 889dc75 | docs(agents): merge the two file maps and correct stale lines | 9, 10 |
| 878c20a | docs(readme): state the build requirements before the first install | 11 |
| 1d7f3e4 | docs(dbus): describe the SnapshotJson payload as it is | 12 |
| 20370ad | docs: correct the --watch caveat, the dbus feature comment and three examples | 13, 14, 15, 16 |

## Tests seen failing before the fix

| Finding | Test | Before | Expected |
|---|---|---|---|
| 1 | `a_usb2_only_device_is_the_limit_not_its_cable` | `CableLimit` | `DeviceLimit` |
| 1 | `a_bos_without_superspeed_proves_a_usb2_only_device` | `CableLimit` | `DeviceLimit` |
| 1 | `proven_by_a_link_at_the_rated_speed` (trust) | `Clean` | `Proven` |
| 1 | golden `usb2_phone_over_usb2_cable`, rendered on the old code | yellow `cable_limit` line | `device_limit`, no warning |
| 2 | `a_passive_gen3_cable_carries_80_gbps` | `CableContradictsActive` | `Fine` |
| 3 | `the_behaviour_comes_from_the_battery_that_sets_the_status` | `Auto` | `ForceDischarge` |
| 4 | `an_empty_usb_name_keeps_the_counts` | port count 0 | 1 |
| 4 | `a_flip_to_the_companion_half_keeps_the_counts` | port count 0 | 1 |

`an_unproven_usb2_device_has_no_ceiling` and `a_full_speed_device_is_never_degraded` guard unchanged behavior and passed before.

## Verification

- Library tests of the touched modules: 147 passed. Integration tests: `battery_scenarios` 81, `dbus_interface` 15, `dbus_v6_interface` 46, `golden` 70, `live_events` 16, all passed.
- Clippy with all features and all targets, the daemon check without the CLI, both rustdoc runs with warnings denied, `cargo check --examples` and the format check pass.
- The documented `cable_info` command prints a speed, a current and 100W.
- `cargo package --list` holds only allowlisted files. `AGENTS.md` is 17674 bytes and still maps every file of the deleted table.
- Under `tests/golden/`, only the five `hostile_strings` views and the four new files differ. `hostile_strings.model.json`, `tests/dbus_interface.rs` and `src/dbus/v5.rs` are unchanged.
- Not run here: `scripts/gate.sh` as a whole (it runs once at the end of the batch), and the changed workflows, which only run on GitHub.

## Deviations from Plan

- The plan's `/*.json` line for the local git exclude file was skipped on the coordinator's instruction. The root-level captures therefore still show in `git status`.
- The two `fix(datalink)` commits were tested as stages of one working tree: `datalink`, `trust` and all goldens after the first, the full targeted set after the last.

## Self-Check: PASSED
