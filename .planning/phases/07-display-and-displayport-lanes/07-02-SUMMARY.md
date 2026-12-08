---
phase: 07-display-and-displayport-lanes
plan: 02
subsystem: edid
tags: [edid, display, parser, port, whatcable, edid-decode, gtf, cvt, dmt, no-panic]

requires:
  - phase: 07-display-and-displayport-lanes
    provides: "07-01 (independent; wave 1 sibling)"
provides:
  - "usbeehive::edid::parse(&[u8]) -> Result<EdidInfo, EdidError> (TooShort, BadHeader); pure, always compiled"
  - "EdidInfo { pnp_id, edid_version, monitor_name, modes, preferred, base_checksum_ok, blocks, declared_extension_count, range_limits, undecoded_standard_timings }; no serial field"
  - "EdidMode { width, height, h_total, v_total, pixel_clock_hz, interlaced, ycbcr420_only, source } + refresh_hz(); ModeSource with CTA/DisplayID/tiled variants ready for 07-03"
  - "walker: complete-block walk (saturating_sub), per-block checksum flag, BlockKind Cta / DisplayId{version} / BlockMap / Padding / Unknown{tag}"
  - "base block: DTDs, 0xFC name, 0xFD range limits (full TimingSupport), established I/II/III, standard timings (+0xFA) via DMT/GTF/CVT, 0xF8 CVT codes"
  - "tables.rs: DMT (88) and VIC (154) const slices; dmt_by_id, dmt_by_std_code, vic"
  - "formulas.rs: gtf / cvt (standard, RBv1, RBv2, RBv3) + exact_int"
  - "edid::testutil (cfg(test)): hex, base_block, descriptor, with_checksum, G34W_BASE"
  - "THIRD_PARTY_NOTICES.md (edid-decode MIT, VESA/CTA tables, WhatCable)"
affects: [07-03 CTA/DisplayID/top mode/no-panic suite, 07-04 display entries, 07-05 verdict]

tech-stack:
  added: []
  patterns:
    - "Fixed-size array views (<&[u8; 128]>::try_from, <&[u8; 18]>::try_from) so constant indexing cannot panic; slices only through get()"
    - "Formula results convert to EdidMode through u32/u64 try_from; failure = no mode / undecoded"

key-files:
  created:
    - src/edid/mod.rs
    - src/edid/mode.rs
    - src/edid/walker.rs
    - src/edid/base_block.rs
    - src/edid/tables.rs
    - src/edid/established.rs
    - src/edid/formulas.rs
    - tests/fixtures/edid/samsung-ls34a650u.bin
    - THIRD_PARTY_NOTICES.md
  modified:
    - src/lib.rs

key-decisions:
  - "EdidInfo.blocks lists extension blocks only (index from 1); the base block's checksum is base_checksum_ok"
  - "EdidInfo also carries undecoded_standard_timings (upstream field), so 07-03 needs no type change for it"
  - "Walker keeps upstream's BlockMap (0xF0) and Padding (all-zero) kinds; VTB 0x10 is Unknown{tag}"
  - "DmtTiming drops the CSVs' reduced_blanking and cvt_code columns (no decoder reads them; upstream uses them only in a test-only lookup)"
  - "gtf/cvt refuse a non-finite or non-positive refresh up front (an infinite rate otherwise yields a negative clock)"
  - "G34w test base block reused from upstream with its 0xFF serial descriptor zeroed and checksum fixed (D-06 spirit)"

requirements-completed: []

coverage:
  - id: D1
    description: "Samsung LS34A650U fixture parses to LS34A650U / SAM / 1.3, both checksums OK, one CTA block, preferred 3440x1440 319.75 MHz ~59.97 Hz"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/mod.rs#samsung_parses_to_name_pnp_id_version_and_checksums, samsung_preferred_is_the_first_detailed_timing, samsung_range_limits"
        status: pass
    human_judgment: false
  - id: D2
    description: "No prefix 0..=256 panics; <128 TooShort; bad header BadHeader; trailing partial block ignored"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/mod.rs#every_prefix_returns_without_panic, bad_header_is_an_error, a_trailing_partial_block_is_ignored"
        status: pass
    human_judgment: false
  - id: D3
    description: "Injected ID serial and 0xFF serial string never appear in EdidInfo Debug; checksum becomes a false flag"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/mod.rs#serial_bytes_never_reach_the_model"
        status: pass
    human_judgment: false
  - id: D4
    description: "DMT 88 / VIC 154 rows with upstream spot values; every established DMT id resolves; G34w established and standard timings match edid-decode"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/tables.rs#tests, src/edid/established.rs#tests, src/edid/base_block.rs#g34w_established_timings, g34w_standard_timings_in_dmt, established_iii_and_fa_standard_timings"
        status: pass
    human_judgment: false
  - id: D5
    description: "All 18 upstream GTF/CVT vectors; exact_int and degenerate inputs give None; non-DMT standard timings via GTF/CVT/secondary GTF; 0xF8 CVT codes"
    requirement: DISP-01
    verification:
      - kind: unit
        ref: "src/edid/formulas.rs#tests, src/edid/base_block.rs#g34w_non_dmt_standard_timing_uses_gtf, cvt_range_limits_drive_a_non_dmt_standard_timing, secondary_gtf_applies_above_its_start_frequency, degenerate_secondary_curve_leaves_the_timing_undecoded, cvt_3_byte_codes_decode_to_cvt_modes"
        status: pass
    human_judgment: false

actuals:
  tokens: 35640
  tasks: 3
  commits: 3
plan_head_before: 5c436b3bf95a09b56bb955107f6d1fed49420ab6
plan_head_after: 67568f7c606f026c324359e007f6095ddc3260f2

duration: 12min
completed: 2026-12-08
status: complete
---

# Phase 7 Plan 02: EDID base-block parser port Summary

**Pure `usbeehive::edid::parse` ports WhatCable's base-block path (walker, DTDs, 0xFC name, 0xFD limits, established/standard timings, CVT codes, DMT/VIC tables, GTF/CVT formulas) into panic-free Rust that never decodes the serial, pinned by the zeroed Samsung LS34A650U fixture and every upstream test vector.**

## Performance

- **Duration:** about 12 min (plan ledger)
- **Started:** 2026-12-08T01:15:13Z
- **Completed:** 2026-12-08T01:27:01Z
- **Tasks:** 3
- **Files:** 10 created/modified (3,335 lines incl. tests and the 242 generated table rows)

## Accomplishments
- `src/edid/` compiled in every feature set (`pub mod edid;` without cfg); tests pass under `--no-default-features`.
- Samsung fixture (sha256 `0ee70962...`) parses to `LS34A650U`, `SAM`, `1.3`, preferred 3440x1440 @ 59.97 Hz, 319.75 MHz, one CTA block with a valid checksum.
- Base block decodes established I/II (17 bits) and III (44 ids), standard timings (base 8 + 0xFA 6) through DMT then GTF/CVT/secondary GTF per upstream's EDID-revision rule, 0xF8 CVT codes, and the full 0xFD `TimingSupport`.
- `formulas.rs` reproduces all 18 edid-decode vectors from upstream `EDIDTimingFormulasTests.swift` on first run.
- `THIRD_PARTY_NOTICES.md` carries the edid-decode MIT text, the VESA/CTA tables paragraph and the WhatCable lineage.

## Task Commits

1. **Task 1: base-block parser port (tracer)** - `2c3875f` (feat)
2. **Task 2: DMT/VIC tables, established and standard timings** - `56d859a` (feat)
3. **Task 3: GTF/CVT formulas and THIRD_PARTY_NOTICES** - `67568f7` (feat)

## Files Created/Modified
- `src/edid/mod.rs` - `EdidInfo`, `EdidError`, `BlockFact`/`BlockKind`, `RangeLimits`/`TimingSupport`, `StandardTimingId`, `parse()`, PnP id, `testutil`, fixture tests
- `src/edid/mode.rs` - `EdidMode`, `ModeSource`, `Derivation`, `DisplayIdTimingType`, `refresh_hz()`
- `src/edid/walker.rs` - complete-block walk, checksums, block kinds (CTA/DisplayID arms decode no modes yet)
- `src/edid/base_block.rs` - base-block decode, standard-timing rule, CVT codes
- `src/edid/tables.rs` - generated DMT/VIC rows + lookups
- `src/edid/established.rs` - Established Timings I/II/III
- `src/edid/formulas.rs` - GTF/CVT + `exact_int`
- `tests/fixtures/edid/samsung-ls34a650u.bin` - zeroed-serial host EDID
- `THIRD_PARTY_NOTICES.md` - new
- `src/lib.rs` - `pub mod edid;` (one line)

## Decisions Made
See `key-decisions` in the frontmatter. All inferred within the plan's discretion (struct shape, error type); reversible.

## Deviations from Plan

### Auto-fixed / adjusted

**1. [Rule 1 - Bug in upstream doc] Five legacy established rows, not four**
- **Found during:** Task 2 (`every_established_dmt_id_resolves`)
- **Issue:** upstream's comments say "four" non-DMT rows; its table has five (IBM x2, Apple 640x480, 832x624, 1152x870). Our doc comments and test now say five.
- **Commit:** `56d859a`

**2. [Rule 2 - Robustness] Refresh guard in `gtf`/`cvt`**
- **Found during:** Task 3
- **Issue:** an infinite or non-positive refresh made CVT return a finite timing with a negative clock (no panic, but garbage). Not reachable from EDID bytes today (rates are byte + offset), but DisplayID in 07-03 feeds these entry points.
- **Fix:** `valid_refresh` returns `None` for non-finite or non-positive input; formula results also convert to `EdidMode` through `try_from`, so a negative total can never become a mode.
- **Commit:** `67568f7`

**3. Additive scope**
- `EdidInfo.undecoded_standard_timings` and `ModeSource::CtaDetailedTiming` beyond the plan's field list (upstream fields; avoid a 07-03 type change).
- Walker records upstream's `BlockMap` / `Padding` kinds instead of folding them into `Unknown`.
- Not ported: upstream's VTB-only `gtfOnly` flag and the test-only `dmt(width:height:refreshHz:)` lookup; tiled composite (needs DisplayID's topology) is left to 07-03.

**Musk omission (as planned):** no CSVs or generator committed; `tables.rs` names the upstream CSVs and commit in its header. The one-off generator cross-checked every row against upstream's `EDIDTimingTables.generated.swift`.

## Known Stubs (intentional, resolved by 07-03)
- `src/edid/walker.rs`: CTA (0x02) and DisplayID (0x70) blocks are classified and checksummed but decode no modes.
- `src/edid/tables.rs` `VIC`/`vic()` and `formulas::CvtBlanking::ReducedV2/V3` carry `cfg_attr(not(test), allow(dead_code))` until the CTA/DisplayID parsers use them.

## Verification
- `cargo test`: 516 passed, 0 failed (lib 417)
- `cargo test --no-default-features`: 328 passed, 0 failed (lib 320)
- `cargo test --no-default-features --features dbus`: 577 passed, 0 failed (lib 491)
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features | --no-default-features] -- -D warnings`, both `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`: clean
- `cargo +1.85 build --locked --no-default-features`: ok
- No commit touches `tests/golden`, `tests/dbus_interface.rs`, `Cargo.toml` or `Cargo.lock`

## Pending
- DISP-01 stays open until 07-03 (CTA, DisplayID, top mode, random/oversized no-panic suite) completes it; not marked complete here.
- CHANGELOG note for the new `edid` module lands with 07-05 per the phase plan.

## Next Phase Readiness
- 07-03 adds `cta.rs` / `displayid*.rs` arms in `walker.rs`, uses `base_block::detailed_timing`, `tables::vic`, `formulas::cvt` (RBv2/v3) and `testutil`, and extends THIRD_PARTY_NOTICES with the CTA/DisplayID lines.

## Self-Check: PASSED
- All listed files exist; commits 2c3875f, 56d859a, 67568f7 are ancestors of HEAD; every src/edid file carries the WhatCable header, base_block.rs and formulas.rs cite their edid-decode sources.
