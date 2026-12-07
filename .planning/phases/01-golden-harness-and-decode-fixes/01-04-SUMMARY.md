---
phase: 01-golden-harness-and-decode-fixes
plan: 04
subsystem: pd-decoders
tags: [rust, usb-pd, cable-vdo, epr, golden-tests]
status: complete

requires:
  - "01-01 golden harness and 0.12.1 baseline goldens"
provides:
  - "pd::decode_cable_vdo(vdo, kind, rev): revision-aware PD 2.0 / PD 3.x Cable VDO decoder"
  - "pd::PdRevision, CableKind, CableVdoLayout, CableDecodeWarning, CableSpeed::Reserved, CableCurrent::Reserved"
  - "pd::cable_max_watts + pd::MAX_PD_DELIVERY_VOLTS: the single home of the 240/100 W rule (D-09, inferred)"
  - "CableVdo.layout_contradiction (PD 3.x passive bit 3), consumed by 01-05 FIX-07"
  - "TypeCCable.pd_revision; CableInfo.max_vbus_volts, epr_capable, vdo_layout, decode_warnings"
  - "cable.decode_warning property, rendered as a yellow 'Cable e-marker warning:' line"
affects: [01-05, 01-07, phase-2-wire-ledger, phase-4, phase-5, phase-9-release-notes]

actuals:
  tokens: 21841
  tasks: 3
  commits: 3
plan_head_before: 3bb3665599d161b33561aefd3f3fc5e332b9db06
plan_head_after: 1a42e595fc33b994f31b065940bf5fc210bb3492

tech-stack:
  added: []
  patterns:
    - "Choose the VDO layout first (cable_vdo_layout), then decode fields"
    - "Reserved encodings carried as data (Reserved(u8) variants + CableDecodeWarning), never mapped silently"
    - "Every cable volts x amps product goes through pd::cable_max_watts"

key-files:
  created: []
  modified:
    - src/pd.rs
    - src/typec.rs
    - src/sysfs/typec.rs
    - src/cable.rs
    - src/lib.rs
    - src/summary.rs
    - src/output.rs
    - examples/decode_cable_vdo.rs
    - examples/cable_info.rs
    - tests/typec_pd_scenarios.rs
    - tests/golden/ (11 scenarios, 34 view files)
    - README.md
    - CHANGELOG.md

key-decisions:
  - "[inferred D-09, awaiting user] 50 V cables reach 48 V (240 W at 5 A) only with the EPR bit; otherwise 20 V (100 W). Lives only in pd::cable_max_watts and pd::MAX_PD_DELIVERY_VOLTS"
  - "[inferred] Reserved current (encoding 3) contributes 0 W (unknown), so CableLimit never fires on garbage"
  - "[inferred] #[non_exhaustive] on ProductType, CableSpeed, CableCurrent, CableVdo and all new decode enums (API already breaks for 0.13)"
  - "[inferred] PD 3.x passive bit 3 is decoded as CableVdo.layout_contradiction, never a trust flag; 01-05 classifies with it"

patterns-established:
  - "Decoder signature (vdo, kind, rev): callers derive kind from the ID header and rev from PdRevision::parse(&cable.pd_revision)"

requirements-completed: [FIX-01, FIX-02, FIX-03, FIX-04]

coverage:
  - id: D1
    description: "Revision-aware Cable VDO decode (deprecated max VBUS, PD 2.0 layout, VBUS-through and reserved bits by type/revision)"
    requirement: FIX-01
    verification:
      - kind: unit
        ref: "cargo test --lib pd:: (27 passed) incl. pd20_vector_with_revision, pd20_vector_without_revision, deprecated_max_vbus_encodings_read_20v, decoder_is_total"
        status: pass
      - kind: integration
        ref: "cargo test --test golden (pd20_cable, pd20_cable_unknown_rev: 150W -> 60W)"
        status: pass
  - id: D2
    description: "48 V cap and EPR-only 240 W rule in one function"
    requirement: FIX-02
    verification:
      - kind: unit
        ref: "pd::tests::cable_max_watts_rule, epr_cable_50v_5a_marks_240w, cable_50v_5a_without_epr_bit_marks_100w"
        status: pass
      - kind: integration
        ref: "golden epr_charger_epr_cable 240W; epr_charger_spr_cable 100W + CableLimit; typec_pd_scenarios 100W"
        status: pass
  - id: D3
    description: "Reserved-bits flag only for PD 3.x passive bits 8..7; bit 3 never a flag"
    requirement: FIX-03
    verification:
      - kind: unit
        ref: "pd::tests::active_bits_3_and_4_are_fields_not_flags, reserved_bits_pd3_passive_bits_8_7; cable::tests::trust_reserved_bits_fires_on_dirty_vdo, pd20_cable_raises_no_flag_and_rates_60w"
        status: pass
  - id: D4
    description: "Reserved speed/current visible with a yellow warning, 0 W, excluded from speed comparisons"
    requirement: FIX-04
    verification:
      - kind: unit
        ref: "summary::tests::reserved_cable_speed_never_limits_data, cable_decode_warning_joins_labels; output decode_warning_renders_yellow_sentence"
        status: pass
      - kind: integration
        ref: "golden reserved_values_cable, vpd_identity"
        status: pass

duration: 5min
completed: 2026-12-07
---

# Phase 1 Plan 04: Revision-aware Cable VDO decoder Summary

**One `decode_cable_vdo(vdo, kind, rev)` that picks the PD 2.0 or PD 3.x layout from the cable's `usb_power_delivery_revision`, caps cable power at 48 V with 240 W only for EPR cables, keeps the reserved-bits trust flag to PD 3.x passive bits 8..7, and surfaces reserved speed/current as `Reserved` plus a yellow `Cable e-marker warning:` line.**

## Performance

- **Duration:** about 5 min (2026-12-07T20:24:05Z to 20:29Z)
- **Tasks:** 3/3
- **Files:** 46 changed (12 source/doc files plus 34 golden views)

## Accomplishments

- `src/pd.rs`: `PdRevision` (`parse`: "3.1", "2.0", "3" accepted; "0.0", "", garbage give `None`), `CableKind`, `CableVdoLayout`, `CableDecodeWarning` + `cable_decode_warning_label`, `cable_vdo_layout`, `cable_vdo_reserved_bits_set(vdo, kind, rev)`, `MAX_PD_DELIVERY_VOLTS = 48`, `cable_max_watts`, and the new `CableVdo` fields (`max_vbus_volts: Option<u32>`, `max_vbus_deprecated`, `epr_capable`, `layout`, `reserved_bits_set`, `layout_contradiction`, `warnings()`). PD 2.0 speeds 3..7 and PD 3.x speeds 5..7 become `Reserved(n)`; current 3 becomes `Reserved(3)`.
- `TypeCCable.pd_revision` read from `{port}-cable/usb_power_delivery_revision` via `reader::read_attr`.
- `CableInfo::from_typec_cable` derives the kind from the ID header and the revision from `pd_revision`, and fills the four new fields; `trust.reserved_bits_set` comes from the decoder.
- `cable.decode_warning` property (additive on Devices5) and its yellow rendering; the cable-vs-partner speed check filters out `Reserved` before comparing.
- `examples/decode_cable_vdo.rs` takes an optional PD revision and prints layout, max VBUS (or `unknown`), EPR and warnings; the stale `-p usbeehive-core` run lines are fixed in both examples.
- README example and CHANGELOG `[Unreleased]` (`### Changed`, `### Fixed`) document every value and API change. Version stays 0.12.1.

## Golden diff review (D-05)

Every changed golden line was checked against the plan's expectation table; nothing outside it changed. The six non-cable scenarios (`empty_port`, `usb_behind_hub`, `dfp_host_partner`, `power_brick_partner`, `altmode_dp_active_tb_advertised`, `hostile_strings`) are byte-identical.

Task 1 (`a3b6979`):

| Scenario | Text / CLI JSON change | model.json change | Why |
|---|---|---|---|
| epr_charger_epr_cable | `Cable max power: 250W` to `240W`; `maxWatts` 250 to 240 | `max_watts` 240, `max_vbus_volts` 50, `epr_capable` true, `vdo_layout` Pd3, `pd_revision` "3.1" | FIX-02: 48 V cap with the EPR bit |
| epr_charger_spr_cable | `250W` to `100W`; diagnostic `Charging at up to 140W` becomes yellow `Cable is limiting charging speed` / `Cable rated for 100W, but charger can deliver 140W` | `charging_diag` CableLimit, `epr_capable` false | FIX-02: no EPR bit, SPR 20 V ceiling (the new warning is the correct verdict, RESEARCH Pitfall 4) |
| active_usb4_cable | `Cable trust: reserved bits set` removed | `reserved_bits_set` false, field additions | FIX-03: bits 3/4 are SOP'' and VBUS-through on active cables |
| pd20_cable | `150W` to `60W`; reserved-bits line removed | `max_vbus_volts` 20, `vdo_layout` Pd2 | FIX-01/03: PD 2.0 directionality bits no longer read as 50 V and reserved bits |
| pd20_cable_unknown_rev | same as pd20_cable | `max_vbus_volts` null, `vdo_layout` Pd2, `pd_revision` "" | FIX-01: heuristic picks PD 2.0, max VBUS unknown, SPR floor gives 60 W |
| reserved_values_cable | speed and current read `Reserved`; `Cable max power: 18W` removed | `{"Reserved":5}`, `{"Reserved":3}`, `max_watts` 0, two `decode_warnings` | FIX-04 |
| passive_vdo_bit3 | reserved-bits line removed; still passive | `reserved_bits_set` false | FIX-03: bit 3 is a layout contradiction, not a trust flag (01-05 reclassifies) |
| vpd_identity | speed `USB 2.0` to `Reserved`; `36W` to `18W`; reserved-bits line stays | `{"Reserved":7}`, field additions | VPD VDO decoded as a passive cable until 01-05: speed bits 7 are reserved, max-VBUS encoding 2 is deprecated (20 V x 0.9 A), bit 8 stays reserved under PD 3.x passive |
| zero_vid_cable, kernel_active_passive_vdo | none | field additions only | |

Task 2 (`1e837e6`): `reserved_values_cable` gains `Cable e-marker warning: reserved speed value 5, reserved current value 3` (yellow, all four views); `vpd_identity` gains `Cable e-marker warning: reserved speed value 7`. Nothing else changed.

## Task Commits

1. **Task 1: Revision-aware decoder, power rule, callers, golden diff** - `a3b6979` (fix)
2. **Task 2: decode-warning property, yellow rendering, Reserved kept out of speed comparisons** - `1e837e6` (fix)
3. **Task 3: README example, CHANGELOG Unreleased** - `1a42e59` (docs)

## Verification

- Task 1: `cargo test --lib pd::` 27 passed; `cargo test --lib cable::` 11 passed; `cargo test --test golden` 19 passed; `cargo test --test typec_pd_scenarios` 5 passed; `cargo test --doc` 12 passed.
- Task 2: `cargo test --lib summary::` 60 passed; `cargo test --bin usbeehive` 13 passed; golden 19 passed.
- Full suites (once): `cargo test` 327 passed, `cargo test --no-default-features` 193 passed, `cargo test --no-default-features --features dbus` 309 passed, 0 failed.
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`: clean.
- `git diff --quiet c565741 -- tests/dbus_interface.rs`: unchanged. `fixture_builder::write_typec_cable` signature unchanged.
- Acceptance greps: all pass (decoder signature, const, `cable_max_watts` only in `src/pd.rs`, no `max_watts, 250` anywhere, golden 240W/100W/60W, no reserved-bits line in `pd20_cable`, README has no 250, CHANGELOG has 240W and 0x00402FB2, version 0.12.1).

## Decisions awaiting the user

- **D-09: the 240 W / 100 W rule.** A 50 V cable is rated `min(50, 48) V x amps` (240 W at 5 A) only when the EPR-capable bit 17 is set; without it the SPR 20 V ceiling applies (100 W at 5 A). Upstream WhatCable shows 240 W regardless of the EPR bit. To change it, edit `cable_max_watts` and `MAX_PD_DELIVERY_VOLTS` in `src/pd.rs`, the only place the rule lives, then regenerate the `epr_charger_spr_cable` golden and update `pd::tests::cable_max_watts_rule`, `cable_50v_5a_without_epr_bit_marks_100w`, `cable::tests::cable_vdo_drives_active_flag`, `tests/typec_pd_scenarios.rs` and the README/CHANGELOG lines.
- Other inferred decisions in this plan (reversible): reserved current gives 0 W; `#[non_exhaustive]` on the decode types; PD 3.x passive bit 3 is `layout_contradiction`, not a trust flag.

## Deviations from Plan

### Notes

**1. [Plan acceptance] `reserved_cable_speed_never_limits_data` cannot fail on removing the filter alone**
- **Found during:** Task 2
- **Issue:** The plan says the test fails if the Reserved filter is removed. With `CableSpeed::Reserved` declared last (as the plan requires), the derived `Ord` makes `Reserved(n) < partner_speed` always false, so the property never fires with or without the filter. A mutation run (filter removed) confirmed the test still passes.
- **What was done:** Kept the filter as specified (defensive: it stops a reserved speed from being compared or named should the variant order ever change) and wrote the test over every `Reserved(0..=7)` against every UFP speed with a 480 Mbps negotiated link. The test pins the behavior; the `Reserved(0) > Usb4Gen4` order is pinned separately by `pd::tests::cable_speed_ord_follows_declaration_order`. Together, removing the filter *and* reordering the variant fails the test.
- **Files:** src/summary.rs. **Commit:** 1e837e6

**2. [Rule 1 - Bug] Stale run line in `examples/cable_info.rs`**
- The plan fixed the `cargo run -p usbeehive-core` line in `decode_cable_vdo.rs`; `cable_info.rs` had the same stale line and was fixed in the same commit (`a3b6979`).

Otherwise the plan ran as written.

## Issues Encountered

None. All commits are on `master` per the phase's `branching_strategy: none` (no worktree for this phase); the concurrent phase-2 agent's files were not touched.

## Next Phase Readiness

- 01-05 (FIX-05/07) can classify with `CableVdo.layout_contradiction`, `CableInfo.vdo_layout` and the kernel `type`, and replace the VPD-as-cable decode that `vpd_identity` still pins.
- Pending human UAT (not blocking): an EPR 240 W cable and a PD 2.0 cable on real hardware read 240W / 60W.

## Self-Check: PASSED
