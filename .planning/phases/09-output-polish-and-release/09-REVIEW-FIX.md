---
phase: 09-output-polish-and-release
fixed_at: 2026-12-08T05:42:34Z
review_path: .planning/phases/09-output-polish-and-release/09-REVIEW.md
iteration: 1
findings_in_scope: 6
fixed: 6
skipped: 0
status: all_fixed
---

# Phase 09: Code Review Fix Report

**Fixed at:** 2026-12-08T05:42:34Z
**Source review:** .planning/phases/09-output-polish-and-release/09-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 6 (WR-01, WR-02, IN-03, IN-04, IN-06 as requested; IN-01 added because it was trivial)
- Fixed: 6
- Skipped: 0
- Not in scope: IN-02, IN-05. Both stay open in REVIEW.md.

## Fixed Issues

### WR-01: Discharging anywhere in the start-to-end band hides the on-battery warning

**Files modified:** `src/diagnostic.rs`, `CHANGELOG.md`, `.planning/specs/DBUS-V6-DESIGN-SPEC.md`
**Commit:** e495024
**Status:** fixed: requires human verification (logic change)
**Applied fix:** `in_hold_band` now widens the band to the start threshold only for `NotCharging`. For `Discharging`, the band is the hedged D-19 band: the 5 points under the end threshold, and never below a usable start threshold. This is slightly stricter than the reviewer's sketch, because a battery that discharges below its start threshold is not paused. A 40/80 battery discharging at 60 % now gives `OnBatteryWithCharger`. A new unit test covers the 40/80 case, the narrow band, and a start threshold inside the 5 points. The CHANGELOG 0.13.0 `charge_paused` line and the spec table 7.2 row now describe this. No golden changed.

### WR-02: D-26 tile guard reports `fine` when only one tile of a tiled monitor is driven

**Files modified:** `src/display.rs`, `src/verdict.rs`, `src/edid/mod.rs`, `CHANGELOG.md`
**Commit:** cfa9094
**Status:** fixed: requires human verification (logic change; real tiled hardware still needs UAT per D-26)
**Applied fix:** The guard is conservative. `fine` for one tile now needs evidence that every tile is live:
- `DisplayInfo` gains `tiles_live`. It is serde-skipped, so the wire, JSON and goldens do not change. `display::summaries` fills it by counting the connectors (this one included) that run exactly one declared tile at the top refresh, within 1 Hz, of a monitor with the same EDID maker, name, tile size and top mode.
- The verdict calls one tile `fine` only if two things hold: the declared tile divides the top mode exactly (the tile geometry is consistent), and `tiles_live` reaches that tile count.
- Otherwise the entry stays `below_monitor_maximum` ("Running 2560×2880 at 60 Hz; the monitor reports up to 5120×2880 at 60 Hz"). That is accurate when the picture is half.

Known limit, documented on the field: the EDID serial is never read (D-06), so two identical tiled monitors that each drive only one tile would count together. I chose the sibling check over the hedged-`notice` fallback because the notice would also fire on the expected Linux setup (one tile per connector on both connectors). New tests in `display.rs` (sibling counting, `tile_count`) and `verdict.rs` (one tile with the other dark, a 2x2 split, a tile that does not divide the top mode). The CHANGELOG 0.13.0 D-26 line is updated.

### IN-03: Report title says "VID 0x0000" for a cable without an e-marker

**Files modified:** `src/report.rs`
**Commit:** 31e6bbb
**Applied fix:** When the cable's SOP' identity VDOs were not read, the title now reads "[Cable report] cable without a readable e-marker". A new unit test covers it. No golden changed. No CHANGELOG line, because the title format of the new `--report` feature is not documented there.

### IN-01: `report::cable_id` duplicates `summary::cable_identity`

**Files modified:** `src/report.rs`
**Commit:** 68e6c18
**Applied fix:** Deleted `cable_id` and switched every call to the shared `summary::cable_identity`. It was a trivial change, so I took it even though it was optional. No behavior change.

### IN-04: `escape_controls` leaves line/paragraph separators and invisible format characters raw

**Files modified:** `src/text.rs`, `CHANGELOG.md`
**Commit:** fdd4baa
**Applied fix:** These characters are now escaped as well: U+200B, U+2028..U+2029, U+2060..U+2064 and U+FEFF. ZWJ and ZWNJ stay raw. The doc comment records the deviation from upstream WhatCable, and the CHANGELOG 0.13.0 security entry is extended. A new unit test covers the new characters and their neighbors. No golden changed, since no fixture string contains these characters.

### IN-06: Devices6 publishes the start-threshold sentinel 0 as a known value

**Files modified:** `src/dbus/v6/battery.rs`, `.planning/specs/DBUS-V6-DESIGN-SPEC.md`
**Commit:** 940368b
**Applied fix:** Documentation option. The key is still published as the driver reads it. 0 is a real thinkpad_acpi reading (firmware default), the end threshold already follows the same publish-as-read rule, and dropping the key would change the wire. The battery section doc and the spec section 5 row now state that 0 is published as read and that the `charging` verdict treats it as no start threshold. No code change.

## Not in scope

- **IN-02** (aggregate start/end thresholds from different batteries): not trivial. It changes pinned behavior ("the lowest start" in `src/battery.rs` and `tests/battery_scenarios.rs`) and the CHANGELOG wording. WR-01 reduces its impact: a mismatched wide band can no longer hide the on-battery warning, only widen `charge_paused` for `NotCharging`.
- **IN-05** (golden "measured" carve-out too broad): this is a change to the test harness, not a small fix.

## Verification

All gates ran in the main checkout (`/home/blk/projects/oss/usbeehive`, branch master). No worktree was used.

- `cargo fmt --all --check`: pass
- `cargo clippy --all-targets -- -D warnings`: pass
- `cargo clippy --all-targets --all-features -- -D warnings`: pass
- `cargo test`: pass (lib 770)
- `cargo test --no-default-features --features dbus`: pass (lib 903)
- `cargo test --features drm`: pass (lib 782)
- `scripts/dbus-smoke.sh`: OK (Devices5 and Devices6 served, Generation 1)
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`: pass (extra check for the new doc links)
- Goldens: none regenerated, none changed. `tests/dbus_interface.rs` is untouched, so Devices5 is byte-identical.

---

_Fixed: 2026-12-08T05:42:34Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
