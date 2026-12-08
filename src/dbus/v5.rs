//! The frozen `org.usbeehive.Devices5` interface and its wire types.
//!
//! See the parent [`crate::dbus`] module docs for the full wire surface.
//! Nothing in this file may change a Devices5 signature (D-14): the
//! `introspection_guard` test pins the introspection XML byte for byte.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::Type;

use super::{emit, State};
use crate::diagnostic::ChargingDiagnostic;
use crate::summary::{is_devices5_id, DeviceSummary, PowerSummary};
#[cfg(test)]
use crate::sysfs::manager::DeviceManager;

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

/// The frozen Devices5 property vocabulary: the key column of
/// DBUS-V6-DESIGN-SPEC section 6.2, in the spec's row order.
///
/// [`DeviceEntry::from`] drops every summary property whose key is not
/// listed here (D-21). New properties never join this list: they are
/// Devices6 sections or CLI-only, so they cannot leak into the frozen
/// Devices5 wire.
pub const DEVICES5_PROPERTY_KEYS: [&str; 54] = [
    // `UsbDevice` and `Hub` entries (30).
    "serial",
    "mount",
    "drivers",
    "usb_max_power_ma",
    "transport.usb2",
    "transport.usb3",
    "usb_bos_container_id",
    "usb_capable_rx_lanes",
    "usb_capable_tx_lanes",
    "usb_altmode_svids",
    "usb_altmode_state",
    "usb_altmode_failure",
    "usb_bos_suppressed",
    "usb_capable_speed_mbps",
    "usb_capable_speed",
    "usb_capable_gen",
    "usb_functional_floor_mbps",
    "usb_link_verdict",
    "usb_link_degraded",
    "port.id",
    "port.peer_id",
    "port.peer_state",
    "port.connect_type",
    "hub.ports_total",
    "hub.ports_used",
    "power.source",
    "hub.power_budget_ma",
    "hub.power_committed_ma",
    "kernel.quirks",
    "product_db",
    // `TypeCPort` entries (24).
    "data_role",
    "power_mode",
    "usb_device",
    "pd_contract",
    "pd_revision",
    "plug_orientation",
    "transport.dp_altmode",
    "transport.tb",
    "transport.usb4",
    "cable_speed",
    "cable_max_current",
    "cable_max_power",
    "cable_type",
    "cable_vendor",
    "cable.trust.zero_vid",
    "cable.trust.vid_unknown",
    "cable.trust.reserved_bits",
    "cable.data_speed_limit",
    "charger_max",
    "cable.no_emarker",
    "transport.dp_advertised",
    "transport.tb_advertised",
    "cable.decode_warning",
    "cable.vpd",
];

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
            properties: s
                .properties
                .iter()
                .filter(|(key, _)| DEVICES5_PROPERTY_KEYS.contains(&key.as_str()))
                .cloned()
                .collect(),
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

// The summaries Devices5 publishes: every entry kind it knew when it froze.
// Later kinds (`tb:` Thunderbolt entries, `drm:` display entries) are
// Devices6-only, so every Devices5 list, count and JSON snapshot goes
// through this filter (D-26, D-08).
fn devices5(devices: &[DeviceSummary]) -> impl Iterator<Item = &DeviceSummary> {
    devices.iter().filter(|s| is_devices5_id(&s.id()))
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
        devices5(state.manager.devices())
            .map(DeviceEntry::from)
            .collect()
    }

    /// Helper for tests / in-process clients. Returns the exact string
    /// `SnapshotJson` returns over the wire.
    pub fn snapshot_json_string(&self) -> Result<String, serde_json::Error> {
        let state = self.state.lock().expect("state mutex poisoned");
        // Devices5 is frozen (D-17, D-08): display entries postdate it, and
        // summaries go out without the fields later phases added for
        // Devices6 and the CLI, so the payload stays byte-identical.
        let frozen: Vec<DeviceSummary> = devices5(state.manager.devices())
            .cloned()
            .map(|mut s| {
                s.battery = None;
                s.charging = None;
                s
            })
            .collect();
        serde_json::to_string(&frozen)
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
    //
    // Plain comment, not doc: the doc comment above is part of the frozen
    // introspection XML (D-14). Devices5 `Refresh` still emits no Devices5
    // signal, but it sends the Devices6 plan (`DevicesChanged`,
    // `VerdictChanged`, reason `refresh`) for the transitions it consumed,
    // so Devices6 `Generation` never advances without a signal. The
    // `signal_emitter` parameter is not a D-Bus argument.
    async fn refresh(&mut self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) -> u32 {
        emit::refresh_and_send(&self.state, &emitter, |state| {
            let first = state.generation == 0;
            let diff = state.refresh();
            let signals = if first {
                Vec::new()
            } else {
                emit::plan_v6(state, &diff, emit::Origin::Method)
            };
            (signals, devices5(state.manager.devices()).count() as u32)
        })
        .await
    }

    /// Crate version, e.g. `"0.5.1"`.
    #[zbus(property)]
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_string()
    }

    /// Number of summaries in the latest snapshot.
    #[zbus(property)]
    fn device_count(&self) -> u32 {
        devices5(
            self.state
                .lock()
                .expect("state mutex poisoned")
                .manager
                .devices(),
        )
        .count() as u32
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

/// D-21: the Devices5 `properties` bag carries only the section 6.2 keys.
#[cfg(test)]
mod allowlist_tests {
    use super::*;
    use std::collections::BTreeSet;

    use crate::usb::UsbDevice;

    /// Keys later plans add to the model; they must never reach Devices5.
    const UNLISTED: [&str; 2] = ["topology.hub_depth_raw", "usb_link_limited_by"];

    fn summary_with(properties: Vec<(String, String)>) -> DeviceSummary {
        let mut s = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            ..Default::default()
        });
        s.properties = properties;
        s
    }

    #[test]
    fn allowlist_holds_54_distinct_keys() {
        let distinct: BTreeSet<&str> = DEVICES5_PROPERTY_KEYS.iter().copied().collect();
        assert_eq!(DEVICES5_PROPERTY_KEYS.len(), 54);
        assert_eq!(distinct.len(), DEVICES5_PROPERTY_KEYS.len());
        for key in UNLISTED {
            assert!(!distinct.contains(key), "{key} must not be a Devices5 key");
        }
    }

    #[test]
    fn unlisted_keys_are_dropped_and_listed_keys_keep_the_summary_order() {
        // Summary order: the allowlist reversed, with the unlisted keys
        // spliced into the middle and at the end.
        let mut props: Vec<(String, String)> = DEVICES5_PROPERTY_KEYS
            .iter()
            .rev()
            .map(|k| (k.to_string(), format!("v-{k}")))
            .collect();
        props.insert(20, (UNLISTED[0].into(), "3".into()));
        props.push((UNLISTED[1].into(), "hub".into()));

        let e = DeviceEntry::from(&summary_with(props.clone()));

        let expected: Vec<(String, String)> = props
            .into_iter()
            .filter(|(k, _)| !UNLISTED.contains(&k.as_str()))
            .collect();
        assert_eq!(e.properties.len(), 54);
        assert_eq!(e.properties, expected);
    }

    #[test]
    fn a_summary_with_only_unlisted_keys_yields_no_properties() {
        let props = UNLISTED
            .iter()
            .map(|k| (k.to_string(), "x".to_string()))
            .collect();
        let e = DeviceEntry::from(&summary_with(props));
        assert!(e.properties.is_empty());
    }

    /// D-08: `DeviceCount` (and `Refresh`'s count, same filter) leaves
    /// display entries out.
    #[test]
    fn device_count_leaves_displays_out() {
        use crate::sysfs::reader::tempdir_lite::TmpDir;
        let tmp = TmpDir::new("v5-display-count");
        let dir = tmp.path().join("class/drm/card1-HDMI-A-1");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("status"), "connected\n").unwrap();
        let mgr = DeviceManager::with_sysfs(crate::Sysfs::with_root(tmp.path()));
        let state = Arc::new(Mutex::new(State::new(mgr)));
        state.lock().unwrap().refresh();
        assert_eq!(state.lock().unwrap().manager.devices().len(), 1);
        let iface = DevicesIface { state };
        assert_eq!(iface.device_count(), 0);
        assert!(iface.snapshot_entries().is_empty());
        assert_eq!(iface.snapshot_json_string().unwrap(), "[]");
    }
}
