---
phase: 02-devices6-interface-design
plan: 04
subsystem: dbus-wire-design
status: complete
tags: [dbus, devices6, consumer-spec, usbee, spec, transition]
requires:
  - "02-03 (DBUS-V6-CONSUMER-SPEC.md sections 1-7)"
  - "02-01, 02-02 (DBUS-V6-DESIGN-SPEC.md sections 1-13)"
provides:
  - "DBUS-V6-CONSUMER-SPEC.md sections 8-11: key map for all 50 usbee-known Devices5 keys and every unpackDeviceEntry tuple index, the Devices5 to Devices6 transition (0.13.0 floor, generation 6, verdict-mutes migration, test impact, usbee dbus-iface.xml), an 11-step ordered usbee change list, the out-of-scope list and the SC1-SC5 checklist"
affects: [usbee-devices6-release, phase-03]
tech-stack:
  added: []
  patterns: ["one-time idempotent GSettings migration: union keyed on (id, family), completion flag set only after a successful write, old keys kept read-only for one release"]
key-files:
  created: []
  modified:
    - .planning/specs/DBUS-V6-CONSUMER-SPEC.md
decisions:
  - "verdict-mutes is a(sss) of (id, family, headline), plus a b key verdict-mutes-migrated recording that the migration ran (inferred)"
  - "Migration is a union keyed on (id, family) in which existing entries win; port-mutes N becomes (typec:port<N>, charging, 'USB-C Port N' translated at migration time); data-rate-mutes pairs become data_rate entries; the old keys are never cleared and stay deprecated in the schema for one usbee release (inferred)"
  - "The migration helper lives in zero-import notify-policy.js and runs in both the extension and prefs.js, so the prefs import allowlist test gains notify-policy.js (inferred)"
  - "usbee's Devices6 dbus-iface.xml declares ListDevices, GetDevice, Refresh, only the Version property, and both signals; DeviceCount, SchemaVersion, Generation, Features and SnapshotJson are left out (inferred)"
  - "The generic property loop iterates flattened section.key pairs without the verdicts and sources sections, and the former positional fields join DEDICATED_KEYS so they are not printed twice (inferred)"
  - "usb_capable_speed_mbps moves from hidden to dedicated, because link.capable_speed_mbps replaces the dropped usb_capable_speed label as the Capability row source (inferred)"
  - "All usbee steps land in one usbee release, which ships only after usbeehive 0.13.0 is published (inferred)"
metrics:
  duration: 8min
  completed: 2026-12-07
  tasks: 3
  files: 1
actuals:
  tokens: 9900
  tasks: 3
  commits: 5
  commits_this_plan: 3
plan_head_before: 543a7708abad8592e803b186810fbe25a6e50707
plan_head_after: 2baedcdc2df572644802c5b4d69fc59b972ff891
---

# Phase 2 Plan 04: Devices6 consumer spec, sections 8-11 Summary

The usbee consumer spec is finished. It maps every Devices5 key usbee knows to its Devices6 key, and it gives the transition: a 0.13.0 daemon floor with interface generation 6, an idempotent `verdict-mutes` migration, the usbee test rewrites and deletions, and a usbee `dbus-iface.xml` that is a line-for-line subset of design section 11. It also gives an 11-step usbee change list in dependency order and closes with an SC1-SC5 checklist. No design-spec change was needed.

## What was built

- **Task 1 (6336acb):** section 8. One table row for each of the 50 keys (tier, label and formatting, Devices6 key, type change, action), plus a note on the 4 Phase 1 keys usbee does not know. A tuple-index table covers all 21 positions and the nested power, diagnostic and PDO positions. A closing paragraph covers the tier sets, the flattened property loop and the forward-compat comparison.
- **Task 2 (859607c):** section 9 (intro; 9.1 with a table of daemon generations and the state usbee reaches for each; 9.2 with the keys, the pure migration function, the run order and the T-02-09 argument; 9.3 with a per-test-file table of what is rewritten and what is deleted; 9.4 with the XML), section 10 (11 numbered steps, each naming its files and tests), section 11.
- **Task 3 (2baedcd):** the cross-check fix below plus the SC1-SC5 checklist at the end of section 11.

## Verification

- Task 1 verify: 51. Task 2 verify: 20 (section 10 has 11 numbered steps). Task 3: key cross-check 0 misses, decisions and SC checklist 20, guard (Phase 2 commits outside `.planning/`) 0.
- Scripted read checks: all 50 section 8 Devices6 cells equal design 6.2 (0 mismatches); every line of the 9.4 XML appears in design section 11's XML (0 missing); all 43 design section 9 ledger rows have a consumer section 4 row; every fact and code named by consumer section 3 (`limiting_hub_id`, `companion_missing`, `over_budget`, `budget_ma`, `committed_ma`, `active_mbps`, `cable_max_mbps`) is defined in design 7.
- Heading counts: consumer spec 11 numbered sections, design spec 13.
- `git -C /home/blk/projects/oss/usbee status --porcelain` shows only `.planning/quick-batches/260915-une/`, which was untracked before Phase 2. usbee was not touched.
- No code tests: this plan only edits a markdown spec. `src/` and `tests/` are untouched; the Phase 1 agent's uncommitted `src/sysfs/*` edits were left out of every commit.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] prefs.js has its own Devices5 proxy**
- **Found during:** Task 2 (reading the usbee version gate)
- **Issue:** `prefs.js` declares its own minimal `USBEEHIVE_IFACE_XML` with `Version` on `org.usbeehive.Devices5` and gates the daemon version with it. Sections 1 and 2 (plan 02-03) did not list it. If usbee left it on Devices5, the preferences window would keep gating through Devices5 and break when Devices5 is removed.
- **Fix:** sections 9.1, 9.4 and 10 (step 2) switch it to `org.usbeehive.Devices6`. In task 3, consumer section 1's `prefs.js` row and section 2 item 1 were updated to name it, so the sources list matches.
- **Files modified:** .planning/specs/DBUS-V6-CONSUMER-SPEC.md
- **Commits:** 859607c, 2baedcd

**2. [Plan wording] The transport keys are known keys too**
- The plan counts 47 known keys plus `transport.usb2`, `transport.usb3` and `transport.usb4` as prefix-rendered. All three are also in `property-policy.js` `DEDICATED_KEYS`, so `KNOWN_KEYS` holds all 50. Section 8 says this and lists their tier as dedicated. The row set is the plan's 50.

Design spec fixes (task 3): none. Every consistency check passed without a change to `DBUS-V6-DESIGN-SPEC.md`.

`commits: 5` is the ledger range. This plan made 3 of those commits; the other 2 (cffe747, e1b75e3) are the Phase 1 agent's, committed into the same checkout while this plan ran.

## Observations for the usbee project

- `buildTransportPillStrip`'s `usb2 && device.category === 'TypeCPort'` branch is unreachable today, because the daemon emits `transport.usb2` only on USB entries. Section 8 notes it can go.
- Against a 0.12.x daemon, the new usbee says "detected unknown", because the Devices6 proxy cannot read the old `Version`. Section 9.1 offers an optional refinement: read `Version` from Devices5 inside the probe.

## Decisions awaiting the user

- Migrated port mutes get the headline "USB-C Port N", translated once at migration time. If the user later changes locale, the stored label stays in the old language.
- The usbee release must not ship before usbeehive 0.13.0 is on crates.io. Otherwise a user who updates usbee first sees an `UPDATE_CMD` that installs a daemon without Devices6.

## Self-Check: PASSED

- FOUND: .planning/specs/DBUS-V6-CONSUMER-SPEC.md
- FOUND: 6336acb (ancestor of HEAD)
- FOUND: 859607c (ancestor of HEAD)
- FOUND: 2baedcd (ancestor of HEAD)
