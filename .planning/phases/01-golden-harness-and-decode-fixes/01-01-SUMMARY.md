---
phase: 01-golden-harness-and-decode-fixes
plan: 01
subsystem: testing
tags: [rust, golden-tests, cli, sysfs-fixtures, usb-pd]
status: complete

requires: []
provides:
  - "tests/golden.rs: byte-for-byte golden harness (CLI tree/list/json + in-process model snapshot)"
  - "66 committed 0.12.1 golden view files for the 16 D-04 scenarios, plus pinned tests/golden/usb.ids"
  - "fixture_builder::write_cable_pd_revision and fixture_builder::write_partner_altmode (kernel-exact location)"
affects: [01-04, 01-05, 01-06, 01-07, phase-3-refactor]

actuals:
  tokens: 37600
  tasks: 3
  commits: 4
plan_head_before: f3a265bb9b465310fa843145a433b94e5e7457f6
plan_head_after: bfae6676ec18c5b7ec41811774e719b8bb27dc0a

tech-stack:
  added: []
  patterns:
    - "Golden harness spawns CARGO_BIN_EXE_usbeehive with env_clear() and pinned USBEEHIVE_USB_IDS"
    - "Formatter SGR constants become readable tags; residual C0/C1/bidi become ⟦U+XXXX⟧ markers"
    - "USBEEHIVE_UPDATE_GOLDEN=1 rewrites every view of a scenario, then fails once on purpose"

key-files:
  created:
    - tests/golden.rs
    - tests/golden/usb.ids
    - tests/golden/*.{tree.txt,list.txt,json,model.json} (16 scenarios)
    - tests/golden/hostile_strings.{list-raw.txt,json-raw.json}
  modified:
    - tests/fixture_builder.rs

key-decisions:
  - "Goldens keep LF from device strings raw (normalizer marks every other control); 0.12.1 therefore pins the forged FAKE ROW line in hostile_strings text views, which FIX-09 must turn into an escape"
  - "Scenario fixtures carry kernel-exact identity files (id_header, cert_stat, product) even where the plan listed only id_header (altmode scenario)"

patterns-established:
  - "New golden scenario: one #[test] fn with a real-world doc comment, TempRoot, render_scenario(name, root, raw_views), add the name to SCENARIOS"

requirements-completed: [HARN-01, HARN-02]

coverage:
  - id: D1
    description: "Golden harness with normalization, regenerate-and-fail and self-tests"
    requirement: HARN-01
    verification:
      - kind: integration
        ref: "cargo test --test golden (19 passed: 3 harness self-tests + 16 scenarios)"
        status: pass
      - kind: integration
        ref: "XDG_DATA_DIRS=/nonexistent USBEEHIVE_USB_IDS=/nonexistent/usb.ids cargo test --test golden"
        status: pass
      - kind: integration
        ref: "USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden exits non-zero; git status --porcelain -- tests/golden empty afterwards"
        status: pass
  - id: D2
    description: "0.12.1 goldens for all 16 D-04 scenarios committed before any FIX commit"
    requirement: HARN-02
    verification:
      - kind: other
        ref: "git log --grep='^test(01-01)' -- tests/golden lists c122803, cf3783e, bfae667"
        status: pass

duration: 4min
completed: 2026-12-07
---

# Phase 1 Plan 01: Golden harness and 0.12.1 baseline Summary

**Byte-for-byte golden harness that spawns the real CLI with a cleared environment, maps the formatter's 12 SGR codes to readable tags and marks device controls as ⟦U+XXXX⟧, with 66 pinned 0.12.1 view files covering all 16 D-04 scenarios.**

## Performance

- **Duration:** about 4 min
- **Started:** 2026-12-07
- **Tasks:** 3/3
- **Files:** 69 under tests/ (golden.rs, fixture_builder.rs, 66 views, usb.ids); no src/ change

## Accomplishments

- `tests/golden.rs` (`#![cfg(feature = "cli")]`): `run_cli` (env_clear + pinned `USBEEHIVE_USB_IDS`), `model_json` (in-process `mgr.devices()` = D-Bus SnapshotJson), `normalize`, `check`, `render_scenario`, `SCENARIOS`/`VIEWS` and three self-tests (`normalizer_tags_formatter_sgr_and_marks_device_controls`, `committed_goldens_contain_no_raw_controls`, `every_golden_file_belongs_to_a_scenario`).
- `fixture_builder::write_cable_pd_revision` and `write_partner_altmode` (altmodes as `<port>-partner/<port>-partner.N/`, the kernel location).
- 16 scenarios, each with a doc comment naming the real-world case.

## Scenarios and the 0.12.1 values the FIX plans should change

| Scenario | 0.12.1 value pinned | Expected change |
|---|---|---|
| `epr_charger_epr_cable` | `Cable max power: 250W` | 240W (FIX-02, 48 V cap with EPR bit) |
| `epr_charger_spr_cable` | `Cable max power: 250W` | 100W (FIX-02, no EPR bit) |
| `active_usb4_cable` | `Cable trust: reserved bits set` (bit 3 / VBUS-through counted as reserved) | flag gone (FIX-03) |
| `pd20_cable` | `Cable max power: 150W`, reserved-bits trust line | 60W / 20 V, no flag (FIX-01, FIX-03) |
| `pd20_cable_unknown_rev` | same as pd20_cable | max VBUS unknown, no EPR claim, no flag (FIX-01) |
| `reserved_values_cable` | `Cable speed: USB 2.0`, `Cable max current: USB Default`, `Cable max power: 18W` | Reserved speed/current plus warning, max power unknown (FIX-04) |
| `passive_vdo_bit3` | `Cable type: passive`, reserved-bits trust line, 60W | classified active via layout contradiction (FIX-07) |
| `zero_vid_cable` | `Cable trust: zero VID (likely counterfeit)` in yellow | hedged "e-marker may be unprogrammed" note (FIX-10) |
| `kernel_active_passive_vdo` | `Cable type: passive` (kernel says active) | stays active, source kernel (FIX-07) |
| `vpd_identity` | decoded as a cable: `USB 2.0`, `USB Default`, `36W`, reserved-bits line | VPD decode, no cable ratings (FIX-07) |
| `dfp_host_partner` | subtitle `Apple — Unknown`; model `product_id: 1` (bcdDevice) | DFP Host fallback in subtitle (FIX-05); `product_id` 0x12A8 = 4776 (FIX-06) |
| `power_brick_partner` | subtitle `Apple — Unknown` | Power Brick (FIX-05) |
| `altmode_dp_active_tb_advertised` | no DisplayPort/Thunderbolt transport facts at all | `transport.dp_altmode` true, `transport.tb_advertised` true (FIX-08) |
| `hostile_strings` | text views carry raw ESC/BEL/CR/CSI/bidi (shown as ⟦U+XXXX⟧) and a forged `FAKE ROW` line from the raw LF | escaped in text views, JSON unchanged (FIX-09) |
| `usb_behind_hub` | `Link vs capability: BelowCapability` advice on the device | unchanged in Phase 1 (FIX-11 is Phase 3) |
| `empty_port` | `Nothing connected` | unchanged |

## Task Commits

1. **Task 1: Golden harness core, fixture helpers, pinned usb.ids, empty_port** - `c122803` (test)
2. **Task 2: Cable-decode scenarios** - `cf3783e` (test)
3. **Task 3: Partner, altmode, hub and hostile-string scenarios** - `bfae667` (test)

The measured `commits: 4` (ledger f3a265b..bfae667) includes `59cce6e docs(02-03)`, a concurrent phase-2 commit from the other agent; this plan made 3.

## Verification

- `cargo test --test golden`: 19 passed (3 harness + 16 scenarios).
- Host independence: `XDG_DATA_DIRS=/nonexistent USBEEHIVE_USB_IDS=/nonexistent/usb.ids cargo test --test golden`: 19 passed.
- Determinism: regeneration run exits non-zero and leaves `git status --porcelain -- tests/golden` empty.
- Full suites: `cargo test` 294 passed (9 targets), `cargo test --no-default-features` 178 passed, `cargo test --no-default-features --features dbus` 282 passed.
- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` clean.
- `tests/dbus_interface.rs` unchanged since c565741; no `src/` file changed.

## Deviations from Plan

None in behavior. Fixture details the plan left open, recorded for reviewers:
- `altmode_dp_active_tb_advertised` partner identity writes `cert_stat` 0 and `product` 0 next to the given `id_header` (kernel always exposes all identity files).
- `usb_behind_hub` uses root hubs `usb2` (480, ` 2.00`) and `usb3` (5000, ` 3.10`), hub `2-1` (0bda:5411, ` 2.10`) and device `2-1.1` (ASIX 0b95:1790 `AX88179A`, class ff, ` 3.20`).
- `hostile_strings` device `1-1` is 05ac:1234 with one HID interface.

## Issues Encountered

None.

## Next Phase Readiness

FIX plans 01-04..01-06 can now land code, tests and golden diff together; plan 01-07 checks that the golden commits precede the first `fix(01-04)` commit.

## Self-Check: PASSED
