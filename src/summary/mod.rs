//! Plain-data summary of a USB device or Type-C port.
//!
//! [`DeviceSummary`] is the structured façade most consumers reach for. It
//! carries a coarse classification (`category`, `device_class`,
//! `device_subclass`, `status`), the universal identity fields
//! (`vendor`, `product`, `vendor_id`, `product_id`, `primary_driver`), the
//! per-port/per-device transport stats (`link_speed_mbps`, `usb_version`,
//! `power`, `charging_diag`), and a `properties` list of `(machine_key,
//! value)` pairs for everything that doesn't fit a typed field.
//!
//! Owner of English display prose is the CLI text renderer
//! (`src/output.rs`) — `DeviceSummary` carries machine keys only. UI
//! clients translate keys to localized strings.
//!
//! Enums are extensible: adding a new `DeviceClass` / `Status` /
//! `PowerRole` variant is a non-breaking change. Consumers MUST treat
//! any unrecognized variant as `Unknown` / fall back to category-based
//! behavior.
//!
//! The builders live in submodules: `usb` builds USB device summaries
//! ([`DeviceSummary::from_usb_device`], [`classify_usb`]) and `typec`
//! builds Type-C port summaries ([`DeviceSummary::from_typec_port`]).

use serde::Serialize;

use crate::cable::CableInfo;
use crate::diagnostic::ChargingDiagnostic;
use crate::power::PowerDeliveryPort;
use crate::typec::TypeCPort;
use crate::usb::UsbDevice;

mod context;
mod thunderbolt;
mod typec;
mod usb;

pub use context::BuildContext;
pub(crate) use typec::{cable_identity, ucsi_contract_trust};
// Only the sysfs snapshot builder filters distrusted UCSI readings.
#[cfg(feature = "sysfs")]
pub(crate) use typec::distrusted_ucsi_reading;
pub use usb::classify_usb;

/// High-level grouping a [`DeviceSummary`] belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Category {
    /// Plain USB peripheral.
    UsbDevice,
    /// USB Type-C port (with or without a partner attached).
    TypeCPort,
    /// USB hub (`device_class == 0x09`).
    Hub,
    /// External monitor on a DRM connector (`drm:` ids, see
    /// [`crate::display`]).
    Display,
    /// Non-host Thunderbolt / USB4 router, id `tb:<route>` (spec 4.1
    /// `thunderbolt_device`). Not published on Devices5.
    ThunderboltDevice,
    /// XDomain (host-to-host) Thunderbolt peer, id `tb:<route>` (spec 4.1
    /// `thunderbolt_peer`). Not published on Devices5.
    ThunderboltPeer,
}

/// Connection / power flow status surfaced to the UI layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Status {
    /// Type-C port with nothing attached.
    Empty,
    /// Attached (no active PD contract, or USB device).
    Connected,
    /// Attached and we are sinking PD power from this port.
    Charging,
    /// Attached and we are sourcing PD power through this port to a
    /// downstream device (e.g. host charging a phone).
    Sourcing,
}

/// Coarse device classification for UI badging / sorting / search.
///
/// Adding a new variant is non-breaking. UI consumers must treat any
/// unrecognized value as [`Self::Unknown`]. When [`DeviceSummary::category`]
/// is [`Category::TypeCPort`], `device_class` is always [`Self::Unknown`]
/// — Type-C ports don't get a device class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DeviceClass {
    /// USB-IF HID keyboard.
    Keyboard,
    /// USB-IF HID mouse.
    Mouse,
    /// HID device with `tablet` / `digitizer` / `pen` in the product name.
    InputTablet,
    /// HID device with `gamepad` / `joystick` / `controller` in the product name.
    Gamepad,
    /// USB-IF Mass Storage (0x08).
    Storage,
    /// USB-IF Video class with display-like product naming. Reserved —
    /// day-one fidelity is low; unmatched devices fall to [`Self::Unknown`].
    Display,
    /// USB-IF Audio (0x01).
    Audio,
    /// USB-IF Video (0x0E), camera variant.
    Camera,
    /// USB-IF Video (0x0E) with product-string match for capture cards.
    VideoCapture,
    /// USB-IF Printer (0x07).
    Printer,
    /// iPhones (Apple VID + product) and Android handsets — detected via
    /// product-string `android`, ADB/PTP+vendor-class interface signatures,
    /// or a phone-VID allowlist paired with PTP / MTP-shaped functions.
    Phone,
    /// USB-IF Hub (0x09).
    Hub,
    /// CDC Ethernet (0x02/0x06) or vendor-specific NIC driver.
    NetworkWired,
    /// USB-IF Wireless (0xE0) excluding Bluetooth subclass.
    NetworkWireless,
    /// FIDO / U2F / smartcard token (Yubico, Nitrokey, Titan, Solo, …).
    SecurityKey,
    /// USB-IF Smart Card / CCID (0x0B).
    SmartcardReader,
    /// USB-IF Wireless (0xE0) Radio Frequency subclass 0x01 / protocol 0x01.
    Bluetooth,
    /// CDC ACM (0x02/0x02) or vendor-specific USB-UART
    /// (FTDI, CP210x, CH340/CH341, PL2303, TI, MOS).
    Serial,
    /// Fallthrough — classification could not narrow the device.
    Unknown,
}

/// PD power-role for a Type-C port. Reflects the **current contract
/// direction** when one is active; otherwise reflects capability.
///
/// - `Sink` / `Source` — active contract in that direction
/// - `DualRole` — port is dual-role-capable but no active contract
/// - `Unknown` — port has no PD info (e.g. a plain USB-A device)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PowerRole {
    /// We are sourcing power out through this port.
    Source,
    /// We are sinking power in through this port (i.e. being charged).
    Sink,
    /// Port is dual-role-capable, no active contract.
    DualRole,
    /// No PD information.
    Unknown,
}

/// Per-entry power flow summary.
///
/// Invariant: `power_in_mw > 0` ⟺ "this port is actively sinking PD
/// power right now". `power_out_mw > 0` ⟺ "this port is actively
/// sourcing PD power right now". Both zero for non-PD-capable entries
/// (plain USB devices, hubs). For plain USB device descriptor draw see
/// the `usb_max_power_ma` entry in [`DeviceSummary::properties`].
///
/// All wattages here are *negotiated ceilings*, not measurements — UCSI
/// publishes the PD contract's operating point, never a metered flow.
/// Render them as "up to N W".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PowerSummary {
    /// Power the sink requested from this port, in milliwatts. This is
    /// the RDO operating power (a declared draw ceiling) when the UCSI
    /// reading is available, falling back to the active / advertised PDO
    /// power. Zero when not sinking, or for non-PD entries.
    pub power_in_mw: u32,
    /// Power flowing out of the host through this port, in milliwatts.
    /// Zero when not sourcing.
    pub power_out_mw: u32,
    /// Maximum power of the *active PDO* — what the negotiated contract
    /// allows, in milliwatts. Zero when no active contract could be
    /// inferred. When `contract_mw > power_in_mw` the sink is asking for
    /// less than the contract permits (sink-side limit, not cable/port).
    pub contract_mw: u32,
    /// Current contract direction (or capability when no contract).
    pub power_role: PowerRole,
}

impl Default for PowerSummary {
    fn default() -> Self {
        PowerSummary {
            power_in_mw: 0,
            power_out_mw: 0,
            contract_mw: 0,
            power_role: PowerRole::Unknown,
        }
    }
}

/// One renderable summary entry.
#[derive(Debug, Clone, Serialize)]
pub struct DeviceSummary {
    /// High-level grouping for color/iconography.
    pub category: Category,
    /// Coarse device classification. [`DeviceClass::Unknown`] when this
    /// is a [`Category::TypeCPort`] or classification couldn't narrow.
    pub device_class: DeviceClass,
    /// Optional fine-grain class hint (`"webcam"` / `"capture"` /
    /// `"sd_reader"` / …). Advisory only; UIs that don't care ignore it.
    /// Empty string by default. Never carries security-relevant info.
    pub device_subclass: String,
    /// Connection / power flow state, as Devices5 publishes it (frozen);
    /// see [`Self::live_status`].
    pub status: Status,
    /// Single-line title (e.g. `"USB-C Port 0"` or the product string).
    pub headline: String,
    /// Single-line subtitle (vendor + class).
    pub subtitle: String,
    /// Suggested freedesktop icon name.
    pub icon: String,
    /// USB descriptor `iManufacturer` (or vendor-DB fallback). Empty
    /// when both fail.
    pub vendor: String,
    /// USB descriptor `iProduct`. Empty when unset.
    pub product: String,
    /// `idVendor`. Zero for non-USB entries.
    pub vendor_id: u16,
    /// `idProduct`. Zero for non-USB entries.
    pub product_id: u16,
    /// Kernel driver bound to the device's first interface. Empty when
    /// no driver is bound — a meaningful UI signal.
    pub primary_driver: String,
    /// `(machine_key, value)` pairs for attributes that don't fit a typed
    /// field. Adding new keys is non-breaking; renaming or removing is
    /// breaking. Key vocabulary is daemon-owned and documented in
    /// CHANGELOG.
    pub properties: Vec<(String, String)>,
    /// Negotiated link speed in **Mbps**. Zero when unknown.
    pub link_speed_mbps: u32,
    /// Canonical USB version short form (`"2.0"`, `"3.2"`, `"4.0"`).
    /// Empty when unknown.
    pub usb_version: String,
    /// Power flow summary, as Devices5 publishes it (frozen); see
    /// [`Self::live_power`].
    pub power: PowerSummary,
    /// Computed charging diagnostic. Present only when the port is
    /// actively sinking PD power.
    pub charging_diag: Option<ChargingDiagnostic>,
    /// The battery-aware charging verdict
    /// ([`ChargingDiagnostic::evaluate_with_battery`]) that the CLI and
    /// Devices6 show. [`Self::charging_diag`] keeps the frozen Devices5
    /// classifier and wording, but is computed after the UCSI distrust, so
    /// on affected hardware the battery's charge power can change it too.
    /// `None` when no charging verdict applies; left out of the JSON then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charging: Option<ChargingDiagnostic>,
    /// Computed **data-rate** assessment — negotiated link speed versus what
    /// the device's BOS says it can do. Present only for USB devices that
    /// published a Binary Object Store; `None` on USB 2.0-only devices and
    /// on every Type-C port entry.
    ///
    /// Deliberately separate from [`Self::charging_diag`]: that one is
    /// power-side and keyed on Type-C port numbers, this one is data-side
    /// and keyed on the summary [`Self::id`]. See [`crate::bos`].
    #[serde(default)]
    pub data_rate: Option<crate::bos::DataRateAssessment>,
    /// The system battery state, set on every [`Category::TypeCPort`]
    /// summary while a system battery exists and `None` otherwise (and
    /// always `None` on USB device summaries). Feeds Devices6 (the
    /// `battery` section), the CLI model dump and the Devices6 change
    /// fingerprint; Devices5 never publishes it (its charge power can still
    /// change Devices5 contract values on a UCSI port, see
    /// [`crate::battery`]). Left out of the JSON when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery: Option<crate::battery::BatteryState>,

    /// Original USB device, if this summary describes one.
    pub usb_device: Option<UsbDevice>,
    /// Original Type-C port, if this summary describes one.
    pub typec_port: Option<TypeCPort>,
    /// Companion PD port for `typec_port`.
    pub power_delivery: Option<PowerDeliveryPort>,
    /// Decoded cable info attached to `typec_port`.
    pub cable: Option<CableInfo>,
    /// The USB Ethernet interface this USB device carries, if any (see
    /// [`crate::net`]). When one USB device carries more than one, the pick
    /// is [`crate::net::pick_for_usb`]'s. Absent from JSON when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<crate::net::NetAdapter>,
    /// Display facts, if this summary describes an external monitor
    /// ([`Category::Display`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<crate::display::DisplayInfo>,
    /// Original Thunderbolt router or XDomain peer, if this summary
    /// describes one. Not serialized: Devices5 `SnapshotJson` stays
    /// byte-identical (TB entries are not on Devices5 at all).
    #[serde(skip)]
    pub tb_router: Option<crate::thunderbolt::ThunderboltRouter>,
    /// Per-port data-link outcome ([`crate::datalink`]): set on a Type-C
    /// port entry and on the USB device its partner enumerated as. Only the
    /// attached entry publishes it as a `data_link` verdict (D-04). Not
    /// serialized: Devices5 `SnapshotJson` stays byte-identical.
    #[serde(skip)]
    pub data_link: Option<crate::datalink::DataLinkVerdict>,
    /// Route of the Thunderbolt router attached through this Type-C port
    /// ([`crate::topology::Topology::router_for_typec`]), stored at build
    /// time so the CLI and Devices6 `topology.via` read one join. Not
    /// serialized: Devices5 `SnapshotJson` stays byte-identical.
    #[serde(skip)]
    pub tb_route: Option<String>,
    /// Whether the link of this Type-C port runs USB4
    /// ([`crate::topology::Topology::usb4_active`]), stored at build time so
    /// Devices6 `typec.usb4_active` and the CLI's text views read one
    /// answer. `None` without a partner or a topology, when it cannot be
    /// told, and on every other entry. The property `transport.usb4`, in
    /// Devices5 and the CLI JSON, stays the system-wide signal. Not
    /// serialized: Devices5 `SnapshotJson` stays byte-identical.
    #[serde(skip)]
    pub usb4_active: Option<bool>,
    /// Graded trust of the cable on this Type-C port ([`crate::trust`]),
    /// computed once from the cable facts and [`Self::data_link`]; read by
    /// the CLI, the CLI JSON and Devices6. Not serialized: Devices5
    /// `SnapshotJson` stays byte-identical.
    #[serde(skip)]
    pub trust: Option<crate::trust::TrustReport>,
    /// The vendor name with its source ([`crate::usbids`]): the
    /// iManufacturer string, the system `usb.ids`, the built-in table or a
    /// kernel name. Devices6 `identity.vendor` / `identity.vendor_source`
    /// and the CLI read it; [`Self::vendor`] and [`Self::subtitle`] keep
    /// the Devices5 strings. Not serialized: Devices5 `SnapshotJson` stays
    /// byte-identical.
    #[serde(skip)]
    pub vendor_db: Option<crate::usbids::VendorName>,

    /// Mid-session fault hint (LIVE-02): over-current events and
    /// re-enumerations since the connection was first seen. Filled by
    /// `DeviceManager` only when fault tracking is enabled (the daemon);
    /// `None` in the one-shot CLI. Never serialized, so CLI JSON,
    /// `SnapshotJson` and the goldens do not change.
    #[serde(skip)]
    pub fault: Option<crate::fault::FaultHint>,
}

impl DeviceSummary {
    /// Stable identifier suitable for diffing two snapshots.
    pub fn id(&self) -> String {
        if let Some(p) = &self.typec_port {
            format!("typec:{}", p.port_name)
        } else if let Some(d) = &self.usb_device {
            format!("usb:{}", d.bus_port)
        } else if let Some(d) = &self.display {
            format!("drm:{}", d.drm_name)
        } else if let Some(r) = &self.tb_router {
            format!("tb:{}", r.route)
        } else {
            String::new()
        }
    }

    /// `true` when this machine powers what is attached to this Type-C port:
    /// something is connected and the kernel's `power_role` is `source`.
    ///
    /// The kernel role decides, not the partner's capabilities: a dual-role
    /// partner (a phone, a power bank) publishes source PDOs while this
    /// machine powers it. An empty port is never sourcing, although kernels
    /// report `[source] sink` for one.
    ///
    /// [`Self::status`], [`Self::power`] and [`Self::charging_diag`] keep
    /// the frozen Devices5 values, which read as charging on such a port.
    /// Devices6 and the CLI go through [`Self::live_status`],
    /// [`Self::live_power`] and [`Self::charging_verdict`] instead.
    pub fn is_sourcing(&self) -> bool {
        self.typec_port.as_ref().is_some_and(|p| {
            p.is_connected() && p.current_power_role().eq_ignore_ascii_case("source")
        })
    }

    /// [`Self::status`] with the live power direction:
    /// [`Status::Sourcing`] while [`Self::is_sourcing`]. `status` itself
    /// keeps the frozen Devices5 value.
    pub fn live_status(&self) -> Status {
        if self.is_sourcing() {
            Status::Sourcing
        } else {
            self.status
        }
    }

    /// [`Self::power`] with the live power direction: while
    /// [`Self::is_sourcing`] the role is [`PowerRole::Source`] and nothing
    /// flows in, so the inbound power and the contract are `0`. `power`
    /// itself keeps the frozen Devices5 values.
    pub fn live_power(&self) -> PowerSummary {
        if self.is_sourcing() {
            PowerSummary {
                power_in_mw: 0,
                power_out_mw: self.power.power_out_mw,
                contract_mw: 0,
                power_role: PowerRole::Source,
            }
        } else {
            self.power
        }
    }

    /// The charging verdict to show: [`Self::charging`], or
    /// [`Self::charging_diag`] for a summary built without it. `None` while
    /// [`Self::is_sourcing`]: `charging_diag` keeps the frozen Devices5
    /// value there, which speaks of a charger.
    pub fn charging_verdict(&self) -> Option<&ChargingDiagnostic> {
        if self.is_sourcing() {
            return None;
        }
        self.charging.as_ref().or(self.charging_diag.as_ref())
    }
}

/// `true` when the entry with summary id `id` belongs on the deprecated,
/// frozen Devices5 interface. The single Devices5 membership test: every
/// Devices5 list, count, JSON snapshot and signal plan filters on it.
/// Entry kinds added after Devices5 froze (`tb:` Thunderbolt entries,
/// `drm:` display entries) are Devices6-only. A removed id has no summary
/// left to ask, so the test goes by the id prefix alone.
pub fn is_devices5_id(id: &str) -> bool {
    !id.starts_with("tb:") && !id.starts_with("drm:")
}
