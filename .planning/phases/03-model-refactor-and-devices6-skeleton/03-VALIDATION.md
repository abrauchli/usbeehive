---
phase: "3"
slug: "model-refactor-and-devices6-skeleton"
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-07"
---

# Phase 3 - Validation Strategy

Source of truth: `03-RESEARCH.md` section "Validation Architecture" (requirement -> test map, Wave 0 gaps).

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | cargo test (libtest) plus golden harness `tests/golden.rs` |
| **Config file** | none |
| **Quick run command** | `cargo test --test golden` plus the targeted `cargo test --lib <module>::` |
| **Full suite command** | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus` (+ fmt, clippy x2, doc x2, 1.85 MSRV build per AGENTS.md) |

## Sampling Rate

- After every task commit: targeted test + `cargo test --test golden` for summary/output changes
- After every plan: full suite once
- Before verify-work: full gate green, `git diff --exit-code tests/dbus_interface.rs`

## Per-Task Verification Map

See the Phase Requirements -> Test Map in `03-RESEARCH.md`; plans fill task IDs.

## Wave 0 Requirements

- [ ] `src/topology.rs`, `src/verdict.rs` unit tests
- [ ] `src/watch.rs` `Debounce` tests (clock-injected)
- [ ] `src/sysfs/reader.rs` helper tests
- [ ] `tests/dbus_v6_interface.rs`, `src/dbus/emit.rs` recording-sink tests
- [ ] Golden scenarios `ss_degraded_behind_usb2_hub`, `dock_companion_only`

## Manual-Only Verifications

- Both interfaces on a live bus (`dbus-run-session` smoke); hardware UAT of FIX-11 and external hub depth with a real dock (pending human UAT).
