---
phase: 01-golden-harness-and-decode-fixes
plan: 05
subsystem: pd-decoders
tags: [rust, usb-pd, id-header, cable-classification, vpd, golden-tests]
status: complete

requires:
  - "01-04 revision-aware Cable VDO decoder and CableVdo.layout_contradiction"
provides:
  - "pd::ProductType::Host / PowerBrick, dfp_from_bits per the kernel DFP table, USB4 Thunderbolt-class labels"
  - "Type-C subtitle falls back to the DFP type when the UFP type is undefined"
  - "TypeCIdentity.product_id = Product VDO bits 31:16"
  - "cable::CableClassification { Emarker, Kernel, LayoutContradiction }, CableInfo.classification, CableInfo.vpd"
  - "pd::VpdVdo + pd::decode_vpd_vdo"
  - "cable.vpd flag property (additive on Devices5)"
affects: [01-07, phase-2-wire-ledger, phase-5-trust-report, phase-9-release-notes]

actuals:
  tokens: 13610
  tasks: 3
  commits: 3
plan_head_before: e94eb987647a9d71f42a512907d33259768f2b15
plan_head_after: 7d4b03df1c0814c5fe1ee93f92438ed4b7cc9b32

tech-stack:
  added: []
  patterns:
    - "Gate VDO decoding on the ID Header's UFP product type: cable headers get the Cable VDO decoder, VPD headers the VPD decoder, everything else nothing"
    - "Record the source of a classification as a serde enum so the model golden shows it"

key-files:
  created:
    - .planning/phases/01-golden-harness-and-decode-fixes/deferred-items.md
  modified:
    - src/pd.rs
    - src/summary.rs
    - src/sysfs/typec.rs
    - src/typec.rs
    - src/cable.rs
    - src/output.rs
    - examples/decode_cable_vdo.rs
    - tests/typec_pd_scenarios.rs
    - tests/golden/ (14 scenarios touched across the three commits)
    - CHANGELOG.md

key-decisions:
  - "[inferred] Type-C subtitle falls back to the DFP product type when the UFP type is absent or undefined (charger reads 'Apple — Power Brick'); a defined UFP type still wins"
  - "[inferred] Bit-3 promotion to active applies only under the PD 3.x layout; PD 2.0 defines bit 3 as SOP'' controller present for passive cables too (Linux deviation from upstream WhatCable)"
  - "[inferred] No bcd_device field: bcdDevice stays readable as identity.vdos[2] & 0xFFFF"
  - "[inferred] A cable/VPD-less SOP' identity, a missing identity and a VPD all classify as Kernel; an ActiveCable or PassiveCable header classifies from the e-marker even without a 4th VDO"

patterns-established:
  - "CableInfo.classification is Some on every path; the reserved-bits trust flag is kept only when the resolved kind equals the header kind"

requirements-completed: [FIX-05, FIX-06, FIX-07]

coverage:
  - id: D1
    description: "DFP Host / Power Brick decode, subtitle fallback, USB4 class labels"
    requirement: FIX-05
    verification:
      - kind: unit
        ref: "pd::tests::id_header_dfp_field, label_helpers; summary::tests::power_brick_subtitle_falls_back_to_dfp_type, defined_ufp_type_wins_over_dfp_type"
        status: pass
      - kind: integration
        ref: "golden active_usb4_cable, dfp_host_partner, power_brick_partner"
        status: pass
  - id: D2
    description: "product_id from Product VDO bits 31:16"
    requirement: FIX-06
    verification:
      - kind: integration
        ref: "typec_pd_scenarios::typec_charging_with_pps_charger_and_5a_active_cable (PID 0x12A8, bcdDevice 0x0001); golden dfp_host_partner.model.json product_id 4776"
        status: pass
  - id: D3
    description: "Never-downgrade classification, cable-only Cable VDO decode, VPD decoder"
    requirement: FIX-07
    verification:
      - kind: unit
        ref: "cable::tests (7 new, one per behavior bullet); pd::tests::vpd_vdo_decodes_every_field, vpd_vdo_max_vbus_and_current_encodings; summary::tests::vpd_cable_pushes_vpd_flag_and_no_ratings; output flag test"
        status: pass
      - kind: integration
        ref: "golden kernel_active_passive_vdo, passive_vdo_bit3, vpd_identity, plus classification in every cable model.json"
        status: pass

duration: 5min
completed: 2026-12-07
---

# Phase 1 Plan 05: Identity facts and cable classification Summary

**DFP product types decode per the kernel table (2 Host, 3 Power Brick) and name chargers in the subtitle, the Type-C PID comes from Product VDO bits 31:16, and cable classification never downgrades a kernel-active cable, promotes PD 3.x passive bit-3 VDOs, decodes the Cable VDO only for cable headers and VPDs as VPDs.**

## Performance

- **Duration:** about 5 min (2026-12-07T20:30:42Z to 20:35Z)
- **Tasks:** 3/3
- **Files:** 39 changed across the three commits (10 source/doc files plus golden views)

## Accomplishments

- `src/pd.rs`: `ProductType::Host` / `PowerBrick` with labels `USB Host` / `Power Brick`; `dfp_from_bits` 1 Hub, 2 Host, 3 PowerBrick, else None; USB4 labels `USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)` / `USB4 Gen 4 (80 Gbps, Thunderbolt 5 class)`; `VpdVdo` + `decode_vpd_vdo` (WhatCable attribution, Table 6.45).
- `src/summary.rs`: subtitle uses the UFP type when defined, else the DFP type; `cable.vpd` flag.
- `src/sysfs/typec.rs`: `product_id = (v >> 16) as u16` with the kernel `PD_PRODUCT_PID` layout quoted.
- `src/cable.rs`: `CableClassification`; `from_typec_cable` matches on the header's UFP type (ActiveCable / PassiveCable / Vpd / anything else) per RESEARCH Pattern 3.
- `src/output.rs`: `cable.vpd` renders "VCONN-powered device on the cable path (not a cable)" in the normal style.
- `examples/decode_cable_vdo.rs`: Host / PowerBrick arms; a VPD header prints the VPD decode.
- CHANGELOG `[Unreleased]`: new `### Added`; `### Changed` and `### Fixed` entries for every value and API change. Version stays 0.12.1.

## Golden diff review (D-05)

Every changed line was checked against the plan's expectation list before regenerating; nothing outside the list changed.

| Commit | Scenario | Change | Why |
|---|---|---|---|
| 54c4d99 | active_usb4_cable | `Cable speed: USB4 Gen 3 (20/40 Gbps)` to `(40 Gbps, Thunderbolt 4 class)` in list, tree, CLI JSON (both the cable object and the property) and model | FIX-05 label |
| 54c4d99 | dfp_host_partner | subtitle `Apple — Unknown` to `Apple — USB Host` (all four views) | FIX-05 DFP 2 = Host + subtitle fallback |
| 54c4d99 | power_brick_partner | subtitle `Apple — Unknown` to `Apple — Power Brick` (all four views) | FIX-05 DFP 3 = Power Brick + subtitle fallback |
| 7d22a50 | dfp_host_partner | model partner identity `product_id` 1 to 4776 (0x12A8); nothing else | FIX-06 |
| 7d4b03d | kernel_active_passive_vdo | `Cable type: passive` to `active`; model `is_active` true, `classification` `Kernel` | FIX-07 never downgrade |
| 7d4b03d | passive_vdo_bit3 | `Cable type: passive` to `active`; model `classification` `LayoutContradiction` | FIX-07 PD 3.x bit 3 |
| 7d4b03d | vpd_identity | loses `Cable speed: Reserved`, `Cable max current: USB Default`, `Cable max power: 18W`, the yellow reserved-bits and decode-warning lines; gains `VCONN-powered device on the cable path (not a cable)`; cable type stays passive (kernel); CLI JSON cable object loses speed/current, `maxWatts` 18 to 0; model gains the `vpd` object (hw 1, fw 2, 20 V, FiveAmp, 20/15 mΩ, charge-through), `classification` `Kernel`, `reserved_bits_set` false | FIX-07 VPD decode |
| 7d4b03d | active_usb4_cable, epr_charger_epr_cable, epr_charger_spr_cable, pd20_cable, pd20_cable_unknown_rev, reserved_values_cable, zero_vid_cable | model only: `classification: "Emarker"`, `vpd: null` | new serialized fields |

## Task Commits

1. **Task 1: FIX-05 DFP Host / Power Brick, subtitle fallback, USB4 labels** - `54c4d99` (fix)
2. **Task 2: FIX-06 product_id from Product VDO bits 31:16** - `7d22a50` (fix)
3. **Task 3: FIX-07 classification, cable-only decode, VPD decoder** - `7d4b03d` (fix)

## Verification

- Task 1: `cargo test --lib pd::` 27 passed; `cargo test --lib summary::` 62 passed; golden 19 passed.
- Task 2: `cargo test --test typec_pd_scenarios` 5 passed; golden 19 passed.
- Task 3: `cargo test --lib cable::` 18 passed; `cargo test --lib pd::` 29 passed; golden 19 passed.
- Full suites (once): `cargo test` 339 passed, `cargo test --no-default-features` 205 passed, `cargo test --no-default-features --features dbus` 321 passed, 0 failed.
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`: clean.
- `git diff --quiet c565741 -- tests/dbus_interface.rs`: unchanged. All acceptance greps pass.

## Inferred decisions (for the Phase 2 ledger)

- **Subtitle fallback:** UFP product type when defined, else DFP type, else Unknown. Changes Devices5 `subtitle` values for chargers and hosts.
- **Bit-3 promotion only under PD 3.x:** PD 2.0 defines bit 3 as SOP'' present for passive cables; upstream WhatCable has no revision input. An unknown-revision passive cable with bits 8..7 set reads as PD 2.0 and is not promoted (kernel `type` still wins).
- **No `bcd_device` field:** bcdDevice stays readable as `identity.vdos[2] & 0xFFFF`.
- **Classification on header-only identities:** an ActiveCable / PassiveCable header classifies from the e-marker even with no 4th VDO; a VPD, any non-cable header and a missing identity classify as `Kernel`.

## Deviations from Plan

### Notes

**1. [Out of scope, deferred] Type-C summary `product_id` is still 0**
- **Found during:** Task 2
- `DeviceSummary::from_typec_port` hard-codes `product_id: 0`, so `dfp_host_partner` still shows `VID:PID 05ac:0000` though its identity now carries PID 0x12A8. Filling it would change Devices5 `product_id` and the `VID:PID` line outside this plan's golden list. Logged in `deferred-items.md`.

**2. [Note] The no-e-marker 3 A hint can now fire behind a VPD**
- A VPD's `current_rating` is None, so in a charging scenario with a >3 A PDO and a request pinned at 3 A, `cable.no_emarker` / `CableNoEMarker` fire. The wording ("no cable e-marker is visible") is accurate for a VPD, so it was left as is; no golden covers it.

**3. [Additive] Small tests beyond the plan's list:** `summary::tests::vpd_cable_pushes_vpd_flag_and_no_ratings` and a `cable.vpd` case in the output flag test, pinning steps 3 and 4 of Task 3.

Otherwise the plan ran as written. All commits are on `master` per the phase's `branching_strategy: none`; phase-2 files were not touched.

## Issues Encountered

None.

## Next Phase Readiness

- 01-06 (transport `*_advertised` keys, `term` escaper) and 01-07 (docs) can proceed; README does not list `cable.vpd` yet (01-07 consolidates docs).
- Pending human UAT (not blocking): a real power brick and a real active cable on the user's laptop show "Power Brick" and "active" (UCSI may expose no identity; record what it shows).

## Self-Check: PASSED
