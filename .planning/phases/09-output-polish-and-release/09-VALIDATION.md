---
phase: "9"
slug: "output-polish-and-release"
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-07"
---

# Phase 9 — Validation Strategy

Source of truth: `09-RESEARCH.md` section "Validation Architecture".

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test`; goldens via `tests/golden.rs` (`USBEEHIVE_UPDATE_GOLDEN=1`) |
| **Quick run command** | `cargo test --test golden` / `cargo test --lib <module>` |
| **Full suite command** | the AGENTS.md pre-release gate plus `scripts/dbus-smoke.sh` |

## Sampling Rate

- **After every task:** the targeted command for its requirement
- **After every plan:** `cargo test`, `cargo test --no-default-features --features dbus`, `cargo test --features drm`, both clippy lines
- **Before verify-work:** full gate green

## Per-Requirement Verification Map

| Req | Behavior | Command | Status |
|-----|----------|---------|--------|
| OUT-01 | `sources_for` tokens; Devices6 `sources`; text tags and JSON pinned | `cargo test --lib sources::`, `--test dbus_v6_interface`, `--test golden` | pending |
| OUT-02 | Markdown, fences, percent-encoding, cap, no serials; `--report` CLI | `cargo test --lib report::`, `--test golden`, `--test cli_smoke` | pending |
| OUT-03 | release gate | full gate + `scripts/dbus-smoke.sh` | pending |
| WIRE-05 | CHANGELOG covers ledger rows | grep per ledger term | pending |
| F1-F8 | see research table | per research | pending |

## Wave 0 Requirements

- [ ] `src/sources.rs` tests; `src/report.rs` tests; `report.md` golden view; scenarios `battery_charge_paused`, `display_studio_display_5k`

## Validation Sign-Off

- [ ] All tasks have an automated verify
- [ ] `nyquist_compliant: true` set once the above are green
