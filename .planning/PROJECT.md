# usbeehive

## What This Is

usbeehive is a Linux port of [WhatCable](https://github.com/darrylmorley/whatcable) (macOS, by Darryl
Morley): a CLI (`usbeehive`), a Rust library, and an optional D-Bus daemon (`usbeehived`) that read Linux
sysfs and tell you in plain English what each USB device, USB-C port and cable can actually do. It covers
all USB devices (not just USB-C) plus the USB-C Power Delivery diagnostics: e-marker decoding, charger PDO
lists, charging-bottleneck verdicts, USB4/Thunderbolt and data-rate assessment. The main consumer of the
daemon is the `usbee` GNOME Shell extension (`~/projects/oss/usbee`). Published on crates.io; the current
release is 0.12.1.

## Core Value

Tell the user, truthfully and in plain English, what is limiting a USB connection (cable, charger, host,
device or hub) without ever blaming the wrong thing. A confident wrong verdict is worse than "unknown".

## Requirements

### Validated

<!-- Inferred from the shipped 0.12.1 crate (README.md, AGENTS.md, CHANGELOG.md). -->

- ✓ USB device enumeration from sysfs with topology, identity, speed, power draw, class, driver — existing
- ✓ USB-C port, partner and cable (e-marker) decoding via `typec` and `usb_power_delivery` sysfs — existing
- ✓ Charger PDO list with active PDO, live negotiated wattage (UCSI) — existing
- ✓ Charging-bottleneck diagnostics (`ChargingDiagnostic`) and plain-English `DeviceSummary` — existing
- ✓ USB BOS descriptor decoding and capability-vs-negotiated `DataRateAssessment` — existing
- ✓ Thunderbolt/USB4 device enumeration (partial: link fields stored, not decoded) — existing
- ✓ CLI text, `--json`, `--watch`, `--raw`, `--sysfs-root` — existing
- ✓ Feature-gated library layers: pure decoders, `sysfs`, `watch` (libudev), `cli`, `dbus` — existing
- ✓ `usbeehived` publishing `org.usbeehive.Devices5` with `DeviceChanged` signal, consumed by usbee — existing
- ✓ Programmatic fixture-tree test harness (`tests/fixture_builder.rs`) — existing

### Active

<!-- Milestone v0.13 "WhatCable sync". Full detail in .planning/specs/WHATCABLE-SYNC.md and REQUIREMENTS.md. -->

- [ ] Fix the verified decode/classification bugs (spec section A)
- [ ] Design and ship the revised D-Bus interface (Devices6) plus a usbee consumer spec
- [ ] Re-implement upstream WhatCable features that have Linux inputs (spec section B)

### Out of Scope

- AppleAccessoryIdentity, PD events/contract slots/RDO — RDO is not in sysfs
- Cable resistance estimation, liquid detection, port-controller health counters — debugfs/root only or no Linux input
- USB3 speed corroboration, port numbering correction, built-in port grouping, port visibility tracking — macOS workarounds
- Power-source synthesis/merge/SMC — macOS-specific
- Chain device attribution and tunnelled-device grouping — the Linux USB tree is already hierarchical
- TB tunnel listing — debugfs only
- CIOCableCapability, EthernetMedia, notification delivery ledger, widgets, localisation — no Linux analogue or not relevant
- Upstream Pro CLI modes (`--dashboard`, `--monitor`, `--test-kit`) and `--no-usb-probe` — proprietary, or usbeehive sends no control transfers
- Bundling the USB-IF certification list — comes from undocumented usb.org endpoints; optional user-fetched data only
- usbee (GNOME extension) changes — belong to the usbee repo's own GSD project; this milestone ends with a consumer spec
- Link-speed memory (docs/ROADMAP.md) — undecided, not part of this milestone

## Context

- Brownfield single Cargo crate, Rust 2021, MSRV 1.85. Conventions in `AGENTS.md`: all sysfs reads go through
  `sysfs::reader`; missing paths yield `None`/empty, never panic; serde derive for `--json` types; unsafe denied
  except in `watch`; attribution headers on files derived from WhatCable.
- Upstream survey: `darrylmorley/whatcable` main 5a15e244 to 32c85575 (2026-05-12 to 2026-12-07), local
  checkout `~/projects/oss/whatcable`. Upstream public code is MIT. usbeehive re-implements ideas, not screens.
- The D-Bus interface has gone Devices1 to Devices5 (see CHANGELOG); prior consumer specs live in
  `.planning/specs/DBUS-{BOS-CONSUMER,FURTHER,TRIM-CONSUMER}-SPEC.md`. Additive `properties` keys were the
  usual extension path; this milestone is allowed one deliberate bump to Devices6.
- The dev box has no Type-C/PD/Thunderbolt hardware. Reference captures from the laptop sit untracked in the
  repo root (`yogi-charging.json`, `yogi-charging-with-px7-usbc.json`); do not commit them. Hardware UAT needs
  the user.
- GSD history: quick tasks only (`.planning/quick/`); this is the first full milestone.

## Constraints

- **Tech stack**: Rust, no new runtime requirement for root — optional kernel attributes (`connector`, `usb_capability`, ethtool, DPCD) read only when present
- **Compatibility**: JSON output changes are user-visible, so the milestone ships as a minor version bump (0.13.0); wire value changes (240 W cap, DFP Host) and new signals are documented in CHANGELOG
- **Licensing**: keep attribution headers on files derived from upstream logic; add a `THIRD_PARTY_NOTICES` entry if EDID timing formulas are ported from edid-decode (MIT)
- **Release gate**: `AGENTS.md` pre-release gate (fmt, clippy incl. all-features, tests incl. dbus feature, rustdoc both ways) must pass before any version bump
- **Wording**: hedged, never blame the cable unless proven; never word fault hints as "dropped N times"

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Bug fixes (spec A) precede all features | Cable DB lookup, trust grading and data-link verdicts depend on correct decoding and a correct product ID | — Pending |
| Allow one D-Bus bump Devices5 to Devices6, designed deliberately | User direction 2026-12-07; fix wire warts while the version increments anyway; prefer extensible a{sv}-style shapes so later fields are additive | — Pending |
| Interface design phase precedes features that put new data on the wire; wire implementation may land with or after the features | Avoids reshaping the wire per feature | — Pending |
| Milestone targets version 0.13.0 | JSON/wire output changes are user-visible (minor bump) | — Pending (inferred) |
| Granularity "standard", YOLO mode; existing `.planning/config.json` kept untouched | Unattended bootstrap; user config wins | — Pending (inferred) |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd-complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-12-07 after initialization*
