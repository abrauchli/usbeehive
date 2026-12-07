---
phase: 01-golden-harness-and-decode-fixes
plan: 02
subsystem: build
tags: [rust, msrv, cargo, ci, zbus]
status: complete

requires: []
provides:
  - "Cargo.toml package.resolver = \"3\" (MSRV-aware resolution against rust-version 1.85)"
  - "Cargo.lock with the zbus family at rustc-1.85-compatible versions"
  - "CI msrv job builds --locked --all-features on 1.85; docs job runs all-features rustdoc with -D warnings"
affects: [01-07, all later phases that build usbeehived]

actuals:
  tokens: 3000
  tasks: 2
  commits: 4
plan_head_before: 581394ae5c460bda58c574674a3370092f22543e
plan_head_after: cffe747f9fedbaa66792524db6e6a7f90ebdef99

tech-stack:
  added: []
  patterns:
    - "resolver 3 + rust-version: `cargo update -p <crate>` picks the highest MSRV-compatible version"

key-files:
  created: []
  modified:
    - Cargo.toml
    - Cargo.lock
    - .github/workflows/ci.yml

key-decisions:
  - "Narrow `cargo update -p` of the six zbus-family crates instead of a plain `cargo update` (75 packages); one round sufficed"

requirements-completed: [HARN-03]

duration: 3min
completed: 2026-12-07
---

# Phase 1 Plan 02: MSRV 1.85 with all features Summary

**`resolver = "3"` plus a 6-crate narrow lock re-resolve (zbus 5.15.0 -> 5.13.2) makes `cargo +1.85 build --locked --all-features` pass, and CI now builds all features on 1.85 and gates all-features rustdoc.**

## Accomplishments

- `Cargo.toml`: `resolver = "3"` under `rust-version = "1.85"`. `rust-version`, `version` (0.12.1) and `zbus = "5"` unchanged.
- `Cargo.lock`: one narrow `cargo update -p zbus -p zbus_macros -p zbus_names -p zvariant -p zvariant_derive -p zvariant_utils` round. No fallback to plain `cargo update`.
- `.github/workflows/ci.yml`: msrv step `Build with MSRV (all features)` (`cargo build --locked --all-features`), docs step `rustdoc (all features)` (`cargo doc --no-deps --all-features`, `RUSTDOCFLAGS=-D warnings`). Default-feature steps kept.

## Lock changes (for the 01-07 CHANGELOG line)

Diff: `Cargo.lock | 45 +++++---` (27 insertions, 18 deletions).

| Crate | Before | After | Latest (needs Rust 1.87) |
|---|---|---|---|
| zbus | 5.15.0 | 5.13.2 | 5.19.0 |
| zbus_macros | 5.15.0 | 5.13.2 | 5.19.0 |
| zbus_names | 4.3.2 | 4.3.1 | 4.3.5 |
| zvariant | 5.11.0 | 5.9.2 | 5.15.1 |
| zvariant_derive | 5.11.0 | 5.9.2 | 5.15.1 |
| zvariant_utils | 3.3.1 | 3.3.0 | 3.5.0 |
| winnow | (1.0.3 only) | adds 0.7.15 next to 1.0.3 | n/a |

`winnow 0.7.15` is a dependency of the older zvariant; it is the already-trusted `winnow` crate at an older major, from `registry+https://github.com/rust-lang/crates.io-index` (the only new `source =` line). Exactly the RESEARCH probe's expected end state.

## Task Commits

1. **Task 1: resolver 3 and narrow lock re-resolve** - `543a770` (fix)
2. **Task 2: CI all-features msrv build and rustdoc** - `cffe747` (ci)

The measured `commits: 4` (ledger 581394a..cffe747) includes `5649768` and `3aaf87d` (`docs(02-03)`), concurrent phase-2 commits from the other agent; this plan made 2.

## Verification

- `cargo +1.85 build --locked --all-features`: Finished, exit 0.
- `cargo +1.85 build --locked`: Finished, exit 0.
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`: exit 0, no warnings (no doc fix needed).
- Stable suites on the new lock: `cargo test --locked` 294 passed (9 targets), `--no-default-features` 178 passed (8), `--no-default-features --features dbus` 282 passed (9).
- `ci.yml` parses as YAML; acceptance greps: all-features build 1, all-features doc 1, `dtolnay/rust-toolchain@1.85` 1.
- `git diff --quiet c565741 -- tests/dbus_interface.rs`: unchanged.

## Deviations from Plan

None - plan executed exactly as written.

## Issues Encountered

None.

## Self-Check: PASSED
