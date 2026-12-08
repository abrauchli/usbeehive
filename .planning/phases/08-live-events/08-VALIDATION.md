---
phase: "08"
slug: live-events
status: validated
nyquist_compliant: true
wave_0_complete: true
created: "2026-12-07"
---

# Phase 08 - Validation Strategy

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | `cargo test` (libtest), fixtures via `tests/fixture_builder.rs` |
| **Config file** | none (`Cargo.toml` features) |
| **Quick run command** | `cargo test --no-default-features --features dbus --lib -- group fault resume emit kernel verdict` |
| **Full suite command** | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus` |
| **Estimated runtime** | ~120 seconds |

## Sampling Rate

- **After every task commit:** the quick run command (module filter)
- **After every plan wave:** the full suite command plus both clippy lines
- **Before verify-work:** full AGENTS.md release gate plus `scripts/dbus-smoke.sh`

## Per-Task Verification Map

| Req | Behavior | Test Type | Automated Command |
|-----|----------|-----------|-------------------|
| LIVE-01 | Dock adds as one group rooted at the dock | integration | `cargo test --no-default-features --features dbus --test live_events` |
| LIVE-01 | Same-id devnum bump gives one `reconnected` | unit + integration | `cargo test --no-default-features --features dbus --lib dbus::group` |
| LIVE-01 | Devices5 plan unchanged | existing | `cargo test --no-default-features --features dbus --test dbus_interface` |
| LIVE-02 | Counter delta, rebase, port-name mapping | unit | `cargo test --lib fault` |
| LIVE-02 | Hedged remedy-free wording | unit | `cargo test --lib verdict` |
| LIVE-02 | No fault around resume; none without tracking | unit + integration | `cargo test --no-default-features --features dbus --test live_events` |
| both | Goldens unchanged | existing | `cargo test --test golden` |

## Wave 0 Requirements

- [ ] `tests/live_events.rs` plus a dock fixture helper (SS + USB 2 hubs, peer links, devnum, typec partner usb child)
- [ ] fixture helper writing `over_current_count` into a port dir

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Dock hot-plug storm yields one grouped event | LIVE-01 | needs a real dock | `gdbus monitor --session --dest org.usbeehive.Devices` while plugging a multi-device dock |
| Real over-current | LIVE-02 | needs a faulty load | watch `fault` verdict `over_current` |
| Suspend/resume raises no hint | LIVE-02 | needs real suspend | suspend, wake, confirm reason `resume` and no `fault` |

## Validation Sign-Off

- [ ] All tasks have automated verify or Wave 0 dependencies
- [ ] No 3 consecutive tasks without automated verify
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
