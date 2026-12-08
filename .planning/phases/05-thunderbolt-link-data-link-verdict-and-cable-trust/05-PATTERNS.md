# Phase 5: Thunderbolt link, data-link verdict and cable trust - Pattern Map

**Mapped:** 2026-12-07
**Files analyzed:** 27 (6 new modules, ~19 modified, goldens/fixtures)
**Analogs found:** 25 / 27

All paths are relative to the worktree root and git-tracked.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|---|---|---|---|---|
| `src/datalink.rs` (new) | pure model + classifier | transform | `src/bos.rs` (`DataRateAssessment`, `attribute`) + `src/diagnostic.rs` | role-match |
| `src/trust.rs` (new) | pure grader | transform | `src/dbus/v6/trust.rs` (flag grading) + `src/diagnostic.rs` | role-match |
| `src/emarker_silicon.rs` (new) | static lookup table | transform | `src/vendor.rs` `lookup` | exact |
| `src/usbids.rs` (new) | parser + loader | file-I/O | `src/vendor.rs` (fallback) + `src/bos.rs` (pure parse, never panic) | partial |
| `src/fingerprints.rs` (new) | optional file reader | file-I/O | none (serde_json in `tests/golden.rs`/`output.rs`) | none |
| `src/dbus/v6/thunderbolt.rs` (new, only if needed) | Devices6 section builder | request-response | `src/dbus/v6/link.rs` | exact |
| `src/thunderbolt.rs` | model | transform | itself (`ThunderboltRouter`, lines 23-47) | exact |
| `src/sysfs/thunderbolt.rs` | sysfs reader | file-I/O | itself (`from_sysfs`, `enumerate_in`, tests) | exact |
| `src/sysfs/typec.rs` | sysfs reader (`usb_capability`, plug altmode `vdo`) | file-I/O | `src/sysfs/thunderbolt.rs` `from_sysfs` reader calls | role-match |
| `src/sysfs/capture.rs` | capture walker | file-I/O | its `TB_STRIP` const (line 79) | exact |
| `src/topology.rs` | index / joins | transform | `tb_parent_route`/`tb_depth` (lines ~255-277), `usb_for_typec` (224-242) | exact |
| `src/pd.rs` | decoder | transform | `CableDecodeWarning` (162-178), `CableVdo::warnings` (238-245) | exact |
| `src/cable.rs` | model | transform | `CableInfo` trust fields | exact |
| `src/verdict.rs` | verdict producers | transform | `data_rate`/`hub_power` producers (420-533), `impl Verdict for DataRateAssessment` (270-) | exact |
| `src/summary/mod.rs` | model | CRUD | `DeviceSummary::id()` (245-253), `Category` | exact |
| `src/summary/typec.rs` | builder | transform | `charging_diag` evaluate call (454-459) | exact |
| `src/summary/usb.rs` | builder | transform | `data_rate` + `bos::attribute` (435-438) | exact |
| `src/summary/context.rs` | context | config | `BuildContext { topology }` (23-36) | exact |
| `src/sysfs/manager.rs` | snapshot/build | batch | `build_summaries` | exact |
| `src/dbus/v6.rs` | registry | config | `SECTION_BUILDERS` (114), `FEATURES` (130), `category_token` (149) | exact |
| `src/dbus/v6/{link,cable,trust,topology,identity}.rs` | section builders | request-response | `src/dbus/v6/link.rs`, `src/dbus/v6/trust.rs` | exact |
| `src/dbus/v5.rs`, `src/dbus/emit.rs` | frozen-interface filter | request-response | `emit::plan_v5` (~279) | role-match |
| `src/bin/usbeehived.rs` | config | event-driven | `DAEMON_SUBSYSTEMS` (line 49) | exact |
| `src/output.rs` | renderer | transform | Category color (222-225), `device_json` category (516-519) | exact |
| `src/lib.rs`, `CHANGELOG.md`, `README.md` | config/docs | - | existing module roots / Unreleased | exact |
| `tests/golden.rs` + `tests/golden/*` | test (golden) | batch | `SCENARIOS` (85-106), `cable_port`/`cable` helpers (371-400) | exact |
| `tests/fixture_builder.rs` | test helper | file-I/O | `write_thunderbolt_router` (278-291), `link_port_peer` (205) | exact |

## Pattern Assignments

### `src/thunderbolt.rs` + `src/sysfs/thunderbolt.rs` (LINK-01)

**Analog:** `src/sysfs/thunderbolt.rs` lines 18-51. All reads via `reader::*`, absent -> default/None:
```rust
let generation = reader::read_int(path.join("generation")).map(|v| v.clamp(0, 255) as u8)?;
if generation == 0 { return None; }
let is_host = name.rsplit('-').next() == Some("0");
let vendor_id = reader::read_hex(path.join("vendor")).map(|v| (v & 0xFFFF) as u16).unwrap_or(0);
...
vendor_name: reader::read_attr(path.join("vendor_name")).unwrap_or_default(),
raw_attributes: reader::read_all_attrs(path),
```
- The `?` on `generation` is where XDomain peers get dropped. Branch instead: no `generation` + name grammar `<u32>-<hex>` without `.`/`:` + `maxhopid` present -> `xdomain = true`, `generation = 0`.
- New fields are `Option<u32>`/`Option<u8>`/`Option<bool>` (`authorized: Option<bool>`, Pitfall 3); `key_present` via `reader::path_exists(path.join("key"))`, never read the content.
- `raw_attributes`: strip `key`, `unique_id`, `boot_acl` the same way `src/sysfs/capture.rs:79` does (`const TB_STRIP: &[&str] = &["unique_id", "key", "boot_acl"];`).
- `usb4_portN/connector`: `reader::subdirs(path)` + `reader::resolve_link`.
- Put `parse_tb_lane_speed_mbps` (RESEARCH Pattern 1) and `tb_class` in pure `src/thunderbolt.rs` next to `supports_usb4` (line 53).

**Test pattern** (`src/sysfs/thunderbolt.rs` 77-146): `write_router(base, route, generation, extras)` + `reader::tempdir_lite::TmpDir::new("tb-...")`. Keep `routers_without_generation_are_skipped`; add `xdomain_peers_are_kept`, `services_and_retimers_are_skipped`. The XDomain case needs a writer without `generation` (add a `write_xdomain` sibling helper).

### `src/topology.rs` (D-07, D-08)

**Analog:** the same file, `tb_parent_route`/`tb_depth` (~255-277), followed by the `// DRM joins` comment block that Phase 7 owns. Add a separate `// Thunderbolt joins` section **before** the DRM comment, with its own accessors (`router_for_typec`, `depth1_router`, `companion_root_hub`) and its own `#[cfg(test)]` fns. Reuse `parse_tb_route`/`route_depth`. Do not add a new route parser.

### `src/datalink.rs` (new, D-09..D-12)

**Analogs:** `src/bos.rs` (module doc style: "Everything here is pure ... never panics", lines 1-25) and `DataRateAssessment` (the typed value the producer reads).
- Module header: MIT attribution line like `src/cable.rs:48` ("The rules port upstream WhatCable `USB/DataLinkDiagnostic.swift`").
- Types: `Ceilings`, `DataLinkCode` enum, `DataLinkOutcome { code (incl. Fine), culprit, facts }`, `#[derive(Debug, Clone, Serialize, PartialEq)]`.
- Constants + helpers: RESEARCH "Classifier skeleton" (`SAME_TIER_LOW`/`HIGH`, `same_tier`, `meaningfully_slower`).
- `gather(port, topo) -> Option<Ceilings>` reads raw model data through `Topology` only (Pitfall 11).
- Hub: reuse `crate::bos::attribute` output (`limiting_hub_id`, `companion_missing`), as `src/summary/usb.rs:435-438` does:
```rust
let mut data_rate = dev.data_rate();
if let (Some(a), Some(topo)) = (data_rate.as_mut(), ctx.topology) {
    crate::bos::attribute(a, dev, topo);
}
```
- Cable Mbps: do NOT reuse `pd::cable_speed_max_gbps` (USB2 = 0) or `v6/cable.rs:99 cable_speed_mbps` blindly (Gen 2x2, Pitfall 6). Write a datalink-specific mapping.
- Unit tests: one `#[test]` per code, in the style of `verdict.rs` `data_rate_codes_severities_and_culprits` (line 646).

### `src/verdict.rs` (D-13, producers)

**Analog:** `impl Verdict for DataRateAssessment` (270-) and the `data_rate` producer (420-433):
```rust
fn data_rate(s: &DeviceSummary) -> Option<VerdictRef> {
    let a = s.data_rate.as_ref()?;
    let mut facts = Vec::new();
    known_uint(&mut facts, "negotiated_mbps", a.negotiated_mbps);
    if let Some(hub) = &a.limiting_hub_id {
        facts.push(("limiting_hub_id".to_string(), FactValue::Str(hub.clone())));
    }
    if a.companion_missing {
        facts.push(("companion_missing".to_string(), FactValue::Bool(true)));
    }
    envelope(a, a.summary.clone(), data_rate_v6_detail(a), facts)
}
```
- `impl Verdict for DataLinkOutcome` / `TrustReport`: `code()` returns `None` for Fine, so the producer publishes nothing (`Severity::Fine` is also filtered).
- `hub_power` (492-533) shows a literal `VerdictRef { family, code, severity, culprit, summary, detail, facts }` when no typed `Verdict` impl is wanted.
- One-line edit at line 390: `&[charging, data_rate, hub_power, data_link, cable_trust]`. `Family::{DataLink, CableTrust}` already exist.
- Facts use `known_uint` (0 = unknown, omitted); `cable_max_vbus_mv` = 20000 for `epr_contradiction`.

### `src/trust.rs` (new, D-14, D-15)

**Analog:** `src/dbus/v6/trust.rs` lines 1-60 (flags, `const Flag { code, severity, kind }`, gated by `cable_identity(s)?`):
```rust
cable_identity(s)?;
let c = s.cable.as_ref()?;
let mut flags: Vec<Flag> = Vec::new();
if c.trust.zero_vid { flags.push(ZERO_VID); }
if c.trust.vid_unknown { flags.push(VID_UNKNOWN); }
if c.trust.reserved_bits_set { flags.push(RESERVED_BITS); }
flags.extend(c.decode_warnings.iter().map(|&w| decode_flag(w)));
```
Move the grading (note vs warning) into pure `src/trust.rs` (`TrustState`, `TrustReport { state, flags, notes_count, warnings_count, proven_* }`, `grade(...)`). Then `v6/trust.rs` only maps `TrustReport` to wire tokens (`trust.state`, `trust.flags`), so the CLI, JSON and Devices6 share one grader. Precedence `epr_contradiction > proven > warned > noted > clean`; `not_read` when no VDOs were read. Proven power input: `TypeCPowerSupply::negotiated_power_mw()` (used in `verdict.rs` `charging`, ~line 460).

### `src/pd.rs` / `src/cable.rs` (decode warnings, plug type, latency)

**Analog:** `src/pd.rs` 162-178 and 238-245:
```rust
#[non_exhaustive]
pub enum CableDecodeWarning {
    ReservedSpeed(u8),
    ReservedCurrent(u8),
}
pub fn cable_decode_warning_label(w: CableDecodeWarning) -> String { match w { ... } }
...
pub fn warnings(&self) -> Vec<CableDecodeWarning> {
    let mut w = Vec::new();
    if let CableSpeed::Reserved(n) = self.speed { w.push(CableDecodeWarning::ReservedSpeed(n)); }
```
Add `InvalidVdoVersion(u8)`, `InvalidTermination(u8)`, `EprWith20vMax`, `ReservedLatency(u8)` with label arms. Push them in `warnings()` and map each in `v6/trust.rs decode_flag`. Bit positions come from RESEARCH "Cable VDO bits". TBT3 cable-mode VDO decode (SVID 0x8087, bits 18:16) and Active VDO2 decode are new pure fns here.

### `src/emarker_silicon.rs` (new, D-16)

**Analog:** `src/vendor.rs` lines 1-30 (doc + doctest + `match vid`). Use `Option<&'static str>` instead of the hex fallback:
```rust
pub fn chip_vendor(vid: u16) -> Option<&'static str> {
    match vid { 0x315C => Some("CPS"), 0x2109 => Some("VIA"), 0x2E87 => Some("Injoinic"),
                0x2E99 => Some("Hynetek"), 0x04B4 => Some("Cypress"), _ => None }
}
```
Add the WhatCable MIT attribution header (`Database/EmarkerSilicon.swift`).

### `src/usbids.rs` (new, D-17, D-24)

**Analogs:** `src/bos.rs` (pure `parse(&[u8])` that never panics, compiled in every feature set) for `parse(&str) -> UsbIds`; `src/vendor.rs::lookup` stays the fallback. Loading:
- The file reader goes behind `#[cfg(feature = "sysfs")]`.
- Path order: env, then `XDG_DATA_DIRS`, then hwdata, then misc.
- Hold the table in `DeviceManager` (`Arc<UsbIds>`), not in a global `OnceLock` (Pitfall 12).
- Add an explicit `DeviceManager::with_usb_ids(...)` API. `tests/golden.rs:150` `model_json` must call it with `golden_dir().join("usb.ids")` (Pitfall 9). Then remove the "Read by nothing yet" comment at `tests/golden.rs:133`.

### `src/fingerprints.rs` (new, D-19, D-23) — no analog
Use RESEARCH Pattern 8: `serde_json::from_slice::<Vec<serde_json::Value>>`, skip invalid rows, cap the size at 4 MiB. Gate on the features that already pull `serde_json`.

### `src/summary/{mod,typec,usb}.rs`, `context.rs`

- `DeviceSummary::id()` (mod.rs 245-253): add a `tb:<route>` branch between `usb:` and the empty fallback.
- New fields `data_link: Option<DataLinkOutcome>`, `trust: Option<TrustReport>` with `#[serde(skip_serializing_if = "Option::is_none")]`. Initialize them to `None` in the struct literals at `summary/typec.rs:85-89` and `summary/usb.rs:605-606`.
- Compute in `from_typec_port_in` next to the `ChargingDiagnostic::evaluate` call (typec.rs 454-459). On the USB side, compute in `from_usb_device_in` next to `bos::attribute` (usb.rs 435-438), and only when `topology.typec_port_for_usb` joins.
- `BuildContext` (context.rs 23-27): add **one** field (e.g. `usb_ids: Option<&'a UsbIds>`) with a doc comment. The struct is `#[non_exhaustive]` + `Default`, so `with_topology` stays as it is.
- New `Category::{ThunderboltDevice, ThunderboltPeer}` plus a `DeviceSummary::on_devices5()` helper (to share with Phase 7).

### `src/dbus/v6.rs` and sections

- `category_token` (149-155): add `ThunderboltDevice => "thunderbolt_device"`, `ThunderboltPeer => "thunderbolt_peer"`.
- `FEATURES` (130-143): append `"thunderbolt"`, `"verdict:data_link"`, `"verdict:cable_trust"`. Update the test at ~437 and `SECTION_BUILDERS.len()` (453) if a section is added.
- Section builder signature (link.rs 20-23), keys absent when unknown via `put`:
```rust
pub(super) fn link(s: &DeviceSummary, _ctx: &BuildContext<'_>) -> Option<(&'static str, SectionMap)> {
    let mut map = SectionMap::new();
    if s.link_speed_mbps > 0 { put(&mut map, "speed_mbps", s.link_speed_mbps); }
```
  Put the TB link keys (`rx_lanes`, `tb_class`, `host_max_mbps`, `cable_max_mbps`, `authorized`) into `link.rs`, whose doc already marks them as Phase 5. Update that doc paragraph.
- Enum to token: an explicit `match` per spec 4.x table, like `capable_gen_token` in link.rs.

### Devices5 filter (`src/dbus/v5.rs`, `src/dbus/emit.rs`)
Filter `tb:` entries in `ListDevices`, `DeviceCount`, `SnapshotJson` and `plan_v5` (emit.rs ~279; v6.rs:297 passes the diff through it). Do not touch the v5 doc comments or `tests/dbus_interface.rs`.

### `src/bin/usbeehived.rs`
Line 49: `const DAEMON_SUBSYSTEMS: &[&str] = &["usb", "typec", "thunderbolt"];`

### `src/output.rs`
New arms at 222-225 (color) and 516-519 (`"thunderbolt"`/`"thunderbolt_peer"` JSON category). Add the "Data link" line under the port where the `Category::TypeCPort` block renders (~314). Use the RESEARCH wording ("USB4 40 Gbps (Thunderbolt 4 class)", "e-marker chip by X", "claimed XID", "negotiated").

### Goldens and fixtures (D-21)
- `tests/golden.rs` `SCENARIOS` (85-106): append names. Scenario fn pattern `empty_port()` (340-352) with `TempRoot::new("golden-<name>")` + `render_scenario(name, root, false)`. Build cable scenarios with `cable_port(root)` + `cable(root, kind, id_header, vdo, rev)` (371-400) and the constants `PASSIVE_CABLE`, `ACTIVE_CABLE`, `APPLE_VID`.
- TB scenarios: `fixture_builder::write_thunderbolt_router(root, route, generation, fields)` (278-291) with `rx_speed` = `"20.0 Gb/s\n"` and `rx_lanes` = `"2\n"`. XDomain needs a new helper without `generation` and with `maxhopid`. The companion root hub uses `link_port_peer` (205).
- Regenerate: `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden`; review `git diff -- tests/golden`.

## Shared Patterns

- **Absent fact -> no key; unmapped -> `unknown`:** `src/dbus/v6/link.rs` header doc (lines 1-8). Applies to all v6 sections.
- **All sysfs IO via `reader`:** `reader::read_int/read_hex/read_attr/path_exists/subdirs/resolve_link/read_bracketed` (`src/sysfs/thunderbolt.rs` 24-49). Applies to sysfs/* and the usb.ids loader if it lives under sysfs.
- **Verdict envelope:** `envelope()` + `known_uint()` (`src/verdict.rs` 394-418). Applies to both new producers.
- **Upstream attribution header:** `src/cable.rs:48` / `src/output.rs:15` style. Applies to `datalink.rs`, `trust.rs`, `emarker_silicon.rs`.
- **Docs:** `#![warn(missing_docs)]`. Every pub item needs a doc comment; register new modules in `src/lib.rs`.

## No Analog Found

| File | Role | Data Flow | Reason |
|---|---|---|---|
| `src/fingerprints.rs` | reader | file-I/O | no JSON-file reader in the library yet; use RESEARCH Pattern 8 |
| `src/usbids.rs` loader half | loader | file-I/O | no non-sysfs file loader exists; the parse half follows `bos.rs` |

## Metadata
**Analog search scope:** `src/`, `src/sysfs/`, `src/summary/`, `src/dbus/`, `tests/`
**Files scanned:** ~20
**Pattern extraction date:** 2026-12-07
