//! Plain-data summary of a USB device or Type-C port: machine keys only, English prose belongs to
//! the CLI renderer (`src/output.rs`).
//! Enums are extensible: treat an unrecognized variant as `Unknown`.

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
    /// Non-host Thunderbolt / USB4 router, id `tb:<route>` (spec 4.1 `thunderbolt_device`); not on
    /// Devices5.
    ThunderboltDevice,
    /// XDomain (host-to-host) Thunderbolt peer, id `tb:<route>` (spec 4.1 `thunderbolt_peer`); not
    /// on Devices5.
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

/// Coarse device classification for UI badging; always [`Self::Unknown`] on a Type-C port, and
/// unrecognized values must be treated as it.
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
    /// Reserved: USB-IF Video class with display-like product naming; unmatched devices fall to
    /// [`Self::Unknown`].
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

/// PD power role of a Type-C port: the current contract direction when one is active, otherwise the
/// capability.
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

/// Power flow in negotiated ceilings, not measurements ("up to N W"): `power_in_mw > 0` iff sinking
/// PD power, `power_out_mw > 0` iff sourcing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PowerSummary {
    /// Power in mW the sink requested (RDO operating power, else the PDO's); zero when not sinking
    /// or non-PD.
    pub power_in_mw: u32,
    /// Power flowing out of the host through this port, in milliwatts.
    /// Zero when not sourcing.
    pub power_out_mw: u32,
    /// Maximum power of the active PDO in mW, zero when none was inferred; above `power_in_mw`
    /// means the sink asks for less.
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
    /// Optional fine class hint (`"webcam"`, `"sd_reader"`), empty by default; advisory, never
    /// security-relevant.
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
    /// `(machine_key, value)` pairs, documented in CHANGELOG; adding a key is non-breaking,
    /// renaming or removing one breaks.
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
    /// Battery-aware charging verdict the CLI and Devices6 show; [`Self::charging_diag`] keeps the
    /// frozen Devices5 one, though the battery can change it through the UCSI distrust.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charging: Option<ChargingDiagnostic>,
    /// Negotiated link speed versus the device's BOS (`None` without one and on Type-C entries);
    /// data-side and keyed on [`Self::id`], unlike [`Self::charging_diag`].
    #[serde(default)]
    pub data_rate: Option<crate::bos::DataRateAssessment>,
    /// System battery, on every Type-C port summary while one exists; Devices5 never publishes it,
    /// though its charge power can change Devices5 contract values.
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
    /// The USB Ethernet interface this device carries, picked by [`crate::net::pick_for_usb`] when
    /// there are several.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<crate::net::NetAdapter>,
    /// Display facts of a [`Category::Display`] entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<crate::display::DisplayInfo>,
    /// Original Thunderbolt router or XDomain peer. Not serialized: Devices5 `SnapshotJson` stays
    /// byte-identical.
    #[serde(skip)]
    pub tb_router: Option<crate::thunderbolt::ThunderboltRouter>,
    /// Data-link outcome ([`crate::datalink`]) of a Type-C port and its partner's USB device; only
    /// the attached entry publishes the verdict. Not serialized (Devices5 stays byte-identical).
    #[serde(skip)]
    pub data_link: Option<crate::datalink::DataLinkVerdict>,
    /// Route of the Thunderbolt router behind this Type-C port, stored so the CLI and Devices6 read
    /// one join. Not serialized (Devices5 stays byte-identical).
    #[serde(skip)]
    pub tb_route: Option<String>,
    /// Whether this Type-C port's link runs USB4, `None` when it cannot be told; `transport.usb4`
    /// stays system-wide. Not serialized (Devices5 stays byte-identical).
    #[serde(skip)]
    pub usb4_active: Option<bool>,
    /// Graded cable trust ([`crate::trust`]) of this Type-C port. Not serialized (Devices5 stays
    /// byte-identical).
    #[serde(skip)]
    pub trust: Option<crate::trust::TrustReport>,
    /// Vendor name with its source; [`Self::vendor`] and [`Self::subtitle`] keep the Devices5
    /// strings. Not serialized (Devices5 stays byte-identical).
    #[serde(skip)]
    pub vendor_db: Option<crate::usbids::VendorName>,

    /// Over-current and re-enumeration hint, filled only with fault tracking on (the daemon). Never
    /// serialized.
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

    /// `true` when something is connected and the kernel's `power_role` is `source` (empty ports
    /// report that too; partner capabilities don't decide). Frozen Devices5 fields read as
    /// charging: use [`Self::live_status`], [`Self::live_power`], [`Self::charging_verdict`].
    pub fn is_sourcing(&self) -> bool {
        self.typec_port.as_ref().is_some_and(|p| {
            p.is_connected() && p.current_power_role().eq_ignore_ascii_case("source")
        })
    }

    /// [`Self::status`] with the live power direction: [`Status::Sourcing`] while
    /// [`Self::is_sourcing`].
    pub fn live_status(&self) -> Status {
        if self.is_sourcing() {
            Status::Sourcing
        } else {
            self.status
        }
    }

    /// [`Self::power`] with the live direction: while [`Self::is_sourcing`] the role is
    /// [`PowerRole::Source`], inbound power and contract `0`.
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

    /// The charging verdict to show; `None` while [`Self::is_sourcing`], since
    /// [`Self::charging_diag`] speaks of a charger there.
    pub fn charging_verdict(&self) -> Option<&ChargingDiagnostic> {
        if self.is_sourcing() {
            return None;
        }
        self.charging.as_ref().or(self.charging_diag.as_ref())
    }
}

/// `true` when `id` belongs on the frozen Devices5 interface (the single membership test): `tb:`
/// and `drm:` entries are Devices6-only.
pub fn is_devices5_id(id: &str) -> bool {
    !id.starts_with("tb:") && !id.starts_with("drm:")
}
