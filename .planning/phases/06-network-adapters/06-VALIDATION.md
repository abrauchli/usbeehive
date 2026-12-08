---
phase: "6"
slug: "network-adapters"
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-07"
---

# Phase 6 — Validation Strategy

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `#[test]` (cargo test) plus golden harness `tests/golden.rs` |
| **Config file** | none (features gate test files) |
| **Quick run command** | `cargo test --lib net` (targeted per task; add `--test golden` when output changes) |
| **Full suite command** | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus && cargo test --features ethtool` |
| **Estimated runtime** | ~120 seconds |

## Sampling Rate

- **After every task commit:** targeted test for the touched module
- **After every plan:** full suite command
- **Before verify-work:** full suite plus the AGENTS.md release gate and `scripts/dbus-smoke.sh`
- **Max feedback latency:** 120 seconds

## Per-Task Verification Map

See 06-RESEARCH.md "Validation Architecture" (Phase Requirements to Test Map); the planner fills task IDs into each plan's `<verify>` blocks.

## Wave 0 Requirements

- [ ] `tests/fixture_builder.rs` net helpers (USB, wireless, PCIe, virtual)
- [ ] `tests/net_adapters.rs` join and qualification scenarios
- [ ] ethtool byte fixtures in `src/net.rs` tests
- [ ] new `tests/golden.rs` scenarios
- [ ] cfg-aware `FEATURES` exact-list tests

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Real USB Ethernet adapter shows `network` section and verdict | NET-01 | No USB NIC on dev box | Plug a USB 2.5 GbE adapter into a USB 2 port; run `usbeehive` and `busctl` on Devices6 |
| ethtool probe on a USB adapter | NET-02 | Same | `cargo run --features ethtool` as an unprivileged user |

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] No 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
