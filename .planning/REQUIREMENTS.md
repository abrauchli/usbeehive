# Requirements: usbeehive

**Defined:** 2026-12-07
**Core Value:** Tell the user, truthfully and in plain English, what is limiting a USB connection, without ever blaming the wrong thing.
**Milestone:** v0.13 "WhatCable sync" (input: `.planning/specs/WHATCABLE-SYNC.md`; research: `.planning/research/`)

Items marked *(inferred)* are decisions made unattended from the spec and research; revisit if wrong.

## v1 Requirements (this milestone)

### Harness and infrastructure (HARN)

- [x] **HARN-01**: Golden output tests render `tests/fixture_builder.rs` trees through text and JSON and compare byte for byte; an env var regenerates goldens and fails the run on purpose; the version string and fixture root are normalized and the vendor DB is injected
- [x] **HARN-02**: Goldens capturing 0.12.1 behavior exist before any decode fix lands, so each fix appears as a reviewed diff
- [x] **HARN-03**: `Cargo.toml` uses `resolver = "3"` and the lock resolves so `cargo +1.85 build --locked --all-features` passes; the CI MSRV job builds all features *(inferred: MSRV stays 1.85)*
- [x] **HARN-04**: A capture command dumps a replayable sysfs fixture tree (and the reference JSON) from a real machine, so laptops without PD identity still yield test data

### Bug fixes (FIX)

- [x] **FIX-01**: Cable VDO max-VBUS decodes encodings 1 and 2 as deprecated (20 V) and only 3 as 50 V, and the decoder is PD-revision-aware (unknown revision reports max VBUS unknown when bits 8..7 are set)
- [x] **FIX-02**: Maximum cable power caps delivery at 48 V (240 W, not 250 W) everywhere it is baked in (`pd.rs`, `cable.rs`, `diagnostic.rs`, README, tests); 240 W is shown only when the EPR-capable bit is set, otherwise 100 W *(inferred, deviates from upstream)*
- [x] **FIX-03**: VBUS-through-cable is read only for active cables; the reserved-bits check follows the cable type (bit 3 is SOP'' controller on active cables, a contradiction on passive) and only for PD 3.x revisions
- [x] **FIX-04**: Reserved speed (5-7) and current (3) values stay visible as `Reserved` variants and produce a warning instead of mapping silently to USB 2.0 / default; the decoder signature changes once
- [x] **FIX-05**: DFP product type 2 = Host and 3 = Power Brick; the test at `pd.rs:308` asserts the right mapping; USB4 speed labels read "USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)" and "USB4 Gen 4 (80 Gbps, Thunderbolt 5 class)"
- [x] **FIX-06**: `product_id` is Product VDO bits 31:16 (not bcdDevice), with fixtures that distinguish the two
- [x] **FIX-07**: Active/passive classification never downgrades a cable the kernel reports as active; a passive-claiming VDO with bit 3 set counts as evidence of active; the cable VDO is decoded only when the ID header says cable; the VPD VDO decoder exists
- [x] **FIX-08**: `transport.dp_altmode` and `transport.tb` are true only when the altmode is active; the advertised fact moves to a distinct key
- [x] **FIX-09**: Text output escapes C0/C1 controls and bidi overrides in device-supplied strings (product, manufacturer, `display_name()`); JSON stays as is
- [x] **FIX-10**: A zero vendor ID no longer says "likely counterfeit"; wording is a hedged note
- [x] **FIX-11**: A device behind a hub running at 480 Mbps or less has its limit attributed to the hub, not "use a faster port/cable"; when only the USB 2 companion of a dock enumerated, the verdict points at the missing SuperSpeed link/cable/host port, not the hub

### D-Bus interface (WIRE)

- [x] **WIRE-01**: A Devices6 wire design exists on paper: extensible `a{sv}`-style sections, a key/type/since table, a generic verdict shape (family, code, severity, culprit, facts), one `VerdictChanged`-style signal, grouped/"reconnected" change events, and a semantic-change ledger (PID, 240 W, DFP Host, active-only transport)
- [x] **WIRE-02**: The design decides how Devices5 and Devices6 are served; default: both side by side for at least one release, Devices5 tests unedited and frozen *(inferred)*
- [x] **WIRE-03**: `.planning/specs/DBUS-V6-CONSUMER-SPEC.md` is written after reading the usbee source (`notifier.js`, proxy, verdict rendering), states what usbee can delete (grouping, link-verdict logic) and the hub-depth/Thunderbolt-dock notes
- [x] **WIRE-04**: The daemon serves Devices6 (skeleton in the refactor phase, then every verdict family as it lands) next to Devices5 on one object path
- [x] **WIRE-05**: CHANGELOG documents every wire value change and new signal

### Model refactor (MODEL)

- [x] **MODEL-01**: Summaries are built in two passes from a pure `Topology` + `BuildContext` (ancestors, root hub, hub depth, TB route tree, Type-C/USB/DRM joins); old constructors remain as thin wrappers; firmware-derived joins attach facts but never alone name a culprit
- [x] **MODEL-02**: A verdict envelope and one generic snapshot-diff channel serve all verdict families
- [x] **MODEL-03**: `summary.rs` and `dbus.rs` are split into modules with no behavior change (goldens unchanged)
- [x] **MODEL-04**: Sysfs reader gains `read_bracketed` and `resolve_link` helpers (all sysfs reads still go through `sysfs::reader`)
- [x] **MODEL-05**: `watch::run_loop` accepts a configurable subsystem list and a timer wake, and the debounce has a maximum-latency cap so chatty events cannot starve refresh
- [x] **MODEL-06**: Hub depth ("via N hubs", raw and external) is exposed per device for consumers; the CLI keeps the full tree

### Battery-aware charging (CHG)

- [x] **CHG-01**: `sysfs/battery.rs` reads `/sys/class/power_supply` batteries and AC supplies by `type`/`scope` (never name globs, ignore `scope=Device`): status, capacity, `charge_control_end_threshold`, `charge_behaviour`, `charge_types`, `online`
- [x] **CHG-02**: Charging verdicts: battery full / not charging; charge limit reached (capacity at or above end threshold and Not charging); charger connected but running on battery; charging on hold; vendor limits without a numeric threshold are hedged, `Unknown` status is never a fault; replaces the old "often a battery charge limit" hedge
- [x] **CHG-03**: A 5 s hold filter before an "on battery" verdict applies only in the daemon and `--watch`; one-shot CLI never waits; `power_supply` is added to watch subscriptions with a coarse fingerprint that excludes `capacity`
- [x] **CHG-04**: Wording never claims UCSI figures are "delivered"
- [ ] **CHG-05** *(pending user decision: no trustworthy VID/PID rating data; Apple chargers report VID 0 in PD identity; left out of the Phase 4 plans)*: Charger hold-back hint: a charger whose offers are all at or below 3 A and whose partner VID/PID is in a small rating table (Apple 0x05AC, 65 W and up) with no e-marker read says "cable may be limiting charging", hedged *(inferred: ships in v0.13.x if the rating table is not ready)*

### Link verdicts, trust and names (LINK)

- [x] **LINK-01**: Thunderbolt/USB4 `rx_speed`/`tx_speed`/`rx_lanes`/`tx_lanes` are decoded into per-lane speed, width and generation class (labeled "class", never "Thunderbolt 4/5"); chain topology comes from the route string; XDomain entries are kept; `usb4_portN/connector` joins to a Type-C port when present
- [x] **LINK-02**: Per-port data-link verdict: min of host (root hub `usbN/speed`, `usb_capability` modes), cable (e-marker, TBT3 cable-mode VDO, max of fields) and device (BOS `max_capable_mbps`, TB `generation`) against the active rate (USB `speed` is already aggregate; multiply by lanes only for Thunderbolt)
- [x] **LINK-03**: Verdict codes `cableLimit`, `hostLimit`, `deviceLimit`, `hubLimit`, `degraded`, `unknownCable`, `cableContradictsActive` (both numbers), `blockedBySecurity`, and host-to-host (no culprit); drop limits far below the achieved rate; tie-break device, host, cable; multi-hop TB compares against the end device; ratio within 0.9..1.111 counts as the same tier
- [x] **LINK-04**: Cable trust grading with note vs warning flags (zero VID with clean VDO is a note; registered partner VID softens a blank e-marker VID unless a power brick; no flags when no VDOs were read), decode warnings (invalid VDO version, termination, EPR with 20 V max, reserved latency), plug type, EPR capable, latency; "known vendor" wording, not "registered"
- [x] **LINK-05**: A green "proven" cable state appears only when the cable was seen delivering its rated speed or power (data-link verdict plus PD contract); no red tier
- [x] **LINK-06**: E-marker silicon: a VID belonging to a chip maker (CPS, VIA, Injoinic, Hynetek, Cypress...) is reported as "e-marker chip by X"
- [x] **LINK-07**: Vendor names come from the system `usb.ids` (`$USBEEHIVE_USB_IDS`, `XDG_DATA_DIRS`, `/usr/share/hwdata`, `/usr/share/misc`) with the static table as fallback; tests inject the path; `identity/cert_stat` XID is decoded and shown
- [x] **LINK-08**: Optional user-fetched curated cable fingerprints file; nothing from USB-IF is bundled
- [x] **LINK-09**: DisplayPort lane count from `displayport/{configuration,pin_assignment}` (bracketed pin is current: C/E = 4 lanes, D = 2)

### Network (NET)

- [x] **NET-01**: `/sys/class/net` adapters (speed, duplex, carrier, operstate, statistics) join to their USB interface and parent `speed`; verdict `usbLinkLimits` from sysfs alone
- [x] **NET-02**: Optional `ethtool` feature (genetlink `LINKMODES_GET`, no root) adds `belowAdapterMaximum`; skipped under `--sysfs-root`; the carrier-change staleness is handled by timer refresh or documented

### Display (DISP)

- [x] **DISP-01**: Pure `src/edid/` parsers (base block, CTA, DisplayID, timing formulas, established timings) are ported with attribution headers, no-panic on malformed input, and a THIRD_PARTY_NOTICES entry
- [x] **DISP-02**: `sysfs/drm.rs` reads `/sys/class/drm/card*-*/edid` and connector facts
- [x] **DISP-03**: Display verdicts (fine, below monitor maximum, adapter limit, unknown mode) compare EDID top mode against the live mode from an optional `drm` feature (KMS `GETCRTC`, no root); otherwise `unknownMode`; never blame the cable unless proven; link rate and DSC stay unknown without root *(inferred: EDID facts plus B10 lanes are the floor; full verdict only if the KMS read is clean)*

### Live events (LIVE)

- [x] **LIVE-01**: Notification grouping in `usbeehived`: changed devices fold under their nearest changed ancestor (one event per dock); remove+add at the same location/name within the settle window pairs as "reconnected"; debounce lengthens from 500 ms to about 1.5 s; exposed as a new additive signal
- [x] **LIVE-02**: Mid-session fault hints from hub-port `over_current_count` deltas, `OVER_CURRENT_*` uevents and re-enumerations while the Type-C partner stays attached; suppressed across suspend/resume; never worded as "dropped N times"

### Output and release (OUT)

- [x] **OUT-01**: Output tags each fact by source (e-marker claim, charger claim, measured, database)
- [x] **OUT-02**: `--report` prints a Markdown cable report and a pre-filled issue URL for usbeehive's own repo (code-fenced, percent-encoded, length-capped, serials stripped) plus an issue template
- [x] **OUT-03**: The release gate from `AGENTS.md` passes (fmt, clippy default and all-features, tests incl. `--features dbus`, rustdoc both ways), version 0.13.0, CHANGELOG moved from Unreleased

## v2 Requirements

- **FUT-01**: Link-speed memory (docs/ROADMAP.md, undecided)
- **FUT-02**: Root-only DPCD / debugfs link rate and DSC
- **FUT-03**: Red "known bad" trust tier (needs evidence Linux cannot measure)
- **FUT-04**: usbee adoption of Devices6 (belongs to the usbee repo)

## Out of Scope

| Feature | Reason |
|---------|--------|
| AppleAccessoryIdentity, PDEvent/contract slots/RDO | RDO not in sysfs |
| Cable resistance, liquid detection, port-controller health counters | No Linux input or root/debugfs only |
| USB3SpeedCorroboration, PortNumberingCorrection, BuiltInPortGrouping, PortVisibilityTracker, power-source synthesis/SMC | macOS-specific workarounds |
| ChainDeviceAttribution, TunnelledDeviceGrouping | Linux USB tree is hierarchical (research notes TB3 docks with own xHCI as a caveat; handled in the consumer spec) |
| TB tunnel listing, CIOCableCapability, EthernetMedia, notification ledger, widgets, localisation | debugfs only or no Linux analogue |
| Upstream Pro CLI modes, `--no-usb-probe` | Proprietary, or usbeehive sends no control transfers |
| Bundling USB-IF certification data | Undocumented usb.org endpoints |
| usbee code changes | Separate repo and GSD project |
| zbus 6 | Needs Rust 1.89 and an API change |

## Traceability

Coverage: 50/50 v1 requirements mapped, each to exactly one phase (see `.planning/ROADMAP.md`).

| Requirement | Phase | Status |
|-------------|-------|--------|
| HARN-01 | Phase 1 | Complete |
| HARN-02 | Phase 1 | Complete |
| HARN-03 | Phase 1 | Complete |
| HARN-04 | Phase 1 | Complete |
| FIX-01 | Phase 1 | Complete |
| FIX-02 | Phase 1 | Complete |
| FIX-03 | Phase 1 | Complete |
| FIX-04 | Phase 1 | Complete |
| FIX-05 | Phase 1 | Complete |
| FIX-06 | Phase 1 | Complete |
| FIX-07 | Phase 1 | Complete |
| FIX-08 | Phase 1 | Complete |
| FIX-09 | Phase 1 | Complete |
| FIX-10 | Phase 1 | Complete |
| FIX-11 | Phase 3 | Complete |
| WIRE-01 | Phase 2 | Complete |
| WIRE-02 | Phase 2 | Complete |
| WIRE-03 | Phase 2 | Complete |
| WIRE-04 | Phase 3 | Complete |
| WIRE-05 | Phase 9 | Complete |
| MODEL-01 | Phase 3 | Complete |
| MODEL-02 | Phase 3 | Complete |
| MODEL-03 | Phase 3 | Complete |
| MODEL-04 | Phase 3 | Complete |
| MODEL-05 | Phase 3 | Complete |
| MODEL-06 | Phase 3 | Complete |
| CHG-01 | Phase 4 | Complete |
| CHG-02 | Phase 4 | Complete |
| CHG-03 | Phase 4 | Complete |
| CHG-04 | Phase 4 | Complete |
| CHG-05 | Phase 4 | Pending user decision |
| LINK-01 | Phase 5 | Complete |
| LINK-02 | Phase 5 | Complete |
| LINK-03 | Phase 5 | Complete |
| LINK-04 | Phase 5 | Complete |
| LINK-05 | Phase 5 | Complete |
| LINK-06 | Phase 5 | Complete |
| LINK-07 | Phase 5 | Complete |
| LINK-08 | Phase 5 | Complete |
| LINK-09 | Phase 7 | Complete |
| NET-01 | Phase 6 | Complete |
| NET-02 | Phase 6 | Complete |
| DISP-01 | Phase 7 | Complete |
| DISP-02 | Phase 7 | Complete |
| DISP-03 | Phase 7 | Complete |
| LIVE-01 | Phase 8 | Complete (hardware UAT pending) |
| LIVE-02 | Phase 8 | Complete (hardware UAT pending) |
| OUT-01 | Phase 9 | Complete |
| OUT-02 | Phase 9 | Complete |
| OUT-03 | Phase 9 | Complete |

---
*Requirements defined: 2026-12-07*
*Last updated: 2026-12-07 after initial definition*
