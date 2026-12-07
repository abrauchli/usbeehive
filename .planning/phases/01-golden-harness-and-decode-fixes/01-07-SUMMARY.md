---
phase: 01-golden-harness-and-decode-fixes
plan: 07
subsystem: docs-and-gate
tags: [docs, changelog, msrv, golden-tests, release-gate]
status: complete

requires:
  - "01-01 golden harness, 01-02 resolver 3 / CI, 01-03 --capture-sysfs, 01-04..01-06 FIX commits"
provides:
  - "AGENTS.md: golden workflow, capture/replay, MSRV lock check, release gate with the 1.85 all-features build"
  - "README.md: CLI usage matching the clap flags (tree default, --list, --capture-sysfs), dbus suite, golden regeneration"
  - "CHANGELOG [Unreleased]: wire/JSON ledger (FIX-01..FIX-10) + Added / Changed / Fixed / Security / Internal, one heading each"
  - "src/dbus.rs Devices5 properties row lists cable.decode_warning, cable.vpd, transport.*_advertised"
  - "Green phase gate on the final Phase 1 tree"
affects: [phase-2-wire-ledger, phase-9-release-notes, every later phase (golden workflow)]

actuals:
  tokens: 5900
  tasks: 3
  commits: 3
plan_head_before: b62c74322d03d9fc0206e6ca4d17011586699531
plan_head_after: 0bd93f5fe41963ad3feb2eb79d94a09043b9d50b

tech-stack:
  added: []
  patterns:
    - "Feature-gated test crates put the //! crate doc before #![cfg(feature = ...)] so a build without the feature does not warn"

key-files:
  created: []
  modified:
    - AGENTS.md
    - README.md
    - CHANGELOG.md
    - src/dbus.rs
    - examples/list_devices.rs
    - examples/snapshot_diff.rs
    - examples/print_changes.rs
    - tests/usb_enumeration.rs
    - tests/typec_pd_scenarios.rs
    - tests/golden.rs
    - tests/cli_smoke.rs
    - tests/capture.rs

key-decisions:
  - "CHANGELOG [Unreleased] opens with a 'Wire and JSON-visible changes' ledger, each item tagged with its FIX id, for Phase 2's semantic-change ledger"
  - "Golden harness, fixture helpers and example fixes recorded under a new ### Internal heading, ordered after Security"

requirements-completed: [HARN-02, HARN-03, HARN-04]

duration: 4min
completed: 2026-12-07
---

# Phase 1 Plan 07: Phase 1 docs and release gate Summary

**AGENTS.md and README now document the golden workflow, `--capture-sysfs` capture/replay and the 1.85 all-features MSRV check; the CHANGELOG `[Unreleased]` section reads as one release note headed by a FIX-tagged wire ledger; and all ten release gates pass on the final Phase 1 tree (352 / 210 / 328 tests, 19 golden).**

## Performance

- **Duration:** about 4 min (2026-12-07T20:46:34Z to 20:50:26Z)
- **Tasks:** 3/3
- **Files:** 12 changed (4 planned docs, 3 example doc headers, 5 test-crate headers)

## Accomplishments

- `AGENTS.md`: MSRV bullet explains `resolver = "3"` and the `cargo +1.85 build --locked --all-features` check after any lock change; Testing lists the three suites without stale counts and gains a "Golden output tests" section (views, normalization, regenerate/review/rerun, same-commit rule); the capture round trip joins the smoke list; "Adding a new sysfs scenario" gains the golden step and a "From a real machine" capture note (review for personal data before committing); Layout and Key files list `src/sysfs/capture.rs`, `tests/capture.rs`, `tests/golden.rs` + `tests/golden/`; the release gate adds `cargo test --no-default-features` and the 1.85 build, and the paragraph after it states what CI now covers (docs: both rustdoc lines; msrv: all features; clippy: still default features only).
- `README.md`: CLI usage fixed (the bare command renders the topology tree, not a summary list), adds `--list`, `--capture-sysfs` and `--sysfs-root` as replay; Tests adds the dbus suite and golden regeneration; the property paragraph explains entered vs advertised transport keys; "How it works" notes the revision-aware Cable VDO layout and the text escaping.
- `CHANGELOG.md` `[Unreleased]`: new top ledger "Wire and JSON-visible changes" (every item backed by an entry below, tagged FIX-01..FIX-10); Added entry for `--capture-sysfs`; Fixed entry for the MSRV build (resolver 3, the zbus-family versions from 01-02, CI msrv/docs jobs); new Internal section (golden harness, fixture helpers, capture test, example fixes). Headings: Added, Changed, Fixed, Security, Internal, one each.
- `src/dbus.rs`: Devices5 `properties` row lists `cable.decode_warning`, `cable.vpd`, `transport.dp_advertised`, `transport.tb_advertised` and the entered-only meaning of `transport.dp_altmode` / `transport.tb` (doc only).

## Phase gate (final tree, HEAD 0bd93f5)

| Gate | Result |
|---|---|
| `cargo fmt --all --check` | pass |
| `cargo clippy --all-targets -- -D warnings` | pass, 0 warnings |
| `cargo clippy --all-targets --all-features -- -D warnings` | pass, 0 warnings |
| `cargo test` | pass: 352 passed, 0 failed (10 targets) |
| `cargo test --no-default-features` | pass: 210 passed, 0 failed (9 targets), 0 warnings after 0bd93f5 (10 before) |
| `cargo test --no-default-features --features dbus` | pass: 328 passed, 0 failed (10 targets), 0 warnings after 0bd93f5 (6 before) |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | pass |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` | pass |
| `cargo +1.85 build --locked --all-features` | pass |
| `cargo test --test golden` (no update variable) | pass: 19 passed; `git status --porcelain -- tests/golden` empty |

Phase checks:

- `git diff --quiet c565741 -- tests/dbus_interface.rs`: exit 0 (unchanged).
- `git status --porcelain -- src tests examples Cargo.toml Cargo.lock README.md AGENTS.md CHANGELOG.md .github`: empty.
- `git ls-files -- 'yogi-charging*'`: empty. Version still `0.12.1`.
- `git log --reverse c565741..HEAD -- tests/golden`: the three `test(01-01)` baseline commits (`c122803`, `cf3783e`, `bfae667`) precede the first fix commit (`a3b6979 fix(01-04)`) (HARN-02 / D-05 order holds).

## Task Commits

1. **Task 1: AGENTS.md and README: golden workflow, capture, MSRV check, CLI usage** - `eb640e7` (docs)
2. **Task 2: Consolidate CHANGELOG [Unreleased]; Devices5 module doc for the new keys** - `2fae596` (docs)
3. **Task 3: Phase gate** - `0bd93f5` (fix: test-crate `missing_docs` warnings found by the gate run)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] `missing_docs` warnings on feature-gated test crates**
- **Found during:** Task 3 (gate run, `--no-default-features` and `--features dbus` suites)
- **Issue:** `tests/{usb_enumeration,typec_pd_scenarios,golden,cli_smoke,capture}.rs` put `#![cfg(feature = ...)]` before the `//!` crate doc, so a build without the feature emptied the crate first and warned "missing documentation for the crate" (10 warnings in one suite, 6 in the other). Not a gate failure, but noise in the raw gate output. Three files predate the phase; `golden.rs` and `capture.rs` copied the pattern.
- **Fix:** doc first, then the cfg, as `tests/dbus_interface.rs` already does. No golden or behavior change.
- **Commit:** 0bd93f5

**2. [Rule 1 - Bug] Stale `cargo run -p usbeehive-sysfs` / `-p usbeehive-watch` lines in examples**
- **Found during:** Task 2 (writing the Internal entry; 01-04 had fixed the same line in two other examples)
- **Fix:** `examples/list_devices.rs`, `snapshot_diff.rs`, `print_changes.rs` use `cargo run --example ...` (single crate).
- **Commit:** 2fae596

### Notes

- README got three small extra paragraphs the 01-06 summary asked for (entered vs advertised transport keys, revision-aware layout, text escaping), beyond the plan's Tests / CLI usage edits.
- Commits are on `master` per the phase's `branching_strategy: none` and the orchestrator's instruction to work in the main checkout (as 01-01..01-06 did); the generic protected-branch check reports `master` as protected.
- The concurrent phase-2 agent's files were not touched; all commits path-scoped.

## Decisions awaiting the user (inferred during Phase 1)

- **D-09: the 240 W / 100 W rule** (01-04). A 50 V cable is rated 240 W (48 V x 5 A) only with the EPR-capable bit 17; without it, 100 W (20 V SPR ceiling). Upstream WhatCable shows 240 W regardless. Lives only in `pd::cable_max_watts` and `pd::MAX_PD_DELIVERY_VOLTS`; changing it means regenerating `epr_charger_spr_cable` and updating the tests listed in 01-04-SUMMARY.
- **Subtitle DFP fallback** (01-05): a partner with an undefined UFP type reads `Apple — Power Brick` / `Apple — USB Host`; a defined UFP type wins.
- **`*_advertised` semantics** (01-06): `transport.dp_advertised` / `transport.tb_advertised` mean offered but not entered; one SVID never carries both keys; "supports" = OR of the two.
- **PD 3.x-only bit-3 promotion** (01-05): a passive-claiming Cable VDO with bit 3 set is promoted to active only under the PD 3.x layout (PD 2.0 defines bit 3 for passive cables too); a Linux deviation from upstream.
- **Reserved current reads as 0 W** (01-04): no `cable_max_power` line, so `CableLimit` never fires on garbage.
- **Capture reference JSON rendered from the replay** (01-03): `usbeehive-reference.json` is rendered from the captured tree, so it lacks `product_db` names and USB serials by design.
- Smaller reversible ones: `#[non_exhaustive]` on the decode enums (01-04); no `bcd_device` field (01-05); advertised labels "... altmode advertised (not entered)" in the normal style (01-06).

## Pending human UAT (not blocking)

1. **Real Type-C/PD capture** on the user's UCSI laptop: `usbeehive --capture-sysfs DIR`, then `usbeehive --sysfs-root DIR --json`; confirm Type-C/PD nodes replay and record whether UCSI exposes PD identity (partner/cable `identity/`) and partner altmodes at all.
2. **EPR charger plus EPR cable** reads `Cable max power: 240W`; a PD 2.0 cable reads 60W.
3. **Power brick** partner reads `... — Power Brick` in the subtitle.
4. **Active cable** reads active, no reserved-bits trust flag.
5. **DisplayPort dock** with a display lit shows `DisplayPort altmode`.
6. **Thunderbolt dock** in DP mode shows `Thunderbolt 3 altmode advertised (not entered)`.

## Issues Encountered

None.

## Next Phase Readiness

Phase 1 is complete: every release gate is green, goldens are clean, `tests/dbus_interface.rs` and the version are unchanged. Phase 2 can build its semantic-change ledger from the CHANGELOG's "Wire and JSON-visible changes" list.

## Self-Check: PASSED

Commits eb640e7, 2fae596, 0bd93f5 are ancestors of HEAD; AGENTS.md, README.md, CHANGELOG.md, src/dbus.rs and this SUMMARY exist.
