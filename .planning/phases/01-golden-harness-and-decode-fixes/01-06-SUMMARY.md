---
phase: 01-golden-harness-and-decode-fixes
plan: 06
subsystem: output-and-transport
tags: [rust, typec, altmode, terminal-escaping, cli, golden-tests]
status: complete

requires:
  - "01-05 identity facts (TypeCIdentity.product_id from Product VDO bits 31:16)"
provides:
  - "read_altmodes(owner_dir) reading <port>-partner/<port>-partner.<n>/ children in numeric index order"
  - "transport.dp_advertised / transport.tb_advertised flag keys (additive on Devices5)"
  - "transport.dp_altmode / transport.tb now mean 'entered' (semantic change)"
  - "output::term() escaper at every text sink"
  - "hedged zero-VID CLI note (key cable.trust.zero_vid unchanged)"
  - "Type-C summary product_id = partner identity PID (Devices5 product_id value change)"
affects: [01-07, phase-2-wire-ledger, phase-5-trust-report, phase-9-release-notes]

actuals:
  tokens: 9700
  tasks: 3
  commits: 4
plan_head_before: ff1ea0c06c88ac31295e2ea2b2920344a28a77d4
plan_head_after: 24b8faa6b33ca69577106ed8773b81f9b4cfb7f8

tech-stack:
  added: []
  patterns:
    - "Escape device strings at the text sink with one Cow-returning helper; formatter SGR and line ends stay outside the escaped value"
    - "Tri-state flags per SVID: active key, else advertised key, else nothing"

key-files:
  created: []
  modified:
    - src/sysfs/typec.rs
    - src/typec.rs
    - src/summary.rs
    - src/output.rs
    - src/cable.rs
    - src/dbus.rs
    - CHANGELOG.md
    - tests/golden/altmode_dp_active_tb_advertised.{json,list.txt,model.json,tree.txt}
    - tests/golden/hostile_strings.{tree.txt,list.txt,list-raw.txt}
    - tests/golden/zero_vid_cable.{list.txt,tree.txt}
    - tests/golden/dfp_host_partner.{json,list.txt,model.json}

key-decisions:
  - "[inferred] transport.*_advertised means advertised but not entered; one SVID never carries both keys; consumers wanting 'supports' OR the two"
  - "[inferred] Active labels stay 'DisplayPort altmode' / 'Thunderbolt 3 altmode'; advertised labels 'DisplayPort altmode advertised (not entered)' / 'Thunderbolt 3 altmode advertised (not entered)', normal style"
  - "Altmodes sort by numeric index (reader::subdirs sorts by name, which puts .10 before .2)"
  - "Zero-VID note renders in the normal style; vid_unknown and reserved_bits stay yellow"
  - "Type-C summary product_id comes from the partner identity, paired with the ID Header VID (fixes the 01-05 deferred item)"

patterns-established:
  - "Every text sink wraps model strings in term(); JSON paths never do"

requirements-completed: [FIX-08, FIX-09, FIX-10]

coverage:
  - id: D1
    description: "Altmodes from the partner directory; active vs advertised transport keys"
    requirement: FIX-08
    verification:
      - kind: unit
        ref: "sysfs::typec::tests::partner_altmodes_read_from_partner_children, partner_altmodes_sorted_by_numeric_index; summary::tests::transport_dp_and_tb_from_partner_altmodes, transport_tb_active_only_pushes_active_key, transport_any_active_entry_wins_for_its_svid, transport_dp_inactive_only_is_advertised, transport_no_altmodes_pushes_no_altmode_key; output flag test"
        status: pass
      - kind: integration
        ref: "golden altmode_dp_active_tb_advertised (4 views)"
        status: pass
  - id: D2
    description: "C0/C1 and bidi escaping in text output; JSON unchanged"
    requirement: FIX-09
    verification:
      - kind: unit
        ref: "output::tests::term_escapes_upstream_ranges, term_leaves_clean_and_emoji_strings, text_output_never_emits_device_controls, raw_attributes_are_escaped, tree_escapes_display_name, json_output_not_escaped"
        status: pass
      - kind: integration
        ref: "golden hostile_strings tree/list/list-raw; all .json goldens byte-identical (git diff --quiet before commit)"
        status: pass
  - id: D3
    description: "Hedged zero-VID note"
    requirement: FIX-10
    verification:
      - kind: unit
        ref: "output::tests::flag_properties_render_label_only_when_true (zero_vid wording, no yellow; vid_unknown / reserved_bits still yellow)"
        status: pass
      - kind: integration
        ref: "golden zero_vid_cable list/tree"
        status: pass

duration: 6min
completed: 2026-12-07
---

# Phase 1 Plan 06: Transport flags, terminal escaping and zero-VID wording Summary

**Partner altmodes are read from `port0-partner/port0-partner.N/` where the kernel puts them, `transport.dp_altmode` / `transport.tb` fire only for entered modes with new `*_advertised` keys for offered ones, every device string in text output is escaped through one `term()` helper (upstream WhatCable ranges), and a zero e-marker VID reads as a hedged note instead of "likely counterfeit".**

## Performance

- **Duration:** about 6 min (2026-12-07T20:36Z to 20:42:36Z)
- **Tasks:** 3/3, plus the deferred 01-05 PID fix as its own commit
- **Files:** 19 changed across the four commits

## Phase 2 wire ledger

- **New keys (additive on Devices5):** `transport.dp_advertised`, `transport.tb_advertised` (flags, value `"true"`).
- **Semantic change:** `transport.dp_altmode` and `transport.tb` now mean "the kernel reports the altmode entered" (`active` = `yes`). An offered but inactive mode raises the `*_advertised` key instead; one SVID never carries both. Consumers asking "does the partner support DP / TB3" must OR the two keys. In practice the active keys never fired on real hardware before (wrong directory), so this is their first meaningful definition.
- **Value change:** Devices5 `product_id` (and CLI JSON `productId`, model `product_id`, the `VID:PID` line) on `TypeCPort` entries now carries the partner identity's PID instead of 0. The `src/dbus.rs` field table rows 11/12 now describe the Type-C source.
- **Unchanged:** `cable.trust.zero_vid` key and value (only the CLI label changed); all JSON output under FIX-09.

## Golden diff review (D-05)

Each diff was read against the plan's expectation list before regenerating; nothing outside the list changed.

| Commit | Scenario | Change | Why |
|---|---|---|---|
| 384b504 | altmode_dp_active_tb_advertised | list/tree gain `DisplayPort altmode` and `Thunderbolt 3 altmode advertised (not entered)`; CLI JSON and model gain the `transport.dp_altmode` and `transport.tb_advertised` properties; model `altmodes` goes from `[]` to `[{65281, 1, true}, {32903, 1, false}]`; no `"transport.tb"` | FIX-08 location + active/advertised split |
| 7cc3ff1 | hostile_strings tree, list, list-raw | normalizer markers `⟦U+001B⟧` etc. become literal `\u{1B}`, `\u{D}`, `\u{A}`, `\u{9B}`, `\u{7}`, `\u{202E}`, `\u{2066}`; the device LF no longer forges the `FAKE ROW` line (subtitle and raw `manufacturer` merge back to one line); formatter color tags unchanged; every `.json` golden byte-identical | FIX-09 |
| 5fc5145 | zero_vid_cable list, tree | `⟨yellow⟩Cable trust: zero VID (likely counterfeit)` becomes plain `Cable note: vendor ID is zero; the e-marker may be unprogrammed`; JSON unchanged. Step-1 record (`grep -l "zero VID"`): exactly these two files | FIX-10 |
| 24b8faa | dfp_host_partner list, CLI JSON, model | `VID:PID 05ac:0000` to `05ac:12a8`; `productId` `0x0000` to `0x12a8`; model `product_id` 0 to 4776. Tree view shows no VID:PID for Type-C, so it is unchanged | deferred 01-05 PID item |

## Task Commits

1. **Task 1: FIX-08 altmode location, active vs advertised keys** - `384b504` (fix)
2. **Task 2: FIX-09 term() escaper at every text sink** - `7cc3ff1` (fix)
3. **Task 3: FIX-10 hedged zero-VID note** - `5fc5145` (fix)
4. **Extra: Type-C summary carries the partner PID** - `24b8faa` (fix)

## Verification

- Task 1: `cargo test --lib sysfs::typec::` 12 passed; `cargo test --lib summary::` 67 passed; `cargo test --bin usbeehive` 13 passed; golden 19 passed.
- Task 2: `cargo test --bin usbeehive` 19 passed (incl. `term_escapes_upstream_ranges`); golden 19 passed; `git diff --quiet -- 'tests/golden/*.json'` exit 0 before commit.
- Task 3: bin 19 passed; golden 19 passed.
- Full suites after Task 3: `cargo test` 351, `--no-default-features` 209, `--no-default-features --features dbus` 327, 0 failed. Rerun after the extra PID commit: 352 / 210 / 328, 0 failed (+1 new test).
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`: clean.
- `git diff --quiet c565741 -- tests/dbus_interface.rs`: unchanged. All acceptance greps pass; each fix commit's golden file list matches its expectation list.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Altmodes sorted by numeric index**
- **Found during:** Task 1
- **Issue:** `reader::subdirs` sorts by name, so `port0-partner.10` would precede `.2`; the plan asks for index order.
- **Fix:** `read_altmodes` sorts by the parsed index; extra unit test `partner_altmodes_sorted_by_numeric_index`.
- **Commit:** 384b504

**2. [Rule 1 - Bug, runtime-notes request] Type-C summary `product_id` was always 0**
- **Found during:** 01-05 (deferred), fixed after Task 3
- **Issue:** `from_typec_port` hard-coded `product_id: 0` beside the ID Header VID.
- **Fix:** set it from the partner identity in the same branch that sets the VID; unit test `typec_summary_carries_partner_vid_and_pid` (RED first: left 0, right 4776); Devices5 doc rows 11/12 in `src/dbus.rs` updated ("Zero for non-USB" was already wrong for `vendor_id`); CHANGELOG Fixed entry. `tests/dbus_interface.rs` asserts no `product_id`, so the change is allowed; it is untouched and passes.
- **Files:** src/summary.rs, src/dbus.rs, CHANGELOG.md, tests/golden/dfp_host_partner.*
- **Commit:** 24b8faa

### Notes

- **CHANGELOG version reference:** the plan said the sibling layout came from a 0.10.0 entry; it is the 0.7.0 entry (`port{N}-partner.{M}/ sibling altmode directories`). The Fixed entry names 0.7.0.
- **Additive tests:** `raw_attributes_are_escaped` (raw keys and values) and the unknown-SVID case in `transport_no_altmodes_pushes_no_altmode_key`.
- **`plan_head_before`** is `ff1ea0c`, a concurrent `docs(02)` commit by the phase-2 agent that landed between 01-05 and this plan's first commit; the four commits after it are all this plan's.
- `deferred-items.md` marks the PID item resolved (docs commit).

## Issues Encountered

None.

## Next Phase Readiness

- 01-07 (docs consolidation, phase gate): README does not list `transport.*_advertised`, `cable.vpd` or the escaping yet.
- Pending human UAT (not blocking): a real DP dock shows "DisplayPort altmode" when the display is lit; a TB-capable dock in DP mode shows "Thunderbolt 3 altmode advertised (not entered)". UCSI may expose no partner altmodes; record what it shows.

## Self-Check: PASSED
