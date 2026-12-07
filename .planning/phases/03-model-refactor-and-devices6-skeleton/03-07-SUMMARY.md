---
phase: 03-model-refactor-and-devices6-skeleton
plan: 07
subsystem: model
tags: [rust, bos, data-rate, hub, topology, verdict, fix-11]

requires:
  - phase: 03-05
    provides: "Topology::hub_chain and BuildContext read inside from_usb_device_in"
  - phase: 03-06
    provides: "Culprit, data_rate producer and data_rate_v6_detail"
provides:
  - "DataRateAssessment.culprit / limiting_hub_id / companion_missing (additive JSON)"
  - "pub fn bos::attribute(&mut DataRateAssessment, &UsbDevice, &Topology) and pub fn bos::hub_label"
  - "Topology::usb_devices() iterator"
  - "data_rate envelope: culprit from the assessment; facts limiting_hub_id (s) and companion_missing (b, only when true); hub and companion Devices6 detail"
  - "Properties usb_link_limited_by (label Limited by) and usb_link_companion_missing (warning flag), CLI and JSON only"
  - "Golden scenarios ss_degraded_behind_usb2_hub and dock_companion_only"
affects: [03-08, 03-09, 03-10]

actuals:
  tokens: 19800
  tasks: 3
  commits: 3
plan_head_before: 623a2fd1f1431438f5792679a400ba8fe1445223
plan_head_after: 47da105ccbe6bf5e1ab4b536d180775c9b284c0c

tech-stack:
  added: []
  patterns:
    - "Topology-free evaluate() plus a second attribute() pass from the _in constructor when the context has a topology"
    - "Firmware joins (port/peer) only set or clear a fact flag; culprits come from the kernel parent chain and descriptors"

key-files:
  created:
    - tests/golden/ss_degraded_behind_usb2_hub.{tree.txt,list.txt,json,model.json}
    - tests/golden/dock_companion_only.{tree.txt,list.txt,json,model.json}
  modified:
    - src/bos.rs
    - src/verdict.rs
    - src/summary/usb.rs
    - src/topology.rs
    - src/output.rs
    - src/sysfs/manager.rs
    - src/dbus/emit.rs
    - tests/golden.rs
    - tests/golden/usb_behind_hub.{json,model.json,list.txt}

key-decisions:
  - "03-07: attribution runs only for BelowCapability/Degraded, negotiated <= 480 Mbps and BOS capability >= 5000 Mbps; the hub chain is walked root side first, hubs above 480 Mbps or of unknown speed (0) are skipped, the first hub at 1..=480 Mbps decides (inferred, reversible)"
  - "03-07: SuperSpeed evidence = hub BOS max_capable_mbps >= 5000 or version major >= 3; twin present = another hub on a different bus with the same non-zero Container ID, or the hub's upstream peer state configured/suspended (inferred, reversible)"
  - "03-07: Devices5 detail changes only for Degraded (hub and companion cases); BelowCapability keeps its remedy-free text and expresses the hub only via culprit/limiting_hub_id and the Limited by property (inferred, per research)"
  - "03-07: Devices6 detail for culprit hub names the hub id and says it carries at most 480 Mbps (true for any USB 2.0 hub, including a 12 Mbps one); the companion case wins over the hub case (inferred wording)"
  - "03-07: companion flag label reads 'the hub above' instead of the plan's 'this hub', because it renders on the downstream device, not the hub (deviation, wording)"

requirements-completed: [FIX-11, MODEL-01]

coverage:
  - id: D1
    description: "SuperSpeed device at 480 Mbps behind a USB 2.0 hub gets culprit hub and limiting_hub_id usb:<hub>; Degraded text names the hub with no port-or-cable advice"
    requirement: FIX-11
    verification:
      - kind: unit
        ref: "bos::tests::attribute_names_the_usb2_hub_above, attribute_names_the_usb2_hub_nearest_the_root, attribute_skips_fast_hubs_and_ignores_orphans, degraded_hub_detail_names_the_hub_without_a_remedy; verdict::tests::data_rate_hub_culprit_and_limiting_hub_fact"
        status: pass
      - kind: golden
        ref: "usb_behind_hub (json, model, list) and ss_degraded_behind_usb2_hub"
        status: pass
    human_judgment: false
  - id: D2
    description: "Companion-only dock: culprit unknown, companion_missing true, text points at the missing SuperSpeed link, never the hub"
    requirement: FIX-11
    verification:
      - kind: unit
        ref: "bos::tests::missing_superspeed_twin_sets_companion_missing_not_hub, container_id_twin_clears_companion_missing, all_zero_container_id_is_never_a_twin, degraded_companion_detail_points_at_the_superspeed_link; verdict::tests::data_rate_companion_missing_fact_only_when_true"
        status: pass
      - kind: golden
        ref: "dock_companion_only (4 views)"
        status: pass
    human_judgment: false
  - id: D3
    description: "A firmware peer link alone never names a culprit; evaluate() stays topology-free"
    requirement: MODEL-01
    verification:
      - kind: unit
        ref: "bos::tests::firmware_peer_link_alone_never_names_a_culprit, evaluate_sets_culprit_none_only_at_capability"
        status: pass
    human_judgment: false
  - id: D4
    description: "Real dock: once with a USB 2.0 hub in the path, once with only the USB 2 half enumerated"
    requirement: FIX-11
    verification:
      - kind: manual
        ref: "pending human UAT (no dock on the dev box)"
        status: pending
    human_judgment: true

duration: 6min
completed: 2026-12-07
status: complete
---

# Phase 3 Plan 07: Hub-aware data-rate attribution Summary

**A SuperSpeed device stuck at 480 Mbps behind a USB 2.0 hub now gets culprit `hub` with `limiting_hub_id`, a Degraded text naming the hub and a `Limited by` list line; a dock whose SuperSpeed half never enumerated gets culprit `unknown` with `companion_missing` and text pointing at the missing SuperSpeed link, never at the hub.**

## Performance

- **Duration:** about 6 min of execution (22:55 to 23:01 UTC), after context reading
- **Completed:** 2026-12-07
- **Tasks:** 3
- **Files modified:** 19 (8 source/test, 11 golden)

## Attribution rule as implemented (`bos::attribute`)

1. Runs only when the verdict is `BelowCapability` or `Degraded`, the device negotiated <= 480 Mbps and its BOS capability is >= 5000 Mbps. Called from `from_usb_device_in` only when `ctx.topology` is `Some`; `evaluate()` stays topology-free and sets `culprit` `None` (AtCapability) or `Unknown`.
2. Walks `Topology::hub_chain(dev.bus_port)` root side first. `None` (orphan) means no attribution. Hubs whose speed is not in 1..=480 are skipped.
3. The first hub at 1..=480 Mbps decides:
   - **No SuperSpeed evidence** (hub BOS `max_capable_mbps() < 5000` and `version` major < 3): `culprit = Hub`, `limiting_hub_id = "usb:<bus_port>"`, stop.
   - **SuperSpeed evidence**, twin missing: `culprit = Unknown`, `companion_missing = true`, `limiting_hub_id = None`, stop.
   - **SuperSpeed evidence**, twin present: continue down the chain.
4. Twin present = another enumerated hub on a different bus with the same non-zero BOS Container ID, or the hub's own upstream port peer state is `configured` or `suspended`. The peer state only sets or clears `companion_missing`; it never produces `Hub`.

## Exact detail sentences

| Case | Devices5 `detail` (typed `DataRateAssessment.detail`, Degraded only) | Devices6 `detail` (`data_rate_v6_detail`, Below and Degraded) |
|---|---|---|
| hub | `Limited by the USB 2.0 hub it is connected through, 4-Port USB 2.0 Hub (2-1), which runs at 480 Mbps` (template: `…, {hub_label}, which runs at {rate_str(hub.speed)}`) | `The device advertises up to 5 Gbps but sits behind the USB 2.0 hub usb:2-1, which carries at most 480 Mbps` |
| companion | `Only the USB 2 half of USB3.0 Hub (2-1) enumerated; its SuperSpeed link (cable or host port) did not come up` | `Only the USB 2 half of the hub above enumerated; its SuperSpeed link (cable or host port) did not come up` |

`hub_label` = iProduct (fallback `USB hub`) plus ` (<bus_port>)`. BelowCapability keeps its existing Devices5 detail; without attribution the Degraded detail is unchanged byte for byte. List view: `Limited by: 4-Port USB 2.0 Hub (2-1)`; companion flag (yellow) `Only the USB 2 half of the hub above came up; its SuperSpeed link (cable or host port) did not`. Neither key is on the Devices5 allowlist (the `dbus::v5` test already lists `usb_link_limited_by` as unlisted).

## Golden diff

- `usb_behind_hub.json` / `.model.json`: `dataRate` of `2-1.1` gains `culprit: hub`, `limiting_hub_id: usb:2-1` (Task 1); json, model and list gain `usb_link_limited_by` / `Limited by` (Task 2).
- New: `ss_degraded_behind_usb2_hub.*` (Degraded, culprit hub, hub-naming detail, `Limited by`), `dock_companion_only.*` (Degraded, culprit unknown, `companion_missing: true`, companion detail and flag; the hub `2-1` itself carries a BelowCapability `dataRate` from its own BOS, culprit unknown).
- No existing tree view changed; the tree view does not render data-rate lines, so the new scenarios' trees show only the topology. Every other scenario unchanged.

## Task Commits

1. **Task 1 (tracer): hub culprit from Topology through DataRateAssessment and the envelope** - `9691ef0` (fix)
2. **Task 2: remedy-free Degraded text naming the hub, list properties, ss_degraded_behind_usb2_hub** - `e113189` (fix)
3. **Task 3: missing SuperSpeed companion attribution, dock_companion_only, full suites** - `47da105` (fix)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Test struct literals of `DataRateAssessment` no longer compiled**
- **Found during:** Task 1
- **Issue:** `src/sysfs/manager.rs` and `src/dbus/emit.rs` tests build `DataRateAssessment` with every field.
- **Fix:** Added the three fields (culprit `None`/`Unknown` matching `evaluate`).
- **Files modified:** src/sysfs/manager.rs, src/dbus/emit.rs
- **Commit:** 9691ef0

**2. [Rule 3 - Blocking] Container-ID twin search needs all USB devices**
- **Found during:** Task 3
- **Fix:** `Topology::usb_devices()` iterator.
- **Files modified:** src/topology.rs
- **Commit:** 47da105

**3. [Rule 1 - Wording] Companion flag label**
- **Found during:** Task 3 golden review
- **Issue:** The plan's label "Only the USB 2 half of this hub came up; …" renders on the downstream device (the adapter), so "this hub" pointed at the wrong row.
- **Fix:** "Only the USB 2 half of the hub above came up; its SuperSpeed link (cable or host port) did not".
- **Files modified:** src/output.rs
- **Commit:** 47da105

**4. [Additive] `bos::hub_label` is public; companion-flag summary test lives in `summary/usb.rs`**
- Shared between the Degraded detail and `usb_link_limited_by`; the summary test covers the Task 2 "flag only when true" behavior once Task 3 can produce it.

**5. [Additive] Hubs of unknown speed (0) are skipped**
- The plan said "skip hubs above 480 Mbps"; a hub with no `speed` would otherwise count as a USB 2.0 hub and be blamed without evidence.

**Total deviations:** 5 (2 blocking, 1 wording, 2 additive). **Impact:** golden diff exactly the expected list.

## Issues Encountered

None.

## TDD Gate Compliance

- All three tasks are `tdd="true"` inside a `type: execute` plan prescribing one commit per task; tests landed with the implementation in that commit (same as 03-05/03-06).
- Tracer gate (Task 1, automated-only verify, `end-of-phase`): re-ran `bos::` (42 passed), `verdict::` (19 passed) and golden (19 passed) after commit `9691ef0` before Task 2.

## Verification

- Task 1: `bos::` 42, `verdict::` 19, golden 19 passed.
- Task 2: `bos::` 44, `summary::` 70, golden 20 passed.
- Task 3 full suites: `cargo test` 432 passed, `cargo test --no-default-features` 256 passed, `cargo test --no-default-features --features dbus` 412 passed, 0 failed (+18 / +16 / +16 over 03-06). Golden 21 passed.
- `cargo fmt --all --check`, `cargo clippy --all-targets [--all-features] -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]` clean.
- Acceptance greps hold: `pub fn attribute` 1, `limiting_hub_id` in bos.rs >= 2, `bos::attribute` in summary/usb.rs 1, `"culprit": "hub"` and `"limiting_hub_id": "usb:2-1"` in usb_behind_hub.json, `companion_missing` in bos.rs 15, `dock_companion_only` in golden.rs 4, `"companion_missing": true` 1 and `"culprit": "unknown"` 2 in dock_companion_only.json, no `"culprit": "hub"` and no `faster port` there or in ss_degraded_behind_usb2_hub.json. Since 4b4c409 the only tree.txt change is the added `ss_degraded_behind_usb2_hub.tree.txt` (plus the untracked-then-committed `dock_companion_only.tree.txt`); `tests/dbus_interface.rs` unchanged.

## Pending Human UAT

- Real dock, once with a USB 2.0 hub in the path and once with only the USB 2 half enumerated (e.g. a USB 2.0-only cable to a USB 3 dock): the first shows `Limited by` and culprit hub, the second the companion flag and culprit unknown. No dock on the dev box; fixtures are the automated evidence.

## Threat Surface

T-03-12 mitigated: `Hub` comes only from the parent chain and the hub's own speed, BOS and version; `firmware_peer_link_alone_never_names_a_culprit` proves a configured or suspended peer never yields `Hub`. T-03-13 mitigated: the hub product string reaches the terminal through `output.rs`'s escaper like every property and detail. T-03-SC: no dependency added. No new surface.

## Next Phase Readiness

Ready for 03-08: the `data_rate` verdict carries `culprit` hub and facts `limiting_hub_id` / `companion_missing` for Devices6 `VerdictChanged`.

## Self-Check: PASSED

- FOUND: tests/golden/ss_degraded_behind_usb2_hub.json, tests/golden/dock_companion_only.json
- FOUND: 9691ef0, e113189, 47da105 (ancestors of HEAD)
