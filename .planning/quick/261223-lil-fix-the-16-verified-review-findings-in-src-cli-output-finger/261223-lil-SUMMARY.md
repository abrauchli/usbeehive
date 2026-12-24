---
phase: quick-261223-lil
plan: 01
status: complete
subsystem: cli
tags: [cli, output, fingerprints, usb-pd, docs]
requires: ["261223-lik"]
provides:
  - "`fingerprints::check`"
  - "`pd::ProductType::Psd`"
  - "`hubPower` object in the CLI JSON"
key-files:
  modified:
    - src/main.rs
    - src/output.rs
    - src/fingerprints.rs
    - src/bin/usbeehived.rs
    - src/lib.rs
    - src/pd.rs
    - src/power.rs
    - src/report.rs
    - src/summary/typec.rs
    - src/dbus/v6/typec.rs
    - tests/cli_smoke.rs
    - tests/golden.rs
    - tests/golden
    - README.md
    - CHANGELOG.md
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
decisions:
  - "The `Limited by` line of `--list` goes only when the printed detail already names the hub"
  - "UFP type 4 on a partner maps to `Other`: the Devices6 token `other` stays, the subtitle treats it as undefined"
  - "The capture reference stays host-independent; the README gives the comparison command"
metrics:
  tasks: 3
  completed: 2026-12-23
commits: 11
plan_head_before: 20370ad6167fa19935aeb5d3524afa9a1bf99a3e
plan_head_after: 41e3851afda029f9bf8fd70596c9011b3994824b
---

# Quick 261223-lil: CLI, output, fingerprints and PD label findings Summary

The CLI reports user errors instead of hiding them, and its text views and JSON show
the charging, data-rate and hub-power findings the crate already computed. All 16
findings are fixed; none was skipped.

## Commits

| Findings | Commit | Subject |
|---|---|---|
| 1 to 6 | 5d825a5 | fix(cli): report bad roots, fingerprints files and output errors; make --raw work |
| 13 | c32fb28 | docs(output): merge the two write_power_lines introductions |
| 7 | d55ec84 | fix(output): say so when only empty root hubs exist |
| 8 | 7be6ca5 | fix(output): show the charging verdict in the tree |
| 11 | 7cb68ed | fix(output): name an Ethernet link that is up without a speed |
| 9 | e210c2d | fix(output): print the data-rate verdict of --list as a sentence |
| 10 | 3e6c1a1 | feat(output): show the hub over-budget finding |
| 12 | cb9d9c2 | fix(output): print words instead of machine tokens in the text views |
| 14 | d52bda6 | fix(pd): name a power sink partner instead of calling it a cable |
| 15 | 30fe570 | fix(power): show the voltage range of variable and battery supplies |
| 16 | 41e3851 | docs: replace the stale dependency snippets and complete the feature tables |

## Departures from the reviewed fixes (set by the plan)

1. **Finding 9:** the `Limited by` line is dropped only when the printed detail already
   contains the hub's name. Three list goldens keep it.
2. **Finding 14:** UFP type 4 maps to `ProductType::Other`, not to undefined, so
   Devices6 still publishes `other`.
3. **Finding 6:** the comparison command prints one stderr line about the missing
   fingerprints file; the README says it is expected.

## Deviations from Plan

- **Four golden files are in the wrong commit.** The `hub_over_budget.*` goldens belong
  to 3e6c1a1 but are in d55ec84. In d55ec84, 7be6ca5, 7cb68ed and e210c2d the golden
  suite therefore has view files without a `SCENARIOS` entry, which its own check
  refuses; a bisect over these four must skip that check. From 3e6c1a1 on it is
  consistent. The history was not rewritten.
- `Cargo.toml` is unchanged: its `dbus` comment already names Devices6 and the
  deprecated Devices5.
- The execution was cut off once after c32fb28 and resumed from there.

## Golden review

- The only new goldens are `root_hub_only.*` and `hub_over_budget.*`.
- No JSON golden that existed before changed.
- Finding 8 changed 14 tree goldens, finding 9 changed 17 list goldens, finding 12
  changed 102 text goldens; each changed line belongs to its finding.

## Verification

| Check | Result |
|---|---|
| `cargo fmt --all --check` | pass |
| `cargo clippy --all-targets --all-features -- -D warnings` | pass |
| `cargo test` (default features, with doc tests) | pass |
| `cargo test --lib --all-features` | 949 passed, 1 ignored |
| `cargo test --no-default-features --lib` | 645 passed |
| `dbus_interface` and `dbus_v6_interface`, both files unedited | 15 and 46 passed |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | pass |
| `scripts/dbus-smoke.sh` (private bus) | pass |
| `usbeehive --watch` into a reader that exits at once | status 0, no message |

The full release gate was not run; it runs once after the batch.
