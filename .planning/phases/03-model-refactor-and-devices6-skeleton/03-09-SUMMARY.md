---
phase: 03-model-refactor-and-devices6-skeleton
plan: 09
subsystem: dbus
tags: [rust, zbus, devices6, sections, topology, hub-depth, trust]

requires:
  - phase: 03-05
    provides: "Topology with hub_depth, parent_id, usb_for_typec, typec_port_for_usb"
  - phase: 03-07
    provides: "FIX-11 hub attribution on DataRateAssessment (culprit hub, limiting_hub_id)"
  - phase: 03-08
    provides: "Devices6Iface, Entry, SectionMap, ov, SECTION_BUILDERS, FEATURES, identity and verdicts sections"
provides:
  - "Devices6 sections link, topology, power, typec, cable, trust, kernel (one file and one SECTION_BUILDERS line each)"
  - "topology.hub_depth_raw / hub_depth_external / parent_id / typec_port_id / usb_device_id on the wire"
  - "trust.flags aa{sv} carrying the existing cable flags"
  - "put() and dict_list() helpers in src/dbus/v6.rs"
  - "Final Phase 3 FEATURES list (12 names)"
affects: [03-10, 04, 05, 06, 07, 08, 09]

actuals:
  tokens: 23142
  tasks: 3
  commits: 3
plan_head_before: e5136f765b5768b37e52e718cb34009613f1379d
plan_head_after: f024100578fc7d65a5d612e1850c5e0b2e71fcdc

tech-stack:
  added: []
  patterns:
    - "Each section file owns its table-4 token fns as explicit matches; unmapped values return None (no key)"
    - "aa{sv} list values built with dict_list(Vec<SectionMap>); an empty list is a real value"
    - "Context-derived keys (hub depth, parent_id, joins, usb4_active) read ctx.topology and are absent without it"

key-files:
  created:
    - src/dbus/v6/link.rs
    - src/dbus/v6/topology.rs
    - src/dbus/v6/power.rs
    - src/dbus/v6/typec.rs
    - src/dbus/v6/cable.rs
    - src/dbus/v6/trust.rs
    - src/dbus/v6/kernel.rs
  modified:
    - src/dbus/v6.rs
    - tests/dbus_v6_interface.rs

key-decisions:
  - "03-09: an unmapped kernel string or enum value publishes no key (plan rule), while spec section 4 tables say `unknown`; 03-08's identity.device_subclass and identity.mount still publish `unknown` for unmapped values, so 03-10 should reconcile one way (inferred)"
  - "03-09: power.requested_mw comes only from the UCSI operating point (voltage_now x current_now) on a sinking port; the Devices5 power_in_mw fallback to the PDO estimate is not published as a request (inferred, spec row says UCSI RDO, never measured)"
  - "03-09: typec.dp_advertised / tb_advertised are true whenever the partner offers the SVID, entered or not (spec row text); Devices5 transport.*_advertised meant advertised-but-not-entered (inferred)"
  - "03-09: typec.partner_ufp_type maps ProductType::PassiveCable to `psd` and ActiveCable to `other` on a partner, because the ID Header decoder shares one UFP table between SOP and SOP' (SOP type 3 is PSD, 4 reserved) (inferred)"
  - "03-09: cable.vendor_id and cable.product_id are published whenever the identity VDOs were read, including 0: the e-marker declared it (inferred)"
  - "03-09: kernel.quirks is on every USB entry, an empty list when no quirk applies (spec row, inferred there)"
  - "03-09: trust flag order is zero_vid, vid_unknown, reserved_bits, then decode warnings in field order (speed, current)"

patterns-established:
  - "Section builder returns Some((name, map)) even when the map is empty; build_entry drops empty maps, so builders never special-case emptiness"

requirements-completed: [WIRE-04, MODEL-06, MODEL-01]

coverage:
  - id: D1
    description: "link and topology sections with hub depth, parent_id and the Type-C joins; no via key"
    requirement: MODEL-06
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs::hub_fixture_topology_carries_hub_depth_parent_and_occupancy, hub_fixture_link_section_compares_negotiated_and_capable, typec_join_publishes_typec_port_id_and_usb_device_id, no_entry_carries_a_topology_via_key"
        status: pass
      - kind: unit
        ref: "dbus::v6::link::tests (4), dbus::v6::topology::tests (4)"
        status: pass
    human_judgment: false
  - id: D2
    description: "FIX-11 hub culprit on the wire: data_rate culprit hub, facts.limiting_hub_id usb:2-1"
    requirement: WIRE-04
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs::hub_culprit_is_visible_on_devices6"
        status: pass
    human_judgment: false
  - id: D3
    description: "power section with pdos aa{sv} (one active PDO) and typec section with tokens, known-false flags, altmodes and Billboard keys"
    requirement: WIRE-04
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs::epr_charger_power_section_carries_the_contract_and_pdos, epr_charger_typec_section_is_tokens_and_known_false_flags, empty_port_has_no_power_section_and_no_altmodes, billboard_device_carries_billboard_keys_and_plain_devices_no_typec"
        status: pass
      - kind: unit
        ref: "dbus::v6::power::tests (4), dbus::v6::typec::tests (5)"
        status: pass
    human_judgment: false
  - id: D4
    description: "cable, trust (flags graded per D-21) and kernel sections; Features equals the 12 names"
    requirement: WIRE-04
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs::zero_vid_cable_is_a_trust_note, reserved_values_cable_raises_decode_warnings, reserved_bits_are_a_trust_warning, clean_emarked_cable_publishes_its_claims_and_an_empty_flag_list, vpd_identity_and_a_port_without_cable_vdos, kernel_quirks_are_tokens_and_every_usb_entry_carries_the_list, features_lists_exactly_the_populated_sections_and_families"
        status: pass
      - kind: unit
        ref: "dbus::v6::cable::tests (5), dbus::v6::trust::tests (5), dbus::v6::kernel::tests (3), dbus::v6::tests::features_list_the_phase_3_sections_and_families"
        status: pass
    human_judgment: false
  - id: D5
    description: "Devices5 untouched and zero golden diff"
    requirement: WIRE-04
    verification:
      - kind: integration
        ref: "cargo test (golden suite green, no tests/golden change); tests/dbus_interface.rs unchanged since 4b4c409"
        status: pass
    human_judgment: false

duration: 20min
completed: 2026-12-07
status: complete
---

# Phase 3 Plan 09: Devices6 data sections Summary

**Devices6 entries now carry every Phase 3 key of spec section 5 except `topology.via`: `link`, `topology` (hub depth, `parent_id`, and the `typec_port_id` / `usb_device_id` joins), `power` (with the PDO list), `typec` (with altmodes and Billboard facts), `cable`, `trust` (the existing flags as graded `trust.flags`) and `kernel`. Each section is one file with its own explicit token matches, and `Features` lists exactly what is populated.**

## Performance

- **Duration:** about 20 min of execution (23:07 to 23:27 UTC), after context reading
- **Completed:** 2026-12-07
- **Tasks:** 3
- **Files modified:** 9 (7 created, 2 modified)

## As shipped (for 03-10 and the CHANGELOG)

### SECTION_BUILDERS (final Phase 3 order)

| Position | Builder | Section | Entries |
|---|---|---|---|
| 1 | `identity::identity` | `identity` | all |
| 2 | `link::link` | `link` | USB devices and hubs |
| 3 | `topology::topology` | `topology` | USB entries; Type-C ports with a USB join |
| 4 | `power::power` | `power` | Type-C ports with a role or contract; USB entries with `bmAttributes` or `bMaxPower` |
| 5 | `typec::typec` | `typec` | Type-C ports; USB entries with a Billboard capability |
| 6 | `cable::cable` | `cable` | Type-C ports with a cable |
| 7 | `trust::trust` | `trust` | Type-C ports whose cable identity VDOs were read |
| 8 | `kernel::kernel` | `kernel` | USB devices and hubs |
| last (not a registry entry) | `verdicts::verdicts_section` | `verdicts` | entries with a verdict |

### FEATURES

`identity`, `link`, `topology`, `power`, `typec`, `cable`, `trust`, `kernel`, `verdicts`, `verdict:charging`, `verdict:data_rate`, `verdict:hub_power`.

### Keys per section

- **link:** `speed_mbps`, `usb_version`, `capable_speed_mbps`, `capable_gen` (4.22), `capable_rx_lanes`, `capable_tx_lanes`, `functional_floor_mbps`, `bos_suppressed` (every USB entry, known `false` published).
- **topology:** `parent_id`, `hub_depth_raw`, `hub_depth_external`, `typec_port_id`, `port_id`, `peer_port_id`, `peer_port_state` (4.13), `connect_type` (4.12), `hub_ports_total`, `hub_ports_used`, `hub_power_budget_ma`, `hub_power_committed_ma`; on Type-C ports `usb_device_id`.
- **power:** `role` (4.5), `requested_mw`, `sourcing_mw`, `contract_mw`, `contract_mv`, `requested_ma`, `charger_max_mw`, `pdos[]` (`index`, `kind` 4.6, `voltage_mv`, `max_voltage_mv` (not for fixed), `current_ma`, `power_mw`, `active`); on USB entries `source` (4.14), `declared_max_ma`.
- **typec:** `port_number`, `data_role` (4.15), `power_role`, `port_type` (4.16), `power_op_mode` (4.17), `orientation` (4.18), `pd_revision`, `dp_active`, `dp_advertised`, `tb_active`, `tb_advertised`, `usb4_active`, `altmodes[]` (`svid`, `mode`, `active`), `partner_ufp_type`, `partner_dfp_type` (4.25); on USB entries `billboard_altmodes[]` (`svid`, `mode`, `state` 4.19), `billboard_state`, `billboard_failures` (4.20).
- **cable:** `speed` (4.10), `speed_mbps`, `current` (4.11), `max_current_ma`, `max_power_mw`, `max_vbus_mv`, `type` (4.9), `vendor`, `vendor_id`, `product_id`, `emarker_read`, `vpd`.
- **trust:** `flags[]` (`code` 4.30, `severity` 4.31, `kind` 4.32).
- **kernel:** `quirks` (4.24).

### Trust flag grading

| Code | Severity | Kind |
|---|---|---|
| `zero_vid` | `note` | `trust` |
| `vid_unknown` | `warning` | `trust` |
| `reserved_bits` | `warning` | `trust` |
| `reserved_speed` | `warning` | `decode` |
| `reserved_current` | `warning` | `decode` |

### Phase 3 spec rows not filled from existing data

- `topology.via`: moved to Phase 5 by D-21 (no `tb:` or `drm:` entry exists to point at).
- No other Phase 3 row is missing. Rows whose value can never occur with today's model: `typec.partner_ufp_type` `ama`/`vpd` on SOP are deprecated or reserved but still mapped; `link.*` keys never appear on Type-C port entries because their summaries carry no link facts (the joined USB entry does).

### Wire semantics to record in the CHANGELOG

- `power.requested_mw` is only the UCSI operating point; Devices5 `power_in_mw` fell back to the PDO estimate.
- `typec.dp_advertised` / `tb_advertised` mean "offered", entered or not; Devices5 `transport.*_advertised` meant "offered but not entered".
- `typec.usb4_active` is the same system-wide signal as Devices5 `transport.usb4` (a USB4 host and device router both present, partner attached).
- `cable.vendor_id` / `cable.product_id` are published as declared, `0` included.

## Task Commits

1. **Task 1 (tracer): link and topology sections with hub depth and joins** - `8a2becd` (feat)
2. **Task 2: power and typec sections** - `3ce56a6` (feat)
3. **Task 3: cable, trust and kernel sections, final Features** - `f024100` (feat)

## Files Created/Modified

- `src/dbus/v6/link.rs` - link builder, `capable_gen_token` (4.22)
- `src/dbus/v6/topology.rs` - topology builder, `connect_type_token` (4.12), `peer_port_state_token` (4.13)
- `src/dbus/v6/power.rs` - power builder, `pdos` list, tokens 4.5, 4.6, 4.14
- `src/dbus/v6/typec.rs` - typec builder, altmodes and Billboard lists, tokens 4.15-4.20, 4.25
- `src/dbus/v6/cable.rs` - cable builder, `cable_identity`, tokens 4.9-4.11
- `src/dbus/v6/trust.rs` - trust builder with graded flags (4.30-4.32)
- `src/dbus/v6/kernel.rs` - kernel builder, `quirk_token` (4.24)
- `src/dbus/v6.rs` - `put`, `dict_list`, seven registry lines, final `FEATURES`, Features unit test
- `tests/dbus_v6_interface.rs` - 16 new integration tests (26 total)

## Decisions Made

See frontmatter `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Acceptance guard] Negative assertions tripped the `"via"` / `"sources"` greps**
- **Found during:** Task 3 acceptance checks
- **Issue:** the Task 1 unit test asserted `!map.contains_key("via")` and the Task 3 Features test asserted `!FEATURES.contains(&"sources")`, so the literal-string guards on `topology.rs` and `v6.rs` failed even though neither key is published.
- **Fix:** removed both literals; the integration test `no_entry_carries_a_topology_via_key` and the exact `FEATURES` equality still cover them.
- **Files modified:** src/dbus/v6/topology.rs (outside Task 3's file list), src/dbus/v6.rs
- **Commit:** f024100

**2. [Ordering] `dict_list` landed with Task 2**
- Written in Task 1, but nothing used it until the `pdos` list, and clippy `-D warnings` rejects dead code, so it moved to the Task 2 commit.

**3. [Spec/plan conflict, flagged] Unmapped values publish no key**
- The plan's must-have says unmapped values publish no key; spec section 4 says the daemon publishes `unknown`. The new sections follow the plan. 03-08's `identity` publishes `unknown` for an unmapped subclass or mount, so the interface is inconsistent until 03-10 picks one rule. PDO `kind` keeps the table's own `unknown` row for `PdoType::Unknown`, because that key is never absent.

**4. [Test placement] Features checked against the const**
- The `Features` property getter is async and needs an object server; the integration test asserts the `FEATURES` const it returns and that every section on every hub-fixture entry is listed.

**Total deviations:** 4 (1 guard fix, 1 ordering, 1 flagged conflict, 1 placement). **Impact:** none on Devices5 or the goldens.

## Issues Encountered

- `power.role` is absent on an empty Type-C port: the summary returns before computing a role when nothing is attached, so an empty port has no `power` section at all. This matches "no keys it cannot know".
- The plan's behavior list calls for the Billboard test on "a USB device"; the fixture puts the Billboard BOS on the hub entry (`usb:2-1`), which exercises the same USB-and-hub path.

## TDD Gate Compliance

- All three tasks are `tdd="true"` inside a `type: execute` plan that prescribes one commit per task, so behavior tests landed with the implementation in that commit (same as 03-05 to 03-08).
- Tracer gate (Task 1, automated-only verify, `end-of-phase`): `--lib dbus::v6::` (19 passed) and `--test dbus_v6_interface` (15 passed, at least 10 required) re-ran green before Task 2 started.

## Verification

- Task 1: `--lib dbus::v6::` 19 passed; `dbus_v6_interface` 15 passed (at least 10 required).
- Task 2: `--lib dbus::v6::` 28 passed; `dbus_v6_interface` 19 passed (at least 13 required).
- Task 3: `--lib dbus::v6::` 42 passed; `dbus_v6_interface` 26 passed (at least 18 required).
- Full suites: `cargo test` 432 passed, `cargo test --no-default-features` 256 passed, `cargo test --no-default-features --features dbus` 490 passed, 0 failed.
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` clean.
- Acceptance greps all met; `tests/dbus_interface.rs` unchanged since 4b4c409; no 03-09 commit touches `tests/golden`.

## Threat Surface

- T-03-18 mitigated: `zero_vid` is a `note`; no `trust` section without read VDOs; unit and integration tests pin each flag's code, severity and kind.
- T-03-19 mitigated: every enum and kernel string goes through an explicit `match`; unmapped values publish no key (tests per table); quirk names outside the table are dropped, never sent raw.
- T-03-SC: Cargo.toml and Cargo.lock untouched.
- List lengths stay kernel-bounded (PDOs, partner altmodes, Billboard modes from a one-byte count, five possible flags, 32 quirk bits). No new surface beyond the plan's threat model.

## Next Phase Readiness

Ready for 03-10 (smoke, docs, gate). Its CHANGELOG entry can take the section tables above; it should also settle the unmapped-value rule (key absent vs `unknown`) across `identity` and the new sections.

## Self-Check: PASSED

- FOUND: src/dbus/v6/link.rs, topology.rs, power.rs, typec.rs, cable.rs, trust.rs, kernel.rs
- FOUND: 8a2becd, 3ce56a6, f024100 (ancestors of HEAD)
