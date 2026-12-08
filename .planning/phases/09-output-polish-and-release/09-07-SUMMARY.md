---
phase: 09-output-polish-and-release
plan: 07
subsystem: release, changelog, docs
tags: [release, wire-05, out-03, changelog, semantic-ledger, version-bump]
status: complete

requires:
  - phase: 09-06
    provides: --report, cable-report.yml, src/text.rs, src/report.rs (documented here)
  - phase: 09-05
    provides: sources section and src/sources.rs (documented here)
provides:
  - CHANGELOG 0.13.0 section with "#### Devices6 compared with Devices5" (32 ledger rows verbatim) and key lines for every SUMMARY-named Devices6 key
  - README 0.13 library pins and current Devices6 section and charging-code lists
  - AGENTS.md layout and Key files rows for the Phase 9 files
  - Cargo.toml / Cargo.lock at 0.13.0; dated 0.13.0 CHANGELOG heading, empty Unreleased, compare links
  - Release commit f506dfe (untagged, unpublished, unpushed)
affects: [milestone close, manual release steps]

actuals:
  tokens: 4500
  tasks: 3
  commits: 4
plan_head_before: f46527e8313aff5bc3f9f51f9e815d1e3422c712
plan_head_after: f506dfee9fa1710539f3b526f1fa7c93d9369ad8

tech-stack:
  added: []
  patterns:
    - "Ledger bullets generated from the spec table's last column and wrapped at spaces only, then checked for full verbatim presence (whitespace squeezed), not just the 50-character prefix the plan check uses"

key-files:
  created:
    - .planning/phases/09-output-polish-and-release/09-07-SUMMARY.md
  modified:
    - CHANGELOG.md
    - README.md
    - AGENTS.md
    - Cargo.toml
    - Cargo.lock

decisions:
  - "Release commit subject uses the conventional form `chore(release): 0.13.0 — ...` instead of AGENTS.md's `Release X.Y.Z — <summary>` (inferred, per the orchestrator's commit rule)"
  - "`ethtool` is described as a Features capability name, not a Devices6 section, in the CHANGELOG Added bullet and README (FEATURES doc comment in src/dbus/v6.rs says so)"
  - "Release date 2026-12-07 from local `date +%F`"

metrics:
  duration: 6min
  completed: 2026-12-07
---

# Phase 9 Plan 07: Release 0.13.0 Summary

CHANGELOG audited against the spec's semantic-change ledger (32 Devices6-only rows copied verbatim) and every phase SUMMARY, README and AGENTS.md refreshed for 0.13, version bumped to 0.13.0 with a dated CHANGELOG heading, and the full 12-command pre-release gate plus `scripts/dbus-smoke.sh` green before the release commit. Nothing tagged, published or pushed.

## Tasks

| Task | Name | Commit | Files |
|---|---|---|---|
| 1 | WIRE-05 CHANGELOG audit (ledger subsection, SUMMARY-key gaps, Devices6 Added bullet) | 410fbb7, bf80a1f | CHANGELOG.md |
| 2 | OUT-03 README 0.13 pins and Devices6 lists; AGENTS.md layout and Key files | 0804f85 | README.md, AGENTS.md |
| 3 | 0.13.0 bump, dated heading and compare links, full gate, release commit | f506dfe | Cargo.toml, Cargo.lock, CHANGELOG.md |

## What changed

- **CHANGELOG:** new `#### Devices6 compared with Devices5` at the end of `### Wire and JSON-visible changes`: an intro sentence and the 32 ledger rows after the eleven FIX rows, verbatim. A second list covers the Devices6 keys the ledger names only by their Devices5 source (the SUMMARY walk found 24 at this HEAD, more than the 4 the plan measured at bcdce2b, because 09-03..09-06 SUMMARYs named more keys): `link.capable_*`, `link.functional_floor_mbps`, `typec.*_active` / `*_advertised`, `typec.partner_ufp_type` / `partner_dfp_type`, `cable.speed`, `cable.current`, `cable.max_power_mw`, `cable.max_vbus_mv`, `cable.max_current_ma`, `cable.speed_mbps`, `cable.emarker_read`, `topology.peer_port_id`, the `hub_power` codes `within_budget` / `over_budget`, and every `display.*` key including `display.live_mode_status`. Each gives type, meaning and when absent from the spec section 4 tables. The Devices6 Added bullet now lists the `FEATURES` sections in order and all eight verdict families.
- **README:** three library snippets pin `"0.13"`; the Devices6 paragraph lists `display` and `sources`, names `ethtool` as a `Features` capability, adds `display` to the verdict families and `charge_paused` to the charging codes, and explains the `sources` section and the CLI source tags.
- **AGENTS.md:** layout tree rows for `sources.rs`, `report.rs`, `text.rs`, `v6/sources.rs` and `.github/ISSUE_TEMPLATE/cable-report.yml`; Key files rows for `src/sources.rs`, `src/report.rs`, `src/text.rs`; `v6/sources.rs` in the Devices6 row.
- **Release:** `Cargo.toml` 0.13.0 (`cargo check` changed only the root `Cargo.lock` line); `## [0.13.0] - 2026-12-07` under a fresh empty `## [Unreleased]`; links `[Unreleased]` -> `v0.13.0...HEAD`, `[0.13.0]` -> `v0.12.1...v0.13.0`.

## Pre-release gate (on the release tree, before commit f506dfe)

| # | Command | Exit |
|---|---|---|
| 1 | `cargo fmt --all --check` | 0 |
| 2 | `cargo clippy --all-targets -- -D warnings` | 0 |
| 3 | `cargo clippy --all-targets --all-features -- -D warnings` | 0 |
| 4 | `cargo test` | 0 |
| 5 | `cargo test --no-default-features` | 0 |
| 6 | `cargo test --no-default-features --features dbus` | 0 |
| 7 | `cargo test --features ethtool` | 0 |
| 8 | `cargo test --features drm` | 0 |
| 9 | `cargo clippy --all-targets --features drm -- -D warnings` | 0 |
| 10 | `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | 0 |
| 11 | `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` | 0 |
| 12 | `cargo +1.85 build --locked --all-features` | 0 |
| 13 | `scripts/dbus-smoke.sh` | 0 ("dbus-smoke: OK (Devices5 + Devices6 served, Generation 1, Features lists verdict:fault)") |

No gate fix was needed.

### Test counts (real `test result:` lines, `rtk bypass`)

Passed per suite; every suite 0 failed. Suites gated off by features (0 passed) omitted.

| Suite | `cargo test` | `--no-default-features` | `--no-default-features --features dbus` | `--features ethtool` | `--features drm` |
|---|---|---|---|---|---|
| lib unit tests | 765 | 611 | 898 | 769 (1 ignored) | 777 |
| `src/main.rs` unit tests | 23 | - | - | 23 | 23 |
| `usbeehived` unit tests | - | - | 7 | - | - |
| battery_scenarios | 54 | - | 69 | 54 | 54 |
| capture | 9 | - | - | 9 | 9 |
| cli_smoke | 9 | - | - | 9 | 9 |
| dbus_interface | - | - | 15 | - | - |
| dbus_v6_interface | - | - | 46 | - | - |
| golden | 66 | - | - | 66 | 66 |
| live_events | - | - | 16 | - | - |
| net_adapters | 17 | - | 17 | 18 | 17 |
| typec_pd_scenarios | 6 | - | 6 | 6 | 6 |
| usb_enumeration | 19 | - | 19 | 19 | 19 |
| doc-tests | 17 | 10 | 17 | 17 | 17 |

## Release commit

- `f506dfe` `chore(release): 0.13.0 — Devices6, battery-aware charging, displays, live events and cable reports`, both trailer lines present.
- Subject form is an inferred choice: conventional `chore(release):` per the orchestrator's commit rule rather than AGENTS.md's `Release X.Y.Z — <summary>`.

## Manual release steps left for the user

1. Annotated tag: `git tag -a v0.13.0` (on f506dfe or the later docs commit, as preferred).
2. `cargo publish --dry-run`, then `cargo publish` (irreversible).
3. `git push origin master && git push origin v0.13.0` (the tag triggers `.github/workflows/release.yml`).
4. Create the GitHub label `cable-report` (the issue form from 09-06 applies it; see `09-USER-SETUP.md`).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] `ethtool` listed as a section in the CHANGELOG Added bullet**
- **Found during:** Task 2 (reading the `FEATURES` doc comment)
- **Issue:** Task 1 followed the plan's wording and listed `ethtool` among the Devices6 sections; `src/dbus/v6.rs` documents it as a capability name between the sections and the verdict families.
- **Fix:** The bullet now says `Features` also names the capability `ethtool` in builds with the `ethtool` feature; README uses the same wording.
- **Files modified:** CHANGELOG.md
- **Commit:** bf80a1f

**2. [Scope] SUMMARY-key walk found 24 keys, not 4**
- **Found during:** Task 1
- **Issue:** Later SUMMARYs (09-03..09-06) name more Devices6 keys than at bcdce2b; some are resolved by the verbatim ledger rows (`power.role`, `identity.driver`, `power.sourcing_mw`, `power.declared_max_ma`), the rest (`link.capable_*`, `typec.*`, `cable.*`, `display.*`) needed key lines.
- **Fix:** One key list under the ledger subsection, with spec types, meanings and absence rules.
- **Commit:** 410fbb7

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: CHANGELOG.md `## [0.13.0] - 2026-12-07`, `#### Devices6 compared with Devices5`, both compare links
- FOUND: Cargo.toml and Cargo.lock root entry at 0.13.0 (Cargo.lock numstat 1/1)
- FOUND: commits 410fbb7, bf80a1f, 0804f85, f506dfe in `git log`
- Ledger loop over the 0.13.0 section: no output; SUMMARY-key and term loops: no output before the retitle
- `git tag --list v0.13.0`: empty; nothing pushed; `tests/dbus_interface.rs` untouched
