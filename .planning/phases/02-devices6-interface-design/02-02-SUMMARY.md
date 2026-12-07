---
phase: 02-devices6-interface-design
plan: 02
subsystem: dbus-wire-design
status: complete
tags: [dbus, devices6, verdicts, signals, semantic-ledger, spec]
requires:
  - "02-01 (sections 1-6 of DBUS-V6-DESIGN-SPEC.md)"
provides:
  - "Generic verdict envelope with facts keys and 41 codes across 8 families"
  - "VerdictChanged (sssa{sv}) and DevicesChanged (ussa(ss)a{sv}) with no-replay rule and emission order"
  - "Semantic-change ledger: FIX-01..FIX-11 plus every Devices6-only change, with CHANGELOG lines"
  - "Serving decision: Devices5 and Devices6 side by side, 6.2 key allowlist, test freeze, deprecation, removal policy"
  - "Devices6 introspection XML, worked examples, Phase 3-9 hand-off"
affects: [02-03, 02-04, phase-03, phase-04, phase-05, phase-06, phase-07, phase-08, phase-09]
tech-stack:
  added: []
  patterns: ["one verdict envelope for every family", "grouped change event plus per-verdict transition signal", "Devices5 projected through a key allowlist"]
key-files:
  created: []
  modified:
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
decisions:
  - "Severity per code: only data_rate degraded is a data-side warning; cable_trust never reaches warning; hub_power over_budget is a notice; charging on_battery_with_charger and fault over_current are warnings (inferred)"
  - "VerdictChanged raised also fires for verdicts on newly added entries, after their DevicesChanged; removed entries get no cleared; cleared carries the last verdict (inferred)"
  - "Devices6 DevicesChanged changed excludes verdict-only changes; notable is false for every changed event (inferred)"
  - "Emission order per refresh: Generation, then DevicesChanged (removed, reconnected, added, changed), then VerdictChanged (inferred)"
  - "PropertiesChanged policy: Version, SchemaVersion, Features const; Generation, DeviceCount false (inferred)"
  - "Devices5 allowlist is the 54 keys of section 6.2, including Phase 1's cable.decode_warning and cable.vpd (deviation from the plan's 52)"
  - "FIX-11 changes data-rate attribution, not usb_link_verdict values (inferred)"
metrics:
  duration: 13min
  completed: 2026-12-07
  tasks: 3
  files: 1
actuals:
  tokens: 20400
  tasks: 3
  commits: 3
plan_head_before: a10adacbcaad9b85de02cf850827b0d0684ede65
plan_head_after: 7ca533be52753bd338e9fc8e9ca97e5f031c19dc
---

# Phase 2 Plan 02: Devices6 verdicts, signals, ledger and serving Summary

`.planning/specs/DBUS-V6-DESIGN-SPEC.md` now has all 13 sections: a single verdict envelope (family, code, severity, culprit, summary, detail, typed facts, since_generation) covering 41 codes in 8 families; `VerdictChanged` and grouped `DevicesChanged` with no replay; a FIX-01..FIX-11 semantic ledger whose Devices5 carriers were read from `src/` and the Phase 1 plans; side-by-side serving with a Devices5 key allowlist; the Devices6 introspection XML; worked examples; and the Phase 3-9 hand-off.

## What was built

- **Task 1 (dc157fa):** section 7 (envelope keys, 40-odd facts keys, one table per family with severity, culprit, facts, phase and Devices5 equivalent, and how data_rate differs from data_link); section 8 (both signals, change/kind/reason tokens, D-11 refetch rule, emission order, Phase 3 ungrouped skeleton, 8.3 replacement table for all seven signals plus ListPorts and Diagnose); section 4 tables 4.41-4.47 and the CHG-02/CHG-05 rows of 4.8.
- **Task 2 (c73a395):** section 9 ledger (11 FIX rows plus 31 Devices6-only rows, each with a CHANGELOG line); section 10 serving decision (byte-identical Devices5 signatures, allowlist, freeze point, `org.freedesktop.DBus.Deprecated`, removal not before 0.14.0).
- **Task 3 (7ca533b):** section 11 XML (4 methods, 5 properties, 2 signals) plus the deprecated Devices5 element; section 12 examples (`typec:port0` cable limit, RTL8153 `usb:5-2.1.1` with hub culprit, a raised VerdictChanged and a reconnected DevicesChanged); section 13 hand-off; consistency pass.

## Verification

- Task 1 verify commands: 64/64 and 25/25.
- Task 2 verify command: 30/30.
- Task 3 verify command: 28/28; guard (Phase 2 commits outside `.planning/`): 0.
- 13 numbered sections in order.
- Consistency script: every section-12 key is in section 5 (or is an envelope, facts or DevicesChanged detail key), every section named in section 5 is in 2.2, every enum token in section 12 and every 7.2 code is in a section 4 table.
- No code tests: paper-only plan; `src/` and `tests/` untouched.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] Section 6.2 lacked two Devices5 keys Phase 1 adds**
- **Found during:** Task 2 (reading the Phase 1 plans for Devices5 carriers)
- **Issue:** plans 01-04 and 01-05 add the Devices5 properties `cable.decode_warning` (FIX-04) and `cable.vpd` (FIX-07). Section 6.2 listed 52 keys, and the plan's "allowlist of exactly the 52 keys" would have stripped both from Devices5 after Phase 3, breaking D-12 (Devices5 gets the corrected values) and Phase 1's own assertions.
- **Fix:** added both rows to 6.2 (54 keys), a `cable.vpd` row to section 5, `cable.decode_warning` as a source of `trust.flags`; section 10 defines the allowlist as the section 6.2 keys (54).
- **Files modified:** .planning/specs/DBUS-V6-DESIGN-SPEC.md
- **Commit:** c73a395

Smaller additions, marked `(inferred)` in the spec: a `reason` token table (4.46), a pointer table of the non-charging family codes (4.47), and a facts-key table in 7.1 so facts keys have one meaning across families.

## Decisions awaiting the user

- `hub_power` (D-08's inferred family) is specified as `within_budget` / `over_budget`, the latter a `notice`.
- `cable_trust` never reaches `warning`, so trust findings never notify.
- Devices5 removal needs the user's go-ahead even after 0.14.0 and usbee's Devices6 release.

## Self-Check: PASSED

- FOUND: .planning/specs/DBUS-V6-DESIGN-SPEC.md
- FOUND: dc157fa (ancestor of HEAD)
- FOUND: c73a395 (ancestor of HEAD)
- FOUND: 7ca533b (ancestor of HEAD)
