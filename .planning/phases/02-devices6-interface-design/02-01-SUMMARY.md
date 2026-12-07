---
phase: 02-devices6-interface-design
plan: 01
subsystem: dbus-wire-design
status: complete
tags: [dbus, devices6, wire-contract, spec]
requires: []
provides:
  - "Devices6 wire shape (ssssssa{sv}) with 13 sections"
  - "Typing and evolution rules (D-04)"
  - "40 enum token tables (Devices5 string to lower_snake_case token)"
  - "Key/type/since table covering all 13 milestone fields"
  - "Complete Devices5 to Devices6 mapping (37 fields, 52 keys, 14 members)"
affects: [02-02, 02-03, 02-04, phase-03, phase-04, phase-05, phase-06, phase-07, phase-08, phase-09]
tech-stack:
  added: []
  patterns: ["typed core plus a{sv} sections", "explicit enum token tables", "absence means unknown, known-false flags published"]
key-files:
  created:
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
  modified: []
decisions:
  - "Thunderbolt device routers, XDomain peers and external monitors are their own entries (tb:, drm: ids; categories thunderbolt_device, thunderbolt_peer, display); USB NICs get a network section; the system battery rides as a battery section on every typec_port entry (inferred)"
  - "category token for TypeCPort is typec_port, matching the typec: id prefix and section name (inferred)"
  - "Refresh returns the new Generation; GetDevice on an unknown id returns org.usbeehive.Error.NoSuchDevice (inferred)"
  - "Generation increments only on refreshes that emit DevicesChanged or VerdictChanged, not on power-magnitude jitter; restarts at 1 with the daemon (inferred)"
  - "Features lists section names, capability names and verdict:<family> names (inferred)"
  - "Devices5 transport.usb2/usb3, usb_capable_speed, usb_link_degraded, cable.data_speed_limit, cable.no_emarker and active_pdo_index are dropped with recorded replacements"
metrics:
  duration: 10min
  completed: 2026-12-07
  tasks: 2
  files: 1
actuals:
  tokens: 21000
  tasks: 2
  commits: 2
plan_head_before: d9360145af97f423725d545fef6ecfb30df6c45d
plan_head_after: 9233e6ff7d92c1869101004ae97a30bf72687948
---

# Phase 2 Plan 01: Devices6 wire design, sections 1-6 Summary

Devices6 paper contract in `.planning/specs/DBUS-V6-DESIGN-SPEC.md`: a frozen `(ssssssa{sv})` core plus 13 typed sections, the D-04 typing rules, 40 explicit enum token tables, a 147-row key/type/since table covering every milestone field, and a full Devices5 to Devices6 mapping.

## What was built

- **Sections 1-4 (task 1, ea07ac1):** scope and the D-01..D-15 decision index; entry signature and `id` forms (`usb:`, `typec:port0`, new `tb:` and `drm:`); the entry-kind decision for each new milestone input; section table (13 sections, `verdicts` as `aa{sv}`); properties and methods (`SchemaVersion`, `Generation`, `Features`, `GetDevice`, `Refresh -> Generation`); rejected alternatives citing the 0.6.0/0.7.0/0.9.0/0.10.0 bumps; typing rules with both sentences verbatim and the T-02-01..03 notes; enum tables 4.1-4.25.
- **Sections 5-6 (task 2, 9233e6f):** enum tables 4.26-4.40 (battery status, charge behaviour, charge type, trust state, flag code, severity and kind, duplex, operstate, live mode outcome, connector type, TB generation class, vendor source, plug type, DP pin assignment); the key/type/since table with all 13 milestone labels and every requirement ID; 6.1 (37 positional fields), 6.2 (52 property keys), 6.3 (14 interface members).

## Verification

- Task 1 verify commands: 24/24 and 45/45.
- Task 2 verify commands: 48/48 and 103/103.
- Type column of section 5 uses only `s`, `b`, `u`, `d`, `as`, `a{sv}`, `aa{sv}`.
- Plan guard: no `docs(02-0x)` commit touches anything outside `.planning/` (prints 0).
- No code tests run: paper-only plan, `src/` and `tests/` untouched by design.

## Deviations from Plan

None in substance. Two small additions, both inferred and marked in the spec:

- `kernel` section also rides on `typec_port` entries, to carry `kernel.reenumeration_count` (LIVE-02 counts re-enumerations while the Type-C partner stays attached).
- `cable.fingerprint_name` (LINK-08) is labeled `vendor source`, since the plan named no label for it.

`src/` was identical to 2e0eb1d when read; no Devices5 key beyond the 50 plus Phase 1's two exists, so section 6.2 maps exactly 52.

## Notes for plan 02-02

- Section 4 ends at table 4.40; 02-02 appends severity, culprit, change and kind tables before `## 5.`.
- Verdict codes for `data_link`, `display` and the CHG-02/CHG-05 battery codes are referenced from section 5 but defined in section 7.
- `Generation` semantics in 2.3 assume `DevicesChanged`/`VerdictChanged` are the only increment triggers; section 8 should match.

## Self-Check: PASSED

- FOUND: .planning/specs/DBUS-V6-DESIGN-SPEC.md
- FOUND: ea07ac1 (ancestor of HEAD)
- FOUND: 9233e6f (ancestor of HEAD)
