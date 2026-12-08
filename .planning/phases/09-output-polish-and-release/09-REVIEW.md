---
phase: 09-output-polish-and-release
reviewed: 2026-12-08T05:34:39Z
depth: standard
files_reviewed: 36
files_reviewed_list:
  - .github/ISSUE_TEMPLATE/cable-report.yml
  - Cargo.toml
  - src/battery.rs
  - src/bin/usbeehived.rs
  - src/dbus/group.rs
  - src/dbus/v6.rs
  - src/dbus/v6/battery.rs
  - src/dbus/v6/cable.rs
  - src/dbus/v6/network.rs
  - src/dbus/v6/power.rs
  - src/dbus/v6/sources.rs
  - src/diagnostic.rs
  - src/display.rs
  - src/edid/displayid.rs
  - src/edid/mod.rs
  - src/edid/walker.rs
  - src/lib.rs
  - src/main.rs
  - src/net.rs
  - src/output.rs
  - src/pd.rs
  - src/power.rs
  - src/report.rs
  - src/sources.rs
  - src/summary/mod.rs
  - src/summary/typec.rs
  - src/sysfs/battery.rs
  - src/sysfs/manager.rs
  - src/text.rs
  - src/verdict.rs
  - src/watch.rs
  - tests/battery_scenarios.rs
  - tests/cli_smoke.rs
  - tests/dbus_v6_interface.rs
  - tests/fixture_builder.rs
  - tests/golden.rs
findings:
  critical: 0
  warning: 2
  info: 6
  total: 8
  necessity: 0
status: issues_found
---

# Phase 09: Code Review Report

**Reviewed:** 2026-12-08T05:34:39Z
**Depth:** standard
**Files Reviewed:** 36
**Status:** issues_found

## Summary

Scope: `git diff ab8d593..HEAD` limited to `src/`, `tests/*.rs`, `scripts/`, `.github/` and `Cargo.toml`. Golden fixture files were only spot-checked (`hostile_strings.report.md`, the "Charging in" tags). `.planning/` was not reviewed. `scripts/` and `.github/workflows/` have no changes in this range.

I traced these areas and found no defect in them:

- **`--report` URL building (`src/report.rs`).** `percent_encode` works on bytes and `truncated_body` cuts only between whole lines from `str::lines()`, so a cut never lands inside a UTF-8 sequence and nothing panics. The budget math holds: the kept lines plus `%0A` each, plus the `TRUNCATED` tail, is at most `MAX_URL_LEN - head.len()`. A cut inside a fenced block falls back to the line before the fence opens. Every device string goes through `escape_controls`, which escapes LF and CR, and sits behind a `Label: ` prefix inside a fence that is longer than any backtick run in it. A device string therefore cannot close its fence or forge a table row. Trust sentences, verdict summaries, PDO labels and facts rows are fixed vocabulary or numbers.
- **Serials and Container IDs.** `report.rs` never reads `properties`, `UsbDevice::serial` or BOS, and verdict `summary` strings carry no device strings (`limiting_hub_id` appears only in `detail`, which the report does not print).
- **Devices5 compatibility.** `Bottleneck::ChargePaused` is produced only by `evaluate_with_battery` (`s.charging`). Devices5 `Diagnose` and `DiagnosticEntry` read `charging_diag`. `SnapshotJson` blanks `battery` and `charging`, so neither the new `charge_start_threshold_pct` nor `ChargePaused` reaches Devices5. Display entries, which now carry `tile_size_px`, stay excluded from Devices5.
- **Devices6 wire types.** `battery.charge_start_threshold_pct` is a `u` like the end threshold, `power.contract_trusted` is a `b`, and `sources.*` values are `s` tokens from table 4.21. The `sources_for` guards match each section builder: identity, link (including `capable_gen_token`), power with the UCSI trust gate, cable, network, kernel, battery and display. The two-way integration test covers this over 12 fixtures plus the battery scenarios.
- **"Charging in" fallback tag.** The `[charger claim]` fallback in `output.rs` is correct. A distrusted UCSI reading is already filtered out of `requested_mw` in `summary/typec.rs:484-490`, so `power_in_mw` is then the PDO estimate.

I confirmed two warnings. The new hold-band rule hides the "Charger connected but running on battery" warning across the whole start-to-end band, which differs from D-14. The D-26 tile guard reports `fine` for one tile without checking that the other tiles are driven. I could not reproduce any of the issues the request flagged as highest risk: a panic, a broken UTF-8 boundary, a serial leak, a Devices5 regression or a wrong wire type.

## Warnings

### WR-01: Discharging anywhere in the start-to-end band hides the on-battery warning (differs from D-14)

**File:** `src/diagnostic.rs:224-229`, `src/diagnostic.rs:267-269` (`in_hold_band` at `:174-180`)
**Issue:** `in_hold_band` matches any capacity in `[start, end)` and is used for two things:

- It suppresses rule 2 (`on_battery_with_charger`) for `BatteryStatus::Discharging`.
- Rule 3 then reports `ChargePaused` (Info, culprit `battery`) for `Discharging` as well as `NotCharging`.

Before this phase, only 5 points below the end threshold were tolerated. Now a start threshold widens the band to `end - start`. A ThinkPad set to 40/80, a common longevity setting, that discharges on an underpowered or failing USB-C charger from 79 % down to 40 % reads "Charging paused" for 39 points instead of "Charger connected but running on battery" (warning).

In the band, firmware that has paused charging runs the system from AC and reports `Not charging`. `Discharging` with a charger on the port is exactly the condition rule 2 exists to flag. D-14 scopes the hold verdict to "AC online and **not charging**". The extension to `Discharging` is untested against this failure: `between_start_and_end_discharging_is_charge_paused_not_on_battery` pins the 78/75/80 case, but no test covers a wide band.
**Fix:** Use the start threshold to widen the band only for `NotCharging`. For `Discharging`, keep the narrow hedged band (D-19: some firmware discharges on AC right at the limit):
```rust
fn in_hold_band(battery: &BatteryState) -> bool {
    let (Some(capacity), Some(end)) = (battery.capacity_pct, end_limit(battery)) else {
        return false;
    };
    let hedged = end.saturating_sub(AT_LIMIT_TOLERANCE_PCT);
    let low = match battery.status {
        BatteryStatus::NotCharging => usable_start_threshold(battery).unwrap_or(hedged),
        _ => hedged, // Discharging: only right under the limit
    };
    capacity < end && capacity >= low
}
```
Then add a test: 40/80 thresholds, `Discharging` at 60 % with a charger on the port should give `OnBatteryWithCharger`.

### WR-02: D-26 tile guard reports `fine` when only one tile of a tiled monitor is driven

**File:** `src/verdict.rs:896-923`
**Issue:** `one_tile` is true whenever this connector's live mode equals the declared tile size at the top refresh. The guard never checks that the monitor's other tiles are live on sibling connectors. A 2x1 tiled monitor (Studio Display, UltraFine 5K) driven over a single stream at the tile mode shows only half its picture. The verdict still says "Running one tile of the monitor's tiled picture" with `fine`/`none`, which hides the very "below the monitor's maximum" condition this family exists to report. D-26 itself notes that real tiled-versus-single behavior still needs hardware UAT. The guard currently resolves that open question in the optimistic direction, with no evidence from the other connectors.
**Fix:** Mark `fine` only when the number of display entries whose EDID has the same tiled topology (same PnP id and product, or the DisplayID tile group id) and whose live mode equals the tile size is at least `h_tiles * v_tiles`. Otherwise keep `below_monitor_maximum`. This needs the tile count on `DisplayInfo` and a sibling lookup in the display producer or in `display::summaries`. If that is out of scope, downgrade the case to a hedged `notice` ("one tile of a tiled monitor; the other tile is not visible here") instead of `fine`.

## Info

### IN-01: `report::cable_id` duplicates `summary::cable_identity`

**File:** `src/report.rs:262-270`
**Issue:** This phase made `summary::cable_identity` `pub(crate)` (`src/summary/typec.rs:633-642`) so that `sources.rs` and `dbus/v6/cable.rs` share it. `report.rs` re-implements the same function body, so the report's "Cable VID/PID" rows and the `cable.vendor_id` source label could drift apart.
**Fix:** Delete `cable_id` and call `crate::summary::cable_identity(dev)`.

### IN-02: The two-battery aggregate pairs the lowest start and the lowest end threshold from different batteries

**File:** `src/battery.rs:375-384`
**Issue:** Each threshold is taken as the minimum across batteries, independently of the other. With BAT0 at 40/90 and BAT1 at 70/80, the aggregate is 40/80, a band neither battery has. Combined with WR-01, this widens the band that hides the on-battery warning.
**Fix:** Take start and end from the same battery (the one with the lowest end threshold). Or publish the start threshold only when every battery that has one agrees.

### IN-03: Report title says "VID 0x0000" for a cable without an e-marker

**File:** `src/report.rs:97-103`
**Issue:** `title` reads `CableInfo::vendor_id`, which stays 0 when no SOP' identity was read (`src/cable.rs:191` sets it only from the identity). A kernel-only cable gets "[Cable report] VID 0x0000, speed unknown". That reads like the `zero_vid` trust flag, while the facts table rightly has no "Cable VID" row.
**Fix:** Use `cable_id(dev)` / `cable_identity` for the VID and fall back to "[Cable report] cable without a readable e-marker".

### IN-04: `escape_controls` leaves line/paragraph separators and invisible format characters raw

**File:** `src/text.rs:33-43`
**Issue:** U+2028/U+2029, U+FEFF, U+200B and U+2060..U+2064 are not escaped. They cannot change terminal state, but they can hide or visually split text in the report and the terminal. This matches upstream WhatCable (by design), but `text.rs` is now the shared escaper for a public issue body.
**Fix:** Optionally add `0x2028..=0x2029 | 0xFEFF | 0x200B | 0x2060..=0x2064` and record the deviation from upstream in the doc comment.

### IN-05: The golden "measured" carve-out is broader than its doc comment says

**File:** `tests/golden.rs:433-436`
**Issue:** `.replace("\"measured\"", "")` runs on every view, text views included, before the word check. Any quoted `"measured"` in prose, or a JSON value outside `sources`, passes the word check. The per-key check that follows covers only `sources` objects in non-model JSON. The test is supposed to guard CHG-04 wording, so this weakens it.
**Fix:** Strip `"measured"` only inside `sources` objects: parse the JSON views, remove `sources`, then run the word check on the re-serialized JSON. Strip `[measured]` only from text views.

### IN-06: Devices6 publishes the start-threshold sentinel 0 as a known value

**File:** `src/dbus/v6/battery.rs:33-35`, `src/sources.rs:403-405`
**Issue:** `usable_start_threshold` (`src/diagnostic.rs:155-160`) treats a start threshold of 0 as "unknown": thinkpad_acpi reads 0 when the firmware default applies. Devices6 still publishes `charge_start_threshold_pct = 0`, and `sources` labels it `kernel`. Spec section 3, rule 4 says an unknown value is left out. The end threshold has the same precedent (`Some(0)` is published), so this is consistent within the module but not with the verdict's reading of 0.
**Fix:** Either leave out a start threshold of 0, or document in the battery section doc that 0 means "firmware default" for the start key.

---

_Reviewed: 2026-12-08T05:34:39Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
