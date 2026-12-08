# Phase 5: Thunderbolt link, data-link verdict and cable trust - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** unattended (no user questions; every decision below comes from the spec, REQUIREMENTS or ROADMAP, or is marked `(inferred)`)

<domain>
## Phase Boundary

Each USB-C and Thunderbolt port says which party limits its data link (host, cable, device, hub) with the numbers behind it, and each cable carries a graded, honestly worded trust report with real vendor and e-marker chip names. Requirements LINK-01..LINK-08. LINK-09 (DP lanes) is Phase 7. Delivered in CLI text, `--json` and Devices6.

</domain>

<decisions>
## Implementation Decisions

### Wire contract (locked by DBUS-V6-DESIGN-SPEC)
- **D-01:** Key names, enum tokens (4.21, 4.29-4.32, 4.37-4.39), verdict codes and severities (7.2 `data_link`, `cable_trust`) are taken verbatim from the spec; Phase 5 only adds. No reshaping.
- **D-02 (U-02):** `cable_trust` stays below `warning` except `epr_contradiction` (flag `epr_with_20v_max`), which is `warning`, culprit `cable`, and takes precedence over `warned`.
- **D-03 (U-04):** Thunderbolt routers (`thunderbolt_device`) and XDomain peers (`thunderbolt_peer`) are their own entries with `tb:` ids. Host routers (route ending `-0`) are not entries (consistent with "host routers are not entries" in `topology.parent_id`). (inferred from spec row text)
- **D-04:** `data_link` lives on the entry directly attached to the port (first USB device or hub below the root hub, or the first TB router); `typec_port` reaches it via `topology.usb_device_id` / `topology.via`. A `data_link` verdict is produced only when at least two ceilings or an active rate are comparable; otherwise no verdict (spec: "No comparable ceiling known").

### Thunderbolt link (LINK-01)
- **D-05:** Extend `ThunderboltRouter` with `rx_speed`, `tx_speed`, `rx_lanes`, `tx_lanes`, `authorized`, `key` presence, and an `xdomain` flag; kernel `rx_speed` is read as `"20.0 Gb/s"`-style text and parsed to Mbps per lane (tolerant: unreadable -> None, never panic). XDomain entries live under the same bus dir (`<domain>-<route>` names with `device_name`/`vendor_name`, no `generation`); today they are dropped by the `generation == 0` filter, so enumeration is extended to keep them with `xdomain = true`. (inferred; verify against kernel docs `Documentation/admin-guide/thunderbolt.rst` in research)
- **D-06:** `tb_class` from per-lane speed and generation: 10 Gbps/lane `gen2_class`, 20 `gen3_class`, 40 `gen4_class`, generation 1/2 `legacy`; label text "USB4 40 Gbps (Thunderbolt 4 class)", never "Thunderbolt 4/5". Aggregate Mbps = lane speed x lanes, multiplied only for Thunderbolt (LINK-02). A Gen 2x2 USB device (`speed=20000`, `rx_lanes=2`) counts as 20 Gbps.
- **D-07:** Chain position comes from the route string using the existing `Topology::tb_parent_route`/`tb_depth` (assumption already recorded: one hex byte per hop). `topology.via` joins a Type-C port to its router through `usb4_portN/connector` (resolve the link by `reader::resolve_link`); absent join -> no key. Hardware verification is pending UAT.
- **D-08:** The Thunderbolt section is kept separate in `topology.rs` (own functions, own tests) because Phase 7 edits the same file for the DRM join.

### Data-link verdict (LINK-02, LINK-03, LINK-05)
- **D-09:** New pure module `src/datalink.rs`: `Ceilings { active, host, cable, device, hub }` in Mbps in, `DataLinkVerdict { code, culprit, facts }` out. All thresholds are named constants. Rules: min of ceilings vs active; ratio within 0.9..1.111 = same tier; a limiter far below the achieved rate is dropped (stale/contradicted ceiling); tie-break device, host, cable; multi-hop TB compares against the end device; USB `speed` used as-is, lanes multiply only for TB; a TBT3 cable linked at 20 Gb/s per lane never yields `cable_limit`.
- **D-10:** Host ceiling: root hub `usbN/speed` and `usb_capability` modes (research must pin the sysfs format, ROADMAP flag). Cable ceiling: e-marker cable speed (max over USB 3.x speed and, for Thunderbolt, the TBT3 cable-mode VDO / Active Cable VDO2 per kernel `pd_vdo.h`). Device ceiling: BOS `max_capable_mbps` for USB, router `generation`/lane speed for TB.
- **D-11:** `blocked_by_security` when `authorized` is false; `host_to_host` on XDomain peers (no culprit, lanes fact); `unknown_cable` when no e-marker was read and the cable could be the limiter; `cable_contradicts_active` carries both numbers when active exceeds the e-marker ceiling.
- **D-12:** `hub_limit` reuses the Phase 3 hub attribution (`limiting_hub_id`, FIX-11 companion check) rather than re-deriving it. (inferred)
- **D-13:** Codes live in `verdict.rs` as a new producer `data_link` (one `PRODUCERS` line); the CLI shows it as a "Data link" line under the port.

### Cable trust (LINK-04, LINK-05, LINK-06)
- **D-14:** Grading rules per LINK-04 and the existing `v6/trust.rs`: zero VID with clean VDO = note; registered partner VID softens a blank e-marker VID unless a power brick; no flags when no VDOs read (`not_read`). New decode warnings (invalid VDO version, termination, EPR with 20 V max, reserved latency) are pure fns in `src/cable.rs`/`pd.rs`. "Known vendor" wording, never "registered". Plug type, EPR capable and latency exposed per spec keys.
- **D-15:** `trust.state` and the `cable_trust` verdict are derived by one pure grader in a new `src/trust.rs`, used by CLI, JSON and Devices6 (single source). `proven` appears only when the data-link verdict is at rated speed (no limiter, active >= cable ceiling) or the PD contract meets the cable's rated power; text says "negotiated", never "delivered". No red tier.
- **D-16:** E-marker silicon table (CPS, VIA, Injoinic, Hynetek, Cypress, ...) ported from upstream `Database/EmarkerSilicon.swift` into a new `src/emarker_silicon.rs`; a hit gives `cable.emarker_chip_vendor` and the text "e-marker chip by X", and suppresses `cable.vendor`.

### Vendor names, XID, fingerprints (LINK-07, LINK-08)
- **D-17:** New `src/usbids.rs`: parser for system `usb.ids` (`$USBEEHIVE_USB_IDS` first, then `XDG_DATA_DIRS`/usb/usb.ids, `/usr/share/hwdata/usb.ids`, `/usr/share/misc/usb.ids`), lazy-loaded once, static `vendor.rs` table as fallback; `vendor_source` token reports which won. File reads go through the sysfs reader helpers or a small injected-path API; the goldens harness already sets `USBEEHIVE_USB_IDS` to `tests/golden/usb.ids`, so goldens stay host independent. Env var wins over hardcoded paths (user rule).
- **D-18:** `identity/cert_stat` XID decoded and shown as the cable's claim ("claimed XID"), `identity.xid` omitted when zero.
- **D-19:** Fingerprints file: optional, user-fetched, never bundled and no USB-IF data in the repo. Path from `$USBEEHIVE_CABLE_FINGERPRINTS`, else `$XDG_DATA_HOME/usbeehive/cable-fingerprints.json` (inferred; format: JSON list of `{vid, pid, xid?, name}` documented in README and parsed tolerantly). A match gives `cable.fingerprint_name` and `vendor_source = database`. A `scripts/` fetch helper is out of scope; only the reader and docs ship. (inferred)

### Integration (shared files, additive only)
- **D-20:** Shared-file edits stay one-liners: `PRODUCERS` (+2), `SECTION_BUILDERS`/`FEATURES` (+`thunderbolt` section if needed, `verdict:data_link`, `verdict:cable_trust`), one `BuildContext` field (usb.ids/fingerprints handle, TB index), `DAEMON_SUBSYSTEMS` (+`thunderbolt`), `output.rs` labels, `CHANGELOG.md` Unreleased. Logic in new modules. `tests/dbus_interface.rs` and Devices5 stay untouched.
- **D-21:** Goldens: new fixtures for each verdict code and for TB chain/XDomain/TB3-cable cases land as reviewed golden diffs in the same commit as the code.

### Research resolutions (inferred, added after 05-RESEARCH.md)
- **D-22:** XID: publish the partner XID as `identity.xid`; the cable's `cert_stat` XID is shown in CLI text only ("claimed XID") with no new wire key. (inferred; RESEARCH open question 1)
- **D-23:** Fingerprint matches publish only `cable.fingerprint_name`; `cable.vendor_source` keeps the spec 4.38 tokens (`usb_ids`, `builtin_table`, ...); no new `database` token. Overrides D-19's "vendor_source = database". (inferred)
- **D-24:** `usb.ids` names reach the CLI and Devices6 only. Devices5 vendor strings stay byte-identical (frozen; `tests/dbus_interface.rs` unedited). The usb.ids path is injected through an explicit `DeviceManager` API so `model.json` goldens never read the host. (inferred; RESEARCH open question 3)
- **D-25:** `FEATURES` gets `thunderbolt`, `verdict:data_link`, `verdict:cable_trust` statically; `usb_ids` and `cable_fingerprints` are advertised only if cheaply computable at runtime, else deferred and noted. The spec 4.47 omission of `epr_contradiction` is fixed additively (7.2 wins). (inferred)
- **D-26:** `tb:` entries need new `Category` variants and must be filtered out of Devices5 (`ListDevices`, `DeviceCount`, `SnapshotJson`, `plan_v5`) so Devices5 output is unchanged; the planner must budget the exhaustive-match fallout.

### Claude's Discretion
Module layout inside the new files, test fixture naming, exact CLI wording beyond the quoted phrases, and constants' names.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Project
- `AGENTS.md` - conventions, "Adding a Devices6 section or verdict family", release gate
- `.planning/ROADMAP.md` Phase 5 and Notes (research flags: TB `rx_speed` format, XDomain sysfs, TBT3 cable-mode VDO, Active Cable VDO2 bits vs kernel `pd_vdo.h`, `usb_capability` format)
- `.planning/REQUIREMENTS.md` LINK-01..LINK-08
- `.planning/specs/DBUS-V6-DESIGN-SPEC.md` User decisions U-01..U-04; 4.21-4.22, 4.29-4.32, 4.37-4.39; 5 (key table rows `link.*`, `cable.*`, `trust.*`, `topology.tb_*`); 7.2 `data_link`, `cable_trust`; 13 "Phase 5"
- `.planning/specs/DBUS-V6-CONSUMER-SPEC.md` - usbee consumer view of the same keys
- `.planning/specs/WHATCABLE-SYNC.md`, `.planning/specs/FURTHER-WINS.md` - upstream feature list
- `.planning/phases/03-model-refactor-and-devices6-skeleton/03-10-SUMMARY.md` - file-touch map, shared-file merge hot spots

### Upstream reference (read via `git -C /home/blk/projects/oss/whatcable show origin/main:<path>`, MIT)
- `Sources/WhatCableCore/USB/DataLinkDiagnostic.swift`, `Sources/WhatCableCore/Thunderbolt/*`, `Sources/WhatCableCore/Cable/CableTrustReport.swift`, `Sources/WhatCableCore/Database/EmarkerSilicon.swift`, `data/known-cables.md`

### Kernel
- Kernel `Documentation/admin-guide/thunderbolt.rst` and `include/linux/usb/pd_vdo.h` (cable VDO bits)

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `src/thunderbolt.rs` / `src/sysfs/thunderbolt.rs`: router model and enumeration (no speeds/lanes/authorized, drops XDomain).
- `src/topology.rs`: `tb_parent_route`, `tb_depth`, `hub_chain`, Type-C/USB joins; `Topology::build` already receives routers.
- `src/dbus/v6/trust.rs`: flag grading skeleton; `v6/link.rs`, `v6/cable.rs`, `v6/topology.rs` with Phase 5 placeholders noted in their docs.
- `src/bos.rs` `DataRateAssessment`, `src/pd.rs` cable VDO decoders and `CableDecodeWarning`, `src/cable.rs` `CableInfo` trust fields.
- `src/verdict.rs` `PRODUCERS` + `Family::{DataLink, CableTrust}` already declared.
- `src/vendor.rs` static fallback.

### Established Patterns
- Absent fact -> no key; unmapped enum -> `unknown` (03-10 rule). Section builder fn(&DeviceSummary,&BuildContext). Goldens regenerate via `USBEEHIVE_UPDATE_GOLDEN=1`.

### Integration Points
- `sysfs/manager.rs build_summaries` (router entries and context fill), `summary/typec.rs`/`usb.rs` (one call each), `dbus/v6.rs`, `bin/usbeehived.rs DAEMON_SUBSYSTEMS`.

</code_context>

<specifics>
## Specific Ideas
- Wording: "USB4 40 Gbps (Thunderbolt 4 class)", "e-marker chip by X", "known vendor", "claimed XID", proven says "negotiated".
</specifics>

<deferred>
## Deferred Ideas
- LINK-09 DP lanes (Phase 7); `sources.*` labels and `--report` (Phase 9); fingerprints fetch helper script; any red trust tier (FUT-03).
</deferred>

---

*Phase: 05-thunderbolt-link-data-link-verdict-and-cable-trust*
*Context gathered: 2026-12-07 (unattended)*
