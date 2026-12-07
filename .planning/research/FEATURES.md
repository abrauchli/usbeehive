# Feature Research

**Domain:** Linux USB / USB-C cable, port and charging diagnostics (usbeehive v0.13 "WhatCable sync", spec sections A and B plus D-Bus Devices6)
**Researched:** 2026-12-07
**Confidence:** HIGH for upstream behavior (read from `darrylmorley/whatcable` origin/main 32c85575 source) and for kernel attribute existence (kernel ABI docs). MEDIUM for exact value formats noted as such, and for the unprivileged display-mode source.

Scope note: this file covers only the new features (B1-B16) and the bug fixes they depend on (A1-A7). The shipped 0.12.1 surface (enumeration, PDO lists, BOS `DataRateAssessment`, `ChargingDiagnostic`, Devices5) is not re-researched.

## How upstream shapes every verdict (applies to B1, B2, B4, B11, B13)

All upstream diagnostics share one contract, and usbeehive should copy it rather than invent per-feature shapes:

- A failable constructor: return nothing when there is nothing to judge (inactive port, no active rate, no live link). No verdict beats a guessed one.
- A `Bottleneck` enum whose variants carry the numbers (`cableLimit{cableGbps, capableGbps}`), plus `summary` / `detail` prose and an `isWarning` predicate. Informational variants (`deviceLimit`, `unknownCable`, `fine`, charger standby) never warn.
- A `Facts` struct with every per-party figure that went into the verdict, so a UI can show "the receipts" (cable claims X, device does Y, link ran Z). Figures the verdict decided not to trust are dropped from `Facts` too, so no consumer prints them.
- Tolerance bands, not equality: `sameTier` = ratio within 0.9-1.111; `meaningfullySlower(a, b)` = `a < 0.9 * b`; power uses `max(5 W, 10%)`.

For Devices6 this argues for one generic verdict shape (`kind`, `code`, `severity`, `summary`, `detail`, `facts: a{sv}`) reused by charging, data-link, network and display verdicts.

## Feature Landscape

### Table Stakes (users expect these)

A cable and port diagnostic that gets these wrong gives confident wrong answers, which PROJECT.md ranks worse than "unknown".

| Feature | Why Expected | Complexity | Linux inputs | Notes |
|---------|--------------|------------|--------------|-------|
| **A1-A7 decode and classification fixes** | Every later verdict reads the cable VDO, the product ID and the active/passive class. A 250 W cable, a "Peripheral" host and a hub-blind "use a faster cable" are visible errors today | MEDIUM | existing `identity/*`, `cable/type` | Prerequisite for B2, B5, B7, B13, B15. Not a feature, but it gates them |
| **B1 Battery-aware charging verdicts** | Without battery state, a laptop at its 80% charge limit reads as "charger/sink limiting". Every OS battery UI already knows this state | MEDIUM | `/sys/class/power_supply/*/`: `type` (Battery / Mains / USB), `scope` (skip `Device`, HID peripheral batteries), `status` (Charging / Discharging / Not charging / Full / Unknown), `capacity`, `charge_control_end_threshold` (since 2019), `charge_behaviour` (since 2021; `auto`, `inhibit-charge`, `inhibit-charge-awake`, `force-discharge`; drivers print the active one in brackets, MEDIUM), `online` on AC/ADP and `ucsi-*` supplies | Upstream order: battery full, then charge limit reached, then running on battery, then charging on hold, else "charging well". Linux maps more cleanly than the SMC chain: `Full` gives full; `Not charging` with `capacity >= end_threshold - small margin` gives charge limit reached (upstream uses a 5-point margin); `charge_behaviour = inhibit-charge` gives on hold with a named cause; `Discharging` with an online charger gives running on battery. The hold (`ChargerHeldOffHold`): publish "on battery" only after the precondition has held 5 s continuously, only on the way in; one-shot CLI and JSON never wait. Needs `power_supply` added to the libudev subscriptions |
| **B2 Per-port data-link verdict** | The headline question ("why is my drive slow?") and the data-side twin of the charging verdict. Today's BOS assessment compares the device against itself and ignores host, hub and cable | HIGH | Active rate: USB device `speed` (Mbps) x `rx_lanes`; TB router `rx_speed` x `rx_lanes`. Host: root hub `usbN/speed` (5000 / 10000 / 20000); `typec/portN/usb_capability` (Nov 2024 kernels) only tells usb2 / usb3 / usb4 modes, not a rate. Cable: e-marker VDO speed (after A1). Device: BOS `max_capable_mbps`, TB `generation` and lane speed. Security: USB `authorized`, TB `authorized`. Ancestors: hub `speed` up the devpath | Upstream verdicts: `fine`, `cableLimit`, `hostLimit`, `deviceLimit` ("not a cable problem"), `degraded` (no single culprit), `unknownCable`, `cableContradictsActive` (report both numbers), `blockedBySecurity`, host-to-host (`fine` / `unknownCable`, never a culprit). Rules worth copying verbatim: drop a host or direct-partner cap far below the rate already achieved (an endpoint cannot be slower than a link it trained); ties at the floor blame device, then host, then cable (cable only when it is the unique floor); `degraded` only when a device is shown faster than the link AND a cable figure exists, otherwise `unknownCable`; never derive a cable limit from BOS when the device sits behind a USB 2.0 hub (upstream: 130 such rows on 68 machines, all docks' USB 2.0 companion hubs). Linux addition: the hub ancestor is a named culprit ("hubLimit"), not just a non-cable case (A4) |
| **B3 Thunderbolt / USB4 link details** | TB users expect per-link speed and generation; the data is already read and discarded | MEDIUM | `/sys/bus/thunderbolt/devices/<route>/`: `rx_speed`, `tx_speed` (per-lane, kernel 5.5; printed as e.g. `20.0 Gb/s`, MEDIUM), `rx_lanes`, `tx_lanes`, `generation` (1-3 TB, 4 = any USB4), `authorized`; route string depth for chain topology; XDomain peers (`DEVTYPE=thunderbolt_xdomain`, services as `<xdomain>.<n>`); `usb4_portN/connector` symlink to the Type-C connector (Apr 2022, firmware-dependent) | `generation` cannot separate TB4 from TB5: both report 4. Derive class from lane speed (20 Gb/s per lane = USB4 Gen 3, 40 Gb/s = Gen 4) and asymmetric lanes (TB5 3:1). Label as "USB4 40 Gbps (Thunderbolt 4 class)", never as certified Thunderbolt 4. Keep XDomain entries: they are the host-to-host case B2 must not blame. B2 depends on this |
| **B6 E-marker silicon naming** | A cable reported as "made by VIA Labs" is wrong. 9.4% of upstream's SOP' readings carry a chip maker's default VID | LOW | Cable `identity/id_header` VID | Five VIDs: 0x315C CPS, 0x2109 VIA, 0x2E87 Injoinic, 0x2E99 Hynetek, 0x04B4 Cypress. Presentation only: "e-marker chip by VIA". Upstream rule: it must never become a trust signal or change a verdict |
| **B7 Vendor names from `usb.ids` + XID** | `lsusb` shows a vendor for nearly every VID; a 54-entry table makes usbeehive look worse than `lsusb` | LOW (names, XID); MEDIUM (optional data file) | `/usr/share/hwdata/usb.ids`, `/usr/share/misc/usb.ids`, both via `XDG_DATA_DIRS` search; `identity/cert_stat` (reads 0 until Discover Identity completes) | Matters most for Type-C partner and cable VIDs, which have no udev hwdb entry because they are not enumerated USB devices. Keep the static table as fallback. Show XID as hex; "none (XID = 0)" is neutral, never a trust signal (upstream: many reputable cables have none). Curated cable fingerprints and a USB-IF list are an optional user-fetched file only |
| **B8 Notification grouping in `usbeehived`** | Plugging a dock today fires one event per child device; every desktop notifier groups this | MEDIUM | Existing `SnapshotDiff`; devpath topology (`1-2.3` parent is `1-2`) replaces upstream's locationID arithmetic | Upstream `USBDeviceChangeGrouper`: fold each changed device under its topmost also-changed ancestor (walking through unchanged hubs); adds grouped over the new tree, removals over the old tree. Pair a remove and an add with the same root location and name in one settle window as "reconnected". Lengthen debounce 500 ms to about 1.5 s. Additive signal on Devices6; usbee consumes it later |
| **B10 DisplayPort lane count** | Cheap, exact on Linux, and explains "why does my dock only do USB 2 with a 4K screen" | LOW | `/sys/bus/typec/devices/port*-partner.N/displayport/pin_assignment` (e.g. `C [D]`, bracketed = active), `configuration` (`USB [source] sink`), `hpd` | C / E = 4 DP lanes, no USB 3 alongside; D (and F) = 2 DP lanes + USB 3. Read only when the altmode is active (A5). Upstream must infer this from USB3 coexistence because macOS's integer is unreliable; Linux reports it directly |
| **B16 Golden output tests** | A safety net before A1-A7 and B14 rewrite text and JSON. Without it, output regressions ship silently | LOW-MEDIUM | `tests/fixture_builder.rs` trees | Text and JSON rendered and compared byte for byte; an env var regenerates and fails the run on purpose so regeneration is never accidental; version string normalized. Land first so every later fix shows up as a reviewed golden diff |

### Differentiators (where usbeehive competes)

Aligned with the core value: say what limits the connection, truthfully, with receipts. No Linux tool (`lsusb`, `boltctl`, `typec` utilities, `upower`) joins these sources into a verdict.

| Feature | Value Proposition | Complexity | Linux inputs | Notes |
|---------|-------------------|------------|--------------|-------|
| **B5 Cable trust grading** | Separates "unusual but common" from "worth a closer look", and can say "proven" when a cable was seen delivering its rating | MEDIUM | Cable and partner `identity/*` VDOs; cable VDO bits 23..21 (VDO version), 19..18 (plug type), 17 (EPR capable), 12..11 (termination), latency field; B2 verdict; active PD contract | Upstream model is behavior-first: tiers are green (watched delivering: data via `cableLimit` or `fine` with a cable speed claim, power via negotiated W >= rated W) and amber (unverified, "not a fault"). Flags never set the tier; each carries `severity` note/warning and a stable `code`. Notes: zero VID with a clean VDO; blank e-marker VID with a registered non-brick partner VID; recognized-but-unlisted vendor. Warnings: reserved speed / current / latency, invalid VDO version, invalid termination, EPR claimed with 20 V max VBUS, zero VID with a malformed VDO. No flags at all when no VDOs were read (an un-woken e-marker at 3 A or below), or when the ID header is not a cable (upstream #542). Linux caveat: `usb.ids` is not the USB-IF registry, so "registered" must mean "known in usb.ids" and be worded that way; red tier is out of scope |
| **B4 Network adapter bottleneck** | USB Ethernet behind a USB 2.0 link is a very common, invisible slowdown | LOW (`usbLinkLimits`); MEDIUM (`belowAdapterMaximum`) | `/sys/class/net/*/`: `speed` (Mb/s; -1 or read error when down), `duplex`, `carrier`, `operstate`, `statistics/*`; `device` symlink to the USB interface, whose parent has `speed`; ethtool netlink `ETHTOOL_MSG_LINKMODES_GET` for supported modes (GET needs no root) | Upstream evaluates only wired Ethernet with link up and a known speed. `usbLinkLimits` when USB link bits/s <= Ethernet bits/s (equal counts, since USB rates are pre-encoding); this is the one a cable can cause, so it wins. `belowAdapterMaximum` names cable, switch and router together, never the cable alone. Gate the netlink half behind an optional feature |
| **B13 Charger hold-back hint** | Explains the most common "slow charging" case when no e-marker was read: a high-watt charger capping offers at 3 A | LOW-MEDIUM (logic LOW; curating the table is the work) | `usb_power_delivery/source-capabilities/*` PDOs (existing); partner `identity/id_header` VID and product VDO PID (A2) | Upstream gates: no cable rating read; USB-PD source; a real offer list; charger rated >= 65 W; every offer has a known current <= 3 A (0 mA is unknown, not "3 A or less"); rating beats the top offer by more than 5 W. Upstream rates the charger from Apple's adapter name, which Linux lacks, so usbeehive needs a VID/PID-to-rated-W table instead. Partner identity is often absent on UCSI laptops, so expect the hint to be rare. Wording "may be limiting"; complements `CableNoEMarker` |
| **B12 Mid-session fault hints** | Catches the flaky cable or port that a snapshot cannot see | MEDIUM | Hub port `port<X>/over_current_count` (since 2018), reached through the USB device's `port` symlink; `OVER_CURRENT_PORT` / `OVER_CURRENT_COUNT` uevents on the hub; re-enumeration = new `devnum` at the same devpath while the Type-C partner stays attached | Port the shape of upstream `SessionMonitor`, not its inputs (no resistance, no hard-reset counter on Linux). Baseline the counter at plug-in and report only in-session deltas; reset when the connection fingerprint changes; a counter moving backwards re-anchors. One event is a caution, never a conviction. Never "dropped N times". Daemon and `--watch` only |
| **B14 Source labeling** | Lets the user tell a cable's claim from a measurement, which is what makes a hedged verdict credible | MEDIUM (touches every fact producer and the renderer) | None new | Upstream four groups: measured (kernel readings), e-marker claim, charger claim, database. "Not read on this connection" lives in a group subtitle, never as a value. Model as a `source` tag on each fact so text, JSON and D-Bus share it |
| **B9 Hub depth / "via N hubs"** | Lets the extension hide hubs and show "Drive (via 2 hubs)" while the CLI keeps the full tree | LOW | devpath depth; hub class of ancestors | Shares the ancestor walk with A4 and B2. Purely a consumer property |
| **B15 `--report`** | Turns users with odd cables into contributors to the fingerprint data | LOW-MEDIUM | Same data as B5 | Upstream: stable Markdown (fingerprint table, raw VDOs with role labels, XID, environment), "not read on this connection" instead of 0x0000, a pre-filled `issues/new?template=cable-report.yml&labels=cable-report&title=...&fingerprint=...` URL. usbeehive's repo has no issue templates yet, so this needs `.github/ISSUE_TEMPLATE/cable-report.yml`. Print the URL, never post it |
| **B11 Display diagnostic (Linux-sized)** | Answers "is my monitor getting its best picture over this cable" | HIGH | `/sys/class/drm/card*-*/edid`, `status`, `enabled`; lane count from B10; live mode: not in sysfs (`modes` is the list). Unprivileged option: KMS `GETCRTC` on `/dev/dri/card*` needs no DRM master and the seat ACL grants the desktop user access (MEDIUM); Mutter `DisplayConfig` over D-Bus is a GNOME-only alternative. Link rate and DSC: `/dev/drm_dp_aux*` DPCD or amdgpu debugfs, root only | Upstream verdicts: `fine`, `belowMonitorMax` (informational, never accusatory), `adapterLimit` (HDMI/DVI/VGA converter in the chain), `unknownMode`, `compressionActive`. Upstream moved the bandwidth arithmetic to a labeled cross-check that decides nothing; follow that. The EDID parser port (base block, CTA-861, DisplayID, established timings, CVT/GTF formulas) is the bulk; formulas from edid-decode need a THIRD_PARTY_NOTICES entry. Without a live-mode source, ship EDID facts + lane count and stay at `unknownMode` |

### Anti-Features (deliberately not built)

| Feature | Why Requested | Why Problematic | Alternative |
|---------|---------------|-----------------|-------------|
| "Counterfeit" / "fake cable" verdicts, red trust tier | Users want a yes/no on cable genuineness | Upstream's corpus shows spec-encoding flags firing on genuine (Apple) cables; zero VIDs are common on real cables. Red needs corroborated non-delivery that Linux cannot measure (no resistance, no PD hard-reset counters) | Green/amber only; flags are hedged notes and warnings; A7 softens the zero-VID wording |
| Bundling the USB-IF vendor or certification list | "Is this vendor registered?" | Comes from undocumented usb.org endpoints; stale the day it ships | System `usb.ids` plus an optional user-fetched data file |
| Reading DPCD or debugfs by default | Exact link rate and DSC state for B11 | Needs root; the project rule is no root requirement | Read only when the node is readable; otherwise `unknownMode` |
| Inferring the live display mode from `/sys/class/drm/*/modes` | Looks like the obvious sysfs source | It is the supported-mode list, not the current mode; the first entry is usually the preferred mode, so it would report "fine" while running 1080p | KMS `GETCRTC` (optional) or report unknown |
| Using `typec/portN/usb_capability` as a host speed | Sounds like port capability | It lists Enter_USB modes (`usb2 [usb3]`), not Gen 1 / Gen 2 / 2x2 rates | Root hub `usbN/speed` for the rate; `usb_capability` only to know a port is USB4-capable |
| Labeling links "Thunderbolt 4" / "Thunderbolt 5" | Users know the brand names | `generation` = 4 for every USB4 router; certification cannot be read | "USB4 40 Gbps (Thunderbolt 4 class)" per A1's labels |
| "Dropped N times" / disconnect counters as cable blame | Feels like hard evidence | A re-enumeration or overcurrent trip has many causes (device firmware, hub, suspend); the user rule bans this wording | "Reconnected during this session" as a hedged caution |
| Posting `--report` to GitHub or attaching serials | One-click reporting | A network call from a CLI is a surprise; TB `unique_id` and USB serials identify the user's hardware | Print Markdown and a URL; leave serials and `unique_id` out |
| Hub collapsing in the CLI tree | Matches the extension's simplified view | The CLI's value is the full topology; hiding hubs hides the hub-limit culprit (A4) | Property for consumers (B9); CLI unchanged |
| Ethtool netlink as a hard dependency | Complete `belowAdapterMaximum` | Pulls a netlink stack into every build for one verdict | Optional feature; `usbLinkLimits` works from sysfs alone |
| Per-feature D-Bus keys in the flat `properties` list | Additive was the old path | Key sprawl is one of the warts Devices6 exists to fix | Typed verdict structs with an `a{sv}` facts map, designed once in the interface phase |

## Feature Dependencies

```
A2 product ID fix ──requires──> B7 cable fingerprint lookup, B13 charger rating table, B15 report PID
A1 VDO decode (240 W, VBUS, reserved bits, DFP) ──requires──> B5 decode warnings, B2 cable Gbps, B1/B13 cable W
A3 active/passive + VPD + "is a cable" gate ──requires──> B5 (no flags on non-cables), B15 Type row
A4 hub-blind data rate ──part of──> B2 (hubLimit) ──shares ancestor walk──> B9 hub depth
A5 advertised != active ──requires──> B10 (lanes only when DP active), B2 (TB/DP transport)
A6 terminal escaping ──requires──> B14, B15 (device strings in Markdown), B16 (goldens lock escaped output)
A7 zero-VID wording ──superseded by──> B5 zeroVendorID note/warning

B3 TB link details ──requires──> B2 (TB active rate, device cap, host-to-host via XDomain)
B2 data-link verdict ──enables──> B5 green "proven (data)"
existing PD contract ──enables──> B5 green "proven (power)"
B7 usb.ids ──enhances──> B5 (recognized-vendor note), B6 (silicon names sit beside vendor names)
B6 e-marker silicon ──enhances──> B15 (report shows chip maker, not brand)
B1 battery state ──shares ChargingDiagnostic with──> B13 hold-back hint
B10 DP lanes ──requires for──> B11 display diagnostic
B8 grouping, B9 hub depth, B12 fault hints ──feed──> Devices6 signals/properties
B14 source labels ──touches output of──> B1, B2, B5, B7, B13 (land after their facts exist, or define the tag first)
B16 golden tests ──guards──> everything that changes text/JSON (A1-A7, B14)
Devices6 interface design ──requires the shapes of──> B1, B2, B3, B4, B5, B6/B7, B8, B9, B10/B11, B12, B14
```

### Dependency Notes

- **A fixes before B features:** B2's cable figure, B5's flags, B7's lookup and B13's table are all computed from fields A1-A3 currently decode wrong. Building on today's decode bakes the bugs into goldens and wire values.
- **B16 first, not last:** the goldens should capture 0.12.1 output before A1 changes it, so every fix lands as a reviewed diff (240 W, DFP Host, active-only transport flags).
- **B3 before B2:** the TB half of B2 (active rate from `rx_speed` x `rx_lanes`, device cap from the terminal router, host-to-host from XDomain) has no input until B3 decodes it. The USB half of B2 can proceed in parallel.
- **B2 before B5 green:** "proven" data trust is defined as B2 returning `cableLimit`, or `fine` with a cable speed claim. B5's flags and severities do not need B2 and can ship first, amber-only.
- **B10 before B11:** lane count is the only link-capacity fact B11 has without root.
- **Devices6 design needs shapes, not code:** the interface phase must see the variant lists and `Facts` fields of B1, B2, B4, B5, B11 and the B8 event shape. This file's variant lists are enough to design against; wire implementation can follow the features.
- **B14 conflicts with doing output edits piecemeal:** if each feature adds its own text lines first and B14 retrofits sources later, every fact producer is touched twice. Define the source tag on facts early (with B16 or the interface design), then each feature tags as it lands.

## MVP Definition

### Launch With (v0.13.0)

- [ ] A1-A7 fixes: every verdict depends on them
- [ ] B16 golden tests: safety net for the fixes
- [ ] B1 battery-aware charging verdicts: removes today's most common hedge
- [ ] B3 TB link details: input for B2
- [ ] B2 per-port data-link verdict: the core-value feature
- [ ] B6 e-marker silicon and B7 `usb.ids` names + XID: cheap truthfulness wins
- [ ] B5 cable trust grading (amber/green, notes/warnings): turns the decode fixes into user-facing value
- [ ] B10 DP lane count: LOW cost, exact on Linux
- [ ] B8 notification grouping and B9 hub depth: what Devices6 and usbee need
- [ ] Devices6 interface + consumer spec

### Add After Validation (v0.13.x)

- [ ] B4 `usbLinkLimits` (sysfs only); `belowAdapterMaximum` behind an optional ethtool feature
- [ ] B12 fault hints: needs hardware UAT on the laptop to tune and to avoid false cautions
- [ ] B13 charger hold-back hint: needs a curated VID/PID rating table and captures with partner identity
- [ ] B14 source labeling: if not folded into the B16/interface work
- [ ] B15 `--report`: after B5/B6/B7 so the report carries the graded data; needs the issue template

### Future Consideration

- [ ] B11 display diagnostic: HIGH cost (EDID parser port) and no unprivileged live-mode source in sysfs; ship EDID facts + B10 lanes first, full verdicts only if a KMS read is accepted
- [ ] B5 red tier: needs session evidence Linux cannot provide today

## Feature Prioritization Matrix

| Feature | User Value | Implementation Cost | Priority |
|---------|------------|---------------------|----------|
| A1-A7 fixes | HIGH | MEDIUM | P1 |
| B16 golden tests | MEDIUM (indirect) | LOW | P1 |
| B1 battery-aware charging | HIGH | MEDIUM | P1 |
| B2 data-link verdict | HIGH | HIGH | P1 |
| B3 TB link details | MEDIUM | MEDIUM | P1 (gates B2) |
| B6 e-marker silicon | MEDIUM | LOW | P1 |
| B7 usb.ids + XID | MEDIUM | LOW | P1 |
| B5 trust grading | MEDIUM | MEDIUM | P1 |
| B8 notification grouping | HIGH (for usbee users) | MEDIUM | P1 |
| B9 hub depth | MEDIUM | LOW | P1 |
| B10 DP lanes | MEDIUM | LOW | P1 |
| B4 network bottleneck | MEDIUM | LOW / MEDIUM | P2 |
| B12 fault hints | MEDIUM | MEDIUM | P2 |
| B13 charger hold-back | MEDIUM | LOW-MEDIUM | P2 |
| B14 source labels | MEDIUM | MEDIUM | P2 |
| B15 `--report` | LOW-MEDIUM | LOW-MEDIUM | P2 |
| B7 optional fingerprint file | LOW | MEDIUM | P3 |
| B11 display diagnostic | MEDIUM | HIGH | P3 |

## Competitor Feature Analysis

| Feature | WhatCable (macOS) | Linux tools today (`lsusb`, `boltctl`, `upower`, `typec` sysfs) | usbeehive approach |
|---------|-------------------|------------------------------------------------------------------|--------------------|
| Charging verdict with battery state | SMC keys decided into 6 states; 5 s hold | `upower` shows battery state; nothing links it to the charger | `power_supply` sysfs into the existing `ChargingDiagnostic` |
| Data-link culprit | 3-way min with CIO controller as tie-breaker | `lsusb -t` shows speeds, no verdict | 3-way min; root hub speed as host; hub ancestor as an extra culprit Linux can see |
| TB link | IOKit switch graph, CIO cable capability | `boltctl` shows authorization and generation, not lane speed | sysfs `rx_speed`/`rx_lanes`, route depth, XDomain kept |
| Cable trust | green/amber, bundled USB-IF list | none | green/amber; `usb.ids` (worded as "known", not "registered") |
| DP lanes | inferred from USB3 coexistence | raw `pin_assignment` only | read bracketed pin directly |
| Display | macOS display-node statements | `edid-decode` raw | EDID facts + lanes; verdict only with a live-mode source |
| Notifications | grouped by subtree, reconnect pairing | none | same, in the daemon, exposed on Devices6 |

## Sources

- Upstream source (HIGH): `git -C ~/projects/oss/whatcable show origin/main:` `Sources/WhatCableCore/USB/DataLinkDiagnostic.swift`, `Power/ChargingDiagnostic.swift`, `Power/BatteryChargeState.swift`, `Power/ChargerHeldOffHold.swift`, `Power/ChargerCableHint.swift`, `Cable/CableTrust.swift`, `Cable/CableTrustReport.swift`, `Cable/SessionMonitor.swift`, `Cable/CableReport.swift`, `Database/EmarkerSilicon.swift`, `Network/NetworkBottleneck.swift`, `Display/DisplayDiagnostic.swift`, `Display/DisplayPortLaneConfig.swift`, `Output/BulletGroup.swift`, `Sources/WhatCableNotifications/USBDeviceChangeGrouper.swift`
- Kernel ABI (HIGH): https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-bus-thunderbolt (rx/tx speed and lanes, generation, authorized, usb4_portX/connector), https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-class-typec (usb_capability, cert_stat), https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-driver-typec-displayport (pin_assignment, configuration, hpd), https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-class-power (status, capacity, charge_control_end_threshold, charge_behaviour, online), https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-bus-usb (over_current_count, port connector, authorized, rx_lanes, speed)
- Local reference capture (HIGH, untracked): `yogi-charging-with-px7-usbc.json` shows `usb_capability = "usb2 [usb3]"` on a UCSI laptop, confirming it is a mode list, and no partner identity VDOs
- MEDIUM (from kernel source knowledge, not re-verified this session): TB speed printed as `N.0 Gb/s`; `charge_behaviour` bracketing the active value; `scope` attribute values; KMS `GETCRTC` allowed without DRM master; ethtool `LINKMODES_GET` without CAP_NET_ADMIN

---
*Feature research for: Linux USB / USB-C cable and port diagnostics (usbeehive v0.13)*
*Researched: 2026-12-07*
