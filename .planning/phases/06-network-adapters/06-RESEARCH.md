# Phase 6: Network adapters - Research

**Researched:** 2026-12-07
**Domain:** Linux `/sys/class/net` to USB join, ethtool generic netlink (`ETHTOOL_MSG_LINKMODES_GET`), verdict family `network` on the existing Phase 3 seams
**Confidence:** HIGH (seams read in source; netlink wire format read from the installed uapi headers and proven against the running kernel without root; lock impact proven on a copy of the repo with `cargo +1.85 build --locked --all-features`)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Model and join (NET-01)
- **D-01:** New pure model `src/net.rs` (`NetAdapter`: ifname, speed_mbps, duplex, carrier, operstate, rx/tx error counts, optional adapter_max_mbps) plus reader `src/sysfs/net.rs` going through `crate::sysfs::reader` only. Missing paths give empty results, never a panic.
- **D-02:** The join: for each `/sys/class/net/<if>`, resolve its `device` link to the USB interface directory (`1-2:1.0`), take its parent USB device id (`1-2`) and attach the adapter to that `UsbDevice`'s summary. Only interfaces with `type` = 1 (Ethernet), no `wireless/` dir and no `phy80211`, whose resolved device is on the `usb` subsystem, qualify. PCIe, Thunderbolt, virtual (bridge, veth, docker) and wireless interfaces get nothing.
- **D-03:** The adapter is a section on the existing `usb:` entry (spec 2.1), not its own entry. Snapshot gains the net list; `BuildContext` gains one `Default`-able field (net index by USB parent id), filled in `sysfs/manager.rs`, read once in `from_usb_device_in`.
- **D-04:** Kernel value handling: `speed` of -1 or unreadable (interface down) publishes no `speed_mbps`; `duplex` `unknown` or unreadable publishes no key; `carrier` unreadable (interface down) publishes no key; `operstate` `unknown` no key; any other unmapped operstate/duplex string publishes `unknown` (Phase 3 rule). Error counters saturate at `u32::MAX`.
- **D-05:** Devices6 section `network` per spec keys 5 (`ifname`, `speed_mbps`, `duplex`, `carrier`, `operstate`, `rx_errors_count`, `tx_errors_count`, `adapter_max_mbps`), enum tokens per spec tables 4.33 and 4.34, in `src/dbus/v6/network.rs`; one `SECTION_BUILDERS` line, `network` in `FEATURES` (and `verdict:network`, plus `ethtool` capability name only when the feature is built and usable).

#### Verdict `usb_link_limits` (NET-01)
- **D-06:** Family `Network` producer in `verdict.rs` (one fn, one `PRODUCERS` line, edit the "No producer yet" doc line). Rule: carrier up, `speed_mbps` known, USB negotiated speed known, and `net_speed_mbps > usb_speed_mbps` gives `usb_link_limits`, severity `notice`. Equal or lower Ethernet speed gives no verdict. A 2.5 GbE link on 480 Mbps is the roadmap case; 1 GbE on 480 also fires; 100 Mbit on 480 does not. (inferred: strict comparison, no protocol-overhead margin, because the sysfs-alone verdict must never blame USB on a guess.)
- **D-07:** Culprit per spec 7.2: `hub` with `limiting_hub_id` when the entry's own `data_rate` assessment names a hub, else `unknown`. Facts `net_speed_mbps`, `usb_speed_mbps` (and `limiting_hub_id`). Summary states the finding ("Ethernet linked at 2500 Mbps over a 480 Mbps USB link"), no remedy.
- **D-08:** No verdict when the interface is down, carrier absent, wireless, or not USB. Typed value lives on `DeviceSummary` like the other families and is derived to the envelope on demand.

#### Verdict `below_adapter_maximum` and ethtool (NET-02)
- **D-09:** Cargo feature `ethtool`, off by default (inferred: it adds a dependency or unsafe socket code), not implied by `dbus`; `--no-default-features --features cli,sysfs` must keep building with and without it. Queries `ETHTOOL_MSG_LINKMODES_GET` over generic netlink (family `ethtool`), unprivileged read; no root, no `ioctl` fallback needing capabilities. Planner/researcher chooses between a small sync crate (e.g. `neli`) and a hand-rolled genetlink socket via `libc`, subject to MSRV 1.85 (`cargo +1.85 build --locked --all-features`), sync only, no tokio, and `#![deny(unsafe_code)]` (a local re-allow as in `watch.rs` is acceptable).
- **D-10:** Pure decode lives in a separate parser fn over bytes (`src/net.rs` or `src/ethtool.rs`) so tests run on byte fixtures; the socket part is a thin shell. Adapter maximum = highest speed among the `supported` link-mode bits (the `ours`/supported bitset), mapped from a table of mode bits to Mbps.
- **D-11:** `below_adapter_maximum` (severity `notice`, culprit `unknown`, facts `net_speed_mbps`, `adapter_max_mbps`) fires when carrier is up and `net_speed_mbps < adapter_max_mbps` and `usb_link_limits` did not already fire (USB limit wins: one verdict per family). Text names cable, switch and router together and blames none.
- **D-12:** The probe is skipped under `--sysfs-root` (fixture and capture roots) and any non-real root, so goldens and fixtures never touch the host; every failure (feature off, family missing, EPERM, parse error, timeout) degrades to an absent `adapter_max_mbps`, never an error and never a hang (bounded socket receive timeout).

#### Staleness (SC3)
- **D-13:** The `net` uevent subsystem is added to `DAEMON_SUBSYSTEMS` (one entry) for add/remove/rename. The kernel sends no uevent on carrier or speed change, so the daemon also requests a timer wake (about 5 s, reusing the existing `WatchConfig` timer) only while the snapshot holds at least one USB network adapter; if that proves invasive in `usbeehived.rs`, fall back to documenting the staleness in the README (SC3 allows either). The CLI `--watch` path follows the same rule or documents it.

#### CLI and docs
- **D-14:** CLI tree, `--list` and `--json` show the adapter facts next to the USB device through the `output.rs` label table (one label per new property), the verdict as a one-line finding. Goldens regenerate in the same commit as the code that causes each change, reviewed.
- **D-15:** Fixtures: new `tests/fixture_builder.rs` helper writes `class/net/<if>` trees linked to a USB interface dir; scenarios cover 2.5G-on-480, 1G-on-5G (no verdict), down interface (-1), wireless, PCIe NIC, and a hub-limited case. Real USB-Ethernet behavior is pending human UAT.
- **D-16:** README and CHANGELOG `[Unreleased]` get small additive entries (feature, wire keys, staleness note); AGENTS.md Key files table gains `src/net.rs`, `src/sysfs/net.rs`.

### Claude's Discretion
- Exact summary and detail wording, internal type names, mode-bit table layout, and whether `adapter_max_mbps` is stored on `NetAdapter` or beside it.
- Whether the timer wake lives in the daemon closure or `WatchConfig`.

### Deferred Ideas (OUT OF SCOPE)
- Wi-Fi USB dongles and PCIe NIC verdicts: out of scope by roadmap.
- Per-interface throughput measurement (rx/tx byte rates): not requested.
- Reading ethtool via `ioctl` as a fallback: rejected (needs a socket and sometimes capabilities).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| NET-01 | `/sys/class/net` adapters (speed, duplex, carrier, operstate, statistics) join to their USB interface and parent `speed`; verdict `usbLinkLimits` from sysfs alone | "sysfs layout and join" (host survey + `is_bus_port_name` reuse), "Seam map" (summary field, `BuildContext` slice, `build_summaries_with`, producer, v6 section, output labels), Pitfalls 1-6, golden/fixture plan in Validation Architecture. Wire token is `usb_link_limits` (spec 4.47), not the camelCase in REQUIREMENTS. |
| NET-02 | Optional `ethtool` feature (genetlink `LINKMODES_GET`, no root) adds `belowAdapterMaximum`; skipped under `--sysfs-root`; the carrier-change staleness is handled by timer refresh or documented | "ethtool genetlink" (wire format from uapi headers, live unprivileged proof, link-mode table), "Crate choice: rustix `net`" (no new package, no `unsafe`, MSRV proven), "Detecting a non-real root" (`Sysfs` live flag), "Staleness" (daemon closure returns a 5 s `Instant`). Wire token `below_adapter_maximum`. |
</phase_requirements>

## Project Constraints (from AGENTS.md and the user's global instructions)

Project instructions live in `AGENTS.md` (no project `CLAUDE.md`). Directives the plan must honor [VERIFIED: AGENTS.md, read this session]:

- Rust 2021, MSRV 1.85; `#![warn(missing_docs)]`, `#![deny(unsafe_code)]` crate-wide (only `watch.rs` re-allows unsafe locally). `resolver = "3"`; check every `Cargo.lock` change with `cargo +1.85 build --locked --all-features`.
- All sysfs reads go through `crate::sysfs::reader`; never raw `std::fs` on `/sys` from outside that module. Missing paths return `None`/empty, never panic.
- Prefer `Option<T>`/`Result` over sentinels; `serde` derive for anything that may reach `--json`.
- "Adding a Devices6 section or verdict family" recipe: one `src/dbus/v6/<section>.rs` builder, one `SECTION_BUILDERS` line, one `FEATURES` name; every enum through an explicit `match` to its spec section 4 token (empty/absent publishes no key, unmapped publishes `unknown`); one producer fn + one `PRODUCERS` line + `verdict:<family>`; one `BuildContext` field filled in `sysfs/manager.rs`; one `DAEMON_SUBSYSTEMS` entry.
- Devices5 is frozen: never add to `DEVICES5_PROPERTY_KEYS`; never edit `tests/dbus_interface.rs` or a Devices5 doc comment.
- Any change to CLI text, CLI JSON or the model lands as a reviewed golden diff in the same commit as the code that causes it (`USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden`, review `git diff -- tests/golden`, rerun without the variable).
- New golden scenario: one `#[test]` fn in `tests/golden.rs` with a doc comment naming the real-world case, plus its name in `SCENARIOS`.
- Release gate (run before the phase closes): `cargo fmt --all --check`; `cargo clippy --all-targets -- -D warnings`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test`; `cargo test --no-default-features`; `cargo test --no-default-features --features dbus`; both `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`; `cargo +1.85 build --locked --all-features`. Run `scripts/dbus-smoke.sh` after any change to `src/dbus/` or `src/bin/usbeehived.rs`.
- Capture privacy: the capture walker is a whitelist; network addresses must never enter a capture.
- User globals: US spelling; conventional commits, path-scoped `git commit -- <paths>`, never `git add -A`; never size work with human-pace estimates; fix bugs found along the way; respect env vars over hardcoded paths; end with a clean `git status`.

## Summary

Every seam this phase needs already exists, and each edit to a shared file is one to five lines. The one structural choice the plan must make early is **where the adapter lives**: put it on `DeviceSummary` as `pub network: Option<NetAdapter>` (serde `skip_serializing_if = "Option::is_none"`), filled from a `BuildContext` slice inside `from_usb_device_in`. Then the Devices6 section builder, the verdict producer and the CLI renderer all read it from the summary. `dbus::v6::entries()` builds its own `BuildContext` with topology only, so a builder that read the net list from the context would see nothing on the wire. Storing the adapter on the summary also keeps every existing `model.json` golden byte-identical.

For NET-02, use **`rustix` with its `net` feature** for the generic netlink socket. `rustix` 1.1.4 is already in `Cargo.lock` (through zbus/async-io), so the lock diff is one dependency edge and no new package. It needs no `unsafe` in usbeehive code, and on a copy of this repo `cargo +1.85 build --locked --all-features` passes with it. A spike built with `#![deny(unsafe_code)]` sent `ETHTOOL_MSG_LINKMODES_GET` as uid 1000 with `CapEff: 0` and got the supported and advertised bitsets for `enp38s0`. Unsupported devices return `EOPNOTSUPP` (`wlo1`, `lo`) and an unknown name returns `ENODEV`, so the read is unprivileged and every failure mode is an errno that maps to "absent". Hand-encode the messages (about 150 lines of pure encode/decode plus a 40-line socket shell). `neli` pulls proc-macro trees with an undeclared MSRV, and the rust-netlink `ethtool` crate is async/tokio only.

The probe must be gated on a **live-root flag on `Sysfs`** (`Sysfs::linux()` sets it, `with_root`/`try_with_root` clear it). That flag is the only reliable way to tell `--sysfs-root`, captures and fixtures apart from `/sys`, and it keeps goldens identical with and without `--features ethtool`. Staleness is cheap to handle: the daemon's `run_loop_with` closure already returns `Option<Instant>`, so returning `Some(now + 5 s)` while the snapshot holds a USB adapter is a two-line change.

**Primary recommendation:** Model on `DeviceSummary.network`, join in `sysfs/net.rs` by `device` link basename (`<bus_port>:<c>.<i>`) plus `device/subsystem` == `usb`, producer in `verdict.rs` reading only the summary, `rustix`-based genetlink shell behind `ethtool = ["dep:rustix", "sysfs"]`, probe gated on `Sysfs::is_live()`, daemon timer from the existing closure.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Read `/sys/class/net/<if>` facts and qualify USB Ethernet | sysfs backend (`src/sysfs/net.rs`) | `reader` helpers | All `/sys` reads go through `reader`; qualification (type, wireless, subsystem) is a reader concern |
| ethtool `LINKMODES_GET` socket I/O | sysfs backend, `#[cfg(feature = "ethtool")]` shell | pure parser in `src/net.rs` (or `src/ethtool.rs`) | Only the live backend may touch the host; decode stays pure and testable on bytes |
| Join adapter to USB device | sysfs backend (filter + `usb_bus_port` key) | summary builder (`from_usb_device_in` picks by bus_port) | Cross-device facts flow through `BuildContext` (D-03) |
| Adapter facts as data | pure model (`src/net.rs`, `DeviceSummary.network`) | — | Always-built layer; no I/O |
| `network` verdict | pure model (`src/verdict.rs` producer) | — | Families derive from typed summary fields on demand |
| Devices6 `network` section | D-Bus layer (`src/dbus/v6/network.rs`) | — | Token mapping is wire-only |
| CLI facts and finding | CLI (`src/output.rs`) | — | English prose is owned by the renderer |
| Staleness refresh | daemon (`src/bin/usbeehived.rs` closure) | `watch.rs` timer (unchanged) | The loop already accepts a requested wake |

## Seam Map (exact hook points, read this session)

### 1. `src/summary/mod.rs`: add the typed field

`DeviceSummary` (lines 176-241) has no `Default` and is built by struct literal in exactly two places: `src/summary/usb.rs:584-611` and `src/summary/typec.rs:68` (`grep "DeviceSummary {$"` this session). Its last fields are [VERIFIED: src/summary/mod.rs:230-240]:

```rust
    #[serde(default)]
    pub data_rate: Option<crate::bos::DataRateAssessment>,

    /// Original USB device, if this summary describes one.
    pub usb_device: Option<UsbDevice>,
    /// Original Type-C port, if this summary describes one.
    pub typec_port: Option<TypeCPort>,
    /// Companion PD port for `typec_port`.
    pub power_delivery: Option<PowerDeliveryPort>,
    /// Decoded cable info attached to `typec_port`.
    pub cable: Option<CableInfo>,
```

`data_rate` serializes as `"data_rate": null` in every `model.json` golden (seen in `tests/golden/usb_behind_hub.model.json:70`). Add `pub network: Option<crate::net::NetAdapter>` with `#[serde(skip_serializing_if = "Option::is_none")]` so existing `model.json` goldens do not change. Set `network: None` in `typec.rs:68` and the computed value in `usb.rs:584`.

### 2. `src/summary/context.rs`: one field

[VERIFIED: src/summary/context.rs:21-27]
```rust
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct BuildContext<'a> {
    /// Index over the whole snapshot. `None` builds without any
    /// cross-device facts (no hub depth, for one).
    pub topology: Option<&'a Topology<'a>>,
}
```
Add `pub net_adapters: &'a [crate::net::NetAdapter]`. `&[T]` is `Default` (empty) and `Copy`, so the derives keep working and `BuildContext::default()` stays a one-liner. Add a `with_net_adapters(self, net)` builder method in the `with_topology` style. A slice with linear lookup is enough: a host has a handful of adapters at most.

### 3. `src/summary/usb.rs` `from_usb_device_in`: one call

The function has `dev: &UsbDevice` and `ctx: &BuildContext<'_>` (line 337). The data-rate attribution is the model to copy [VERIFIED: src/summary/usb.rs:435-438]:
```rust
        let mut data_rate = dev.data_rate();
        if let (Some(a), Some(topo)) = (data_rate.as_mut(), ctx.topology) {
            crate::bos::attribute(a, dev, topo);
        }
```
Add: pick the adapter whose `usb_bus_port == dev.bus_port` from `ctx.net_adapters` (see Pitfall 6 for more than one), push the `net.*` CLI properties, and store it in the literal's `network:` field.

### 4. `src/sysfs/manager.rs`: snapshot read and context fill (hot spot)

[VERIFIED: src/sysfs/manager.rs:410-424]
```rust
    pub fn refresh(&mut self) {
        let usb_devices = self.sysfs.usb_devices();
        let typec_ports = self.sysfs.typec_ports();
        let pd_ports = self.sysfs.pd_ports();
        let thunderbolt_routers = self.sysfs.thunderbolt_routers();
        let summaries =
            build_summaries(&usb_devices, &typec_ports, &pd_ports, &thunderbolt_routers);
        self.snapshot = Snapshot {
            usb_devices,
            typec_ports,
            pd_ports,
            thunderbolt_routers,
            summaries,
        };
    }
```
and [VERIFIED: src/sysfs/manager.rs:468-477]:
```rust
pub fn build_summaries(
    usb: &[UsbDevice],
    ports: &[TypeCPort],
    pd: &[PowerDeliveryPort],
    tb: &[ThunderboltRouter],
) -> Vec<DeviceSummary> {
    // Pass 1: index the whole snapshot once. Pass 2: build every summary
    // from its raw struct plus this shared, read-only context.
    let topo = Topology::build(usb, ports, pd, tb);
    let ctx = BuildContext::with_topology(&topo);
```
`build_summaries` is public API (`src/lib.rs:86`) with about 30 test call sites, all in `manager.rs`. **Do not change its signature.** Add `pub fn build_summaries_with_net(usb, ports, pd, tb, net: &[NetAdapter])` that does the work, and make `build_summaries` call it with `&[]`. Add `pub net_adapters: Vec<NetAdapter>` to `Snapshot`, which derives `Default`; existing literals use `..Default::default()`, checked at lines 682-689. `refresh` gains one line, `let net_adapters = self.sysfs.usb_net_adapters();`, and the probe stays inside that call. This keeps the hot-spot diff to about six lines (03-10 merge note).

### 5. `src/verdict.rs`: producer

[VERIFIED: src/verdict.rs:41-42 and :390]
```rust
    /// USB network adapter throughput. No producer yet: Phase 6 adds it.
    Network,
```
```rust
const PRODUCERS: &[fn(&DeviceSummary) -> Option<VerdictRef>] = &[charging, data_rate, hub_power];
```
Add `network` to `PRODUCERS` and rewrite the doc line, for example "USB network adapter throughput against the USB link (and, with `ethtool`, the adapter's own maximum)". The producer reads only `s.network`, `s.usb_device` (`speed`) and `s.data_rate` (`culprit`, `limiting_hub_id`). Use the existing `known_uint` helper (lines 411-417) for facts. `verdicts()` sorts by `Family::index`, so no ordering work is needed. **Tests in this module reject remedy words** [VERIFIED: src/verdict.rs:553]:
```rust
    const REMEDY_WORDS: [&str; 5] = ["move ", "try ", "use a", "replace", "plug "];
```
"use a" also matches inside "because a" (see Pitfall 8).

### 6. `src/dbus/v6.rs`: registry, features and their exact-equality tests

[VERIFIED: src/dbus/v6.rs:114-123]
```rust
pub(crate) const SECTION_BUILDERS: &[SectionBuilder] = &[
    identity::identity,
    link::link,
    topology::topology,
    power::power,
    typec::typec,
    cable::cable,
    trust::trust,
    kernel::kernel,
];
```
[VERIFIED: src/dbus/v6.rs:130-143]
```rust
pub const FEATURES: &[&str] = &[
    "identity",
    "link",
    "topology",
    "power",
    "typec",
    "cable",
    "trust",
    "kernel",
    "verdicts",
    "verdict:charging",
    "verdict:data_rate",
    "verdict:hub_power",
];
```
Two exact-equality tests must change together: the unit test `features_list_the_phase_3_sections_and_families` (src/dbus/v6.rs:435-454, which also asserts `SECTION_BUILDERS.len(), 8`), and `tests/dbus_v6_interface.rs:1091-1108` (`let features = usbeehive::dbus::v6::FEATURES; assert_eq!(features, [ ... "verdict:hub_power", ])`). `FEATURES` is a `const` and the property is `emits_changed_signal = "const"`, so "usable" can only mean "built with the feature". Use a `#[cfg]` attribute on an array element; it works on 1.85 [VERIFIED: rustc +1.85 probe this session printed `["a", "b"]` without the cfg and `["a", "ethtool", "b"]` with `--cfg 'feature="ethtool"'`]:
```rust
    "network",            // section, always (sysfs-populated)
    ...
    "verdict:network",
    #[cfg(feature = "ethtool")]
    "ethtool",            // capability name, spec 2.3
```
Both tests then build their expected list with `if cfg!(feature = "ethtool") { v.push("ethtool") }`. Recommended placement: section order of spec 2.2, which puts `network` after `trust` and before `kernel`, and family order of table 4.41, which puts `verdict:network` after `verdict:data_rate`. Phases 4, 5 and 7 edit the same lists, so rebase them at merge time (03-10 note). `entries()` (lines 205-227) builds `BuildContext::with_topology(&topo)` from snapshot lists only. That is why the section builder must read `s.network`, not the context.

### 7. `src/dbus/v6/network.rs`: new section file

Shape as `kernel.rs`: `pub(super) fn network(s: &DeviceSummary, _ctx: &BuildContext<'_>) -> Option<(&'static str, SectionMap)>` returning `None` when `s.network` is `None`, using `put(&mut map, key, value)`. The token fns follow the Phase 3 rule recorded in 03-10-SUMMARY: empty or kernel-`unknown` input gives `None` (no key), any other unmapped value gives `Some("unknown")`.

### 8. `src/output.rs`: labels, finding, JSON, tree

The label table is `property_label` (lines 58-108; unknown keys fall through to the raw key), with `property_flag_label` for flags (116-148). Text `--list` renders `dev.properties` in order (line 251), then the charging line. `--json` (`device_json`, 515-728) emits `properties` as `[key, value]` pairs plus typed objects such as `dataRate`. The default tree (`print_tree`/`print_branch`, 310-435) walks `mgr.usb_devices()` (raw `UsbDevice`s) and prints names only.

Recommended rendering, consistent with how data rate is shown today:
- Properties pushed in `from_usb_device_in`: `net.ifname`, `net.speed_mbps`, `net.duplex`, `net.carrier`, `net.operstate`, `net.rx_errors`, `net.tx_errors`, `net.adapter_max_mbps`, each present only when known. One label each in `property_label`. Devices5 drops them through its allowlist [VERIFIED: src/dbus/v5.rs:277 filters on `DEVICES5_PROPERTY_KEYS.contains`].
- The finding in `--list`: after the properties, render `dev.verdicts()` filtered to `Family::Network` as one line (summary, plus detail on a dim second line, like charging).
- `--json`: a `network` object (camelCase keys, plus `verdict: {code, summary, detail}` when present), inserted only when `dev.network.is_some()`, mirroring `dataRate`.
- Tree: pass a `bus_port -> &NetAdapter` lookup (from `mgr.snapshot().net_adapters` or the summaries) into `print_root`/`print_branch` and append a dim hint such as `(enx… 2.5 Gbps, USB link limits)`. Only net scenarios' `tree.txt` goldens change.

### 9. `tests/fixture_builder.rs`: new helper

The existing helpers write `bus/usb/devices/<bp>/<bp>:1.<n>/` interface dirs (lines 112-133) and use absolute symlinks for `driver` and `port`. Add `write_usb_netdev(root, ifname, bus_port, iface_dir, attrs)` that:
- creates `class/net/<ifname>/` as a real directory with `type`, optional `speed`, `duplex`, `carrier`, `operstate`, `statistics/rx_errors`, `statistics/tx_errors` (an omitted file means unreadable);
- symlinks `class/net/<ifname>/device` to `<root>/bus/usb/devices/<bp>/<iface_dir>`;
- symlinks `<iface_dir>/subsystem` to `<root>/bus/usb` (dangling is fine, the reader only reads the link text);
- and has variants for wireless (adds a `wireless/` dir), PCIe (`device` points to a `devices/pci0000:00/0000:26:00.0` dir whose `subsystem` points to `bus/pci`) and virtual (no `device` link).

### 10. `src/sysfs/capture.rs`: whitelist

[VERIFIED: src/sysfs/capture.rs:96-102]
```rust
const TREES: &[(&str, Kind)] = &[
    ("bus/usb/devices", Kind::Usb),
    ("class/typec", Kind::TypeC),
    ("class/usb_power_delivery", Kind::Pd),
    ("class/power_supply", Kind::PowerSupply),
    ("bus/thunderbolt/devices", Kind::Thunderbolt),
];
```
The module's stated rule is to "copy exactly the attributes and links the enumerators in this module read", and its privacy note says "network addresses ... never enter a capture". Once `sysfs/net.rs` reads `class/net`, a capture without it replays with no `network` section. See the Open Questions for the recommended shape (USB-backed netdevs only, attribute whitelist, `enx<MAC>` names redacted, interface `subsystem` link added).

### 11. `src/bin/usbeehived.rs` and `src/watch.rs`: staleness

[VERIFIED: src/bin/usbeehived.rs:49] `const DAEMON_SUBSYSTEMS: &[&str] = &["usb", "typec"];` gains `"net"`. The closure ends in `Ok(None)` (line 188). [VERIFIED: src/watch.rs:389-391]
```rust
pub fn run_loop_with<F>(config: WatchConfig, mut on_refresh: F) -> io::Result<()>
where
    F: FnMut(RefreshReason) -> io::Result<Option<Instant>>,
```
`emit::refresh_and_send<R>` already returns the plan closure's `R` (`src/dbus/emit.rs:482-486`). Change the daemon's `(signals, ())` to `(signals, has_usb_net)`, where `has_usb_net = !state.manager.snapshot().net_adapters.is_empty()`, and return `Ok(has_usb_net.then(|| Instant::now() + NET_REFRESH))` with `const NET_REFRESH: Duration = Duration::from_secs(5)`. No `watch.rs` change is needed. The initial call's return value is honored (`timing.set_timer(on_refresh(RefreshReason::Initial)?)`, line 399), so the timer starts at daemon start when an adapter is present. That makes the full-wiring option of D-13 small enough that the README fallback is not needed for the daemon.

CLI `--watch` uses `run_loop` (usb and typec, no timer; `src/main.rs:153`). Either document the staleness in the README, or switch it to `run_loop_with` with `net` added and the same timer predicate. If you switch, note Pitfall 9: the screen is cleared only for `Hotplug` and `Initial`, so a `Timer` render would append below the previous frame.

## Standard Stack

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| `rustix` (features `std`, `net`; `default-features = false`; optional) | 1.1.4 (already locked) | `socket_with(AddressFamily::NETLINK, SocketType::RAW, SocketFlags::CLOEXEC, Some(netlink::GENERIC))`, `bind(&fd, &SocketAddrNetlink::new(0, 0))`, `send`, `recv`, `sockopt::set_socket_timeout(&fd, Timeout::Recv, Some(d))` | Safe API, so no `unsafe` in usbeehive; `rust-version = "1.63"` [VERIFIED: ~/.cargo registry rustix-1.1.4/Cargo.toml:14]; already in the lock through zbus/async-io/polling [VERIFIED: `cargo tree -i rustix --all-features`] |

Existing, unchanged: `serde` (model), `zbus` (v6 section), `udev` (the `net` subsystem in the watcher), `libc` (watch only).

**Cargo.toml (recommended):**
```toml
rustix = { version = "1", default-features = false, features = ["std", "net"], optional = true }

[features]
# `ethtool` adds the adapter's best supported link mode (generic netlink
# ETHTOOL_MSG_LINKMODES_GET, no root) and the `below_adapter_maximum` verdict.
ethtool = ["dep:rustix", "sysfs"]
```
Proven on a copy of this repo [VERIFIED: scratchpad lockspike]: `cargo +1.85 build --offline --no-default-features --features cli,sysfs,ethtool` succeeds and the `Cargo.lock` diff is exactly one added line (`"rustix",` in the `usbeehive` package's dependency list), with no new packages. `cargo +1.85 build --offline --locked --all-features` then succeeds.

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| `rustix` net | hand-rolled `libc` socket/bind/recv | Needs a local `#[allow(unsafe_code)]` module like `watch.rs`; `libc` is already optional. No advantage over rustix, which wraps the same syscalls safely |
| `rustix` net | `neli` 0.7.5 | Sync API exists, but it pulls `derive_builder`, `getset`, `neli-proc-macros`, `parking_lot`, `byteorder`, `log` [VERIFIED: `cargo info neli --verbose`]; `rust-version: unknown`. New proc-macro trees on a resolver-3, 1.85 lock is exactly the drift AGENTS.md warns about |
| `rustix` net | `ethtool` 0.4.0 (rust-netlink) | Default feature `tokio_socket`; async only (tokio or async-std) [VERIFIED: `cargo info ethtool`]. Violates "sync only, no tokio" |
| `rustix` net | `netlink-sys` + `netlink-packet-generic` 1.0.0-rc2 | Pre-release versions; several new crates; still needs a hand-written ethtool attribute layer |
| compact bitsets + bit table | verbose bitsets (parse leading digits of mode names) | Table-free and future-proof, but D-10 locks "a table of mode bits to Mbps" and name parsing is a heuristic |

## Package Legitimacy Audit

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| rustix | crates.io | 5 yrs (first published 2021-10-29) | 33.6M/wk | github.com/bytecodealliance/rustix | [OK] | Approved; already in `Cargo.lock` at 1.1.4 |

Seam output this session: `{"name":"rustix","verdict":"OK","signals":{"exists":true,"publishedAt":"2021-10-29T10:44:45.767768Z","weeklyDownloads":33621245,"repoUrl":"https://github.com/bytecodealliance/rustix","deprecated":false,"postinstall":null,"ecosystem":"crates"},"reasons":[]}`. Crates have no postinstall hooks; `rustix` has a `build.rs` that only probes cfgs.

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none
(neli, ethtool and netlink-* were evaluated and rejected; they are not recommended, so they get no audit row.)

## Architecture Patterns

### System Architecture Diagram

```
 udev uevent (usb|typec|net add/remove/move)  ──┐
 daemon timer wake (5 s, only while a USB NIC) ──┼──> DeviceManager::refresh()
 CLI one-shot / --watch                        ──┘           │
                                                            ▼
      Sysfs::usb_devices / typec / pd / thunderbolt   Sysfs::usb_net_adapters()
                                                            │
             /sys/class/net/<if> ── type==1? ── wireless/ or phy80211? ──yes──> skip
                                       │no                 │no
                                       ▼                   ▼
                          read_link(<if>/device) basename "<bp>:<c>.<i>"?  ──no──> skip (virtual, PCIe)
                          resolve_link(<if>/device/subsystem) == "usb"?   ──no──> skip (pci, thunderbolt)
                                       │yes
                                       ▼
                 NetAdapter{ifname, usb_bus_port, speed, duplex, carrier, operstate, rx/tx errors}
                                       │
                 Sysfs::is_live() && cfg(ethtool)? ──no──> adapter_max_mbps = None
                                       │yes
                                       ▼
                 genetlink: CTRL_CMD_GETFAMILY("ethtool") -> family id
                            ETHTOOL_MSG_LINKMODES_GET(dev name, COMPACT_BITSETS)
                            any errno / timeout / parse failure -> None
                            OURS.MASK bits -> table -> max Mbps
                                       │
                                       ▼
 build_summaries_with_net(usb, ports, pd, tb, net) -> BuildContext{topology, net_adapters}
                                       │
           from_usb_device_in: pick adapter by bus_port -> DeviceSummary.network + net.* properties
                                       │
            ┌──────────────────────────┼─────────────────────────────┐
            ▼                          ▼                             ▼
 verdict.rs network producer   dbus/v6/network.rs section     output.rs labels / finding / JSON / tree
 (usb_link_limits wins over    (tokens 4.33, 4.34;             (CLI only; Devices5 allowlist
  below_adapter_maximum)        absent -> no key)               drops net.* keys)
            │
            ▼
 Snapshot::diff -> VerdictChanged (generic channel; no diff edit needed)
```

### Recommended Project Structure
```
src/
├── net.rs                 # NetAdapter model, link-mode table, pure ethtool encode/decode (always built)
├── sysfs/net.rs           # Sysfs::usb_net_adapters(): class/net walk, USB qualification, probe call
├── sysfs/ethtool.rs       # #[cfg(feature = "ethtool")] socket shell (rustix), ~40 lines
├── dbus/v6/network.rs     # Devices6 `network` section + duplex/operstate token fns
tests/
├── net_adapters.rs        # #![cfg(feature = "sysfs")] fixture join tests (or extend usb_enumeration.rs)
└── golden/net_*.{tree.txt,list.txt,json,model.json}
```
Keep the encoder and parser in `src/net.rs`, or in a separate always-built `src/ethtool.rs`, rather than behind the feature. Then plain `cargo test` covers the parser on byte fixtures, and only the syscall shell needs `--features ethtool`.

### Pattern 1: qualification and join by link text (no canonicalize)
**What:** For each entry of `class/net` (a symlink on real sysfs, a directory in fixtures; use `reader::subdirs`, which follows links through `is_dir`), read `type` with `reader::read_int`, which must equal 1. Skip it if `<if>/wireless` exists (`reader::path_exists`) or `<if>/phy80211` is a link. Take `reader::read_link(<if>/device)` and its basename via `link_target_name`. Split the basename at `:`; the left part must pass `is_bus_port_name` (already `pub(super)` in `src/sysfs/typec.rs:188`) and the right part must be `<digits>.<digits>`. `reader::resolve_link(<if>/device/subsystem)` must be `Some("usb")`.
**Why link text:** `reader::resolve_link` never follows the final link [VERIFIED: src/sysfs/reader.rs:226-236, "the link is never followed or canonicalized"], and the kernel resolves the intermediate `device` link during path lookup. This works the same on `/sys`, captures and fixtures.
**Host evidence (this session, dev box):**
```
enp38s0 type=1 dev=../../../0000:26:00.0 subsys=../../../../../../bus/pci speed=-1 duplex=unknown carrier=0 oper=down
wlo1    type=1 dev=../../../0000:28:00.0 subsys=../../../../../../bus/pci speed=EINVAL duplex=EINVAL carrier=1 oper=up wireless=y phy=../../ieee80211/phy0
lo      type=772 no device link, speed=EINVAL
br-*, docker0, veth*: type=1, no device link
```
So `speed` can be `-1` with link down and admin up (no `speed_mbps`), and `duplex` reads the literal `unknown` (no key). `speed`, `duplex` and `carrier` return EINVAL on an admin-down device and on wireless; `read_attr` yields `None` for an error. Virtual interfaces have no `device` link.

### Pattern 2: pure genetlink encode/decode, thin socket shell
```rust
// Source: /usr/include/linux/{netlink.h,genetlink.h,ethtool_netlink_generated.h} (linux-libc-dev 7.0.0-44)
// Request: nlmsghdr{len, type=family_id, flags=NLM_F_REQUEST, seq, pid=0}
//        + genlmsghdr{cmd=ETHTOOL_MSG_LINKMODES_GET(4), version=1, reserved=0}
//        + nla(ETHTOOL_A_LINKMODES_HEADER(1) | NLA_F_NESTED,
//              nla(ETHTOOL_A_HEADER_DEV_NAME(2), b"<ifname>\0")
//              nla(ETHTOOL_A_HEADER_FLAGS(3), ETHTOOL_FLAG_COMPACT_BITSETS(1) as u32))
// Reply:   nlmsghdr{type=family_id} + genlmsghdr{cmd=ETHTOOL_MSG_LINKMODES_GET_REPLY(4)}
//        + nla(HEADER|NESTED) nla(AUTONEG(2), u8)
//        + nla(OURS(3)|NESTED: SIZE(2) u32, VALUE(4) u32[] advertised, MASK(5) u32[] supported)
//        + nla(SPEED(5), u32; 0xffffffff = unknown) nla(DUPLEX(6), u8) ...
// Error:   nlmsghdr{type=NLMSG_ERROR(2)} + i32 -errno (EOPNOTSUPP -95, ENODEV -19)
pub fn encode_family_request(seq: u32) -> Vec<u8>;
pub fn encode_linkmodes_request(family: u16, seq: u32, ifname: &str) -> Option<Vec<u8>>; // None if ifname empty or > 15 bytes
pub fn parse_family_id(reply: &[u8], seq: u32) -> Option<u16>;
pub fn parse_supported_max_mbps(reply: &[u8], family: u16, seq: u32) -> Option<u32>;
pub fn link_mode_mbps(bit: u32) -> Option<u32>;
```
All multi-byte netlink fields are host byte order (`to_ne_bytes`/`from_ne_bytes`). Attribute type must be masked with `!(NLA_F_NESTED | NLA_F_NET_BYTEORDER)`, that is `& 0x3fff`, because replies set `NLA_F_NESTED` (0x8000) on `HEADER` and `OURS` (seen in the live reply below). Attributes are 4-byte aligned (`NLA_ALIGNTO 4U`, `NLMSG_ALIGNTO 4U`).

### Pattern 3: verdict producer (sketch)
```rust
// Source: pattern of hub_power()/data_rate() in src/verdict.rs
fn network(s: &DeviceSummary) -> Option<VerdictRef> {
    let n = s.network.as_ref()?;
    if n.carrier != Some(true) { return None; }
    let net = n.speed_mbps?;                       // None for -1 / unreadable
    let usb = s.usb_device.as_ref().map(|d| d.speed).filter(|&m| m > 0)?;
    if net > usb {
        let hub = s.data_rate.as_ref().filter(|a| a.culprit == Culprit::Hub);
        // culprit Hub + limiting_hub_id when `hub` is Some, else Unknown
        // facts: net_speed_mbps, usb_speed_mbps, [adapter_max_mbps], [limiting_hub_id]
        // summary: format!("Ethernet linked at {} over a {} USB link", rate_str(net), rate_str(usb))
    } else if let Some(max) = n.adapter_max_mbps.filter(|&m| net < m) {
        // below_adapter_maximum, notice, Unknown; facts net_speed_mbps, adapter_max_mbps
    } else { None }
}
```
`rate_str` is `pub(crate)` in `src/bos.rs:802` and prints `2.5 Gbps`, `480 Mbps`, `1 Gbps`. The D-07 example text "2500 Mbps" is discretionary wording; using `rate_str` matches the data-rate prose.

### Anti-Patterns to Avoid
- **Reading the net list from `BuildContext` in the v6 section builder:** `entries()` rebuilds its own context with topology only, so the section would always be empty on the wire.
- **Changing `build_summaries`' signature:** public API with about 30 test callers in the Phase 4/5/7 hot spot. Add `build_summaries_with_net` instead.
- **`canonicalize`-based join:** it fails on dangling fixture links and diverges between `/sys` and captures. Use link text plus `subsystem`.
- **Treating `adapter_max_mbps` absent as 0:** facts the daemon could not read are left out (verdict.rs module docs, spec 7.1).
- **Putting `net.*` keys in `FINGERPRINTED_PROPERTY_KEYS`:** that set also drives the Devices5 `changed` signal. See Open Question 2.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Netlink socket syscalls | `libc::socket/bind/recv` with `unsafe` | `rustix::net` (`socket_with`, `bind`, `send`, `recv`, `sockopt::set_socket_timeout`) | Safe wrappers; already locked; keeps `#![deny(unsafe_code)]` intact |
| Receive timeout | a poll loop or a watchdog thread | `SO_RCVTIMEO` via `set_socket_timeout(&fd, Timeout::Recv, Some(200ms))` | Kernel-enforced bound; `recv` returns `EAGAIN`/`EWOULDBLOCK`, which maps to `None` |
| USB bus-port name check | a new parser or regex | `sysfs::typec::is_bus_port_name` (`pub(super)`) | Already tested; the codebase avoids regex |
| Rate prose | new formatting | `bos::rate_str` | Same wording as the `data_rate` family |
| Hub culprit | a new hub walk | `DataRateAssessment.culprit` / `.limiting_hub_id` set by `bos::attribute` | Spec 7.2 ties the network culprit to the entry's `data_rate` culprit |
| Verdict diff and signals | a network-specific diff | generic `Snapshot::diff` verdict channel | "Every family goes through here; a new family needs only a producer" (manager.rs:236-240) |

**Key insight:** this phase is mostly plumbing through finished seams. The only genuinely new code is the class/net reader and the about 200 lines of genetlink encode/decode, and both are pure enough to test on fixtures and bytes.

## Runtime State Inventory

Not a rename or migration phase. None — verified: the phase adds keys, a section, a verdict family and an optional feature; no stored data, service config, OS registration, secret or build artifact carries a name that changes.

## Common Pitfalls

### Pitfall 1: v6 section empty on the wire
**What goes wrong:** The section builder reads `ctx.net_adapters`; the CLI shows facts and Devices6 does not.
**Why:** `dbus::v6::entries()` constructs `BuildContext::with_topology(&topo)` only (v6.rs:205-213).
**How to avoid:** Store the adapter on `DeviceSummary.network` and read it in the builder. Add a `tests/dbus_v6_interface.rs` test on a net fixture asserting `section(e, "network")`.

### Pitfall 2: `model.json` golden churn
**What goes wrong:** Adding `network: Option<NetAdapter>` without `skip_serializing_if` adds `"network": null` to all 20 scenarios' `model.json`.
**How to avoid:** Use `#[serde(skip_serializing_if = "Option::is_none")]`. Then only the new net scenarios have `network` in `model.json`.

### Pitfall 3: netlink ACK and reply arrive as separate datagrams
**What goes wrong:** With `NLM_F_ACK`, the `CTRL_CMD_GETFAMILY` reply and its ACK are two datagrams. The next `recv` returns the stale ACK instead of the LINKMODES reply. The spike hit exactly this: the first run printed nothing for the reply, and the reply turned up as the trailing message.
**How to avoid:** Send without `NLM_F_ACK`. A GET reply is the answer, and errors still arrive as `NLMSG_ERROR`; verified live, no extra datagram arrives. Also check `nlmsg_seq` and skip non-matching messages within a bounded number of `recv` calls (for example 4).

### Pitfall 4: probe touches the host under fixtures
**What goes wrong:** Goldens differ between `cargo test` and `cargo test --features ethtool`, or between dev boxes.
**How to avoid:** Gate the probe on `Sysfs::is_live()`, set only by `Sysfs::linux()`. Add a test that `--features ethtool` goldens equal default goldens (the same golden suite run under both feature sets).

### Pitfall 5: genetlink attribute flags not masked
**What goes wrong:** The reply's `HEADER` and `OURS` types read as 0x8001 and 0x8003 and match nothing.
**How to avoid:** `ty & 0x3fff` (`NLA_TYPE_MASK`). The live reply below has `0180` (0x8001) and `0380` (0x8003) little-endian.

### Pitfall 6: more than one netdev on one USB device
**What goes wrong:** A dual-port adapter, or a phone exposing two functions, gives two adapters with the same `usb_bus_port`. The `network` section is a single `a{sv}`, so the second one is lost, or the choice flips between refreshes and causes spurious verdict transitions.
**How to avoid:** Pick deterministically: carrier up first, then the higher `speed_mbps`, then ifname order. Document it on the field. [ASSUMED: rare for USB Ethernet.]

### Pitfall 7: `below_adapter_maximum` blaming the wire when the local side capped advertising
**What goes wrong:** A driver or the user (`ethtool -s`) advertises less than the adapter supports, the link comes up at the advertised maximum, and the verdict names cable, switch and router. [ASSUMED: some USB NIC drivers may limit advertised modes on a USB 2.0 link; not verified.]
**How to avoid:** The parser already has `OURS.VALUE` (advertised). Recommended refinement, needing planner or user confirmation because it narrows D-11: fire `below_adapter_maximum` only when `net_speed_mbps < advertised_max_mbps`, while keeping `adapter_max_mbps` as the supported maximum (D-10). When advertised max < supported max and the link equals the advertised max, publish no verdict. `usb_link_limits` already wins whenever net > USB.

### Pitfall 8: the remedy-word test catches innocent prose
**What goes wrong:** `REMEDY_WORDS` contains `"use a"`, which also matches inside "because a cable…". `"try "` and `"plug "` catch "entry " and "unplug ".
**How to avoid:** Run `assert_remedy_free` on the new summaries and details in the verdict tests, and avoid "because a". Example detail: "The cable, the switch or router port, or the link partner can each hold an Ethernet link below the adapter's maximum".

### Pitfall 9: CLI `--watch` timer renders append to the screen
**What goes wrong:** If `run_watch` moves to `run_loop_with` with a timer, `Timer` reasons skip the clear-screen escape (main.rs:160 clears only for `Hotplug | Initial`).
**How to avoid:** Clear on `Timer` too, or keep `--watch` on `run_loop` and document the staleness in the README (D-13 allows this).

### Pitfall 10: `enx<MAC>` interface names
**What goes wrong:** systemd's predictable naming gives USB NICs names like `enx00e04c680001`, so the ifname embeds the MAC. On Devices6 that is acceptable: the session bus is per user and `/sys` is world-readable anyway. In a capture it breaks the "network addresses never enter a capture" promise.
**How to avoid:** If capture covers `class/net`, redact `enx` + 12 hex digits to a fixed placeholder (for example `enx000000000001`, numbered per capture) in both the `class/net` link name and the device-side `net/<name>` directory. Never copy `address`, `perm_addr`, `broadcast` or `uevent` (which carries `INTERFACE=`).

### Pitfall 11: `net` uevents from container churn
**What goes wrong:** Docker creates and destroys veth and bridge devices, so `net` add/remove uevents trigger daemon refreshes.
**How to avoid:** Nothing to add. The refresh is debounced, non-USB interfaces are filtered out, and the diff is empty, so nothing is signaled. Note it in the README staleness paragraph so nobody "fixes" it.

## Code Examples

### Live LINKMODES reply (byte fixture for parser tests)
Captured this session from the dev box's PCIe `enp38s0` (igb, link down), unprivileged; `fam = 23` (`0x17`), `seq = 2`:
```
8000000017000000020000006ab13700040100001800018008000100020000000c000200656e703338733000
050002000100000034000380080002007d00000014000400ef200000000000000000000000000000140005
00ef20000000000000000000000000000008000500ffffffff05000600ff00000005000a0000000000
```
Decoded by the spike: `OURS SIZE 125`, `VALUE` bits `[0,1,2,3,5,6,7,13]`, `MASK` bits `[0,1,2,3,5,6,7,13]`, which gives supported max **1000 Mbps** (bit 5, `1000baseT_Full`); `SPEED 0xffffffff` (-1, unknown with link down). The bytes contain the dev box's own ifname `enp38s0` (not sensitive). Use them verbatim as a parser fixture, plus synthesized variants for 2.5G (bit 47) and 5G (bit 48) adapters.

Error reply for `wlo1` (EOPNOTSUPP):
```
400000000200000002000000c3b13700a1ffffff2c000000170001000200000000000000040100001800018009000200776c6f31000000000800030001000000
```
(`NLMSG_ERROR`, error `0xffffffa1` = -95, then the echoed request.) `nosuchif` gave -19 (ENODEV); `lo` gave -95; `docker0` and `veth` gave empty `VALUE`/`MASK`, which has no speed bit, so the parser returns `None`.

### Link-mode bit to Mbps table
Bit indices [VERIFIED: /usr/include/linux/ethtool.h:1963-2100, `enum ethtool_link_mode_bit_indices`, linux-libc-dev 7.0.0-44]; speeds are the numeric prefix of each mode name. Excerpt, verbatim:
```
	ETHTOOL_LINK_MODE_10baseT_Half_BIT	= 0,
	ETHTOOL_LINK_MODE_10baseT_Full_BIT	= 1,
	ETHTOOL_LINK_MODE_100baseT_Half_BIT	= 2,
	ETHTOOL_LINK_MODE_100baseT_Full_BIT	= 3,
	ETHTOOL_LINK_MODE_1000baseT_Half_BIT	= 4,
	ETHTOOL_LINK_MODE_1000baseT_Full_BIT	= 5,
	ETHTOOL_LINK_MODE_Autoneg_BIT		= 6,
	ETHTOOL_LINK_MODE_10000baseT_Full_BIT	= 12,
	ETHTOOL_LINK_MODE_2500baseX_Full_BIT	= 15,
	ETHTOOL_LINK_MODE_10000baseR_FEC_BIT	= 20,
	ETHTOOL_LINK_MODE_2500baseT_Full_BIT	= 47,
	ETHTOOL_LINK_MODE_5000baseT_Full_BIT	= 48,
	ETHTOOL_LINK_MODE_FEC_NONE_BIT	= 49,
	ETHTOOL_LINK_MODE_1600000baseDR8_2_Full_BIT	 = 124,
	__ETHTOOL_LINK_MODE_MASK_NBITS
```
Full grouping, generated from that enum this session:

| Mbps | Bits |
|---|---|
| (no speed) | 6 7 8 9 10 11 13 14 16 49 50 51 74 (Autoneg, TP, AUI, MII, FIBRE, BNC, Pause, Asym_Pause, Backplane, FEC_NONE, FEC_RS, FEC_BASER, FEC_LLRS) |
| 10 | 0 1 92 99 100 101 102 |
| 100 | 2 3 67 90 91 |
| 1000 | 4 5 17 41 68 |
| 2500 | 15 47 |
| 5000 | 48 |
| 10000 | 12 18 19 20 42 43 44 45 46 |
| 20000 | 21 22 |
| 25000 | 31 32 33 |
| 40000 | 23 24 25 26 |
| 50000 | 34 35 40 52 53 54 55 56 |
| 56000 | 27 28 29 30 |
| 100000 | 36 37 38 39 57 58 59 60 61 75 76 77 78 79 |
| 200000 | 62 63 64 65 66 80 81 82 83 84 103 104 105 106 107 108 |
| 400000 | 69 70 71 72 73 85 86 87 88 89 109 110 111 112 113 114 |
| 800000 | 93 94 95 96 97 98 115 116 117 118 119 120 |
| 1600000 | 121 122 123 124 |

Bit 20 (`10000baseR_FEC`) carries `.speed = SPEED_10000` in the kernel's own `link_mode_params[]`, and the special bits use `.speed = SPEED_UNKNOWN` [CITED: github.com/torvalds/linux net/ethtool/common.c]. Bits above 124 (future kernels; this kernel reports `SIZE 125`) map to `None` and are never a panic. Every value fits in `u32`.

### Netlink constants (verbatim sources)
[VERIFIED: /usr/include/linux/netlink.h] `#define NETLINK_GENERIC 16`, `#define NLM_F_REQUEST 0x01`, `#define NLM_F_ACK 0x04`, `#define NLMSG_ERROR 0x2`, `#define NLMSG_DONE 0x3`, `#define NLMSG_MIN_TYPE 0x10`, `#define NLA_F_NESTED (1 << 15)`, `#define NLA_ALIGNTO 4U`, `#define NLMSG_ALIGNTO 4U`.
[VERIFIED: /usr/include/linux/genetlink.h] `struct genlmsghdr { __u8 cmd; __u8 version; __u16 reserved; };`, `#define GENL_ID_CTRL NLMSG_MIN_TYPE`, `enum { CTRL_CMD_UNSPEC, CTRL_CMD_NEWFAMILY, CTRL_CMD_DELFAMILY, CTRL_CMD_GETFAMILY, ...` (so `CTRL_CMD_GETFAMILY` = 3), `enum { CTRL_ATTR_UNSPEC, CTRL_ATTR_FAMILY_ID, CTRL_ATTR_FAMILY_NAME, ...` (1, 2).
[VERIFIED: /usr/include/linux/ethtool_netlink_generated.h] `#define ETHTOOL_GENL_NAME "ethtool"`, `#define ETHTOOL_GENL_VERSION 1`, `ETHTOOL_FLAG_COMPACT_BITSETS = 1,`, header enum `ETHTOOL_A_HEADER_UNSPEC, ETHTOOL_A_HEADER_DEV_INDEX, ETHTOOL_A_HEADER_DEV_NAME, ETHTOOL_A_HEADER_FLAGS, ETHTOOL_A_HEADER_PHY_INDEX` (0-4), bitset enum `ETHTOOL_A_BITSET_UNSPEC, ETHTOOL_A_BITSET_NOMASK, ETHTOOL_A_BITSET_SIZE, ETHTOOL_A_BITSET_BITS, ETHTOOL_A_BITSET_VALUE, ETHTOOL_A_BITSET_MASK` (0-5), linkmodes enum `ETHTOOL_A_LINKMODES_UNSPEC, ETHTOOL_A_LINKMODES_HEADER, ETHTOOL_A_LINKMODES_AUTONEG, ETHTOOL_A_LINKMODES_OURS, ETHTOOL_A_LINKMODES_PEER, ETHTOOL_A_LINKMODES_SPEED, ETHTOOL_A_LINKMODES_DUPLEX, ...` (0-6), `ETHTOOL_MSG_USER_NONE = 0, ETHTOOL_MSG_STRSET_GET = 1, ETHTOOL_MSG_LINKINFO_GET, ETHTOOL_MSG_LINKINFO_SET, ETHTOOL_MSG_LINKMODES_GET,` (= 4) and `ETHTOOL_MSG_KERNEL_NONE = 0, ETHTOOL_MSG_STRSET_GET_REPLY = 1, ETHTOOL_MSG_LINKINFO_GET_REPLY, ETHTOOL_MSG_LINKINFO_NTF, ETHTOOL_MSG_LINKMODES_GET_REPLY,` (= 4).

Semantics [CITED: docs.kernel.org/networking/ethtool-netlink.html]: "For 'ETHTOOL_A_LINKMODES_OURS', value represents advertised modes and mask represents supported modes."; "Most 'get' type requests are allowed for anyone but there are exceptions." and "All 'set' and 'action' type requests require admin privileges (`CAP_NET_ADMIN` in the namespace)."; compact form: "'ETHTOOL_A_BITSET_SIZE' and 'ETHTOOL_A_BITSET_VALUE' are mandatory", "Value and mask must have length at least 'ETHTOOL_A_BITSET_SIZE' bits rounded up to a multiple of 32 bits."

### Wire contract excerpts (spec, verbatim)
[VERIFIED: .planning/specs/DBUS-V6-DESIGN-SPEC.md:756-779]
```
### 4.33 Duplex (`network.duplex`)
Kernel `/sys/class/net/<if>/duplex` (NET-01). Kernel `unknown` omits the key.
| (kernel `full`) | `full` | Full duplex |
| (kernel `half`) | `half` | Half duplex |
| (other) | `unknown` | Unmappable |
### 4.34 Operstate (`network.operstate`)
Kernel `operstate` (RFC 2863 names, NET-01). Kernel `unknown` omits the key.
| (kernel `up`) | `up` | Operational |
| (kernel `down`) | `down` | Down |
| (kernel `dormant`) | `dormant` | Waiting for an external event |
| (kernel `lowerlayerdown`) | `lower_layer_down` | A lower layer is down |
| (kernel `notpresent`) | `not_present` | Hardware missing |
| (kernel `testing`) | `testing` | Test mode |
| (other) | `unknown` | Unmappable |
```
[VERIFIED: spec lines 1081-1088] keys and types: `network.ifname` `s`; `network.speed_mbps` `u` ("No carrier, or kernel reports `-1`"); `network.duplex` `s`; `network.carrier` `b` ("Interface down (kernel refuses the read)"); `network.operstate` `s`; `network.rx_errors_count` `u` ("count, saturating at 4294967295"); `network.tx_errors_count` `u`; `network.adapter_max_mbps` `u` ("Built without `ethtool`, under `--sysfs-root`, or the query failed").
[VERIFIED: spec lines 1475-1478]
```
| `usb_link_limits` | `notice` | the entry's `data_rate` culprit when it is `hub` (with `limiting_hub_id`), else `unknown` | `net_speed_mbps`, `usb_speed_mbps`, `adapter_max_mbps` | Phase 6 (NET-01, sysfs alone) | none |
| `below_adapter_maximum` | `notice` | `unknown` (the text names cable, switch and router together, NET-02) | `net_speed_mbps`, `adapter_max_mbps` | Phase 6 (NET-02, `ethtool` feature) | none |
```
Note: the spec lists `adapter_max_mbps` among the `usb_link_limits` facts, while D-07 omits it. Include it when known (absent facts are simply left out), and include `limiting_hub_id` when the culprit is `hub` (spec 7.1 facts table: `limiting_hub_id` serves `data_rate`, `data_link`, `network`).

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| `SIOCETHTOOL` ioctl (`ETHTOOL_GLINKSETTINGS`) | ethtool generic netlink (`ethtool` family) | kernel 5.6 | Unprivileged GET over netlink; the ioctl fallback is rejected (CONTEXT deferred) |
| Legacy 32-bit `SUPPORTED_*` masks | link-mode bitsets with `SIZE` bits (125 on this kernel) | kernel 4.6 / ongoing | The parser must accept any `SIZE` and ignore unknown high bits |
| `ethtool_netlink.h` hand-written enums | `ethtool_netlink_generated.h` (YNL-generated) | recent kernels | Values unchanged, file moved; this repo reads none of it at build time (constants inlined) |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | The kernel sends no uevent on carrier or speed change (only rtnetlink `RTM_NEWLINK`) | Staleness / D-13 | Low: the 5 s timer covers it either way |
| A2 | Some USB NIC drivers may cap advertised modes on a USB 2.0 link, so a strict D-11 rule could blame cable, switch or router wrongly | Pitfall 7 | Medium: wrong blame violates the project's core value; mitigated by the advertised-max refinement (needs a decision) |
| A3 | More than one netdev per USB device is rare for USB Ethernet | Pitfall 6 | Low: deterministic pick avoids flapping |
| A4 | All USB network drivers bind the netdev's `device` link to a USB *interface* (`<bp>:<c>.<i>`), never to the USB device directory | Pattern 1 | Medium: a driver linking to the device dir would get no `network` section; human UAT on real adapters confirms it (r8152, ax88179, cdc_ncm) |
| A5 | Unprivileged user-space peers cannot unicast into our generic-netlink socket; seq and source-pid checks are defense in depth | Security | Low |
| A6 | The kernel operstate strings are exactly the seven in table 4.34 (`unknown, notpresent, down, lowerlayerdown, testing, dormant, up`) | v6 token fn | Low: anything else publishes `unknown` |

## Open Questions

1. **Should `below_adapter_maximum` require `net_speed < advertised max`?**
   - What we know: the reply carries both advertised (`VALUE`) and supported (`MASK`); D-10 publishes supported.
   - What's unclear: whether real USB NIC drivers limit advertising (A2).
   - Recommendation: implement the advertised gate, since it never blames the wire for a local cap, and mark it `(inferred)` in the plan. Confirm during human UAT with a 2.5G adapter on a USB 2 port.
2. **Should a carrier or speed change reach Devices6 `DevicesChanged changed`?**
   - What we know: `state_fingerprint_with(s, include_verdict)` drives both the Devices5 `changed` (with verdict) and the Devices6 `state_changed` (without). `FINGERPRINTED_PROPERTY_KEYS` is shared (manager.rs:311-317). A speed or carrier change with no verdict change (for example 1G linking up on a 5 Gbps USB link) currently produces no Devices6 event, so a client holding `ListDevices` sees stale `network.carrier` until the next event.
   - Recommendation: fingerprint `net.carrier` and `net.speed_mbps` for Devices6 only. Turn the `include_verdict: bool` into a small enum or add a second flag, so Devices5 `DeviceChanged` does not start firing for keys it never publishes. Never fingerprint the error counters (heartbeat). If the planner prefers zero manager churn, leave it out and document it (spec 8.2 marks the `changed` scope as inferred).
3. **Capture of `class/net`?**
   - What we know: the capture rule is "copy what the enumerators read"; ifnames can embed the MAC.
   - Recommendation: add `("class/net", Kind::Net)` to `TREES`. Keep only USB-backed, non-wireless netdevs, copying only `type`, `speed`, `duplex`, `carrier`, `operstate`, `ifindex`, `statistics/rx_errors` and `statistics/tx_errors`, plus the `device` link. Add the USB interface's `subsystem` link in `usb_interface`, and redact `enx<12 hex>` names (Pitfall 10). If this grows too large, defer it with a README line ("captures omit network interfaces"). It is not part of NET-01 or NET-02.
4. **CI coverage of `--features ethtool`.**
   - What we know: the CI test matrix is `["", "--no-default-features"]`; clippy runs default features only; `msrv` and `docs` build all features.
   - Recommendation: add `cargo test --features ethtool` to the local phase gate. Adding `"--features ethtool"` to the CI matrix is a one-line YAML change the planner may include.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| rustc stable / cargo | build, tests | ✓ | 1.99.1 | — |
| rustc 1.85 toolchain | MSRV gate | ✓ | 1.85 installed (`rustup toolchain list`) | — |
| crates.io registry | rustix (already cached) | ✓ (online and in the local cache) | rustix 1.1.4 | `--offline` works |
| Kernel ethtool genetlink family | live probe | ✓ | family id 23 on kernel 7.0 | absent maps to `adapter_max_mbps` None |
| Kernel uapi headers | constants reference only (not a build dependency) | ✓ | linux-libc-dev 7.0.0-44 | — |
| USB Ethernet adapter on the dev box | real-hardware verdicts | ✗ | — | fixtures plus human UAT (D-15) |
| dbus-run-session / gdbus | `scripts/dbus-smoke.sh` | ✓ (Phase 3 ran it) | — | — |

**Missing dependencies with no fallback:** none blocking. Real-adapter behavior is human UAT by design.
**Missing dependencies with fallback:** USB NIC hardware, covered by fixtures; the negative check is that a host run shows no `network` section (only PCIe `enp38s0`, PCIe Wi-Fi `wlo1` and virtual interfaces are present).

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust built-in `#[test]` (cargo test), golden harness `tests/golden.rs` |
| Config file | none (Cargo features gate test files via `#![cfg(feature = ...)]`) |
| Quick run command | `cargo test --lib net verdict::tests dbus::v6` (add `--features dbus` for v6) / `cargo test --test golden` |
| Full suite command | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus && cargo test --features ethtool` |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| NET-01 | class/net qualification: USB iface joins; wireless, PCIe, virtual, `type` != 1 and no-`device` are skipped; missing files never panic | integration (fixture) | `cargo test --test net_adapters` | ❌ Wave 0 |
| NET-01 | value handling: speed -1 / unreadable → None; duplex `unknown` → None; carrier unreadable → None; counters saturate at u32::MAX | unit (`sysfs/net.rs` helpers) + fixture | `cargo test --lib sysfs::net` | ❌ |
| NET-01 | `usb_link_limits`: 2.5G on 480 fires; 1G on 480 fires; 100M on 480 and 1G on 5G do not; carrier down or unknown speed gives none; hub culprit with `limiting_hub_id` | unit | `cargo test --lib verdict::tests::network` | ❌ (new tests in existing module) |
| NET-01 | Devices6 `network` section keys and tokens (4.33, 4.34, unmapped → `unknown`, absent → no key); `FEATURES` exact lists; `verdicts.network` envelope | unit + integration | `cargo test --no-default-features --features dbus dbus::v6` and `--test dbus_v6_interface` | partial (exact-list tests exist, must be updated) |
| NET-01 | CLI tree, list, JSON and model goldens for net scenarios (2.5G-on-480, 1G-on-5G, down `-1`, wireless, PCIe, hub-limited) | golden | `cargo test --test golden` | ❌ new scenarios |
| NET-02 | genetlink encode is byte-exact; parser decodes the live fixture to 1000 Mbps, the error fixture to None, truncated or garbage bytes to None (no panic), unknown high bits are ignored | unit (byte fixtures) | `cargo test --lib net::ethtool` | ❌ |
| NET-02 | `below_adapter_maximum` fires only without `usb_link_limits`; facts present | unit | `cargo test --lib verdict::tests::network` | ❌ |
| NET-02 | probe skipped on a non-live root: goldens identical with `--features ethtool` | golden | `cargo test --features ethtool --test golden` | ❌ (gate line) |
| NET-02 | builds: `--no-default-features --features cli,sysfs` with and without `ethtool`; MSRV locked all-features | build | `cargo build --no-default-features --features cli,sysfs[,ethtool]`; `cargo +1.85 build --locked --all-features` | gate |
| NET-02 (SC3) | daemon requests a timer wake only while a USB adapter is present | unit (extract the predicate as a fn) + smoke | `cargo test --no-default-features --features dbus`; `scripts/dbus-smoke.sh` | ❌ |
| NET-02 live | unprivileged probe against a real interface | manual (dev box: `enp38s0` resolves 1000 Mbps; no USB NIC, so no section) | `cargo run --features ethtool -- --json` shows no `network`; optional ignored test | manual |

### Sampling Rate
- **Per task commit:** the targeted command for the touched module (above), plus `cargo test --test golden` whenever output may change.
- **Per plan:** the full suite command above.
- **Phase gate:** the AGENTS.md nine-command release gate plus `cargo test --features ethtool` and `scripts/dbus-smoke.sh`, all green before `/gsd-verify-work`.

### Wave 0 Gaps
- [ ] `tests/fixture_builder.rs`: `write_usb_netdev` (USB), wireless, PCIe and virtual variants (D-15)
- [ ] `tests/net_adapters.rs` (`#![cfg(feature = "sysfs")]`): join and qualification scenarios
- [ ] `src/net.rs` byte fixtures: the live reply and error hex above, plus synthesized 2.5G and 5G masks
- [ ] `tests/golden.rs`: new scenarios added to `SCENARIOS` (reuse `write_adapter_behind_usb2_hub` for the hub-limited case)
- [ ] Update the two exact `FEATURES` tests (`src/dbus/v6.rs:435-454`, `tests/dbus_v6_interface.rs:1091-1108`) cfg-aware for `ethtool`

## Security Domain

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | — |
| V3 Session Management | no | — |
| V4 Access Control | no (read-only, unprivileged GET; no SET op is ever sent) | Encode only `ETHTOOL_MSG_LINKMODES_GET` and `CTRL_CMD_GETFAMILY` |
| V5 Input Validation | yes | Bounds-checked netlink parser (lengths, alignment, nested type mask, seq match, a buffer cap with the truncated case returning None); sysfs values through `reader`; enums through explicit `match` tokens; CLI text escaped by `term()` |
| V6 Cryptography | no | — |
| V7 Errors and Logging | yes | Every netlink or sysfs failure becomes an absent value; no panic, no `unwrap` on untrusted bytes; no log line per refresh (the timer runs every 5 s) |
| V8 Data Protection | yes | Capture whitelist: never copy `address`, `perm_addr`, `broadcast` or `uevent`; redact `enx<MAC>` names |

### Known Threat Patterns for this stack

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Malformed or oversized netlink reply panics the daemon | DoS | Length checks before every slice; `nla_len < 4` or past the end stops parsing; fuzz-style unit tests on truncated and garbage bytes |
| Netlink receive blocks forever | DoS | `SO_RCVTIMEO` (about 200 ms), at most N `recv` calls per probe, probe only USB adapters |
| A spoofed reply from another socket | Spoofing | Match `nlmsg_seq`; optionally `recvfrom` and require the source `nl_pid == 0` (kernel) |
| MAC address leaks into a shared capture | Information disclosure | Whitelist plus `enx` name redaction (Pitfall 10) |
| Hostile ifname (user-renamed) in CLI output | Tampering (terminal) | Existing `term()` escaping; the Devices6 value is plain text like `headline` |
| Probe runs against a fixture or capture and leaks host facts into goldens | Information disclosure / integrity | `Sysfs::is_live()` gate (D-12) |

## Sources

### Primary (HIGH confidence)
- Repo source read this session: `src/verdict.rs`, `src/summary/{mod,usb,context}.rs`, `src/sysfs/{manager,reader,usb,capture}.rs`, `src/sysfs/typec.rs:184-202`, `src/dbus/v6.rs`, `src/dbus/v6/{kernel,topology,verdicts}.rs`, `src/dbus/emit.rs:482-504`, `src/dbus/state.rs`, `src/bin/usbeehived.rs`, `src/watch.rs:296-465`, `src/output.rs`, `src/main.rs`, `src/bos.rs:746-810`, `tests/fixture_builder.rs`, `tests/golden.rs`, `tests/dbus_v6_interface.rs`, `Cargo.toml`, `Cargo.lock`, `.github/workflows/ci.yml`, AGENTS.md, the 03-10 SUMMARY, DBUS-V6-DESIGN-SPEC sections 2.1, 2.2, 2.3, 4.33, 4.34, 4.41-4.47, 5, 7.1, 7.2 and 8.2
- `/usr/include/linux/{netlink.h,genetlink.h,ethtool.h,ethtool_netlink.h,ethtool_netlink_generated.h}` (linux-libc-dev 7.0.0-44)
- Live probe on kernel 7.0 as uid 1000 with `CapEff: 0` (spike in the session scratchpad, `#![deny(unsafe_code)]`, rustix 1.1.4, built with `cargo +1.85`)
- `rustix-1.1.4` source in the local cargo registry (`src/net/types.rs` netlink module, `src/net/sockopt.rs:420`, `Cargo.toml` features and rust-version)
- Lock-impact spike: a copy of HEAD with the `rustix` optional dependency; `cargo +1.85 build --offline --locked --all-features` passes; one-line lock diff

### Secondary (MEDIUM confidence)
- docs.kernel.org/networking/ethtool-netlink.html (privileges, OURS value/mask semantics, compact bitsets)
- github.com/torvalds/linux net/ethtool/common.c (`link_mode_params[]`: `10000baseR_FEC` is `SPEED_10000`, special modes are `SPEED_UNKNOWN`)
- `cargo info` for neli 0.7.5, ethtool 0.4.0, netlink-sys / netlink-packet-generic 1.0.0-rc2 (dependency footprint, async-only defaults)

### Tertiary (LOW confidence)
- A1-A6 in the Assumptions Log (training knowledge, not verified this session)

## Metadata

**Confidence breakdown:**
- Seams and file-touch plan: HIGH (every hook read in source with line numbers)
- Standard stack (rustix): HIGH (lock and MSRV proven by build; API proven by a working probe)
- Wire format and privilege: HIGH (uapi headers plus a live unprivileged round trip)
- Pitfalls: HIGH for 1-5 and 8-11 (observed or read in code), MEDIUM for 6-7 (driver behavior assumed)

**Research date:** 2026-12-07
**Valid until:** 2027-01-06 (stable kernel ABI; repo seams change when Phases 4, 5 or 7 merge first, so re-check `FEATURES`, `PRODUCERS`, `BuildContext` and `build_summaries` at merge)
