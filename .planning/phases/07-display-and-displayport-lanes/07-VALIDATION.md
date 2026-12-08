---
phase: "7"
slug: "display-and-displayport-lanes"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-07"
---

# Phase 7 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust `#[test]` (cargo test) plus golden harness `tests/golden.rs` |
| **Config file** | none (Cargo features select suites) |
| **Quick run command** | `cargo test --lib edid` / `cargo test --lib display` / `cargo test --test golden <scenario>` |
| **Full suite command** | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus && cargo test --features drm` |
| **Estimated runtime** | ~60 seconds |

---

## Sampling Rate

- **After every task commit:** Run the targeted command from 07-RESEARCH.md Validation Architecture
- **After every plan wave:** Run the full suite command above
- **Before `/gsd-verify-work`:** Full suite must be green
- **Max feedback latency:** 60 seconds

---

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 7-01-01 | 01 | 1 | LINK-09 | T-07-01 | Lanes only from pin C, D or E of an entered DP mode whose configuration is not `USB` | unit + golden | `cargo test --lib typec:: && cargo test --test golden` | new in task | ⬜ pending |
| 7-01-02 | 01 | 1 | LINK-09 | T-07-01 | `typec.dp_pin_assignment` through an explicit match; unmapped pin publishes `unknown` | unit + integration | `cargo test --no-default-features --features dbus --lib dbus::v6::typec && cargo test --no-default-features --features dbus --test dbus_v6_interface dp_lanes` | new in task | ⬜ pending |
| 7-01-03 | 01 | 1 | LINK-09 | T-07-02 | Capture copies only the plain files of `displayport/` | integration + golden | `cargo test --test capture && cargo test --test golden` | new in task | ⬜ pending |
| 7-02-01 | 02 | 1 | DISP-01 | T-07-03, T-07-04, T-07-05 | No panic on any fixture prefix; serial never decoded; name printable ASCII only | unit | `cargo test --lib edid:: && cargo test --no-default-features --lib edid::` | new in task | ⬜ pending |
| 7-02-02 | 02 | 1 | DISP-01 | T-07-03 | Table lookups and timing slots read through checked slices | unit | `cargo test --lib edid::` | new in task | ⬜ pending |
| 7-02-03 | 02 | 1 | DISP-01 | T-07-06 | `exact_int` guards every float-to-integer step | unit | `cargo test --lib edid:: && cargo test --no-default-features --lib edid::` | new in task | ⬜ pending |
| 7-03-01 | 03 | 2 | DISP-01 | T-07-07, T-07-09 | CTA `d` clamped; top mode is the native picture, never a 4:2:0-only or scaled VIC | unit | `cargo test --lib edid:: && cargo test --no-default-features --lib edid::` | new in task | ⬜ pending |
| 7-03-02 | 03 | 2 | DISP-01 | T-07-07, T-07-08 | DisplayID section and payload lengths bounded; widened clock math | unit | `cargo test --lib edid::` | new in task | ⬜ pending |
| 7-03-03 | 03 | 2 | DISP-01 | T-07-07 | No panic on prefixes, 4096 random buffers, 0xFF fills, oversized counts (overflow-checked build) | unit (fuzz-style) | `cargo test --lib edid:: && cargo test --no-default-features --lib edid::` | new in task | ⬜ pending |
| 7-04-01 | 04 | 3 | DISP-02, DISP-01 | T-07-10, T-07-11, T-07-12 | Snapshot holds no EDID serial; monitor names escaped by `term()`; reads capped at 64 KiB | unit + golden | `cargo test --lib display:: && cargo test --lib sysfs::drm && cargo test --test golden` | new in task | ⬜ pending |
| 7-04-02 | 04 | 3 | DISP-02 | T-07-14 | Devices5 lists, counts, JSON and signals exclude displays; `tests/dbus_interface.rs` unedited | unit + integration | `cargo test --no-default-features --features dbus --lib dbus:: && cargo test --no-default-features --features dbus --test dbus_v6_interface && cargo test --no-default-features --features dbus --test dbus_interface` | new in task | ⬜ pending |
| 7-04-03 | 04 | 3 | DISP-02 | T-07-13 | Join follows the kernel link first; heuristic only when unambiguous and HPD not low | unit + golden + integration | `cargo test --lib topology:: && cargo test --lib display:: && cargo test --test golden && cargo test --no-default-features --features dbus --test dbus_v6_interface display_on_typec` | new in task | ⬜ pending |
| 7-05-01 | 05 | 4 | DISP-03 | T-07-19 | No display verdict names the cable or a remedy | unit + golden + integration | `cargo test --lib verdict:: && cargo test --test golden && cargo test --no-default-features --features dbus --test dbus_v6_interface` | new in task | ⬜ pending |
| 7-05-02 | 05 | 4 | DISP-03 | T-07-15, T-07-16, T-07-17, T-07-18, T-07-SC | Struct sizes asserted; DRM master dropped; no zero mode count; only `card<digits>` opened; lock unchanged | unit + build | `cargo test --features drm --lib sysfs::kms && cargo test --features drm --test golden && cargo test --test golden && git diff --quiet HEAD -- Cargo.lock && cargo +1.85 build --locked --all-features` | new in task | ⬜ pending |
| 7-05-03 | 05 | 4 | LINK-09, DISP-01, DISP-02, DISP-03 | — | Full release gate incl. `--features drm` | gate | `cargo fmt --all --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus && cargo test --features drm` | existing | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

Existing infrastructure covers all phase requirements (cargo test, `tests/golden.rs`, `tests/fixture_builder.rs`). Every task writes its own tests first (`tdd="true"`); the fixtures they need are created inside the tasks, no separate Wave 0 plan:

- [ ] `tests/fixtures/edid/samsung-ls34a650u.bin` (zeroed serial, sha256 `0ee70962...`) — 7-02-01
- [ ] `src/edid/test_vectors.rs` (Samsung plus upstream WhatCable hex vectors) — 7-03-01, 7-03-02
- [ ] `tests/fixture_builder.rs`: `write_partner_dp` (7-01-01), `write_drm_connector` and `samsung_edid` (7-04-01), `link_drm_typec` (7-04-03)
- [ ] CI matrix `--features drm` and AGENTS gate line `cargo test --features drm` — 7-05-02, 7-05-03

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| DP lane count and display join on a real USB-C DP alt-mode monitor | LINK-09, DISP-02 | This host has no Type-C class; fixtures cover the logic | On a USB-C laptop with a DP alt-mode monitor: `usbeehive` shows "DisplayPort lanes" on the port and the monitor under Displays "Connected through" that port |
| Live KMS read on this host's HDMI monitor | DISP-03 | Needs seat access to `/dev/dri/card1` and an awake monitor | `cargo run --features drm -- --list`: `read` with the monitor awake (verdict `fine` at 3440x1440 at 100 Hz, `below_monitor_maximum` at a lower mode), `not_driven` when it sleeps |
| Live KMS read on a Type-C display with pin D | DISP-03 | Hardware with a 2-lane DP alt-mode adapter | Run at a mode below the top mode: verdict `adapter_limit` when the top mode exceeds 2 HBR3 lanes, else `below_monitor_maximum` |

Non-blocking: recorded as pending human UAT; automated tests cover every code path with fixtures.

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 7s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** {pending / approved YYYY-MM-DD}
