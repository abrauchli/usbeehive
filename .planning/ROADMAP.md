# Roadmap: usbeehive

## Milestones

- 🚧 **v0.13 WhatCable sync** - Phases 1-9 (in progress)

## Overview

Milestone v0.13 takes usbeehive from 0.12.1 to 0.13.0 by re-implementing the upstream WhatCable work that
has Linux inputs (`.planning/specs/WHATCABLE-SYNC.md`). It starts by pinning today's output in golden tests
and fixing the decode bugs that every later verdict reads, while the Devices6 wire contract is designed on
paper in parallel. One refactor phase then gives every summary a shared topology context and one verdict
envelope, fixes the hub-blind advice, and serves a Devices6 skeleton next to Devices5. After that, four
feature phases (charging, data link and trust, network, display) and a live-events phase each add a verdict
family to the CLI, JSON and Devices6, and can run in parallel. The last phase adds source labels and
`--report`, documents every wire change and cuts the release.

## v0.13 WhatCable sync (Phases 1-9)

**Phase Numbering:**
- Integer phases (1, 2, 3): Planned milestone work
- Decimal phases (2.1, 2.2): Urgent insertions (marked with INSERTED)

Decimal phases appear between their surrounding integers in numeric order.

- [x] **Phase 1: Golden harness and decode fixes** - Pin 0.12.1 output in golden tests, then fix the verified VDO, PID, classification, transport, escaping and wording bugs as reviewed golden diffs
- [x] **Phase 2: Devices6 interface design** - Decide the Devices6 wire contract, the semantic-change ledger and the usbee consumer spec on paper, in parallel with Phase 1
- [x] **Phase 3: Model refactor and Devices6 skeleton** - Topology and BuildContext, verdict envelope, module splits, watch-loop timer wake, hub depth and hub-aware data-rate advice; the daemon serves Devices6 next to Devices5
- [ ] **Phase 4: Battery-aware charging** - Charging verdicts that know battery state, charge limits and holds, plus the charger hold-back hint
- [x] **Phase 5: Thunderbolt link, data-link verdict and cable trust** - TB/USB4 link decode, a per-port data-link culprit, graded cable trust, e-marker silicon, `usb.ids` names and XID
- [ ] **Phase 6: Network adapters** - USB Ethernet adapters say when the USB link limits them
- [x] **Phase 7: Display and DisplayPort lanes** - DP lane count, EDID parsing and display verdicts without root
- [x] **Phase 8: Live events** - Grouped per-dock and "reconnected" daemon events, and hedged mid-session fault hints
- [x] **Phase 9: Output polish and release** - Source labels, `--report`, the CHANGELOG wire ledger and the 0.13.0 release gate (completed 2026-12-07)

## Phase Details

### Phase 1: Golden harness and decode fixes
**Goal**: Golden tests pin every CLI text and JSON rendering, and cable, partner and device facts match the USB-PD spec and the kernel. Each correction shows up as a reviewed golden diff.
**Depends on:** Nothing
**Requirements**: HARN-01, HARN-02, HARN-03, HARN-04, FIX-01, FIX-02, FIX-03, FIX-04, FIX-05, FIX-06, FIX-07, FIX-08, FIX-09, FIX-10
**Success Criteria** (what must be TRUE):
  1. `cargo test` renders the fixture trees through text and JSON and compares them byte for byte. It passes with no `usb.ids` on the host and with a different one. Setting the regenerate env var rewrites the goldens and fails the run. The 0.12.1 goldens are committed before the first fix, so every fix commit carries its own golden diff.
  2. `cargo +1.85 build --locked --all-features` succeeds and the CI MSRV job builds all features. The capture command, run on a real machine, writes a sysfs fixture tree (serials stripped) plus its reference JSON, and `usbeehive --sysfs-root <capture>` replays it.
  3. A PD 3.x 50 V cable shows 240 W with the EPR bit set and 100 W without it, and max-VBUS encodings 1 and 2 read as deprecated (20 V). The PD 2.0 vector `0x00402FB2` shows no 50 V or EPR claim and no reserved-bit flag. VBUS-through-cable appears only on active cables, and an active cable with bit 3 set (SOP'' controller) raises no reserved-bit flag. Reserved speed and current values show as reserved with a warning, not as USB 2.0 or the default.
  4. DFP product type 2 reads Host and 3 reads Power Brick, and the `pd.rs` test asserts this. `product_id` is the PID from Product VDO bits 31:16, on a fixture where it differs from bcdDevice. A cable the kernel reports as active is never shown as passive, and an SOP' identity whose ID header is not a cable (VPD) is not decoded as a cable. USB4 speed labels read "USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)" and "USB4 Gen 4 (80 Gbps, Thunderbolt 5 class)".
  5. `transport.dp_altmode` and `transport.tb` are true only for an active altmode, and the advertised fact lives under its own key. Control characters and bidi overrides in device-supplied strings print escaped in text output while JSON stays unchanged. A zero vendor ID gets a hedged note, never "likely counterfeit".
**Plans**: 7/7 plans executed

Plans:
- [x] 01-01-PLAN.md — Golden harness plus the 0.12.1 goldens for all 16 scenarios, committed before any fix (wave 1)
- [x] 01-02-PLAN.md — resolver 3, MSRV-compatible lock, CI msrv and docs jobs with all features (wave 1)
- [x] 01-03-PLAN.md — `--capture-sysfs` whitelist capture with serial stripping and replay round trip (wave 1)
- [x] 01-04-PLAN.md — FIX-01..04: revision-aware Cable VDO decoder, 240/100 W rule, reserved values and decode warning (wave 2)
- [x] 01-05-PLAN.md — FIX-05..07: DFP Host/Power Brick and USB4 labels, PID bits 31:16, cable classification and VPD decoder (wave 3)
- [x] 01-06-PLAN.md — FIX-08..10: partner altmode location and advertised keys, text escaping, hedged zero-VID note (wave 4)
- [x] 01-07-PLAN.md — Docs consolidation (AGENTS, README, CHANGELOG, Devices5 doc) and the phase release gate (wave 5)

### Phase 2: Devices6 interface design
**Goal**: The Devices6 wire contract, the semantic-change ledger and the usbee consumer spec are decided on paper. Each later phase then puts its data on the wire in a shape chosen once, instead of reshaping the wire per feature.
**Depends on:** Nothing
**Requirements**: WIRE-01, WIRE-02, WIRE-03
**Success Criteria** (what must be TRUE):
  1. A Devices6 design spec in `.planning/specs/` defines a small typed core plus extensible `a{sv}` sections. Its key/type/since table has an entry for every field this milestone adds: battery and charging, data link, Thunderbolt link, network, cable trust, e-marker silicon, vendor source, XID, hub depth, DP lanes, display, fault hints and source labels. It states that a published key never changes type and that a missing key means unknown.
  2. The spec defines one generic verdict shape (family, code, severity, culprit, facts), one `VerdictChanged`-style signal for all families, and a grouped change event with a "reconnected" kind. These replace the per-family signal pairs.
  3. A semantic-change ledger lists every key whose meaning or value domain changes: PID instead of bcdDevice, the 240 W cap, DFP Host, active-only transport flags, reserved values and hub-limited advice. Each entry gives the old meaning, the new meaning, and how Devices6 and the CHANGELOG carry it.
  4. The serving decision is recorded. Devices5 and Devices6 share one object path for at least one release, both fed the corrected values. Devices5 signatures stay byte-identical and its tests stay frozen.
  5. `.planning/specs/DBUS-V6-CONSUMER-SPEC.md` cites the usbee source it was written from (`notifier.js`, the D-Bus proxy, verdict rendering). It lists what usbee can delete (notification grouping, link-verdict logic) and usbee's uses of every ledger key, and covers `recursiveUnpack()`, hub depth, and Thunderbolt docks with their own xHCI.
**Plans**: 4 plans

Plans:
- [x] 02-01-PLAN.md — Design spec sections 1-6: typed core plus sections, typing rules, enum tokens, key/type/since table, Devices5 to Devices6 mapping
- [x] 02-02-PLAN.md — Design spec sections 7-13: verdict envelope, VerdictChanged/DevicesChanged, semantic-change ledger, serving decision, introspection XML, worked example, hand-off
- [x] 02-03-PLAN.md — Consumer spec sections 1-7: usbee sources, required changes, deletions, ledger-key use, recursiveUnpack(), hub depth, Thunderbolt docks
- [x] 02-04-PLAN.md — Consumer spec sections 8-11: key map, v5/v6 transition, ordered usbee change list; cross-check of both specs

**UI hint**: no

### Phase 3: Model refactor and Devices6 skeleton
**Goal**: Every summary is built from one shared topology context with one verdict envelope. Hub-limited devices get the right culprit, and the daemon serves Devices6 next to Devices5. The feature phases that follow can then run in parallel without editing the same builder.
**Depends on:** Phase 1, Phase 2
**Requirements**: MODEL-01, MODEL-02, MODEL-03, MODEL-04, MODEL-05, MODEL-06, WIRE-04, FIX-11
**Success Criteria** (what must be TRUE):
  1. `summary.rs` and `dbus.rs` are split into modules, and summaries are built in two passes from `Topology` and `BuildContext`. After that, all goldens and existing tests pass unchanged apart from the reviewed hub-attribution diffs, and the old constructors still compile as thin wrappers. The new `read_bracketed` and `resolve_link` helpers live in `sysfs::reader`, and all new reads go through it.
  2. A SuperSpeed device behind a USB 2.0 hub is told the hub limits it, not "use a faster port or cable". In a dock fixture where only the USB 2 companion hub enumerated, the verdict points at the missing SuperSpeed link (cable or host port), not at the hub.
  3. Every USB device reports its hub depth, raw and external, in JSON and on Devices6, and the CLI tree still shows every hub.
  4. Introspecting the running daemon shows `org.usbeehive.Devices5` and `org.usbeehive.Devices6` on the same object path. Devices6 lists the existing charging and data-rate verdicts through the generic envelope and emits one verdict signal when a verdict appears or clears. The unedited Devices5 tests pass.
  5. Under a continuous stream of udev events the watch loop still refreshes within its maximum-latency cap. A requested timer wake triggers a refresh even with no udev event.
**Plans**: 10/10 plans executed

Plans:
- [x] 03-01-PLAN.md — Split `summary.rs` into `summary/{mod,usb,typec}.rs`, goldens unchanged (wave 1)
- [x] 03-02-PLAN.md — Split `dbus.rs` into `dbus/{mod,state,v5,emit}.rs`, pure Devices5 emission plan, Devices5 property allowlist (wave 1)
- [x] 03-03-PLAN.md — `read_bracketed` and `resolve_link` reader helpers; all USB and Type-C reads through the reader (wave 1)
- [x] 03-04-PLAN.md — `run_loop_with`: subsystem list, timer wake, 5 s max-latency cap; daemon on the new loop (wave 2)
- [x] 03-05-PLAN.md — `Topology` and `BuildContext`, two-pass build, raw and external hub depth (wave 2)
- [x] 03-06-PLAN.md — Verdict envelope, charging/data_rate/hub_power producers, generic verdict diff channel (wave 3)
- [x] 03-07-PLAN.md — FIX-11: hub culprit and missing-SuperSpeed-companion attribution, two new golden scenarios (wave 4)
- [x] 03-08-PLAN.md — Devices6 interface next to Devices5: core, identity and verdicts sections, Generation, both signals (wave 4)
- [x] 03-09-PLAN.md — Devices6 link, topology, power, typec, cable, trust and kernel sections; final Features (wave 5)
- [x] 03-10-PLAN.md — Live-bus smoke script, docs and Devices5 deprecation note, phase release gate (wave 6)

### Phase 4: Battery-aware charging
**Goal**: Charging verdicts know the system battery state. A laptop at its charge limit, on hold or full is no longer reported as a charger, cable or sink problem.
**Depends on:** Phase 3
**Requirements**: CHG-01, CHG-02, CHG-03, CHG-04, CHG-05
**Success Criteria** (what must be TRUE):
  1. Each battery fixture gets the right charging verdict. A numeric end threshold gives "charge limit reached" with the percentage, and a firmware-only limit (`charge_types` `[Long_Life]`) gives a hedged "battery-saver limit set by firmware". `charge_behaviour` `[inhibit-charge]` gives "charging on hold", `Full` gives "battery full", `Unknown` status is not a fault, and no battery keeps the previous verdict. The old "often a battery charge limit" hedge is gone.
  2. Power supplies are chosen by `type` and `scope`. A HID mouse battery (`scope=Device`) is skipped without reading its other attributes, and `ACAD`, `macsmc-battery` and a two-battery ThinkPad are handled.
  3. "Charger connected but running on battery" appears in `usbeehived` and `--watch` only after the condition has held for 5 s, while one-shot `usbeehive` answers at once. A battery capacity change alone emits no change signal. Battery state and the new verdicts appear on Devices6.
  4. No output says UCSI power figures are "delivered" or "measured".
  5. The hedged "cable may be limiting charging" hint appears for a charger whose offers are all 3 A or less, whose partner VID/PID is in the rating table, and whose cable had no e-marker read.
**Plans**: 4/4 plans executed

Plans:
- [x] 04-01-PLAN.md — CHG-01: power-supply reader by `type`/`scope`, `BatteryState` on Type-C summaries, Devices6 `battery` section and `FEATURES` entry, capture of batteries (wave 1)
- [x] 04-02-PLAN.md — CHG-02, CHG-04: battery-aware `charging` rule list and codes, "offers" wording with Devices5 byte-identical, six battery goldens and the delivered/measured scan (wave 2)
- [x] 04-03-PLAN.md — CHG-03: 5 s on-battery hold in `usbeehived` and `--watch`, `power_supply` subscriptions, capacity-free fingerprint, docs and the release gate (wave 3)
- [x] 04-04-PLAN.md — CHG-02: real-hardware findings, no bogus active PDO from a UCSI voltage reading, PPS power from the maximum voltage (wave 3)

CHG-05 (criterion 5) is not planned: pending user decision (D-16).

### Phase 5: Thunderbolt link, data-link verdict and cable trust
**Goal**: Each USB-C and Thunderbolt port says which party limits its data link (host, cable, device or hub) and shows the numbers behind it. Each cable carries a graded, honestly worded trust report with real vendor and e-marker chip names.
**Depends on:** Phase 3
**Requirements**: LINK-01, LINK-02, LINK-03, LINK-04, LINK-05, LINK-06, LINK-07, LINK-08
**Success Criteria** (what must be TRUE):
  1. Thunderbolt/USB4 routers and XDomain (host-to-host) peers appear with per-lane speed, lane width, chain position from the route string, and a generation class labeled like "USB4 40 Gbps (Thunderbolt 4 class)", never "Thunderbolt 4". A Type-C port shows its Thunderbolt route when `usb4_portN/connector` resolves.
  2. Across the fixtures, the per-port data-link verdict produces each of `cableLimit`, `hostLimit`, `deviceLimit`, `hubLimit`, `degraded`, `unknownCable`, `cableContradictsActive` (with both numbers), `blockedBySecurity` and host-to-host (no culprit), in the CLI, JSON and Devices6. A Gen 2x2 device (`speed=20000`, `rx_lanes=2`) counts as 20 Gbps, and a TB3 cable linked at 20 Gb/s per lane never gets `cableLimit`.
  3. The cable trust report shows graded note and warning flags: zero VID with a clean VDO is a note, and no flags appear when no VDOs were read. It shows decode warnings, plug type, EPR capability and latency, and says "known vendor", not "registered". The green "proven" state appears only after the data-link verdict or the PD contract showed the cable meeting its rating, worded as negotiated and never as delivered. There is no red tier.
  4. A cable whose VID belongs to an e-marker chip maker reads "e-marker chip by X". Vendor names come from the system `usb.ids` (`$USBEEHIVE_USB_IDS`, `XDG_DATA_DIRS`, `/usr/share/hwdata`, `/usr/share/misc`) with the static table as fallback, and goldens stay independent of the host. The `cert_stat` XID is shown as the cable's claim.
  5. When a user-fetched cable fingerprints file is present, matching cables are named from it. The crate bundles nothing from USB-IF.
**Plans**: 5 plans

Plans:
- [x] 05-01-PLAN.md — Thunderbolt routers and XDomain peers as `tb:` entries, Devices6 link/chain keys, Devices5 filter (wave 1)
- [x] 05-02-PLAN.md — `datalink.rs` classifier and the USB per-port data-link verdict, per-code goldens (wave 2)
- [x] 05-03-PLAN.md — `usb4_portN` port join, `topology.via`, Thunderbolt data link, TBT3 cable VDO, security and host-to-host codes (wave 3)
- [x] 05-04-PLAN.md — Graded cable trust (`trust.rs`), conformance decode warnings, e-marker silicon, evidence-only "proven" (wave 4)
- [x] 05-05-PLAN.md — `usb.ids` names, XID claims, user-fetched fingerprints, docs and release gate (wave 5)

### Phase 6: Network adapters
**Goal**: USB Ethernet adapters report whether the USB link is what limits their throughput.
**Depends on:** Phase 3
**Requirements**: NET-01, NET-02
**Success Criteria** (what must be TRUE):
  1. A USB Ethernet adapter shows speed, duplex, carrier and operstate next to its USB device. A 2.5 GbE adapter on a 480 Mbps link gets `usbLinkLimits` from sysfs alone, in the CLI, JSON and Devices6. A down interface (`speed` -1), wireless interfaces, and PCIe or Thunderbolt NICs get no USB verdict.
  2. With the optional `ethtool` feature, an adapter linked below its supported maximum gets `belowAdapterMaximum` without root, naming cable, switch and router together. The probe is skipped under `--sysfs-root`, and `--no-default-features --features cli,sysfs` still builds.
  3. A carrier or speed change reaches the daemon through the timer refresh, or the README documents how stale the network verdict can get.
**Plans**: 3/3 plans executed

Plans:
- [x] 06-01-PLAN.md — NET-01 core: `NetAdapter` model, `class/net` USB join, `usb_link_limits` verdict, CLI tree/list/JSON, six `net_*` golden scenarios (wave 1)
- [x] 06-02-PLAN.md — Devices6 `network` section and `verdicts.network`, Devices6-only carrier/speed fingerprint, daemon `net` uevents and 5 s timer (wave 2)
- [x] 06-03-PLAN.md — NET-02 `ethtool` feature (rustix genetlink LINKMODES_GET, live-root gate), `below_adapter_maximum`, docs and phase release gate (wave 3)
**UI hint**: no

### Phase 7: Display and DisplayPort lanes
**Goal**: Users see whether an external monitor on USB-C gets its best mode and how many DisplayPort lanes it uses. This works without root, and the cable is never blamed on a guess.
**Depends on:** Phase 3
**Requirements**: LINK-09, DISP-01, DISP-02, DISP-03
**Success Criteria** (what must be TRUE):
  1. A Type-C port with DisplayPort active shows its lane count from the bracketed pin assignment (C or E = 4 lanes, D = 2). No lane count is shown when DisplayPort is only advertised.
  2. Each connected external monitor appears with its EDID facts (name, top mode), parsed by pure `src/edid/` parsers that never panic on truncated, bad-checksum or over-long input. The ported files carry attribution headers, and `THIRD_PARTY_NOTICES` has the edid-decode entry.
  3. With the `drm` feature and seat access, the display verdict compares the live KMS mode with the EDID top mode and reads fine, below monitor maximum, or adapter limit. Without access, without the feature, or under `--sysfs-root`, it reads unknown mode.
  4. Link rate and DSC stay unknown, and no display verdict names the cable unless proven. Display verdicts appear in the CLI, JSON and Devices6.
**Plans**: 1/5 plans executed

Plans:
- [x] 07-01-PLAN.md — LINK-09: DP lane count from the entered altmode's pin assignment, CLI/Devices6/capture, two golden scenarios (wave 1)
- [x] 07-02-PLAN.md — DISP-01: EDID base block, DMT/VIC tables, GTF/CVT port, zeroed-serial fixture, THIRD_PARTY_NOTICES (wave 1)
- [x] 07-03-PLAN.md — DISP-01: CTA and DisplayID parsers, native-picture top mode (D-05a), no-panic suite (wave 2)
- [x] 07-04-PLAN.md — DISP-02: `drm:` display entries in CLI and Devices6, Devices5 frozen, daemon watches drm, Type-C join (wave 3)
- [x] 07-05-PLAN.md — DISP-03: display verdict, `drm` feature KMS live read, CI and docs, release gate (wave 4)

### Phase 8: Live events
**Goal**: The daemon reports one grouped event per dock and pairs quick replugs as reconnections. It flags a connection that misbehaved mid-session without overstating the evidence.
**Depends on:** Phase 3
**Requirements**: LIVE-01, LIVE-02
**Success Criteria** (what must be TRUE):
  1. Plugging or unplugging a dock with several child devices emits one grouped Devices6 change event rooted at the dock, while Devices5 keeps its per-device signals.
  2. Removing and re-adding a device at the same location with the same name inside the settle window emits one "reconnected" event, not a remove and an add. The daemon debounce is about 1.5 s.
  3. A hub-port `over_current_count` increase, an `OVER_CURRENT_*` uevent, or a re-enumeration (a new device number at the same location) while the Type-C partner stays attached produces a hedged hint such as "the connection was re-established during this session", never "dropped N times". The one-shot CLI shows no hint.
  4. No fault hint appears for events around suspend and resume.
**Plans**: 6/6 plans executed (hardware UAT pending)

Plans:
- [x] 08-01 grouping core and `SnapshotDiff.reenumerated` (wave 1)
- [x] 08-02 fault tracker, resume detector, over-current reader (wave 1)
- [x] 08-03 `fault` verdict, kernel keys, manager hook (wave 2)
- [x] 08-04 `reconnected` events and resume reason (wave 2)
- [x] 08-05 daemon wiring, 1.5 s debounce, end-to-end tests (wave 3)
- [x] 08-06 smoke, docs, release gate (wave 4)

### Phase 9: Output polish and release
**Goal**: Users can tell a cable's or charger's claim from a measurement in every output and can turn an odd cable into a ready-to-file report. usbeehive 0.13.0 ships with every wire change documented.
**Depends on:** Phase 4, Phase 5, Phase 6, Phase 7, Phase 8
**Requirements**: OUT-01, OUT-02, OUT-03, WIRE-05
**Success Criteria** (what must be TRUE):
  1. Every fact in the text, JSON and Devices6 output carries its source (e-marker claim, charger claim, measured or negotiated, database), and the goldens pin it.
  2. `usbeehive --report` prints a Markdown cable report and a pre-filled issue URL for usbeehive's repository, and posts nothing. Device strings are code-fenced, the URL is percent-encoded and length-capped, and serials are stripped. `.github/ISSUE_TEMPLATE/cable-report.yml` exists.
  3. The CHANGELOG lists every semantic-ledger entry (PID, 240 W, DFP Host, active-only transport flags and the rest), the Devices6 interface and every new signal.
  4. The `AGENTS.md` pre-release gate passes: fmt, clippy with default and all features, tests including `--features dbus`, and rustdoc both ways. `Cargo.toml` reads 0.13.0, and the Unreleased CHANGELOG section has moved to 0.13.0.
**Plans**: 7/7 plans complete

Plans:
- [x] 09-01-PLAN.md — F6 no trailing blank line, F3 shared hot-plug subsystem list, F4 spec 12(c) fix, F8 TB/DRM pairing limitation (wave 1)
- [x] 09-02-PLAN.md — F7 realistic cable latency in goldens, F1 distrusted UCSI contract withheld plus `power.contract_trusted` (wave 2)
- [x] 09-03-PLAN.md — F2 charge start threshold, `charge_paused` code, new battery golden (wave 3)
- [x] 09-04-PLAN.md — F5 DisplayID-preferred top mode (Studio Display 5K), tile guard, new display golden (wave 4)
- [x] 09-05-PLAN.md — OUT-01 fact sources: `sources.rs`, Devices6 `sources` section, CLI tags and JSON `sources` (wave 5)
- [x] 09-06-PLAN.md — OUT-02 `usbeehive --report`, report goldens, `cable-report.yml` issue form (wave 6)
- [x] 09-07-PLAN.md — WIRE-05 CHANGELOG ledger audit, README/AGENTS refresh, 0.13.0 bump, full gate, release commit (wave 7)
**UI hint**: no

## Parallelism

```
Phase 1 ──┐
          ├──► Phase 3 ──┬──► Phase 4 ─────────────────┐
Phase 2 ──┘              ├──► Phase 5 (serial gate) ───┤
                         ├──► Phase 6 ─────────────────┼──► Phase 9
                         ├──► Phase 7 ─────────────────┤
                         └──► Phase 8 ─────────────────┘
```

- **Phases 1 and 2 run in parallel.** Phase 2 writes only `.planning/specs/`, and Phase 1 writes `src/`, `tests/` and CI. Phase 2's ledger takes the value changes from the spec, so it doesn't wait for Phase 1's code.
- **Phase 3 is the single chokepoint.** It needs Phase 1's goldens to prove the refactor changes nothing, and Phase 2's envelope and wire shape.
- **Phases 4, 6 and 7 are independent** of each other and of Phase 5 once Phase 3 has landed. Run each in its own worktree.
- **Phase 5 is the longest serial chain** (TB link decode, then the data-link verdict, then the "proven" trust state) and gates the milestone, so start it first after Phase 3. Inside it, trust flags, e-marker silicon, `usb.ids` names and the fingerprints file don't need the data-link verdict and can run in a parallel wave. Only the "proven" state waits.
- **Phase 8 needs only Phase 3** and can run alongside 4-7. It prefers to land after Phase 5 so its grouping fixtures include Thunderbolt and XDomain ids; that is a scheduling preference, not a dependency.
- **Phase 9 runs last.**
- **Merge points.** The parallel phases all touch the golden files, the Devices6 key table and the CHANGELOG Unreleased section. Merge one worktree at a time and re-review the regenerated goldens after each merge.

Critical path: Phase 1, Phase 3, Phase 5, Phase 9.

## Notes

- **Hardware UAT.** The dev box has no Type-C, PD or Thunderbolt hardware, and the user's UCSI laptop exposes no partner or cable identity. Fixture tests carry the e-marker, trust, hold-back hint and DP-lane work. Hardware UAT on the laptop needs the user; it covers battery verdicts (Phase 4), whatever UCSI exposes (Phases 5 and 7) and live events (Phase 8). Each phase records which hardware class its UAT covered. The `yogi-charging*.json` captures stay untracked.
- **Research flags.**
  - Phase 5: TB `rx_speed` format and lane counts, XDomain sysfs, the TBT3 cable-mode VDO and Active Cable VDO2 bits (check against kernel `pd_vdo.h`), and the `usb_capability` format.
  - Phase 4: the vendor charge-limit attribute inventory.
  - Phase 7: the scope of the EDID port. Research already confirmed that KMS `GETCRTC` reads the live mode without root.
  - Phase 2 needs the usbee source, not web research. Phases 1, 3, 6 and 9 follow standard patterns.
- **Corrections already folded into the requirements.** The USB active rate is `speed` as-is; lanes multiply only for Thunderbolt (LINK-02). Hub attribution checks the hub's SuperSpeed twin (FIX-11). Thunderbolt docks with their own xHCI form a separate USB tree, which the consumer spec covers (WIRE-03).
- **UI hints.** No phase has a graphical frontend; usbee (the GNOME extension) is out of scope. Phases 2, 6 and 9 match the UI keyword gate only through "interface" (D-Bus or network interface), so they carry `**UI hint**: no`.

## Progress

**Execution Order:**
Phases 1 and 2 in parallel, then 3, then 4, 5, 6, 7 and 8 in parallel (5 first), then 9.

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Golden harness and decode fixes | 7/7 | In Progress | - |
| 2. Devices6 interface design | 4/4 | Complete | 2026-12-07 |
| 3. Model refactor and Devices6 skeleton | 10/10 | In Progress | - |
| 4. Battery-aware charging | 4/4 | In Progress | - |
| 5. Thunderbolt link, data-link verdict and cable trust | 5/5 | Complete (hardware UAT pending) | 2026-12-07 |
| 6. Network adapters | 3/3 | In Progress | - |
| 7. Display and DisplayPort lanes | 5/5 | In Progress | - |
| 8. Live events | 6/6 | Complete (hardware UAT pending) | 2026-12-07 |
| 9. Output polish and release | 7/7 | Complete    | 2026-12-07 |
