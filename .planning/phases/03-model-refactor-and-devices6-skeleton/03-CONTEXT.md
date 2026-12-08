# Phase 3: Model refactor and Devices6 skeleton - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** `--auto` equivalent (unattended). Decisions come from `.planning/specs/DBUS-V6-DESIGN-SPEC.md` (incl. user decisions U-01..U-04), `.planning/research/ARCHITECTURE.md`, `.planning/specs/WHATCABLE-SYNC.md` and the Phase 1-2 artifacts. Every decision is `(inferred)` unless it restates a spec/user decision.

<domain>
## Phase Boundary

Refactor for the parallel phases 4-8 and ship the Devices6 skeleton: `Topology` + `BuildContext` two-pass build, verdict envelope + generic diff channel, `summary.rs` and `dbus.rs` split into modules, `read_bracketed`/`resolve_link` reader helpers, `run_loop` with configurable subsystems + timer wake + max-latency cap, per-device hub depth, hub-aware data-rate advice (FIX-11), and `org.usbeehive.Devices6` served next to Devices5. No new feature verdict families (battery, data-link, network, display, trust, fault, hub_power are added by phases 4-8). Devices5 and `tests/dbus_interface.rs` stay frozen and unedited.

</domain>

<decisions>
## Implementation Decisions

### Module split (MODEL-03, no behavior change)
- **D-01:** `src/summary.rs` becomes `src/summary/{mod,usb,typec}.rs` (+ `context.rs`). `mod.rs` keeps the public types (`DeviceSummary`, `Category`, `Status`, `DeviceClass`, `PowerRole`, `PowerSummary`) and re-exports so every existing `usbeehive::summary::*` path compiles. `usb.rs` holds `classify_usb`, helpers and the USB builder; `typec.rs` holds the Type-C builder. Existing unit tests move with the code they cover. The split lands first, as its own commits, with goldens unchanged. (inferred; ARCHITECTURE.md layout)
- **D-02:** `src/dbus.rs` becomes `src/dbus/{mod,state,v5,v6,emit}.rs`. `v5.rs` holds the frozen Devices5 types and interface; `v6.rs` the Devices6 interface and wire types; `state.rs` the shared `State`; `emit.rs` signal emission moved out of the binary so tests can cover it. Re-exports keep `usbeehive::dbus::*` Devices5 paths intact. (inferred)
- **D-03:** The feature-phase seam: per-family builder code lives in its own file called from one line in the USB or Type-C builder. Phases 4-8 add `src/<family>.rs` (pure verdict module), a reader in `src/sysfs/`, and one `src/dbus/v6/<family>`-style wire-projection function registered in a single table, instead of editing shared match arms. (inferred)

### Topology and BuildContext (MODEL-01)
- **D-04:** `src/topology.rs` (pure, always compiled): `Topology::build(&[UsbDevice], &[TypeCPort], &[PowerDeliveryPort], &[ThunderboltRouter])` indexes bus_port -> device, parent chain, root hub, hub depth, TB route tree and the Type-C/USB/TB joins that exist today. Phases 5-7 extend it with their own join accessors (additive methods in separate `impl` blocks per file is not needed: they append methods under a section header). (inferred)
- **D-05:** `BuildContext<'a>` (`src/summary/context.rs`) holds `&Topology` and is the only extra argument to the new `from_usb_device_in(dev, ctx)` / `from_typec_port_in(..., ctx)` constructors; later phases add fields (`vendors`, `power`, `displays`, `net`) with `Default`-able empty values so constructing an empty context stays a one-liner. Old constructors (`from_usb_device`, `from_typec_port`, `build_summaries`) stay as thin wrappers over an empty/derived context. (inferred; ARCHITECTURE Pattern 1)
- **D-06:** Two-pass: `DeviceManager::refresh` collects raw structs, builds `Topology` + `BuildContext` once, then builds all summaries. No constructor reads sysfs. Firmware-derived joins (`port_peer_id`, `_PLD` connectors) attach facts but never alone name a culprit (MODEL-01, Pattern 6).

### Hub depth and hub-aware advice (MODEL-06, FIX-11)
- **D-07:** Per USB device: `hub_depth_raw` = number of hub ancestors excluding the root hub; `hub_depth_external` = hub ancestors excluding hubs built into the host (non-removable / `removable == "fixed"` hub, or hub whose `port_connect_type` is `hardwired`; unknown counts as external). Both are `Option`-like: root hubs and unresolved cases publish nothing. Properties `topology.hub_depth_raw` / `topology.hub_depth_external` in CLI JSON (a reviewed golden diff) and `topology` section on Devices6. CLI tree text still shows every hub, unchanged. (inferred; DESIGN-SPEC D-14, "exact derivation is Phase 3 research")
- **D-08:** FIX-11 rule: when a device's negotiated speed is below its BOS capability and an ancestor hub (non-root) runs at <= 480 Mbps while the device could do more, the culprit is `hub` and the advice names the hub ("limited by hub X, which runs at 480 Mbps"), not "use a faster port or cable". Companion case: when a dock's USB 2 companion hub enumerated but the SuperSpeed hub did not (hub at <= 480 Mbps and it is a SuperSpeed-capable hub per its own BOS/`usb_version`, or a USB 3 hub exists as a sibling-less USB 2 twin), the verdict points at the missing SuperSpeed link (cable or host port), never at the hub. Firmware joins are not used to name the culprit; the rule uses only the ancestor chain and BOS. A new `DataRateVerdict` culprit field is additive and Devices5 keeps its existing strings unchanged except the intended reviewed text change. (inferred)

### Verdict envelope and diff (MODEL-02)
- **D-09:** `src/verdict.rs`: `Severity { Fine, Info, Notice, Warning }` (wire `info|notice|warning`; `Fine` means no verdict emitted), `Culprit` enum with the DESIGN-SPEC D-08 token set, `VerdictRef { family, code, severity, culprit, summary, detail, facts }` and `trait Verdict`. `DeviceSummary::verdicts()` returns the envelope view for present families: this phase wires `charging` (from `ChargingDiagnostic`) and `data_rate` (from `DataRateAssessment`). Typed per-family fields stay on `DeviceSummary`. Facts are `Vec<(String, FactValue)>` with `FactValue { Str, Bool, UInt, Int, Float }` mapping 1:1 to wire `s b u i d`. (inferred)
- **D-10:** `SnapshotDiff` gains a generic `verdict_raised` / `verdict_updated` / `verdict_cleared` channel keyed by `(id, family)`. The existing `newly_degraded`, `resolved`, `newly_rate_degraded`, `rate_restored` channels stay populated for Devices5. The fingerprint is computed from the envelope (code + severity + culprit), so a later family needs no diff change.
- **D-11:** Wire code tokens use DESIGN-SPEC D-05/D-09 lower_snake_case tables (explicit `fn wire_token`), never `Debug` names.

### Devices6 skeleton (WIRE-04)
- **D-12:** Served on the same object path and bus name as Devices5, in the same daemon `State`. Implemented exactly per DBUS-V6-DESIGN-SPEC: typed core `(ssssssa{sv})`, properties `Version`, `DeviceCount`, `SchemaVersion` (1), `Generation`, `Features`; methods `ListDevices`, `GetDevice`, `Refresh`, `SnapshotJson`; signals `VerdictChanged(s id, s family, s change, a{sv})` and `DevicesChanged(u generation, s kind, s root_id, a(ss) members, a{sv} detail)`. Sections populated this phase: `identity`, `link`, `topology`, `power` (as far as the design spec lists existing facts), `typec`, `cable`, `kernel`, `verdicts`; sections owned by later phases are absent and `Features` lists only what is populated. `DevicesChanged` kinds this phase: `added|removed|changed`; `reconnected` and grouping are Phase 8. The signal's `detail` carries `notable` (best effort, see spec). (inferred; spec-locked shape)
- **D-13:** One `section builders` registry in `dbus/v6.rs`: an ordered table of `fn(&DeviceSummary, &BuildContext) -> Option<(&'static str, SectionMap)>`; each feature phase adds one file `dbus/v6_<family>.rs` and one table line. `verdicts` is generated entirely from `DeviceSummary::verdicts()`, so it never needs editing per family.
- **D-14:** Devices5 emits exactly what it emits today (byte-identical signatures; only the intended bug-fix value changes already in goldens). `tests/dbus_interface.rs` is not edited; Devices6 gets its own `tests/dbus_v6_interface.rs`. Devices5 is marked deprecated in introspection via the `org.freedesktop.DBus.Deprecated` annotation only if zbus supports it without changing introspection bytes the v5 tests compare; otherwise skipped (inferred).

### Reader helpers and watch loop (MODEL-04, MODEL-05)
- **D-15:** `sysfs::reader::read_bracketed(path) -> Option<BracketedAttr { selected: String, options: Vec<String> }>` for `[x] y z` attributes, and `resolve_link(path) -> Option<String>` returning the symlink target basename, both Option-returning, panic-free and unit-tested. The "all reads through reader" rule is kept. Neither needs a consumer in this phase beyond tests (phases 4,6,7 use them). (inferred)
- **D-16:** `watch::run_loop_with(WatchConfig { subsystems, debounce, max_latency }, cb)` where the callback returns an `Option<Instant>` timer wake; `run_loop` remains as the old-shape wrapper. Debounce restarts on every event but a refresh is forced once `max_latency` (default 5 s, daemon passes 5 s with a 1.5 s debounce... values inferred) has elapsed since the first pending event. A requested timer wake triggers a refresh with no udev event. The time logic is a pure clock-injected `Debounce` struct unit-tested without udev. The default subsystem list is unchanged (`usb`, `typec`, `usb_power_delivery`, `thunderbolt`, `power_supply`), so behavior is unchanged until phases add subsystems (`drm`, `net`).

### Test and gate policy
- **D-17:** Golden diffs are expected only for hub depth properties and the hub-attribution text; each lands in the same commit as its cause. Full suites once per plan; targeted test per task.

### Research resolutions (2026-12-07, orchestrator, all inferred; override D-xx above where they conflict)
- **D-18:** Default watch subsystems stay as in code (`usb`, `typec`); D-16's "five" was wrong. The daemon passes its own list via a `const` slice that feature phases extend.
- **D-19:** Phase 3 keeps the daemon's 500 ms debounce and adds the 5 s max-latency cap; the switch to 1.5 s belongs to Phase 8 (LIVE-01).
- **D-20:** External hub depth uses the prefix rule: a hub is host-internal only while the whole chain from the root down is fixed/hardwired; `removable` is relative to the parent port. Verify on hardware at UAT.
- **D-21:** Add to Phase 3 (small, spec section 13, user decision U-01): the `hub_power` verdict family (over-budget comparison of the hub's committed vs budget mA, culprit `hub`, Devices6 only, severity per spec), the `trust` section carrying the existing flags as `trust.flags`, and `topology.parent_id` / `topology.typec_port_id`. No `topology.via` (Phase 5 adds it). The Devices5 property allowlist is mandatory so new properties never leak into Devices5.
- **D-22:** Devices5 "deprecated" is docs-only (zbus 5.13.2 cannot annotate the interface): module docs, README, CHANGELOG note.
- **D-23:** Pre-register all eight family tokens and the `Features` list in `verdict.rs`/`v6.rs`; only families with a producer are emitted. Phase 3 creates append-friendly hot spots (registry table, `Family` enum, `BuildContext` placeholders, subsystem const slice) so phases 4-8 add one line each.
- **D-24:** Add `dock_companion_only` and `ss_degraded_behind_usb2_hub` golden scenarios (new files only) to exercise FIX-11; `evaluate()` stays topology-free, attribution is a second function called from the `_in` constructor.

### Claude's Discretion
- Module-internal names, exact `Topology` accessor names, internal fact keys, wire key names not listed in DBUS-V6-DESIGN-SPEC.
- Number and order of plans, provided the module split lands first and Devices6 comes after Topology/verdict.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

- `AGENTS.md` - conventions, gates (fmt, both clippy lines, three test runs, both rustdoc lines, MSRV 1.85 build)
- `.planning/ROADMAP.md` Phase 3 success criteria 1-5; `.planning/REQUIREMENTS.md` MODEL-01..06, WIRE-04, FIX-11
- `.planning/specs/DBUS-V6-DESIGN-SPEC.md` - wire contract and user decisions U-01..U-04 (top block)
- `.planning/specs/DBUS-V6-CONSUMER-SPEC.md` - what consumers expect
- `.planning/research/ARCHITECTURE.md` - module layout, two-pass build, verdict envelope, watch loop
- `.planning/research/PITFALLS.md` - firmware-join hazards, hub-blind advice, watch starvation
- `.planning/specs/WHATCABLE-SYNC.md` - feature list and A4/B9
- `.planning/phases/01-golden-harness-and-decode-fixes/01-CONTEXT.md`, `02-devices6-interface-design/02-CONTEXT.md` - prior decisions
- `src/summary.rs`, `src/dbus.rs`, `src/bin/usbeehived.rs`, `src/watch.rs`, `src/sysfs/{reader,manager}.rs`, `src/bos.rs`, `src/diagnostic.rs`, `tests/golden.rs`, `tests/dbus_interface.rs`

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `UsbDevice.children`/`bus_port`/`parent_bus_port()`/`is_root_hub`/`removable`/`port_connect_type` already carry the topology; `Topology` indexes them.
- `DataRateAssessment` (`bos.rs`) and `ChargingDiagnostic` (`diagnostic.rs`) are the two existing verdict families to wrap in the envelope.
- `SnapshotDiff` + fingerprint in `sysfs/manager.rs`; golden harness (`tests/golden.rs`, model.json pins `mgr.devices()`).

### Established Patterns
- Pure always-compiled model; IO only in `sysfs/`; Option-not-sentinel; additive properties.

### Integration Points
- `DeviceManager::refresh` -> `build_summaries`; `usbeehived` emits signals from `SnapshotDiff`; `watch::run_loop` drives refresh.

</code_context>

<specifics>
## Specific Ideas

Design for parallel phases 4-8: after this phase, each feature adds (a) a pure module, (b) a reader file, (c) one builder call line, (d) one v6 section file plus registry line, (e) fixtures/tests/goldens of its own. The summary SUMMARY must record the expected file-touch map.

</specifics>

<deferred>
## Deferred Ideas

- `reconnected` events, grouping, `ChangeSequencer` (Phase 8); `HoldFilter` (Phase 4); `VendorDb` injection (Phase 5); fault/hub_power families (Phases 8 and later); Devices5 removal (0.14.0 at earliest, U-03).

</deferred>

---

*Phase: 03-model-refactor-and-devices6-skeleton*

> Post-review amendment (WR-02, 2026-12-07): only a change of verdict code or severity counts as a transition (spec 7.1/8.1); a culprit-only change does not fire `updated` nor move `since_generation`.
