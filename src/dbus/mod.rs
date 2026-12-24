// `zbus`'s `#[interface]` macro generates trait-impl glue for every method
// without forwarding our doc comments to the synthesized `&self` shims, so
// `missing_docs` fires on lines we cannot annotate. Silence it for the
// module — the public surface is still documented above each method.
#![allow(missing_docs)]

//! Optional D-Bus interfaces for `usbeehive`.
//!
//! Compiled only when the `dbus` Cargo feature is enabled. The
//! `usbeehived` daemon serves two interfaces on one object path:
//!
//! - `org.usbeehive.Devices6` ([`Devices6Iface`], see [`v6`]): the current
//!   interface. Typed-core entries `(ssssssa{sv})` with named sections, a
//!   generic verdict envelope, `Generation`, `Features`, and the
//!   `DevicesChanged` / `VerdictChanged` signals. Contract:
//!   `.planning/specs/DBUS-V6-DESIGN-SPEC.md`.
//! - `org.usbeehive.Devices5` ([`DevicesIface`], documented below):
//!   **deprecated** in favor of Devices6 and **frozen**. Its introspection
//!   XML, its 54 property keys ([`DEVICES5_PROPERTY_KEYS`]) and its values
//!   stay as they are until a removal release is announced; new facts reach
//!   Devices6 only. The deprecation is documented here, in the README and in
//!   the CHANGELOG only: zbus cannot emit the
//!   `org.freedesktop.DBus.Deprecated` annotation (D-22), and a doc comment
//!   on a Devices5 member would change its pinned introspection XML.
//!
//! # Where things live
//!
//! | File | Holds |
//! |---|---|
//! | `mod.rs` | These docs, [`BUS_NAME`], [`OBJECT_PATH`], re-exports |
//! | `state.rs` | [`State`]: the shared `DeviceManager`, `Generation`, verdict `since_generation` bookkeeping |
//! | `v5.rs` | Devices5: [`DevicesIface`], the wire types ([`DeviceEntry`], [`PowerEntry`], [`PdoEntry`], [`DiagnosticEntry`]), the property allowlist and the introspection pin |
//! | `v6.rs` | Devices6: [`Devices6Iface`], [`v6::Entry`], the section registry (`SECTION_BUILDERS`), [`v6::FEATURES`] |
//! | `v6/<section>.rs` | One Devices6 section builder each: `identity`, `link`, `topology`, `power`, `typec`, `cable`, `trust`, `network`, `kernel`, `battery`, `display`, `sources`, plus `verdicts` |
//! | `emit.rs` | [`emit`]: pure signal planning for both interfaces ([`emit::plan_v5`], [`emit::plan_v6`]) and [`emit::send`] |
//! | `group.rs` | Pure grouping of changed entries under their topmost changed ancestor, for Devices6 `DevicesChanged` |
//!
//! The state is held behind an `Arc<Mutex<…>>` so the daemon's background
//! hot-plug thread (running [`crate::watch::run_loop_with`]) can refresh the
//! snapshot while D-Bus method calls keep reading. Signals are planned under
//! the lock and sent after it drops: the Devices5 plan first, then the
//! Devices6 plan.
//!
//! # Live events
//!
//! - **Grouping.** Devices6 `DevicesChanged` sends one event per group, not
//!   per entry: `group.rs` folds every entry that changed in one refresh
//!   under its topmost changed ancestor, linking the USB bus chain, a USB 3
//!   hub's USB 2 companion and the Type-C port a partner tree hangs off. A
//!   USB 3 dock behind a Type-C port is one `added` and one `removed`.
//! - **`reconnected`.** A same-location replug inside one refresh (the
//!   device enumerated again with the same headline) is one `reconnected`
//!   event with `detail.previous_ids` parallel to `members`. A dock that
//!   comes back on new bus numbers pairs its removed and added groups by
//!   location key, headline and SuperSpeed-ness; anything short of a full
//!   match stays `removed` plus `added`.
//! - **`resume`.** [`State`] samples CLOCK_BOOTTIME and CLOCK_MONOTONIC on
//!   every refresh ([`crate::resume::ResumeDetector`]); inside the resume
//!   window [`State::resumed`] is set and every event carries `reason`
//!   `resume` with `notable` false.
//! - **Settle window.** `usbeehived` waits about 1.5 s after the last uevent
//!   before it refreshes (5 s at most during a steady burst), so one dock
//!   plug is one refresh.
//! - **Fault hints.** [`State::new`] enables the [`crate::fault`] tracker on
//!   its `DeviceManager`; the daemon forwards `OVER_CURRENT_*` uevents and
//!   Type-C partner `add` / `remove` uevents through the channel it hands to
//!   [`State::set_fault_notes`], which every refresh, a D-Bus `Refresh`
//!   included, drains first (a dock replugged inside one settle window is a
//!   new connection, not a re-enumeration). The tracker raises the `fault` verdict (`over_current`, `reenumerated`) and the `kernel` keys
//!   `over_current_count` and `reenumeration_count`. A `fault` verdict is
//!   only raised, never `cleared`; nothing is counted inside the resume
//!   window, and the one-shot CLI, which never enables tracking, shows none.
//!
//! # Wire surface
//!
//! Bus name: `org.usbeehive.Devices`
//! Object path: `/org/usbeehive/Devices`
//! Interfaces: `org.usbeehive.Devices6` ([`v6`]) and the deprecated
//! `org.usbeehive.Devices5` (the rest of this page).
//!
//! # Devices5 (deprecated, frozen)
//!
//! ## `ListDevices` element shape
//!
//! Per-entry signature:
//! `a(ssssssssss qq s a(ss) i u s (uuus) (bsssb) a(usuuuub) i)`.
//!
//! | Pos | Field | Type | Notes |
//! |---|---|---|---|
//! | 1 | `id` | `s` | Stable identifier — `typec:<port>` / `usb:<bus_port>`. |
//! | 2 | `category` | `s` | `UsbDevice` \| `TypeCPort` \| `Hub`. |
//! | 3 | `device_class` | `s` | Coarse classification (see [`crate::summary::DeviceClass`]). `Unknown` for Type-C ports. |
//! | 4 | `device_subclass` | `s` | Advisory fine-grain hint (`webcam`, `capture`, `sd_reader`, …). Empty by default. Adding values is non-breaking. |
//! | 5 | `status` | `s` | `Empty` \| `Connected` \| `Charging` \| `Sourcing`. |
//! | 6 | `headline` | `s` | Single-line display title (English prose). |
//! | 7 | `subtitle` | `s` | Single-line display subtitle (English prose). |
//! | 8 | `icon` | `s` | freedesktop icon name. |
//! | 9 | `vendor` | `s` | Manufacturer string (descriptor + vendor-DB fallback). |
//! | 10 | `product` | `s` | Raw USB `iProduct` descriptor. |
//! | 11 | `vendor_id` | `q` | `idVendor` (uint16). On `TypeCPort` entries, the partner's PD ID Header VID; zero without a partner identity. |
//! | 12 | `product_id` | `q` | `idProduct` (uint16). On `TypeCPort` entries, the partner's PD Product VDO PID (bits 31:16); zero without a partner identity. |
//! | 13 | `primary_driver` | `s` | Kernel driver bound to the device's first interface. Empty when unbound. |
//! | 14 | `properties` | `a(ss)` | `(machine_key, value)` pairs. Adding keys is non-breaking; renaming/removing requires an interface bump. Additive keys added in 0.10.0: `usb_device` = `usb:<bus_port>` of the enumerated USB device correlated to this Type-C port via the partner's USB child node; present only on `TypeCPort` entries whose partner enumerated a USB device; adding it is non-breaking. The new JSON-only `TypeCPartner.usb_name` field (the partner's USB child dir basename) is also surfaced through `SnapshotJson` (additive, serde default-empty). Additive BOS keys (see below): `usb_capable_speed_mbps`, `usb_capable_speed`, `usb_capable_gen`, `usb_capable_rx_lanes`, `usb_capable_tx_lanes`, `usb_functional_floor_mbps`, `usb_link_verdict`, `usb_link_degraded`, `usb_bos_container_id`. Additive connector / power-budget / kernel keys (see below): `port.id`, `port.peer_id`, `port.peer_state`, `port.connect_type`, `hub.ports_total`, `hub.ports_used`, `power.source`, `hub.power_budget_ma`, `hub.power_committed_ma`, `kernel.quirks`, `product_db`. Additive cable and transport keys added after 0.12.1: `cable.decode_warning` (value: the reserved Cable VDO encodings, e.g. `reserved speed value 5`), `cable.vpd` (flag: the SOP' identity is a VCONN-Powered Device, not a cable), `transport.dp_advertised` and `transport.tb_advertised` (flags: the partner offers the DisplayPort / Thunderbolt 3 altmode but has not entered it). `transport.dp_altmode` / `transport.tb` now mean "entered" (the kernel reports the altmode active); one SVID never carries both its active and its advertised key, so consumers wanting "supported" OR the two. |
//! | 15 | `port_number` | `i` | Type-C port number, `-1` otherwise. |
//! | 16 | `link_speed_mbps` | `u` | Negotiated USB link speed in Mbps, `0` if unknown. |
//! | 17 | `usb_version` | `s` | Canonical short form (`"2.0"`, `"3.2"`, `"4.0"`). Empty if unknown. |
//! | 18 | `power` | `(uuus)` | `(power_in_mw, power_out_mw, contract_mw, power_role)`. `power_in_mw > 0` ⟺ port is actively sinking PD power. All wattages are negotiated ceilings ("up to"), never measured flow. `contract_mw` is what the active PDO allows (`0` = unknown); `contract_mw > power_in_mw` ⟹ the sink is requesting less than the contract permits. |
//! | 19 | `charging_diag` | `(bsssb)` | `(present, bottleneck, summary, detail, is_warning)`. `present == false` on every non-`Charging` entry. |
//! | 20 | `pdo_list` | `a(usuuuub)` | `(index, kind, voltage_mv, max_voltage_mv, current_ma, power_mw, is_active)` per source PDO. Empty for entries without a companion `PowerDeliveryPort`. |
//! | 21 | `active_pdo_index` | `i` | Index into `pdo_list` of the active contract, or `-1`. |
//!
//! The `properties` key set is now frozen: [`DEVICES5_PROPERTY_KEYS`] lists
//! the 54 keys Devices5 publishes, and any other summary property is
//! dropped from the Devices5 entry. Properties added from here on reach
//! clients through Devices6 (or the CLI) only.
//!
//! ## Methods, properties, signals
//!
//! | Member | Signature | Notes |
//! |---|---|---|
//! | `ListDevices` | `() → a(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)` | One [`DeviceEntry`] per summary. |
//! | `ListPorts` | `() → ai` | Type-C `port_number`s currently exposed. |
//! | `Diagnose` | `(i) → (bsssb)` | Same shape as the per-entry `charging_diag`. `present == false` when no diagnostic is available for the port. Known quirk, kept by the freeze: the reply body is the five fields `bsssb`, not one `(bsssb)` struct as the introspection says. |
//! | `SnapshotJson` | `() → s` | Full structured snapshot serialised with `serde_json`. |
//! | `Refresh` | `() → u` | Force a re-enumeration; returns the new summary count. |
//! | `Version` (property) | `s` | The crate version string. |
//! | `DeviceCount` (property) | `u` | Number of summaries in the latest snapshot. |
//! | `DeviceAdded` (signal) | `(ss)` | `(id, headline)` for a newly attached device. |
//! | `DeviceRemoved` (signal) | `s` | `id` of a device that disappeared. |
//! | `DeviceChanged` (signal) | `s` | `id` of a present device/port whose curated user-visible state changed. Additive (0.10.x); does not bump the interface. |
//! | `CapabilityDegraded` (signal) | `(iss)` | `(port_number, summary, detail)` when a port's charging diagnostic newly raises `is_warning`. |
//! | `CapabilityRestored` (signal) | `i` | `port_number` whose previous warning has cleared. |
//! | `DataRateDegraded` (signal) | `(sss)` | `(id, summary, detail)` when a USB device's link negotiated **below the speed its own BOS declares it needs**. Keyed on the summary `id` string — the affected device usually has no Type-C port number. Additive; does not bump the interface. |
//! | `DataRateRestored` (signal) | `s` | `id` of a device whose previous data-rate warning has cleared. Additive. |
//!
//! ## Capability (BOS) properties
//!
//! `/sys/bus/usb/devices/*/bos_descriptors` publishes the device's Binary
//! Object Store — what it is **capable** of, as opposed to `link_speed_mbps`
//! which is what the link **negotiated**. Decoding it (see [`crate::bos`])
//! adds these keys to the `properties` bag of `UsbDevice` / `Hub` entries.
//! **Every one is optional** — USB 2.0-only devices publish no BOS at all,
//! which is normal and must never render as a fault.
//!
//! | Key | Value | Notes |
//! |---|---|---|
//! | `usb_capable_speed_mbps` | decimal Mbps | Highest aggregate rate the device advertises. Absent when the BOS carries no speed-bearing capability. |
//! | `usb_capable_speed` | label | Same figure as a [`crate::usb::LinkSpeed`] label, e.g. `"SuperSpeed 5 Gbps"`. |
//! | `usb_capable_gen` | `"Gen 2x1"` … | USB-IF generation, from the SuperSpeedPlus sublink array. The only honest way to tell Gen 1x2 from Gen 2x1 — both aggregate to 10 Gbps. Absent without a SuperSpeedPlus capability. |
//! | `usb_capable_rx_lanes` / `usb_capable_tx_lanes` | decimal | Minimum lane counts the device declares. |
//! | `usb_functional_floor_mbps` | decimal Mbps | `bFunctionalitySupport` — the **vendor's own** declared speed floor for full functionality. Absent when undeclared or self-contradictory. |
//! | `usb_link_verdict` | `AtCapability` \| `BelowCapability` \| `Degraded` | Absent when `Unknown`. Follows the enum-extensibility convention below. |
//! | `usb_link_degraded` | `"true"` | Flag key — **present only when it fires**, i.e. only for `usb_link_verdict == Degraded`. |
//! | `usb_bos_container_id` | UUID string | Container ID capability, lowercase hyphenated. Absent when unpublished or all-zero. |
//!
//! `usb_link_degraded` is deliberately conservative: a device is flagged only
//! when the negotiated speed falls below the vendor's own
//! `bFunctionalitySupport` floor. A device that advertises SuperSpeed but
//! declares full functionality at High Speed and is linked at High Speed is
//! `BelowCapability` (informational), not a warning.
//!
//! `SnapshotJson` additionally carries the full typed
//! [`crate::bos::DataRateAssessment`] as `data_rate` on every summary, plus
//! the raw decoded BOS at `usb_device.bos`. Both are additive and
//! serde-default (`null`), matching the `TypeCPartner.usb_name` precedent.
//!
//! ## Physical-connector, power-source and kernel properties
//!
//! A second additive family, on `UsbDevice` / `Hub` entries only. Same
//! rules: every key is optional, **absence means "unknown / not applicable",
//! never zero**, and adding keys does not bump the interface. The full
//! client-facing contract — value formats, when-absent semantics, live
//! examples and display labels — is
//! `.planning/specs/DBUS-TRIM-CONSUMER-SPEC.md`.
//!
//! | Key | Value | Notes |
//! |---|---|---|
//! | `port.id` | e.g. `"usb5-port2"`, `"5-2.1-port1"` | The hub-port object this device hangs off (`port` symlink). |
//! | `port.peer_id` | e.g. `"usb6-port2"` | The *companion* root-hub port of the same physical receptacle — the other speed half. Absent for hub-internal ports, which have no companion. |
//! | `port.peer_state` | kernel `state` verbatim: `"not attached"`, `"configured"`, `"suspended"`, `"powered"`, … | The companion connector half's link state. |
//! | `port.connect_type` | `"hotplug"` \| `"hardwired"` \| `"not used"` | Emitted only when the kernel gives a real answer; the literal `"unknown"` it writes on hub-internal ports is dropped. |
//! | `hub.ports_total` | decimal | `maxchild`. Hub entries only. |
//! | `hub.ports_used` | decimal | Downstream ports whose `state` is `configured` or `suspended`. `"0"` is a real answer; the key is absent when no port object was readable. |
//! | `power.source` | `"bus"` \| `"self"` | Config `bmAttributes` bit 6. Whether the device draws from the bus or its own supply. |
//! | `hub.power_budget_ma` | decimal mA | What a **bus-powered** hub can offer downstream (500 on a USB 2 link, 900 on SuperSpeed). Absent for self-powered hubs — they have no bus-derived ceiling. |
//! | `hub.power_committed_ma` | decimal mA | Sum of the hub's direct children's **declared** `bMaxPower`, counting self-powered children as zero. A declared maximum, never a measured draw. |
//! | `kernel.quirks` | e.g. `"NO_LPM"`, `"RESET_RESUME,NO_BOS"` | Comma-separated `USB_QUIRK_*` names (prefix stripped), ascending by bit; bits this build does not know render as `bit<N>`. Absent when the kernel applied no workaround. |
//! | `product_db` | e.g. `"RTS5411 Hub"` | udev hwdb model name. Advisory, never overrides the device's own `iProduct`, and omitted when it adds nothing over it. |
//!
//! `port.peer_state` is the actionable companion of the BOS verdict above: a
//! device whose BOS says "SuperSpeed-capable" but which linked at 480 Mbps,
//! sitting on a connector whose companion port reads `not attached`, never
//! trained its SuperSpeed lanes — a USB 2.0-only cable or receptacle. It is
//! part of the `DeviceChanged` fingerprint for exactly that reason. The
//! occupancy and budget keys are deliberately **not** fingerprinted: they
//! move only on plug/unplug, which already produces `DeviceAdded` /
//! `DeviceRemoved`.
//!
//! # Migrating from `Devices4`
//!
//! Hard cut — `Devices4` is gone, no alias. The break is one structural
//! change plus one enum addition, both continuing the 0.9.0 theme of not
//! presenting negotiated PD values as live measurements:
//!
//! 1. Update the proxy/`Connect` call to use `org.usbeehive.Devices5`.
//! 2. The per-entry `power` tuple grows a field: `(uus)` → `(uuus)`,
//!    `(power_in_mw, power_out_mw, contract_mw, power_role)`. The new
//!    `contract_mw` is the active PDO's maximum power — what the
//!    negotiated contract *allows* — while `power_in_mw` remains the
//!    sink's *requested* operating power (UCSI publishes the RDO
//!    operating point, not a metered flow; a battery-charge-limited
//!    laptop may request 15 W of a 65 W contract). `0` = no contract
//!    inferred. Positional unpackers must shift: `power_role` moves from
//!    index 2 to index 3.
//! 3. New `bottleneck` variant `"SinkLimit"`: contract healthy, but the
//!    sink requests < 80% of it — benign sink-side policy (battery charge
//!    limit, thermal), always `is_warning == false`. Covered by the
//!    pre-existing unknown-variant fallback rule below.
//!
//! `ListDevices` signature changes accordingly to
//! `a(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)`; every other
//! method, property, and signal is unchanged.
//!
//! ## Enum extensibility convention
//!
//! Adding a new `category` / `device_class` / `device_subclass` / `status`
//! / `power_role` / `bottleneck` variant is **non-breaking**. Clients MUST
//! treat unrecognised string values as `Unknown` and fall back to
//! category-based behaviour. Removing or renaming variants requires
//! an interface bump.

pub mod emit;
mod group;
mod state;
mod v5;
pub mod v6;

pub use state::State;
pub use v5::{
    DeviceEntry, DevicesIface, DiagnosticEntry, PdoEntry, PowerEntry, DEVICES5_PROPERTY_KEYS,
};
pub use v6::Devices6Iface;

/// Bus name the daemon requests on the session bus.
pub const BUS_NAME: &str = "org.usbeehive.Devices";
/// Object path [`DevicesIface`] and [`Devices6Iface`] are published at.
pub const OBJECT_PATH: &str = "/org/usbeehive/Devices";
