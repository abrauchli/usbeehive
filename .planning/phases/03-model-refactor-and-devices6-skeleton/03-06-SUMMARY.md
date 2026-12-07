---
phase: 03-model-refactor-and-devices6-skeleton
plan: 06
subsystem: model
tags: [rust, verdict, envelope, snapshot-diff, devices6]

requires:
  - phase: 03-05
    provides: "Topology and BuildContext two-pass build (summaries the envelope derives from)"
provides:
  - "src/verdict.rs: Family (8 tokens, spec order), Severity, Culprit (Serialize snake_case), FactValue, VerdictRef, VerdictKey, VerdictChange, trait Verdict, data_rate_v6_detail"
  - "DeviceSummary::verdicts(): envelope derived on demand from charging_diag, data_rate and usb_device; never stored"
  - "PRODUCERS = [charging, data_rate, hub_power]"
  - "SnapshotDiff.verdict_raised / verdict_updated / verdict_cleared: Vec<VerdictChange> keyed by (id, family)"
  - "SnapshotDiff.state_changed (verdict-free fingerprint) and SnapshotDiff::has_generation_events()"
affects: [03-07, 03-08, 03-09, 04, 05, 06, 07, 08]

actuals:
  tokens: 13200
  tasks: 2
  commits: 2
plan_head_before: df0000dc09a851db0a072534c78a14f9c2ea7cee
plan_head_after: e09d14118a454f4df88d54937048f2609f985a8c

tech-stack:
  added: []
  patterns:
    - "Verdict producer table: one `fn(&DeviceSummary) -> Option<VerdictRef>` per family in PRODUCERS; verdicts() runs them, drops Severity::Fine, sorts by Family::ALL"
    - "Wire tokens only from explicit match arms (wire_token); no debug formatting in src/verdict.rs"
    - "Diff stores only (id, family, code, severity, culprit); emitters re-derive the full envelope from the snapshot"

key-files:
  created:
    - src/verdict.rs
  modified:
    - src/lib.rs
    - src/sysfs/manager.rs
    - src/bos.rs
    - src/dbus/emit.rs

key-decisions:
  - "03-06: SnapshotDiff stores VerdictChange { id, family, key: VerdictKey { code, severity, culprit } }, keeping SnapshotDiff: Eq; the envelope is re-derived at emit time (inferred, reversible)"
  - "03-06: a culprit-only change fires verdict_updated (D-10 fingerprint includes culprit; spec 4.44 says code or severity) (inferred, reversible)"
  - "03-06: hub_power is published only when both budget and committed are known; committed 0 (only self-powered children) is a real figure and is sent; within_budget when committed <= budget (inferred, reversible)"
  - "03-06: data_rate Devices6 detail: at_capability empty; below_capability names the declared floor or says none is declared; degraded names the advertised maximum and generation; never a remedy (inferred wording)"
  - "03-06: charging reuses the diagnostic's summary and detail (checked: no remedies); charger_max_mw is PowerDeliveryPort.max_source_power_mw, the same figure evaluate() compares against"

patterns-established:
  - "A new verdict family = one Family arm (already registered for Phases 5-8) + one producer line in PRODUCERS; Snapshot::diff needs no change"

requirements-completed: [MODEL-02]

coverage:
  - id: D1
    description: "Envelope types with explicit wire tokens for family, severity and culprit (spec 4.41-4.43)"
    requirement: MODEL-02
    verification:
      - kind: unit
        ref: "verdict::tests::family_tokens_in_spec_order, culprit_tokens_match_spec_and_serde, severity_tokens"
        status: pass
    human_judgment: false
  - id: D2
    description: "data_rate, charging and hub_power producers with codes, severities, culprits and facts per spec 7.2; unknown facts omitted; remedy-free text"
    requirement: MODEL-02
    verification:
      - kind: unit
        ref: "verdict::tests (17 tests: data_rate_*, charging_*, reserved_charging_codes_publish_nothing, hub_power_*, verdicts_follow_family_order)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Generic verdict diff channel (raised/updated/cleared per spec 8.1), state_changed without usb_link_verdict (spec 8.2), has_generation_events"
    requirement: MODEL-02
    verification:
      - kind: unit
        ref: "sysfs::manager::tests (9 new: verdict_on_added_entry_is_raised, removed_entry_gets_no_cleared_verdict, code_change_is_updated_with_the_new_key, lost_verdict_is_cleared_with_the_last_key, verdict_text_or_facts_change_alone_fires_nothing, equal_snapshots_with_verdicts_diff_empty, usb_link_verdict_only_change_is_changed_but_not_state_changed, data_role_change_is_changed_and_state_changed, has_generation_events_covers_entries_state_and_verdicts)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Zero golden diff; Devices5 channels unchanged"
    requirement: MODEL-02
    verification:
      - kind: golden
        ref: "cargo test --test golden (19 passed); no 03-06 commit touches tests/golden"
        status: pass
    human_judgment: false

duration: 5min
completed: 2026-12-07
status: complete
---

# Phase 3 Plan 06: Verdict envelope and generic verdict diff channel Summary

**One `VerdictRef` envelope (family, code, severity, culprit, summary, detail, facts) now derives on demand from the typed `charging_diag`, `data_rate` and hub power fields, and `Snapshot::diff` reports raised, updated and cleared verdicts of every family keyed by (id, family), plus a verdict-free `state_changed` list and `has_generation_events()` for Devices6.**

## Performance

- **Duration:** about 5 min of execution (22:48 to 22:53 UTC), after context reading
- **Completed:** 2026-12-07
- **Tasks:** 2
- **Files modified:** 5 (1 created, 4 modified)

## API as shipped (for 03-07, 03-08 and Phases 4-8)

```rust
// src/verdict.rs (always compiled; Family, Severity, Culprit, VerdictRef re-exported at the crate root)
pub enum Family { Charging, DataRate, DataLink, CableTrust, Network, Display, Fault, HubPower }
impl Family { pub const ALL: [Family; 8]; pub fn wire_token(self) -> &'static str; pub fn index(self) -> usize; }
pub enum Severity { Fine, Info, Notice, Warning }          // wire_token() -> Option<&'static str>; Fine -> None
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)] #[serde(rename_all = "snake_case")]
pub enum Culprit { None, Host, Cable, Device, Hub, Charger, Sink, Battery, Adapter, Monitor, Unknown }
pub enum FactValue { Str(String), Bool(bool), UInt(u32), Int(i32), Float(f64) }
pub struct VerdictRef { pub family, pub code: &'static str, pub severity, pub culprit,
                        pub summary: String, pub detail: String, pub facts: Vec<(String, FactValue)> }
impl VerdictRef { pub fn key(&self) -> VerdictKey; pub fn fact(&self, key: &str) -> Option<&FactValue>; }
#[derive(.., PartialEq, Eq, Hash)] pub struct VerdictKey { pub code: &'static str, pub severity: Severity, pub culprit: Culprit }
#[derive(.., PartialEq, Eq)]       pub struct VerdictChange { pub id: String, pub family: Family, pub key: VerdictKey }
pub trait Verdict { fn family(&self) -> Family; fn code(&self) -> Option<&'static str>; fn severity(&self) -> Severity; fn culprit(&self) -> Culprit; }
// impl Verdict for DataRateAssessment, ChargingDiagnostic
pub fn data_rate_v6_detail(a: &DataRateAssessment) -> String;
impl DeviceSummary { pub fn verdicts(&self) -> Vec<VerdictRef>; }

// src/sysfs/manager.rs, SnapshotDiff (still Default + Eq)
pub verdict_raised:  Vec<VerdictChange>,   // key = new fingerprint; includes every verdict on an added entry
pub verdict_updated: Vec<VerdictChange>,   // key = new fingerprint; code, severity or culprit changed
pub verdict_cleared: Vec<VerdictChange>,   // key = last fingerprint; entry still exists
pub state_changed:   Vec<String>,          // subset of `changed`, fingerprint without usb_link_verdict
pub fn has_generation_events(&self) -> bool;
```

### PRODUCERS table

| Family | Producer | Source field | Codes (severity, culprit) | Facts |
|---|---|---|---|---|
| `charging` | `charging` | `charging_diag` (+ `cable`, `power_delivery`, `power.contract_mw`, `typec_port.power_supply`) | `cable_limit` (warning, cable), `cable_no_emarker` (warning, cable), `device_limit` (notice, device), `sink_limit` (info, sink), `fine` (info, none); `no_charger` / `charger_limit` reserved, no verdict | per spec 7.2; each omitted when 0 / unknown |
| `data_rate` | `data_rate` | `data_rate` | `at_capability` (info, none), `below_capability` (info, unknown), `degraded` (warning, unknown); `Unknown` no verdict | `negotiated_mbps`, `capable_mbps`, `functional_floor_mbps` (omitted when 0) |
| `hub_power` | `hub_power` | `usb_device.hub_power_budget_ma()` / `hub_power_committed_ma()` | `within_budget` (info, none) when committed <= budget, `over_budget` (notice, hub); none unless both known | `budget_ma`, `committed_ma` |

03-07 fills `Culprit::Hub` for `data_rate` by changing `impl Verdict for DataRateAssessment::culprit` (and adding `limiting_hub_id` / `companion_missing` facts in the `data_rate` producer).

### Diff rules (spec 8.1, 8.2)

- For each current summary, compare `verdicts()` per family in `Family::ALL` order against the previous summary with the same id. No previous summary: every verdict is raised. Present in both with different `VerdictKey`: updated (new key). Present before, absent now: cleared (old key). Ids only in `previous` produce nothing.
- Lists are in current snapshot order, then `Family::ALL` order.
- `has_generation_events()` = `added` or `removed` or `state_changed` or any verdict list non-empty. `changed` alone (only `usb_link_verdict` moved) and the Devices5 port-number channels do not count.

## Task Commits

1. **Task 1 (tracer): envelope types, data_rate producer and the generic diff channel** - `3fd30ed` (feat)
2. **Task 2: charging and hub_power producers, state_changed and has_generation_events** - `e09d141` (feat)

## Files Created/Modified

- `src/verdict.rs` - envelope types, tokens, `Verdict` impls, three producers, `verdicts()`, 17 unit tests
- `src/lib.rs` - `pub mod verdict`, root re-exports
- `src/sysfs/manager.rs` - three verdict lists, `state_changed`, `has_generation_events`, `state_fingerprint_with`, 9 unit tests
- `src/bos.rs` - `rate_str` is `pub(crate)`
- `src/dbus/emit.rs` - test struct literal gains `..Default::default()`

## Decisions Made

See frontmatter `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `emit.rs` test literal of `SnapshotDiff` no longer compiled**
- **Found during:** Task 1
- **Issue:** `src/dbus/emit.rs` test `full_diff()` builds `SnapshotDiff` with every field listed; the new fields broke the `dbus` build.
- **Fix:** Appended `..Default::default()`; the test asserts the same seven Devices5 signals.
- **Files modified:** src/dbus/emit.rs
- **Commit:** 3fd30ed

**2. [Rule 3 - Blocking] `bos::rate_str` was private**
- **Found during:** Task 1
- **Issue:** `data_rate_v6_detail` needs the same Mbps/Gbps rendering as the Devices5 prose.
- **Fix:** `rate_str` is `pub(crate)` instead of duplicating it.
- **Files modified:** src/bos.rs
- **Commit:** 3fd30ed

**3. [Additive] `VerdictRef::fact` and `Family::index` helpers**
- **Found during:** Task 1
- **Issue:** Tests and the diff need fact lookup and the family's position in `Family::ALL`.
- **Fix:** Two small public helpers; no wire effect.
- **Commit:** 3fd30ed

**Total deviations:** 3 (2 blocking fixes, 1 additive). **Impact:** none on output; zero golden diff.

## Issues Encountered

None.

## TDD Gate Compliance

- Both tasks are `tdd="true"` inside a `type: execute` plan that prescribes one commit per task; behavior tests landed with the implementation in that commit (same as 03-05).
- Tracer gate (Task 1, automated-only verify, `end-of-phase`): re-ran `cargo test --lib verdict::` (6 passed), `--lib sysfs::manager::` (24 passed) and `--test golden` (19 passed) after the commit before starting Task 2.

## Verification

- Task 1: `verdict::` 6 passed, `sysfs::manager::` 24 passed, golden 19 passed.
- Task 2: `verdict::` 17 passed, `sysfs::manager::` 27 passed.
- Full suites: `cargo test` 414 passed, `cargo test --no-default-features` 240 passed, `cargo test --no-default-features --features dbus` 396 passed, 0 failed (+26 / +17 / +26 over 03-05).
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]` clean.
- Acceptance greps: `pub mod verdict` 1, `pub enum Family` 1, family tokens 16, `{:?}` in verdict.rs 0, `pub fn verdicts` 1, `verdict_raised` in manager 11, `state_changed` 13, `has_generation_events` 1, hub_power codes 4, charging codes 11; no 03-06 golden commit; `tests/dbus_interface.rs` unchanged since 4b4c409.

## Threat Surface

T-03-10 mitigated: charging and data_rate facts go through `known_uint`, which omits 0; `charging_unknown_facts_are_omitted_not_zero` asserts it. T-03-11 mitigated: every token is an explicit `match` arm, unit-tested against spec 4.41-4.43; no debug formatting in `src/verdict.rs`. T-03-SC: no dependency added. No new surface.

## Next Phase Readiness

Ready for 03-07 (FIX-11 fills the data_rate culprit through `impl Verdict for DataRateAssessment`) and 03-08 (Devices6 emits `VerdictChanged` from the three verdict lists, `DevicesChanged changed` from `state_changed`, and advances `Generation` on `has_generation_events()`).

## Self-Check: PASSED

- FOUND: src/verdict.rs
- FOUND: 3fd30ed, e09d141 (ancestors of HEAD)
