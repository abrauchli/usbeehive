---
phase: "1"
slug: "golden-harness-and-decode-fixes"
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-07"
---

# Phase 1 - Validation Strategy

Source of truth: `01-RESEARCH.md` section "Validation Architecture".

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | cargo test (libtest) |
| **Config file** | none |
| **Quick run command** | `cargo test --test golden` plus the targeted `cargo test --lib pd::` / `cable::` |
| **Full suite command** | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus` (+ fmt, clippy x2, doc x2 per AGENTS.md) |

## Sampling Rate

- After every task commit: targeted test + `cargo test --test golden`
- After every plan: full suite once
- Before verify-work: full suite green plus `cargo +1.85 build --locked --all-features`

## Per-Task Verification Map

See the Phase Requirements -> Test Map in `01-RESEARCH.md` (HARN-01..04, FIX-01..10); plans fill task IDs.

## Wave 0 Requirements

- [ ] `tests/golden.rs`, `tests/golden/` (+ pinned `usb.ids`)
- [ ] `tests/fixture_builder.rs`: `write_cable_pd_revision`, `write_partner_altmode`, hostile-string helpers
- [ ] `tests/capture.rs`

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Capture + replay of a real Type-C/PD machine | HARN-04, FIX-01..08 | Dev box has no Type-C/PD hardware | Human UAT on the laptop: `usbeehive --capture-sysfs DIR`, replay with `--sysfs-root` |

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
