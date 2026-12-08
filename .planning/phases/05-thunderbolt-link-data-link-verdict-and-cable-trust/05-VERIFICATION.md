---
phase: 05-thunderbolt-link-data-link-verdict-and-cable-trust
verified: 2026-12-07T21:30:00Z
status: human_needed
score: 5/5 must-haves verified
covered_files:
  - ".planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-01-PLAN.md"
  - ".planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-01-SUMMARY.md"
  - ".planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-02-PLAN.md"
  - ".planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-02-SUMMARY.md"
  - ".planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-03-PLAN.md"
  - ".planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-03-SUMMARY.md"
  - ".planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-04-PLAN.md"
  - ".planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-04-SUMMARY.md"
  - ".planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-05-PLAN.md"
  - ".planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-05-SUMMARY.md"
  - "src/datalink.rs"
  - "src/dbus/v6/link.rs"
  - "src/dbus/v6/trust.rs"
  - "src/emarker_silicon.rs"
  - "src/fingerprints.rs"
  - "src/output.rs"
  - "src/summary/thunderbolt.rs"
  - "src/summary/typec.rs"
  - "src/thunderbolt.rs"
  - "src/topology.rs"
  - "src/trust.rs"
  - "src/usbids.rs"
  - "tests/dbus_v6_interface.rs"
  - "tests/golden.rs"
covered_digest: "v4:sha256:b5c590588b123c96678011490b139adda287f57f4141e5266b359864cbb9f165"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "Plug a real Thunderbolt 3/4 dock (and a daisy-chained second device) into a Type-C port on a Linux host; run `usbeehive` and `usbeehive --json`"
    expected: "`tb:` entries show per-lane speed, lane width, route and depth; the Type-C port shows `Thunderbolt route`; the class reads 'USB4 40 Gbps (Thunderbolt 4 class)' or 'Thunderbolt 3 (40 Gbps) class', never a bare 'Thunderbolt 4'; the data link names the right party"
    why_human: "Needs a real TB/USB4 chain. Goldens use synthetic sysfs trees; actual kernel `rx_speed`/`rx_lanes`/`usb4_portN/connector` output on hardware can differ."
  - test: "Connect a TB/USB4 peer computer (XDomain) and a host with a TB security level that leaves a device unauthorized"
    expected: "XDomain peer shows 'host-to-host, no culprit'; an unauthorized device shows 'blocked'"
    why_human: "Needs two machines / a security-level-locked host; the XDomain sysfs shape is inferred from research."
  - test: "Use real e-marked cables: a TBT3 20 Gb/s-per-lane cable, a USB 3.2 Gen 1 e-marked cable on a 10 Gbps SSD, a zero-VID cable, a cable with a CPS/VIA/Injoinic/Hynetek e-marker chip, an EPR 240 W cable"
    expected: "TBT3 cable never gets `cableLimit`; the Gen 1 cable gets `cableContradictsActive` with both numbers; zero-VID clean cable is a note; chip-maker VIDs read 'e-marker chip by X'; 'proven' appears only after the link or PD contract met the rating, worded 'negotiated'"
    why_human: "Real e-marker VDO contents cannot be checked here. The review-fix judgment calls (WR-01: the TBT3 allowance applies only to an e-marker that reads exactly USB 3.2 Gen 2; IN-05: a gen 4 device ceiling needs a 40 Gb/s lane on its own link) are marked 'requires human verification' in 05-REVIEW-FIX.md."
  - test: "Install a real system `usb.ids` (hwdata) and run `usbeehive` without `USBEEHIVE_USB_IDS`; then drop a user-fetched cable-fingerprints JSON file at the documented path"
    expected: "Real vendor names appear from the system file; a matching cable is named 'Cable matches fingerprint: NAME'"
    why_human: "Goldens pin the usb.ids input, so the live host search path (`XDG_DATA_DIRS`, `/usr/share/hwdata`, `/usr/share/misc`) is only unit-tested with injected paths."
  - test: "Look at the CLI line for a cable that is `proven` but carries a warning flag (e.g. the `tb_dock_joined_port` golden shape)"
    expected: "The line reads as proven but yellow, with the warning flag listed beneath; confirm that this is the wording the maintainer wants (WR-05: a link proof beats `warned`, and the verdict reads `notice`)"
    why_human: "Judgment call on presentation, not a code defect."
---

# Phase 5: Thunderbolt link, data-link verdict and cable trust Verification Report

**Phase Goal:** Each USB-C and Thunderbolt port says which party limits its data link (host, cable, device or hub) and shows the numbers behind it. Each cable carries a graded, honestly worded trust report with real vendor and e-marker chip names.
**Verified:** 2026-12-07
**Status:** human_needed
**Re-verification:** No, initial verification
**Worktree / branch:** `/home/blk/projects/oss/usbeehive/.claude/worktrees/agent-p5-70d69d`, `phase-5`, HEAD `c51059e`

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| #   | Truth | Status | Evidence |
| --- | ----- | ------ | -------- |
| 1 | TB/USB4 routers and XDomain peers appear with per-lane speed, lane width, chain position (route string), generation class labeled "... class", never bare "Thunderbolt 4". A Type-C port shows its Thunderbolt route when `usb4_portN/connector` resolves | VERIFIED | `src/thunderbolt.rs:141-175` (`TbClass` labels "USB4 40 Gbps (Thunderbolt 4 class)", a gen 3 router "Thunderbolt 3 (40 Gbps) class"; unit test at :299 and :333 bans bare brands). `src/topology.rs:311,335` `router_for_typec` / `typec_port_for_router`. Golden `tb_dock_joined_port.list.txt` shows "Thunderbolt route 0-1" on the port; `tb_chain_two_routers.list.txt` shows "Route 0-301, depth 2"; `tb_xdomain_peer` shows the 2 x 20 Gb/s link. Devices6 test `thunderbolt_entries_carry_link_and_chain_keys` asserts `rx_lanes`, `rx_lane_speed_mbps`, `tb_class`, `tb_route`, `tb_depth`, `parent_id`, XDomain peer. grep of all goldens: every "Thunderbolt 3/4/5" mention is followed by "class". |
| 2 | Per-port data-link verdict yields `cableLimit`, `hostLimit`, `deviceLimit`, `hubLimit`, `degraded`, `unknownCable`, `cableContradictsActive` (both numbers), `blockedBySecurity`, host-to-host in the CLI, JSON and Devices6. Gen 2x2 (`speed=20000`, `rx_lanes=2`) counts as 20 Gbps; a TB3 cable at 20 Gb/s per lane never gets `cableLimit` | VERIFIED | Goldens (CLI JSON `code`): cable_limit `usb_cable_limit_gen1_cable`; host_limit `usb_host_limit_usb2_capability`; device_limit `usb_device_limit`, `tb_chain_two_routers`; hub_limit `usb_hub_limit`; degraded `usb_degraded_link`; unknown_cable `unknown_cable_no_emarker`; cable_contradicts_active `cable_contradicts_active`, `gen2x1_over_gen1_cable`; blocked_by_security `tb_unauthorized`; host_to_host `tb_xdomain_peer`. One classifier (`datalink::classify`) feeds the CLI (`output.rs` `data_link_json`) and Devices6 (`datalink::producer`, generic over every code; facts carry both active and cable figures for `cable_contradicts_active`). Devices6 integration tests assert `cable_limit`, `blocked_by_security`, `host_to_host` explicitly; the other codes reach Devices6 through the same generic producer. Goldens `gen2x2_over_gen2_cable` ("20 Gbps ... at the full rate of the host, cable and device") and `tb3_cable_20g_link` (40 Gbps, no cable_limit) cover the two named cases. Tie-break order device, hub, host, cable and the 0.9..1.111 band are in `classify` (`src/datalink.rs:181,256-340`); multi-hop compares to the end device (`assess_router`, golden `tb_chain_two_routers`). |
| 3 | Cable trust shows graded note/warning flags: zero VID with clean VDO is a note; no flags when no VDOs read. Shows decode warnings, plug type, EPR capability and latency; says "known vendor" not "registered". "proven" appears only after the data-link verdict or PD contract showed the cable meeting its rating, worded as negotiated, never delivered. No red tier | VERIFIED (see Notes) | `src/trust.rs` `grade`: NotRead returns before any flag (golden `cable_not_read`: "e-marker not read, no flags possible"); zero VID + clean VDO or a non-power-brick known partner = note (golden `zero_vid_clean_cable`: "note: vendor ID is zero"). Decode warnings are flags (golden `epr_with_20v_max`, `reserved_latency` in `epr_charger_epr_cable`). Plug type, EPR capability and latency are Devices6 `cable.plug_type`, `epr_capable`, `latency_max_ns` (test `emarked_epr_cable_publishes_its_claims`). Wording: `src/trust.rs` has "not a known vendor"; test `wording_never_says_registered_or_delivered` passes. `proven` needs `proven_speed` (only `Fine` or `CableLimit`, never `CableContradictsActive`) or a PD-contract match (`proven_power_mw`, selected source PDO); the text reads "negotiated" / "contract". `TrustState` has Proven, Clean, Noted, Warned, NotRead: no red tier. |
| 4 | A cable VID of an e-marker chip maker reads "e-marker chip by X". Vendor names come from system `usb.ids` (`$USBEEHIVE_USB_IDS`, `XDG_DATA_DIRS`, `/usr/share/hwdata`, `/usr/share/misc`) with the static table as fallback; goldens independent of host. `cert_stat` XID shown as the cable's claim | VERIFIED | `src/emarker_silicon.rs` (CPS, VIA, Injoinic, Hynetek, Cypress); golden `emarker_silicon_cps`: "e-marker chip by CPS", no `vid_unknown`. `src/usbids.rs:152-191` search order env, each absolute `XDG_DATA_DIRS` entry, hwdata, misc; the order test `path_order_env_then_xdg_then_hwdata_then_misc` passes. Wired: `src/main.rs:73` and `src/bin/usbeehived.rs:117` call `with_system_names()`. `tests/golden.rs` passes the pinned `tests/golden/usb.ids` through `USBEEHIVE_USB_IDS` (env_clear) and `with_usb_ids` in-process. Golden `xid_claims`: "Cable claimed XID 0x5678" (a claim); Devices6 `identity.xid` (test `identity_xid_and_vendor_source`). |
| 5 | A user-fetched cable fingerprints file names matching cables; the crate bundles nothing from USB-IF | VERIFIED | `src/fingerprints.rs` loads `$USBEEHIVE_CABLE_FINGERPRINTS`; golden `cable_fingerprint_match`: "Cable matches fingerprint: Example Fingerprinted Cable (by the e-marker's own claims)". Test `fingerprint_match_names_the_cable_and_changes_no_trust`. The only data files are a 10-line synthetic `tests/golden/usb.ids` ("a usbeehive test fixture, NOT the real database") and a 7-line synthetic `cable-fingerprints.json`. `git ls-files` shows no other `usb.ids`, database, CSV or PDF; the largest tracked files are specs and `src/bos.rs`. README says it bundles no cable database and no USB-IF data. |

**Score:** 5/5 truths verified, 0 behavior-unverified. Behavior-dependent truths (the `proven` gating, tie-break and contradiction rules) are exercised by passing unit tests and goldens, not by presence alone.

### Guardrail Checks Requested

| Check | Result | Evidence |
| ----- | ------ | -------- |
| `tests/dbus_interface.rs` unedited since base `f19f754` | PASS | `git log f19f754..HEAD -- tests/dbus_interface.rs` is empty; `git diff f19f754 HEAD --stat -- tests/dbus_interface.rs` is empty |
| No existing `*.model.json` golden changed | PASS | Base has 20 `*.model.json`; `git diff f19f754 HEAD --name-status -- 'tests/golden/*.model.json'` lists only `A` (22 added), no `M` or `D`. The Devices5 payload is byte-identical for every pre-existing scenario |
| No USB-IF data bundled | PASS | See truth 5; no non-synthetic database in the tree |
| Debt markers (TBD/FIXME/XXX) in modified source | PASS | No hit in added lines of `src`, `tests/*.rs`, `examples` |

### Required Artifacts

| Artifact | Expected | Status | Details |
| -------- | -------- | ------ | ------- |
| `src/datalink.rs` | classifier, `assess_port`, `assess_router`, producer | VERIFIED | 64 KB, substantive, wired from `summary/usb.rs:449`, `summary/typec.rs:95`, `summary/thunderbolt.rs:59`, `verdict.rs:395` |
| `src/trust.rs` | grader, producer | VERIFIED | wired from `summary/typec.rs`, `verdict.rs` PRODUCERS |
| `src/emarker_silicon.rs` | chip table | VERIFIED | five makers, used by `trust.rs` and the CLI line |
| `src/usbids.rs`, `src/fingerprints.rs` | name sources | VERIFIED | wired through `DeviceManager::with_system_names` in the CLI and the daemon |
| `src/summary/thunderbolt.rs` | `tb:` entries | VERIFIED | |
| Per-code goldens (22 new `*.model.json` scenarios, with `.json`, `.list.txt`, `.tree.txt`) | pinned output | VERIFIED | all present, all pass |

### Key Link Verification

| From | To | Status | Details |
| ---- | -- | ------ | ------- |
| `summary/typec.rs` | `trust::grade` | WIRED | uses the stored `data_link` and the port's PD capabilities |
| `verdict.rs` PRODUCERS | `datalink::producer`, `trust::producer` | WIRED | Devices6 families `data_link`, `cable_trust` |
| `sysfs/manager.rs` | `usbids` / `fingerprints` | WIRED | `main.rs:73`, `usbeehived.rs:117` |
| `tests/golden.rs` | `usb.ids` pin | WIRED | `USBEEHIVE_USB_IDS` and `with_usb_ids` |
| `topology` `usb4_port` join | Type-C port and `tb:` entry | WIRED | `router_for_typec` / `typec_port_for_router` |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
| -------- | ---- | ------ | --------- | ------ |
| Data-link line | `Ceilings` | sysfs root hub speed, `usb_capability`, e-marker VDO, BOS, TB router attrs | yes | FLOWING |
| Cable trust | `TrustReport` | identity VDOs, data-link verdict, source PDOs | yes | FLOWING |
| Vendor names | `NameDb` | system `usb.ids` or static table | yes | FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
| -------- | ------- | ------ | ------ |
| Default-feature suite | `rtk bypass cargo test` | 553 tests pass across targets (436 lib, 45 golden, 35 v6 etc.), 0 failed | PASS |
| `--features dbus` suite | `rtk bypass cargo test --no-default-features --features dbus` | all targets ok, 0 failed | PASS |
| No-default-features | `rtk bypass cargo test --no-default-features` | 328 lib + others ok, 0 failed | PASS |
| Format | `rtk bypass cargo fmt --all --check` | clean | PASS |
| Clippy | `rtk bypass cargo clippy --all-targets --all-features -- -D warnings` | clean | PASS |

### Probe Execution

SKIPPED: no probe scripts declared; `scripts/dbus-smoke.sh` needs a session bus and is not a phase probe.

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
| ----------- | ----------- | ----------- | ------ | -------- |
| LINK-01 | 05-01, 05-03 | TB/USB4 link decode, class labels, route chain, XDomain, `usb4_portN` join | SATISFIED | truth 1 |
| LINK-02 | 05-02, 05-03 | Per-port data-link min of host/cable/device | SATISFIED | truth 2 |
| LINK-03 | 05-02, 05-03 | Verdict codes, tie-break, tier band, multi-hop | SATISFIED | truth 2 |
| LINK-04 | 05-04 | Graded trust, decode warnings, plug, EPR, latency, "known vendor" | SATISFIED | truth 3 (plug, EPR and latency are on Devices6 `cable`; the CLI text shows the decode-warning flags only) |
| LINK-05 | 05-04 | Evidence-only "proven", no red tier | SATISFIED | truth 3 |
| LINK-06 | 05-04 | E-marker silicon | SATISFIED | truth 4 |
| LINK-07 | 05-05 | usb.ids names, XID | SATISFIED | truth 4 |
| LINK-08 | 05-05 | User-fetched fingerprints, nothing bundled | SATISFIED | truth 5 |

All eight IDs LINK-01..LINK-08 appear in PLAN frontmatter (05-01: LINK-01; 05-02: LINK-02, LINK-03; 05-03: LINK-01, -02, -03; 05-04: LINK-04, -05, -06; 05-05: LINK-07, -08) and in REQUIREMENTS.md mapped to Phase 5. No orphaned requirement: REQUIREMENTS.md maps no other ID to Phase 5 (LINK-09 is Phase 7). REQUIREMENTS.md still shows all eight as `[ ]` / "Pending"; the orchestrator should tick them on phase completion.

### Anti-Patterns Found

None blocking. Debt-marker grep is clean. Observations, all Info:

| File | Pattern | Severity | Impact |
| ---- | ------- | -------- | ------ |
| `tests/dbus_v6_interface.rs` | Devices6 integration assertions cover only `cable_limit`, `blocked_by_security`, `host_to_host` by code; the other six codes are asserted in the CLI JSON goldens and in `datalink.rs` unit tests | Info | Devices6 uses the one generic producer, so the risk is low; a per-code Devices6 table test would make SC2 airtight |
| `src/output.rs` | Plug type, EPR capability and latency are not printed by the CLI (Devices6 only); the CLI shows the resulting decode-warning flags | Info | SC3 and LINK-04 do not name a surface; plan 05-04 scoped them to Devices6 |
| goldens `usb_cable_limit_gen1_cable`, `tb_dock_joined_port` | A cable can read `proven` and still be the `cable_limit`, or carry a warning flag, with the line in yellow | Info | By design (D-15, WR-05); listed under human verification for a wording decision |

### Human Verification Required

See the frontmatter `human_verification` list: a real TB/USB4 chain, XDomain and a locked security level, real e-marked cables (TBT3, Gen 1, zero VID, chip-maker VIDs, EPR), live system `usb.ids` and a user fingerprints file, and the wording of a proven cable with a warning flag.

### Gaps Summary

No gaps. All five ROADMAP success criteria are backed by code, passing tests and goldens, and the three guardrails hold (`tests/dbus_interface.rs` unedited, no existing `*.model.json` changed, no USB-IF data bundled). The phase is `human_needed` only because the TB/USB4 chain and e-marked cable behavior can be confirmed solely on hardware.

Pre-existing worktree dirt is not from this phase: `.planning/config.json` / `.planning/config.jsonc` show as modified. They are not part of the phase work and should not be committed with it.

---

_Verified: 2026-12-07_
_Verifier: Claude (gsd-verifier)_
