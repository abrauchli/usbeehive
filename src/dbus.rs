// `zbus`'s `#[interface]` macro generates trait-impl glue for every method
// without forwarding our doc comments to the synthesized `&self` shims, so
// `missing_docs` fires on lines we cannot annotate. Silence it for the
// module — the public surface is still documented above each method.
#![allow(missing_docs)]

//! Optional D-Bus interface for `usbeehive`.
//!
//! Compiled only when the `dbus` Cargo feature is enabled. Hosts the
//! `org.usbeehive.Devices5` interface backing the `usbeehived` daemon, plus
//! the wire types ([`DeviceEntry`], [`PowerEntry`], [`DiagnosticEntry`])
//! clients receive.
//!
//! The interface state is held behind an `Arc<Mutex<…>>` so the daemon's
//! background hot-plug thread (running [`crate::watch::run_loop`]) can
//! refresh the snapshot and emit signals while D-Bus method calls keep
//! reading.
//!
//! # Wire surface
//!
//! Bus name: `org.usbeehive.Devices`
//! Object path: `/org/usbeehive/Devices`
//! Interface: `org.usbeehive.Devices5`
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
//! ## Methods, properties, signals
//!
//! | Member | Signature | Notes |
//! |---|---|---|
//! | `ListDevices` | `() → a(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)` | One [`DeviceEntry`] per summary. |
//! | `ListPorts` | `() → ai` | Type-C `port_number`s currently exposed. |
//! | `Diagnose` | `(i) → (bsssb)` | Same shape as the per-entry `charging_diag`. `present == false` when no diagnostic is available for the port. |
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

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::Type;

use crate::diagnostic::ChargingDiagnostic;
use crate::summary::{DeviceSummary, PowerSummary};
use crate::sysfs::manager::{DeviceManager, Snapshot, SnapshotDiff};

/// Power flow summary wire type.
///
/// Carries the same data as [`crate::summary::PowerSummary`]; enum fields
/// are flattened to their Debug-variant name as a UTF-8 string for
/// dbus-monitor friendliness.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
pub struct PowerEntry {
    /// Inbound power the sink *requested* (RDO operating power — a
    /// negotiated ceiling, not a measured flow), in milliwatts. Zero when
    /// not sinking. Render as "up to N W".
    pub power_in_mw: u32,
    /// Outbound power (we are sourcing) in milliwatts. Zero when not sourcing.
    pub power_out_mw: u32,
    /// What the active PDO contract *allows*, in milliwatts. Zero when no
    /// contract was inferred. `contract_mw > power_in_mw` means the sink
    /// is asking for less than the contract permits (sink-side limit).
    pub contract_mw: u32,
    /// `Source` | `Sink` | `DualRole` | `Unknown`.
    pub power_role: String,
}

impl From<&PowerSummary> for PowerEntry {
    fn from(p: &PowerSummary) -> Self {
        PowerEntry {
            power_in_mw: p.power_in_mw,
            power_out_mw: p.power_out_mw,
            contract_mw: p.contract_mw,
            power_role: format!("{:?}", p.power_role),
        }
    }
}

/// One PDO advertised by a USB-PD source.
///
/// Wire mirror of [`crate::power::PowerDataObject`]. The `kind` enum is
/// flattened to its label string (`"Fixed"`, `"Battery"`, `"Variable"`,
/// `"PPS"`, `"Unknown"`) for dbus-monitor friendliness.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
pub struct PdoEntry {
    /// PDO index in the source capabilities array (1-based as published
    /// by the kernel under `source-capabilities/<n>:<kind>/`).
    pub index: u32,
    /// PDO kind label (`"Fixed"` | `"Battery"` | `"Variable"` | `"PPS"`).
    pub kind: String,
    /// Voltage in millivolts (minimum voltage for PPS / variable).
    pub voltage_mv: u32,
    /// Maximum voltage in millivolts. Zero for fixed supplies.
    pub max_voltage_mv: u32,
    /// Maximum current in milliamps.
    pub current_ma: u32,
    /// Maximum power in milliwatts.
    pub power_mw: u32,
    /// `true` when this PDO is the currently negotiated contract.
    pub is_active: bool,
}

impl From<&crate::power::PowerDataObject> for PdoEntry {
    fn from(p: &crate::power::PowerDataObject) -> Self {
        PdoEntry {
            index: p.index,
            kind: p.r#type.label().to_string(),
            voltage_mv: p.voltage_mv,
            max_voltage_mv: p.max_voltage_mv,
            current_ma: p.current_ma,
            power_mw: p.power_mw,
            is_active: p.is_active,
        }
    }
}

/// Per-entry charging diagnostic. Same shape as `Diagnose(port)`.
///
/// `present == false` indicates the port has no diagnostic to report
/// (non-charging entry, no PD source advertised, …); the remaining
/// string fields are empty and `is_warning` is `false`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
pub struct DiagnosticEntry {
    /// `true` when a diagnostic was computed.
    pub present: bool,
    /// Bottleneck variant name (`"NoCharger"`, `"ChargerLimit"`,
    /// `"CableLimit"`, `"CableNoEMarker"`, `"DeviceLimit"`, `"SinkLimit"`,
    /// `"Fine"`).
    pub bottleneck: String,
    /// One-line headline.
    pub summary: String,
    /// Optional second-line detail.
    pub detail: String,
    /// `true` when the bottleneck is user-actionable (e.g. swap the cable).
    pub is_warning: bool,
}

impl From<Option<&ChargingDiagnostic>> for DiagnosticEntry {
    fn from(diag: Option<&ChargingDiagnostic>) -> Self {
        match diag {
            Some(d) => DiagnosticEntry {
                present: true,
                bottleneck: format!("{:?}", d.bottleneck),
                summary: d.summary.clone(),
                detail: d.detail.clone(),
                is_warning: d.is_warning,
            },
            None => DiagnosticEntry::default(),
        }
    }
}

/// One device or Type-C port as published over D-Bus.
///
/// Serialisable mirror of [`DeviceSummary`]. See the module docs for the
/// per-field semantics and the migration guide from `Devices4`.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DeviceEntry {
    /// Stable identifier.
    pub id: String,
    /// `"UsbDevice"` | `"TypeCPort"` | `"Hub"`.
    pub category: String,
    /// Coarse classification. `"Unknown"` for Type-C ports.
    pub device_class: String,
    /// Advisory fine-grain hint, empty when unset.
    pub device_subclass: String,
    /// Connection / power flow state.
    pub status: String,
    /// Display title.
    pub headline: String,
    /// Display subtitle.
    pub subtitle: String,
    /// freedesktop icon name.
    pub icon: String,
    /// Manufacturer string (descriptor + vendor-DB fallback).
    pub vendor: String,
    /// Raw USB `iProduct` string.
    pub product: String,
    /// `idVendor`. Zero for non-USB entries.
    pub vendor_id: u16,
    /// `idProduct`. Zero for non-USB entries.
    pub product_id: u16,
    /// Kernel driver bound to the first interface. Empty when unbound.
    pub primary_driver: String,
    /// `(machine_key, value)` property pairs.
    pub properties: Vec<(String, String)>,
    /// Type-C port number when applicable, otherwise `-1`.
    pub port_number: i32,
    /// Negotiated link speed in Mbps. Zero when unknown.
    pub link_speed_mbps: u32,
    /// Canonical USB version short form (`"2.0"`, `"3.2"`, `"4.0"`).
    pub usb_version: String,
    /// Power flow summary.
    pub power: PowerEntry,
    /// Charging diagnostic. `present == false` on every non-`Charging` entry.
    pub charging_diag: DiagnosticEntry,
    /// Source PDOs advertised by the attached PD partner. Empty for entries
    /// without a companion `PowerDeliveryPort`.
    pub pdo_list: Vec<PdoEntry>,
    /// Index of the active PDO in `pdo_list`, or `-1` when no contract is
    /// negotiated (or no PDOs are present).
    pub active_pdo_index: i32,
}

impl From<&DeviceSummary> for DeviceEntry {
    fn from(s: &DeviceSummary) -> Self {
        let port_number = s.typec_port.as_ref().map(|p| p.port_number).unwrap_or(-1);
        let (pdo_list, active_pdo_index) = match s.power_delivery.as_ref() {
            Some(pd) => {
                let list: Vec<PdoEntry> =
                    pd.source_capabilities.iter().map(PdoEntry::from).collect();
                let active = list
                    .iter()
                    .position(|p| p.is_active)
                    .map(|i| i as i32)
                    .unwrap_or(-1);
                (list, active)
            }
            None => (Vec::new(), -1),
        };
        DeviceEntry {
            id: s.id(),
            category: format!("{:?}", s.category),
            device_class: format!("{:?}", s.device_class),
            device_subclass: s.device_subclass.clone(),
            status: format!("{:?}", s.status),
            headline: s.headline.clone(),
            subtitle: s.subtitle.clone(),
            icon: s.icon.clone(),
            vendor: s.vendor.clone(),
            product: s.product.clone(),
            vendor_id: s.vendor_id,
            product_id: s.product_id,
            primary_driver: s.primary_driver.clone(),
            properties: s.properties.clone(),
            port_number,
            link_speed_mbps: s.link_speed_mbps,
            usb_version: s.usb_version.clone(),
            power: PowerEntry::from(&s.power),
            charging_diag: DiagnosticEntry::from(s.charging_diag.as_ref()),
            pdo_list,
            active_pdo_index,
        }
    }
}

/// Mutable state shared between the hot-plug loop and D-Bus dispatch.
pub struct State {
    /// Underlying device manager that owns the live [`Snapshot`].
    pub manager: DeviceManager,
    /// Snapshot captured at the previous refresh — diff baseline.
    pub previous: Snapshot,
}

impl State {
    /// Build a fresh state around `manager`. The first [`Self::refresh`]
    /// call will treat every device as `added`.
    pub fn new(manager: DeviceManager) -> Self {
        State {
            manager,
            previous: Snapshot::default(),
        }
    }

    /// Re-enumerate `/sys`, advance `previous`, and return the diff.
    pub fn refresh(&mut self) -> SnapshotDiff {
        self.manager.refresh();
        let diff = self.manager.snapshot().diff(&self.previous);
        self.previous = self.manager.snapshot().clone();
        diff
    }

    /// Headline for the summary identified by `id`, or `id` itself when no
    /// matching summary is currently held.
    pub fn headline_for(&self, id: &str) -> String {
        self.manager
            .devices()
            .iter()
            .find(|s| s.id() == id)
            .map(|s| s.headline.clone())
            .unwrap_or_else(|| id.to_string())
    }
}

/// `org.usbeehive.Devices5` interface implementation.
pub struct DevicesIface {
    /// Shared state backing every method call.
    pub state: Arc<Mutex<State>>,
}

impl DevicesIface {
    /// Helper for tests / in-process clients. Returns the same vector that
    /// `ListDevices` returns over the wire.
    pub fn snapshot_entries(&self) -> Vec<DeviceEntry> {
        let state = self.state.lock().expect("state mutex poisoned");
        state
            .manager
            .devices()
            .iter()
            .map(DeviceEntry::from)
            .collect()
    }

    /// Helper for tests / in-process clients. Returns the exact string
    /// `SnapshotJson` returns over the wire.
    pub fn snapshot_json_string(&self) -> Result<String, serde_json::Error> {
        let state = self.state.lock().expect("state mutex poisoned");
        serde_json::to_string(state.manager.devices())
    }

    /// Helper for tests / in-process clients. Returns the same payload as
    /// `Diagnose(port)` over the wire.
    pub fn diagnose_port(&self, port_number: i32) -> DiagnosticEntry {
        let state = self.state.lock().expect("state mutex poisoned");
        let summary = state.manager.devices().iter().find(|s| {
            s.typec_port
                .as_ref()
                .is_some_and(|p| p.port_number == port_number)
        });
        DiagnosticEntry::from(summary.and_then(|s| s.charging_diag.as_ref()))
    }
}

#[interface(name = "org.usbeehive.Devices5")]
impl DevicesIface {
    /// Return one [`DeviceEntry`] per summary in the latest snapshot.
    fn list_devices(&self) -> Vec<DeviceEntry> {
        self.snapshot_entries()
    }

    /// Type-C `port_number`s currently exposed (in snapshot order).
    fn list_ports(&self) -> Vec<i32> {
        let state = self.state.lock().expect("state mutex poisoned");
        state
            .manager
            .devices()
            .iter()
            .filter_map(|s| s.typec_port.as_ref().map(|p| p.port_number))
            .collect()
    }

    /// Charging diagnostic for `port_number`. Returns
    /// `DiagnosticEntry { present: false, .. }` when no diagnostic exists.
    fn diagnose(&self, port_number: i32) -> DiagnosticEntry {
        self.diagnose_port(port_number)
    }

    /// Full structured snapshot serialised with `serde_json`. Mirrors the
    /// CLI's `--json` output so any client can deserialise it without
    /// re-deriving D-Bus types for every nested field.
    fn snapshot_json(&self) -> zbus::fdo::Result<String> {
        self.snapshot_json_string()
            .map_err(|e| zbus::fdo::Error::Failed(format!("serde_json: {e}")))
    }

    /// Force a re-enumeration. Returns the new summary count.
    fn refresh(&mut self) -> u32 {
        let mut state = self.state.lock().expect("state mutex poisoned");
        let _ = state.refresh();
        state.manager.devices().len() as u32
    }

    /// Crate version, e.g. `"0.5.1"`.
    #[zbus(property)]
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_string()
    }

    /// Number of summaries in the latest snapshot.
    #[zbus(property)]
    fn device_count(&self) -> u32 {
        self.state
            .lock()
            .expect("state mutex poisoned")
            .manager
            .devices()
            .len() as u32
    }

    /// Emitted when a new device or port becomes visible.
    #[zbus(signal)]
    pub async fn device_added(
        emitter: &SignalEmitter<'_>,
        id: String,
        headline: String,
    ) -> zbus::Result<()>;

    /// Emitted when a previously-visible device or port disappears.
    #[zbus(signal)]
    pub async fn device_removed(emitter: &SignalEmitter<'_>, id: String) -> zbus::Result<()>;

    /// Emitted when a device/port that remains present changes user-visible
    /// state (status, role, transport, link speed, active PDO, driver).
    /// Additive — existing consumers ignore it; new consumers re-snapshot.
    /// Excludes raw power-magnitude jitter.
    #[zbus(signal)]
    pub async fn device_changed(emitter: &SignalEmitter<'_>, id: String) -> zbus::Result<()>;

    /// Emitted when a port's charging diagnostic newly raises `is_warning`.
    /// Payload duplicates `entry.charging_diag.{summary,detail}` so the
    /// signal is self-contained for notification UX.
    #[zbus(signal)]
    pub async fn capability_degraded(
        emitter: &SignalEmitter<'_>,
        port_number: i32,
        summary: String,
        detail: String,
    ) -> zbus::Result<()>;

    /// Emitted when a port that was previously raising `is_warning` no
    /// longer is — the bottleneck cleared.
    #[zbus(signal)]
    pub async fn capability_restored(
        emitter: &SignalEmitter<'_>,
        port_number: i32,
    ) -> zbus::Result<()>;

    /// Emitted when a USB device's **data-rate** assessment newly raises
    /// `is_warning` — the link negotiated below the speed the device's own
    /// BOS declares it needs for full functionality.
    ///
    /// Keyed on the summary `id` string, not a Type-C port number: the
    /// affected device is usually a plain USB device behind a hub and has no
    /// port number. Payload duplicates the `usb_link_*` properties' prose so
    /// the signal is self-contained for notification UX.
    ///
    /// Additive — does not bump the interface, same as `DeviceChanged`.
    #[zbus(signal)]
    pub async fn data_rate_degraded(
        emitter: &SignalEmitter<'_>,
        id: String,
        summary: String,
        detail: String,
    ) -> zbus::Result<()>;

    /// Emitted when a device that was previously raising a data-rate warning
    /// no longer is — e.g. the user moved it to a faster port.
    #[zbus(signal)]
    pub async fn data_rate_restored(emitter: &SignalEmitter<'_>, id: String) -> zbus::Result<()>;
}

/// Bus name the daemon requests on the session bus.
pub const BUS_NAME: &str = "org.usbeehive.Devices";
/// Object path the [`DevicesIface`] is published at.
pub const OBJECT_PATH: &str = "/org/usbeehive/Devices";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::summary::{Category, PowerRole, Status};
    use crate::typec::{TypeCPartner, TypeCPort};
    use crate::usb::UsbDevice;

    #[test]
    fn diagnostic_entry_default_is_absent() {
        let d = DiagnosticEntry::default();
        assert!(!d.present);
        assert_eq!(d.summary, "");
        assert!(!d.is_warning);
    }

    #[test]
    fn power_entry_serializes_enum_as_string() {
        let p = PowerSummary {
            power_in_mw: 15_000,
            power_out_mw: 0,
            contract_mw: 65_000,
            power_role: PowerRole::Sink,
        };
        let e = PowerEntry::from(&p);
        assert_eq!(e.power_in_mw, 15_000);
        assert_eq!(e.contract_mw, 65_000);
        assert_eq!(e.power_role, "Sink");
    }

    #[test]
    fn device_entry_from_typec_summary_carries_structured_fields() {
        let port = TypeCPort {
            port_number: 7,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, None, None);
        let e = DeviceEntry::from(&s);
        assert_eq!(e.port_number, 7);
        assert_eq!(e.category, "TypeCPort");
        assert_eq!(e.device_class, "Unknown");
        assert_eq!(e.status, format!("{:?}", Status::Connected));
        assert_eq!(e.id, "typec:");
        assert!(!e.charging_diag.present);
        // No PD → power_role falls through to capability or Unknown.
        assert!(matches!(
            e.power.power_role.as_str(),
            "Unknown" | "DualRole"
        ));
    }

    #[test]
    fn device_entry_from_usb_summary_marks_no_port_number() {
        let usb = UsbDevice {
            bus_port: "1-1".into(),
            product: "thing".into(),
            vendor_id: 0x1234,
            product_id: 0x5678,
            speed: 480,
            version: "2.10".into(),
            ..Default::default()
        };
        let s = DeviceSummary::from_usb_device(&usb);
        let e = DeviceEntry::from(&s);
        assert_eq!(e.port_number, -1);
        assert_eq!(e.id, "usb:1-1");
        assert_eq!(e.headline, "thing");
        assert_eq!(e.vendor_id, 0x1234);
        assert_eq!(e.product_id, 0x5678);
        assert_eq!(e.link_speed_mbps, 480);
        assert_eq!(e.usb_version, "2.1");
        assert!(!e.charging_diag.present);
        // USB plain device on a hub — power flow is zero, role Unknown.
        assert_eq!(e.power.power_in_mw, 0);
        assert_eq!(e.power.power_role, "Unknown");
    }

    #[test]
    fn device_entry_carries_charging_diag_when_present() {
        use crate::diagnostic::{Bottleneck, ChargingDiagnostic};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let mut s = DeviceSummary::from_typec_port(&port, None, None, None);
        s.status = Status::Charging;
        s.charging_diag = Some(ChargingDiagnostic {
            bottleneck: Bottleneck::CableLimit,
            summary: "Cable is limiting charging speed".into(),
            detail: "Cable rated for 60W, but charger can deliver 100W".into(),
            is_warning: true,
        });
        let e = DeviceEntry::from(&s);
        assert!(e.charging_diag.present);
        assert_eq!(e.charging_diag.bottleneck, "CableLimit");
        assert_eq!(e.charging_diag.summary, "Cable is limiting charging speed");
        assert!(e.charging_diag.detail.contains("60W"));
        assert!(e.charging_diag.is_warning);
    }

    #[test]
    fn empty_state_yields_empty_iface_responses() {
        let _category_unused = Category::UsbDevice;
        let manager = DeviceManager::with_sysfs(crate::Sysfs::with_root("/no/such/usbeehive"));
        let state = Arc::new(Mutex::new(State::new(manager)));
        let iface = DevicesIface { state };
        assert!(iface.snapshot_entries().is_empty());
        let d = iface.diagnose_port(0);
        assert!(!d.present);
    }
}

/// Characterization guard for D-14: the `org.usbeehive.Devices5`
/// introspection XML is frozen. The expected text was captured from the
/// pre-split code at 4b4c409; any change to a method, property or signal
/// signature shows up here as an XML diff.
#[cfg(test)]
mod introspection_guard {
    use super::*;

    const DEVICES5_INTROSPECTION: &str = r#"<interface name="org.usbeehive.Devices5">
  <!--
   Return one [`DeviceEntry`] per summary in the latest snapshot.
   -->
  <method name="ListDevices">
    <arg type="a(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)" direction="out"/>
  </method>
  <!--
   Type-C `port_number`s currently exposed (in snapshot order).
   -->
  <method name="ListPorts">
    <arg type="ai" direction="out"/>
  </method>
  <!--
   Charging diagnostic for `port_number`. Returns
   `DiagnosticEntry { present: false, .. }` when no diagnostic exists.
   -->
  <method name="Diagnose">
    <arg name="port_number" type="i" direction="in"/>
    <arg type="(bsssb)" direction="out"/>
  </method>
  <!--
   Full structured snapshot serialised with `serde_json`. Mirrors the
   CLI's `--json` output so any client can deserialise it without
   re-deriving D-Bus types for every nested field.
   -->
  <method name="SnapshotJson">
    <arg type="s" direction="out"/>
  </method>
  <!--
   Force a re-enumeration. Returns the new summary count.
   -->
  <method name="Refresh">
    <arg type="u" direction="out"/>
  </method>
  <!--
   Emitted when a new device or port becomes visible.
   -->
  <signal name="DeviceAdded">
    <arg name="id" type="s"/>
    <arg name="headline" type="s"/>
  </signal>
  <!--
   Emitted when a previously-visible device or port disappears.
   -->
  <signal name="DeviceRemoved">
    <arg name="id" type="s"/>
  </signal>
  <!--
   Emitted when a device/port that remains present changes user-visible
   state (status, role, transport, link speed, active PDO, driver).
   Additive — existing consumers ignore it; new consumers re-snapshot.
   Excludes raw power-magnitude jitter.
   -->
  <signal name="DeviceChanged">
    <arg name="id" type="s"/>
  </signal>
  <!--
   Emitted when a port's charging diagnostic newly raises `is_warning`.
   Payload duplicates `entry.charging_diag.{summary,detail}` so the
   signal is self-contained for notification UX.
   -->
  <signal name="CapabilityDegraded">
    <arg name="port_number" type="i"/>
    <arg name="summary" type="s"/>
    <arg name="detail" type="s"/>
  </signal>
  <!--
   Emitted when a port that was previously raising `is_warning` no
   longer is — the bottleneck cleared.
   -->
  <signal name="CapabilityRestored">
    <arg name="port_number" type="i"/>
  </signal>
  <!--
   Emitted when a USB device's **data-rate** assessment newly raises
   `is_warning` — the link negotiated below the speed the device's own
   BOS declares it needs for full functionality.

   Keyed on the summary `id` string, not a Type-C port number: the
   affected device is usually a plain USB device behind a hub and has no
   port number. Payload duplicates the `usb_link_*` properties' prose so
   the signal is self-contained for notification UX.

   Additive — does not bump the interface, same as `DeviceChanged`.
   -->
  <signal name="DataRateDegraded">
    <arg name="id" type="s"/>
    <arg name="summary" type="s"/>
    <arg name="detail" type="s"/>
  </signal>
  <!--
   Emitted when a device that was previously raising a data-rate warning
   no longer is — e.g. the user moved it to a faster port.
   -->
  <signal name="DataRateRestored">
    <arg name="id" type="s"/>
  </signal>
  <!--
   Number of summaries in the latest snapshot.
   -->
  <property name="DeviceCount" type="u" access="read"/>
  <!--
   Crate version, e.g. `"0.5.1"`.
   -->
  <property name="Version" type="s" access="read"/>
</interface>
"#;

    #[test]
    fn devices5_introspection_xml_is_unchanged() {
        let manager = DeviceManager::with_sysfs(crate::Sysfs::with_root("/no/such/usbeehive"));
        let state = Arc::new(Mutex::new(State::new(manager)));
        let iface = DevicesIface { state };
        let mut xml = String::new();
        zbus::object_server::Interface::introspect_to_writer(&iface, &mut xml, 0);
        assert_eq!(xml, DEVICES5_INTROSPECTION);
    }
}
