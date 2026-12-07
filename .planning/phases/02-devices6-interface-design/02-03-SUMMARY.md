---
phase: 02-devices6-interface-design
plan: 03
subsystem: dbus-wire-design
status: complete
tags: [dbus, devices6, consumer-spec, usbee, spec]
requires:
  - "02-02 (DBUS-V6-DESIGN-SPEC.md sections 1-13)"
provides:
  - "DBUS-V6-CONSUMER-SPEC.md sections 1-7: usbee sources at 63a2b20, required changes, D-15 deletions, ledger-key readers, recursiveUnpack() rule, hub depth, Thunderbolt docks with their own xHCI"
affects: [02-04, usbee-devices6-release]
tech-stack:
  added: []
  patterns: ["unpack every a{sv} once at the store and signal boundaries", "notify on (id, family) at severity warning only", "group trees by topology.via, never by bus number"]
key-files:
  created:
    - .planning/specs/DBUS-V6-CONSUMER-SPEC.md
  modified: []
decisions:
  - "Refetch rule: hold the generation from DevicesChanged, never from the proxy's cached Generation property (published without PropertiesChanged); reset to 0 on daemon appearance (inferred)"
  - "VerdictChanged is applied to the stored entry in place, without ListDevices (inferred)"
  - "Device-change toasts: one per DevicesChanged added/removed event with notable true, titled from members[0]; changed and reconnected never toast; the power scope filter reads the root from the store snapshot that holds it (inferred)"
  - "For a known verdict code usbee composes gettext text from code and facts and never shows the daemon prose; unknown codes fall back to summary/detail verbatim (inferred)"
  - "One zero-import helper calls recursiveUnpack() once per value of an object of boxed variants, shared by dbus-client.js and device-store.js (inferred)"
  - "hub_power over_budget (notice) gets row-level treatment only; the tile issue tier and notifications stay for severity warning (inferred)"
  - "Hubs hidden: show 'connected through N hubs' from topology.hub_depth_external only, never fall back to hub_depth_raw (inferred)"
  - "Dock reconnect on a new bus: no toast; per-id state and mutes move via previous_ids (inferred)"
metrics:
  duration: 7min (from recorded start; reading the usbee source came before it)
  completed: 2026-12-07
  tasks: 2
  files: 1
actuals:
  tokens: 13900
  tasks: 2
  commits: 2
  commits_in_ledger_range: 6
plan_head_before: f3a265bb9b465310fa843145a433b94e5e7457f6
plan_head_after: 56497687aa220e3da6ca2eeba0624de6e196dab8
---

# Phase 2 Plan 03: Devices6 consumer spec, sections 1-7 Summary

`.planning/specs/DBUS-V6-CONSUMER-SPEC.md` now tells usbee how to adopt Devices6 without re-deriving the design. It cites the usbee source at `63a2b20`, lists 11 required changes and 12 D-15 deletions, each with its Devices6 replacement, and maps all 43 rows of design section 9 to the usbee code that reads them. It also sets a `recursiveUnpack()` boundary rule (checked against GJS 1.88's proxy override), the hub-depth use, and how to group Thunderbolt docks with their own xHCI by `topology.via`.

## What was built

- **Task 1 (59cce6e):** title, provenance blockquote (usbee commit `63a2b20`), section 1 (16 source rows plus the searches that show what usbee does not read), section 2 (11 numbered changes: Devices6 proxy, two signals, keyed store, `GetDevice`, D-11 generation refetch, warning-only `(id, family)` notifications, gettext text from `code`/`facts`, token switch incl. `device-icon.js`, `0.13.0`/`6` gate, plain text for T-02-07, absence as unknown), section 3 (deletion table with what stays in usbee).
- **Task 2 (5649768):** section 4 (one row per design section 9 row: 11 FIX rows plus 32 Devices6-only rows grouped by reading file), section 5 (call-site table for `ListDevices`, `GetDevice`, `VerdictChanged`, `DevicesChanged`; JS shapes of each D-Bus type; absence rules), section 6 (hub depth; the search shows usbee parses no ids), section 7 (dock xHCI trees grouped by `topology.via`, no port guessing, `reconnected` with `previous_ids`).

## Verification

- Task 1 verify: 49/49. Task 2 verify: 18/18. Guard (Phase 2 commits outside `.planning/`): 0.
- Plan 02-04's key cross-check run early: every backticked `section.key` in the consumer spec exists in design section 5 (0 misses, after fixing one, see below).
- Every Change cell of design section 9 appears as a row in consumer section 4 (scripted check, no misses).
- GJS claims checked, not assumed: gjs 1.88 run in the scratchpad shows `deepUnpack()` leaves `a{sv}` values boxed and `recursiveUnpack()` unpacks fully; libgjs `overrides/Gio.js` lines 116, 153, 158 apply `deepUnpack()` to replies, signals and cached properties.
- `git -C /home/blk/projects/oss/usbee status --porcelain` shows only `.planning/quick-batches/260915-une/`, which was untracked before this plan started; usbee was not touched.
- No code tests: paper-only plan; `src/` and `tests/` untouched.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A SnapshotJson field was written in Devices6 key form**
- **Found during:** Task 2 (running plan 02-04's cross-check early)
- **Issue:** section 4 named the Devices5 `SnapshotJson` field as `` `cable.max_vbus_volts` ``, which reads as a Devices6 key missing from design section 5.
- **Fix:** reworded to "`SnapshotJson` cable field `max_vbus_volts`".
- **Files modified:** .planning/specs/DBUS-V6-CONSUMER-SPEC.md
- **Commit:** 5649768

Additions beyond the plan's lists, marked `(inferred)` in the spec: `device-icon.js` and `prefs.js` as sources (both compare Devices5 tokens or read the mute lists), two extra deletion rows (the `active_pdo_index` fallback, comma splitting in `deriveAltMode`), a "What stays in usbee" column in section 3, and a FIX-09 row stating it has no wire effect.

`commits: 2` counts this plan's commits. The ledger range holds 6 because the Phase 1 agent committed 4 times (c122803, cf3783e, bfae667, 581394a) into the same checkout during this plan.

## Decisions awaiting the user

- usbee's tile currently calls an over-budget hub a "Slow USB link". The spec keeps the tile issue tier for severity `warning` only, which drops `hub_power` `over_budget` (a `notice`) to row-level treatment. That is a usbee UX change.
- With the suppression window and debounce deleted, usbee relies on the daemon grouping dock events (Phase 8, LIVE-01). Pinning usbee's minimum to 0.13.0 assumes Phases 3-9 ship together in 0.13.0, as design section 5 says.

## Self-Check: PASSED

- FOUND: .planning/specs/DBUS-V6-CONSUMER-SPEC.md
- FOUND: 59cce6e (ancestor of HEAD)
- FOUND: 5649768 (ancestor of HEAD)
