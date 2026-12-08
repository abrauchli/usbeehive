---
phase: 09-output-polish-and-release
plan: 05
subsystem: sources, dbus-v6, cli-text, cli-json, golden
tags: [rust, out-01, provenance, devices6, golden-tests, changelog]
status: complete

requires:
  - phase: 09-04
    provides: sequential golden baseline (F6, F7, F1, F2, F5 diffs landed)
provides:
  - usbeehive::sources (Source, LABELED_KEYS, sources_for), the single provenance decision
  - Devices6 `sources` section and the `sources` name in Features (after `verdicts`)
  - CLI text dim source tags and the CLI JSON per-entry `sources` object
  - Narrowed CHG-04 golden scan plus the measured-key rule
affects: [09-06, 09-07]

actuals:
  tokens: 64000
  tasks: 3
  commits: 3
plan_head_before: c884301fc67a6015ff763c7213fa317014bbd225
plan_head_after: c2949efec7d371888a8e3f289061d4e51c24b6a3

tech-stack:
  added: []
  patterns:
    - "One pure function decides provenance; each guard mirrors the Devices6 builder guard, and a two-way integration test over every fixture is the arbiter"
    - "Labels are computed on demand, never stored on DeviceSummary, so model.json and Devices5 stay frozen"

key-files:
  created:
    - src/sources.rs
    - src/dbus/v6/sources.rs
  modified:
    - src/lib.rs
    - src/pd.rs
    - src/power.rs
    - src/net.rs
    - src/summary/typec.rs
    - src/summary/mod.rs
    - src/dbus/v6.rs
    - src/dbus/v6/cable.rs
    - src/dbus/v6/power.rs
    - src/dbus/v6/network.rs
    - src/output.rs
    - tests/dbus_v6_interface.rs
    - tests/battery_scenarios.rs
    - tests/golden.rs
    - tests/golden/ (158 files)
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
    - CHANGELOG.md

key-decisions:
  - "identity.vendor with no usable vendor_db is the built-in VID table's name (database); the descriptor branch only fires if iManufacturer equals the name, which today always arrives via vendor_db"
  - "Thunderbolt identity.vendor (vendor_db source Kernel) is labeled kernel (inferred; spec row widened)"
  - "Text 'Charging in' uses power.requested_mw's source when published, else charger_claim (the PDO estimate); text-only, no Devices6 key"
  - "Inferred labels: identity.driver kernel, power.contract_mw/sourcing_mw negotiated, battery thresholds kernel"

requirements-completed: [OUT-01]

duration: 15min
completed: 2026-12-08
---

# Phase 9 Plan 05: OUT-01 source labels Summary

**Every labeled fact in Devices6, CLI JSON and CLI text now says where it came from (`emarker_claim`, `charger_claim`, `measured`, `negotiated`, `database`, `kernel`, `descriptor`), decided once by `usbeehive::sources::sources_for` and pinned by a two-way drift guard and the goldens.**

## Performance

- Started: 2026-12-08T05:02:20Z
- Tasks: 3, commits: 3
- Files: 17 source/test/doc files plus 158 goldens

## Accomplishments

- `src/sources.rs`: `#[non_exhaustive] Source` (seven variants, `ALL`, `wire_token`, `label`, `Display`), `LABELED_KEYS` (53 keys) and `sources_for`, compiled in the pure-decoder build.
- Devices6: `src/dbus/v6/sources.rs` builder (12th in `SECTION_BUILDERS`), `"sources"` in `FEATURES` after `"verdicts"`; spec 4.21 gains the labeled-key table.
- Drift guard `every_labeled_fact_is_labeled_exactly_when_published` over 12 fixtures plus the usb.ids names fixture (both settings); a mutation (`link_speed_mbps >= 0`) made it fail on `cable_limit typec:port0: link.speed_mbps`, so it bites. `tests/battery_scenarios.rs` checks the same two-way rule on the Lenovo and battery fixtures, distrusted contract unlabeled, trusted `negotiated`, capacity `measured`.
- CLI: dim trailing tags on value lines and typed lines, `sources` object in `--json`, CHG-04 scan narrowed with a positive measured-key check.

## Final labeled-key table

| Keys | Source |
|---|---|
| `identity.vendor` | by `vendor_db.source`: Descriptor to `descriptor`, UsbIds / BuiltinTable to `database`, Kernel to `kernel` (inferred); no usable `vendor_db` but non-empty `vendor`: `descriptor` if it equals the USB iManufacturer, else `database` |
| `identity.product_db` | `database` |
| `identity.driver` | `kernel` (inferred) |
| `link.speed_mbps` | `negotiated` |
| `link.usb_version`, `link.capable_speed_mbps`, `link.capable_gen`, `link.functional_floor_mbps`, `link.capable_rx_lanes`, `link.capable_tx_lanes` | `descriptor` |
| `power.charger_max_mw`, `power.pdos` | `charger_claim` |
| `power.requested_mw`, `power.contract_mv`, `power.requested_ma` | `negotiated`, only when `distrusted_ucsi_reading(s)` is None |
| `power.contract_mw`, `power.sourcing_mw` | `negotiated` (inferred) |
| `power.declared_max_ma` | `descriptor` |
| `cable.speed`, `cable.speed_mbps`, `cable.current`, `cable.max_current_ma`, `cable.max_power_mw`, `cable.max_vbus_mv`, `cable.epr_capable`, `cable.plug_type`, `cable.latency_max_ns`, `cable.vendor_id`, `cable.product_id` | `emarker_claim` |
| `cable.type` | `emarker_claim` for classification Emarker / LayoutContradiction; `kernel` for Kernel or None |
| `cable.vendor`, `cable.fingerprint_name`, `cable.emarker_chip_vendor` | `database` |
| `network.speed_mbps`, `network.duplex`, `network.carrier` | `negotiated` |
| `network.rx_errors_count`, `network.tx_errors_count` | `measured` |
| `network.adapter_max_mbps` | `kernel` (no cfg: the builder publishes the field whenever set) |
| `kernel.quirks`, `kernel.over_current_count`, `kernel.reenumeration_count` | `kernel` |
| `battery.capacity_pct` | `measured` |
| `battery.charge_end_threshold_pct`, `battery.charge_start_threshold_pct` | `kernel` (inferred) |
| `display.pnp_id`, `display.edid_version`, `display.max_width_px`, `display.max_height_px`, `display.max_refresh_hz` | `descriptor` |
| `display.live_width_px`, `display.live_height_px`, `display.live_refresh_hz` | `negotiated` |

## identity.vendor fallback origin

`src/summary/usb.rs`: a USB entry with an iManufacturer always gets `vendor_db = Some(Descriptor)`; without one, `vendor_db = ctx.vendor_name(vid)` (usb.ids or built-in table) and `vendor` falls back to `vendor::lookup` (built-in table). `src/summary/typec.rs`: a partner's `vendor` is `vendor::lookup` (built-in table). `src/summary/thunderbolt.rs`: `vendor_db` is the kernel `vendor_name`. Display entries have no vendor. So the no-`vendor_db` fallback is always the built-in table (`database`).

## Builder helpers moved (Task 1)

Builder output unchanged; the builders import them from their new home:
- `cable_speed_mbps`, `cable_current_ma`: `src/dbus/v6/cable.rs` to `src/pd.rs` (`pub(crate)`)
- `micro_to_milli`: `src/dbus/v6/power.rs` to `src/power.rs`
- `duplex_token`: `src/dbus/v6/network.rs` to `src/net.rs`
- `cable_identity`: `src/dbus/v6/cable.rs` to `src/summary/typec.rs` (re-exported `pub(crate)` from `summary`)

## Golden changes (one reason: source tag)

- Text: 96 files (56 `list.txt`, 39 `tree.txt`, 1 `list-raw.txt`), every changed line differs only by a trailing ` ⟨dim⟩[label]⟨/⟩` (scripted check: 0 offenders).
- JSON: 62 files (60 `json`, 2 `json-raw.json`), every entry differs only by its `sources` object (scripted check: 0 offenders).
- `model.json`: 0 changed. `tests/dbus_interface.rs` unchanged since bcdce2b.

## Task Commits

1. Task 1: source module - `b60ca51` (feat)
2. Task 2: Devices6 sources section - `945384c` (feat)
3. Task 3: CLI text tags, JSON object, goldens - `c2949ef` (feat)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Moved `duplex_token` and `cable_identity` too**
- **Found during:** Task 1
- **Issue:** besides the cable speed/current tables and `micro_to_milli`, the `network.duplex` and `cable.vendor_id`/`product_id` guards depend on these dbus-gated helpers.
- **Fix:** moved them to always-compiled modules per the plan's helper rule instead of duplicating.
- **Commit:** b60ca51

**2. [Rule 1 - Test bug] Flag-tag test matched ANSI `[`**
- **Found during:** Task 3; the first assertion looked for `[` which every SGR code contains; it now checks for the tag text.
- **Commit:** c2949ef

Otherwise the plan executed as written. Additional coverage: the battery_scenarios two-way check and `sources_name_the_cable_and_charger_claims`.

## Verification

`cargo test`, `--no-default-features`, `--no-default-features --features dbus`, `--features drm`, `--features ethtool`, `--all-features`; `cargo fmt --all --check`; clippy default, all-features and drm; both rustdoc lines with `-D warnings`; `scripts/dbus-smoke.sh` OK.

## Self-Check: PASSED
