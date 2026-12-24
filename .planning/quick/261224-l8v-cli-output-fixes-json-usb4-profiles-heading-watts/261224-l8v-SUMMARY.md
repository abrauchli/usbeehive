---
phase: quick-261224-l8v
plan: 01
status: complete
subsystem: cli-output
tags: [cli, json, usb4, power, devices6]
requires: [261224-l8u]
provides:
  - "`--json` lists the system-wide `transport.usb4` again; the text views follow the port"
  - "`Partner's source profiles` heading in `--list` and `--report` on a port the laptop powers"
  - "Exact watts in the charging and cable trust verdicts and in the `Charger max` line"
affects: [charging verdict text, cable_trust verdict text]
key-files:
  created: []
  modified:
    - src/output.rs
    - src/report.rs
    - src/diagnostic.rs
    - src/trust.rs
    - src/summary/mod.rs
    - src/sysfs/manager.rs
    - tests/golden/dual_role_partner_sourcing.list.txt
    - tests/golden/cable_proven_by_contract.list.txt
    - tests/golden/cable_proven_by_contract.tree.txt
    - CHANGELOG.md
decisions:
  - "The sourcing heading in `--list` has no `[charger claim]` tag; the source token in `--json` and Devices6 is unchanged (inferred from D-02)"
  - "The classifier compares whole watts as before and keeps mW only for the text, so no bottleneck changes"
requirements: [QUICK-261224-l8v]
plan_head_before: 8af97e91cce83f46e6694468a9392451a1f29924
plan_head_after: 3cb8e34d8fae32fc5ca7601e6cb111005910a8df
commits: 3
completed: 2026-12-24
---

# Quick 261224-l8v: CLI output fixes (USB4 in --json, profiles heading, watts) Summary

`--json` carries `transport.usb4` as it did before the per-port answer, a partner the laptop powers
is no longer listed under "Charger profiles", and a 7.5 W charger reads 7.5W on every line of its
block.

| Task | Finding | Commit | Files |
|---|---|---|---|
| 1 | `--json` lost `transport.usb4` | 7f4b677 | src/output.rs, src/summary/mod.rs, src/sysfs/manager.rs, CHANGELOG.md |
| 2 | A powered phone listed with "Charger profiles" | af8854c | src/output.rs, src/report.rs, one golden, CHANGELOG.md |
| 3 | 7.5W and 7W for the same charger | 3cb8e34 | src/diagnostic.rs, src/trust.rs, src/output.rs, two goldens, CHANGELOG.md |

## Tests seen failing before the fix

- `json_keeps_the_system_usb4_flag`: failed at `usb4_active` `Some(false)` with an empty property
  list. The test stops at the first failing value, so `None` was not seen failing on its own.
- `the_profiles_heading_names_the_side_that_declares_them` (report) and
  `a_powered_partner_lists_its_own_source_profiles` (`--list`): both failed on `[source] sink`,
  where the output still said `Charger profiles`.
- `new_texts_print_exact_watts_and_the_frozen_ones_whole_watts`: failed on the first new text,
  "Charging at up to 7W". Its Devices5 half runs first and passed before and after the fix.
- `a_discharging_battery_names_the_exact_charger_watts`: failed with "the charger offers 7W".
- `a_proven_contract_keeps_its_fraction_of_a_watt`: failed with "67 W PD contract".
- `proven_producer_and_wording`, with its assertion changed to `100W`: failed with "100 W".
- `the_charger_maximum_reads_exact_in_text_and_whole_in_json`: failed with "Charger max: 7W".

## Golden changes

Three lines in three files, each in the commit that causes it: the heading in
`dual_role_partner_sourcing.list.txt`, and `100 W` to `100W` in the "Cable trust" line of the two
`cable_proven_by_contract` files. No model golden moved.

## Verification

- `cargo fmt --all --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test --all-features` and `cargo test --no-default-features`: exit status 0 at 3cb8e34.
- `tests/dbus_interface.rs` is unedited since 6bb00e5. No D-Bus name, member, signature, key or token
  changed. The Devices6 charging and cable trust texts did, as D-03 decides.
- The release gate was not run here.

## Deviations from Plan

None in behavior. A display entry has a third property loop in the tree view; it never carries
`charger_max`, so it still prints its values directly.

## Known Stubs

None.

## Self-Check: PASSED
