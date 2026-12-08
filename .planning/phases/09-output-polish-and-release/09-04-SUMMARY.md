---
phase: 09-output-polish-and-release
plan: 04
subsystem: edid, display, verdict, cli-json
tags: [rust, edid, displayid, display-verdict, golden-tests, changelog]
status: complete

requires:
  - phase: 09-03
    provides: sequential golden baseline (F6, F7, F1, F2 diffs landed)
provides:
  - EdidInfo.displayid_preferred (every DisplayID Type I/VII record flagged preferred) and EdidInfo.tile_size
  - top_mode native set = base preferred size plus every DisplayID-preferred size (D-26)
  - DisplayInfo.tile_size_px and the tile guard in the display verdict
  - CLI JSON display.tileSize on tiled monitors
  - Golden scenario display_studio_display_5k
affects: [09-05, 09-07]

actuals:
  tokens: 7900
  tasks: 3
  commits: 3
plan_head_before: 803dce4e27e3054b7233ec1d6afd69b8cf2f2180
plan_head_after: fb95bedaea1f35d72777a52b6107b5192237f2c1

tech-stack:
  added: []
  patterns:
    - "Ranking rule change, parser unchanged: the walker exposes what DisplayID already decoded (every flagged record, the tile size) and top_mode widens its native filter"
    - "A new CLI JSON display key appears only when the fact is known, so existing goldens stay byte-identical"

key-files:
  created:
    - tests/golden/display_studio_display_5k.tree.txt
    - tests/golden/display_studio_display_5k.list.txt
    - tests/golden/display_studio_display_5k.json
    - tests/golden/display_studio_display_5k.model.json
  modified:
    - src/edid/displayid.rs
    - src/edid/walker.rs
    - src/edid/mod.rs
    - src/display.rs
    - src/verdict.rs
    - src/output.rs
    - tests/fixture_builder.rs
    - tests/golden.rs
    - CHANGELOG.md
    - THIRD_PARTY_NOTICES.md

key-decisions:
  - "F5: the Studio Display top 5120x2880 at 60 Hz comes from the tiled composite (964.8 MHz, two 2560x2880 CTA DTD tiles), which beats the 936 MHz DisplayID Type I record on the chain's pixel-clock step; both tie on picture rate, area and rounded refresh"
  - "F5 tile guard (inferred): a live mode equal to the declared tile at the top refresh (within 1 Hz) reads fine with summary 'Running one tile of the monitor's tiled picture, {live}' and only the live_* facts; no declared tile, no guard"
  - "F5 (inferred): the CLI JSON display object gains tileSize {widthPx, heightPx} only on a tiled monitor; Devices6 publishes no new key"

requirements-completed: []  # OUT-03 is marked by the orchestrator

duration: 7min
completed: 2026-12-07
---

# Phase 9 Plan 04: F5 Apple Studio Display 5K top mode Summary

**DisplayID records flagged preferred now count as the monitor's native picture, so the Apple Studio Display tops out at 5120x2880 at 60 Hz instead of 3840x2160. A tiled monitor driven one tile per connector reads `fine` (tile guard). A new golden, `display_studio_display_5k`, pins the result.**

## Performance

- **Duration:** about 7 min
- **Completed:** 2026-12-07
- **Tasks:** 3
- **Files modified:** 14 (4 new golden files)

## Accomplishments

- `displayid::parse` collects every Type I/VII record whose preferred flag is set (`preferred_all`, record order; the first one is still `preferred`). The walker gathers these across all DisplayID blocks into `EdidInfo.displayid_preferred`. It also sets `EdidInfo.tile_size` from the first tiled topology when that topology has more than one tile.
- `EdidInfo::top_mode`: a candidate is native when its width and height match the preferred mode or any DisplayID-preferred record. If no candidate is native, every candidate counts, as before. The doc explains D-26, why CTA VICs still never widen the set (the G34w VIC 97 example), and points to the tile guard.
- `DisplayInfo.tile_size_px` (skipped when `None`) is filled from the EDID. `verdict::display` treats a live mode equal to the tile, at the top refresh within 1 Hz, as `fine`/`info`/culprit `none`.
- CLI JSON `display.tileSize`, the fixture `studio_display_edid()`, the golden scenario, a CHANGELOG entry next to D-05a (plus the wire-section mention of `tileSize`), and a THIRD_PARTY_NOTICES line for the copied vector.

## Tiebreak result (recorded per the plan's output spec)

The Studio Display EDID has two 5120x2880 at 60 Hz candidates in the native set:
- the DisplayID Type I record: 936.0 MHz, flagged preferred;
- the tiled composite: 2 x 482.4 MHz = 964.8 MHz, `TiledComposite { tiles: 2, from: None }`, built from the CTA DTD tile.

They tie on picture rate, area and rounded refresh. The pixel-clock step picks the **tiled composite**. `studio_display_top_is_the_5k_picture` pins this.

## Task Commits

1. **Task 1: DisplayID-preferred sizes join the native set** - `94f6f4b` (fix)
2. **Task 2: tile guard in the display verdict** - `e8374d1` (feat)
3. **Task 3: golden display_studio_display_5k, CLI JSON tileSize, CHANGELOG** - `fb95bed` (test)

## Tests

- Replaced: `studio_display_top_under_upstream_and_d05a` became `studio_display_top_is_the_5k_picture`. The upstream ranking assertion stayed; the top is now 5120x2880, rounds to 60 Hz, runs at 964.8 MHz and comes from the composite.
- New in `src/edid/mod.rs`:
  - `displayid_preferred_lists_every_flagged_record`: Studio vector, plus a synthetic block of flagged, unflagged and flagged records.
  - `studio_display_tile_size_is_2560x2880`
  - `no_displayid_block_leaves_the_new_fields_empty`: G34w with its CTA block; the top stays 3440x1440.
  - `a_single_tile_topology_has_no_tile_size`
- New in `src/verdict.rs`:
  - `display_fine_when_the_live_mode_is_one_declared_tile`
  - `display_tiled_monitor_below_and_at_the_whole_picture`
  - `display_tile_guard_needs_a_declared_tile`
- New in `src/display.rs`: `studio_display_carries_its_5k_top_and_tile_size`, which also checks that an untiled monitor never serializes `tile_size_px`.
- Unchanged and passing: `a_base_dtd_beats_a_flagged_displayid_record` and the G34w tests.

## Golden review

The only change is the four new `display_studio_display_5k.*` files. `git diff --name-only -- tests/golden` was empty before the commit.
- `tree.txt` / `list.txt`: "Top mode: 5120×2880 at 60.00 Hz". The verdict reads "The monitor reports up to 5120×2880 at 60 Hz; the live mode is unknown" (`unknown_mode`; fixtures never read the live mode).
- `json`: `topMode` 5120x2880 at 60.0, `tileSize` `{heightPx: 2880, widthPx: 2560}`, `display.top_mode` `5120x2880@60.00`, `liveModeStatus` `not_live`.
- `model.json`: `[]`, because Devices5 never lists `drm:` entries.

## Verification

- Task 1: `cargo test --lib edid::` and `cargo test --test golden` exit 0; the golden tree is clean.
- Task 2: `--lib verdict::`, `--lib display`, `--features drm --lib` and `--test golden` exit 0; the golden tree is clean.
- Plan suites, all exit 0:
  - `cargo test`
  - `cargo test --no-default-features`
  - `cargo test --no-default-features --features dbus`
  - `cargo test --features drm`
  - `cargo fmt --all --check`
  - the three clippy lines
  - both `RUSTDOCFLAGS="-D warnings" cargo doc` lines
- `tests/dbus_interface.rs` is unchanged against `bcdce2b`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] CLI JSON carries the tile through `src/output.rs`, not serde**
- **Found during:** Task 3
- **Issue:** the plan expected `DisplayInfo`'s serde derive to put `tile_size_px` into CLI JSON. The CLI's `display` object is actually built by hand in `output::display_json`, so the first regeneration had no tile field, which the plan's review step expects.
- **Fix:** `display_json` inserts `tileSize {widthPx, heightPx}` (camelCase, like `topMode`), only when the tile is known. The `#[serde(skip_serializing_if)]` on `DisplayInfo` stays for library consumers. CHANGELOG's wire section names `tileSize`.
- **Files modified:** src/output.rs, CHANGELOG.md
- **Commit:** fb95bed

**2. [Rule 1 - Test expectation] Synthetic G34w + flagged 2560x2880 top**
- **Found during:** Task 1
- **Issue:** I first asserted that 3440x1440 stays the top when a flagged 2560x2880 record sits on the bare G34w base block. That block names only 3440x1440 at 60 Hz (the 100 Hz mode is in its CTA block), so under the new rule the flagged 2560x2880 at 60 Hz correctly out-rates it.
- **Fix:** the test now asserts 2560x2880, with a comment. `no_displayid_block_leaves_the_new_fields_empty` covers the real G34w case (3440x1440 from the CTA block).
- **Commit:** 94f6f4b

**3. [Rule 2 - Completeness] THIRD_PARTY_NOTICES names the fixture copy**
- The WhatCable section already covered the test vectors, so I extended that line to name `tests/fixture_builder.rs` `studio_display_edid()`, as the plan asked.

**Total deviations:** 3 auto-fixed (1 blocking, 1 test expectation, 1 completeness). **Impact:** one additive CLI JSON key on tiled monitors only. No existing golden changed.

## Pending

- Hardware UAT (D-21) is still pending: a real Apple Studio Display or LG UltraFine 5K on Linux. It needs to show whether the kernel drives one 5120x2880 stream (SST) or two 2560x2880 tiles on two connectors. Expected readings:
  - one stream: `fine` at 5120x2880;
  - two tiles: `fine` with "Running one tile of the monitor's tiled picture" on each connector.
  The tile guard's wording and the A3 assumption are unverified until then.

## Self-Check: PASSED

- FOUND: src/edid/displayid.rs, src/edid/walker.rs, src/edid/mod.rs, src/display.rs, src/verdict.rs, src/output.rs, tests/fixture_builder.rs, tests/golden.rs, the four tests/golden/display_studio_display_5k.* files, CHANGELOG.md, THIRD_PARTY_NOTICES.md
- FOUND commits: 94f6f4b, e8374d1, fb95bed (ancestors of HEAD)
