---
phase: 03-model-refactor-and-devices6-skeleton
plan: 08
subsystem: dbus
tags: [rust, zbus, devices6, verdicts, signals, generation]

requires:
  - phase: 03-04
    provides: "watch loop with RefreshReason Initial / Hotplug / Timer"
  - phase: 03-06
    provides: "VerdictRef envelope, DeviceSummary::verdicts, SnapshotDiff verdict lists, state_changed, has_generation_events"
provides:
  - "org.usbeehive.Devices6 served next to Devices5 on /org/usbeehive/Devices (Devices6Iface)"
  - "Entry (ssssssa{sv}) typed core, SectionMap, ov(), SECTION_BUILDERS registry, FEATURES, SCHEMA_VERSION"
  - "identity section (src/dbus/v6/identity.rs) and verdicts section with since_generation (src/dbus/v6/verdicts.rs)"
  - "State.generation, verdict_since, prior, prior_since"
  - "emit::plan_v6, emit::Origin, Signal::DevicesChanged / Signal::VerdictChanged"
affects: [03-09, 03-10, 04, 05, 06, 07, 08]

actuals:
  tokens: 21231
  tasks: 3
  commits: 3
plan_head_before: 1e144b7d3250e4a10bfc98ada2f46e9ff0748a2a
plan_head_after: 19953e86542d0cc9fea322dc1948518cdb4c0965

tech-stack:
  added: []
  patterns:
    - "Section builder registry: fn(&DeviceSummary, &BuildContext) -> Option<(&'static str, SectionMap)>; empty or unconvertible sections are dropped"
    - "verdicts section appended last from DeviceSummary::verdicts, never a registry entry (D-13)"
    - "Signal planning stays pure (plan_v6 over a borrowed V6View); sending happens after the state lock drops"
    - "A struct-valued D-Bus reply is returned as a 1-tuple so zbus sends one (ssssssa{sv}) argument"

key-files:
  created:
    - src/dbus/v6.rs
    - src/dbus/v6/identity.rs
    - src/dbus/v6/verdicts.rs
    - tests/dbus_v6_interface.rs
  modified:
    - src/dbus/mod.rs
    - src/dbus/state.rs
    - src/dbus/emit.rs
    - src/dbus/v5.rs
    - src/bin/usbeehived.rs
    - src/verdict.rs

key-decisions:
  - "03-08: GetDevice returns (Entry,) so the wire carries one (ssssssa{sv}) struct; zbus flattens a bare struct reply into its fields (inferred, reversible)"
  - "03-08: both Refresh methods plan nothing when they perform the first enumeration (generation 0 -> 1), so a Refresh racing the daemon's Initial refresh never replays devices (spec 8.2) (inferred)"
  - "03-08: the Devices5 Refresh explanation is a plain // comment; a doc comment would change the pinned Devices5 introspection XML (D-14)"
  - "03-08: FEATURES lists only populated names: identity, verdicts, verdict:charging, verdict:data_rate, verdict:hub_power"
  - "03-08: identity.product_db is read from the summary property (already filtered against iProduct); identity.drivers is computed from the USB interfaces in interface order"
  - "03-08: Family derives PartialOrd/Ord (declaration order = Family::ALL) so (id, family) keys a BTreeMap"

patterns-established:
  - "A new Devices6 section = one file under src/dbus/v6/ + one SECTION_BUILDERS line + its FEATURES name"
  - "A new verdict family needs no Devices6 edit beyond its verdict:<family> FEATURES name"

requirements-completed: [WIRE-04, MODEL-02]

coverage:
  - id: D1
    description: "Devices6 served next to Devices5 with the spec section 11 surface; introspection pinned"
    requirement: WIRE-04
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs::introspection_matches_spec_section_11, entry_signature_is_ssssssa_sv"
        status: pass
    human_judgment: false
  - id: D2
    description: "ListDevices / GetDevice typed-core entries with identity; NoSuchDevice error name; Generation 0 then 1; SchemaVersion 1; DeviceCount"
    requirement: WIRE-04
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs::list_devices_returns_typed_core_entries_in_snapshot_order, get_device_returns_the_matching_entry, get_device_on_an_unknown_id_is_no_such_device, generation_schema_version_and_device_count"
        status: pass
    human_judgment: false
  - id: D3
    description: "verdicts section through the generic envelope with since_generation (raise, update, keep, clear)"
    requirement: MODEL-02
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs::adapter_behind_the_hub_publishes_a_below_capability_data_rate_verdict, every_verdict_after_the_first_refresh_carries_since_generation_1, since_generation_moves_on_update_and_leaves_on_clear"
        status: pass
      - kind: unit
        ref: "dbus::v6::verdicts::tests (4), dbus::state::tests::since_follows_raised_updated_cleared_and_removed"
        status: pass
    human_judgment: false
  - id: D4
    description: "DevicesChanged / VerdictChanged planning order, notable, reason, cleared payload, no signal for removed verdicts, nothing without generation events"
    requirement: WIRE-04
    verification:
      - kind: unit
        ref: "dbus::emit::tests::v6_* (7 tests)"
        status: pass
      - kind: integration
        ref: "tests/dbus_v6_interface.rs::plan_v6_over_a_real_refresh_updates_the_verdict_at_the_new_generation"
        status: pass
    human_judgment: false
  - id: D5
    description: "Devices5 unchanged: introspection guard green, tests/dbus_interface.rs unedited, zero golden diff"
    requirement: WIRE-04
    verification:
      - kind: unit
        ref: "dbus::v5::introspection_guard::devices5_introspection_xml_is_unchanged; --test dbus_interface 15 passed"
        status: pass
    human_judgment: false

duration: 8min
completed: 2026-12-07
status: complete
---

# Phase 3 Plan 08: Devices6 skeleton Summary

**`org.usbeehive.Devices6` is served next to Devices5 on the same path: `(ssssssa{sv})` entries built through a section-builder registry (identity today), every verdict through the spec 7.1 envelope with an honest `since_generation`, a `Generation` counter, and `DevicesChanged` / `VerdictChanged` sent from the watch loop and from either `Refresh`, while the Devices5 wire stays byte-identical.**

## Performance

- **Duration:** about 8 min of execution (23:06 to 23:14 UTC), after context reading
- **Completed:** 2026-12-07
- **Tasks:** 3
- **Files modified:** 10 (4 created, 6 modified)

## As shipped (for 03-09, 03-10 and the CHANGELOG)

### SECTION_BUILDERS

| Position | Builder | Section | Keys today |
|---|---|---|---|
| 1 | `identity::identity` | `identity` | `device_class` (not on Type-C ports), `device_subclass`, `vendor`, `product`, `vendor_id` (`u`), `product_id` (`u`), `driver`, `drivers` (`as`), `serial`, `mount`, `product_db`, `container_id`; each absent when unknown |
| last (not a registry entry) | `verdicts::verdicts_section` | `verdicts` (`aa{sv}`) | one spec 7.1 envelope per family, `Family::ALL` order, absent without verdicts |

03-09 appends `link`, `topology`, `power`, `typec`, `cable`, `trust`, `kernel` as one file and one registry line each.

### FEATURES

`identity`, `verdicts`, `verdict:charging`, `verdict:data_rate`, `verdict:hub_power`. 03-09 appends each section it adds.

### Origin to reason mapping (`DevicesChanged` `detail.reason`)

| Origin | added / removed | changed |
|---|---|---|
| `Hotplug` (udev refresh; also `Initial`, whose plan is skipped) | `hotplug` | `state_change` |
| `Timer` | `state_change` | `state_change` |
| `Method` (a client `Refresh` on either interface) | `refresh` | `refresh` |

`notable` is `false` for every `changed` event and for an added or removed entry whose USB port is `hardwired`, `true` otherwise.

### Refresh behavior

- **Devices6 `Refresh`** returns the `Generation` after it and sends the Devices5 plan, then the Devices6 plan, for the transitions it consumed.
- **Devices5 `Refresh`** still returns the entry count and emits **no Devices5 signal** (D-14), but sends the Devices6 plan (reason `refresh`), so `Generation` never advances without a Devices6 signal.
- Either `Refresh` that performs the very first enumeration plans nothing (no replay, spec 8.2).
- The daemon sends the Devices5 plan, then the Devices6 plan, after every non-initial refresh.

### Signal plan of one refresh (spec 8.1, 8.2, Phase 3 skeleton)

`DevicesChanged` `removed` (headline from the prior snapshot), `added`, `changed` (from `SnapshotDiff::state_changed`), one event per id with `root_id` = id and `members` = `[(id, headline)]`; then one `VerdictChanged` per raised, updated or cleared verdict in current snapshot order, then family order. `cleared` carries the last verdict with its last `since_generation` (`State::prior_since`). A removed entry gets no `VerdictChanged`. A diff without `has_generation_events()` plans nothing.

## Task Commits

1. **Task 1 (tracer): Devices6 interface, typed core, identity section, served next to Devices5** - `5cfee80` (feat)
2. **Task 2: verdicts section with since_generation** - `332a9d1` (feat)
3. **Task 3: DevicesChanged and VerdictChanged planning and emission** - `19953e8` (feat)

## Files Created/Modified

- `src/dbus/v6.rs` - `Devices6Iface`, `Devices6Error`, `Entry`, `SectionMap`, `ov`, `SECTION_BUILDERS`, `FEATURES`, `SCHEMA_VERSION`, token fns, `entries`
- `src/dbus/v6/identity.rs` - identity builder and the 4.3 / 4.4 / 4.23 token tables
- `src/dbus/v6/verdicts.rs` - `verdict_map`, `verdicts_section`
- `src/dbus/state.rs` - `generation`, `verdict_since`, `prior`, `prior_since`
- `src/dbus/emit.rs` - `Signal::{DevicesChanged, VerdictChanged}`, `Origin`, `plan_v6`, `send` arms
- `src/dbus/v5.rs` - `Refresh` sends the Devices6 plan (async, `signal_emitter`)
- `src/dbus/mod.rs` - `pub mod v6`, `pub use v6::Devices6Iface`, module docs
- `src/bin/usbeehived.rs` - second `serve_at`, v5 + v6 plans per refresh
- `src/verdict.rs` - `Family` derives `PartialOrd, Ord`
- `tests/dbus_v6_interface.rs` - 10 integration tests

## Decisions Made

See frontmatter `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `Family` had no `Ord` for the `BTreeMap<(String, Family), u32>` keys**
- **Found during:** Task 2
- **Fix:** `#[derive(PartialOrd, Ord)]` on `Family` (declaration order equals `Family::ALL`); no wire or golden effect.
- **Files modified:** src/verdict.rs (not in the plan's file list)
- **Commit:** 332a9d1

**2. [Rule 1 - Bug] A bare struct reply would put seven arguments on the wire**
- **Found during:** Task 1, reading zbus 5.13.2 `message/fields.rs` (`to_string_no_parens`)
- **Issue:** zbus writes a struct-valued reply body without its outer parentheses, so `GetDevice -> Entry` would reply `ssssssa{sv}` (seven args) while introspection says `(ssssssa{sv})`.
- **Fix:** `get_device` returns `Result<(Entry,), Devices6Error>` (the zbus-documented idiom); introspection shows one `entry` argument of type `(ssssssa{sv})`.
- **Commit:** 5cfee80

**3. [Rule 2 - Missing critical] No replay when a client `Refresh` performs the first enumeration**
- **Found during:** Task 3
- **Issue:** a `Refresh` reaching the daemon before the watch loop's `Initial` refresh would plan every device as `added` and every verdict as `raised`.
- **Fix:** both `Refresh` methods plan nothing when `generation` was 0 before the refresh.
- **Commit:** 19953e8

**4. [CLAUDE.md/D-14 precedence] Devices5 `Refresh` documented in a plain comment**
- **Issue:** the plan asks for the method's doc comment, but zbus copies doc comments into the introspection XML that `introspection_guard` pins byte for byte.
- **Fix:** the explanation is a `//` comment under the unchanged `///` line; the Devices5 guard passes unchanged.
- **Commit:** 19953e8

**5. [Placement] Tests that need private items are unit tests**
- The empty-section and dropped-value checks need the private `build_entry` / `insert_section`, so they live in `src/dbus/v6.rs` tests. `Value::try_into_owned` only fails on an fd that cannot be duplicated, which safe code cannot provoke; the test drives the drop path through `insert_section(.., None)`.
- `tests/dbus_v6_interface.rs` gained the end-to-end `plan_v6` test in the Task 3 commit (not in that task's file list).

**6. [Ordering] `FEATURES` started as `identity` alone in Task 1**
- `verdicts` joined with the verdict family names in Task 2, when the section first had content (spec 2.3: list only what is populated).

**Total deviations:** 6 (1 blocking, 1 bug, 1 missing-critical, 1 precedence, 2 placement/ordering). **Impact:** none on Devices5 or the goldens.

## Issues Encountered

- zbus writes introspection `arg` attributes as `name`, `type`, `direction`; spec section 11 lists `type`, `direction`, `name`. Same element, different attribute order; usbee's subset copy should not byte-compare attribute order.
- Pre-existing, not fixed (D-14 freezes it): Devices5 `Diagnose` returns a bare `DiagnosticEntry`, so on the wire it replies five arguments `bsssb` while its introspection says one `(bsssb)`. usbee calls neither `ListPorts` nor `Diagnose` (spec 2.3), and Devices6 has no `Diagnose`, so nothing breaks; recorded for the 03-10 docs pass.

## TDD Gate Compliance

- Tasks 2 and 3 are `tdd="true"` inside a `type: execute` plan that prescribes one commit per task; behavior tests landed with the implementation in that commit (same as 03-05 and 03-06).
- Tracer gate (Task 1, automated-only verify, `end-of-phase`): `--test dbus_v6_interface` (6 passed), `--test dbus_interface` (15 passed) and `--lib dbus::` (24 passed) re-ran green after the commit before Task 2 started.

## Verification

- Task 1: `dbus_v6_interface` 6 passed, `dbus_interface` 15 passed, `--lib dbus::` 24 passed.
- Task 2: `--lib dbus::` 29 passed, `dbus_v6_interface` 9 passed, `--lib verdict::` 19 passed.
- Task 3: `--lib dbus::emit::` 12 passed, `dbus_v6_interface` 10 passed.
- Full suites: `cargo test` 432 passed, `cargo test --no-default-features` 256 passed, `cargo test --no-default-features --features dbus` 443 passed, 0 failed.
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]` clean.
- Acceptance greps all met; `tests/dbus_interface.rs` unchanged since 4b4c409; no 03-08 commit touches `tests/golden`.
- Live-bus introspection of both interfaces remains 03-10's smoke script.

## Threat Surface

- T-03-14 mitigated: both `Refresh` methods and the watch loop refresh and plan under the lock and send after the guard drops.
- T-03-15 mitigated: an unknown id returns only `NoSuchDevice(<id>)`.
- T-03-16 mitigated: every value goes through `ov`, which drops the key or section on a failed conversion; no `unwrap` on wire values.
- T-03-17 accepted: device strings travel raw in `members` headlines and verdict text.
- T-03-SC: Cargo.toml and Cargo.lock untouched.
- No new surface beyond the plan's threat model.

## Next Phase Readiness

Ready for 03-09 (remaining sections, one file and one `SECTION_BUILDERS` line each; it also asserts the `data_rate` hub culprit) and 03-10 (smoke, docs, CHANGELOG from the tables above).

## Self-Check: PASSED

- FOUND: src/dbus/v6.rs, src/dbus/v6/identity.rs, src/dbus/v6/verdicts.rs, tests/dbus_v6_interface.rs
- FOUND: 5cfee80, 332a9d1, 19953e8 (ancestors of HEAD)
