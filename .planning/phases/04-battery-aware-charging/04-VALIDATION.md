---
phase: "4"
slug: battery-aware-charging
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-07"
---

# Phase 4 - Validation Strategy

> Per-phase validation contract. Source: the Validation Architecture section of 04-RESEARCH.md. CHG-05 is out of the plans (pending user decision), so its test row is dropped.

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `cargo test` (unit `#[cfg(test)]`, `tests/*.rs`, golden harness `tests/golden.rs`) |
| **Config file** | none (Cargo) |
| **Quick run command** | `cargo test --lib battery` / `cargo test --test battery_scenarios` (plus the touched module) |
| **Full suite command** | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus` |
| **Estimated runtime** | about 60 seconds |

## Sampling Rate

- **After every task commit:** the targeted `cargo test --lib <module>` or `--test <file>`
- **After every plan:** full suite command plus `cargo test --test golden` without the update variable
- **Before verify:** AGENTS.md gate (fmt, both clippy lines, three test lines, both rustdoc lines)
- **Max feedback latency:** 120 seconds

## Per-Task Verification Map

| Requirement | Behavior | Test Type | Automated Command | File Exists |
|-------------|----------|-----------|-------------------|-------------|
| CHG-01 | type/scope selection, HID skipped, ACAD, macsmc, two batteries, no battery, `Long_Life`/`Long Life`, N/A | unit + fixtures | `cargo test --lib battery`; `cargo test --test battery_scenarios` | W0 |
| CHG-01 | capture copies BAT/AC, not `hid-*`, strips serials | unit + round trip | `cargo test --lib capture`; `cargo test --test capture` | yes |
| CHG-02 | each code, precedence, Unknown is no fault, no battery keeps verdict, hedge gone | unit + golden | `cargo test --lib diagnostic verdict`; `cargo test --test golden` | yes, new cases |
| CHG-02 | Devices5 byte-identical for battery fixtures | integration (not `dbus_interface.rs`) | `cargo test --no-default-features --features dbus` | yes |
| CHG-03 | `BatteryHold` timing, one-shot answers at once, capacity-only diff empty, wake returned | unit + integration | `cargo test --lib battery::`; `cargo test --test battery_scenarios` | W0 |
| CHG-03 | `power_supply` subscription, Devices6 battery keys, FEATURES list | unit + integration | `cargo test --lib watch`; `cargo test --no-default-features --features dbus --test dbus_v6_interface` | yes |
| CHG-04 | no "delivered"/"measured" in verdict and CLI text | golden-wide scan | `cargo test --test golden` | W0 |

## Wave 0 Requirements

- [ ] `tests/fixture_builder.rs`: `write_power_supply` helper
- [ ] `tests/battery_scenarios.rs`: CHG-01/02/03 fixture matrix
- [ ] Golden scenarios: `battery_charge_limit_reached`, `battery_firmware_long_life`, `battery_on_hold`, `battery_full`, `on_battery_with_charger`, `hid_battery_only`
- [ ] CHG-04 word-scan test
- [ ] `src/battery.rs` unit tests including `BatteryHold`

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Battery verdicts on a real UCSI laptop with charger | CHG-02, CHG-03 | dev box has no battery or Type-C | run `usbeehive` at charge limit, full, inhibit-charge; watch `usbeehived` for the 5 s hold |

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] No 3 consecutive tasks without automated verify
- [ ] No watch-mode flags
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
