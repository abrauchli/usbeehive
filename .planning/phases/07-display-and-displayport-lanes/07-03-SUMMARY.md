---
phase: 07-display-and-displayport-lanes
plan: 03
subsystem: edid
tags: [edid, display, parser, port, whatcable, edid-decode, cta-861, displayid, top-mode, no-panic]

requires:
  - phase: 07-display-and-displayport-lanes
    provides: "07-02 base-block parser, walker, tables, formulas, testutil"
provides:
  - "EdidInfo::top_mode() -> Option<&EdidMode> (D-05a): non-4:2:0-only modes with picture and totals, restricted to the preferred mode's width x height when any match, ranked by upstream isHigherPriority"
  - "edid::is_higher_priority (pub(crate)): upstream's pixel-rate / area / rounded refresh / clock / exact refresh chain"
  - "cta.rs: CTA-861 walk (rev >= 3 data blocks, SVD native flag, Y420VDB 4:2:0-only, CTA DTDs as ModeSource::CtaDetailedTiming, embedded Type VII/VIII/X VTDBs); data_blocks shared with DisplayID 0x81"
  - "displayid.rs + displayid_timing.rs: DisplayID 1.x/2.0 section walk, Types I-X, DMT/VIC bitmaps, tiled topology, preferred flag"
  - "walker: CTA and DisplayID arms, tiled composite (ModeSource::TiledComposite), preferred falls back to the first flagged DisplayID Type I/VII record"
  - "test_vectors.rs (cfg(test)): Samsung fixture + 17 upstream hex vectors, hex(), all()"
  - "no_panic.rs (cfg(test)): D-04 robustness suite"
  - "THIRD_PARTY_NOTICES.md: CTA and DisplayID lineage, test-vector origin"
affects: [07-04 display entries (display.top_mode), 07-05 display verdict]

tech-stack:
  added: []
  patterns:
    - "Records via chunks_exact / get(..n) only; slice patterns (`let Some(&[a, b, c]) = bytes.get(..)`) for fixed headers"
    - "Formula-based DisplayID timings convert through base_block::mode_from_timing (now pub(crate))"
    - "Robustness by seeded in-test xorshift64, no dependency"

key-files:
  created:
    - src/edid/cta.rs
    - src/edid/displayid.rs
    - src/edid/displayid_timing.rs
    - src/edid/test_vectors.rs
    - src/edid/no_panic.rs
  modified:
    - src/edid/mod.rs
    - src/edid/walker.rs
    - src/edid/base_block.rs
    - src/edid/tables.rs
    - src/edid/formulas.rs
    - THIRD_PARTY_NOTICES.md
    - .planning/REQUIREMENTS.md

key-decisions:
  - "CTA DTDs carry ModeSource::CtaDetailedTiming {block, index} (07-02's variant), not upstream's detailedTiming(block: n)"
  - "D-05a fallback also applies when the preferred picture has no candidate (e.g. a 4:2:0-only preferred): rank all candidates"
  - "Not ported (M-0007, nothing consumes them): CTA VFPDB preference lists, DisplayID range / dynamic range limits, DisplayID section checksum (BlockFact.checksum_ok stays the 128-byte block checksum), tile location"
  - "Upstream vectors whose base block carried an ID serial or 0xFF serial descriptor are zeroed with the base checksum fixed (D-06, as 07-02 did for G34w)"

requirements-completed: [DISP-01]

coverage:
  - id: D1
    description: "Samsung CTA block: VICs 16 (native), 31, 4, 19, 3, 18, 93, 96, 97, no 4:2:0-only; four CTA DTDs, first 3440x1440 543.5 MHz 3600x1510"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/mod.rs#samsung_modes_include_the_cta_vics_and_dtds; src/edid/cta.rs#samsung_cta_block"
        status: pass
    human_judgment: false
  - id: D2
    description: "Samsung top_mode() is 3440x1440 @ 99.98 Hz (CTA DTD 0), while upstream's whole-list chain picks VIC 97"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/mod.rs#samsung_top_mode_is_the_native_100_hz_picture"
        status: pass
    human_judgment: true
  - id: D3
    description: "4:2:0-only VICs never top; no-preferred fallback; 128x0 DTD never top; upstream #677 ranking cases"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/mod.rs#a_ycbcr420_only_vic_is_never_the_top, without_a_preferred_mode_all_whole_modes_rank, a_preferred_picture_no_candidate_has_falls_back_to_all, ranking_*"
        status: pass
    human_judgment: false
  - id: D4
    description: "Every upstream EDIDDisplayIDTimingDecoderTests case; MAG274Q, HG573T42, S2725QC, tiled panels, Planar DMT bitmap, malformed sections, DisplayID preferred fallback; CTA embedded VTDBs"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/displayid_timing.rs#tests, src/edid/displayid.rs#tests, src/edid/cta.rs#cta_timings_embedded_vtdbs, src/edid/mod.rs#mag274q_*, hg573t42_*, s2725qc_*, malformed_displayid_sections, preferred_falls_back_*, *_composite*"
        status: pass
    human_judgment: false
  - id: D5
    description: "No panic in debug: every prefix of 18 vectors, 4096 seeded random buffers, seeded mutations, 0xFF fills, ext count 255, DisplayID length 250, CTA d 0/3/128/255; refreshes finite"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/no_panic.rs (7 tests)"
        status: pass
    human_judgment: false
  - id: D6
    description: "Every src/edid file except no_panic.rs names WhatCable in its first 15 lines; notices name parse-cta-block.cpp and parse-displayid-block.cpp"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/mod.rs#every_edid_file_has_an_attribution_header"
        status: pass
    human_judgment: false

actuals:
  tokens: 32025
  tasks: 3
  commits: 3
plan_head_before: 210e7e2e62cef24d3e685f6b290f3398c1b4952a
plan_head_after: cf436eee403830a2b9fc0d7a5603a2088da439a5

duration: 25min
completed: 2026-12-08
status: complete
---

# Phase 7 Plan 03: CTA-861, DisplayID and the native-picture top mode Summary

**The EDID port is complete: CTA-861 and DisplayID 1.x/2.0 decode every mode-naming block (Types I to X, VTDBs, bitmaps, tiled composite), `EdidInfo::top_mode()` ranks only the monitor's native picture (Samsung: 3440x1440 @ 99.98 Hz, not VIC 97), and a seeded no-panic suite finds no panic in an overflow-checked build.**

## Performance

- **Duration:** about 25 min
- **Completed:** 2026-12-08T01:40:46Z
- **Tasks:** 3 (1 tracer)
- **Files:** 5 created, 7 modified (2,974 insertions incl. tests and vectors)

## Accomplishments
- `cta.rs` ports `EDIDCTAParser`: revision >= 3 data-block walk, SVDs (native flag, whole-byte VICs, filler skip), Y420VDB 4:2:0-only VICs, embedded DisplayID Type VII/VIII/X VTDBs, DTDs walked past display descriptors.
- `displayid_timing.rs` / `displayid.rs` port the ten timing decoders and the section walk (length capped at 121, overrunning payload rejects the section, tags decode by their own layout whatever the section version).
- Walker: CTA and DisplayID arms, the tiled composite from the fastest tile-sized declared mode, and the DisplayID preferred fallback.
- `top_mode()` (D-05a) plus `is_higher_priority` (upstream chain); upstream's `topMode` cases pass against a whole-list test helper.
- Tracer gate: Samsung fixture -> walker -> CTA -> `top_mode()` = 3440x1440 @ 99.98 Hz, 543.5 MHz, verified before expanding.

## Task Commits

1. **Task 1: CTA-861 parser port and native-picture top mode (tracer)** - `d2ef927` (feat)
2. **Task 2: DisplayID parser and timing decoder port** - `14a26cd` (feat)
3. **Task 3: EDID no-panic suite and attribution check** - `cf436ee` (test)

## Files Created/Modified
- `src/edid/cta.rs` - CTA block + shared data-block walk, VTDBs
- `src/edid/displayid.rs` - DisplayID section walk, tiled topology, preferred flag
- `src/edid/displayid_timing.rs` - Types I to X decoders
- `src/edid/walker.rs` - CTA/DisplayID arms, tiled composite, preferred fallback
- `src/edid/mod.rs` - `top_mode`, `rank`, `is_higher_priority`, `testutil::displayid_block`, module wiring, end-to-end and attribution tests; `preferred` doc names the DisplayID fallback
- `src/edid/test_vectors.rs` - Samsung + 17 upstream vectors, `hex`, `all`
- `src/edid/no_panic.rs` - robustness suite
- `src/edid/base_block.rs` - `mode_from_timing` pub(crate); Samsung test moved onto `test_vectors::SAMSUNG` and no longer asserts "no CTA modes"
- `src/edid/tables.rs`, `src/edid/formulas.rs` - dead-code allowances removed (now used)
- `THIRD_PARTY_NOTICES.md` - CTA/DisplayID lines, test-vector origin
- `.planning/REQUIREMENTS.md` - DISP-01 checked

## Decisions Made
See `key-decisions` in the frontmatter. All inferred within the plan's discretion; reversible.

## Deviations from Plan

### Adjusted
**1. `testutil::G34W_BASE` / `testutil::hex` moved into `test_vectors`**, re-exported from `testutil` so 07-02's callers keep working (plan step 4 asked for the vectors in `test_vectors.rs`).

**2. 07-02 test `samsung_standard_timings_and_no_cta_modes` renamed `samsung_standard_timings_in_dmt`**: its "no CTA mode" clause was the 07-02 stub this plan removes.

**3. Additive tests beyond the behavior list**: `testutil::displayid_block` (port of `EDIDTestBuilder.displayIDBlock`) with byte-identity checks against upstream's v1/v2 oracle blocks; seeded mutations of every vector in `no_panic.rs`; Planar, Studio Display, LG UltraFine 5K and Dell tiled vectors.

**4. Upstream vectors with serials zeroed** (D-06): Elo 4600L, MAG274Q, Dell UP2715K, Planar IX2790, LG UltraFine 5K tile 1 had a non-zero ID serial or 0xFF descriptor; zeroed and base checksum fixed by the generation script. No assertion depends on those checksums.

No auto-fixes were needed: the no-panic suite found no panic.

## Finding for UAT (D-05a, awaiting the user's review)
- **Apple Studio Display**: its base DTD 0 (the preferred mode) is 3840x2160, while its native 5120x2880 lives in a DisplayID Type I record. D-05a therefore reports a 3840x2160 top mode (upstream's whole-list chain gives 5120x2880). This is the under-report 07-RESEARCH A4 calls the safe direction (never a false "below maximum"), pinned by `studio_display_top_under_upstream_and_d05a` so a rule change is a visible decision. Worth weighing together with the Samsung case when D-05a is reviewed.

## Verification
- `cargo test`: 579 passed, 0 failed (lib 480)
- `cargo test --no-default-features`: 391 passed, 0 failed (lib 383)
- `cargo test --no-default-features --features dbus`: 640 passed, 0 failed (lib 554)
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, both `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`: clean
- `cargo +1.85 test --locked --no-default-features --lib edid::`: 124 passed
- No commit touches `Cargo.toml`, `Cargo.lock`, `tests/golden` or `tests/dbus_interface.rs`

## Pending
- D-05a (supersedes D-05) is an inferred rule awaiting the user's review at UAT; see the Studio Display finding above.
- CHANGELOG note for the `edid` module lands with 07-05 per the phase plan.
- STATE.md / ROADMAP progress row left to the orchestrator (sibling phases edit adjacent rows).

## Next Phase Readiness
- 07-04 reads `EdidInfo::top_mode()` for `display.top_mode` and the `max_*` keys; `monitor_name`, `pnp_id`, `edid_version` unchanged from 07-02.

## Self-Check: PASSED
- All created files exist; commits d2ef927, 14a26cd, cf436ee are ancestors of HEAD; acceptance greps for all three tasks return >= 1.
