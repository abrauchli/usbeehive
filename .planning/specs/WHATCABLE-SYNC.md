# WHATCABLE-SYNC — Linux re-implementation of upstream WhatCable work

> **Status:** milestone input. Survey of `darrylmorley/whatcable` from `main`
> (5a15e244, 2026-05-12) to `origin/main` (32c85575, 2026-12-07); 978 commits,
> all titled "Mirror from private", so the survey went by source diff, not
> history. Local checkout: `~/projects/oss/whatcable` — read files with
> `git -C ~/projects/oss/whatcable show origin/main:<path>`.
>
> usbeehive is a separate Linux product that re-implements ideas, not screens.
> Upstream's public code is MIT (proprietary Pro plugins are not in the public
> repo). Darryl and Andreas cross-link the projects. Keep the attribution
> header convention from AGENTS.md on files derived from upstream logic, and
> add a THIRD_PARTY_NOTICES entry if EDID timing formulas are ported from
> edid-decode (MIT, see upstream `THIRD_PARTY_NOTICES.md`).

Scope is everything below except the **Skip** list. Bug fixes first: later
items (cable DB lookup, trust grading, data-link verdicts) depend on them.

## A. Bug fixes (all verified against the source on 2026-12-07)

1. **Cable VDO decode (`src/pd.rs`, USB-PD R3.2 Tables 6.42/6.43).** Compare
   upstream `Sources/WhatCableCore/PD/USBPDVDO.swift`.
   - Max VBUS encodings 1 and 2 decode as 30V / 40V (`pd.rs:273-278`); both
     are *deprecated → 20V*. Only 3 = 50V.
   - Max power = 50V × 5A = 250W (`pd.rs:280`). Cap the delivery voltage at
     48V → 240W. 250W is also baked into `pd.rs:26`, `pd.rs:339-345` tests,
     `cable.rs:156`, `README.md:140`, and feeds `diagnostic.rs:89`.
   - VBUS-through-cable bit 4 is read for passive cables (`pd.rs:284`), where
     it is reserved; only valid for active cables.
   - Reserved-bits mask (`pd.rs:242-249`) flags bit 3 on active cables, but
     bit 3 is "SOP'' Controller Present" there → false `reserved_bits`
     trust flag on normal active cables. On a passive cable bit 3 set is an
     "active-layout contradiction" (upstream `USBPDSOP.hasActiveLayoutContradiction`).
   - Reserved speed (5-7) and current (3) values are silently mapped to
     USB 2.0 / default (`pd.rs:261-272`); keep them visible and warn.
   - DFP product type (`pd.rs:185-191`): 2 = Host (not Peripheral), 3 =
     Power Brick (dropped today). The test at `pd.rs:308` asserts the wrong
     mapping — fix the test.
   - Speed labels: "USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)" /
     "USB4 Gen 4 (80 Gbps, Thunderbolt 5 class)" (cosmetic).
2. **Product ID (`src/sysfs/typec.rs:32`).** `product_id = product & 0xFFFF`
   reads bcdDevice; the USB PID is bits 31:16 of the Product VDO. Fixture
   `tests/typec_pd_scenarios.rs:65` (`0x12A8_0001`) hides it. Prerequisite
   for any VID+PID lookup.
3. **Active/passive classification (`cable.rs:101-108`).** The e-marker
   always overrides the kernel `cable/type`, so a kernel "active" can be
   downgraded to passive. Port upstream `Cable/CableClassification.swift`:
   never downgrade a cable that claims active; a passive-claiming VDO with
   bit 3 set counts as evidence of active. Also decode the cable VDO only
   when the ID header says it is a cable (upstream issue #542); add the VPD
   VDO decoder.
4. **Hub-blind data-rate advice (`usb.rs:307`, `bos.rs:815-831`).**
   `UsbDevice::data_rate` ignores ancestors, so a SuperSpeed device behind a
   480 Mbps hub (docks' USB 2.0 companion hubs) is told "move it to a faster
   port or use a cable that supports it". Detect a ≤480 Mbps ancestor hub and
   attribute the limit to the hub (upstream saw 130 such cases in its corpus).
5. **Advertised ≠ active (`summary.rs:964-976`).** `transport.dp_altmode` and
   `transport.tb` are set when the partner *advertises* SVID 0xFF01 / 0x8087
   and never check the altmode's `active`. Keep the "advertised" fact under a
   distinct key if consumers need it; the transport flag means active.
6. **Terminal injection (`src/output.rs`).** Device-supplied strings
   (product, manufacturer, `display_name()` at `output.rs:321`) go to stdout
   unescaped. Port upstream `Output/TerminalFieldEncoder.swift`: escape C0/C1
   controls and bidi overrides in text output (JSON is already escaped).
7. **Zero-VID wording (`output.rs:78`).** "likely counterfeit" for a zero
   vendor ID is too strong per upstream's corpus; see B5.

## B. Features to re-implement for Linux

1. **Battery-aware charging verdicts.** Upstream `Power/ChargingDiagnostic.swift`,
   `BatteryChargeState.swift`, `ChargerHeldOffHold.swift`. New
   `sysfs/battery.rs` reading `/sys/class/power_supply/{BAT*,AC*,ADP*}`:
   `status` (Charging / Discharging / Not charging / Full), `capacity`,
   `charge_control_end_threshold`, `charge_behaviour` (`inhibit-charge`,
   `force-discharge`), `online`; ignore `scope=Device` supplies. Verdicts:
   battery full / not charging; charge limit reached (capacity ≥ end
   threshold and Not charging); charger connected but running on battery;
   charging on hold. Replaces today's hedge "often a battery charge limit"
   (`diagnostic.rs:122,134`). Add `power_supply` to the watch subscriptions
   (`watch.rs:64-67`) and a ~5 s hold before an "on battery" verdict.
2. **Per-port data-link verdict.** Upstream `USB/DataLinkDiagnostic.swift`.
   Three-way min of host (root hub `usbN/speed`, `typec/portN/usb_capability`
   when present), cable (e-marker VDO) and device (BOS `max_capable_mbps`, TB
   router `generation`) against the active rate (device `speed` ×
   `rx_lanes`, TB `rx_speed` × `rx_lanes`). Verdicts usbeehive lacks:
   `cableLimit`, `hostLimit`, `deviceLimit` ("not a cable problem"),
   `degraded` (no single culprit), `unknownCable`, `cableContradictsActive`
   (report both numbers), `blockedBySecurity` (USB or TB `authorized=0`),
   host-to-host (never name a culprit). Rules: drop a host/device limit far
   below the rate already achieved; tie-break device > host > cable; on
   multi-hop TB chains compare against the end device (route depth).
   Extends `bos.rs` `DataRateAssessment` and the existing partner↔USB link.
3. **Thunderbolt / USB4 link details.** `sysfs/thunderbolt.rs:50` already
   stores but never decodes `rx_speed`, `tx_speed`, `rx_lanes`, `tx_lanes`.
   Decode per-lane speed, width, generation (TB3/TB4/TB5); chain topology
   from the route string; keep XDomain (`DEVTYPE=thunderbolt_xdomain`,
   host-to-host) entries instead of dropping them for lacking `generation`;
   `usb4_portN/connector` → Type-C port join when present.
4. **Network adapters.** Upstream `Network/NetworkAdapter.swift`,
   `NetworkBottleneck.swift`. `/sys/class/net/*/{speed,duplex,carrier,operstate,statistics/*}`
   with `device` → USB interface → parent `speed`. Verdicts: USB link limits
   Ethernet (`usbLinkLimits`, sysfs alone); below adapter maximum
   (`belowAdapterMaximum`, ethtool netlink `LINKMODES_GET`, no root — optional).
5. **Cable trust grading.** Upstream `Cable/CableTrustReport.swift`,
   `CableTrust.swift`. Graded flags (note vs warning): zero VID with a clean
   VDO is a note; a registered VID on the partner side softens a blank
   e-marker VID unless that partner is a power brick; no flags when no VDOs
   were read. Add decode warnings (invalid VDO version, invalid termination,
   EPR claimed with 20V max VBUS, reserved latency), plug type (bits 19..18),
   EPR capable (bit 17), latency. Green "proven" state when the cable has
   been seen delivering its rated speed or power (data-link verdict + PD
   contract).
6. **E-marker silicon.** Upstream `Database/EmarkerSilicon.swift`: when the
   VID belongs to an e-marker chip maker (CPS, VIA, Injoinic, Hynetek,
   Cypress…), say "e-marker chip by X" rather than naming X as the brand.
7. **Vendor names and certification.** Replace the 54-entry `vendor.rs` table
   with the system `usb.ids` (`/usr/share/hwdata/usb.ids`, `/usr/share/misc/usb.ids`;
   respect `XDG_DATA_DIRS`), keeping the static table as fallback. Decode
   `identity/cert_stat` (XID) and show it. Curated cable fingerprints
   (upstream `data/known-cables.md`, MIT) and a USB-IF certification list are
   an *optional, user-fetched* data file — the USB-IF data comes from
   undocumented usb.org endpoints, so do not bundle it.
8. **Notification grouping in `usbeehived`.** Upstream
   `WhatCableNotifications/USBDeviceChangeGrouper.swift`,
   `DeviceDiffSequencer.swift`. `SnapshotDiff` (`sysfs/manager.rs:42-108`) is
   flat. Fold changed devices under their nearest changed ancestor (one event
   per dock), pair remove+add at the same location/name within the settle
   window as "reconnected", lengthen the daemon debounce from 500 ms
   (`usbeehived.rs:125`) to ~1.5 s. Expose as a new *additive* D-Bus signal;
   the GNOME extension (`~/projects/oss/usbee`) consumes it later — out of
   scope here beyond a consumer note in `.planning/specs/`.
9. **Hub collapsing for consumers.** Add a hub-depth / "via N hubs" property so
   the extension can hide hubs; the CLI keeps the full tree.
10. **DisplayPort lane count.** `/sys/bus/typec/devices/port*-partner.N/displayport/{configuration,pin_assignment}`;
    the bracketed pin is current: C/E → 4 lanes, D → 2 lanes (Linux reports
    this directly; upstream `DisplayPortLaneConfig` must guess).
11. **Display diagnostic, Linux-sized.** Port the pure EDID parsers (upstream
    `Display/EDIDBaseBlockParser`, `EDIDCTAParser`, `EDIDDisplayIDParser`,
    `EDIDTimingFormulas`, `EDIDEstablishedTimings`) reading
    `/sys/class/drm/card*-*/edid`. Verdicts: fine, below monitor maximum,
    adapter limit, unknown mode. Compare EDID top mode against the live mode
    (`/sys/class/drm/*/modes` is the list, not the live mode — find an
    unprivileged source or report unknown). Lane count from B10. Link rate and
    DSC via `/dev/drm_dp_aux*` DPCD or amdgpu debugfs only when readable
    (root), otherwise stay at `unknownMode`. Keep upstream's hedged wording:
    never blame the cable unless proven.
12. **Mid-session fault hints.** No Type-C fault counters on Linux. Track per
    connection: hub port `over_current_count` deltas (+ `OVER_CURRENT_*`
    uevents) and USB re-enumerations while the Type-C partner stays attached.
    Never word it as "dropped N times".
13. **Charger hold-back hint.** Charger whose offers are all ≤3 A and whose
    partner VID/PID is in a small rating table (Apple 0x05AC first; ≥65 W
    models) with no e-marker read → "cable may be limiting charging". Hedged
    wording, complements `CableNoEMarker` (`diagnostic.rs:100-120`).
14. **Source labelling in output.** Upstream `Output/BulletGroup.swift`: tag
    each fact by source (e-marker claim, charger claim, measured, database).
15. **`--report`.** Markdown cable report + pre-filled GitHub issue URL for
    usbeehive's own repo (upstream `Cable/CableReport.swift`).
16. **Golden output tests.** Upstream `FormatterGoldenOutputTests.swift`:
    `tests/fixture_builder.rs` trees rendered through text and JSON, compared
    byte for byte, regenerate via an env var that fails the run on purpose,
    version string normalised.

## Skip (no Linux input or macOS-only workarounds)

AppleAccessoryIdentity, PDEvent/PDContractSlot/RDO (RDO not in sysfs),
cable resistance estimation, port-controller health counters (debugfs/root
only), liquid detection, USB3SpeedCorroboration, PortNumberingCorrection,
BuiltInPortGrouping, PortVisibilityTracker, power-source synthesis/merge/SMC,
ChainDeviceAttribution and TunnelledDeviceGrouping (the Linux USB tree is
already hierarchical), TB tunnel listing (debugfs), CIOCableCapability,
EthernetMedia, notification delivery ledger, widgets, localisation, upstream
Pro CLI modes (`--dashboard`, `--monitor`, `--test-kit`), `--no-usb-probe`
(usbeehive sends no control transfers).

## Constraints

- AGENTS.md conventions: sysfs reads only via `sysfs::reader`; missing paths
  → `None`, never panic; serde for anything in `--json`; feature gating.
- Optional kernel attributes (`connector`, `usb_capability`, ethtool,
  DPCD) are read only when present; nothing requires root by default.
- D-Bus: changes to existing wire values (240 W cap, DFP Host) and new
  signals are documented in CHANGELOG.

## D-Bus interface revision (user direction, 2026-12-07)

The user allows an interface bump (`org.usbeehive.Devices5` → `Devices6`)
and wants it designed deliberately: if the version increments anyway, use
the opportunity to fix whatever else is awkward on the wire. Plan an early
**interface design phase** that:

- Collects every wire change this milestone implies: battery state and the
  new charging verdicts (B1), the per-port data-link verdict with culprit
  (B2), TB link details (B3), network adapters (B4), graded trust flags with
  severity (B5), e-marker silicon / vendor source / XID (B6-B7), grouped and
  "reconnected" change events (B8), hub depth (B9), DP lanes and display
  verdicts (B10-B11), fault hints (B12), source labels (B14), and the bug-fix
  value changes (240 W, DFP Host, active-only transport flags).
- Reviews the current interface for other warts worth fixing in the same
  bump: `src/dbus.rs`, the history in CHANGELOG (Devices1 → Devices5), and
  `.planning/specs/DBUS-{BOS-CONSUMER,FURTHER,TRIM-CONSUMER}-SPEC.md`. E.g.
  positional tuples that keep growing (`(uus)` → `(uuus)`), flag strings vs
  typed fields, per-device signal granularity, `properties` key sprawl.
  Prefer an extensible shape (a{sv} or versioned dicts) so future fields are
  additive and don't force Devices7.
- Writes a consumer spec `.planning/specs/DBUS-V6-CONSUMER-SPEC.md` for the
  GNOME extension `~/projects/oss/usbee` (read its source — `notifier.js`,
  its D-Bus proxy, and how it renders verdicts — so the design fits what the
  UI actually shows and lets usbee drop logic the daemon now owns, like
  notification grouping).
- Decides whether the daemon publishes Devices5 and Devices6 side by side for
  a transition release, or switches outright (usbee is the main consumer and
  is updated together).

The usbee changes themselves belong to the usbee repo (its own GSD project);
this milestone ends with the consumer spec ready for it.
- JSON output changes are user-visible → minor version bump.
- Dev box has no Type-C/PD/TB hardware. Real-hardware JSON captures from the
  laptop exist untracked in the repo root (`yogi-charging.json`,
  `yogi-charging-with-px7-usbc.json`) — usable as reference data; do not
  commit them unless the user says so. Hardware UAT needs the user.
