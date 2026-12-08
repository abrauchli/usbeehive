---
phase: 05-thunderbolt-link-data-link-verdict-and-cable-trust
plan: 04
subsystem: cable-trust
status: complete
tags: [cable-trust, verdict, pd, emarker, devices6, cli, goldens]
requires: ["05-02", "05-03"]
provides:
  - "src/trust.rs: TrustState, FlagCode, FlagSeverity, FlagKind, TrustFlag, TrustReport, grade, builtin_vendor_name, producer (cable_trust)"
  - "DeviceSummary.trust (serde-skipped), graded in from_typec_port_in after data_link"
  - "pd::{cable_conformance_warnings, cable_plug, cable_latency_max_ns}, CablePlug, CableDecodeWarning::{InvalidVdoVersion, InvalidTermination, EprWith20vMax, ReservedLatency}"
  - "CableInfo.{conformance_warnings, vdo_plug, latency_max_ns, emarker_chip_vendor} (serde-skipped)"
  - "src/emarker_silicon.rs: chip_vendor (CPS, VIA, Injoinic, Hynetek, Cypress)"
  - "Devices6 trust.state, graded trust.flags, cable.epr_capable / plug_type / latency_max_ns / emarker_chip_vendor, Features verdict:cable_trust"
  - "CLI 'Cable trust' line plus one line per flag, 'e-marker chip by X'; CLI JSON trust object and cable.emarkerChipVendor"
affects: [05-05]
tech-stack:
  added: []
  patterns:
    - "One grader, stored on the summary at build time; CLI, CLI JSON and Devices6 only render it (D-15)"
    - "New VDO findings live in a serde-skipped field next to the Devices5 one (decode_warnings unchanged)"
key-files:
  created:
    - src/trust.rs
    - src/emarker_silicon.rs
    - tests/golden/cable_not_read.{tree.txt,list.txt,json,model.json}
    - tests/golden/epr_with_20v_max.{tree.txt,list.txt,json,model.json}
    - tests/golden/zero_vid_clean_cable.{tree.txt,list.txt,json,model.json}
    - tests/golden/emarker_silicon_cps.{tree.txt,list.txt,json,model.json}
    - tests/golden/cable_proven_by_contract.{tree.txt,list.txt,json,model.json}
  modified:
    - src/lib.rs
    - src/pd.rs
    - src/cable.rs
    - src/verdict.rs
    - src/output.rs
    - src/summary/mod.rs
    - src/summary/typec.rs
    - src/summary/usb.rs
    - src/summary/thunderbolt.rs
    - src/dbus/v6.rs
    - src/dbus/v6/trust.rs
    - src/dbus/v6/cable.rs
    - tests/golden.rs
    - tests/dbus_v6_interface.rs
    - "tests/golden/*.{tree.txt,list.txt,json} of the 19 cable scenarios (no model.json)"
decisions:
  - "PD3 conformance is judged against the e-marker's header kind, not the kernel-resolved kind (upstream USBPDSOP.cableVDO; keeps a promoted cable's passive VDO valid)"
  - "A zero VID counts as corroborated only when the Cable VDO has no decode and no conformance warning (upstream cableVDOCorroborates)"
  - "Partner softening follows D-14 as written: a known, non-zero, non-power-brick partner VID; the partner does not have to identify as a cable"
  - "Proven by power needs an online UCSI supply; a VPD is never proven"
  - "Precedence epr_contradiction > proven > warned > noted > clean (research A5); proven keeps every flag listed"
  - "CLI: proven renders green, warned and EPR yellow, clean/noted/not_read plain; CLI JSON trust carries state, code (the cable_trust code) and flags"
  - "The CLI JSON properties array drops the legacy cable.trust.*, cable.decode_warning (and cable_vendor for a chip-maker VID) when a trust report exists, like the text views; Devices5 keeps them"
metrics:
  duration: "~14 min"
  completed: 2026-12-08
  tasks: 4
  files: 93
actuals:
  tokens: 31000
  tasks: 4
  commits: 5
plan_head_before: b4d595a86e1f018669306df5bafe5f3ec800b699
plan_head_after: 84242041266e9b013bf357966f5e7d061d9d9312
---

# Phase 5 Plan 04: Graded cable trust, PD3 conformance, e-marker silicon Summary

Every Type-C port with a cable now has one graded trust report from `src/trust.rs`. The CLI, the CLI JSON and Devices6 all render it. It carries a state (proven, clean, noted, warned, not_read), note and warning flags, the PD 3.x conformance checks, and the one warning-level `epr_contradiction` code. "Proven" appears only on a link at the cable's rated speed or a negotiated contract at its rated power. A chip maker's factory VID reads "e-marker chip by X".

## Tasks

| Task | Name | Commit | Key files |
|------|------|--------|-----------|
| 1 (tracer) | One grader to trust.state, flags, cable_trust verdict, CLI and JSON | b830392 | src/trust.rs, src/dbus/v6/trust.rs, src/output.rs, src/summary/*, src/verdict.rs, src/dbus/v6.rs, tests/golden/cable_not_read.* |
| 2 | PD3 conformance decode warnings, plug type, latency, EPR keys, epr_contradiction | f732332 | src/pd.rs, src/cable.rs, src/trust.rs, src/dbus/v6/cable.rs, tests/golden/{epr_with_20v_max,zero_vid_clean_cable}.* |
| 3 | E-marker silicon table, "e-marker chip by X" | 0b7682b | src/emarker_silicon.rs, src/cable.rs, src/trust.rs, src/output.rs, src/dbus/v6/cable.rs, tests/golden/emarker_silicon_cps.* |
| 4 | "proven" only on evidence | 66b09f0 | src/trust.rs, src/output.rs, tests/dbus_v6_interface.rs, tests/golden/cable_proven_by_contract.* |
| fix | rustdoc gate (doc link to the pub(crate) producer) | 8424204 | src/trust.rs |

Tracer feedback gate: the verify block is automated only and `human_verify_mode` is the default. After Task 1 I re-ran all three verify commands. They passed, and I went on to Tasks 2-4.

## What was built

- **Grader (D-14, D-15):**
  - No identity VDOs give `not_read` and no flags. A non-cable identity (VPD) gives no flags and `clean`.
  - `zero_vid` is a note when the Cable VDO is clean, or when a known, non-power-brick partner vouches for the cable. Otherwise it is a warning.
  - `0xFFFF` raises nothing. `vid_unknown` (warning, trust) fires when no vendor table and no silicon entry knows the VID.
  - `reserved_bits` is a trust warning. Every decode and conformance warning is a decode warning.
  - Wording says "known vendor". The words "registered" and "delivered" appear in no rendered output, and a unit test plus a golden grep guard this.
- **Conformance (LINK-04):**
  - Invalid VDO version, invalid termination, reserved latency and EPR with a 20 V maximum. These are pure, masked, total functions in `pd.rs`, ported from upstream.
  - They live in `CableInfo.conformance_warnings`, so the Devices5 `cable.decode_warning` value never changes.
  - Devices6 `cable.epr_capable` appears whenever a Cable VDO was decoded. `cable.plug_type` and `cable.latency_max_ns` come from PD 3.x VDOs only (the open-ended bucket 8 omits latency).
- **epr_contradiction (D-02):** severity warning, culprit cable, fact `cable_max_vbus_mv` 20000. Its state stays `warned` and it is never proven.
- **Silicon (D-16, LINK-06):**
  - Shows "e-marker chip by CPS" and publishes `cable.emarker_chip_vendor` instead of `cable.vendor`.
  - It never raises `vid_unknown`. It is no trust signal of its own.
- **Proven (D-15, LINK-05):** the cable is proven when either of these holds:
  - the data link is `fine` or `cable_limit` and the active rate is at or above the cable ceiling's tier;
  - the online supply's negotiated power is at least the cable's `max_watts * 1000`, and that figure is above 0.
  
  `cable_contradicts_active` never proves a cable. The facts are `proven_speed_mbps` or `proven_power_mw`, plus `cable_max_mbps`.
- **Verdict:** `PRODUCERS` gains `crate::trust::producer` and `FEATURES` gains `verdict:cable_trust`, with both exact-list tests updated. The facts follow spec 7.2: `clean` carries explicit zero counts and `not_read` carries no facts.
- **Devices5 untouched:**
  - `trust` and every new `CableInfo` field are `#[serde(skip)]`.
  - No `*.model.json` golden changed since f19f754.
  - `tests/dbus_interface.rs` is unedited and green.
  - `DeviceSummary.properties` still carries `cable.trust.*`, `cable.decode_warning` and `cable_vendor`.

## Golden diffs (reviewed)

- Task 1: all 19 cable goldens gain one "Cable trust" line per text view and a `trust` JSON object. In `reserved_values_cable`, `zero_vid_cable` and `zero_vid_clean_cable` the legacy flag bullets became flag lines.
- Task 2:
  - `reserved_latency` (latency bits 0): 16 fixtures that predate the latency field.
  - `invalid_termination` (active cable, termination 0): `active_usb4_cable`.
  - `zero_vid_cable`: the note became a warning, because the VDO is no longer clean.
  - `pd20_cable`, `pd20_cable_unknown_rev` and `vpd_identity` are unchanged.
- Task 3: the CLI JSON `properties` array dropped the legacy keys in `reserved_values_cable`, `zero_vid_cable` and `zero_vid_clean_cable`.
- Task 4: `gen2x2_over_gen2_cable` (20 Gbps), `tb3_cable_20g_link` and `tb_dock_joined_port` (40 Gbps), and `usb_cable_limit_gen1_cable` (5 Gbps, cable_limit) went from warned to proven, in green, with their flag kept.

## Tests

- `cargo test`: 530 passed, 0 failed
- `cargo test --no-default-features`: 321 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 585 passed, 0 failed
- Also green:
  - `cargo fmt --all --check`
  - `cargo clippy --all-targets [--all-features] -- -D warnings`
  - both rustdoc lines with `-D warnings`
  - `cargo +1.85 build --locked --all-features`
  - `scripts/dbus-smoke.sh` ("dbus-smoke: OK")
  - `git diff --quiet f19f754 -- tests/dbus_interface.rs`
  - no modified `*.model.json`
- New tests:
  - trust.rs: 16 tests (rules, producer per code, EPR, silicon, proven by link and by power, precedence, wording)
  - pd.rs: 8 tests (version, termination, EPR, latency, latency bucket, plug, totality, labels)
  - cable.rs: 3 tests
  - emarker_silicon.rs: 2 tests
  - v6/cable.rs: 2 tests
  - v6/trust.rs: rewritten on the grader, 5 tests
  - dbus_v6_interface `cable_trust_states_and_flags`, covering not_read, clean, noted, warned, epr_contradiction, CPS silicon, proven by contract and proven by link
  - 5 golden scenarios

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Conformance judged against the header kind, not the effective kind**
- **Found during:** Task 2.
- **Issue:** The plan said to use the effective `kind`. A cable that the kernel promotes to active still carries a passive-layout VDO. Judging that VDO by active rules raises a false `invalid_termination(0)`, as the `kernel_active_passive_vdo` fixture shows.
- **Fix:** Use `header_kind`. This matches upstream `USBPDSOP.cableVDO` and the existing `reserved_bits` guard.
- **Commit:** f732332

**2. [Rule 1 - Bug] CLI JSON contradicted its own trust object**
- **Found during:** Task 3. The acceptance check requires 0 `vid_unknown` in `emarker_silicon_cps.json`.
- **Issue:** The CLI JSON `properties` array still listed the Devices5 `cable.trust.vid_unknown` for the CPS cable, next to a `clean` trust object.
- **Fix:** When a trust report exists, the JSON array drops the same graded-elsewhere keys the text views drop. Devices5 and `model.json` keep them.
- **Changelog:** 05-05's entry should note this CLI JSON change.
- **Commit:** 0b7682b

**3. [Rule 2 - Missing] A "noted" golden**
- **Issue:** Task 2 turns `zero_vid_cable` (latency 0) into a warning. That left no golden for the note state. The fixture VDO cannot be changed without changing its `model.json`.
- **Fix:** Added `zero_vid_clean_cable`, a well-formed VDO with VID 0. I also corrected the `zero_vid_cable` doc comment.
- **Commit:** f732332

**4. [Rule 3 - Blocking] rustdoc gate**
- **Issue:** A public module doc linked to the `pub(crate)` producer.
- **Fix:** Removed the link.
- **Commit:** 8424204

### Notes

- `TrustFlag` carries an extra field: `warning: Option<CableDecodeWarning>`, the raw value behind a decode flag. The report carries `vendor_id`. Both let the flag sentences stand on their own.
- Tokens: `trust.rs` has `wire_token()` on each enum. `v6/trust.rs` keeps its own explicit matches to tables 4.29-4.32, with a test that the two agree.
- Existing Devices6 tests whose VDOs left latency at 0 were updated. Golden mirrors gained `reserved_latency`. Fixtures that do not mirror a golden gained a 1 m latency.
- TDD tasks 2-4: I wrote the tests in the same edit as the code, so a separate RED commit was not kept.
- `builtin_vendor_name` is the built-in table. Plan 05-05 passes the usb.ids lookup (planned, not a stub).

## Inferred decisions

- Proven by power requires `power_supply.online`, the same gate as the `pd_contract` property.
- A power proof still reports `cable_max_mbps` when the data link knows the cable ceiling.
- CLI wording:
  - "Cable trust: clean, no flags"
  - "noted"
  - "warned"
  - "e-marker not read, no flags possible"
  - "the EPR claim contradicts the 20 V maximum"
  - "proven, negotiated {rate or W} over this cable meets its rating"
  - Flag lines read "note: …" or "warning: …".
- CLI JSON `trust` has `state`, `code`, `flags` (absent when `not_read`), `provenSpeedMbps`, `provenPowerMW` and `cableMaxMbps`.
- CHANGELOG is left to plan 05-05, which owns the Phase 5 entry. That entry should cover:
  - the public `TrustReport` API;
  - the new `CableDecodeWarning` variants;
  - the new `CableInfo` fields;
  - the CLI JSON `properties` change.

## Known Stubs

None.

## Threat Flags

None. The surface stays within T-05-15..T-05-19: no new IO, no network, and no new trust boundary.

## Pending human UAT

- Hardware: e-marked cables on real ports. Each should show its expected state:
  - a well-formed branded cable reads clean, or proven once a link or contract meets its rating;
  - a blank-VID cable reads noted;
  - a cable whose e-marker is not woken (3 A, no TB) reads not_read;
  - Devices6 `trust.state` and the `cable_trust` verdict match the CLI.
- Hardware: real e-marker latency, VDO version and termination fields. Confirm genuine cables do not raise `reserved_latency` or `invalid_*`. Every pre-existing synthetic fixture had latency 0.
- Hardware: a cable whose e-marker still carries a CPS, VIA, Injoinic, Hynetek or Cypress factory VID reads "e-marker chip by X" and has no unknown-vendor warning.
- Hardware: a 100 W (20 V 5 A) or 240 W EPR contract through a matching cable reads proven, with "negotiated" wording.

## Self-Check: PASSED

- Files: src/trust.rs, src/emarker_silicon.rs and all 20 new golden files are present.
- Commits b830392, f732332, 0b7682b, 66b09f0 and 8424204 are ancestors of HEAD.
