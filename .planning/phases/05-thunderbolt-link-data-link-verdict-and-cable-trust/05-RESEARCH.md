# Phase 5: Thunderbolt link, data-link verdict and cable trust - Research

**Researched:** 2026-12-07
**Domain:** Linux sysfs (Thunderbolt/USB4 bus, Type-C class, USB core), USB-PD cable VDO decoding, verdict rules ported from WhatCable (Swift, MIT) into the usbeehive Rust crate
**Confidence:** MEDIUM-HIGH (kernel formats and VDO bits verified against kernel source and local headers; the `usb4_portN/connector` target, the route byte to adapter mapping and all TB behavior are unverifiable on this host: no Thunderbolt, no Type-C class)

## Summary

Phase 5 is mostly pure logic over facts the crate already reads, plus three small sysfs extensions: Thunderbolt link attributes (`rx_speed`, `rx_lanes`, `authorized`, XDomain peers, `usb4_portN/{link,connector}`), the Type-C port `usb_capability` attribute, and the plug alternate-mode `vdo` (TBT3 cable Discover Mode VDO, SVID `0x8087`). The kernel formats are pinned below from kernel source: TB speed prints `"%u.0 Gb/s\n"` per lane (10, 20 or 40) with rx equal to tx, lanes print `"%u\n"` (1, 2, or 3 on the asymmetric TB5 side), speed and lane attributes exist only on non-host routers, XDomain peers share the router `"%u-%llx"` name with no `generation` and no `authorized`, and USB `speed` is already aggregate ("20000" only for SSP Gen 2x2).

The data-link verdict is a straight port of upstream `DataLinkDiagnostic.swift` into a pure `src/datalink.rs`. Inputs are Mbps ceilings (host, cable, device, hub) and an active rate. The rules are: same tier within 0.9..1.111; drop host or direct-device ceilings below active; floor the cable ceiling to active on a live TB link; short-circuit `blocked_by_security`, `host_to_host` and `cable_contradicts_active`; then a min-of-caps comparison with the device, host, cable tie-break. A "fine" outcome has no spec code. The producer maps it to `Severity::Fine`, which `verdicts()` already filters out, but the outcome must stay on `DeviceSummary`, because `trust.state = proven` depends on it. Cable trust is a second pure grader (`src/trust.rs`) over the existing `CableTrust` flags plus four new decode warnings (VDO version, termination, EPR with 20 V max, reserved latency). Their bit positions come verbatim from the local kernel `pd_vdo.h`.

The biggest planning risks are structural, not algorithmic:
- New `Category` variants for `tb:` entries touch every exhaustive `match`.
- They must be filtered out of Devices5 (`ListDevices`, `DeviceCount`, `SnapshotJson`, `plan_v5`) to keep Devices5 frozen.
- A `usb.ids` reader changes vendor strings in existing goldens and in Devices5.
- The golden `model.json` path runs in-process without `USBEEHIVE_USB_IDS`, so the path must be injected explicitly or the goldens become host dependent.

**Primary recommendation:**
- Compute a `DataLinkOutcome` once per Type-C port from raw snapshot data through `Topology`. Store it on `DeviceSummary` for both the attached entry (verdict) and the port entry (trust `proven`).
- Keep every rule in pure, constant-driven functions in `datalink.rs` / `trust.rs`, with unit tests per code.
- Add an explicit usb.ids path API on `DeviceManager` so goldens never read the host database.

## Architectural Responsibility Map

The tiers are crate layers, not web tiers: this is a CLI, library and D-Bus daemon.

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Read TB link attrs, XDomain, `usb4_portN` | `sysfs/thunderbolt.rs` (sysfs layer) | `thunderbolt.rs` (model) | All `/sys` reads go through `crate::sysfs::reader` (AGENTS.md) |
| Read `usb_capability`, plug altmode `vdo`, root hub `speed` | `sysfs/typec.rs`, `sysfs/usb.rs` | `typec.rs` model | Same rule; the model stays plain data |
| Parse per-lane speed, tb_class, decode TBT3 cable VDO, Active VDO2 | Pure decoders (`thunderbolt.rs`, `pd.rs`) | — | Must work in `--no-default-features` builds |
| Gather ceilings for a port (joins) | `topology.rs` (own TB section, D-08) | `sysfs/manager.rs` | Whole-snapshot indexes belong in `Topology` (AGENTS.md recipe) |
| Data-link classification | `datalink.rs` (pure) | — | D-09 |
| Trust grading, proven | `trust.rs` (pure) | `cable.rs`/`pd.rs` decode warnings | D-14, D-15 single source |
| E-marker silicon lookup | `emarker_silicon.rs` (pure static table) | — | D-16 |
| usb.ids and fingerprints parse | `usbids.rs` + fingerprints reader (file IO behind `sysfs` feature or injected path) | `vendor.rs` fallback | D-17, D-19 |
| Verdict envelope | `verdict.rs` producers `data_link`, `cable_trust` | — | D-13, one `PRODUCERS` line each |
| Wire keys | `dbus/v6/{link,topology,cable,trust,identity}.rs`, new `dbus/v6/thunderbolt.rs` only if a section is needed | `dbus/v6.rs` (`FEATURES`, `category_token`) | Spec section 5 rows |
| CLI text and JSON | `output.rs` | goldens | D-13 "Data link" line, D-21 |

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Wire contract (locked by DBUS-V6-DESIGN-SPEC)
- **D-01:** Key names, enum tokens (4.21, 4.29-4.32, 4.37-4.39), verdict codes and severities (7.2 `data_link`, `cable_trust`) are taken verbatim from the spec; Phase 5 only adds. No reshaping.
- **D-02 (U-02):** `cable_trust` stays below `warning` except `epr_contradiction` (flag `epr_with_20v_max`), which is `warning`, culprit `cable`, and takes precedence over `warned`.
- **D-03 (U-04):** Thunderbolt routers (`thunderbolt_device`) and XDomain peers (`thunderbolt_peer`) are their own entries with `tb:` ids. Host routers (route ending `-0`) are not entries (consistent with "host routers are not entries" in `topology.parent_id`). (inferred from spec row text)
- **D-04:** `data_link` lives on the entry directly attached to the port (first USB device or hub below the root hub, or the first TB router); `typec_port` reaches it via `topology.usb_device_id` / `topology.via`. A `data_link` verdict is produced only when at least two ceilings or an active rate are comparable; otherwise no verdict (spec: "No comparable ceiling known").

#### Thunderbolt link (LINK-01)
- **D-05:** Extend `ThunderboltRouter` with `rx_speed`, `tx_speed`, `rx_lanes`, `tx_lanes`, `authorized`, `key` presence, and an `xdomain` flag; kernel `rx_speed` is read as `"20.0 Gb/s"`-style text and parsed to Mbps per lane (tolerant: unreadable -> None, never panic). XDomain entries live under the same bus dir (`<domain>-<route>` names with `device_name`/`vendor_name`, no `generation`); today they are dropped by the `generation == 0` filter, so enumeration is extended to keep them with `xdomain = true`. (inferred; verify against kernel docs `Documentation/admin-guide/thunderbolt.rst` in research)
- **D-06:** `tb_class` from per-lane speed and generation: 10 Gbps/lane `gen2_class`, 20 `gen3_class`, 40 `gen4_class`, generation 1/2 `legacy`; label text "USB4 40 Gbps (Thunderbolt 4 class)", never "Thunderbolt 4/5". Aggregate Mbps = lane speed x lanes, multiplied only for Thunderbolt (LINK-02). A Gen 2x2 USB device (`speed=20000`, `rx_lanes=2`) counts as 20 Gbps.
- **D-07:** Chain position comes from the route string using the existing `Topology::tb_parent_route`/`tb_depth` (assumption already recorded: one hex byte per hop). `topology.via` joins a Type-C port to its router through `usb4_portN/connector` (resolve the link by `reader::resolve_link`); absent join -> no key. Hardware verification is pending UAT.
- **D-08:** The Thunderbolt section is kept separate in `topology.rs` (own functions, own tests) because Phase 7 edits the same file for the DRM join.

#### Data-link verdict (LINK-02, LINK-03, LINK-05)
- **D-09:** New pure module `src/datalink.rs`: `Ceilings { active, host, cable, device, hub }` in Mbps in, `DataLinkVerdict { code, culprit, facts }` out. All thresholds are named constants. Rules: min of ceilings vs active; ratio within 0.9..1.111 = same tier; a limiter far below the achieved rate is dropped (stale/contradicted ceiling); tie-break device, host, cable; multi-hop TB compares against the end device; USB `speed` used as-is, lanes multiply only for TB; a TBT3 cable linked at 20 Gb/s per lane never yields `cable_limit`.
- **D-10:** Host ceiling: root hub `usbN/speed` and `usb_capability` modes (research must pin the sysfs format, ROADMAP flag). Cable ceiling: e-marker cable speed (max over USB 3.x speed and, for Thunderbolt, the TBT3 cable-mode VDO / Active Cable VDO2 per kernel `pd_vdo.h`). Device ceiling: BOS `max_capable_mbps` for USB, router `generation`/lane speed for TB.
- **D-11:** `blocked_by_security` when `authorized` is false; `host_to_host` on XDomain peers (no culprit, lanes fact); `unknown_cable` when no e-marker was read and the cable could be the limiter; `cable_contradicts_active` carries both numbers when active exceeds the e-marker ceiling.
- **D-12:** `hub_limit` reuses the Phase 3 hub attribution (`limiting_hub_id`, FIX-11 companion check) rather than re-deriving it. (inferred)
- **D-13:** Codes live in `verdict.rs` as a new producer `data_link` (one `PRODUCERS` line); the CLI shows it as a "Data link" line under the port.

#### Cable trust (LINK-04, LINK-05, LINK-06)
- **D-14:** Grading rules per LINK-04 and the existing `v6/trust.rs`: zero VID with clean VDO = note; registered partner VID softens a blank e-marker VID unless a power brick; no flags when no VDOs read (`not_read`). New decode warnings (invalid VDO version, termination, EPR with 20 V max, reserved latency) are pure fns in `src/cable.rs`/`pd.rs`. "Known vendor" wording, never "registered". Plug type, EPR capable and latency exposed per spec keys.
- **D-15:** `trust.state` and the `cable_trust` verdict are derived by one pure grader in a new `src/trust.rs`, used by CLI, JSON and Devices6 (single source). `proven` appears only when the data-link verdict is at rated speed (no limiter, active >= cable ceiling) or the PD contract meets the cable's rated power; text says "negotiated", never "delivered". No red tier.
- **D-16:** E-marker silicon table (CPS, VIA, Injoinic, Hynetek, Cypress, ...) ported from upstream `Database/EmarkerSilicon.swift` into a new `src/emarker_silicon.rs`; a hit gives `cable.emarker_chip_vendor` and the text "e-marker chip by X", and suppresses `cable.vendor`.

#### Vendor names, XID, fingerprints (LINK-07, LINK-08)
- **D-17:** New `src/usbids.rs`: parser for system `usb.ids` (`$USBEEHIVE_USB_IDS` first, then `XDG_DATA_DIRS`/usb/usb.ids, `/usr/share/hwdata/usb.ids`, `/usr/share/misc/usb.ids`), lazy-loaded once, static `vendor.rs` table as fallback; `vendor_source` token reports which won. File reads go through the sysfs reader helpers or a small injected-path API; the goldens harness already sets `USBEEHIVE_USB_IDS` to `tests/golden/usb.ids`, so goldens stay host independent. Env var wins over hardcoded paths (user rule).
- **D-18:** `identity/cert_stat` XID decoded and shown as the cable's claim ("claimed XID"), `identity.xid` omitted when zero.
- **D-19:** Fingerprints file: optional, user-fetched, never bundled and no USB-IF data in the repo. Path from `$USBEEHIVE_CABLE_FINGERPRINTS`, else `$XDG_DATA_HOME/usbeehive/cable-fingerprints.json` (inferred; format: JSON list of `{vid, pid, xid?, name}` documented in README and parsed tolerantly). A match gives `cable.fingerprint_name` and `vendor_source = database`. A `scripts/` fetch helper is out of scope; only the reader and docs ship. (inferred)

#### Integration (shared files, additive only)
- **D-20:** Shared-file edits stay one-liners: `PRODUCERS` (+2), `SECTION_BUILDERS`/`FEATURES` (+`thunderbolt` section if needed, `verdict:data_link`, `verdict:cable_trust`), one `BuildContext` field (usb.ids/fingerprints handle, TB index), `DAEMON_SUBSYSTEMS` (+`thunderbolt`), `output.rs` labels, `CHANGELOG.md` Unreleased. Logic in new modules. `tests/dbus_interface.rs` and Devices5 stay untouched.
- **D-21:** Goldens: new fixtures for each verdict code and for TB chain/XDomain/TB3-cable cases land as reviewed golden diffs in the same commit as the code.

### Claude's Discretion
Module layout inside the new files, test fixture naming, exact CLI wording beyond the quoted phrases, and constants' names.

### Deferred Ideas (OUT OF SCOPE)
- LINK-09 DP lanes (Phase 7); `sources.*` labels and `--report` (Phase 9); fingerprints fetch helper script; any red trust tier (FUT-03).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description (REQUIREMENTS.md lines 59-66) | Research Support |
|----|-------------|------------------|
| LINK-01 | Thunderbolt/USB4 `rx_speed`/`tx_speed`/`rx_lanes`/`tx_lanes` are decoded into per-lane speed, width and generation class (labeled "class", never "Thunderbolt 4/5"); chain topology comes from the route string; XDomain entries are kept; `usb4_portN/connector` joins to a Type-C port when present | "Kernel sysfs formats" (speed `"%u.0 Gb/s\n"`, lanes `"%u\n"`, XDomain layout, `usb4_portN` child of router); Pattern 1 (enumeration), Pattern 2 (tb_class), Pitfalls 1-4 |
| LINK-02 | Per-port data-link verdict: min of host (root hub `usbN/speed`, `usb_capability` modes), cable (e-marker, TBT3 cable-mode VDO, max of fields) and device (BOS `max_capable_mbps`, TB `generation`) against the active rate (USB `speed` is already aggregate; multiply by lanes only for Thunderbolt) | "Ceiling sources" table; Pattern 3 (gather), Pitfalls 5-7 (companion root hub, Gen 2x2 cable, TB5 host) |
| LINK-03 | Verdict codes `cableLimit`, `hostLimit`, `deviceLimit`, `hubLimit`, `degraded`, `unknownCable`, `cableContradictsActive` (both numbers), `blockedBySecurity`, and host-to-host (no culprit); drop limits far below the achieved rate; tie-break device, host, cable; multi-hop TB compares against the end device; ratio within 0.9..1.111 counts as the same tier | Pattern 4 (ported classifier, rule order), spec 7.2 code table quoted verbatim |
| LINK-04 | Cable trust grading with note vs warning flags (zero VID with clean VDO is a note; registered partner VID softens a blank e-marker VID unless a power brick; no flags when no VDOs were read), decode warnings (invalid VDO version, termination, EPR with 20 V max, reserved latency), plug type, EPR capable, latency; "known vendor" wording, not "registered" | `pd_vdo.h` bit table (verbatim), Pattern 5 (decode warnings), Pattern 6 (grader) |
| LINK-05 | A green "proven" cable state appears only when the cable was seen delivering its rated speed or power (data-link verdict plus PD contract); no red tier | Pattern 6 precedence; data-link outcome stored on the summary (Pattern 3) |
| LINK-06 | E-marker silicon: a VID belonging to a chip maker (CPS, VIA, Injoinic, Hynetek, Cypress...) is reported as "e-marker chip by X" | Upstream `EmarkerSilicon.swift` entries quoted; Pattern 7 |
| LINK-07 | Vendor names come from the system `usb.ids` (`$USBEEHIVE_USB_IDS`, `XDG_DATA_DIRS`, `/usr/share/hwdata`, `/usr/share/misc`) with the static table as fallback; tests inject the path; `identity/cert_stat` XID is decoded and shown | usb.ids format probe on this host; Pitfall 9 (in-process golden path); `cert_stat` = `vdos[1]` |
| LINK-08 | Optional user-fetched curated cable fingerprints file; nothing from USB-IF is bundled | Pattern 8; Security Domain; Open Question 2 (`vendor_source` token) |
</phase_requirements>

## Project Constraints (from AGENTS.md)

The repo has no CLAUDE.md; AGENTS.md is authoritative [VERIFIED: AGENTS.md read this session].

- Rust 2021, MSRV 1.85, `#![warn(missing_docs)]`, `#![deny(unsafe_code)]`. Every new pub item needs a doc comment.
- All sysfs reads go through `crate::sysfs::reader`; never raw `std::fs` on `/sys` outside it.
- Missing sysfs paths give `None` or an empty collection, never a panic.
- Identity VDOs are in USB-PD spec order: `vdos[0]` ID Header, `vdos[1]` Cert Stat, `vdos[2]` Product, `vdos[3]` Cable VDO (`vdos[4]` = Active VDO2 for active cables).
- Files derived from Swift keep the WhatCable / Zetaphor attribution header. This applies to `datalink.rs`, `trust.rs` and `emarker_silicon.rs`.
- Prefer `Option`/`Result` over sentinels; `serde` derive on anything that reaches `--json`.
- Devices6 recipe:
  - Each enum goes through an explicit `match` to a spec section 4 token.
  - An absent fact publishes no key; an unmapped value publishes `unknown`.
  - Verdict family = one producer and one `PRODUCERS` line, plus `verdict:<family>` in `FEATURES`.
  - Cross-device fact = one `BuildContext` field.
  - New subsystem = one `DAEMON_SUBSYSTEMS` entry.
- Devices5 is frozen: never add to `DEVICES5_PROPERTY_KEYS`, never edit `tests/dbus_interface.rs` or Devices5 doc comments.
- Goldens:
  - Any CLI text, JSON or model change lands as a reviewed golden diff in the same commit.
  - Regenerate with `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden`, then `git diff -- tests/golden`, then `cargo test --test golden`.
- Run `scripts/dbus-smoke.sh` after any change to `src/dbus/` or `src/bin/usbeehived.rs`.
- Gate commands:
  - `cargo fmt --check`
  - `cargo clippy` (default and `--all-features`)
  - `cargo test`, `cargo test --no-default-features`, `cargo test --no-default-features --features dbus`
  - rustdoc
  - `cargo +1.85 build --locked --all-features` on any `Cargo.lock` change
- Global user rules:
  - US spelling.
  - Env vars over hardcoded paths (`$USBEEHIVE_USB_IDS`, `XDG_DATA_DIRS`, `XDG_DATA_HOME`).
  - No human-pace estimates.
  - Path-scoped commits.
  - Fix bugs found along the way.
  - Sibling phases 4, 6, 7 and 8 run in parallel worktrees, so shared-file edits stay one-liners.

## Standard Stack

### Core
No new crates. Everything uses what the crate already depends on [VERIFIED: Cargo.toml/AGENTS.md feature table]:

| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| `serde` | existing | derive on new model types (`DataLinkOutcome`, `TrustState`, TB fields) | Already the always-on dependency |
| `serde_json` | existing (cli, dbus) | parse the optional fingerprints JSON file | Already pulled by `cli`/`dbus`; gate the fingerprints reader the same way, or behind `sysfs` with a `cfg` on `serde_json` availability |
| `std::sync::OnceLock` | std (1.70+) | lazy, once-only usb.ids load (D-17) | std, fits MSRV 1.85 |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| Hand parser for usb.ids | a usb-ids crate | That crate bundles a usb.ids snapshot at compile time. D-17 wants the system file, so it is not a fit [ASSUMED] |
| `serde_json` for fingerprints | a line format | JSON is the locked D-19 format |

**Installation:** none.

## Package Legitimacy Audit

No external packages are installed by this phase.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| (none) | — | — | — | — | — | — |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Kernel sysfs formats (research flags resolved)

| Fact | Format / value | Source |
|------|----------------|--------|
| Router and XDomain device name | `dev_set_name(&sw->dev, "%u-%llx", tb->index, tb_route(sw))`; XDomain uses the same `"%u-%llx"` form; XDomain services are `"%s.%d"` (peer name, `.`, id) | [CITED: kernel drivers/thunderbolt/switch.c, xdomain.c] |
| Router attributes (`switch_attrs`) | `authorized, boot, device, device_name, generation, key, nvm_authenticate, nvm_authenticate_on_disconnect, nvm_version, rx_speed, rx_lanes, tx_speed, tx_lanes, vendor, vendor_name, unique_id` | [CITED: drivers/thunderbolt/switch.c] |
| `rx_speed` / `tx_speed` | `"%u.0 Gb/s\n"` of `sw->link_speed`; rx and tx print the same value; values 40 (Gen4), 20 (Gen3), else 10 | [CITED: switch.c `speed_show`, `tb_port_get_link_speed`] |
| `rx_lanes` / `tx_lanes` | `"%u\n"`: 1 single, 2 dual (bonded), 3 on the wide side of an asymmetric (USB4 v2) link | [CITED: switch.c `lanes_show`] |
| Visibility of speed/lanes | Only on non-root (device) routers; the host router has none | [CITED: switch.c `switch_attr_is_visible`] |
| `authorized` | `"%u\n"`, 0 = not authorized; hidden at security levels `nopcie` and `dponly` (absent means no gate, not false) | [CITED: switch.c, Documentation/ABI/testing/sysfs-bus-thunderbolt] |
| `key` | Mode 0600, shown only for a non-root router at `secure` level; contains the secret key | [CITED: switch.c] |
| `generation` | `"%u\n"`; 1-3 Thunderbolt, 4 = USB4 including USB4 v2 (so it cannot tell Gen3 from Gen4 class) | [CITED: switch.c] |
| XDomain attributes | `device, device_name, maxhopid, rx_lanes, rx_speed, tx_lanes, tx_speed, unique_id, vendor, vendor_name`; no `generation`, no `authorized` | [CITED: drivers/thunderbolt/xdomain.c] |
| Device type names | routers `thunderbolt_device`, peers `thunderbolt_xdomain` (in `uevent` `DEVTYPE=`) | [CITED: switch.c, xdomain.c] |
| `usb4_portN` | child of the router: `<router>/usb4_portN`, `dev_set_name(&usb4->dev, "usb4_port%d", port->port)`; `link` reads `usb4`, `tbt` or `none` | [CITED: drivers/thunderbolt/usb4_port.c] |
| `usb4_portN/connector` | `sysfs_create_link(&dev->kobj, &connector->kobj, "connector")` when the Type-C component binds; the target is the Type-C connector device (`portN`), and the connector gets a reverse `usb4_portN` link | link creation [CITED: usb4_port.c]; target = `/sys/class/typec/portN` device [ASSUMED] |
| USB `speed` | `"1.5"`, `"12"`, `"480"`, `"5000"`, `"10000"`, or `"20000"` only for SSP Gen 2x2 (Gen 1x2 shows `10000`); aggregate already; root hub `usbN/speed` uses the same function | [CITED: drivers/usb/core/sysfs.c]; host probe: `480 10000 480 10000 480 10000` across `usb*/speed` [VERIFIED: this host] |
| `/sys/class/typec/<port>/usb_capability` | Space-separated `usb2`, `usb3`, `usb4`, default mode in brackets; the partner `usb_mode` uses the same tokens with the active one in brackets; new in late-2024 kernels (absent on older ones) | [CITED: Documentation/ABI/testing/sysfs-class-typec] |
| Alternate mode `vdo` | `/sys/bus/typec/devices/.../vdo`: "the VDO in hexadecimal returned by Discover Modes" (with `0x`; `reader::read_hex` strips it); plug altmodes at `<port>-plug0/<port>-plug0.N/{svid,vdo,mode,active}` | [CITED: sysfs-bus-typec ABI] |
| `identity/cert_stat` | Cert Stat VDO, `0` until available; kernel `PD_CSTAT_XID(vdo) (vdo)` (whole VDO = XID) | [CITED: sysfs-class-typec ABI]; macro [VERIFIED: /usr/src/linux-headers-7.0.0-44/include/linux/usb/pd_vdo.h] |

### Cable VDO bits (local kernel header, read this session)

[VERIFIED: /usr/src/linux-headers-7.0.0-44/include/linux/usb/pd_vdo.h]. Field layout, verbatim from the header comments as recorded:

- Passive Cable VDO (PD 3):
  - `<23:21>` VDO version (`CABLE_VDO_VER1_0` = 0, `CABLE_VDO_VER1_3` = 3); `<19:18>` plug (`10b` Type-C, `11b` captive); `<17>` reserved in the kernel header (EPR Mode Capable in PD 3.1, which `pd.rs` already reads as `epr_capable`).
  - `<16:13>` latency: `CABLE_LATENCY_1M`..`7M` = 1..7, `CABLE_LATENCY_7M_PLUS` = 8.
  - `<12:11>` termination: `PCABLE_VCONN_NOT_REQ` 0, `PCABLE_VCONN_REQ` 1, `ACABLE_ONE_END` 2, `ACABLE_BOTH_END` 3.
  - `<10:9>` max VBUS (00 20 V, 01 30 V, 10 40 V, 11 50 V); `<6:5>` current (01 3 A, 10 5 A); `<2:0>` speed (0 USB2, 1 USB3.2 Gen1, 2 USB3.2/USB4 Gen2, 3 USB4 Gen3).
- Active Cable VDO2:
  - `<31:24>` max operating temperature; `<23:16>` shutdown temperature; `<14:12>` U3/CLd power; `<11>` U3 to U0 transition.
  - `<10>` physical connection (0 copper, 1 optical); `<9>` active element (0 redriver, 1 retimer).
  - `<8>` USB4 supported (0 = yes); `<7:6>` USB2 hub hops; `<5>` USB2 supported (0 = yes); `<4>` USB3.2 supported (0 = yes).
  - `<3>` lanes (0 one, 1 two); `<2>` optically isolated; `<0>` USB gen (0 Gen1, 1 Gen2+).

TBT3 cable Discover Mode VDO [VERIFIED: /usr/src/linux-headers-7.0.0-44/include/linux/usb/typec_tbt.h]:

- `USB_TYPEC_TBT_SID 0x8087`
- `TBT_CABLE_SPEED(_vdo_) FIELD_GET(GENMASK(18, 16), _vdo_)` with `TBT_CABLE_USB3_GEN1 1`, `TBT_CABLE_USB3_PASSIVE 2`, `TBT_CABLE_10_AND_20GBPS 3`
- `TBT_CABLE_ROUNDED_SUPPORT GENMASK(20,19)` (`TBT_GEN3_NON_ROUNDED 0`, `TBT_GEN3_GEN4_ROUNDED_NON_ROUNDED 1`)
- `TBT_CABLE_OPTICAL BIT(21)`, `TBT_CABLE_RETIMER BIT(22)`, `TBT_CABLE_LINK_TRAINING BIT(23)`, `TBT_CABLE_ACTIVE_PASSIVE BIT(25)`

Mapping for the cable ceiling: speed 3 means 20 Gb/s per lane, so 40000 Mbps over two lanes; 1 and 2 mean 10 Gb/s per lane, so 20000 [ASSUMED: per-lane reading of the TBT3 spec names; the kernel header only names the encodings].

## Ceiling sources (LINK-02)

| Ceiling | USB path | Thunderbolt path |
|---------|----------|------------------|
| active | `UsbDevice` link speed as is (aggregate) | `rx_speed` per lane x `rx_lanes`, on the router nearest the host on that port (D-06) |
| host | max `speed` over the root hubs of the device's controller: its own `usbN` **and** the companion root hub (see Pitfall 5); capped to 480 if the port's `usb_capability` lists neither `usb3` nor `usb4` | host router `generation` <= 3 gives 40000; generation 4 gives `None` unless a link on that host is seen at 40 Gb/s per lane, which gives 80000 (upstream Linux mapping) |
| cable | max(e-marker figure, TBT3 cable-mode figure) from the joined Type-C port's cable; `None` when no e-marker was read | same; on a live TB link a cable figure below active is floored to active (upstream rule, D-09 "never cable_limit") |
| device | `BosDescriptors::max_capable_mbps()` on the directly attached device | generation 1 gives 10000, 2 gives 20000, 3 gives 40000, 4 gives `None` unless 40/lane is seen (then 80000); the terminal router of a linear chain through passthrough routers (upstream "deep terminal") |
| hub | `DataRateAssessment.limiting_hub_mbps` / `limiting_hub_id` from `bos::attribute` (D-12) | none |

Existing values to reuse, quoted verbatim:

- `src/dbus/v6/cable.rs:99-108` [VERIFIED]:
  ```rust
  pub(super) fn cable_speed_mbps(s: CableSpeed) -> Option<u32> {
      match s {
          CableSpeed::Usb20 => Some(480),
          CableSpeed::Usb32Gen1 => Some(5_000),
          CableSpeed::Usb32Gen2 => Some(10_000),
          CableSpeed::Usb4Gen3 => Some(40_000),
          CableSpeed::Usb4Gen4 => Some(80_000),
          CableSpeed::Reserved(_) => None,
      }
  }
  ```
  This is the headline per-cable figure. It is **not** safe as the data-link cable ceiling for Gen 2x2 devices (Pitfall 6).
- `src/pd.rs:281-290` `cable_speed_max_gbps` [VERIFIED]: `Usb20 => 0`, `Usb32Gen1 => 5`, `Usb32Gen2 => 10`, `Usb4Gen3 => 40`, `Usb4Gen4 => 80`, `Reserved(_) => 0`. The 0 for USB2 makes it unusable as a ceiling; use a new datalink-specific mapping.

## Architecture Patterns

### System Architecture Diagram

```
 /sys/bus/thunderbolt/devices/*   /sys/class/typec/*        /sys/bus/usb/devices/*
   (routers, XDomain, usb4_portN)   (port, cable identity,    (root hub speed, device
          |                          plug altmode vdo,          speed, BOS)
          v                          usb_capability)                 |
   sysfs::thunderbolt -------+             |                         |
                             v             v                         v
                        Snapshot { tb, typec, pd, usb }  (DeviceManager::refresh)
                                         |
                                         v
                       Topology::build(usb, ports, pd, tb)
                        |  joins: typec<->usb, typec<->router (usb4_portN/connector),
                        |  route tree, root hub companions
                        v
           datalink::gather(port, topology) -> Ceilings { active, host, cable, device, hub }
                        |
                        v
           datalink::classify(&Ceilings, flags) -> DataLinkOutcome (incl. Fine)
                  |                                   |
                  | stored on attached entry          | stored on typec_port entry
                  v                                   v
      verdict producer data_link          trust::grade(cable flags, decode warnings,
      (Fine -> filtered)                    outcome, PD contract) -> TrustReport
                  |                                   |
                  +-------------+---------------------+
                                v
             DeviceSummary -> output.rs (CLI text/JSON) / dbus v6 sections + verdicts
                                |
                      Devices5 filter (no tb: entries) -> frozen v5
```

### Recommended Project Structure
```
src/
├── datalink.rs          # pure: Ceilings, DataLinkOutcome, classify(), constants
├── trust.rs             # pure: TrustState, TrustReport, grade(), precedence
├── emarker_silicon.rs   # pure: static VID -> chip maker table
├── usbids.rs            # parse(&str) pure; load(paths) behind sysfs feature; OnceLock cache
├── fingerprints.rs      # optional file reader (name at Claude's discretion; D-19)
├── thunderbolt.rs       # + rx/tx lane speed, lanes, authorized, key_present, xdomain, usb4 ports
├── sysfs/thunderbolt.rs # + XDomain enumeration, usb4_portN/{link,connector}
├── topology.rs          # + TB section: router_for_typec(), tb chain helpers (separate from DRM)
└── dbus/v6/thunderbolt.rs # only if a separate section builder is needed (03-10 touch map)
```

### Pattern 1: Tolerant TB link parsing (LINK-01)
**What:** Parse `"20.0 Gb/s\n"` to 20000 Mbps per lane. Anything else gives `None`.
```rust
/// Per-lane Mbps from a kernel `rx_speed`/`tx_speed` value ("20.0 Gb/s").
pub fn parse_tb_lane_speed_mbps(raw: &str) -> Option<u32> {
    let num = raw.trim().strip_suffix("Gb/s")?.trim();
    let gbps: f64 = num.parse().ok()?;
    if !(gbps.is_finite() && gbps > 0.0 && gbps < 1000.0) {
        return None;
    }
    Some((gbps * 1000.0).round() as u32)
}
```
XDomain detection (`sysfs/thunderbolt.rs`):
- The name must be `<u32>-<hex>` with no `.` (service) and no `:` (retimer).
- No `generation` file.
- `maxhopid` present, or `DEVTYPE=thunderbolt_xdomain` in `uevent`.
- Everything else without `generation` is still skipped.

The existing test `routers_without_generation_are_skipped` stays valid (it writes no `maxhopid`); add `xdomain_peers_are_kept` and `services_and_retimers_are_skipped`.

### Pattern 2: tb_class (D-06, spec 4.37)
Spec tokens (verbatim, DBUS-V6-DESIGN-SPEC.md 816-820): `legacy` (generation 1 or 2), `gen2_class` (10 Gbps per lane), `gen3_class` (20 Gbps per lane), `gen4_class` (40 Gbps per lane), `unknown`.

- Generation 1 or 2 gives `legacy` first.
- Otherwise map the per-lane rx speed: 10000 → `gen2_class`, 20000 → `gen3_class`, 40000 → `gen4_class`, anything else → `unknown`.
- Generation without a readable speed gives no key on Devices6 (absent fact), never a guess.
- An XDomain peer has no generation, so it is classed by speed only.

### Pattern 3: Compute once from raw data, store on the summary
`BuildContext` carries only `topology` [VERIFIED: src/summary/context.rs:23-27 `pub struct BuildContext<'a> { pub topology: Option<&'a Topology<'a>>, }`], and `dbus/v6.rs entries()` rebuilds the context with topology only. So:
- `datalink::gather(port: &TypeCPort, topo: &Topology) -> Option<Ceilings>` reads raw model data only. It does not depend on summary build order (typec summaries are built before USB ones in `build_summaries`).
- `from_typec_port_in` calls it and stores `data_link: Option<DataLinkOutcome>` (for trust) plus the graded `trust: Option<TrustReport>`.
- The attached entry's builder (`from_usb_device_in`, or the new TB router builder) calls the same fn for its own port (via `topology.typec_port_for_usb` / router join) and stores the outcome that the producer reads.
- New `Option` fields on `DeviceSummary` get `#[serde(skip_serializing_if = "Option::is_none")]` so existing `model.json` goldens only change where a value exists.
- Restrict `data_link` to entries joined to a Type-C port (or the first TB router). Plain USB devices on non-Type-C ports get none. LINK-02 says "per-port", and it avoids a `device_limit` on every keyboard (inferred).

### Pattern 4: Ported classifier (LINK-03), rule order from upstream DataLinkDiagnostic.swift
Constants (names at discretion; values from LINK-03 and upstream):
- `SAME_TIER_LOW = 0.9`, `SAME_TIER_HIGH = 1.111`
- `same_tier(a, b)`: if either is 0, they are same tier only if equal; else the ratio a/b is within [0.9, 1.111].
- `meaningfully_slower(a, b)`: `a < b * 0.9`.

Order:
1. A TB entry with `authorized == Some(false)` gives `blocked_by_security` (culprit host, no facts).
2. An XDomain peer gives `host_to_host` (facts `active_mbps`, `lanes`), never a culprit.
3. Preprocess the ceilings:
   - drop a host ceiling below active;
   - drop a device ceiling below active when it is the direct partner (keep it for the terminal of a multi-hop chain);
   - on a live TB link, floor the cable ceiling to active.
4. If cable < active, the two are not the same tier and there is no live TB link: `cable_contradicts_active` (facts `active_mbps`, `cable_max_mbps`).
5. caps = {cable, host, device} present.
   - If empty: `unknown_cable` if no cable figure was read, else no verdict (D-04).
6. expected = min(caps). If `meaningfully_slower(active, expected)`:
   - if the device does not exceed active, or no cable figure is known: `unknown_cable`;
   - else `degraded` (culprit unknown, with `companion_missing` from `DataRateAssessment`).
7. Else:
   - limiters = caps in the same tier as expected; faster = caps faster than expected.
   - If faster is empty: **Fine** (no published verdict, outcome kept for trust).
   - Else the culprit is the first limiter in order device, host, cable; the cable is named only as the unique floor.
   - A hub floor (D-12) gives `hub_limit` with `limiting_hub_id`. Insert it after the device check: a hub limiter applies when `bos::attribute` named a hub and the hub ceiling equals expected.

Spec 7.2 rows (verbatim, DBUS-V6-DESIGN-SPEC.md:1441-1449):

| Code | Severity | Culprit | Facts |
|------|----------|---------|-------|
| `cable_limit` | `notice` | `cable` | `active_mbps`, `cable_max_mbps`, `host_max_mbps`, `device_max_mbps` |
| `host_limit` | `info` | `host` | `active_mbps`, `host_max_mbps`, `device_max_mbps` |
| `device_limit` | `info` | `device` | `active_mbps`, `device_max_mbps`, `host_max_mbps` |
| `hub_limit` | `notice` | `hub` | `active_mbps`, `hub_max_mbps`, `limiting_hub_id` |
| `degraded` | `notice` | `unknown` | `active_mbps`, `host_max_mbps`, `cable_max_mbps`, `device_max_mbps`, `companion_missing` |
| `unknown_cable` | `info` | `unknown` | `active_mbps`, `host_max_mbps`, `device_max_mbps` |
| `cable_contradicts_active` | `notice` | `cable` | `active_mbps`, `cable_max_mbps` (both numbers, LINK-03) |
| `blocked_by_security` | `notice` | `host` | none |
| `host_to_host` | `info` | `none` | `active_mbps`, `lanes` |

Producer: `fn data_link(s: &DeviceSummary) -> Option<VerdictRef>` reads `s.data_link` and maps Fine to `Severity::Fine` (filtered). `PRODUCERS` today [VERIFIED: src/verdict.rs:390]: `const PRODUCERS: &[fn(&DeviceSummary) -> Option<VerdictRef>] = &[charging, data_rate, hub_power];`. Phase 5 appends `data_link, cable_trust`. Phase 4/6/7 may append in parallel: a one-line merge conflict, resolve by keeping all.

### Pattern 5: New decode warnings (LINK-04)
`CableDecodeWarning` is `#[non_exhaustive]` with `ReservedSpeed(u8), ReservedCurrent(u8)` [VERIFIED: src/pd.rs:162-169]. Add variants (names at discretion; rules from upstream USBPDVDO.swift):

| Warning | Rule | Flag token (spec 4.30) |
|---------|------|------------------------|
| invalid VDO version | passive valid only at 0; active valid at 0, 2, 3 | `invalid_vdo_version` |
| invalid termination | passive valid at 0, 1; active valid at 2, 3 | `invalid_termination` |
| EPR with 20 V max | passive, EPR bit set, max VBUS encoding != 3 (50 V) | `epr_with_20v_max` |
| reserved latency | 0; >= 9 on passive; >= 11 on active | `reserved_latency` |

- Latency ns for `cable.latency_max_ns`: 1..7 give 10..70.
- 8 (`>7 m`) is open-ended, so no key (spec row 1071 "or the open-ended top bucket").
- Active 9 → 1000 and 10 → 2000 (upstream).
- `cable.plug_type` per spec 4.39 (verbatim): `10b` → `type_c`, `11b` → `captive`, `00b`/`01b` → `reserved`.
- Only decode the PD3 layout; PD2 cables already have `vdo_layout` handling in `pd.rs`.

### Pattern 6: Trust grader (LINK-04, LINK-05)
States (spec 4.29 verbatim): `proven`, `clean`, `noted`, `warned`, `not_read`, `unknown`.

Precedence (D-02 plus inferred order): `epr_contradiction` > `proven` > `warned` > `noted` > `clean`; `not_read` when the cable is present but no identity VDOs were read. Rules:
- No VDOs, or the identity is not a cable: no flags at all (upstream CableTrustReport).
- `zero_vid` is a **note** when the VDO decodes clean (no decode warnings), or when the partner is a cable-identifying, non-power-brick device with a known non-zero VID; otherwise a **warning**.
- `vid_unknown`: a VID absent from usb.ids and the built-in table **and** the silicon table.
  - It is a note when the name is a recognized brand, else a warning.
  - 0xFFFF raises no flag (upstream).
  - A silicon VID (e.g. `0x315C` CPS, absent from host usb.ids) must not raise `vid_unknown` (inferred).
- `proven` (D-15) requires no contradiction (`cable_contradicts_active` gates it off), plus:
  - data-link outcome Fine with a cable speed claim, or `cable_limit` (cable at its rated speed); or
  - negotiated power `TypeCPowerSupply::negotiated_power_mw() >= cable max_watts * 1000 > 0`.
  - Text says "negotiated".
- Flags never set the tier above `warned` except EPR (no red tier). `trust.flags` always lists every flag regardless of state.

Spec 7.2 `cable_trust` rows (verbatim, :1464-1469):

| Code | Severity | Culprit | Facts |
|------|----------|---------|-------|
| `proven` | `info` | `none` | `proven_speed_mbps` or `proven_power_mw`, `cable_max_mbps` |
| `clean` | `info` | `none` | `notes_count`, `warnings_count` (both `0`) |
| `noted` | `info` | `cable` | `notes_count` |
| `warned` | `notice` | `cable` | `notes_count`, `warnings_count` |
| `epr_contradiction` | `warning` | `cable` | `cable_max_vbus_mv` (20000) |
| `not_read` | `info` | `unknown` | none |

### Pattern 7: E-marker silicon (LINK-06)
Upstream entries [VERIFIED: whatcable origin/main Database/EmarkerSilicon.swift, read this session]:
```
case 0x315C: return "CPS"       // Chengdu Convenientpower Semiconductor
case 0x2109: return "VIA"       // VIA Labs
case 0x2E87: return "Injoinic"
case 0x2E99: return "Hynetek"
case 0x04B4: return "Cypress"
```
Port as a `match` in `src/emarker_silicon.rs` with the MIT attribution header. A hit:
- sets `cable.emarker_chip_vendor`;
- shows "e-marker chip by X";
- suppresses `cable.vendor` (D-16);
- is a presentation hint, never a trust signal.

### Pattern 8: usb.ids and fingerprints (LINK-07, LINK-08)
- Pure `usbids::parse(text: &str) -> UsbIds`.
  - Vendor lines match `^[0-9a-f]{4}  name` (two spaces); device lines start with a tab.
  - Stop at the first line starting `C ` (class section).
  - Skip `#` comments; tolerate CRLF and invalid UTF-8 (`String::from_utf8_lossy`).
  - Host file: `/usr/share/misc/usb.ids`, 730543 bytes, 3427 vendor lines [VERIFIED: this host].
- Path resolution:
  1. `$USBEEHIVE_USB_IDS`.
  2. Each `XDG_DATA_DIRS` entry (default `/usr/local/share/:/usr/share/` when unset; entries carry trailing slashes on this host [VERIFIED]) joined with `usb/usb.ids`. That is not where Debian/Ubuntu put it: both `/usr/share/hwdata/usb.ids` and `/var/lib/usbutils/usb.ids` are absent here and `misc` exists [VERIFIED].
  3. `/usr/share/hwdata/usb.ids`.
  4. `/usr/share/misc/usb.ids`.
- Expose `DeviceManager::with_usb_ids(Option<PathBuf>)` (or a `UsbIdsSource` enum) so tests and the golden `model_json()` inject `tests/golden/usb.ids` explicitly (Pitfall 9).
- Lookup order for `identity.vendor` (spec 4.38): iManufacturer `descriptor` > `usb_ids` > `builtin_table`; TB entries use `kernel` (`vendor_name`).
- The fingerprints file is parsed with `serde_json` into `Vec<Fingerprint { vid: u16, pid: u16, xid: Option<u32>, name: String }>`:
  - skip invalid rows instead of failing the file;
  - cap the size (e.g. 4 MiB) and the name length.
- `identity.xid` = `vdos[1]` when non-zero (D-18), worded "claimed XID".

### Anti-Patterns to Avoid
- **Reading `key` content:** check `path_exists` only. `read_all_attrs` on a router reads every regular file, which as root includes `key`. Exclude `key`, `unique_id` and `boot_acl` from `raw_attributes` the same way `capture.rs` already does (`const TB_STRIP: &[&str] = &["unique_id", "key", "boot_acl"];` [VERIFIED: src/sysfs/capture.rs:79]).
- **Publishing "Thunderbolt 4/5":** only "class" wording (LINK-01, FIX-05).
- **Deriving the data link inside the producer:** producers get no `BuildContext`; compute at build time.
- **Re-deriving hub attribution:** reuse `bos::attribute` (D-12).
- **Raw strings on the wire:** every enum through a `match` to spec tokens.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Route parent and depth | new route parser | `Topology::tb_parent_route`, `Topology::tb_depth` [VERIFIED: src/topology.rs:261-277] | Already tested (`thunderbolt_route_tree`); D-07 |
| Hub attribution and companion | new hub walk | `bos::attribute` → `limiting_hub_id`, `companion_missing` | FIX-11 logic is subtle (D-12) |
| Type-C ↔ USB join | new matcher | `Topology::usb_for_typec`, `typec_port_for_usb` [VERIFIED: src/topology.rs:224-242] | Kernel-canonical partner child dir |
| Hex sysfs values | `u32::from_str_radix` on raw | `reader::read_hex` (strips `0x`) | Consistent tolerance |
| Bracketed choice lists | string slicing | `reader::read_bracketed` / `typec::bracketed` [VERIFIED: src/typec.rs:198-205] | `usb_capability` / `usb_mode` use brackets |
| Symlink basename | `fs::read_link` | `reader::resolve_link` | Reader-only rule |
| Cable VDO base decode | new decoder | `pd::CableVdo` (speed, current, max VBUS, EPR, layout) | Extend, do not fork |
| JSON parse | hand parser | `serde_json` | Already a dependency |

**Key insight:** most "new" facts are thin reads plus rules ported 1:1 from upstream; the risk is in joins and wire stability, not decoding.

## Common Pitfalls

### Pitfall 1: XDomain services and retimers look like peers
**What goes wrong:** keeping every `generation`-less entry pulls in `0-1.1` (service) and `0-0:1.1` (retimer) entries.
**How to avoid:** a name grammar check plus `maxhopid`.
**Warning signs:** `tb:` ids containing `.` or `:`.

### Pitfall 2: Host router has no speed or lanes
**What goes wrong:** treating a missing host `rx_speed` as "unknown link" or 0.
**How to avoid:** the active rate comes from the depth-1 router (the link partner of the host port), never from `X-0`.

### Pitfall 3: `authorized` absent is not false
**What goes wrong:** at `nopcie` and `dponly` levels the attribute is hidden, and on XDomain it never exists.
**How to avoid:** `authorized: Option<bool>`; only `Some(false)` gives `blocked_by_security`.

### Pitfall 4: Route byte vs `usb4_portN` adapter number
**What goes wrong:** joining a depth-1 router to the wrong Type-C port.
**How to avoid:** two independent joins. First the host router's `usb4_portN/connector` gives the typec port. The depth-1 router whose route low byte == N is behind it [ASSUMED: route = per-hop downstream adapter numbers, one byte per hop].
**Warning signs:** hardware UAT mismatch (already pending UAT 5 from Phase 3).

### Pitfall 5: False `host_limit` on a USB2 bus
**What goes wrong:** xHCI exposes USB2 and USB3 as separate root hubs (this host: `480 10000` pairs). A device on the USB2 bus would see host = 480.
**How to avoid:** host ceiling = max root hub speed of the device's controller. Find the companion via the root port `peer` link (the fixture builder already has `link_port_peer`), else via a shared parent controller path.

### Pitfall 6: Gen 2x2 over a "Gen2" e-marker
**What goes wrong:** a USB 3.2 Gen2 e-marker means 10 Gbps **per lane**. A Gen 2x2 device links at 20000 over it legitimately, so using 10000 as the ceiling gives a false `cable_contradicts_active`.
**How to avoid:** the cable ceiling is per-lane rate x lanes in use, with lanes = 2 when BOS `lane_counts()` shows x2 or active exceeds the single-lane rate. `cable_contradicts_active` fires only above per-lane x 2 (inferred; upstream treats Gen2 cables as Gen 2x2 capable).

### Pitfall 7: Generation 4 hides Gen3 vs Gen4
**What goes wrong:** USB4 v2 (80 Gbps) routers also report `generation` 4.
**How to avoid:** generation 4 gives an unknown ceiling unless 40 Gb/s per lane is seen; never map 4 to 40000 blindly.

### Pitfall 8: `Category` is exhaustive
**What goes wrong:** adding `ThunderboltDevice`/`ThunderboltPeer` breaks these matches [VERIFIED: grep]: `output.rs:222-225` (color), `output.rs:516-519` (`device_json` category), `dbus/v6.rs:151-153` (`category_token`).
**How to avoid:**
- Add the arms in the same commit.
- Devices5 uses `format!("{:?}")`, so filter TB entries out of Devices5 in `ListDevices`, `DeviceCount`, Devices5 `SnapshotJson` and `plan_v5` (`src/dbus/emit.rs:279`). Note that `dbus/v6.rs:297` calls `emit::plan_v5(state.manager.devices(), &diff)`, so filter the diff as well.
- Phase 7 adds `drm:` and has the same need: share one helper (e.g. `DeviceSummary::on_devices5()`), whichever phase lands first.
- `DeviceSummary::id()` needs a `tb:<route>` branch [VERIFIED: src/summary/mod.rs:245-253 returns `typec:`/`usb:`/empty].

### Pitfall 9: The in-process golden reads the host usb.ids
**What goes wrong:** `run_cli` sets `.env_clear()` and `.env("USBEEHIVE_USB_IDS", golden_dir().join("usb.ids"))` [VERIFIED: tests/golden.rs:132-134], but `model_json()` builds `DeviceManager::with_sysfs(Sysfs::with_root(root))` in-process [VERIFIED: tests/golden.rs:150-151] without it. An env-driven reader would load `/usr/share/misc/usb.ids` there.
**How to avoid:** use the injected path API in the harness (do not `set_var` in tests: it is process-global and racy).

### Pitfall 10: usb.ids changes existing vendor strings
**What goes wrong:** the pinned `tests/golden/usb.ids` has `05ac  Apple, Inc.` and `0bda  Realtek Semiconductor Corp.` [VERIFIED: read], so goldens that show "Apple" from `vendor.rs` change. Devices5 `vendor` would change too (spec: Devices5 unchanged).
**How to avoid:** review the golden diff; keep `DeviceSummary.vendor` for Devices5 or record the change as a fix in CHANGELOG (Open Question 3).

### Pitfall 11: Order dependence between typec and USB summaries
**What goes wrong:** `build_summaries` builds typec summaries first, so trust cannot read a USB summary's verdict.
**How to avoid:** Pattern 3 (compute from raw data through `Topology`).

### Pitfall 12: The OnceLock cache breaks fixtures
**What goes wrong:** a process-global usb.ids cache keyed on nothing returns the first file to every `DeviceManager` in the test binary.
**How to avoid:** key the cache by path, or hold the parsed table in the manager (`Arc<UsbIds>`).

## Code Examples

### Root hub speed and companion (sketch, values verified)
```rust
// Root hub speed: same `speed` attribute as devices ("480", "5000", "10000", "20000").
// Companion: max over both root hubs of one controller (Pitfall 5).
fn host_ceiling_mbps(dev: &UsbDevice, topo: &Topology) -> Option<u32> {
    let own = topo.root_hub(&dev.bus_port)?;            // src/topology.rs:147
    let peer = companion_root_hub(own, topo);            // new, TB-independent helper
    [Some(own), peer].into_iter().flatten()
        .filter_map(|r| r.speed_mbps())                  // existing accessor name may differ
        .max()
}
```
(`speed_mbps` and `companion_root_hub` are placeholders [ASSUMED names]; check `src/usb.rs` for the actual speed field.)

### Classifier skeleton
```rust
pub const SAME_TIER_LOW: f64 = 0.9;
pub const SAME_TIER_HIGH: f64 = 1.111;

pub fn same_tier(a: u32, b: u32) -> bool {
    if a == 0 || b == 0 { return a == b; }
    let r = a as f64 / b as f64;
    (SAME_TIER_LOW..=SAME_TIER_HIGH).contains(&r)
}

pub fn meaningfully_slower(a: u32, b: u32) -> bool {
    (a as f64) < (b as f64) * SAME_TIER_LOW
}
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| `cable.data_speed_limit` heuristic property | `data_link` verdict family | Phase 5 | Keep the property for Devices5 (frozen); Devices6 uses the verdict |
| Three flat `cable.trust.*` keys | `trust.state` + typed flags | Phase 5 | Devices5 keys unchanged |
| Static `vendor.rs` names | usb.ids first, static fallback | Phase 5 | Golden vendor strings change |
| `usb_capability` absent | `usb_capability` / partner `usb_mode` | late-2024 kernels | Optional input; absent means no cap |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | `usb4_portN/connector` resolves to the Type-C connector `portN` | Kernel formats, Pitfall 4 | `topology.via` join wrong or missing; UAT catches it |
| A2 | Route low byte of a depth-1 router == host adapter number N of `usb4_portN` | Pitfall 4 | Router joined to the wrong port |
| A3 | TBT3 cable speed 3 = 40000, 1/2 = 20000 aggregate | Kernel formats | Wrong cable ceiling on TB3 cables (mitigated by the floor-to-active rule) |
| A4 | A Gen2 e-marker supports Gen 2x2 (per-lane x lanes mapping) | Pitfall 6 | False `cable_contradicts_active` or a missed `cable_limit` |
| A5 | Trust precedence epr > proven > warned > noted > clean | Pattern 6 | A different state shown for flagged-but-proven cables |
| A6 | A silicon VID counts as known (no `vid_unknown`) | Pattern 6 | Extra warning on CPS/Injoinic/Hynetek cables |
| A7 | `data_link` only on entries joined to a Type-C port | Pattern 3 | Missing verdicts on non-Type-C ports (or noise if reversed) |
| A8 | XDomain detection via `maxhopid` / DEVTYPE | Pattern 1 | Peers dropped or services kept |
| A9 | A usb-ids crate bundles its data | Alternatives | None (no crate is chosen) |
| A10 | Helper names `speed_mbps`, `companion_root_hub` | Code Examples | Rename at implementation |

## Open Questions

1. **XID placement:** spec defines only `identity.xid` (row 981, "No PD identity, or XID is zero"); the cable's cert_stat XID has no `cable.xid` key.
   - Recommendation: publish the partner XID as `identity.xid` on the attached entry and show the cable XID in CLI text only. If wanted on the wire, add a `cable.xid` row to the spec first (additive, D-01).
2. **`vendor_source = database` (D-19) has no token in spec 4.38.** The verbatim tokens are `descriptor`, `usb_ids`, `builtin_table`, `pnp_ids`, `kernel`, `unknown`.
   - Recommendation: keep `cable.vendor_source` from usb.ids/builtin; publish the match only as `cable.fingerprint_name`. If `database` is wanted, add a 4.38 row first (additive).
3. **Devices5 vendor strings from usb.ids:** spec section 10 freezes Devices5 values except bug fixes.
   - Recommendation: treat it as a fix with a CHANGELOG line, or keep a separate legacy vendor field. This needs a decision at plan time (mark inferred).
4. **Spec inconsistency:** the 4.47 `cable_trust` code list omits `epr_contradiction`, which 7.2 and D-02 include. Follow 7.2; fix 4.47 additively.
5. **Runtime `Features`:** `usb_ids` and `cable_fingerprints` are capability names (spec 2.3) that depend on the host file existing, but `FEATURES` is a `const`.
   - Recommendation: add `thunderbolt` statically (the build reads it); compute `usb_ids` and `cable_fingerprints` in `fn features()` from the manager state, or defer them and note it.
6. **No TB or Type-C hardware on this host:** all TB behavior is fixture-only. Hardware UAT stays pending (human).

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Rust stable | build/test | ✓ | rustc 1.99.1 | — |
| Rust 1.85 toolchain | MSRV gate | ✓ | 1.85 installed | — |
| libudev (`watch`) | `cargo test` default | ✓ | pkg-config 259 | `--no-default-features` |
| dbus-run-session, gdbus | `scripts/dbus-smoke.sh` | ✓ | /usr/bin | — |
| `/usr/share/misc/usb.ids` | manual smoke of LINK-07 | ✓ | 730543 bytes | static table |
| `/usr/share/hwdata/usb.ids` | path order check | ✗ | — | next path |
| `/sys/bus/thunderbolt` | live TB check | ✗ | — | fixtures; human UAT |
| `/sys/class/typec` | live Type-C check | ✗ | — | fixtures; human UAT |
| Kernel headers | VDO bit reference | ✓ | /usr/src/linux-headers-7.0.0-44 | — |

**Missing dependencies with no fallback:** none for building. Live TB/Type-C verification needs other hardware (human UAT).

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust built-in `#[test]` (cargo test) + golden harness `tests/golden.rs` |
| Config file | none (Cargo.toml test targets) |
| Quick run command | `cargo test --lib datalink trust emarker usbids thunderbolt` (one filter per run; the module path filter) |
| Full suite command | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus` |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| LINK-01 | speed/lane parse, tb_class, XDomain kept, services/retimers skipped, `usb4_portN` join, `tb:` ids | unit + integration + golden | `cargo test --lib thunderbolt`; `cargo test --test golden tb_` | partial (`src/sysfs/thunderbolt.rs` tests) — extend |
| LINK-02 | ceilings gathered (companion root hub, `usb_capability`, TBT3 VDO, BOS, TB generation) | unit | `cargo test --lib datalink::tests::gather` | ❌ Wave 0 |
| LINK-03 | each of the nine codes plus Fine; tie-break; same tier; drop rules | unit (table-driven) + golden per code | `cargo test --lib datalink`; `cargo test --test golden` | ❌ Wave 0 |
| LINK-04 | decode warnings, zero_vid note/warning, softening, not_read, plug/latency/EPR keys | unit | `cargo test --lib pd cable trust` | partial — extend |
| LINK-05 | proven only via data link or negotiated power; EPR beats proven | unit | `cargo test --lib trust` | ❌ Wave 0 |
| LINK-06 | silicon table hits and "e-marker chip by X" | unit + golden | `cargo test --lib emarker_silicon` | ❌ Wave 0 |
| LINK-07 | usb.ids parse, path order, injected path, cert_stat XID | unit + golden | `cargo test --lib usbids`; `cargo test --test golden` | ❌ Wave 0 |
| LINK-08 | fingerprints tolerant parse, size cap, match | unit | `cargo test --lib fingerprints` | ❌ Wave 0 |
| Wire | Devices6 keys, `thunderbolt_device`/`thunderbolt_peer` categories, `verdict:data_link`/`verdict:cable_trust` in Features, Devices5 unchanged | integration | `cargo test --no-default-features --features dbus --test dbus_v6_interface`; `--test dbus_interface` must pass unedited | ✓ extend v6 only |

### Sampling Rate
- **Per task commit:** the targeted `cargo test --lib <module>` or `--test <file>`.
- **Per wave merge:** the full suite command plus `cargo clippy --all-features -- -D warnings`.
- **Phase gate:** the full suite green, goldens reviewed, `scripts/dbus-smoke.sh` run, then `/gsd:verify-work`.

### Wave 0 Gaps
- [ ] `tests/fixture_builder.rs` helpers:
  - `write_xdomain_peer(root, route, fields)` (no `generation`, with `maxhopid`)
  - `write_usb4_port(router_dir, n, link, connector_target)` (symlink)
  - `write_plug_altmode(port, svid, vdo)`
  - `write_root_hub_speed`
  - `write_usb_capability(port, "usb2 [usb3] usb4")`
  - `write_cert_stat`
  - TB link attrs via the existing `write_thunderbolt_router` fields
- [ ] Golden scenarios, one per code where reachable from sysfs:
  - `tb_dock_gen3_40g` (Fine; trust proven)
  - `tb_chain_two_routers`
  - `tb_xdomain_peer` (host_to_host)
  - `tb_unauthorized` (blocked_by_security)
  - `tb3_cable_20g_link` (no cable_limit)
  - `usb_cable_limit_gen1_cable`
  - `usb_host_limit_usb2_capability`
  - `usb_device_limit`
  - `usb_hub_limit` (reuse `ss_degraded_behind_usb2_hub`)
  - `cable_contradicts_active`
  - `unknown_cable_no_emarker`
  - `gen2x2_over_gen2_cable` (no false contradiction)
  - `emarker_silicon_cps`
  - `epr_with_20v_max`
- [ ] `tests/golden.rs`: the in-process `model_json()` uses the injected usb.ids path.
- [ ] Unit test modules in `datalink.rs`, `trust.rs`, `emarker_silicon.rs`, `usbids.rs`, the fingerprints reader.

## Security Domain

### Applicable ASVS Categories
| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | — |
| V3 Session Management | no | — |
| V4 Access Control | no (read-only daemon; no new methods) | — |
| V5 Input Validation | yes | Tolerant parsers that never panic: sysfs strings, usb.ids, fingerprints JSON; size caps; existing output escaping for device and file strings |
| V6 Cryptography | yes (secret handling) | Never read the TB `key` content; presence only |
| V8 Data Protection | yes | Strip `key`, `unique_id`, `boot_acl` from `raw_attributes`, JSON, captures; no serials |

### Known Threat Patterns
| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| TB key disclosure via `raw_attributes` / `--json` when run as root | Information disclosure | Denylist in `read_all_attrs` callers, matching `TB_STRIP` |
| Hostile `vendor_name`/`device_name` from a TB peer or a usb.ids line (bidi, control chars) | Spoofing | Existing escaping (the `hostile_strings` golden pattern); add a TB hostile-name case |
| Oversized or malformed usb.ids or fingerprints file | Denial of service | Size cap, line-based parse, skip bad rows |
| A fingerprints file as a trust signal | Spoofing | Name display only; never changes trust state |
| Bundling USB-IF data | Legal/compliance | Nothing from `data/known-cables.md` or USB-IF in the repo (LINK-08) |
| Environment path injection (`USBEEHIVE_USB_IDS`) into the root daemon | Tampering | Daemon environment is admin-controlled; parse as untrusted text anyway |

## Sources

### Primary (HIGH confidence)
- `/usr/src/linux-headers-7.0.0-44/include/linux/usb/pd_vdo.h`, `typec_tbt.h` (local, read)
- Worktree code: `src/{verdict,pd,typec,topology,thunderbolt}.rs`, `src/sysfs/{thunderbolt,capture,typec,reader,manager}.rs`, `src/dbus/{v5,v6,emit}.rs`, `src/dbus/v6/*`, `src/summary/*`, `src/output.rs`, `tests/golden.rs`, `tests/fixture_builder.rs`, `AGENTS.md`
- `.planning/specs/DBUS-V6-DESIGN-SPEC.md` (2.3, 4.29-4.39, 5, 7.2, 13), `REQUIREMENTS.md`, `ROADMAP.md`, `05-CONTEXT.md`, `03-10-SUMMARY.md`
- Upstream WhatCable `origin/main` (MIT): `DataLinkDiagnostic.swift`, `CableTrustReport.swift`, `CableTrust.swift`, `EmarkerSilicon.swift`, `USBPDVDO.swift`, `HostToHostLink.swift`, `IOThunderboltLink.swift`, `VendorDB.swift`

### Secondary (MEDIUM confidence)
- Kernel source fetched via the web: `drivers/thunderbolt/switch.c`, `xdomain.c`, `usb4_port.c`, `drivers/usb/core/sysfs.c`; ABI docs `sysfs-bus-thunderbolt`, `sysfs-class-typec`, `sysfs-bus-typec`

### Tertiary (LOW confidence)
- Route byte vs adapter mapping and the connector link target (training knowledge, flagged ASSUMED)

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH — no new crates.
- Kernel formats: HIGH for print formats and VDO bits (source/header); MEDIUM for joins (ASSUMED).
- Architecture: HIGH — follows the Phase 3 seams and the AGENTS.md recipe.
- Rules: HIGH — ported from upstream source read in full; MEDIUM for the inferred trust precedence and the Gen 2x2 mapping.
- Pitfalls: HIGH — grounded in code read this session.

**Research date:** 2026-12-07
**Valid until:** 2027-01-06 (kernel ABI stable; upstream WhatCable moves faster, so re-check DataLinkDiagnostic before porting if more than 30 days pass)
