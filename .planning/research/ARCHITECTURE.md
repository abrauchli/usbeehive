# Architecture Research

**Domain:** Linux USB / USB-C / USB4 diagnostics (Rust crate `usbeehive` + `usbeehived` D-Bus daemon), milestone v0.13 "WhatCable sync"
**Researched:** 2026-12-07
**Confidence:** HIGH for the integration analysis (grounded in a read of `src/` at 3036f90); MEDIUM for the kernel-ABI linkage claims (kernel docs and LKML, firmware-dependent at runtime); LOW where marked.

## Where the code stands today (read from source)

The crate is a **one-way pipeline that runs once per refresh**:

```
Sysfs (reader.rs, injectable root)
  ├─ usb_devices()        sysfs/usb.rs        → Vec<UsbDevice>   (flat list, plus a cloned `children` tree)
  ├─ typec_ports()        sysfs/typec.rs      → Vec<TypeCPort>   (partner, cable, altmodes, UCSI psy)
  ├─ pd_ports()           sysfs/power.rs      → Vec<PowerDeliveryPort>
  └─ thunderbolt_routers() sysfs/thunderbolt.rs → Vec<ThunderboltRouter> (drops entries without `generation`)
        │
        ▼
build_summaries(usb, ports, pd, tb)            sysfs/manager.rs:360  (pub API)
  ├─ per Type-C port: pair PD node + USB device → DeviceSummary::from_typec_port  summary.rs:845
  │     (cable decode, transport flags, cable.* props, active-PDO inference, ChargingDiagnostic::evaluate)
  └─ per non-root USB device: DeviceSummary::from_usb_device(dev)                summary.rs:573
        (classification, properties bag, dev.data_rate() → DataRateAssessment)    usb.rs:307
        │
        ▼
Snapshot { usb_devices, typec_ports, pd_ports, thunderbolt_routers, summaries }
        │
        ├─ CLI: output.rs (binary-private) → tree / list text, hand-built camelCase JSON (device_json, output.rs:438)
        └─ Daemon: dbus::State.refresh() → Snapshot::diff(prev) → SnapshotDiff (flat, manager.rs:42)
                    → usbeehived::emit_signals (usbeehived.rs:163) → Devices5 signals
                    → DevicesIface (dbus.rs:457): ListDevices positional 21-field struct, SnapshotJson (serde of DeviceSummary)
```

Structural facts that decide how the new work slots in:

1. **Summaries are built without context.** `from_usb_device(dev)` sees one device; it has no ancestors, no root hub, no TB routers. That is the root cause of bug A4 (hub-blind advice) and the blocker for B2 (data-link verdict), B9 (hub depth), B4 (net → USB parent speed) and B8 (fold under nearest changed ancestor).
2. **`build_summaries` grows one positional slice per subsystem** (`usb, ports, pd, tb`). Adding battery, net, drm the same way gives a 7-argument public function.
3. **Verdicts are ad hoc.** `ChargingDiagnostic` (power, keyed by port number) and `DataRateAssessment` (data, keyed by id) are separate types with separate diff channels (`newly_degraded/resolved` vs `newly_rate_degraded/rate_restored`) and separate signals. Each new verdict family copied that pattern; continuing it means four more diff channel pairs and eight more signals.
4. **Cable trust lives in `CableInfo::from_typec_cable(cable)`** (cable.rs:81), which sees only the cable. B5 needs the partner VID, the PD contract and the data-link outcome, so trust grading cannot stay there.
5. **No temporal state outside the daemon's `previous` snapshot.** The ~5 s "on battery" hold (B1), the reconnect pairing (B8) and fault hints (B12) all need state that lasts across refreshes, plus a way to wake up when a hold expires. `watch::run_loop` (watch.rs:191) only wakes on udev events, and it hard-codes `Watcher::new()` (usb + typec) even though `WatcherConfig` exists.
6. **Four projections of one model, kept in sync by hand:** CLI text, CLI JSON (`device_json`, camelCase, hand-built), `SnapshotJson` (serde of `DeviceSummary`, snake_case), and the positional `DeviceEntry`. Every new field has to land in all of them.
7. **Some sysfs I/O bypasses `reader`:** `std::fs::canonicalize` (sysfs/typec.rs:74) and `read_link` (sysfs/typec.rs:143). New symlink-following readers (`typec_connector`, `usb4_portN/connector`, `/sys/class/net/*/device`) will need a `reader::resolve_link` helper so the AGENTS.md rule holds and fixtures can model links.

## Standard Architecture

### System Overview (target for v0.13)

```
┌───────────────────────────────────────────────────────────────────────────────┐
│  SURFACES (projections, no logic)                                             │
│  ┌───────────────┐ ┌───────────────┐ ┌─────────────────┐ ┌──────────────────┐ │
│  │ CLI text/tree │ │ CLI --json    │ │ D-Bus Devices5  │ │ D-Bus Devices6   │ │
│  │ + --report    │ │ (output.rs)   │ │ (frozen compat) │ │ a{sv} + events   │ │
│  └───────┬───────┘ └───────┬───────┘ └────────┬────────┘ └────────┬─────────┘ │
├──────────┴─────────────────┴──────────────────┴───────────────────┴───────────┤
│  LIVE LAYER (stateful, clock-injected; daemon and --watch only)       NEW     │
│  ┌──────────────┐ ┌────────────────────┐ ┌──────────────┐ ┌────────────────┐  │
│  │ run_loop     │ │ HoldFilter         │ │ ChangeGrouper│ │ Connection     │  │
│  │ (+subsystems │ │ (on-battery 5 s,   │ │ + Sequencer  │ │ History (B12)  │  │
│  │  +timer wake)│ │  verdict settle)   │ │ (B8)         │ │                │  │
│  └──────┬───────┘ └─────────┬──────────┘ └──────┬───────┘ └───────┬────────┘  │
├─────────┴───────────────────┴───────────────────┴─────────────────┴───────────┤
│  MODEL (pure, no IO; always compiled)                                         │
│  ┌──────────────────────────────────────────────────────────────────────────┐ │
│  │ build pipeline: RawSnapshot ─► BuildContext(Topology, VendorDb,          │ │
│  │                 SystemPower, TB index, DRM index) ─► DeviceSummary[]     │ │
│  └──────────────────────────────────────────────────────────────────────────┘ │
│  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌─────────┐ ┌─────────┐  │
│  │charging  │ │datalink  │ │net       │ │display   │ │trust    │ │verdict  │  │
│  │(+battery)│ │(B2) NEW  │ │(B4) NEW  │ │(B11) NEW │ │(B5) NEW │ │envelope │  │
│  └──────────┘ └──────────┘ └──────────┘ └──────────┘ └─────────┘ └─────────┘  │
│  decoders: pd.rs (fixed), bos.rs, edid/* NEW, emarker NEW, usb.ids parser NEW │
├───────────────────────────────────────────────────────────────────────────────┤
│  READERS (feature `sysfs`; all IO through sysfs::reader or a Probe)           │
│  usb  typec(+usb_capability, DP lanes, drm link)  power  thunderbolt(+links,  │
│  xdomain)  battery NEW  net NEW  drm NEW  hwdata(usb.ids) NEW                 │
│  Probes (optional, non-sysfs): ethtool ioctl, DPCD aux, live DRM mode         │
└───────────────────────────────────────────────────────────────────────────────┘
```

Data flows strictly downward-to-upward in the diagram: readers produce raw structs, the model turns them into summaries with verdicts, the live layer filters and groups changes over time, surfaces only project. Nothing in a lower layer calls up.

### Component Responsibilities

| Component | Responsibility | Lives in | Status |
|---|---|---|---|
| `sysfs::reader` | All `/sys` reads, plus a new `resolve_link` (symlink basename/target) helper | `src/sysfs/reader.rs` | CHANGED |
| Subsystem readers | One file per kernel class/bus; return raw structs, `None`/empty on absence | `src/sysfs/{usb,typec,power,thunderbolt,battery,net,drm,hwdata}.rs` | 3 NEW, 2 CHANGED |
| `Probe` trait | Non-sysfs optional inputs (ethtool link modes, DPCD, live DRM mode). Default impl returns `None`; fixture tests use the default | `src/sysfs/probe.rs` | NEW |
| `RawSnapshot` | Everything the readers returned, unrendered | `src/sysfs/manager.rs` (the current `Snapshot` minus `summaries`) | CHANGED |
| `Topology` | Index built once per refresh: bus_port → device, parent/ancestor chain, root-hub speed, slowest ancestor hub, external-hub depth, TB route tree, Type-C port ↔ USB device ↔ usb4_port ↔ DRM connector joins | `src/topology.rs` (pure) | NEW |
| `BuildContext` | `&Topology` + `&VendorDb` + `&SystemPower` + display index, handed to every summary constructor | `src/summary/context.rs` (pure) | NEW |
| Summary builders | `from_usb_device_in(dev, ctx)`, `from_typec_port_in(port, …, ctx)`, `from_tb_router_in`, `from_display_in`; old signatures stay as wrappers over an empty context | `src/summary/{mod,usb,typec,tb,display}.rs` (split of the 2662-line `summary.rs`) | CHANGED |
| Verdict modules | Pure `evaluate(facts) -> Verdict` per family | `src/diagnostic.rs` (charging), `src/datalink.rs`, `src/net.rs`, `src/display/diagnostic.rs`, `src/trust.rs` | 4 NEW, 1 CHANGED |
| Verdict envelope | Common view over every family: `family`, `code`, `severity` (Fine/Info/Note/Warning), `culprit`, `summary`, `detail`, `facts` | `src/verdict.rs` | NEW |
| `SnapshotDiff` | Gains a generic `verdict_raised` / `verdict_cleared` channel keyed by (id, family); keeps the old port/rate channels populated for Devices5 | `src/sysfs/manager.rs` | CHANGED |
| Live layer | `HoldFilter`, `ChangeGrouper`, `ChangeSequencer`, `ConnectionHistory`: pure state machines that take a `now: Instant` argument | `src/live/{hold,group,sequence,history}.rs` (no feature gate; pure) | NEW |
| `watch::run_loop` | Subscribes to a configurable set of subsystems; the callback can ask for a timer wake (`Option<Instant>`) | `src/watch.rs` | CHANGED |
| D-Bus | `dbus/state.rs` (shared `State`), `dbus/v5.rs` (frozen `Devices5`), `dbus/v6.rs` (`Devices6`), `dbus/emit.rs` (signal emission moved out of the binary so tests can cover it) | `src/dbus/` | SPLIT + NEW |
| `usbeehived` | Wiring only: connection, both interfaces, `run_loop` thread, 1.5 s debounce | `src/bin/usbeehived.rs` | CHANGED |
| CLI output | Projection, terminal escaping (A6), source tags (B14), `--report` (B15) | `src/output.rs` (+ `src/output/escape.rs`, `report.rs`) | CHANGED |

## Recommended Project Structure

```
src/
├── lib.rs
├── verdict.rs             # NEW  Severity, Culprit, VerdictRef envelope + trait
├── topology.rs            # NEW  Topology index (pure; built from raw structs)
├── summary/               # SPLIT of summary.rs (2662 lines)
│   ├── mod.rs             #      DeviceSummary, Category (+Thunderbolt, +Display), id()
│   ├── context.rs         # NEW  BuildContext
│   ├── usb.rs             #      from_usb_device_in, classify_usb
│   ├── typec.rs           #      from_typec_port_in (evaluation order lives here)
│   ├── tb.rs              # NEW  router / xdomain summaries
│   └── display.rs         # NEW  display summaries
├── pd.rs                  # FIX  A1, plus VPD decoder, plug type, EPR, latency
├── cable.rs               # FIX  A3 classification; trust moves out
├── trust.rs               # NEW  B5 graded CableTrustReport (needs port context)
├── emarker.rs             # NEW  B6 e-marker silicon vendor table
├── vendor.rs              # CHANGED  VendorDb (usb.ids + static fallback)
├── diagnostic.rs          # CHANGED  ChargingDiagnostic + battery-aware variants (B1, B13)
├── battery.rs             # NEW  SystemPower / BatteryState types (pure)
├── datalink.rs            # NEW  B2 DataLinkDiagnostic + facts
├── thunderbolt.rs         # CHANGED  B3 link decode (speed/lanes/gen), route tree, xdomain
├── net.rs                 # NEW  B4 NetLink + NetworkBottleneck
├── display/               # NEW  B10/B11
│   ├── edid.rs, cta.rs, displayid.rs, timings.rs   # pure parsers (edid-decode lineage → THIRD_PARTY_NOTICES)
│   └── diagnostic.rs
├── live/                  # NEW  clock-injected state machines
│   ├── hold.rs, group.rs, sequence.rs, history.rs
├── sysfs/
│   ├── reader.rs          # + resolve_link
│   ├── probe.rs           # NEW  Probe trait (+ ethtool / DPCD impls behind features)
│   ├── battery.rs         # NEW  /sys/class/power_supply (Battery/Mains, skip scope=Device, skip ucsi-source-psy)
│   ├── net.rs             # NEW  /sys/class/net
│   ├── drm.rs             # NEW  /sys/class/drm/card*-*
│   ├── hwdata.rs          # NEW  usb.ids discovery (XDG_DATA_DIRS, /usr/share/hwdata, /usr/share/misc)
│   ├── usb.rs, typec.rs, power.rs, thunderbolt.rs
│   └── manager.rs         # RawSnapshot → BuildContext → summaries; Snapshot; SnapshotDiff
├── watch.rs               # subsystems + timer wake
├── dbus/                  # SPLIT of dbus.rs
│   ├── mod.rs, state.rs, v5.rs, v6.rs, emit.rs
├── output.rs (+ output/escape.rs, output/report.rs)
└── bin/usbeehived.rs
```

### Structure Rationale

- **Pure core stays pure.** `topology.rs`, `verdict.rs`, every verdict module, the EDID parsers and the `live/` state machines take data and return data. That keeps `cargo test --no-default-features` meaningful and lets most new logic be unit-tested without fixture trees, the same split `bos.rs` and `diagnostic.rs` already follow.
- **`live/` is not feature-gated** even though only the daemon and `--watch` use it: it has no deps, and gating it would hide it from the decoder-only test run.
- **Split `summary.rs` and `dbus.rs` before features pile in.** `from_typec_port` (summary.rs:845-1237) is already ~400 lines with five interleaved concerns. Four parallel feature phases each adding a block there would collide on every merge. One module per family with a one-line call in the builder keeps parallel worktrees mergeable.
- **`trust.rs` separate from `cable.rs`.** Decoding (what the e-marker says) and grading (how far to believe it, given the partner and the observed link) have different inputs. Mixing them is why the current trust flags can't see the partner.

## Architectural Patterns

### Pattern 1: Two-pass build (raw → context → verdict)

**What:** `refresh()` first collects every raw struct (`RawSnapshot`), then builds one `Topology` + `BuildContext`, then constructs each summary with `&ctx`. No summary constructor reads sysfs, and none needs a sibling's summary.
**When to use:** Every verdict that needs information outside the entity: A4, B2, B4, B9, B5 (partner VID), B11 (Type-C ↔ DRM join).
**Trade-offs:** Changes the public `build_summaries` / `from_usb_device` signatures (allowed in 0.13, documented in CHANGELOG). Keep the old functions as wrappers that pass an empty context so the ~100 existing tests keep compiling unchanged.

```rust
pub struct BuildContext<'a> {
    pub topo: &'a Topology,          // ancestors, root hub, hub depth, TB routes, joins
    pub vendors: &'a VendorDb,       // usb.ids or static fallback, injected (not global)
    pub power: &'a SystemPower,      // batteries + mains, system-wide
    pub displays: &'a DisplayIndex,  // drm connectors by name and by typec link
}

pub fn build_summaries_in(raw: &RawSnapshot, ctx: &BuildContext) -> Vec<DeviceSummary>;
pub fn build_summaries(usb: &[UsbDevice], ports: &[TypeCPort], pd: &[PowerDeliveryPort],
                       tb: &[ThunderboltRouter]) -> Vec<DeviceSummary> // wrapper, empty ctx
```

### Pattern 2: Typed verdict fields + one envelope view

**What:** Keep one typed `Option<…>` field per family on `DeviceSummary` (`charging_diag`, `data_rate` exist; add `data_link`, `network`, `display`, `cable_trust`). Each type implements a small `Verdict` trait returning a `VerdictRef { family, code, severity, culprit, summary, detail }`. `DeviceSummary::verdicts()` iterates all present families. Diff, fingerprint and the Devices6 projection consume only the envelope.
**When to use:** Every new verdict family. Do not add per-family diff channels or per-family signals again.
**Trade-offs:** The Rust API stays strongly typed (library users and serde get real structs). Wire and diff code become family-agnostic, so a family added in a later milestone needs no diff, fingerprint or signal change.

```rust
pub enum Severity { Fine, Info, Note, Warning }         // B5 "note vs warning" generalised
pub enum Culprit { None, Cable, Charger, Host, Device, Hub, Adapter, Security, Unknown }
pub struct VerdictRef<'a> {
    pub family: &'static str,   // "charging" | "data_rate" | "data_link" | "network" | "display" | "cable_trust"
    pub code: &'static str,     // "CableLimit", "hostLimit", "usbLinkLimits", …
    pub severity: Severity, pub culprit: Culprit,
    pub summary: &'a str, pub detail: &'a str,
}
```

`is_warning` on the existing types maps to `severity == Warning`. Keep it as a field on the existing types for compatibility.

### Pattern 3: Facts travel with verdicts (source-labelled)

**What:** Each verdict carries a `facts` struct holding the numbers it compared, each tagged with its source (`EMarkerClaim`, `ChargerClaim`, `Kernel` (measured or negotiated), `Database`, `Descriptor`). Upstream `DataLinkDiagnostic.Facts` does the same.
**When to use:** B2, B4, B11 and B5's "proven" state, and B14 source labels in the CLI. B14 then becomes a pure rendering concern over facts that already exist, not a separate data-collection feature.
**Trade-offs:** Slightly more JSON. In return, `cableContradictsActive` ("report both numbers") and `--report` (B15) get their data for free.

### Pattern 4: Pure, clock-injected temporal filters applied only on live surfaces

**What:** Anything time-dependent (the on-battery hold, the verdict settle window, reconnect pairing, fault-hint deltas) is a plain struct with `fn step(&mut self, input, now: Instant) -> Output` plus `fn next_deadline(&self) -> Option<Instant>`. The daemon and `--watch` run them. One-shot CLI and JSON never wait and use the raw candidate. That is upstream's rule from `ChargerHeldOffHold.swift`.
**When to use:** B1 hold, B8 grouper and sequencer, B12 history.
**Trade-offs:** `run_loop` must learn to wake on a deadline even with no udev event, otherwise a 5 s hold never releases. That changes `watch.rs`' callback contract (return `Option<Instant>`), which is a public API break. Add `run_loop_with(config, debounce, cb)` and keep `run_loop` as the old-shape wrapper.

### Pattern 5: Attach to the existing entity; add a Category only when nothing owns the fact

**Rule, applied per feature:**

| Feature | Attaches to | Why |
|---|---|---|
| B1 battery verdicts | Type-C port summary's `charging_diag` (system `SystemPower` as input); system battery state also exposed once at interface level (Devices6 property), not as a fake device | Battery is system-wide; the charging verdict is per charger |
| B2 data-link verdict | Type-C port summary (`data_link`); USB devices keep `data_rate` (now hub-aware, A4) | "Per-port" by definition; cable facts exist only on the port |
| B3 TB link details | NEW `Category::Thunderbolt` summaries for non-host routers and XDomain peers (id `tb:<route>`); Type-C port gets a `tb_route` cross-ref when `usb4_portN/connector` resolves | A TB dock or drive often enumerates no USB device to hang facts on |
| B4 network | Existing USB device summary of the adapter (`network` field) | The adapter already is a summary (`ETHERNET_DRIVERS`, summary.rs:371) |
| B9 hub depth | Property on every USB summary (`topology.hub_depth`) | Topology fact |
| B10 DP lanes | Type-C port summary | Read from the partner's altmode dir |
| B11 display | NEW `Category::Display` (id `drm:<connector>`) for connected external connectors, with a `typec_port` cross-ref when `typec_connector` resolves | MST and dock outputs have no Type-C link of their own |
| B5/B6/B7 | Type-C port summary (cable section) | Cable lives on the port |

New `Category` values are non-breaking under the existing enum-extensibility convention (dbus.rs:161-167). usbee falls back on unknown categories, but the consumer spec must say how to render them.

### Pattern 6: "Present → read; absent → Unknown" for optional kernel inputs

**What:** `usb_capability`, `usb4_portN/connector`, `typec_connector`, `charge_control_end_threshold`, `charge_behaviour`, ethtool link modes, DPCD: each read yields `Option`, and every verdict has an explicit Unknown/hedged branch for `None`. Firmware-derived joins (`_PLD`-based `connector`, `typec_connector`, `port.peer`) are **linkage hints, never sole evidence for naming a culprit.**
**Why here specifically:** usbee's `link-verdict.js` documents a reference machine whose `_PLD` map is confidently wrong (`usb5-port2 ↔ usb6-port2` when the lanes go to `usb6-port1`), which made usbee 2.7.0 call a working 5 Gb/s hub a "USB 2-only cable". The same `_PLD` mechanism creates the new `typec_connector` and `usb4_portN/connector` links.

## Data Flow

### Refresh flow (one-shot CLI and every daemon tick)

```
readers ──► RawSnapshot ──► Topology::build(raw) ──► BuildContext
                                                         │
          ┌──────────────────────────────────────────────┘
          ▼
for each Type-C port (summary/typec.rs), in this order:
  1. identity + cable decode            (pd.rs fixed, cable.rs classification A3)
  2. partner/usb/pd/tb/drm joins        (Topology)
  3. charging verdict                   (diagnostic.rs, + SystemPower for B1, + B13 hold-back)
  4. data-link verdict                  (datalink.rs: host, cable, device, active; TB-aware)
  5. trust report                       (trust.rs: needs partner VID, 3 and 4 for "proven")
  6. properties + source-tagged facts
for each non-root USB device (summary/usb.rs):
  data_rate (hub-aware, A4) → network (B4, if NIC) → hub depth (B9)
for each non-host TB router / XDomain: tb summary (B3)
for each connected external DRM connector: display summary (B10/B11)
          ▼
Snapshot { raw, summaries }  ──► projections (CLI text / JSON, SnapshotJson, Devices5, Devices6)
```

The order inside the Type-C builder is a hard dependency: trust's "proven" state reads the outcomes of 3 and 4, and 4 needs the fixed cable decode from 1.

### Event flow (daemon)

```
udev (usb, typec, thunderbolt, power_supply, drm, net add/remove)
   │                      ▲ timer wake (HoldFilter / Sequencer deadlines)
   ▼                      │
run_loop_with(debounce = 1.5 s) ──► State.refresh()
   ├─ manager.refresh()                      → Snapshot
   ├─ HoldFilter.step(snapshot, now)         → snapshot with held verdicts applied
   ├─ ConnectionHistory.step(prev, cur, now) → fault-hint properties (B12)
   ├─ cur.diff(prev)                         → SnapshotDiff (flat + verdict_raised/cleared)
   └─ ChangeGrouper + ChangeSequencer(now)   → Vec<ChangeEvent>{root, members, kind: Added|Removed|Reconnected|Changed}
            │
            ▼
dbus/emit.rs ──► Devices6: DevicesChanged(grouped), VerdictChanged(id, family, a{sv})
             └─► Devices5: legacy per-id / per-port signals from the same diff (frozen)
```

Notes on the event flow:
- **`power_supply` uevents fire on every capacity tick.** The fingerprint must exclude `capacity`. Only battery *state* transitions (Charging/Discharging/Not charging/Full, threshold reached, hold) count, otherwise `DeviceChanged` turns into a battery heartbeat. The existing fingerprint rule (manager.rs:192-218) already states the bar: "static for the life of a connection, or a transition a consumer wants".
- **Ethernet carrier and speed changes do not emit uevents** (they go through rtnetlink). Without an rtnetlink subscription, B4 verdicts only refresh on other events. Accept that for v0.13 (refresh on net add/remove plus any other event) and document it, or add a cheap periodic re-read of `/sys/class/net/*/speed` driven by the timer wake. Do not add an rtnetlink dependency this milestone.
- **Grouping needs parent ids**, which only `Topology` knows. The grouper takes `(id, parent_id)` pairs, as upstream's `USBDeviceChangeGrouper.Snapshot` does, so it stays pure and small.

### Key Data Flows

1. **Battery-aware charging (B1):** `sysfs/battery.rs` → `SystemPower` (batteries + mains `online`) → `BuildContext.power` → `ChargingDiagnostic::evaluate(pd, cable, req_mw, req_ma, &power)` → new codes (`BatteryFull`, `ChargeLimitReached`, `OnBatteryWithCharger`, `ChargingOnHold`) → `HoldFilter` holds `OnBatteryWithCharger` for 5 s on live surfaces only.
2. **Data-link (B2):** host = root-hub `usbN/speed` (`Topology::root_hub_of`) ∧ `typec/portN/usb_capability`; cable = e-marker `CableSpeed`; device = BOS `max_capable_mbps` or TB `generation`; active = USB `speed × rx_lanes` or TB `rx_speed × rx_lanes` of the **end** router (`Topology::tb_terminal(route)`); security = `authorized == 0` on the USB device or TB router.
3. **Network (B4):** `/sys/class/net/<if>/device` → USB interface dir → parent USB device (`reader::resolve_link` + `Topology`) → `NetLink { speed, duplex, carrier, operstate }` + parent link speed → `usbLinkLimits`; optional `Probe::ethtool_link_modes(if)` → `belowAdapterMaximum`.
4. **Display (B11):** `/sys/class/drm/card*-*/{status,edid,typec_connector}` → EDID parse → top mode; live mode from `Probe` (unknown when unavailable) → verdict `fine | belowMonitorMaximum | adapterLimit | unknownMode`; lanes from B10.

## Scaling Considerations

"Scale" here means devices per refresh and refresh frequency, not users.

| Situation | Concern | Approach |
|---|---|---|
| Laptop, few devices | none | Rebuild everything per refresh, as today |
| Dock with 20-40 USB functions + TB + 2 displays | O(n²) parent lookups; EDID re-parse per tick | `Topology` hash index (bus_port → idx); cache EDID parse keyed by connector + blob hash |
| Daemon idle for days | `power_supply` uevent storm; `usb.ids` (~1.5 MB) reparsed | Fingerprint excludes capacity; load `VendorDb` once per `DeviceManager`, reload only if the file's mtime changes |

### Scaling Priorities

1. **First bottleneck:** wake-ups, not CPU. Adding `power_supply` to the udev subscription multiplies refreshes. Keep the 1.5 s debounce and diff-before-emit.
2. **Second bottleneck:** `raw_attributes: read_all_attrs()` is already captured on every entity. Don't add it for net and drm dirs (`statistics/` alone is ~25 files per interface). Read named attributes only.

## Anti-Patterns

### Anti-Pattern 1: Another per-family diff channel + signal pair
**What people do:** Add `newly_link_degraded`/`link_restored`, `NetworkDegraded`/`NetworkRestored`, … the way `DataRateDegraded` was added.
**Why it's wrong:** Eight more signals, eight more usbee handlers, and Devices7 the next time a family appears. It is exactly the "positional tuples / per-signal granularity" wart the Devices6 bump exists to fix.
**Do this instead:** One envelope-driven `verdict_raised/cleared` diff channel and one `VerdictChanged(s id, s family, a{sv} verdict)` signal in Devices6. Populate the legacy fields only for the frozen Devices5.

### Anti-Pattern 2: Global vendor database
**What people do:** Put `usb.ids` behind a `OnceLock` that `vendor::lookup` reads implicitly.
**Why it's wrong:** Fixture and golden tests (B16) would render differently on every host, depending on its installed `hwdata`. `--sysfs-root` captures from another machine would mix that machine's devices with this host's names.
**Do this instead:** `VendorDb` loaded by `DeviceManager`, passed through `BuildContext`. Tests use `VendorDb::static_only()`. `Sysfs::with_root` implies static-only unless a data dir is set explicitly.

### Anti-Pattern 3: Waiting in a one-shot read
**What people do:** Apply the 5 s on-battery hold inside `ChargingDiagnostic::evaluate` or `DeviceManager::refresh`.
**Why it's wrong:** `usbeehive` (one-shot) would either sleep or flash a different verdict than the daemon shows.
**Do this instead:** Pure verdict = raw candidate. The hold lives in `live/hold.rs`, run by the daemon and `--watch` only (upstream's documented rule).

### Anti-Pattern 4: Trusting firmware joins as evidence
**What people do:** "Port 1's `usb4_port1/connector` says TB, so blame port 1's cable", or pick the host speed from `port.peer`.
**Why it's wrong:** `_PLD` maps are wrong in the field (usbee's reference machine). A wrong confident verdict breaks the project's core value.
**Do this instead:** Use joins to *attach* facts. Name a culprit only when the compared numbers come from the same verified entity (the device's own `speed`, its own BOS, its own root hub via the bus number). Fall back to `degraded` / `unknownCable` with both numbers shown.

### Anti-Pattern 5: Four hand-maintained projections drifting
**What people do:** Add a field to `DeviceSummary` (SnapshotJson picks it up via serde) and forget `device_json` (output.rs:438), or the reverse.
**Why it's wrong:** CLI `--json` and `SnapshotJson` already disagree in casing and content. Each feature widens the gap, and JSON output is a user-visible compatibility surface.
**Do this instead:** New verdict types derive `Serialize`. `device_json` inserts each family through `serde_json::to_value` (the pattern already used for `dataRate`, output.rs:548-552). Golden tests (B16) pin both JSON shapes, so drift shows up as a diff.

### Anti-Pattern 6: Hub depth counting every hub
**What people do:** `hub_depth = bus_port.matches('.').count()`.
**Why it's wrong:** Intel rate-matching hubs and internal hubs inside monitors and keyboards inflate the count. usbee would then hide or collapse the wrong things.
**Do this instead:** Publish both `topology.depth` (raw) and `topology.external_hub_depth` (hubs with a `removable`/`connect_type` of hotplug on their upstream port). Let the consumer spec decide which one collapses.

## Integration Points

### External (kernel / OS) inputs

| Input | Integration pattern | Notes |
|---|---|---|
| `/sys/class/power_supply/*` | `sysfs/battery.rs`; filter `type ∈ {Battery, Mains}`, skip `scope=Device`, skip `ucsi-source-psy-*` (already read by typec.rs:66) | Attribute set varies by vendor driver (thinkpad_acpi, asus, dell, huawei): every field `Option` |
| `/sys/bus/thunderbolt/devices/*` | Extend `sysfs/thunderbolt.rs`: decode `rx_speed`/`tx_speed`/`rx_lanes`/`tx_lanes`, `authorized`; keep XDomain entries (today dropped at sysfs/thunderbolt.rs:24-27 for lacking `generation`) as a `kind` | `usb4_portX/connector` symlink exists only with Type-C class support and firmware `_PLD` (kernel ABI, April 2022). MEDIUM |
| `/sys/class/drm/card*-*` | `sysfs/drm.rs`: `status`, `edid`, `modes`, `typec_connector` link | `typec_connector` link landed via drm-misc in 2023 (around 6.5); `_PLD`-dependent. MEDIUM |
| `/sys/class/net/*` | `sysfs/net.rs` + `resolve_link(device)` | Carrier changes are not uevents (see Data Flow) |
| `usb.ids` | `sysfs/hwdata.rs` locates; `vendor.rs` parses (pure) | Respect `XDG_DATA_DIRS`; keep static fallback |
| ethtool `GLINKSETTINGS` | `Probe` impl behind a non-default feature with a module-local `allow(unsafe_code)`, like `watch` | Unprivileged GET, no new crate (libc ioctl). Stack research to confirm. LOW-MEDIUM |
| DPCD `/dev/drm_dp_aux*`, live DRM mode | `Probe` impls; default `None` → `unknownMode` | Root-only by default; the live-mode source is unresolved (gap) |

### Internal Boundaries

| Boundary | Communication | Notes |
|---|---|---|
| readers ↔ model | Raw structs only (`RawSnapshot`) | Model never touches the filesystem; `Probe` results arrive as `Option` fields on raw structs |
| model ↔ live layer | `Snapshot` + `now` in; filtered `Snapshot` / `Vec<ChangeEvent>` out | Live layer never re-reads sysfs |
| live layer ↔ D-Bus | `dbus/emit.rs` consumes `SnapshotDiff` + `ChangeEvent`s | Move emission out of `usbeehived.rs:163` so `tests/dbus_interface.rs` can cover it |
| Devices5 ↔ Devices6 | Both `serve_at` the same object path, sharing `Arc<Mutex<State>>` | zbus serves several interfaces on one path; v5 becomes a frozen projection fed the same corrected values (240 W, DFP Host, active-only transport). Drop it in 0.14 |
| usbeehive ↔ usbee | Wire contract + `.planning/specs/DBUS-V6-CONSUMER-SPEC.md` | usbee's `link-verdict.js` (33 KB) and notifier coalescing hold logic the daemon now owns. The consumer spec should list what usbee can delete |

## Suggested Build Order

Dependency graph (A → B means B needs A):

```
golden harness (B16) ─► every phase that changes output (diffs become reviewable)
A1 VDO fixes ─► A3 classification ─► B5 trust ─► B6 e-marker silicon
A2 PID fix ─► B7 cable fingerprint lookup / B13 rating table (VID+PID)
A5 active-only transport ─► B2 (TB/DP "active" facts)
Topology + BuildContext ─► A4 hub-blind ─► B9 hub depth
                       ├─► B2 data-link ◄─ B3 TB link decode
                       ├─► B4 network
                       ├─► B11 display ◄─ B10 DP lanes
                       └─► B8 grouping (parent ids)
verdict envelope ─► generic diff channel ─► Devices6 VerdictChanged
B2 + charging verdict ─► B5 "proven" state
watch subjects + timer wake ─► B1 hold, B8 sequencer, B12 history
VendorDb injection ─► B7 usb.ids ─► golden tests stay host-independent
Devices6 design (paper) ─► Devices6 skeleton ─► each feature adds its family
```

Recommended phase order:

1. **Golden harness + local bug fixes.** B16 first (fixture trees → binary via `CARGO_BIN_EXE_usbeehive`, text + JSON, version-normalized, env-var regenerate that fails the run), then A1, A2, A3, A5, A6, A7 so every value change shows up as a reviewed golden diff. All are local to `pd.rs`, `cable.rs`, `sysfs/typec.rs`, `summary.rs:964-977`, `output.rs`. *Standard patterns; no extra research.*
2. **Devices6 interface design (paper only).** Can run in parallel with phase 1. Produces the wire spec + consumer-spec draft and fixes the envelope shape (`family/code/severity/culprit/facts`) that phase 3 implements internally. *Needs usbee source reading, not web research.*
3. **Model refactor: Topology, BuildContext, verdict envelope, generic diff, module splits** (`summary/`, `dbus/`), `reader::resolve_link`, `run_loop_with` (subsystems + timer wake), `VendorDb` injection, Devices6 skeleton serving existing families next to Devices5. Lands **A4** (first Topology consumer) and **B9**. Phases 4-7 parallelize only after this phase.
4. **Battery-aware charging** (B1 + `power_supply` subscription + HoldFilter, B13 hold-back hint). Independent of 5-7.
5. **Thunderbolt link details, then the data-link verdict** (B3 → B2), then **trust grading + e-marker silicon + usb.ids/XID** (B5, B6, B7), which needs B2 for "proven". This is the longest serial chain and gates the milestone. *Needs deeper research: TB `rx_speed` semantics per generation, XDomain sysfs, `usb_capability` format.*
6. **Network adapters** (B4; ethtool probe optional). Independent; parallel worktree.
7. **Display** (B10 → B11; EDID parsers + THIRD_PARTY_NOTICES). Independent; parallel worktree. *Needs research: an unprivileged live-mode source.*
8. **Live events:** grouping, reconnect sequencer, 1.5 s debounce (B8), fault hints (B12). After 3. Ideally after 5-7 so grouping sees TB and display ids as well.
9. **Output polish + release:** source labels (B14, rendering over facts), `--report` (B15), final consumer spec, Devices5 compatibility check, CHANGELOG, pre-release gate.

**Why this order:**
- Golden-first turns every later wire or JSON change into a visible, reviewable diff. Without it, the A1/A3/A5 value changes and 6 new families would change output silently.
- The refactor phase is the single chokepoint: doing it once, before the families, is what lets 4/6/7 run in parallel worktrees without all editing `from_typec_port`.
- The Devices6 skeleton lands in phase 3, so each feature phase puts its family on the wire and can be UAT'd with `gdbus`, instead of a big-bang wire phase at the end.

## Sources

- usbeehive source at 3036f90: `src/sysfs/manager.rs`, `src/summary.rs`, `src/dbus.rs`, `src/bin/usbeehived.rs`, `src/watch.rs`, `src/diagnostic.rs`, `src/bos.rs`, `src/usb.rs`, `src/cable.rs`, `src/thunderbolt.rs`, `src/sysfs/{typec,thunderbolt,usb}.rs`, `src/output.rs` (HIGH)
- usbee consumer: `usbee@bitcreed.us/src/{link-verdict,property-policy,notifier}.js`: `_PLD` mis-pairing evidence, SnapshotJson no longer called, notifier coalescing (HIGH)
- Upstream WhatCable `origin/main`: `USB/DataLinkDiagnostic.swift` (Bottleneck + Facts shape), `Power/ChargerHeldOffHold.swift` (pure, clock-injected hold; one-shot reads never wait), `WhatCableNotifications/USBDeviceChangeGrouper.swift` (pure grouper + separate settle debounce) (HIGH)
- [Kernel ABI: sysfs-bus-thunderbolt (`usb4_portX/connector`)](https://www.kernel.org/doc/Documentation/ABI/testing/sysfs-bus-thunderbolt) (MEDIUM: firmware-dependent)
- [thunderbolt: Link USB4 ports to their USB Type-C connectors (LKML)](https://lkml.iu.edu/2204.2/02418.html) (MEDIUM)
- [drm/sysfs: Link DRM connectors to corresponding Type-C connectors, v6 merged (LKML)](https://lkml.iu.edu/hypermail/linux/kernel/2304.3/05204.html) and [drm_sysfs.c (mainline)](https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/drm_sysfs.c) (MEDIUM: first kernel version not confirmed)

---
*Architecture research for: Linux USB/USB-C diagnostics (usbeehive v0.13 WhatCable sync)*
*Researched: 2026-12-07*
