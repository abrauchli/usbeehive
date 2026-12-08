---
phase: 05-thunderbolt-link-data-link-verdict-and-cable-trust
plan: 03
subsystem: datalink
status: complete
tags: [thunderbolt, usb4, data-link, verdict, devices6, cli, goldens, capture]
requires: ["05-01", "05-02"]
provides:
  - "ThunderboltRouter.usb4_ports (Usb4Port { adapter, connector }) read from usb4_port<N>/connector"
  - "thunderbolt::tb_generation_ceiling_mbps (generation 4 only with a 40 Gb/s lane seen)"
  - "Topology::{router_for_typec, typec_port_for_router, tb_routers_in} in a 'Thunderbolt joins' block above the Phase 7 DRM block"
  - "datalink::assess_router (TB link, blocked_by_security, host_to_host); assess_port tries the router join first"
  - "pd::{tbt3_cable_speed_mbps, active_cable_two_lanes, TBT3_SVID}; TypeCCable.tbt3_mode_vdo (serde-skipped)"
  - "DeviceSummary.tb_route (serde-skipped); Devices6 topology.via = tb:<route>, link.authorized"
  - "CLI: 'Thunderbolt route' under a joined port; TB entries print their own Data link line only when no port shows it"
  - "--capture-sysfs keeps usb4_port<N> files and the connector link"
affects: [05-04, 05-05]
tech-stack:
  added: []
  patterns:
    - "Two independent joins for a router: host usb4_portN/connector gives the port, the depth-1 route byte N gives the router (Pitfall 4)"
    - "Join stored on the summary at build time (tb_route) so CLI and Devices6 read one derivation"
    - "Each data-link verdict renders once: under the port when joined, else on the tb: entry"
key-files:
  created:
    - tests/golden/tb_dock_joined_port.{tree.txt,list.txt,json,model.json}
    - tests/golden/tb3_cable_20g_link.{tree.txt,list.txt,json,model.json}
    - tests/golden/tb_unauthorized.{tree.txt,list.txt,json,model.json}
  modified:
    - src/thunderbolt.rs
    - src/sysfs/thunderbolt.rs
    - src/sysfs/typec.rs
    - src/sysfs/capture.rs
    - src/topology.rs
    - src/datalink.rs
    - src/pd.rs
    - src/typec.rs
    - src/cable.rs
    - src/summary/mod.rs
    - src/summary/typec.rs
    - src/summary/usb.rs
    - src/summary/thunderbolt.rs
    - src/output.rs
    - src/dbus/v6/topology.rs
    - src/dbus/v6/link.rs
    - examples/cable_info.rs
    - tests/fixture_builder.rs
    - tests/golden.rs
    - tests/dbus_v6_interface.rs
    - tests/golden/tb_chain_two_routers.{tree.txt,list.txt,json}
    - tests/golden/tb_dock_gen3_40g.{tree.txt,list.txt,list-raw.txt,json,json-raw.json}
    - tests/golden/tb_xdomain_peer.{tree.txt,list.txt,json}
decisions:
  - "An XDomain peer at depth 1 also joins its Type-C port (router_for_typec takes any non-host entry), so the port shows host_to_host"
  - "When a port is joined to a router, the USB device its partner enumerated as carries no data_link: the tb: entry does"
  - "A multi-hop end device meaningfully below the active rate is the floor (device_limit) even without a host figure"
  - "blocked_by_security applies at any depth; the unauthorized router is the one the user approves"
  - "Active Cable VDO2 lanes: two lanes count two; one lane counts one unless the link rate proves the second (05-02 inference kept)"
metrics:
  duration: "~11 min"
  completed: 2026-12-08
  tasks: 3
  files: 43
actuals:
  tokens: 24300
  tasks: 3
  commits: 3
plan_head_before: 9600fe9cfc3ed203370864ee7f8858b4a67f23f9
plan_head_after: 0d63d1157deef64abb0a475a23d73e746378374e
---

# Phase 5 Plan 03: Thunderbolt link join and TB data-link verdict Summary

Type-C ports now join their Thunderbolt router through the host router's `usb4_portN/connector` plus the depth-1 route byte, show "Thunderbolt route 0-1" and publish `topology.via`. The router's link feeds the 05-02 classifier: host and chain-end generation ceilings, and a cable ceiling that takes the larger of the e-marker and TBT3 cable-mode figures, so a TB3 cable at 20 Gb/s per lane is never blamed. Unauthorized routers give `blocked_by_security` and XDomain peers `host_to_host`.

## Tasks

| Task | Name | Commit | Key files |
|------|------|--------|-----------|
| 1 (tracer) | Type-C port -> usb4_port connector -> depth-1 router -> TB data link, CLI and Devices6 | 0c29d61 | src/{thunderbolt,topology,datalink,output}.rs, src/sysfs/thunderbolt.rs, src/summary/*, src/dbus/v6/topology.rs, tests/golden/tb_dock_joined_port.* |
| 2 | TBT3 cable-mode VDO and Active Cable VDO2 in the cable ceiling; capture keeps usb4_port joins | fbc228a | src/pd.rs, src/typec.rs, src/sysfs/{typec,capture}.rs, src/datalink.rs, tests/golden/tb3_cable_20g_link.* |
| 3 | blocked_by_security, host_to_host and link.authorized | 0d63d11 | src/datalink.rs, src/dbus/v6/link.rs, src/output.rs, tests/dbus_v6_interface.rs, tests/golden/tb_unauthorized.* |

Tracer feedback gate: the verify block is automated only and `human_verify_mode` is the default, so I re-ran all four verify commands after Task 1. They passed, and I went on to Tasks 2 and 3.

## What was built

- **Joins (D-07, D-08):** `Topology::router_for_typec` and `typec_port_for_router` sit in a "Thunderbolt joins" block above the untouched `// DRM joins` block. `connector` is read only through `reader::resolve_link` (T-05-10).
- **TB ceilings (D-09, D-10):**
  - active: per-lane rx speed times rx lanes.
  - host: from the host router's generation (1/2/3 give 10/20/40 Gbps; 4 gives 80 Gbps only when some router in the domain reports a 40 Gb/s lane, Pitfall 7).
  - device: from the deepest router below this one (`multi_hop`).
  - cable: max(e-marker figure, `tbt3_cable_speed_mbps`).
  - A live link floors the cable figure to the active rate.
- **Security (D-11):** `authorized == Some(false)` gives `blocked_by_security` (culprit host, no facts). An absent `authorized` never does. An XDomain peer gives `host_to_host` with the facts `active_mbps` and `lanes`.
- **Wire:** Devices6 `topology.via` on `typec:<port>` and `link.authorized` on `tb:` entries, each only when known. Devices5 is untouched: `tb_route` and `tbt3_mode_vdo` are `#[serde(skip)]`, no `*.model.json` golden changed since f19f754, and `tests/dbus_interface.rs` is unedited and green.
- **Coverage:** all nine data-link codes now appear across the goldens. `blocked_by_security` and `host_to_host` are the two this plan adds.

## Tests

- `cargo test`: 496 passed, 0 failed
- `cargo test --no-default-features`: 292 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 553 passed, 0 failed
- Also green:
  - `cargo fmt --all --check`
  - `cargo clippy --all-targets [--all-features] -- -D warnings`
  - both rustdoc lines with `-D warnings`
  - `cargo +1.85 build --locked --all-features`
  - `scripts/dbus-smoke.sh` ("dbus-smoke: OK")
  - `git diff --quiet f19f754 -- tests/dbus_interface.rs`
  - no modified `*.model.json` golden
- New tests:
  - unit tests: `generation_ceiling_never_guesses_generation_4`, `usb4_port_connector_names_the_typec_port`, `thunderbolt_router_joins_its_typec_port`, `cable_tbt3_mode_vdo_comes_from_the_plug_altmode`, `thunderbolt_usb4_port_connector_survives_a_capture`, `tbt3_cable_speed_reads_bits_18_16`, `active_cable_vdo2_lane_bit`
  - 8 datalink tests: TB fine, multi-hop, generation 4, joined port, TBT3 cable, VDO2 lanes, unauthorized, XDomain; plus one classifier table row
  - v6 topology `typec_port_joined_to_a_router_carries_via`
  - dbus_v6_interface `thunderbolt_security_and_host_to_host_verdicts` and `typec_port_joined_to_a_router_publishes_via`
  - 3 new golden scenarios

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Multi-hop end device below the link read as "Fine"**
- **Found during:** Task 1 (regenerating `tb_chain_two_routers`)
- **Issue:** The fixture keeps the generation 4 host from 05-01, so the host ceiling is unknown (Pitfall 7). The only cap was the 20 Gbps end device, with nothing "faster", so the outcome was Fine, and the prose said "at the full rate of the device" for a 40 Gbps link.
- **Fix:** In `classify` rule 7, on a multi-hop path, an end device meaningfully below the active rate counts as the floor (`device_limit`). There is a new table row for this. Multi-hop `device_limit` prose names "the device at the end of the chain". I renamed the gen-2 SSD in the fixture to "TB2 SSD".
- **Commit:** 0c29d61

**2. [Rule 1 - Bug] TB-joined port would publish its verdict twice on Devices6**
- **Found during:** Task 1
- **Issue:** Once `assess_port` tries the router first, the USB device on a TB-joined partner would carry the TB verdict too, next to the `tb:` entry.
- **Fix:** `from_usb_device_in` skips the data link when `router_for_typec(port)` resolves. This touches `src/summary/usb.rs`, which was not in the plan's file list.
- **Commit:** 0c29d61

**3. [Rule 2 - Missing] JSON shape for TB verdicts**
- **Issue:** The plan named only text-view rules, but the Task 3 acceptance counts `blocked_by_security` and `host_to_host` in the CLI JSON.
- **Fix:** A `tb:` entry carries `dataLink` under the same once-only rule as the text views. The host-to-host `dataLink` carries `lanes` (spec 7.2 fact). The joined port's `typec` object carries `thunderboltRoute`.
- **Commits:** 0c29d61, 0d63d11

**4. [Rule 3 - Blocking] New `TypeCCable` field broke struct literals**
- **Fix:** Added `tbt3_mode_vdo: None` to the 13 test literals in `src/cable.rs` and to `examples/cable_info.rs`. `TypeCCable` has no `#[non_exhaustive]`, so this is a public-API addition, the same as 05-02's `usb_capability`; it belongs in 05-05's CHANGELOG entry.
- **Commit:** fbc228a

### Notes

- `tb_dock_gen3_40g` (not named in the plan) gains one "Data link: 40 Gbps — at the full rate of the device" line per text view and a `dataLink` object. That is expected, since its dock is a depth-1 router.
- TDD tasks 2 and 3: I wrote the decoder and classifier tests in the same edit as the code. A separate RED commit was not kept; the 05-02 classifier already had the rule 1/2 paths.

## Inferred decisions

- `typec_port_for_router` resolves through the host's `usb4_port` even when no router exists at that route. It is a pure reverse lookup.
- `tb_unauthorized` and the Devices6 security fixture model an unapproved dock with no `rx_speed`, so the line reads "Data link: blocked".
- The `tb3_cable_20g_link` host is generation 3, so the host ceiling is known (40 Gbps).
- The CHANGELOG is left to plan 05-05, which owns the Phase 5 entry.

## Known Stubs

None.

## Pending human UAT

- Hardware (no TB/USB4 on the dev box): on a real USB4 host, `usb4_portN/connector` names the Type-C port (`portN`) and the depth-1 router's route low byte equals that adapter number. Then `usbeehive` shows "Thunderbolt route X-Y" under the right port and Devices6 `typec:portN` carries `topology.via`. These are assumptions A1/A2 and Pitfall 4, carried over from Phase 3's pending UAT 5.
- Hardware: real multi-hop route parsing (one byte per hop) on a daisy chain, and the device ceiling from the end router.
- Hardware: a TB3 cable whose plug publishes the 8087 alt mode `vdo`, where `TBT_CABLE_SPEED` 3 means 20 Gb/s per lane (ASSUMED mapping), and no `cable_limit` on a 2 x 20 Gb/s link.
- Hardware: a dock at the `user` security level before approval shows `blocked_by_security`, and Devices6 `link.authorized` is `false`, then `true` after approval.
- Hardware: `--capture-sysfs` on a TB machine replays the router-to-port join.

## Self-Check: PASSED

- Files: the 12 new golden files and all modified sources are present.
- Commits 0c29d61, fbc228a and 0d63d11 are ancestors of HEAD.
