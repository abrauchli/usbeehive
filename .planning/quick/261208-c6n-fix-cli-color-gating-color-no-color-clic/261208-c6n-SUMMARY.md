---
phase: quick-261208-c6n
plan: 01
subsystem: cli
tags: [cli, color, no-color, typec, usb-pd, devices6]
status: complete
requires: []
provides:
  - "--color <auto|always|never> with NO_COLOR / CLICOLOR_FORCE handling"
  - "TypeCPort::uses_usb_pd"
affects: [src/output.rs, src/main.rs, src/typec.rs, src/dbus/v6/typec.rs]
tech-stack:
  added: []
  patterns: ["render-then-strip of the 12 formatter SGR constants for plain output", "presentation-level property filter (hidden_property) keeping Devices5 frozen"]
key-files:
  created: []
  modified:
    - src/output.rs
    - src/main.rs
    - src/typec.rs
    - src/dbus/v6/typec.rs
    - tests/golden.rs
    - tests/cli_smoke.rs
    - tests/battery_scenarios.rs
    - tests/golden/lenovo_ucsi_5v_default_power_discharging.tree.txt
    - tests/golden/lenovo_ucsi_5v_default_power_discharging.list.txt
    - tests/golden/lenovo_ucsi_5v_default_power_discharging.json
    - README.md
    - CHANGELOG.md
    - AGENTS.md
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
decisions:
  - "CLICOLOR_FORCE beats NO_COLOR; --color beats both"
  - "Plain output is the colored render minus the 12 formatter SGR constants"
  - "--watch clears only on a terminal or with --color always; piped text frames get a --- separator; JSON watch frames unchanged"
  - "No CLICOLOR=0 or TERM=dumb handling (not requested)"
  - "Non-PD means typec_current() is Some; empty or unknown mode keeps the PD revision"
  - "Partner PD evidence is a non-zero ID Header or a linked PD node; no partner hides it too"
  - "PD-only keys filtered at presentation (CLI text, CLI JSON, Devices6), not in DeviceSummary.properties, so Devices5 stays byte-identical; --raw stays verbatim"
metrics:
  completed: 2026-12-08
actuals:
  tokens: 11242
  tasks: 2
  commits: 2
plan_head_before: 99942e96287f8518c243478d15d77625fcf1d14b
plan_head_after: f1f891cc8c031fd7eab3b46e899397d06276e8ee
---

# Phase quick-261208-c6n Plan 01: CLI color gating and no PD revision without USB PD Summary

Text output is colored only on a terminal (NO_COLOR, CLICOLOR_FORCE and a `--color` flag honored, `--watch` clears kept off pipes), and a Type-C port on Type-C current with no partner PD evidence no longer shows its PD revision in the CLI or Devices6, with Devices5 byte-identical.

## Commits

| Task | Commit | Message |
|------|--------|---------|
| 1 | 504dacb | fix(cli): color text output only on a terminal, honor NO_COLOR, CLICOLOR_FORCE and --color |
| 2 | f1f891c | fix(typec): hide the PD revision on a port without USB PD |

## Task 1: color gating

- `src/output.rs`: `ColorChoice` (clap `ValueEnum`), pure `color_enabled(choice, is_tty, NO_COLOR, CLICOLOR_FORCE)`, production `FORMATTER_SGR` (the 12 constants) and a single-pass byte strip over exactly those; `print_text` / `print_tree` take `color: bool` and, when off, render into a buffer through the same code and write it stripped. `print_json` untouched.
- `src/main.rs`: `--color <WHEN>` (default auto), `IsTerminal` on stdout, `var_os` reads; `run_watch` takes a `WatchOutput` struct, `watch_clears_screen` and `watch_frame_prefix` (all `#[cfg(feature = "watch")]`, unit-tested in `#[cfg(all(test, feature = "watch"))] mod tests`).
- `tests/golden.rs`: `run_cli` prepends `--color always`; `run_cli_env` is the flag-free helper; new `piped_text_output_carries_no_escape` on `cable_contradicts_active` (fixture body extracted to `write_cable_contradicts_active`).
- `tests/cli_smoke.rs`: `color_follows_no_color_clicolor_force_and_the_flag`.
- Docs: README CLI usage line + paragraph, CHANGELOG Added and Fixed bullets, AGENTS.md golden notes and Key files row.
- Goldens touched: none (`git diff --name-only HEAD~1 HEAD -- tests/golden` empty for 504dacb).
- Manual sanity on host `/sys`: piped default output has 0 ESC bytes; `--color always` has 71.

## Task 2: PD revision without USB PD

- `src/typec.rs`: `TypeCPort::uses_usb_pd` with unit test `uses_usb_pd_is_false_only_on_type_c_current_without_partner_pd_evidence`.
- `src/output.rs`: `PD_ONLY_KEYS` (`pd_revision`, `pd_contract`), `hidden_property` (= `graded_elsewhere` or PD-only on a non-PD port) at all three property sites.
- `src/dbus/v6/typec.rs`: `pd_revision` only when `uses_usb_pd()`; doc comment updated.
- `tests/battery_scenarios.rs`: summary still carries `pd_revision` 2.0 (Devices5 input) and `!uses_usb_pd()`; 1.5A / 3.0A loop asserts `!uses_usb_pd()`; Devices6 `typec` has no `pd_revision`; new `a_zeroed_partner_identity_still_hides_the_pd_revision`.
- Goldens touched (exactly three, all in f1f891c):
  - `lenovo_ucsi_5v_default_power_discharging.tree.txt`: line `• PD revision: 2.0` removed (non-PD port, partner without PD identity).
  - `lenovo_ucsi_5v_default_power_discharging.list.txt`: same line removed.
  - `lenovo_ucsi_5v_default_power_discharging.json`: the `["pd_revision","2.0"]` properties tuple removed.
  - `.model.json` unchanged (Devices5 SnapshotJson keeps both `pd_revision` occurrences).
- `tests/dbus_interface.rs`, `src/dbus/v5.rs`, `src/summary/typec.rs`, `Cargo.lock` unchanged.
- Docs: CHANGELOG Wire and JSON-visible changes line + Fixed bullet "No PD revision without USB PD."; spec row 1074 absent-when column.

## Full gate (run once at the end, before commit 2)

| Command | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo clippy --all-targets --all-features -- -D warnings` | clean |
| `cargo test` | 1019 passed, 0 failed |
| `cargo test --no-default-features` | 634 passed, 0 failed |
| `cargo test --no-default-features --features dbus` | 1135 passed, 0 failed |
| `cargo test --all-features` | 1271 passed, 0 failed |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | clean |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` | clean |
| `cargo +1.85 build --locked --all-features` | built |
| `scripts/dbus-smoke.sh` | OK (Devices5 + Devices6 served, Generation 1) |

Targeted runs: `cargo test --test golden` 69 passed; `--test cli_smoke` 10 passed; `--bin usbeehive` 31 passed; `--features dbus --test battery_scenarios` 81 passed; `--features dbus --test dbus_v6_interface` 46 passed; `--features dbus --test dbus_interface` 15 passed. `cargo build --no-default-features --features cli,sysfs`: 0 warnings.

## Inferred decisions

Task 1: (a) CLICOLOR_FORCE beats NO_COLOR, the flag beats both; (b) plain output is the colored render minus the 12 formatter SGR constants; (c) `--watch` clears only on a terminal or with `--color always`, CLICOLOR_FORCE colors piped frames without clears, piped text frames get a `---` separator, JSON watch frames unchanged; (d) no CLICOLOR=0 or TERM=dumb handling.

Task 2: (a) non-PD means `typec_current()` is Some, empty or unknown mode keeps the line; (b) partner PD evidence is a non-zero ID Header or a linked PD node, a zeroed identity is none; (c) no partner with a non-PD mode hides it too; (d) filtered at presentation, Devices5 byte-identical; (e) `--raw` dumps stay verbatim.

Additional (executor): `run_watch` takes a `WatchOutput` struct instead of five positional bools (readability, avoids clippy's too-many-bools smell); a `--color` parse unit test was added in main.rs.

## Deviations from Plan

**1. [Rule 1 - Test accuracy] Zeroed partner identity is already dropped by the sysfs reader**
- **Found during:** Task 2
- **Issue:** `read_identity` (`src/sysfs/typec.rs`) already returns `None` for an all-zero identity directory, so the zeroed-identity scenario reaches `uses_usb_pd` with no identity rather than an all-zero one.
- **Fix:** the scenario test asserts that (`partner.identity == None`) and `!uses_usb_pd()`, then the Devices6 absence as planned; the zero-ID-Header branch of `uses_usb_pd` stays covered by its unit test (ports built without the reader).
- **Files:** tests/battery_scenarios.rs; **Commit:** f1f891c

Otherwise none; plan executed as written.

## Known Stubs

None.

## Self-Check: PASSED

- Commits 504dacb and f1f891c are ancestors of HEAD; 2 commits since plan_head_before.
- All modified files exist; only the three user-listed paths (plus this quick-task directory) remain untracked; working tree otherwise clean.
