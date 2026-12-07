---
phase: 03-model-refactor-and-devices6-skeleton
plan: 10
subsystem: dbus
tags: [rust, zbus, devices6, smoke-test, docs, release-gate]

requires:
  - phase: 03-08
    provides: "Devices6 interface, Generation, NoSuchDevice error, both Refresh behaviors"
  - phase: 03-09
    provides: "Final Devices6 sections and FEATURES; the flagged unmapped-value inconsistency"
provides:
  - "Spec section 4 rule applied in every Devices6 section: unmapped enum value publishes `unknown`, absent fact publishes no key"
  - "scripts/dbus-smoke.sh: live-bus proof of both interfaces (WIRE-04, ROADMAP criterion 4)"
  - "CHANGELOG [Unreleased], README, AGENTS.md and src/dbus/mod.rs describe Phase 3 as shipped; Devices5 documented as deprecated (D-22)"
  - "Green nine-command release gate for the phase"
  - "File-touch map for Phases 4-8 (this file)"
affects: [04, 05, 06, 07, 08, 09]

actuals:
  tokens: 12509
  tasks: 3
  commits: 3
plan_head_before: d726c6dd23f8cc9401808b4cd53ba83f12bb7c28
plan_head_after: 91cda468778c4d6603efe6e35ba00d5741d73cfa

tech-stack:
  added: []
  patterns:
    - "Token fns: empty or kernel-`unknown` input -> None (no key); any other unmapped value -> Some(\"unknown\"); never the raw string"
    - "Local live-bus smoke: self re-exec under dbus-run-session, bounded gdbus polls, trap-killed daemon"

key-files:
  created:
    - scripts/dbus-smoke.sh
  modified:
    - src/dbus/v6/topology.rs
    - src/dbus/v6/link.rs
    - src/dbus/v6/typec.rs
    - src/dbus/v6/kernel.rs
    - src/dbus/v6/power.rs
    - src/dbus/mod.rs
    - CHANGELOG.md
    - README.md
    - AGENTS.md

key-decisions:
  - "03-10: unmapped enum values publish `unknown` in every Devices6 section (spec section 4 over the 03-09 plan rule, orchestrator decision); empty kernel attributes, the kernel's own `unknown` connect type and orientation, undefined partner product types and PowerRole::Unknown stay absent (inferred: absent facts, not unmapped values)"
  - "03-10: kernel.quirks maps a name outside table 4.24 to `unknown` instead of dropping it (quirk_token returns String) (inferred)"
  - "03-10: the smoke script asserts shapes and error names only; it cannot observe Devices6 signal delivery because the daemon reads the host's real /sys and nothing changes during the run (inferred; left as pending UAT)"
  - "03-10: README and CHANGELOG give no Devices5 removal date; 'until a removal release is announced' (the date is a Phase 2 item awaiting the user) (inferred)"

patterns-established:
  - "New Devices6 work follows the AGENTS.md 'Adding a Devices6 section or verdict family' recipe"

requirements-completed: [WIRE-04, MODEL-01, MODEL-02, MODEL-03, MODEL-04, MODEL-05, MODEL-06, FIX-11]

coverage:
  - id: D1
    description: "Both interfaces on a live private bus; Generation >= 1; both ListDevices; GetDevice NoSuchDevice"
    requirement: WIRE-04
    verification:
      - kind: e2e
        ref: "scripts/dbus-smoke.sh -> dbus-smoke: OK (Devices5 + Devices6 served, Generation 1)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Unmapped Devices6 enum values publish unknown; absent facts publish no key"
    requirement: WIRE-04
    verification:
      - kind: unit
        ref: "dbus::v6::typec::tests::unmapped_kernel_values_publish_unknown_and_empty_ones_no_key, tokens_follow_tables_4_15_to_4_20_and_4_25; dbus::v6::topology::tests::tokens_follow_tables_4_12_and_4_13; dbus::v6::link::tests::capable_gen_tokens_follow_table_4_22; dbus::v6::kernel::tests::every_known_bit_has_a_token_and_unmapped_names_are_unknown"
        status: pass
    human_judgment: false
  - id: D3
    description: "Docs describe Phase 3; Devices5 deprecated in docs only; no stale single-file paths"
    requirement: MODEL-04
    verification:
      - kind: other
        ref: "Task 2 acceptance greps (13 of 13 met); RUSTDOCFLAGS=-D warnings cargo doc --no-deps [--all-features] clean"
        status: pass
    human_judgment: false
  - id: D4
    description: "Release gate green; tests/dbus_interface.rs unedited since 4b4c409; Cargo.toml/Cargo.lock unchanged"
    requirement: MODEL-01
    verification:
      - kind: other
        ref: "nine gate commands, exit 0, no warning lines in raw output"
        status: pass
    human_judgment: false
  - id: D5
    description: "FIX-11 and hub depth on real hardware"
    requirement: FIX-11
    verification:
      - kind: manual
        ref: "pending human UAT (see below)"
        status: pending
    human_judgment: true

duration: 6min
completed: 2026-12-07
status: complete
---

# Phase 3 Plan 10: Live-bus smoke, Phase 3 docs and release gate Summary

**`scripts/dbus-smoke.sh` proves on a private live bus that `usbeehived` serves `org.usbeehive.Devices5` and `org.usbeehive.Devices6` side by side (Generation 1, both `ListDevices`, `GetDevice` failing with `org.usbeehive.Error.NoSuchDevice`). Every Devices6 section now publishes `unknown` for an unmapped enum value as the spec requires. CHANGELOG, README, AGENTS.md and the dbus module docs describe Phase 3 and mark Devices5 deprecated in docs only. The nine-command release gate passes.**

## Performance

- **Duration:** about 6 min of execution (23:29 to 23:35 UTC), after context reading
- **Completed:** 2026-12-07
- **Tasks:** 3 (plus the orchestrator's pre-task fix)
- **Files modified:** 10 (1 created, 9 modified)

## Task Commits

0. **Orchestrator decision 1: publish `unknown` for unmapped Devices6 enum values** - `86dcf5d` (fix)
1. **Task 1 (tracer): live-bus smoke of both interfaces** - `c531079` (test)
2. **Task 2: CHANGELOG, README, AGENTS.md and dbus module docs** - `91cda46` (docs)
3. **Task 3: full release gate** - no commit (every gate passed first time, nothing to fix)

## Gate results (final tree, HEAD 91cda46)

| # | Command | Result |
|---|---|---|
| 1 | `cargo fmt --all --check` | pass |
| 2 | `cargo clippy --all-targets -- -D warnings` | pass, 0 warning lines |
| 3 | `cargo clippy --all-targets --all-features -- -D warnings` | pass, 0 warning lines |
| 4 | `cargo test` | 432 passed, 0 failed, 0 ignored |
| 5 | `cargo test --no-default-features` | 256 passed, 0 failed, 0 ignored |
| 6 | `cargo test --no-default-features --features dbus` | 491 passed, 0 failed, 0 ignored (490 after 03-09, plus the new unmapped-value test) |
| 7 | `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | pass, 0 warning lines |
| 8 | `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` | pass, 0 warning lines |
| 9 | `cargo +1.85 build --locked --all-features` | pass |
| - | `scripts/dbus-smoke.sh` | `dbus-smoke: OK (Devices5 + Devices6 served, Generation 1)`, run twice (Task 1 and after the gate) |

All runs used `rtk bypass` with raw output checked for `warning:` / `error:` lines. Guards: `git diff --quiet 4b4c409 -- tests/dbus_interface.rs` holds (exit 0); `Cargo.toml` and `Cargo.lock` unchanged since 4b4c409; no 03-10 commit touches `tests/golden`; `.planning/state.json`, `yogi-*.json` and `.planning/quick/20260509-rename-to-usbeehive/` are still untracked.

## Unmapped-value rule (orchestrator decision 1)

Spec section 4: every token table ends in an `unknown` row, published when the daemon has a value it cannot map. 03-08's `identity` already did this; 03-09's sections left the key out. After `86dcf5d`:

| Function | Absent (no key) | Unmapped -> `unknown` |
|---|---|---|
| `topology::connect_type_token` (4.12) | `""`, kernel `unknown` | any other string |
| `topology::peer_port_state_token` (4.13) | `""` | any other string |
| `link::capable_gen_token` (4.22) | `""` (no SSP capability gives no label at all) | e.g. `Gen 2x4` |
| `typec::data_role_token`, `power_role_token`, `port_type_token`, `power_op_mode_token` (4.15-4.17) | `""` | any other string |
| `typec::orientation_token` (4.18) | `""`, kernel `unknown` | any other string |
| `typec::billboard_failure_token` (4.20) | never absent | any other reason |
| `typec::partner_ufp_type_token` / `partner_dfp_type_token` (4.25) | `Undefined` | a DFP-only type in the UFP field, a UFP-only type in the DFP field, a future variant |
| `kernel::quirk_token` (4.24) | never absent | a name that is neither known nor `bit<N>` with N < 32 |
| `power::power_role_token` (4.5) | `PowerRole::Unknown` (no PD information: an absent fact; publishing it would give empty ports a `power` section) | none, every variant is mapped |

Cable tokens (4.9-4.11), PDO kind (4.6), power source (4.14) and Billboard state (4.19) were already total. Devices5 and the goldens are untouched by this (Devices6 only).

## File-touch map for Phases 4-8 (from the code as shipped)

The shared seams and where each lives:

| Seam | File | Shape of a phase's edit |
|---|---|---|
| Devices6 section registry | `src/dbus/v6.rs` `SECTION_BUILDERS` | one line per new section |
| Devices6 feature list | `src/dbus/v6.rs` `FEATURES` | one name per section, one `verdict:<family>` per family |
| Verdict producers | `src/verdict.rs` `PRODUCERS` | one fn plus one table entry; the `Family` variant and its "No producer yet" doc line already exist (edit the doc line) |
| Build context | `src/summary/context.rs` `BuildContext` (`#[non_exhaustive]`) | one field (plus a `with_*` setter); filled in `src/sysfs/manager.rs` `build_summaries` |
| Summary builders | `src/summary/usb.rs` `from_usb_device_in`, `src/summary/typec.rs` `from_typec_port_in` | one call that reads the new context field / adds properties |
| Whole-snapshot index | `src/topology.rs` `Topology` | a new join or index section |
| Daemon uevent subsystems | `src/bin/usbeehived.rs` `DAEMON_SUBSYSTEMS` | one entry |
| Signal planning | `src/dbus/emit.rs` (`plan_v6`) | Phase 8 only |
| Diff | `src/sysfs/manager.rs` `SnapshotDiff` | Phase 8 (reconnect pairing); new verdict families need no diff edit |
| CLI rendering | `src/output.rs` label table | one label per new property |
| Docs | `CHANGELOG.md`, `README.md`, `AGENTS.md` | every phase |

Per phase:

| Phase | Owned new files (no conflict risk) | One-line or small touches in shared files |
|---|---|---|
| 4 Battery-aware charging (CHG-01..05) | `src/battery.rs` (model), `src/sysfs/battery.rs` (power-supply reader by `type`/`scope`), `src/dbus/v6/battery.rs` (if a section), a VID/PID rating table file (CHG-05), battery fixtures/goldens | `verdict.rs`: extend the existing `charging` producer with the CHG-02/CHG-05 codes (no new family); `context.rs`: battery-state field; `summary/typec.rs`: one call; `sysfs/manager.rs`: read batteries into the snapshot and context, plus the 5 s on-battery hold (CHG-03); `v6.rs`: `SECTION_BUILDERS` + `FEATURES`; `usbeehived.rs`: `power_supply` in `DAEMON_SUBSYSTEMS`; `src/diagnostic.rs`: charging classifier (Phase 4 alone) |
| 5 Thunderbolt link, data-link verdict, cable trust (LINK-01..08) | `src/sysfs/thunderbolt.rs` and `src/thunderbolt.rs` (exist, extend), `src/datalink.rs` (verdict inputs), `src/usbids.rs` (system `usb.ids` reader, LINK-07), fingerprints reader, `src/dbus/v6/thunderbolt.rs` (`tb:` entries) | `verdict.rs`: `data_link` and `cable_trust` producers (two `PRODUCERS` lines); `topology.rs`: Thunderbolt router tree, `topology.via`, `tb_route`/`tb_depth` keys (route parsing already there); `context.rs`: `usb.ids` handle / TB index; `summary/typec.rs` + `summary/usb.rs`: one call each; `v6.rs`: `SECTION_BUILDERS` + `FEATURES` (and `sources`); `v6/topology.rs`, `v6/cable.rs`, `v6/trust.rs`: Phase 5 keys (owned by 5 in practice); `usbeehived.rs`: `thunderbolt` subsystem; `src/vendor.rs`: fallback only |
| 6 Network adapters (NET-01..02) | `src/net.rs`, `src/sysfs/net.rs`, optional `ethtool` probe module, `src/dbus/v6/network.rs` | `verdict.rs`: `network` producer; `context.rs`: net index by USB parent; `summary/usb.rs`: one call; `v6.rs`: two lines; `usbeehived.rs`: `net` subsystem; `Cargo.toml`: `ethtool` feature (Phase 6 alone) |
| 7 Display and DP lanes (LINK-09, DISP-01..03) | `src/edid/` (pure parsers), `src/display.rs`, `src/sysfs/drm.rs`, optional `drm` feature module, `src/dbus/v6/display.rs`, `THIRD_PARTY_NOTICES` | `verdict.rs`: `display` producer; `context.rs`: DRM connector index; `topology.rs`: DRM-to-Type-C join; `summary/typec.rs`: one call; `v6/typec.rs`: `dp_lanes`, `dp_pin_assignment`; `v6.rs`: two lines; `usbeehived.rs`: `drm` subsystem; `Cargo.toml`: `drm` feature |
| 8 Live events (LIVE-01..02) | reconnect/settle logic (e.g. `src/dbus/group.rs`), `src/sysfs/` fault counters | `src/dbus/emit.rs` (`plan_v6` grouping rooted at the dock, `reconnected`); `src/sysfs/manager.rs` (`SnapshotDiff` pairing); `verdict.rs`: `fault` producer; `v6/kernel.rs`: `over_current_count`, `reenumeration_count`; `usbeehived.rs`: debounce 500 ms -> about 1.5 s (`DAEMON_DEBOUNCE`) |

Merge hot spots (files two or more of Phases 4-8 edit):

| File | Phases | Conflict type |
|---|---|---|
| `src/verdict.rs` (`PRODUCERS`, `Family` docs) | 4, 5, 6, 7, 8 | adjacent one-line appends; trivial, but every phase touches it |
| `src/dbus/v6.rs` (`SECTION_BUILDERS`, `FEATURES`, the Features unit test's exact list) | 4, 5, 6, 7 (8 if it adds a feature name) | adjacent appends plus the exact-equality test in `dbus::v6::tests` and `tests/dbus_v6_interface.rs` |
| `src/summary/context.rs` (`BuildContext` fields) | 4, 5, 6, 7 | adjacent field appends |
| `src/sysfs/manager.rs` (`build_summaries`, snapshot reads, `SnapshotDiff`) | 4, 5, 6, 7, 8 | the largest risk: several phases add reads to the same function |
| `src/bin/usbeehived.rs` (`DAEMON_SUBSYSTEMS`, debounce) | 4, 5, 6, 7, 8 | one-line appends; Phase 8 also changes the debounce |
| `src/summary/typec.rs` / `src/summary/usb.rs` | 4, 5, 7 / 5, 6 | one call each |
| `src/topology.rs` | 5, 7 | different sections (TB tree vs DRM join) |
| `src/dbus/v6/typec.rs` | 5 (`usb4` via TB), 7 (`dp_lanes`) | different keys |
| `src/dbus/v6/kernel.rs` | 8 (fault counters); 5 does not touch it | low |
| `src/output.rs` labels, `CHANGELOG.md`, `README.md`, `AGENTS.md`, `tests/golden/` | all | text appends; goldens regenerate per phase |
| `Cargo.toml` features | 6 (`ethtool`), 7 (`drm`) | adjacent feature lines |

Recommended merge order: 4 first (smallest shared footprint, extends an existing family), then 5 (largest: topology, two families, `usb.ids`; Phase 8's dock grouping prefers its `tb:` ids), then 6 and 7 in either order (disjoint data sources; both touch `v6.rs`, `verdict.rs`, `context.rs`, `manager.rs`, `Cargo.toml`), then 8 last (it rewrites signal planning and the debounce every other phase's daemon behavior relies on). Parallel phases should each rebase their `SECTION_BUILDERS` / `FEATURES` / `PRODUCERS` / `BuildContext` / `DAEMON_SUBSYSTEMS` lines and the exact Features test lists at merge time; the rest of each phase lives in owned files.

## Inferred decisions across Phase 3 (all ten plans)

- 03-01: no `pub(super)` helper and no `test_util` module: the USB and Type-C halves share no private helper or fixture.
- 03-02: the Devices5 introspection pin includes the doc comments zbus renders, so editing a Devices5 member doc comment changes wire-visible XML.
- 03-02: `send_signals` returns early on an empty plan (log-only difference).
- 03-02: `CapabilityDegraded` / `DataRateDegraded` text comes from the same snapshot as the diff (one lock).
- 03-03: `parse_bracketed` returns `None` for zero, two, empty or nested selections; options keep every token in file order.
- 03-03: `read_port_view` reads each link once and names it with `link_target_name` (no double read, no hotplug race).
- 03-04: `WatchConfig::default()` is usb + typec, 500 ms, 5 s; a due timer is absorbed by a Hotplug refresh firing at the same time.
- 03-04: the callback's returned wake replaces earlier requests; `run_loop`'s wrapper always returns `None`.
- 03-04: a due timer with an event pending but not yet due fires `Timer`; the burst still refreshes at its own deadline.
- 03-04: poll timeout rounds up to the next millisecond.
- 03-05: `BuildContext` is `#[non_exhaustive]` with `with_topology`.
- 03-05: `hub_chain` is root side first; a `usb<N>` parent ends it; any other missing parent leaves hub depth unpublished; hubs carry hub depth too.
- 03-05: Thunderbolt route = hex, one byte per hop, nearest hop lowest [ASSUMED kernel encoding].
- 03-05: `Topology` keeps the first device when two share a `bus_port`.
- 03-06: `SnapshotDiff` stores `VerdictChange { id, family, key }`; emitters re-derive the envelope.
- 03-06: a culprit-only change fires `verdict_updated`.
- 03-06: `hub_power` publishes only with both budget and committed known; committed 0 is real; within budget when committed <= budget.
- 03-06: `data_rate` Devices6 detail wording (no remedies).
- 03-06: `charging` reuses the diagnostic's summary and detail; `charger_max_mw` is the figure `evaluate()` compares against.
- 03-06: `has_generation_events` = added, removed, state_changed or any verdict transition.
- 03-07: attribution runs only for BelowCapability/Degraded, <= 480 Mbps negotiated, >= 5000 Mbps capability; first hub at 1..=480 Mbps on the root-first chain decides.
- 03-07: SuperSpeed evidence = hub BOS >= 5 Gbps or version >= 3.0; twin present = same non-zero Container ID on another bus, or upstream peer configured/suspended.
- 03-07: Devices5 detail changes only for Degraded hub and companion cases.
- 03-07: Devices6 hub-culprit wording; the companion case wins over the hub case; companion label reads "the hub above".
- 03-08: `GetDevice` returns `(Entry,)` so the wire carries one struct.
- 03-08: both `Refresh` methods plan nothing on the first enumeration.
- 03-08: Devices5 `Refresh` sends only the Devices6 plan; Devices6 `Refresh` sends v5 then v6; `DevicesChanged` reasons hotplug/state_change, timer state_change, method refresh.
- 03-08: `FEATURES` lists populated names only; `identity.product_db` from the summary property; `identity.drivers` in interface order; `Family` derives `Ord`.
- 03-09: `power.requested_mw` is only the UCSI operating point.
- 03-09: `typec.*_advertised` means offered, entered or not.
- 03-09: partner UFP type 3 maps to `psd`, ActiveCable to `other`.
- 03-09: `cable.vendor_id` / `product_id` published when VDOs were read, 0 included.
- 03-09: `kernel.quirks` on every USB entry, empty list when none.
- 03-09: trust flag order and grading.
- 03-09 -> 03-10: unmapped values: superseded by the 03-10 rule (`unknown`, absent facts stay absent).
- 03-10: `PowerRole::Unknown` stays absent; unknown quirk names become `unknown`; smoke asserts shapes only; no Devices5 removal date in the docs.

## Pending human UAT

1. **FIX-11 on a real dock, USB 2.0 hub in the path:** a SuperSpeed device behind a USB 2.0 hub shows `Limited by: <hub> (<bus_port>)`, `dataRate.culprit` `hub` and Devices6 `facts.limiting_hub_id`.
2. **FIX-11, only the USB 2 half enumerated:** a dock whose SuperSpeed link is down shows the `usb_link_companion_missing` flag, `culprit` `unknown`, and text pointing at the missing SuperSpeed link, never at the hub.
3. **External hub depth:** on a laptop with an internal hub plus an external dock, `topology.hub_depth_raw` and `topology.hub_depth_external` match the physical chain (internal hub counted raw, not external).
4. **Devices6 signal delivery over a live bus:** `DevicesChanged` and `VerdictChanged` (via `emit::send`) are covered only by the pure `plan_v6` tests and compile. The smoke script cannot observe them: the daemon reads the host's real `/sys`, nothing changes during the run, and both `Refresh` calls plan nothing on an unchanged tree. Check with `gdbus monitor --session --dest org.usbeehive.Devices` while plugging a device.
5. **Thunderbolt route-string parsing:** `topology::tb_parent_route` / `tb_depth` assume one hex byte per hop, nearest hop lowest [ASSUMED]; confirm against a real TB/USB4 chain (no such hardware on the dev box; Phase 5 consumes it).

## Execution note: sequential on the main tree

Phase 3 ran sequentially on the main working tree, not in per-plan worktrees: worktree isolation forks from `origin/HEAD`, and master is far ahead of origin, so every worktree would have started from a stale base. The orchestrator set `workflow.use_worktrees: false` in `.planning/config.json` for the run (uncommitted; the orchestrator restores it). That edit was left untouched and uncommitted here.

## Files Created/Modified

- `scripts/dbus-smoke.sh` - live-bus smoke test (new, executable)
- `src/dbus/v6/topology.rs`, `link.rs`, `typec.rs`, `kernel.rs`, `power.rs` - unmapped values publish `unknown`; docs; tests
- `src/dbus/mod.rs` - both interfaces, file map, Devices5 deprecation and freeze, `Diagnose` reply quirk
- `CHANGELOG.md` - Phase 3 entries under Wire, Added, Changed, new Deprecated
- `README.md` - Devices6 subsection and table, smoke script, Devices5 deprecation, `src/dbus/` links
- `AGENTS.md` - layout, Features row, key files, smoke script, gate comments, "Adding a Devices6 section or verdict family"

## Deviations from Plan

### Auto-fixed Issues

**1. [Orchestrator decision / Rule 1 - Bug] Unmapped Devices6 enum values left the key out**
- **Found during:** pre-task (flagged by 03-09)
- **Issue:** `link`, `topology`, `typec` and `kernel` dropped unmapped values; spec section 4 and `identity` publish `unknown`.
- **Fix:** token fns distinguish absent input (no key) from unmapped input (`unknown`); `billboard_failure_token` and `quirk_token` became total; new builder-level test `unmapped_kernel_values_publish_unknown_and_empty_ones_no_key`.
- **Files modified:** src/dbus/v6/{topology,link,typec,kernel,power}.rs (not in the plan's file list)
- **Commit:** 86dcf5d

**2. [Docs] Devices5 `Diagnose` reply quirk recorded**
- 03-08 asked the docs pass to record that `Diagnose` replies five arguments `bsssb` while introspection says `(bsssb)`. Recorded in the `src/dbus/mod.rs` member table; not fixed (D-14 freezes Devices5).

**3. [Docs] README Tests block names the smoke script**
- Not listed in the plan; one line so the script is discoverable next to the test commands.

**Total deviations:** 3 (1 orchestrator-directed fix, 2 small doc additions). **Impact:** Devices6 wire values for unmapped inputs only; Devices5 and goldens unchanged.

## Issues Encountered

None. Every gate passed on the first run.

## TDD Gate Compliance

- Plan type is `execute`; no task is `tdd="true"`. The orchestrator fix landed its behavior test in the same commit.
- Tracer gate (Task 1, automated-only verify, `end-of-phase`): `bash -n` and the full smoke run passed before Task 2 started (`dbus-smoke: OK`).

## Threat Surface

- T-03-20 mitigated: the script re-executes under `dbus-run-session` (private bus), a `trap` kills the daemon on every exit path, both polls are bounded at 100 x 0.1 s.
- T-03-SC: no package added; `Cargo.toml` and `Cargo.lock` unchanged; `--locked` MSRV build passed.
- T-03-19 strengthened: unmapped kernel strings now publish a fixed token instead of nothing; raw strings still never reach the wire.
- No new surface beyond the plan's threat model.

## Next Phase Readiness

Phase 3 is ready for verification. Phases 4-8 can plan from the file-touch map above and the AGENTS.md recipe.

## Self-Check: PASSED

- FOUND: scripts/dbus-smoke.sh (executable)
- FOUND: 86dcf5d, c531079, 91cda46 (ancestors of HEAD)
