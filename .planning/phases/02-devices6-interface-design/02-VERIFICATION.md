---
phase: 02-devices6-interface-design
verified: 2026-12-07T00:00:00Z
status: passed
score: 5/5 must-haves verified
covered_files:
  - .planning/phases/02-devices6-interface-design/02-01-PLAN.md
  - .planning/phases/02-devices6-interface-design/02-01-SUMMARY.md
  - .planning/phases/02-devices6-interface-design/02-02-PLAN.md
  - .planning/phases/02-devices6-interface-design/02-02-SUMMARY.md
  - .planning/phases/02-devices6-interface-design/02-03-PLAN.md
  - .planning/phases/02-devices6-interface-design/02-03-SUMMARY.md
  - .planning/phases/02-devices6-interface-design/02-04-PLAN.md
  - .planning/phases/02-devices6-interface-design/02-04-SUMMARY.md
  - .planning/specs/DBUS-V6-CONSUMER-SPEC.md
  - .planning/specs/DBUS-V6-DESIGN-SPEC.md
covered_digest: "v4:sha256:fd0de958625d4a7f7962dd99044a29322c2dd81e37af2245fa06a318d242bc92"
behavior_unverified: 0
overrides_applied: 0
re_verification: false
decision_coverage:
  honored: 15
  total: 15
  not_honored: []
advisory:
  - finding: "Two-battery systems (ROADMAP Phase 4 SC2 names a two-battery ThinkPad) have no stated wire representation: the `battery` section carries a single `battery.name`, and the spec does not say which supply it reports or whether it aggregates."
    category: other
    reason: "Phase 4 can settle it additively (pick one, or add a count key); it does not force a Devices7. Worth one line in the Phase 4 plan."
    evidence_status: "none provided"
---

# Phase 2: Devices6 interface design Verification Report

**Phase Goal:** The Devices6 wire contract, the semantic-change ledger and the usbee consumer spec are decided on paper. Each later phase then puts its data on the wire in a shape chosen once, instead of reshaping the wire per feature.
**Verified:** 2026-12-07
**Status:** passed
**Re-verification:** No, initial verification

This is a paper-only phase. The deliverables are two Markdown specs, so verification means reading them against the roadmap contract, the locked decisions (D-01..D-15), the current Devices5 source at `2e0eb1d`, and the usbee source at `63a2b20`. SUMMARY claims were not taken as evidence; every check below was rerun against the files.

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| SC1 | Design spec defines a small typed core plus extensible `a{sv}` sections. The key/type/since table has an entry for every field the milestone adds (battery and charging, data link, Thunderbolt link, network, cable trust, e-marker silicon, vendor source, XID, hub depth, DP lanes, display, fault hints, source labels). A published key never changes type; a missing key means unknown. | VERIFIED | `DBUS-V6-DESIGN-SPEC.md` 2.1: core `(ssssssa{sv})`, "The core never gains a field". 2.2: 13 sections. Section 3 opens with the two sentences "A published key never changes type." and "A missing key means unknown.", plus rules 4-8 (absence is unknown, known false is published, no key changes meaning, unknown keys ignored, enums additive). Section 5 holds 148 rows, no duplicate keys, every `Since` is 1, and the Type column uses only `s b u d as a{sv} aa{sv}` (rule 1 respected). Milestone field coverage checked row by row: `battery.*` (7 keys), `verdicts.charging` with the CHG-02/05 codes, `link.host_max_mbps`/`cable_max_mbps`/`authorized` plus `verdicts.data_link` (data link), `link.rx_lanes`..`tb_class`/`xdomain` and `topology.tb_route`/`tb_depth` (Thunderbolt link), `network.*` (8 keys), `trust.*` and `verdicts.cable_trust` plus `cable.epr_capable`/`plug_type`/`latency_max_ns` (cable trust), `cable.emarker_chip_vendor` (silicon), `identity.vendor_source`/`cable.vendor_source`/`cable.fingerprint_name` (vendor source), `identity.xid` (XID), `topology.hub_depth_raw`/`hub_depth_external`/`parent_id`/`via` (hub depth), `typec.dp_lanes`/`dp_pin_assignment` (DP lanes), `display.*` (12 keys), `kernel.over_current_count`/`reenumeration_count` plus `verdicts.fault` (fault hints), `sources.*` (source labels). Every B1-B14 wire item in `WHATCABLE-SYNC.md` maps to at least one row. |
| SC2 | One generic verdict shape (family, code, severity, culprit, facts), one `VerdictChanged`-style signal for all families, and a grouped change event with a "reconnected" kind; these replace the per-family signal pairs. | VERIFIED | Section 7.1 defines the envelope (`family code severity culprit summary detail facts since_generation`) with a typed facts-key table; 7.2 gives one code table per family (8 families, tables 4.7/4.8/4.47 agree with 7.2). Section 8.1 `VerdictChanged(sssa{sv})` keyed on the string `id` for every family. Section 8.2 `DevicesChanged(ussa(ss)a{sv})`, `kind` in `added|removed|changed|reconnected` (table 4.45), `previous_ids` for `reconnected`, no-replay rule and emission order. Section 8.3 maps all seven Devices5 signals plus `ListPorts` and `Diagnose` to their replacement. Worked example 12(c) shows both signals. |
| SC3 | A semantic-change ledger lists every key whose meaning or value domain changes (PID instead of bcdDevice, the 240 W cap, DFP Host, active-only transport flags, reserved values, hub-limited advice), each with old meaning, new meaning, and how Devices6 and the CHANGELOG carry it. | VERIFIED | Section 9 table: columns Change, Requirement, Old meaning, New meaning, Devices5 carries it, Devices6 carries it, CHANGELOG entry. All six named changes are present: FIX-06 (PID), FIX-02 (240 W/EPR), FIX-05 (DFP Host, USB4 labels), FIX-08 (active-only transport, advertised under `typec.dp_advertised`/`tb_advertised`), FIX-04 (reserved speed/current), FIX-11 (hub-limited advice), plus FIX-01, 03, 07, 09, 10 and 31 Devices6-only rows (sentinels, tokens, renames, units). Cross-check: the 44-line ledger table and the 44-line consumer section 4 table line up row for row. The Devices5 carriers were checked against `src/summary.rs` at `2e0eb1d`: `from_typec_port` really leaves `vendor_id`/`product_id` at 0 (so the FIX-06 row correctly says the PID reaches Devices5 only through `SnapshotJson`). |
| SC4 | The serving decision is recorded: Devices5 and Devices6 share one object path for at least one release, both fed corrected values; Devices5 signatures stay byte-identical and its tests stay frozen. | VERIFIED | Section 10 states side-by-side serving on `/org/usbeehive/Devices` under the unchanged bus name for 0.13.0, one `DeviceManager` snapshot feeding both, corrected values on both, a byte-identical signature table (compared against the `src/dbus.rs` module docs at `2e0eb1d`: the 21-field entry signature `ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i`, `ListPorts ai`, `Diagnose (i)->(bsssb)`, and the seven signals all match), a Devices5 property allowlist, the test freeze point (`tests/dbus_interface.rs` and the `src/dbus.rs` unit tests), the `Deprecated` annotation (section 11 XML), and removal not before 0.14.0 and only after usbee ships Devices6 (the user decides). |
| SC5 | `DBUS-V6-CONSUMER-SPEC.md` cites the usbee source (`notifier.js`, the D-Bus proxy, verdict rendering), lists what usbee can delete and usbee's uses of every ledger key, and covers `recursiveUnpack()`, hub depth, and Thunderbolt docks with their own xHCI. | VERIFIED | Section 1 cites usbee commit `63a2b20` and 16 source files with their functions. Section 3 lists 12 deletions (debounce, `kindOf()`/hardwired gate, pre-removal headline lookup, suppression window, `deriveConnectorHint`/`PEER_STATES_KNOWN`/speed constants, `usb_link_degraded` check, hub over-budget derivation, `intProp`, tuple-index unpacking, `active_pdo_index` fallback, comma splitting, dual notification paths and mute lists). Section 4 has one row per ledger row naming usbee's reader. Section 5 `recursiveUnpack()`, section 6 hub depth, section 7 Thunderbolt docks with their own xHCI grouped by `topology.via`. Sections 8-10 add the key map (50 keys), transition, mute-list migration and an 11-step change list. |

**Score:** 5/5 truths verified (0 present but behavior-unverified; not applicable to a paper phase)

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| WIRE-01 | 02-01, 02-02 | Devices6 wire design on paper: sections, key/type/since table, generic verdict shape, one verdict signal, grouped/"reconnected" events, semantic-change ledger | SATISFIED | SC1, SC2, SC3 above |
| WIRE-02 | 02-02 | Decide how Devices5 and Devices6 are served (default side by side, Devices5 tests frozen) | SATISFIED | SC4 above; design section 10 |
| WIRE-03 | 02-03, 02-04 | Consumer spec written after reading usbee source; deletions; hub-depth and Thunderbolt-dock notes | SATISFIED | SC5 above; every cited usbee symbol exists (see spot-checks) |

No orphaned requirements: REQUIREMENTS.md maps only WIRE-01..03 to Phase 2, and all three appear in plan frontmatter. WIRE-04 and WIRE-05 are Phases 3 and 9.

### Locked-decision coverage

The decision-coverage gate (`check.decision-coverage-verify`) reports 15/15 of the CONTEXT.md decisions honored. A manual read confirms the load-bearing ones: D-01 (bus name and path unchanged), D-02 (core is exactly `(ssssssa{sv})`), D-04 (allowed types only, units in suffixes, absence is unknown), D-05 (47 explicit enum token tables), D-06 (`SchemaVersion`, `Generation`, `Features`; `ListPorts` and `Diagnose` dropped), D-08/D-09 (envelope, codes in lower_snake_case), D-10/D-11 (two signals, no replay), D-12 (serving), D-13 (ledger), D-14 (`topology.parent_id`/`via`/hub depth), D-15 (consumer spec content).

### Spot-checks

| Check | Method | Result |
|-------|--------|--------|
| No Phase 2 commit touches anything outside `.planning/` | Listed the files of every `docs(02...)` commit (`git show --name-only`): only `.planning/phases/02-devices6-interface-design/*` and `.planning/specs/DBUS-V6-*-SPEC.md` and `.planning/ROADMAP.md` (the plan-creation commit `d936014`). The 78 files outside `.planning/` in the range `2e0eb1d^..HEAD` (`tests/golden/*`, `tests/golden.rs`, `Cargo.*`, `ci.yml`) all belong to the interleaved Phase 1 commits (`c122803`, `cf3783e`, `bfae667`, `543a770`, `cffe747`...). The uncommitted `src/sysfs/*` changes are Phase 1's work in progress, not Phase 2's. | PASS |
| Key table covers every Devices5 property key | Extracted all 54 key cells of design 6.2 and compared them with the quoted property-key strings in `src/summary.rs` and `src/sysfs/manager.rs` at `2e0eb1d`. Keys in the spec but not in the 2e0eb1d code: exactly the four Phase 1 additions (`transport.dp_advertised`, `transport.tb_advertised`, `cable.decode_warning`, `cable.vpd`). Keys in code but not in the spec: none (the only leftovers were values such as `fixed`, `true`). | PASS |
| Enum tables match the Rust enums | `DeviceClass` has 19 variants, table 4.3 lists 19. `Category` (3), `Status` (4), `PowerRole` (4), `Bottleneck` (7) match tables 4.1, 4.2, 4.5, 4.8. Tokens used in the worked examples (`usb2_0`, `three_amp`, `usb_power_delivery`, `dual_role`, `builtin_table`, `power_brick`, `no_lpm`, `network_wired`, `emarker_claim`, ...) all exist in section 4. | PASS |
| Consumer spec section 8 and ledger counts | 50 key rows in consumer section 8; 44-line ledger table equals 44-line consumer section 4 table; every `section.key` named in the consumer spec exists in design section 5 (the four hits were Devices5 positional names and one regex miss on `usb4`). | PASS |
| usbee dbus-iface.xml subset | The consumer 9.4 XML is a strict line-subset of design section 11's XML (no extra lines, only `SnapshotJson`, `DeviceCount`, `SchemaVersion`, `Generation`, `Features` omitted, as stated). | PASS |
| Cited usbee sources and functions exist (`/home/blk/projects/oss/usbee`, read only) | HEAD is `63a2b20 chore: release v2.11.0`, as the spec says. Every file of consumer section 1 exists. Every function and constant named (checked ~90 identifiers by grep across `notifier.js`, `dbus-client.js`, `device-store.js`, `link-verdict.js`, `property-policy.js`, `label-table.js`, `notify-policy.js`, `popover.js`, `daemon-status.js`, `device-icon.js`, `tile.js`, `prefs.js`, the gschema) appears at least once. Spot-checked values: `MIN_USBEEHIVE_VERSION = '0.10.0'`, `IFACE_GENERATION = 5`, `INTERFACE_NAME = 'org.usbeehive.Devices5'`, 150 ms debounce, seven `connectSignal` calls, `unpackDeviceEntry` reads `tuple[0]`..`tuple[20]`, `DEVICE_CLASS_ICON` "covers all 19" variants, `port-mutes` is `as` and `data-rate-mutes` is `a(ss)`, `onDataRateDegraded(id, summary, _detail, headline)` drops `_detail`, cited comment lines `daemon-status.js:161` and `link-verdict.js:488` hold the stated `split` calls. Test names cited (`MIN_USBEEHIVE_VERSION is '0.10.0'`, `IFACE_GENERATION is 5`, the `connectSignal('DeviceChanged'`/`DataRateDegraded`/`DataRateRestored` source checks) exist. The claim "usbee has no `recursiveUnpack` hits" holds (the only `deepUnpack` is in `service-probe.js`, unrelated). | PASS |
| `recursiveUnpack()` behavior claim | Ran gjs here: `deepUnpack()` of `(sa{sv})` leaves the `power` section as a boxed `GLib.Variant` of type `a{sv}`; `recursiveUnpack()` returns `["x",{"power":{"requested_mw":5}}]`. Matches consumer section 5. | PASS |
| Placeholders and debt markers | `grep -E "TBD\|FIXME\|XXX\|TODO\|HACK\|PLACEHOLDER"` over both specs: no hits. | PASS |
| Spec-only discipline | `git status` shows no `.planning/` changes from Phase 2 outstanding; usbee has only an untracked `.planning/quick-batches/260915-une/icons/` that predates Phase 2. | PASS |

### Anti-Patterns Found

None. Both specs are complete (13 and 11 numbered sections, no stub sections), and every `(inferred)` choice is marked as such.

### Human Verification Required

None. This is a documentation/design phase; there is no user-facing runtime behavior to exercise and no behavior-dependent truth.

### Advisory (not blocking)

1. **Two-battery representation unspecified.** ROADMAP Phase 4 SC2 expects a two-battery ThinkPad to be handled, but design 2.1 places a single `battery` section on each `typec_port` entry with one `battery.name`. The spec does not say which battery wins or whether the section aggregates. A count key or a primary-battery rule can be added in Phase 4 without a Devices7, so it is not a gap in this phase.
2. **Decisions the summaries leave for the user** (all marked `(inferred)` in the specs, none blocks Phase 3): the `hub_power` family and `over_budget` as a `notice`; trust findings never reaching `warning`; the severity assigned to each code; the Devices5 removal go-ahead after 0.14.0; migrated port mutes labeled "USB-C Port N" in the locale at migration time; the usbee release gating on usbeehive 0.13.0 being published.
3. `ROADMAP.md` still shows Phase 2 as "0/4 Planned" with unchecked plan boxes. That bookkeeping belongs to the orchestrator and was not touched here.

### Gaps Summary

No gaps. All five roadmap success criteria hold in the written specs, WIRE-01..03 are satisfied, the cited usbee and usbeehive sources exist and say what the specs claim, and no Phase 2 commit touched anything outside `.planning/`.

---

_Verified: 2026-12-07_
_Verifier: Claude (gsd-verifier)_
