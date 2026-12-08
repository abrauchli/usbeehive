---
phase: "5"
slug: thunderbolt-link-data-link-verdict-and-cable-trust
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-07"
---

# Phase 5 - Validation Strategy

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `#[test]` plus golden harness `tests/golden.rs` |
| **Config file** | none (Cargo.toml test targets) |
| **Quick run command** | `cargo test --lib <module>` (one module filter per run) |
| **Full suite command** | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus` |
| **Estimated runtime** | about 60 seconds |

## Sampling Rate

- **After every task commit:** targeted `cargo test --lib <module>` or `--test <file>`
- **After every plan wave:** full suite plus `cargo clippy --all-targets --all-features -- -D warnings`
- **Before verification:** full suite green, goldens reviewed, `scripts/dbus-smoke.sh` run
- **Max feedback latency:** 120 seconds

## Per-Task Verification Map

| Requirement | Behavior | Test Type | Automated Command |
|-------------|----------|-----------|-------------------|
| LINK-01 | TB speed/lane parse, tb_class, XDomain kept, services/retimers skipped, usb4_port join, `tb:` ids | unit + golden | `cargo test --lib thunderbolt`; `cargo test --test golden tb_` |
| LINK-02 | ceilings gathered (companion root hub, usb_capability, TBT3 VDO, BOS, TB generation) | unit | `cargo test --lib datalink` |
| LINK-03 | all nine codes plus Fine, tie-break, same tier, drop rules | unit table + golden per code | `cargo test --lib datalink`; `cargo test --test golden` |
| LINK-04 | decode warnings, zero_vid grading, softening, not_read, plug/latency/EPR keys | unit | `cargo test --lib trust` |
| LINK-05 | proven only via data link or negotiated power; EPR beats proven | unit | `cargo test --lib trust` |
| LINK-06 | silicon table hits, "e-marker chip by X" | unit + golden | `cargo test --lib emarker_silicon` |
| LINK-07 | usb.ids parse, path order, injected path, cert_stat XID | unit + golden | `cargo test --lib usbids` |
| LINK-08 | fingerprints tolerant parse, size cap, match | unit | `cargo test --lib fingerprints` |
| Wire | Devices6 keys, new categories, Features, Devices5 unchanged | integration | `cargo test --no-default-features --features dbus --test dbus_v6_interface`; `--test dbus_interface` unedited and green |

## Wave 0 Requirements

- [ ] `tests/fixture_builder.rs` helpers: XDomain peer, usb4_port link/connector, plug alt-mode vdo, root hub speed, usb_capability, cert_stat, TB link attributes
- [ ] golden scenarios, one per reachable code (tb dock, chain, xdomain, unauthorized, TB3 cable at 20G, cable/host/device/hub limit, contradiction, unknown cable, Gen 2x2, e-marker chip, EPR with 20 V)
- [ ] unit test modules in `datalink.rs`, `trust.rs`, `emarker_silicon.rs`, `usbids.rs`, fingerprints reader
- [ ] `tests/golden.rs` model snapshot uses the injected usb.ids path

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Real TB/USB4 chain, route string, usb4_port connector join | LINK-01 | no TB hardware on the dev box | plug a TB dock, run `usbeehive` and compare routes and speeds |
| E-marked cables on real ports | LINK-02..06 | no Type-C/PD hardware here | plug known cables, compare the verdicts and trust state |

## Validation Sign-Off

- [ ] All tasks have automated verify or Wave 0 dependencies
- [ ] No 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
