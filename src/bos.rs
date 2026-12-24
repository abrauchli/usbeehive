//! Binary Object Store (BOS) descriptor decoding.
//!
//! `/sys/bus/usb/devices/<dev>/bos_descriptors` is a raw binary blob holding
//! the device's Binary Object Store — the set of USB 3.x *Device Capability*
//! descriptors the device published at enumeration. Where `speed`, `rx_lanes`
//! and `tx_lanes` report what the link **negotiated**, the BOS reports what
//! the device is **capable of**, independent of the port it happens to be
//! plugged into.
//!
//! Everything here is pure: [`parse`] takes `&[u8]` and does no IO, so the
//! module is compiled in every feature configuration (alongside [`crate::pd`]
//! and [`crate::usb`]).
//!
//! # Absence is normal
//!
//! USB 2.0-only devices publish no BOS at all and the sysfs file simply does
//! not exist. Callers get `None` — never an error.
//!
//! # Robustness
//!
//! Blobs come from untrusted hardware. [`parse`] never panics and never
//! loops: a descriptor claiming `bLength < 3` (including the pathological
//! `0`) terminates the walk, as does any descriptor that would run past the
//! end of the blob. Whatever was decoded before the fault is returned with
//! [`BosDescriptors::truncated`] set.
//!
//! ```
//! use usbeehive::bos;
//!
//! // Real blob from a "USB 10/100/1000 LAN" adapter.
//! let blob = [
//!     0x05, 0x0f, 0x16, 0x00, 0x02, // BOS header: 2 capabilities
//!     0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, // USB 2.0 Extension
//!     0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07, // SuperSpeed
//! ];
//! let bos = bos::parse(&blob).unwrap();
//! assert_eq!(bos.capabilities.len(), 2);
//! // Advertises SuperSpeed …
//! assert_eq!(bos.max_capable_mbps(), 5_000);
//! // … but declares full functionality already at High Speed.
//! assert_eq!(bos.functional_floor_mbps(), Some(480));
//! ```

use serde::Serialize;

use crate::topology::Topology;
use crate::usb::UsbDevice;
use crate::verdict::Culprit;

/// `bDescriptorType` of the BOS root descriptor.
const DT_BOS: u8 = 0x0F;
/// `bDescriptorType` of every Device Capability descriptor inside a BOS.
const DT_DEVICE_CAPABILITY: u8 = 0x10;

/// Length of the BOS root descriptor itself.
const BOS_HEADER_LEN: usize = 5;

/// Hard ceiling on the number of capability descriptors decoded from one
/// blob. A well-formed BOS holds a handful; the cap is belt-and-braces
/// against a hostile blob, on top of the strictly-increasing offset walk.
const MAX_CAPABILITIES: usize = 64;

/// `bDevCapabilityType` values decoded into typed variants.
const CAP_USB_2_0_EXTENSION: u8 = 0x02;
const CAP_SUPERSPEED_USB: u8 = 0x03;
const CAP_CONTAINER_ID: u8 = 0x04;
const CAP_SUPERSPEED_PLUS: u8 = 0x0A;
const CAP_BILLBOARD: u8 = 0x0D;

/// Fixed part of a Billboard Capability descriptor, measured from `bLength`
/// (i.e. including the 3-byte descriptor prefix). Alternate-mode entries
/// follow, 4 bytes each.
const BILLBOARD_FIXED_LEN: usize = 44;
/// Size of one Billboard alternate-mode entry
/// (`wSVID`, `bAlternateOrUSB4Mode`, `iAlternateOrUSB4ModeString`).
const BILLBOARD_ALT_MODE_LEN: usize = 4;
/// Offset of `bmConfigured` within the descriptor body (post-3-byte prefix).
const BILLBOARD_BM_CONFIGURED_OFF: usize = 5;
/// `bmConfigured` is a 32-byte array holding 2 status bits per mode.
const BILLBOARD_BM_CONFIGURED_LEN: usize = 32;

/// Low Speed (1.5 Mbps) as this crate stores it: the speed fields hold whole
/// Mbps, so it is `2`, the lower bound of [`crate::usb::LinkSpeed::Low`].
/// Used for `wSpeedsSupported` bit 0 and for the sysfs `speed` text `1.5`.
pub(crate) const SPEED_LOW_MBPS: u32 = 2;
const SPEED_FULL_MBPS: u32 = 12;
const SPEED_HIGH_MBPS: u32 = 480;
const SPEED_GEN1_MBPS: u32 = 5_000;

/// Decoded USB 2.0 Extension capability (`bDevCapabilityType == 0x02`).
///
/// Describes Link Power Management support. Carries no data-rate
/// information; decoded because it is the most common capability and
/// swallowing it as `Other` would lose the LPM/BESL detail.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Usb2Extension {
    /// Raw `bmAttributes` (little-endian u32) as published.
    pub bm_attributes: u32,
    /// Bit 1 — Link Power Management supported.
    pub lpm: bool,
    /// Bit 2 — BESL and Alternate HIRD definitions supported.
    pub besl: bool,
    /// Bit 3 — the `baseline_besl` field carries a valid value.
    pub baseline_besl_valid: bool,
    /// Bit 4 — the `deep_besl` field carries a valid value.
    pub deep_besl_valid: bool,
    /// Bits 11:8 — recommended Baseline BESL value.
    pub baseline_besl: u8,
    /// Bits 15:12 — recommended Deep BESL value.
    pub deep_besl: u8,
}

impl Usb2Extension {
    fn from_bits(bm_attributes: u32) -> Self {
        Usb2Extension {
            bm_attributes,
            lpm: bm_attributes & (1 << 1) != 0,
            besl: bm_attributes & (1 << 2) != 0,
            baseline_besl_valid: bm_attributes & (1 << 3) != 0,
            deep_besl_valid: bm_attributes & (1 << 4) != 0,
            baseline_besl: ((bm_attributes >> 8) & 0xF) as u8,
            deep_besl: ((bm_attributes >> 12) & 0xF) as u8,
        }
    }
}

/// Decoded SuperSpeed USB Device Capability (`bDevCapabilityType == 0x03`).
///
/// This is the descriptor that answers "what speeds can this device do at
/// all", via the `wSpeedsSupported` bitmap, *and* "what is the slowest speed
/// at which the vendor considers the device fully functional", via
/// `bFunctionalitySupport`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct SuperSpeedCapability {
    /// `bmAttributes` bit 1 — Latency Tolerance Messaging capable.
    pub ltm_capable: bool,
    /// Raw `wSpeedsSupported` bitmap. Bit 0 = low, 1 = full, 2 = high,
    /// 3 = SuperSpeed Gen 1 x1.
    pub speeds_supported: u16,
    /// `bFunctionalitySupport` — the **bit position** in `speeds_supported`
    /// of the lowest speed at which all device functionality is available.
    pub functionality_support: u8,
    /// `bU1DevExitLat`, in microseconds.
    pub u1_dev_exit_lat_us: u8,
    /// `wU2DevExitLat`, in microseconds.
    pub u2_dev_exit_lat_us: u16,
}

impl SuperSpeedCapability {
    /// Bit 0 — Low Speed supported.
    pub fn supports_low(&self) -> bool {
        self.speeds_supported & (1 << 0) != 0
    }
    /// Bit 1 — Full Speed supported.
    pub fn supports_full(&self) -> bool {
        self.speeds_supported & (1 << 1) != 0
    }
    /// Bit 2 — High Speed supported.
    pub fn supports_high(&self) -> bool {
        self.speeds_supported & (1 << 2) != 0
    }
    /// Bit 3 — SuperSpeed (Gen 1 x1, 5 Gbps) supported.
    pub fn supports_gen1(&self) -> bool {
        self.speeds_supported & (1 << 3) != 0
    }

    /// Highest speed in `wSpeedsSupported`, in Mbps. Zero when the bitmap is
    /// empty or holds only bits this decoder does not recognise.
    pub fn max_speed_mbps(&self) -> u32 {
        if self.supports_gen1() {
            SPEED_GEN1_MBPS
        } else if self.supports_high() {
            SPEED_HIGH_MBPS
        } else if self.supports_full() {
            SPEED_FULL_MBPS
        } else if self.supports_low() {
            SPEED_LOW_MBPS
        } else {
            0
        }
    }

    /// The vendor's declared floor for *full* functionality, in Mbps.
    ///
    /// `bFunctionalitySupport` is a bit index into `wSpeedsSupported`.
    /// Returns `None` when the index does not name a speed this decoder
    /// knows, or when the corresponding `wSpeedsSupported` bit is not
    /// actually set (a self-contradictory descriptor we refuse to trust).
    pub fn functional_floor_mbps(&self) -> Option<u32> {
        let mbps = match self.functionality_support {
            0 => SPEED_LOW_MBPS,
            1 => SPEED_FULL_MBPS,
            2 => SPEED_HIGH_MBPS,
            3 => SPEED_GEN1_MBPS,
            _ => return None,
        };
        if self.speeds_supported & (1 << self.functionality_support) == 0 {
            return None;
        }
        Some(mbps)
    }
}

/// `LSE` — the exponent applied to a sublink's Lane Speed Mantissa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LaneSpeedExponent {
    /// Mantissa is in bits per second.
    Bps,
    /// Mantissa is in kilobits per second.
    Kbps,
    /// Mantissa is in megabits per second.
    Mbps,
    /// Mantissa is in gigabits per second.
    Gbps,
}

impl LaneSpeedExponent {
    fn from_bits(bits: u8) -> Self {
        match bits & 0x3 {
            0 => LaneSpeedExponent::Bps,
            1 => LaneSpeedExponent::Kbps,
            2 => LaneSpeedExponent::Mbps,
            _ => LaneSpeedExponent::Gbps,
        }
    }
}

/// `ST` — whether a sublink speed attribute describes the receive or the
/// transmit direction, and whether the link is symmetric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SublinkType {
    /// Symmetric link, receive direction.
    SymmetricRx,
    /// Symmetric link, transmit direction.
    SymmetricTx,
    /// Asymmetric link, receive direction.
    AsymmetricRx,
    /// Asymmetric link, transmit direction.
    AsymmetricTx,
}

impl SublinkType {
    fn from_bits(bits: u8) -> Self {
        // bit 0 of the field: 0 = symmetric, 1 = asymmetric.
        // bit 1 of the field: 0 = receive,   1 = transmit.
        match bits & 0x3 {
            0b00 => SublinkType::SymmetricRx,
            0b01 => SublinkType::AsymmetricRx,
            0b10 => SublinkType::SymmetricTx,
            _ => SublinkType::AsymmetricTx,
        }
    }

    /// `true` for the two transmit variants.
    pub fn is_tx(self) -> bool {
        matches!(self, SublinkType::SymmetricTx | SublinkType::AsymmetricTx)
    }

    /// `true` for the two receive variants.
    pub fn is_rx(self) -> bool {
        !self.is_tx()
    }
}

/// `LP` — the link protocol a sublink speed attribute applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LinkProtocol {
    /// SuperSpeed (Gen 1 signalling).
    SuperSpeed,
    /// SuperSpeedPlus (Gen 2 and later signalling).
    SuperSpeedPlus,
    /// Reserved encoding this decoder does not recognise.
    Reserved(u8),
}

impl LinkProtocol {
    fn from_bits(bits: u8) -> Self {
        match bits & 0x3 {
            0 => LinkProtocol::SuperSpeed,
            1 => LinkProtocol::SuperSpeedPlus,
            other => LinkProtocol::Reserved(other),
        }
    }
}

/// One 32-bit entry of the SuperSpeedPlus `bmSublinkSpeedAttr[]` array.
///
/// This array is the only honest way to tell Gen 1x2 (two 5 Gbps lanes)
/// from Gen 2x1 (one 10 Gbps lane): both aggregate to 10 Gbps and both are
/// reported as `speed == 10000` by sysfs, but their per-lane mantissa and
/// lane counts differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SublinkSpeedAttribute {
    /// Bits 3:0 — Sublink Speed Attribute ID, referenced by
    /// [`SuperSpeedPlusCapability::min_functional_ssid`] and by the pairing
    /// of Rx/Tx entries.
    pub ssid: u8,
    /// Bits 5:4 — Lane Speed Exponent.
    pub exponent: LaneSpeedExponent,
    /// Bits 7:6 — Sublink Type (direction + symmetry).
    pub sublink_type: SublinkType,
    /// Bits 15:14 — Link Protocol.
    pub protocol: LinkProtocol,
    /// Bits 31:16 — Lane Speed Mantissa.
    pub mantissa: u16,
}

impl SublinkSpeedAttribute {
    fn from_bits(raw: u32) -> Self {
        SublinkSpeedAttribute {
            ssid: (raw & 0xF) as u8,
            exponent: LaneSpeedExponent::from_bits(((raw >> 4) & 0x3) as u8),
            sublink_type: SublinkType::from_bits(((raw >> 6) & 0x3) as u8),
            protocol: LinkProtocol::from_bits(((raw >> 14) & 0x3) as u8),
            mantissa: ((raw >> 16) & 0xFFFF) as u16,
        }
    }

    /// Speed of a **single lane** of this sublink, in Mbps. Saturates rather
    /// than overflowing on an absurd mantissa.
    pub fn lane_speed_mbps(&self) -> u32 {
        let m = self.mantissa as u64;
        let mbps = match self.exponent {
            LaneSpeedExponent::Bps => m / 1_000_000,
            LaneSpeedExponent::Kbps => m / 1_000,
            LaneSpeedExponent::Mbps => m,
            LaneSpeedExponent::Gbps => m.saturating_mul(1_000),
        };
        mbps.min(u32::MAX as u64) as u32
    }
}

/// Decoded SuperSpeedPlus USB Device Capability
/// (`bDevCapabilityType == 0x0A`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SuperSpeedPlusCapability {
    /// `bmAttributes` bits 4:0 (`SSAC`) **+ 1** — the number of entries the
    /// descriptor claims for `sublink_attrs`.
    pub sublink_speed_attr_count: u8,
    /// `bmAttributes` bits 8:5 (`SSIC`) **+ 1** — the number of distinct
    /// Sublink Speed IDs used.
    pub sublink_speed_id_count: u8,
    /// `wFunctionalitySupport` bits 3:0 — the `ssid` of the lowest sublink
    /// speed needed for full device functionality.
    pub min_functional_ssid: u8,
    /// `wFunctionalitySupport` bits 11:8 — minimum receive lane count.
    pub min_rx_lane_count: u8,
    /// `wFunctionalitySupport` bits 15:12 — minimum transmit lane count.
    pub min_tx_lane_count: u8,
    /// Decoded `bmSublinkSpeedAttr[]`. May hold fewer entries than
    /// `sublink_speed_attr_count` claims when the blob was truncated.
    pub sublink_attrs: Vec<SublinkSpeedAttribute>,
}

impl SuperSpeedPlusCapability {
    /// Fastest single-lane speed advertised, in Mbps (both directions
    /// considered). Zero when the attribute array is empty.
    pub fn max_lane_speed_mbps(&self) -> u32 {
        self.sublink_attrs
            .iter()
            .map(|a| a.lane_speed_mbps())
            .max()
            .unwrap_or(0)
    }

    /// Lane count to pair with [`Self::max_lane_speed_mbps`] — the smaller of
    /// the declared minimum Rx and Tx lane counts, floored at 1 so a
    /// descriptor that leaves the field zero still yields a usable figure.
    pub fn effective_lane_count(&self) -> u32 {
        let rx = self.min_rx_lane_count.max(1) as u32;
        let tx = self.min_tx_lane_count.max(1) as u32;
        rx.min(tx)
    }

    /// Aggregate capability across all lanes, in Mbps.
    pub fn max_capable_mbps(&self) -> u32 {
        self.max_lane_speed_mbps()
            .saturating_mul(self.effective_lane_count())
    }

    /// USB-IF generation label — `"Gen 1x1"`, `"Gen 1x2"`, `"Gen 2x1"`,
    /// `"Gen 2x2"`, `"Gen 3x1"`, `"Gen 3x2"` — or `None` when the per-lane
    /// speed is not one this decoder can name.
    ///
    /// This is the whole point of decoding the sublink array: `Gen 1x2` and
    /// `Gen 2x1` both aggregate to 10 Gbps and are indistinguishable from
    /// sysfs `speed` alone.
    pub fn gen_label(&self) -> Option<String> {
        let lanes = self.effective_lane_count();
        let gen = match self.max_lane_speed_mbps() {
            5_000 => 1,
            10_000 => 2,
            20_000 => 3,
            _ => return None,
        };
        Some(format!("Gen {gen}x{lanes}"))
    }
}

/// Configuration state of one Billboard alternate mode, from the 2-bit
/// field the device publishes in `bmConfigured`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AltModeState {
    /// `0b00` — unspecified error.
    UnspecifiedError,
    /// `0b01` — configuration was never attempted.
    NotAttempted,
    /// `0b10` — configuration was attempted and failed.
    Unsuccessful,
    /// `0b11` — configuration succeeded; the mode is active.
    Successful,
}

impl AltModeState {
    fn from_bits(bits: u8) -> Self {
        match bits & 0x3 {
            0 => AltModeState::UnspecifiedError,
            1 => AltModeState::NotAttempted,
            2 => AltModeState::Unsuccessful,
            _ => AltModeState::Successful,
        }
    }

    /// Stable machine string for the D-Bus `properties` bag and JSON.
    pub fn label(self) -> &'static str {
        match self {
            AltModeState::UnspecifiedError => "UnspecifiedError",
            AltModeState::NotAttempted => "NotAttempted",
            AltModeState::Unsuccessful => "Unsuccessful",
            AltModeState::Successful => "Successful",
        }
    }
}

/// One alternate-mode entry from a Billboard capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BillboardAltMode {
    /// Position in the descriptor's alternate-mode array — the index whose
    /// 2-bit status was read out of `bmConfigured`.
    pub index: u8,
    /// `wSVID` — Standard or Vendor ID. `0xFF01` is DisplayPort.
    pub svid: u16,
    /// `bAlternateOrUSB4Mode` — the mode index within that SVID.
    pub mode: u8,
    /// Configuration state read from `bmConfigured`.
    pub state: AltModeState,
}

impl BillboardAltMode {
    /// Human-facing name for well-known SVIDs, or `None`.
    pub fn svid_name(&self) -> Option<&'static str> {
        match self.svid {
            0xFF01 => Some("DisplayPort"),
            0x8087 => Some("Thunderbolt"),
            _ => None,
        }
    }
}

/// Decoded Billboard capability (`bDevCapabilityType == 0x0D`).
///
/// A USB Billboard device is what a USB-C dock or monitor enumerates as when
/// an alternate mode was *not* successfully entered — the descriptor exists
/// precisely to explain why. That makes it directly actionable: a monitor
/// reporting `DisplayPort` / [`AltModeState::Unsuccessful`] with
/// [`Self::no_usb_pd_communication`] set is a "wrong cable" verdict.
///
/// Defined by the *USB Device Class Definition for Billboard Devices*,
/// not the core USB spec.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BillboardCapability {
    /// `bNumberOfAlternateOrUSB4Modes` as declared. May exceed
    /// `alt_modes.len()` when the descriptor was short.
    pub num_alternate_modes: u8,
    /// `bPreferredAlternateOrUSB4Mode` — index into the alternate-mode array.
    pub preferred_alternate_mode: u8,
    /// `VCONN Power` field, raw.
    pub vconn_power: u16,
    /// `bcdVersion` of the Billboard descriptor.
    pub bcd_version: u16,
    /// `bAdditionalFailureInfo`, raw.
    pub additional_failure_info: u8,
    /// `bAdditionalFailureInfo` bit 0 — the device saw no USB-PD
    /// communication (no PD support on the other end, or PD negotiation
    /// failed). The classic passive-cable / non-PD-port symptom.
    pub no_usb_pd_communication: bool,
    /// `bAdditionalFailureInfo` bit 1 — insufficient power / no battery.
    pub no_battery_power: bool,
    /// Decoded alternate-mode entries, in descriptor order.
    pub alt_modes: Vec<BillboardAltMode>,
}

impl BillboardCapability {
    /// `true` when at least one alternate mode reports
    /// [`AltModeState::Successful`].
    pub fn any_mode_active(&self) -> bool {
        self.alt_modes
            .iter()
            .any(|m| m.state == AltModeState::Successful)
    }

    /// The most noteworthy state across all modes — `Successful` when any
    /// mode came up, else the first non-successful state in descriptor
    /// order. `None` when the descriptor lists no modes.
    pub fn overall_state(&self) -> Option<AltModeState> {
        if self.alt_modes.is_empty() {
            return None;
        }
        if self.any_mode_active() {
            return Some(AltModeState::Successful);
        }
        self.alt_modes.first().map(|m| m.state)
    }

    /// Machine-readable failure reasons from `bAdditionalFailureInfo`
    /// (`"no_usb_pd"`, `"no_battery"`), in bit order. Empty when the device
    /// reports no additional failure information.
    pub fn failure_reasons(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.no_usb_pd_communication {
            out.push("no_usb_pd");
        }
        if self.no_battery_power {
            out.push("no_battery");
        }
        out
    }
}

/// One decoded Device Capability descriptor.
///
/// Unknown `bDevCapabilityType` values are preserved verbatim as
/// [`BosCapability::Other`] rather than dropped, so a future capability is
/// still visible to callers (and to `--json` consumers) without a decoder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind")]
pub enum BosCapability {
    /// `0x02` — USB 2.0 Extension (LPM / BESL).
    Usb2Extension(Usb2Extension),
    /// `0x03` — SuperSpeed USB Device Capability.
    SuperSpeed(SuperSpeedCapability),
    /// `0x04` — Container ID (a 16-byte UUID stable across the device's
    /// interfaces and across re-enumeration on a different port).
    ContainerId {
        /// Raw 16-byte UUID, in descriptor byte order.
        uuid: [u8; 16],
    },
    /// `0x0A` — SuperSpeedPlus USB Device Capability.
    SuperSpeedPlus(SuperSpeedPlusCapability),
    /// `0x0D` — Billboard capability (alternate-mode status).
    Billboard(BillboardCapability),
    /// Any other `bDevCapabilityType`, kept with its payload so nothing is
    /// silently lost.
    Other {
        /// The raw `bDevCapabilityType` byte.
        cap_type: u8,
        /// Descriptor bytes after the 3-byte
        /// `bLength`/`bDescriptorType`/`bDevCapabilityType` prefix.
        data: Vec<u8>,
    },
}

impl BosCapability {
    /// The `bDevCapabilityType` this capability was decoded from.
    pub fn cap_type(&self) -> u8 {
        match self {
            BosCapability::Usb2Extension(_) => CAP_USB_2_0_EXTENSION,
            BosCapability::SuperSpeed(_) => CAP_SUPERSPEED_USB,
            BosCapability::ContainerId { .. } => CAP_CONTAINER_ID,
            BosCapability::SuperSpeedPlus(_) => CAP_SUPERSPEED_PLUS,
            BosCapability::Billboard(_) => CAP_BILLBOARD,
            BosCapability::Other { cap_type, .. } => *cap_type,
        }
    }
}

/// A device's decoded Binary Object Store.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BosDescriptors {
    /// `bNumDeviceCaps` as declared by the BOS root descriptor. May exceed
    /// `capabilities.len()` on a truncated blob.
    pub num_device_caps: u8,
    /// `wTotalLength` as declared by the BOS root descriptor.
    pub total_length: u16,
    /// Capabilities decoded, in descriptor order.
    pub capabilities: Vec<BosCapability>,
    /// `true` when the walk stopped early — the blob ran out, a descriptor
    /// claimed a length that would overrun it, or a descriptor declared an
    /// impossible `bLength`. Whatever decoded cleanly is still in
    /// `capabilities`.
    pub truncated: bool,
}

impl BosDescriptors {
    /// The SuperSpeed capability, if the device published one.
    pub fn superspeed(&self) -> Option<&SuperSpeedCapability> {
        self.capabilities.iter().find_map(|c| match c {
            BosCapability::SuperSpeed(s) => Some(s),
            _ => None,
        })
    }

    /// The SuperSpeedPlus capability, if the device published one.
    pub fn superspeed_plus(&self) -> Option<&SuperSpeedPlusCapability> {
        self.capabilities.iter().find_map(|c| match c {
            BosCapability::SuperSpeedPlus(s) => Some(s),
            _ => None,
        })
    }

    /// The Billboard capability, if the device published one.
    pub fn billboard(&self) -> Option<&BillboardCapability> {
        self.capabilities.iter().find_map(|c| match c {
            BosCapability::Billboard(b) => Some(b),
            _ => None,
        })
    }

    /// The USB 2.0 Extension capability, if the device published one.
    pub fn usb2_extension(&self) -> Option<&Usb2Extension> {
        self.capabilities.iter().find_map(|c| match c {
            BosCapability::Usb2Extension(e) => Some(e),
            _ => None,
        })
    }

    /// The Container ID UUID, if the device published one.
    pub fn container_id(&self) -> Option<[u8; 16]> {
        self.capabilities.iter().find_map(|c| match c {
            BosCapability::ContainerId { uuid } => Some(*uuid),
            _ => None,
        })
    }

    /// Container ID rendered as a lowercase hyphenated UUID string, or
    /// `None` when absent or all-zero (some devices publish a zero UUID as
    /// a placeholder, which identifies nothing).
    pub fn container_id_string(&self) -> Option<String> {
        let uuid = self.container_id()?;
        if uuid.iter().all(|&b| b == 0) {
            return None;
        }
        let hex: String = uuid.iter().map(|b| format!("{b:02x}")).collect();
        Some(format!(
            "{}-{}-{}-{}-{}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        ))
    }

    /// Highest aggregate data rate the device advertises, in Mbps.
    ///
    /// Takes the larger of the SuperSpeed `wSpeedsSupported` maximum and the
    /// SuperSpeedPlus sublink rollup (`per-lane speed × lane count`). Zero
    /// when neither capability is present — which is the normal case for a
    /// device whose BOS carries only, say, a Billboard capability.
    pub fn max_capable_mbps(&self) -> u32 {
        let ss = self.superspeed().map(|s| s.max_speed_mbps()).unwrap_or(0);
        let ssp = self
            .superspeed_plus()
            .map(|s| s.max_capable_mbps())
            .unwrap_or(0);
        ss.max(ssp)
    }

    /// The vendor's own declared speed floor for full functionality, in
    /// Mbps, or `None` when the device declares none.
    ///
    /// Only the SuperSpeed capability carries a floor this decoder can map
    /// onto a Mbps figure; the SuperSpeedPlus `min_functional_ssid` names a
    /// sublink ID, which is resolved against the sublink array when possible.
    pub fn functional_floor_mbps(&self) -> Option<u32> {
        if let Some(f) = self.superspeed().and_then(|s| s.functional_floor_mbps()) {
            return Some(f);
        }
        let ssp = self.superspeed_plus()?;
        let lanes = ssp.effective_lane_count();
        ssp.sublink_attrs
            .iter()
            .filter(|a| a.ssid == ssp.min_functional_ssid)
            .map(|a| a.lane_speed_mbps().saturating_mul(lanes))
            .max()
    }

    /// USB-IF generation label for the advertised capability
    /// (`"Gen 2x1"`, `"Gen 1x2"`, …), or `None` when not derivable.
    pub fn gen_label(&self) -> Option<String> {
        self.superspeed_plus().and_then(|s| s.gen_label())
    }

    /// Minimum receive / transmit lane counts the device declares, or `None`
    /// when it published no SuperSpeedPlus capability.
    pub fn lane_counts(&self) -> Option<(u8, u8)> {
        self.superspeed_plus()
            .map(|s| (s.min_rx_lane_count, s.min_tx_lane_count))
    }
}

/// How a device's negotiated link speed compares with what its BOS says it
/// can do.
///
/// Deliberately **not** a [`crate::Bottleneck`]: that enum, its
/// [`crate::ChargingDiagnostic`], and the `CapabilityDegraded` D-Bus signal
/// are entirely power-side and keyed on Type-C port numbers. A data-rate
/// shortfall on a plain USB device behind a hub has no port number, so it
/// gets its own vocabulary keyed on the summary `id` string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DataRateVerdict {
    /// The link negotiated at (or above) everything the device advertises.
    AtCapability,
    /// The link is slower than the device's advertised maximum, but at or
    /// above the vendor's own declared floor for full functionality — or the
    /// vendor declared no floor at all. Informational: the device may be
    /// perfectly happy here, so this is **never** a warning.
    BelowCapability,
    /// The link negotiated **below the vendor's own declared floor for full
    /// functionality**. The device is not getting what its maker says it
    /// needs — the clear "wrong port / wrong cable" case.
    Degraded,
    /// Not enough information — no BOS, no speed-bearing capability in it,
    /// or the negotiated speed is unknown.
    Unknown,
}

impl DataRateVerdict {
    /// Stable machine string used on the D-Bus `properties` bag and in JSON.
    pub fn label(self) -> &'static str {
        match self {
            DataRateVerdict::AtCapability => "AtCapability",
            DataRateVerdict::BelowCapability => "BelowCapability",
            DataRateVerdict::Degraded => "Degraded",
            DataRateVerdict::Unknown => "Unknown",
        }
    }
}

/// Result of comparing a negotiated link speed against a decoded BOS.
///
/// The data-rate counterpart of [`crate::ChargingDiagnostic`], kept as a
/// separate type on purpose (see [`DataRateVerdict`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DataRateAssessment {
    /// Categorical verdict.
    pub verdict: DataRateVerdict,
    /// Speed the link actually negotiated, in Mbps (sysfs `speed`).
    pub negotiated_mbps: u32,
    /// Highest aggregate rate the device advertises, in Mbps. Zero when the
    /// BOS carries no speed-bearing capability.
    pub capable_mbps: u32,
    /// The vendor's declared floor for full functionality, in Mbps. Zero
    /// when the device declares none.
    pub functional_floor_mbps: u32,
    /// USB-IF generation label for the advertised capability, `""` when not
    /// derivable (e.g. no SuperSpeedPlus capability).
    pub capable_gen: String,
    /// One-line headline, English prose.
    pub summary: String,
    /// Optional second-line detail, English prose. `""` when there is
    /// nothing more to say.
    pub detail: String,
    /// `true` only for [`DataRateVerdict::Degraded`]. Conservative by
    /// design: a device that declares full functionality at the speed it
    /// negotiated is never a warning, even when it advertises more.
    pub is_warning: bool,
    /// The party the shortfall points at. [`Culprit::None`] for
    /// [`DataRateVerdict::AtCapability`], [`Culprit::Unknown`] otherwise,
    /// until [`attribute`] names a USB 2.0 or USB 1.1 hub ([`Culprit::Hub`]).
    pub culprit: Culprit,
    /// Summary id (`usb:<bus_port>`) of the USB 2.0 or 1.1 hub that limits the
    /// link, set by [`attribute`] together with [`Culprit::Hub`]. Absent
    /// from JSON when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limiting_hub_id: Option<String>,
    /// Negotiated rate of the hub named by `limiting_hub_id`, in Mbps (`480`
    /// for a USB 2.0 hub, `12` for a USB 1.1 one), set together with it.
    /// Absent from JSON when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limiting_hub_mbps: Option<u32>,
    /// `true` when the device sits behind the USB 2 half of a SuperSpeed hub
    /// whose SuperSpeed half never enumerated: the SuperSpeed link (cable or
    /// host port) is missing, not the hub. Set only by [`attribute`]; the
    /// culprit stays [`Culprit::Unknown`]. Absent from JSON when `false`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub companion_missing: bool,
}

/// The USB version a hub's negotiated rate implies, for attribution prose:
/// `USB 1.1` at 12 Mbps or less, `USB 2.0` otherwise.
pub(crate) fn hub_version_label(mbps: u32) -> &'static str {
    if mbps <= 12 {
        "USB 1.1"
    } else {
        "USB 2.0"
    }
}

/// Render an Mbps figure the way the CLI and the D-Bus prose do.
pub(crate) fn rate_str(mbps: u32) -> String {
    if mbps == SPEED_LOW_MBPS {
        "1.5 Mbps".to_string()
    } else if mbps >= 1_000 && mbps.is_multiple_of(1_000) {
        format!("{} Gbps", mbps / 1_000)
    } else if mbps >= 1_000 {
        format!("{:.1} Gbps", mbps as f64 / 1_000.0)
    } else {
        format!("{mbps} Mbps")
    }
}

impl DataRateAssessment {
    /// Compare `negotiated_mbps` (sysfs `speed`) against `bos`.
    ///
    /// Returns [`DataRateVerdict::Unknown`] — with empty prose and
    /// `is_warning == false` — whenever either side of the comparison is
    /// missing. Never fabricates a verdict from a partial picture.
    pub fn evaluate(negotiated_mbps: u32, bos: &BosDescriptors) -> DataRateAssessment {
        let capable = bos.max_capable_mbps();
        let floor = bos.functional_floor_mbps();
        let gen = bos.gen_label().unwrap_or_default();

        let mut a = DataRateAssessment {
            verdict: DataRateVerdict::Unknown,
            negotiated_mbps,
            capable_mbps: capable,
            functional_floor_mbps: floor.unwrap_or(0),
            capable_gen: gen,
            summary: String::new(),
            detail: String::new(),
            is_warning: false,
            culprit: Culprit::Unknown,
            limiting_hub_id: None,
            limiting_hub_mbps: None,
            companion_missing: false,
        };

        if capable == 0 || negotiated_mbps == 0 {
            return a;
        }

        if negotiated_mbps >= capable {
            a.verdict = DataRateVerdict::AtCapability;
            a.culprit = Culprit::None;
            a.summary = format!("Running at its full {} capability", rate_str(capable));
            return a;
        }

        // Below the advertised maximum. Whether that is a *problem* is the
        // vendor's call, via bFunctionalitySupport: a device that declares
        // full functionality at the speed it got is fine where it is, even
        // though it can go faster elsewhere.
        match floor {
            Some(f) if negotiated_mbps < f => {
                a.verdict = DataRateVerdict::Degraded;
                a.is_warning = true;
                a.summary = format!(
                    "Linked at {} — below the {} this device needs",
                    rate_str(negotiated_mbps),
                    rate_str(f)
                );
                a.detail = format!(
                    "Device advertises up to {}{}; move it to a faster port or use a cable that supports it",
                    rate_str(capable),
                    if a.capable_gen.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", a.capable_gen)
                    }
                );
            }
            _ => {
                a.verdict = DataRateVerdict::BelowCapability;
                a.summary = format!(
                    "Linked at {} of an advertised {}",
                    rate_str(negotiated_mbps),
                    rate_str(capable)
                );
                a.detail = match floor {
                    Some(f) => format!(
                        "Vendor declares full functionality from {} — not a fault",
                        rate_str(f)
                    ),
                    None => "Device declares no minimum speed for full functionality".to_string(),
                };
            }
        }
        a
    }
}

/// `true` when a hub shows evidence of being SuperSpeed-capable: its own
/// BOS advertises at least 5 Gbps, or its `version` is 3.0 or higher. A
/// SuperSpeed hub running at High Speed is the USB 2 half of a USB 3 hub.
fn hub_has_superspeed_evidence(hub: &UsbDevice) -> bool {
    let bos_ss = hub
        .bos
        .as_ref()
        .is_some_and(|b| b.max_capable_mbps() >= 5_000);
    let major = hub
        .version
        .trim()
        .split('.')
        .next()
        .and_then(|m| m.parse::<u32>().ok())
        .unwrap_or(0);
    bos_ss || major >= 3
}

/// The bus number part of a `bus_port` (`"2"` for `"2-1.3"`).
fn bus_of(bus_port: &str) -> &str {
    bus_port.split_once('-').map_or(bus_port, |(bus, _)| bus)
}

/// `true` when the SuperSpeed twin of `hub` (the USB 2 half of a
/// SuperSpeed hub) shows up: another enumerated hub on a different bus
/// carries the same non-zero BOS Container ID, or `hub`'s own upstream
/// port peer is `configured` or `suspended`.
///
/// The peer state is a firmware join: it can only clear or set
/// `companion_missing`, never name a culprit.
fn superspeed_twin_present(hub: &UsbDevice, topology: &Topology<'_>) -> bool {
    let cid = hub
        .bos
        .as_ref()
        .and_then(|b| b.container_id())
        .filter(|id| id.iter().any(|&b| b != 0));
    let cid_twin = cid.is_some_and(|cid| {
        topology.usb_devices().any(|d| {
            d.is_hub
                && d.bus_port != hub.bus_port
                && bus_of(&d.bus_port) != bus_of(&hub.bus_port)
                && d.bos.as_ref().and_then(|b| b.container_id()) == Some(cid)
        })
    });
    cid_twin || matches!(hub.port_peer_state.as_str(), "configured" | "suspended")
}

/// `true` when the root port at the top of `chain` provably carries no
/// SuperSpeed: the kernel published that port (`port_id`) but no SuperSpeed
/// companion for it (`port_peer_id` empty), or root hubs are enumerated and
/// none of them runs at SuperSpeed (a USB 2-only host).
///
/// The peer link is a firmware join: it is used here only to withhold a
/// culprit, never to name one (D-06).
fn root_port_usb2_only(chain: &[&UsbDevice], topology: &Topology<'_>) -> bool {
    let unpeered = chain
        .first()
        .is_some_and(|top| !top.port_id.is_empty() && top.port_peer_id.is_empty());
    let mut root_hubs = topology.usb_devices().filter(|d| d.is_root_hub).peekable();
    let usb2_only_host = root_hubs.peek().is_some() && root_hubs.all(|r| r.speed <= 480);
    unpeered || usb2_only_host
}

/// Attribute a data-rate shortfall to the hub chain above `dev`.
///
/// Runs only when the verdict is [`DataRateVerdict::BelowCapability`] or
/// [`DataRateVerdict::Degraded`], the device negotiated at most 480 Mbps
/// and its BOS advertises at least 5 Gbps; otherwise `a` is left as is.
///
/// Walks [`Topology::hub_chain`] from the root side down and skips hubs
/// faster than 480 Mbps (and hubs whose speed is unknown). The first hub at
/// 480 Mbps or less decides:
///
/// - if its SuperSpeed twin is present (another hub on a different bus with
///   its non-zero Container ID, or its upstream peer port `configured` or
///   `suspended`) it is the USB 2 half of a SuperSpeed hub whose SuperSpeed
///   half is up: the hub is not the limit and the walk continues down the
///   chain. The twin counts whatever the hub's own BOS says;
/// - otherwise, with SuperSpeed evidence (a BOS capability of 5 Gbps or
///   more, or `version` 3.0 or higher) it is the USB 2 half of a SuperSpeed
///   hub whose SuperSpeed half never enumerated: `companion_missing` is set,
///   the culprit stays [`Culprit::Unknown`] and the walk stops: the
///   SuperSpeed link (cable or host port) is missing, not the hub;
/// - otherwise it is a USB 2.0 (or, at 12 Mbps or less, USB 1.1) hub:
///   `culprit` becomes [`Culprit::Hub`], `limiting_hub_id` `usb:<bus_port>`
///   and `limiting_hub_mbps` the hub's negotiated rate. The exception is a
///   USB 2-only root port (see `root_port_usb2_only`) with no SuperSpeed
///   hub or twin above the candidate: the host port limits the link as
///   much as the hub, so `a` is left as is.
///
/// For [`DataRateVerdict::Degraded`] the hub and companion cases replace
/// the port-or-cable advice in `detail` with the finding.
///
/// [`Culprit::Hub`] comes only from the kernel's parent chain and the hub's
/// own speed, BOS and `version`. The firmware peer link (`port/peer`) may
/// clear `companion_missing` or keep a hub from being named; it never names
/// a culprit (D-06).
pub fn attribute(a: &mut DataRateAssessment, dev: &UsbDevice, topology: &Topology<'_>) {
    if !matches!(
        a.verdict,
        DataRateVerdict::BelowCapability | DataRateVerdict::Degraded
    ) || a.negotiated_mbps > 480
        || a.capable_mbps < 5_000
    {
        return;
    }
    let Some(chain) = topology.hub_chain(&dev.bus_port) else {
        return;
    };
    // A hub above the candidate shows SuperSpeed reaching it from the host.
    let mut superspeed_above = false;
    for hub in &chain {
        if hub.speed > 480 {
            superspeed_above = true;
            continue;
        }
        if hub.speed == 0 {
            continue;
        }
        // An enumerated SuperSpeed twin proves this is the USB 2 half of a
        // SuperSpeed hub whose SuperSpeed half is up, whatever its own BOS
        // says (many such halves publish only a USB 2.0 Extension and a
        // Container ID): the hub is not the limit.
        if superspeed_twin_present(hub, topology) {
            superspeed_above = true;
            continue;
        }
        if hub_has_superspeed_evidence(hub) {
            a.culprit = Culprit::Unknown;
            a.companion_missing = true;
            if a.verdict == DataRateVerdict::Degraded {
                a.detail = format!(
                    "Only the USB 2 half of {} enumerated; its SuperSpeed link (cable or host port) did not come up",
                    hub_label(hub)
                );
            }
            return;
        }
        // On a USB 2-only root port the host port limits the link as much
        // as the hub does: removing the hub would not help, so neither is
        // named and the port-or-cable detail stays (WR-04).
        if !superspeed_above && root_port_usb2_only(&chain, topology) {
            return;
        }
        a.culprit = Culprit::Hub;
        a.limiting_hub_id = Some(format!("usb:{}", hub.bus_port));
        a.limiting_hub_mbps = Some(hub.speed);
        if a.verdict == DataRateVerdict::Degraded {
            // The hub is the finding; port-or-cable advice would be wrong.
            a.detail = format!(
                "Limited by the {} hub it is connected through, {}, which runs at {}",
                hub_version_label(hub.speed),
                hub_label(hub),
                rate_str(hub.speed)
            );
        }
        return;
    }
}

/// Display name of a hub for attribution text: its `iProduct` string
/// (falling back to `USB hub`) and its `bus_port`, e.g.
/// `4-Port USB 2.0 Hub (2-1)`. The product string is device-controlled;
/// renderers escape it.
pub fn hub_label(hub: &UsbDevice) -> String {
    let name = if hub.product.trim().is_empty() {
        "USB hub"
    } else {
        hub.product.as_str()
    };
    format!("{name} ({})", hub.bus_port)
}

/// Decode a raw `bos_descriptors` blob.
///
/// Returns `None` when `blob` is not a BOS at all — too short, or a root
/// descriptor with the wrong `bLength` / `bDescriptorType`. A blob that
/// *starts* as a valid BOS but is cut short or holds a malformed capability
/// yields `Some` with [`BosDescriptors::truncated`] set and whatever decoded
/// cleanly.
pub fn parse(blob: &[u8]) -> Option<BosDescriptors> {
    if blob.len() < BOS_HEADER_LEN {
        return None;
    }
    if blob[0] as usize != BOS_HEADER_LEN || blob[1] != DT_BOS {
        return None;
    }

    let total_length = u16::from_le_bytes([blob[2], blob[3]]);
    let num_device_caps = blob[4];

    // Trust the blob's actual length over the declared wTotalLength; a
    // declared length longer than what we were handed is exactly the
    // truncation case.
    let declared_end = total_length as usize;
    let end = declared_end.min(blob.len());
    let truncated_header = declared_end > blob.len();

    let mut out = BosDescriptors {
        num_device_caps,
        total_length,
        capabilities: Vec::new(),
        truncated: truncated_header,
    };

    let mut off = BOS_HEADER_LEN;
    while off + 3 <= end {
        let len = blob[off] as usize;
        // A descriptor must carry at least bLength + bDescriptorType +
        // bDevCapabilityType. Anything shorter (0 included) would not
        // advance the walk — bail rather than loop.
        if len < 3 {
            out.truncated = true;
            break;
        }
        if off + len > end {
            out.truncated = true;
            break;
        }
        if blob[off + 1] != DT_DEVICE_CAPABILITY {
            // Not a Device Capability descriptor — the blob is not laid out
            // the way the spec says. Stop rather than guess.
            out.truncated = true;
            break;
        }
        if out.capabilities.len() >= MAX_CAPABILITIES {
            out.truncated = true;
            break;
        }

        let cap_type = blob[off + 2];
        let body = &blob[off + 3..off + len];
        out.capabilities.push(decode_capability(cap_type, body));
        off += len;
    }

    if off < end {
        out.truncated = true;
    }

    Some(out)
}

/// Zero the UUID of every Container ID capability in a raw BOS blob, in
/// place, and return how many non-zero UUIDs were cleared.
///
/// The Container ID identifies one physical unit, like a serial number, so
/// `--capture-sysfs` clears it. The walk follows [`parse`]'s bounds (a
/// non-BOS blob is left alone; the walk stops at the first malformed
/// descriptor) without its capability cap. An all-zero UUID decodes as
/// absent, so the replay lacks `usb_bos_container_id`.
#[cfg(feature = "sysfs")]
pub(crate) fn zero_container_ids(blob: &mut [u8]) -> usize {
    if blob.len() < BOS_HEADER_LEN || blob[0] as usize != BOS_HEADER_LEN || blob[1] != DT_BOS {
        return 0;
    }
    let end = usize::from(u16::from_le_bytes([blob[2], blob[3]])).min(blob.len());
    let mut cleared = 0;
    let mut off = BOS_HEADER_LEN;
    while off + 3 <= end {
        let len = blob[off] as usize;
        if len < 3 || off + len > end || blob[off + 1] != DT_DEVICE_CAPABILITY {
            break;
        }
        // bLength, bDescriptorType, bDevCapabilityType, bReserved, then the
        // 16-byte UUID: the same bytes `decode_capability` reads.
        if blob[off + 2] == CAP_CONTAINER_ID && len >= 20 {
            let uuid = &mut blob[off + 4..off + 20];
            if uuid.iter().any(|&b| b != 0) {
                uuid.fill(0);
                cleared += 1;
            }
        }
        off += len;
    }
    cleared
}

/// Decode one capability body (everything after the 3-byte prefix).
///
/// A body too short for its declared type falls back to
/// [`BosCapability::Other`] so the bytes survive.
fn decode_capability(cap_type: u8, body: &[u8]) -> BosCapability {
    match cap_type {
        CAP_USB_2_0_EXTENSION if body.len() >= 4 => {
            let bits = u32::from_le_bytes([body[0], body[1], body[2], body[3]]);
            BosCapability::Usb2Extension(Usb2Extension::from_bits(bits))
        }
        CAP_SUPERSPEED_USB if body.len() >= 7 => BosCapability::SuperSpeed(SuperSpeedCapability {
            ltm_capable: body[0] & (1 << 1) != 0,
            speeds_supported: u16::from_le_bytes([body[1], body[2]]),
            functionality_support: body[3],
            u1_dev_exit_lat_us: body[4],
            u2_dev_exit_lat_us: u16::from_le_bytes([body[5], body[6]]),
        }),
        CAP_CONTAINER_ID if body.len() >= 17 => {
            // body[0] is bReserved; the UUID follows.
            let mut uuid = [0u8; 16];
            uuid.copy_from_slice(&body[1..17]);
            BosCapability::ContainerId { uuid }
        }
        CAP_SUPERSPEED_PLUS if body.len() >= 9 => {
            // body: bReserved, bmAttributes[4], wFunctionalitySupport[2],
            //       wReserved[2], then bmSublinkSpeedAttr[] (4 bytes each).
            let bm = u32::from_le_bytes([body[1], body[2], body[3], body[4]]);
            let func = u16::from_le_bytes([body[5], body[6]]);
            let attr_count = ((bm & 0x1F) as u8).saturating_add(1);
            let id_count = (((bm >> 5) & 0xF) as u8).saturating_add(1);

            let attrs_body = &body[9..];
            let available = attrs_body.len() / 4;
            let take = (attr_count as usize).min(available);
            let sublink_attrs = (0..take)
                .map(|i| {
                    let o = i * 4;
                    SublinkSpeedAttribute::from_bits(u32::from_le_bytes([
                        attrs_body[o],
                        attrs_body[o + 1],
                        attrs_body[o + 2],
                        attrs_body[o + 3],
                    ]))
                })
                .collect();

            BosCapability::SuperSpeedPlus(SuperSpeedPlusCapability {
                sublink_speed_attr_count: attr_count,
                sublink_speed_id_count: id_count,
                min_functional_ssid: (func & 0xF) as u8,
                min_rx_lane_count: ((func >> 8) & 0xF) as u8,
                min_tx_lane_count: ((func >> 12) & 0xF) as u8,
                sublink_attrs,
            })
        }
        CAP_BILLBOARD if body.len() >= BILLBOARD_FIXED_LEN - 3 => {
            // Body layout (descriptor offsets minus the 3-byte prefix):
            //   0      iAdditionalInfoURL
            //   1      bNumberOfAlternateOrUSB4Modes
            //   2      bPreferredAlternateOrUSB4Mode
            //   3..5   VCONN Power
            //   5..37  bmConfigured (2 status bits per mode)
            //   37..39 bcdVersion
            //   39     bAdditionalFailureInfo
            //   40     bReserved
            //   41..   alternate-mode entries, 4 bytes each
            let declared = body[1];
            let failure = body[39];
            let bm = &body[BILLBOARD_BM_CONFIGURED_OFF
                ..BILLBOARD_BM_CONFIGURED_OFF + BILLBOARD_BM_CONFIGURED_LEN];

            let entries = &body[BILLBOARD_FIXED_LEN - 3..];
            let available = entries.len() / BILLBOARD_ALT_MODE_LEN;
            // `bmConfigured` holds 2 bits per mode across 32 bytes, so it can
            // describe at most 128 modes — the hard bound on the index used
            // to read it below.
            let take = (declared as usize)
                .min(available)
                .min(BILLBOARD_BM_CONFIGURED_LEN * 4);
            let alt_modes = (0..take)
                .map(|i| {
                    let o = i * BILLBOARD_ALT_MODE_LEN;
                    // Two status bits per mode, packed LSB-first.
                    let byte = bm[i / 4];
                    let state = AltModeState::from_bits(byte >> ((i % 4) * 2));
                    BillboardAltMode {
                        index: i as u8,
                        svid: u16::from_le_bytes([entries[o], entries[o + 1]]),
                        mode: entries[o + 2],
                        state,
                    }
                })
                .collect();

            BosCapability::Billboard(BillboardCapability {
                num_alternate_modes: declared,
                preferred_alternate_mode: body[2],
                vconn_power: u16::from_le_bytes([body[3], body[4]]),
                bcd_version: u16::from_le_bytes([body[37], body[38]]),
                additional_failure_info: failure,
                no_usb_pd_communication: failure & (1 << 0) != 0,
                no_battery_power: failure & (1 << 1) != 0,
                alt_modes,
            })
        }
        other => BosCapability::Other {
            cap_type: other,
            data: body.to_vec(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real blob — "USB 10/100/1000 LAN" at `5-2.1.1`, negotiated 480 Mbps
    /// behind a USB 2.0 hub.
    const LAN_5_2_1_1: &[u8] = &[
        0x05, 0x0f, 0x16, 0x00, 0x02, // BOS header, 2 caps, wTotalLength 0x16
        0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, // USB 2.0 Extension
        0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07, // SuperSpeed
    ];

    /// Real blob — "4-Port USB 2.0 Hub" at `5-2`.
    const HUB_5_2: &[u8] = &[
        0x05, 0x0f, 0x2a, 0x00, 0x03, // BOS header, 3 caps
        0x07, 0x10, 0x02, 0x1e, 0xf4, 0x00, 0x00, // USB 2.0 Extension
        0x0a, 0x10, 0x03, 0x00, 0x0e, 0x00, 0x01, 0x0a, 0xff, 0x03, // SuperSpeed
        0x14, 0x10, 0x04, 0x00, // Container ID header + bReserved
        0xf1, 0xad, 0xf5, 0xec, 0x11, 0x50, 0x05, 0x40, 0x91, 0xec, 0x71, 0xca, 0x71, 0x01, 0xb6,
        0xa2,
    ];

    /// Real blob — xHCI root hub `usb2`, SuperSpeedPlus 10 Gbps single lane.
    const ROOT_HUB_USB2: &[u8] = &[
        0x05, 0x0f, 0x2b, 0x00, 0x02, // BOS header, 2 caps
        0x0a, 0x10, 0x03, 0x02, 0x08, 0x00, 0x01, 0x00, 0x00, 0x00, // SuperSpeed
        0x1c, 0x10, 0x0a, 0x00, // SSP header + bReserved
        0x23, 0x00, 0x00, 0x00, // bmAttributes: SSAC=3 (4 attrs), SSIC=1
        0x04, 0x11, // wFunctionalitySupport: ssid 4, rx 1, tx 1
        0x00, 0x00, // wReserved
        0x34, 0x00, 0x05, 0x00, // ssid 4, 5 Gbps Rx, SuperSpeed
        0xb4, 0x00, 0x05, 0x00, // ssid 4, 5 Gbps Tx, SuperSpeed
        0x35, 0x40, 0x0a, 0x00, // ssid 5, 10 Gbps Rx, SuperSpeedPlus
        0xb5, 0x40, 0x0a, 0x00, // ssid 5, 10 Gbps Tx, SuperSpeedPlus
    ];

    /// Real blob — Full-Speed-only device at `1-4`, USB 2.0 Extension alone.
    const FS_ONLY_1_4: &[u8] = &[
        0x05, 0x0f, 0x0c, 0x00, 0x01, // BOS header, 1 cap
        0x07, 0x10, 0x02, 0x0e, 0x04, 0x00, 0x00, // USB 2.0 Extension
    ];

    #[test]
    fn parses_real_lan_adapter_blob() {
        let b = parse(LAN_5_2_1_1).expect("valid BOS");
        assert!(!b.truncated);
        assert_eq!(b.num_device_caps, 2);
        assert_eq!(b.total_length, 0x16);
        assert_eq!(b.capabilities.len(), 2);

        let ext = b.usb2_extension().expect("USB 2.0 Extension");
        assert_eq!(ext.bm_attributes, 0x0000_0006);
        assert!(ext.lpm);
        assert!(ext.besl);
        assert!(!ext.baseline_besl_valid);

        let ss = b.superspeed().expect("SuperSpeed cap");
        assert!(ss.ltm_capable);
        assert_eq!(ss.speeds_supported, 0x000E);
        assert!(!ss.supports_low());
        assert!(ss.supports_full());
        assert!(ss.supports_high());
        assert!(ss.supports_gen1());
        assert_eq!(ss.functionality_support, 2);
        assert_eq!(ss.u1_dev_exit_lat_us, 0x0a);
        assert_eq!(ss.u2_dev_exit_lat_us, 0x07ff);

        assert_eq!(b.max_capable_mbps(), 5_000);
        assert_eq!(b.functional_floor_mbps(), Some(480));
        assert_eq!(b.gen_label(), None);
        assert_eq!(b.container_id(), None);
    }

    #[test]
    fn parses_real_hub_blob_with_container_id() {
        let b = parse(HUB_5_2).expect("valid BOS");
        assert!(!b.truncated);
        assert_eq!(b.num_device_caps, 3);
        assert_eq!(b.capabilities.len(), 3);

        let ext = b.usb2_extension().unwrap();
        assert_eq!(ext.bm_attributes, 0x0000_f41e);
        assert!(ext.lpm && ext.besl && ext.baseline_besl_valid && ext.deep_besl_valid);
        assert_eq!(ext.baseline_besl, 4);
        assert_eq!(ext.deep_besl, 15);

        let ss = b.superspeed().unwrap();
        assert!(!ss.ltm_capable);
        assert_eq!(ss.speeds_supported, 0x000E);
        assert_eq!(ss.functionality_support, 1);

        assert_eq!(b.max_capable_mbps(), 5_000);
        // Vendor says full functionality already at Full Speed.
        assert_eq!(b.functional_floor_mbps(), Some(12));

        let uuid = b.container_id().expect("container id");
        assert_eq!(uuid[0], 0xf1);
        assert_eq!(uuid[15], 0xa2);
        assert_eq!(
            b.container_id_string().as_deref(),
            Some("f1adf5ec-1150-0540-91ec-71ca7101b6a2")
        );
    }

    #[cfg(feature = "sysfs")]
    #[test]
    fn zero_container_ids_clears_only_the_uuid() {
        let mut blob = HUB_5_2.to_vec();
        assert_eq!(zero_container_ids(&mut blob), 1);
        let before = parse(HUB_5_2).unwrap();
        let after = parse(&blob).unwrap();
        assert_eq!(after.container_id(), Some([0u8; 16]));
        assert_eq!(after.container_id_string(), None);
        // Every other capability decodes unchanged.
        assert_eq!(after.usb2_extension(), before.usb2_extension());
        assert_eq!(after.superspeed(), before.superspeed());
        assert_eq!(after.truncated, before.truncated);
        let changed = blob.iter().zip(HUB_5_2).filter(|(a, b)| a != b).count();
        assert!(changed > 0 && changed <= 16);
        // Idempotent: an all-zero UUID is not counted again.
        assert_eq!(zero_container_ids(&mut blob), 0);
        // Not a BOS, or a blob without a Container ID: untouched.
        let mut other = vec![
            0x05, 0x0f, 0x0c, 0x00, 0x01, 0x07, 0x10, 0x02, 0x1e, 0xf4, 0, 0,
        ];
        let copy = other.clone();
        assert_eq!(zero_container_ids(&mut other), 0);
        assert_eq!(other, copy);
        let mut junk = vec![0xffu8; 40];
        assert_eq!(zero_container_ids(&mut junk), 0);
        assert_eq!(junk, vec![0xffu8; 40]);
    }

    #[test]
    fn parses_real_root_hub_superspeed_plus_blob() {
        let b = parse(ROOT_HUB_USB2).expect("valid BOS");
        assert!(!b.truncated);
        assert_eq!(b.capabilities.len(), 2);

        let ssp = b.superspeed_plus().expect("SSP cap");
        assert_eq!(ssp.sublink_speed_attr_count, 4);
        assert_eq!(ssp.sublink_speed_id_count, 2);
        assert_eq!(ssp.min_functional_ssid, 4);
        assert_eq!(ssp.min_rx_lane_count, 1);
        assert_eq!(ssp.min_tx_lane_count, 1);
        assert_eq!(ssp.sublink_attrs.len(), 4);

        let a0 = ssp.sublink_attrs[0];
        assert_eq!(a0.ssid, 4);
        assert_eq!(a0.exponent, LaneSpeedExponent::Gbps);
        assert_eq!(a0.sublink_type, SublinkType::SymmetricRx);
        assert!(a0.sublink_type.is_rx());
        assert_eq!(a0.protocol, LinkProtocol::SuperSpeed);
        assert_eq!(a0.mantissa, 5);
        assert_eq!(a0.lane_speed_mbps(), 5_000);

        let a1 = ssp.sublink_attrs[1];
        assert_eq!(a1.sublink_type, SublinkType::SymmetricTx);
        assert!(a1.sublink_type.is_tx());

        let a3 = ssp.sublink_attrs[3];
        assert_eq!(a3.ssid, 5);
        assert_eq!(a3.protocol, LinkProtocol::SuperSpeedPlus);
        assert_eq!(a3.lane_speed_mbps(), 10_000);
        assert_eq!(a3.sublink_type, SublinkType::SymmetricTx);

        assert_eq!(ssp.max_lane_speed_mbps(), 10_000);
        assert_eq!(ssp.effective_lane_count(), 1);
        assert_eq!(b.max_capable_mbps(), 10_000);
        assert_eq!(b.gen_label().as_deref(), Some("Gen 2x1"));
        // SuperSpeed cap declares bit 3 (Gen 1) as the functionality floor.
        assert_eq!(b.functional_floor_mbps(), Some(5_000));
    }

    #[test]
    fn parses_real_full_speed_only_blob() {
        let b = parse(FS_ONLY_1_4).expect("valid BOS");
        assert!(!b.truncated);
        assert_eq!(b.capabilities.len(), 1);
        let ext = b.usb2_extension().unwrap();
        assert_eq!(ext.bm_attributes, 0x0000_040e);
        assert_eq!(ext.baseline_besl, 4);
        assert!(ext.baseline_besl_valid);
        assert!(!ext.deep_besl_valid);
        // No speed-bearing capability at all.
        assert_eq!(b.max_capable_mbps(), 0);
        assert_eq!(b.functional_floor_mbps(), None);
    }

    #[test]
    fn gen1x2_and_gen2x1_are_distinguishable() {
        // Both aggregate to 10 Gbps and both report speed == 10000 in sysfs.
        let gen2x1 = SuperSpeedPlusCapability {
            sublink_speed_attr_count: 2,
            sublink_speed_id_count: 1,
            min_functional_ssid: 0,
            min_rx_lane_count: 1,
            min_tx_lane_count: 1,
            sublink_attrs: vec![
                SublinkSpeedAttribute::from_bits(0x000A_4030),
                SublinkSpeedAttribute::from_bits(0x000A_40B0),
            ],
        };
        let gen1x2 = SuperSpeedPlusCapability {
            sublink_speed_attr_count: 2,
            sublink_speed_id_count: 1,
            min_functional_ssid: 0,
            min_rx_lane_count: 2,
            min_tx_lane_count: 2,
            sublink_attrs: vec![
                SublinkSpeedAttribute::from_bits(0x0005_0030),
                SublinkSpeedAttribute::from_bits(0x0005_00b0),
            ],
        };
        assert_eq!(gen2x1.max_capable_mbps(), 10_000);
        assert_eq!(gen1x2.max_capable_mbps(), 10_000);
        assert_eq!(gen2x1.gen_label().as_deref(), Some("Gen 2x1"));
        assert_eq!(gen1x2.gen_label().as_deref(), Some("Gen 1x2"));
    }

    #[test]
    fn lane_speed_exponents_scale() {
        // mantissa 10, Gbps
        assert_eq!(
            SublinkSpeedAttribute::from_bits(0x000A_0030).lane_speed_mbps(),
            10_000
        );
        // mantissa 480, Mbps (exponent bits = 2)
        assert_eq!(
            SublinkSpeedAttribute::from_bits(0x01E0_0020).lane_speed_mbps(),
            480
        );
        // mantissa 5000, Kbps (exponent bits = 1)
        assert_eq!(
            SublinkSpeedAttribute::from_bits(0x1388_0010).lane_speed_mbps(),
            5
        );
        // mantissa 65535, bps (exponent bits = 0) → sub-Mbps, floors to 0
        assert_eq!(
            SublinkSpeedAttribute::from_bits(0xFFFF_0000).lane_speed_mbps(),
            0
        );
        // Absurd Gbps mantissa saturates instead of overflowing.
        assert_eq!(
            SublinkSpeedAttribute::from_bits(0xFFFF_0030).lane_speed_mbps(),
            65_535_000
        );
    }

    // ---- malformed / hostile inputs -------------------------------------

    #[test]
    fn empty_blob_is_not_a_bos() {
        assert!(parse(&[]).is_none());
        assert!(parse(&[0x05]).is_none());
        assert!(parse(&[0x05, 0x0f, 0x16, 0x00]).is_none());
    }

    #[test]
    fn wrong_descriptor_type_is_rejected() {
        assert!(parse(&[0x05, 0x01, 0x05, 0x00, 0x00]).is_none());
    }

    #[test]
    fn wrong_header_length_is_rejected() {
        assert!(parse(&[0x04, 0x0f, 0x05, 0x00, 0x00]).is_none());
        assert!(parse(&[0x00, 0x0f, 0x05, 0x00, 0x00]).is_none());
    }

    #[test]
    fn header_only_blob_parses_with_no_capabilities() {
        let b = parse(&[0x05, 0x0f, 0x05, 0x00, 0x00]).expect("valid header");
        assert!(b.capabilities.is_empty());
        assert!(!b.truncated);
        assert_eq!(b.max_capable_mbps(), 0);
        assert_eq!(b.functional_floor_mbps(), None);
    }

    #[test]
    fn zero_blength_capability_terminates_the_walk() {
        // A zero bLength would advance the offset by nothing — must not loop.
        let blob = [
            0x05, 0x0f, 0x0c, 0x00, 0x02, // header claims 2 caps
            0x00, 0x10, 0x02, 0x00, 0x00, 0x00, 0x00, // bLength == 0
        ];
        let b = parse(&blob).expect("valid header");
        assert!(b.truncated);
        assert!(b.capabilities.is_empty());
    }

    #[test]
    fn short_blength_capability_terminates_the_walk() {
        let blob = [
            0x05, 0x0f, 0x0c, 0x00, 0x02, //
            0x02, 0x10, 0x02, 0x00, 0x00, 0x00, 0x00, // bLength == 2 (< 3)
        ];
        let b = parse(&blob).expect("valid header");
        assert!(b.truncated);
        assert!(b.capabilities.is_empty());
    }

    #[test]
    fn capability_overrunning_the_blob_is_truncated() {
        // Declares a 10-byte SuperSpeed cap but only 5 bytes follow.
        let blob = [
            0x05, 0x0f, 0x0f, 0x00, 0x01, //
            0x0a, 0x10, 0x03, 0x02, 0x0e,
        ];
        let b = parse(&blob).expect("valid header");
        assert!(b.truncated);
        assert!(b.capabilities.is_empty());
        assert_eq!(b.max_capable_mbps(), 0);
    }

    #[test]
    fn blob_shorter_than_declared_total_length_keeps_what_parsed() {
        // wTotalLength claims 0x16 but only the first capability is present.
        let mut blob = LAN_5_2_1_1.to_vec();
        blob.truncate(12);
        let b = parse(&blob).expect("valid header");
        assert!(b.truncated);
        assert_eq!(b.capabilities.len(), 1);
        assert!(b.usb2_extension().is_some());
        assert_eq!(b.max_capable_mbps(), 0);
    }

    #[test]
    fn non_device_capability_descriptor_type_stops_the_walk() {
        let blob = [
            0x05, 0x0f, 0x0c, 0x00, 0x01, //
            0x07, 0x21, 0x02, 0x06, 0x00, 0x00, 0x00, // bDescriptorType 0x21
        ];
        let b = parse(&blob).expect("valid header");
        assert!(b.truncated);
        assert!(b.capabilities.is_empty());
    }

    #[test]
    fn unknown_capability_type_is_preserved_verbatim() {
        let blob = [
            0x05, 0x0f, 0x0b, 0x00, 0x01, //
            0x06, 0x10, 0x0d, 0xde, 0xad, 0xbe, // Billboard (0x0d)
        ];
        let b = parse(&blob).expect("valid header");
        assert!(!b.truncated);
        assert_eq!(b.capabilities.len(), 1);
        match &b.capabilities[0] {
            BosCapability::Other { cap_type, data } => {
                assert_eq!(*cap_type, 0x0d);
                assert_eq!(data, &[0xde, 0xad, 0xbe]);
            }
            other => panic!("expected Other, got {other:?}"),
        }
        assert_eq!(b.capabilities[0].cap_type(), 0x0d);
    }

    #[test]
    fn undersized_typed_capability_falls_back_to_other() {
        // SuperSpeed cap declared but only 4 body bytes (needs 7).
        let blob = [
            0x05, 0x0f, 0x0c, 0x00, 0x01, //
            0x07, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02,
        ];
        let b = parse(&blob).expect("valid header");
        assert!(b.superspeed().is_none());
        assert_eq!(b.capabilities[0].cap_type(), CAP_SUPERSPEED_USB);
        assert!(matches!(
            b.capabilities[0],
            BosCapability::Other { cap_type: 0x03, .. }
        ));
    }

    #[test]
    fn superspeed_plus_with_truncated_attr_array_keeps_whole_entries() {
        // Claims 4 attributes, supplies 1 and a half.
        let blob = [
            0x05, 0x0f, 0x18, 0x00, 0x01, //
            0x13, 0x10, 0x0a, 0x00, // SSP, bLength 0x13 = 19
            0x23, 0x00, 0x00, 0x00, // SSAC=3 → 4 attrs claimed
            0x04, 0x11, 0x00, 0x00, //
            0x34, 0x00, 0x05, 0x00, // one whole attribute
            0xb4, 0x00, 0x05, // three quarters of the next
        ];
        let b = parse(&blob).expect("valid header");
        let ssp = b.superspeed_plus().expect("SSP");
        assert_eq!(ssp.sublink_speed_attr_count, 4);
        assert_eq!(ssp.sublink_attrs.len(), 1);
        assert_eq!(b.max_capable_mbps(), 5_000);
    }

    #[test]
    fn contradictory_functionality_support_is_not_trusted() {
        // bFunctionalitySupport names bit 3 but bit 3 is not set.
        let ss = SuperSpeedCapability {
            ltm_capable: false,
            speeds_supported: 0x0006, // full + high only
            functionality_support: 3, // claims Gen 1
            u1_dev_exit_lat_us: 0,
            u2_dev_exit_lat_us: 0,
        };
        assert_eq!(ss.functional_floor_mbps(), None);
        assert_eq!(ss.max_speed_mbps(), 480);

        // Out-of-range index is also rejected.
        let ss = SuperSpeedCapability {
            functionality_support: 9,
            speeds_supported: 0xFFFF,
            ..ss
        };
        assert_eq!(ss.functional_floor_mbps(), None);
    }

    #[test]
    fn zero_container_id_is_reported_as_absent() {
        let mut blob = vec![0x05, 0x0f, 0x19, 0x00, 0x01, 0x14, 0x10, 0x04, 0x00];
        blob.extend_from_slice(&[0u8; 16]);
        let b = parse(&blob).expect("valid header");
        assert_eq!(b.container_id(), Some([0u8; 16]));
        assert_eq!(b.container_id_string(), None);
    }

    // ---- billboard ------------------------------------------------------

    /// Build a spec-shaped Billboard capability descriptor.
    ///
    /// Synthetic on purpose: this development box has no USB-C alt-mode
    /// hardware, so the layout is constructed from the *USB Device Class
    /// Definition for Billboard Devices* rather than captured live.
    fn billboard_descriptor(modes: &[(u16, u8, u8)], failure_info: u8) -> Vec<u8> {
        let mut d = Vec::new();
        let total = BILLBOARD_FIXED_LEN + modes.len() * BILLBOARD_ALT_MODE_LEN;
        d.push(total as u8); // bLength
        d.push(DT_DEVICE_CAPABILITY); // bDescriptorType
        d.push(CAP_BILLBOARD); // bDevCapabilityType
        d.push(0x07); // iAdditionalInfoURL
        d.push(modes.len() as u8); // bNumberOfAlternateOrUSB4Modes
        d.push(0x00); // bPreferredAlternateOrUSB4Mode
        d.extend_from_slice(&0u16.to_le_bytes()); // VCONN Power

        // bmConfigured — 2 status bits per mode, packed LSB-first.
        let mut bm = [0u8; BILLBOARD_BM_CONFIGURED_LEN];
        for (i, (_, _, state)) in modes.iter().enumerate() {
            bm[i / 4] |= (state & 0x3) << ((i % 4) * 2);
        }
        d.extend_from_slice(&bm);

        d.extend_from_slice(&0x0121u16.to_le_bytes()); // bcdVersion 1.21
        d.push(failure_info); // bAdditionalFailureInfo
        d.push(0x00); // bReserved

        for (svid, mode, _) in modes {
            d.extend_from_slice(&svid.to_le_bytes());
            d.push(*mode);
            d.push(0x00); // iAlternateOrUSB4ModeString
        }
        assert_eq!(d.len(), total);
        d
    }

    fn bos_around(caps: &[Vec<u8>]) -> Vec<u8> {
        let total = BOS_HEADER_LEN + caps.iter().map(Vec::len).sum::<usize>();
        let mut blob = vec![BOS_HEADER_LEN as u8, DT_BOS];
        blob.extend_from_slice(&(total as u16).to_le_bytes());
        blob.push(caps.len() as u8);
        for c in caps {
            blob.extend_from_slice(c);
        }
        blob
    }

    #[test]
    fn parses_billboard_dp_altmode_not_attempted() {
        // DisplayPort (SVID 0xFF01), mode 0, state 0b01 = NotAttempted,
        // with bAdditionalFailureInfo bit 0 = no USB-PD communication.
        let cap = billboard_descriptor(&[(0xFF01, 0, 1)], 0b01);
        let b = parse(&bos_around(&[cap])).expect("valid BOS");
        assert!(!b.truncated);

        let bb = b.billboard().expect("billboard cap");
        assert_eq!(bb.num_alternate_modes, 1);
        assert_eq!(bb.bcd_version, 0x0121);
        assert!(bb.no_usb_pd_communication);
        assert!(!bb.no_battery_power);
        assert_eq!(bb.failure_reasons(), vec!["no_usb_pd"]);
        assert_eq!(bb.alt_modes.len(), 1);

        let m = bb.alt_modes[0];
        assert_eq!(m.index, 0);
        assert_eq!(m.svid, 0xFF01);
        assert_eq!(m.mode, 0);
        assert_eq!(m.state, AltModeState::NotAttempted);
        assert_eq!(m.svid_name(), Some("DisplayPort"));

        assert!(!bb.any_mode_active());
        assert_eq!(bb.overall_state(), Some(AltModeState::NotAttempted));
        // A Billboard capability carries no data rate.
        assert_eq!(b.max_capable_mbps(), 0);
    }

    #[test]
    fn billboard_unpacks_two_status_bits_per_mode() {
        // Four modes in one bmConfigured byte, one of each state.
        let cap = billboard_descriptor(
            &[
                (0xFF01, 0, 0), // UnspecifiedError
                (0xFF01, 1, 1), // NotAttempted
                (0x8087, 0, 2), // Unsuccessful
                (0x1234, 3, 3), // Successful
            ],
            0b10,
        );
        let b = parse(&bos_around(&[cap])).unwrap();
        let bb = b.billboard().unwrap();
        assert_eq!(bb.alt_modes.len(), 4);
        assert_eq!(bb.alt_modes[0].state, AltModeState::UnspecifiedError);
        assert_eq!(bb.alt_modes[1].state, AltModeState::NotAttempted);
        assert_eq!(bb.alt_modes[2].state, AltModeState::Unsuccessful);
        assert_eq!(bb.alt_modes[3].state, AltModeState::Successful);
        assert_eq!(bb.alt_modes[2].svid_name(), Some("Thunderbolt"));
        assert_eq!(bb.alt_modes[3].svid_name(), None);
        assert_eq!(bb.alt_modes[3].mode, 3);

        assert!(bb.any_mode_active());
        assert_eq!(bb.overall_state(), Some(AltModeState::Successful));
        assert!(!bb.no_usb_pd_communication);
        assert!(bb.no_battery_power);
        assert_eq!(bb.failure_reasons(), vec!["no_battery"]);
    }

    #[test]
    fn billboard_with_no_modes_has_no_overall_state() {
        let cap = billboard_descriptor(&[], 0);
        let b = parse(&bos_around(&[cap])).unwrap();
        let bb = b.billboard().unwrap();
        assert!(bb.alt_modes.is_empty());
        assert_eq!(bb.overall_state(), None);
        assert!(bb.failure_reasons().is_empty());
    }

    #[test]
    fn billboard_truncated_mode_array_keeps_whole_entries() {
        let mut cap = billboard_descriptor(&[(0xFF01, 0, 3), (0x8087, 0, 3)], 0);
        // Drop the second entry's payload but leave bLength/count claiming 2.
        cap.truncate(cap.len() - BILLBOARD_ALT_MODE_LEN);
        cap[0] = cap.len() as u8;
        let b = parse(&bos_around(&[cap])).unwrap();
        let bb = b.billboard().unwrap();
        assert_eq!(bb.num_alternate_modes, 2);
        assert_eq!(bb.alt_modes.len(), 1);
    }

    #[test]
    fn undersized_billboard_falls_back_to_other() {
        let mut cap = billboard_descriptor(&[(0xFF01, 0, 1)], 0);
        cap.truncate(20);
        cap[0] = 20;
        let b = parse(&bos_around(&[cap])).unwrap();
        assert!(b.billboard().is_none());
        assert_eq!(b.capabilities[0].cap_type(), CAP_BILLBOARD);
        assert!(matches!(
            b.capabilities[0],
            BosCapability::Other { cap_type: 0x0d, .. }
        ));
    }

    #[test]
    fn billboard_alt_mode_states_have_stable_labels() {
        assert_eq!(AltModeState::UnspecifiedError.label(), "UnspecifiedError");
        assert_eq!(AltModeState::NotAttempted.label(), "NotAttempted");
        assert_eq!(AltModeState::Unsuccessful.label(), "Unsuccessful");
        assert_eq!(AltModeState::Successful.label(), "Successful");
    }

    #[test]
    fn billboard_coexists_with_speed_capabilities() {
        // A dock publishes both; neither should shadow the other.
        let ss = vec![0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07];
        let bb = billboard_descriptor(&[(0xFF01, 0, 2)], 0b01);
        let b = parse(&bos_around(&[ss, bb])).unwrap();
        assert_eq!(b.capabilities.len(), 2);
        assert_eq!(b.max_capable_mbps(), 5_000);
        assert_eq!(b.functional_floor_mbps(), Some(480));
        assert_eq!(
            b.billboard().unwrap().overall_state(),
            Some(AltModeState::Unsuccessful)
        );
    }

    // ---- assessment -----------------------------------------------------

    #[test]
    fn assessment_suppresses_warning_at_vendor_declared_floor() {
        // The headline false-positive case: the LAN adapter advertises
        // SuperSpeed but declares full functionality at High Speed, and it
        // is linked at High Speed. Informational, never a warning.
        let b = parse(LAN_5_2_1_1).unwrap();
        let a = DataRateAssessment::evaluate(480, &b);
        assert_eq!(a.verdict, DataRateVerdict::BelowCapability);
        assert!(!a.is_warning);
        assert_eq!(a.negotiated_mbps, 480);
        assert_eq!(a.capable_mbps, 5_000);
        assert_eq!(a.functional_floor_mbps, 480);
        assert!(a.summary.contains("480 Mbps"));
        assert!(a.detail.contains("not a fault"));
    }

    #[test]
    fn assessment_flags_below_the_declared_floor() {
        // Same device forced onto a Full-Speed link: now below its own floor.
        let b = parse(LAN_5_2_1_1).unwrap();
        let a = DataRateAssessment::evaluate(12, &b);
        assert_eq!(a.verdict, DataRateVerdict::Degraded);
        assert!(a.is_warning);
        assert!(a.summary.contains("12 Mbps"));
        assert!(a.detail.contains("5 Gbps"));
    }

    #[test]
    fn assessment_at_capability_is_never_a_warning() {
        let b = parse(LAN_5_2_1_1).unwrap();
        let a = DataRateAssessment::evaluate(5_000, &b);
        assert_eq!(a.verdict, DataRateVerdict::AtCapability);
        assert!(!a.is_warning);
        assert!(a.detail.is_empty());

        // Negotiated *above* the advertised max is still AtCapability.
        let a = DataRateAssessment::evaluate(10_000, &b);
        assert_eq!(a.verdict, DataRateVerdict::AtCapability);
        assert!(!a.is_warning);
    }

    #[test]
    fn assessment_is_unknown_without_usable_inputs() {
        let b = parse(FS_ONLY_1_4).unwrap();
        // No speed-bearing capability.
        let a = DataRateAssessment::evaluate(12, &b);
        assert_eq!(a.verdict, DataRateVerdict::Unknown);
        assert!(!a.is_warning);
        assert!(a.summary.is_empty());

        // Unknown negotiated speed.
        let b = parse(LAN_5_2_1_1).unwrap();
        let a = DataRateAssessment::evaluate(0, &b);
        assert_eq!(a.verdict, DataRateVerdict::Unknown);
        assert!(!a.is_warning);
    }

    #[test]
    fn assessment_without_declared_floor_is_never_a_warning() {
        // SuperSpeed-capable device that declares no usable floor.
        let blob = [
            0x05, 0x0f, 0x0f, 0x00, 0x01, //
            0x0a, 0x10, 0x03, 0x00, 0x08, 0x00, 0x09, 0x00, 0x00, 0x00,
        ];
        let b = parse(&blob).unwrap();
        assert_eq!(b.max_capable_mbps(), 5_000);
        assert_eq!(b.functional_floor_mbps(), None);
        let a = DataRateAssessment::evaluate(480, &b);
        assert_eq!(a.verdict, DataRateVerdict::BelowCapability);
        assert!(!a.is_warning);
        assert_eq!(a.functional_floor_mbps, 0);
        assert!(a.detail.contains("no minimum speed"));
    }

    #[test]
    fn assessment_carries_gen_label_when_derivable() {
        let b = parse(ROOT_HUB_USB2).unwrap();
        let a = DataRateAssessment::evaluate(10_000, &b);
        assert_eq!(a.capable_gen, "Gen 2x1");
        assert_eq!(a.verdict, DataRateVerdict::AtCapability);
    }

    #[test]
    fn rate_str_formats_tiers() {
        assert_eq!(rate_str(480), "480 Mbps");
        assert_eq!(rate_str(12), "12 Mbps");
        assert_eq!(rate_str(SPEED_LOW_MBPS), "1.5 Mbps");
        assert_eq!(rate_str(5_000), "5 Gbps");
        assert_eq!(rate_str(10_000), "10 Gbps");
        assert_eq!(rate_str(1_500), "1.5 Gbps");
    }

    #[test]
    fn evaluate_sets_culprit_none_only_at_capability() {
        let lan = parse(LAN_5_2_1_1).unwrap();
        let root = parse(ROOT_HUB_USB2).unwrap();
        let fs = parse(FS_ONLY_1_4).unwrap();
        for (a, culprit) in [
            (DataRateAssessment::evaluate(10_000, &root), Culprit::None),
            (DataRateAssessment::evaluate(480, &lan), Culprit::Unknown),
            (DataRateAssessment::evaluate(480, &root), Culprit::Unknown),
            (DataRateAssessment::evaluate(12, &fs), Culprit::Unknown),
        ] {
            assert_eq!(a.culprit, culprit, "{a:?}");
            assert_eq!(a.limiting_hub_id, None);
            assert!(!a.companion_missing);
        }
        assert_eq!(
            DataRateAssessment::evaluate(480, &root).verdict,
            DataRateVerdict::Degraded
        );
    }

    // ---- attribute --------------------------------------------------------

    fn usb_dev(bus_port: &str, speed: u32, version: &str) -> UsbDevice {
        UsbDevice {
            bus_port: bus_port.into(),
            speed,
            version: version.into(),
            ..Default::default()
        }
    }

    fn usb_hub(bus_port: &str, speed: u32, version: &str) -> UsbDevice {
        UsbDevice {
            product: "4-Port USB 2.0 Hub".into(),
            is_hub: true,
            device_class: 0x09,
            ..usb_dev(bus_port, speed, version)
        }
    }

    /// A SuperSpeed-capable LAN adapter at `bus_port`, linked at `speed`.
    fn lan(bus_port: &str, speed: u32) -> UsbDevice {
        UsbDevice {
            bos: parse(LAN_5_2_1_1),
            ..usb_dev(bus_port, speed, "3.20")
        }
    }

    /// `LAN_5_2_1_1` with bFunctionalitySupport 0x03: needs SuperSpeed.
    const LAN_SS_FLOOR: &[u8] = &[
        0x05, 0x0f, 0x16, 0x00, 0x02, // BOS header, 2 caps
        0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, // USB 2.0 Extension
        0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x03, 0x0a, 0xff, 0x07, // SuperSpeed
    ];

    /// Evaluate `devs[0]` and attribute it against a topology of `devs`.
    fn attributed(devs: &[UsbDevice]) -> DataRateAssessment {
        let topo = Topology::build(devs, &[], &[], &[]);
        let mut a = devs[0].data_rate().unwrap();
        attribute(&mut a, &devs[0], &topo);
        a
    }

    #[test]
    fn attribute_names_the_usb2_hub_above() {
        let devs = [lan("2-1.1", 480), usb_hub("2-1", 480, "2.10")];
        let a = attributed(&devs);
        assert_eq!(a.verdict, DataRateVerdict::BelowCapability);
        assert_eq!(a.culprit, Culprit::Hub);
        assert_eq!(a.limiting_hub_id.as_deref(), Some("usb:2-1"));
        assert!(!a.companion_missing);
    }

    #[test]
    fn attribute_leaves_fast_capped_and_at_capability_devices_alone() {
        // Linked at 5 Gbps: at capability.
        let devs = [lan("2-1.1", 5_000), usb_hub("2-1", 480, "2.10")];
        let a = attributed(&devs);
        assert_eq!(a.verdict, DataRateVerdict::AtCapability);
        assert_eq!(a.culprit, Culprit::None);
        assert_eq!(a.limiting_hub_id, None);

        // Capability of only 480 Mbps: nothing a hub could be blamed for.
        let devs = [lan("2-1.1", 480), usb_hub("2-1", 480, "2.10")];
        let topo = Topology::build(&devs, &[], &[], &[]);
        let mut a = devs[0].data_rate().unwrap();
        a.capable_mbps = 480;
        let before = a.clone();
        attribute(&mut a, &devs[0], &topo);
        assert_eq!(a, before);

        // Negotiated above 480 Mbps but below capability.
        let root = parse(ROOT_HUB_USB2).unwrap();
        let mut a = DataRateAssessment::evaluate(5_000, &root);
        let before = a.clone();
        attribute(&mut a, &devs[0], &topo);
        assert_eq!(a, before);
    }

    #[test]
    fn attribute_never_blames_a_superspeed_capable_hub() {
        // `version` 3.x is SuperSpeed evidence.
        let devs = [lan("2-1.1", 480), usb_hub("2-1", 480, "3.20")];
        let a = attributed(&devs);
        assert_ne!(a.culprit, Culprit::Hub);
        assert_eq!(a.limiting_hub_id, None);

        // So is a hub BOS advertising 5 Gbps.
        let hub = UsbDevice {
            bos: parse(HUB_5_2),
            ..usb_hub("2-1", 480, "2.10")
        };
        let devs = [lan("2-1.1", 480), hub];
        let a = attributed(&devs);
        assert_ne!(a.culprit, Culprit::Hub);
        assert_eq!(a.limiting_hub_id, None);
    }

    #[test]
    fn degraded_hub_detail_names_the_hub_without_a_remedy() {
        let degraded = UsbDevice {
            bos: parse(LAN_SS_FLOOR),
            ..usb_dev("2-1.1", 480, "3.20")
        };
        let devs = [degraded, usb_hub("2-1", 480, "2.10")];
        let unattributed = devs[0].data_rate().unwrap();
        assert_eq!(unattributed.verdict, DataRateVerdict::Degraded);
        assert!(unattributed.detail.contains("faster port"));

        let a = attributed(&devs);
        assert_eq!(a.culprit, Culprit::Hub);
        assert_eq!(
            a.detail,
            "Limited by the USB 2.0 hub it is connected through, \
             4-Port USB 2.0 Hub (2-1), which runs at 480 Mbps"
        );
        assert_eq!(a.summary, unattributed.summary);

        // Without a hub to blame, today's detail stays byte for byte.
        let alone = attributed(&devs[..1]);
        assert_eq!(alone.detail, unattributed.detail);

        // BelowCapability keeps its (remedy-free) detail.
        let devs = [lan("2-1.1", 480), usb_hub("2-1", 480, "2.10")];
        let a = attributed(&devs);
        assert_eq!(a.detail, devs[0].data_rate().unwrap().detail);
    }

    /// A USB 2.0 hub at `bus_port` on root port `port`, its SuperSpeed
    /// companion `peer` (`""` for none).
    fn hub_on_port(bus_port: &str, port: &str, peer: &str) -> UsbDevice {
        UsbDevice {
            port_id: port.into(),
            port_peer_id: peer.into(),
            port_peer_state: if peer.is_empty() { "" } else { "not attached" }.into(),
            ..usb_hub(bus_port, 480, "2.10")
        }
    }

    fn root(bus: u32, speed: u32) -> UsbDevice {
        UsbDevice {
            is_root_hub: true,
            ..usb_hub(
                &format!("usb{bus}"),
                speed,
                if speed > 480 { "3.10" } else { "2.00" },
            )
        }
    }

    #[test]
    fn usb2_only_root_port_names_no_hub() {
        // WR-04: the root port has no SuperSpeed companion, so removing the
        // hub would still leave the device at 480 Mbps.
        let degraded = UsbDevice {
            bos: parse(LAN_SS_FLOOR),
            ..usb_dev("2-5.1", 480, "3.20")
        };
        let devs = [degraded.clone(), hub_on_port("2-5", "usb2-port5", "")];
        let a = attributed(&devs);
        assert_eq!(a.verdict, DataRateVerdict::Degraded);
        assert_eq!(a.culprit, Culprit::Unknown);
        assert_eq!(a.limiting_hub_id, None);
        assert!(!a.companion_missing);
        assert_eq!(a.detail, devs[0].data_rate().unwrap().detail);

        // With a SuperSpeed companion the hub is the limit.
        let devs = [
            degraded.clone(),
            hub_on_port("2-5", "usb2-port5", "usb3-port5"),
        ];
        assert_eq!(attributed(&devs).culprit, Culprit::Hub);

        // Port unknown (no `port` link): no evidence either way, the hub is
        // named as before.
        let devs = [degraded.clone(), hub_on_port("2-5", "", "")];
        assert_eq!(attributed(&devs).culprit, Culprit::Hub);

        // A USB 2-only host: root hubs enumerated, none SuperSpeed.
        let devs = [degraded.clone(), hub_on_port("2-5", "", ""), root(2, 480)];
        assert_eq!(attributed(&devs).culprit, Culprit::Unknown);
        let devs = [
            degraded.clone(),
            hub_on_port("2-5", "", ""),
            root(2, 480),
            root(3, 5_000),
        ];
        assert_eq!(attributed(&devs).culprit, Culprit::Hub);

        // A SuperSpeed hub above proves SuperSpeed reaches the candidate.
        let lan_deep = UsbDevice {
            bos: parse(LAN_SS_FLOOR),
            ..usb_dev("2-5.2.1", 480, "3.20")
        };
        let devs = [
            lan_deep,
            UsbDevice {
                port_id: "usb2-port5".into(),
                ..usb_hub("2-5", 5_000, "3.20")
            },
            usb_hub("2-5.2", 480, "2.00"),
        ];
        let a = attributed(&devs);
        assert_eq!(a.culprit, Culprit::Hub);
        assert_eq!(a.limiting_hub_id.as_deref(), Some("usb:2-5.2"));
    }

    #[test]
    fn degraded_detail_names_a_full_speed_hub_as_usb_1_1() {
        // WR-03: a 12 Mbps hub is a USB 1.1 hub, not a USB 2.0 one.
        let degraded = UsbDevice {
            bos: parse(LAN_SS_FLOOR),
            ..usb_dev("2-1.1", 12, "3.20")
        };
        let hub = UsbDevice {
            product: "USB 1.1 Hub".into(),
            ..usb_hub("2-1", 12, "1.10")
        };
        let a = attributed(&[degraded, hub]);
        assert_eq!(a.culprit, Culprit::Hub);
        assert_eq!(a.limiting_hub_mbps, Some(12));
        assert_eq!(
            a.detail,
            "Limited by the USB 1.1 hub it is connected through, \
             USB 1.1 Hub (2-1), which runs at 12 Mbps"
        );

        let devs = [lan("2-1.1", 480), usb_hub("2-1", 480, "2.10")];
        assert_eq!(attributed(&devs).limiting_hub_mbps, Some(480));
    }

    #[test]
    fn hub_label_falls_back_to_usb_hub() {
        assert_eq!(
            hub_label(&usb_hub("2-1", 480, "2.10")),
            "4-Port USB 2.0 Hub (2-1)"
        );
        assert_eq!(hub_label(&usb_dev("3-2", 480, "2.00")), "USB hub (3-2)");
    }

    /// `HUB_5_2` with its Container ID zeroed (as a capture leaves it).
    const HUB_ZERO_CID: &[u8] = &[
        0x05, 0x0f, 0x2a, 0x00, 0x03, // BOS header, 3 caps
        0x07, 0x10, 0x02, 0x1e, 0xf4, 0x00, 0x00, // USB 2.0 Extension
        0x0a, 0x10, 0x03, 0x00, 0x0e, 0x00, 0x01, 0x0a, 0xff, 0x03, // SuperSpeed
        0x14, 0x10, 0x04, 0x00, // Container ID header + bReserved
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];

    /// The USB 2 half of a SuperSpeed hub at `bus_port` (480 Mbps, BOS with
    /// a 5 Gbps capability and Container ID), upstream peer in `peer_state`.
    fn ss_hub_usb2_half(bus_port: &str, blob: &[u8], peer_state: &str) -> UsbDevice {
        UsbDevice {
            product: "USB3.0 Hub".into(),
            bos: parse(blob),
            port_peer_state: peer_state.into(),
            ..usb_hub(bus_port, 480, "2.10")
        }
    }

    /// Its SuperSpeed twin, enumerated on bus 3.
    fn ss_hub_twin(bus_port: &str, blob: &[u8]) -> UsbDevice {
        UsbDevice {
            product: "USB3.0 Hub".into(),
            bos: parse(blob),
            ..usb_hub(bus_port, 5_000, "3.20")
        }
    }

    #[test]
    fn missing_superspeed_twin_sets_companion_missing_not_hub() {
        let devs = [
            lan("2-1.1", 480),
            ss_hub_usb2_half("2-1", HUB_5_2, "not attached"),
        ];
        let a = attributed(&devs);
        assert_eq!(a.culprit, Culprit::Unknown);
        assert!(a.companion_missing);
        assert_eq!(a.limiting_hub_id, None);
    }

    #[test]
    fn container_id_twin_clears_companion_missing() {
        let devs = [
            lan("2-1.1", 480),
            ss_hub_usb2_half("2-1", HUB_5_2, "not attached"),
            ss_hub_twin("3-1", HUB_5_2),
        ];
        let a = attributed(&devs);
        assert_eq!(a.culprit, Culprit::Unknown);
        assert!(!a.companion_missing);
        assert_eq!(a.limiting_hub_id, None);

        // Twin present, a USB 2.0 hub further down: that hub is named.
        let devs = [
            lan("2-1.4.1", 480),
            ss_hub_usb2_half("2-1", HUB_5_2, "not attached"),
            ss_hub_twin("3-1", HUB_5_2),
            usb_hub("2-1.4", 480, "2.00"),
        ];
        let a = attributed(&devs);
        assert_eq!(a.culprit, Culprit::Hub);
        assert_eq!(a.limiting_hub_id.as_deref(), Some("usb:2-1.4"));
    }

    /// BOS of a SuperSpeed hub's USB 2 half that publishes no SuperSpeed
    /// capability: a USB 2.0 Extension and `HUB_5_2`'s Container ID only.
    fn usb2_half_bos_without_ss_cap() -> Vec<u8> {
        let ss = parse(HUB_5_2).unwrap();
        let cid = ss.container_id().expect("HUB_5_2 has a Container ID");
        let mut blob = vec![
            0x05, 0x0f, 0x20, 0x00, 0x02, // BOS header, 2 caps
            0x07, 0x10, 0x02, 0x1e, 0xf4, 0x00, 0x00, // USB 2.0 Extension
            0x14, 0x10, 0x04, 0x00, // Container ID header + bReserved
        ];
        blob.extend_from_slice(&cid);
        blob
    }

    #[test]
    fn container_id_twin_counts_without_a_superspeed_capability() {
        // CR-01: the USB 2 half (bcdUSB 2.10) shows no SuperSpeed evidence of
        // its own, but its twin with the same Container ID is up on bus 3.
        let half_bos = usb2_half_bos_without_ss_cap();
        let half = UsbDevice {
            product: "USB3.0 Hub".into(),
            bos: parse(&half_bos),
            ..usb_hub("2-1", 480, "2.10")
        };
        assert!(!hub_has_superspeed_evidence(&half));
        let degraded = UsbDevice {
            bos: parse(LAN_SS_FLOOR),
            ..usb_dev("2-1.1", 480, "3.20")
        };
        let devs = [degraded, half, ss_hub_twin("3-1", HUB_5_2)];
        let a = attributed(&devs);
        assert_eq!(a.verdict, DataRateVerdict::Degraded);
        assert_eq!(a.culprit, Culprit::Unknown);
        assert_eq!(a.limiting_hub_id, None);
        assert!(!a.companion_missing);
        assert_eq!(a.detail, devs[0].data_rate().unwrap().detail);

        // Without the twin the same half is a plain USB 2.0 hub.
        let a = attributed(&devs[..2]);
        assert_eq!(a.culprit, Culprit::Hub);
        assert_eq!(a.limiting_hub_id.as_deref(), Some("usb:2-1"));

        // An upstream peer `configured` keeps it from being named too.
        let mut devs = devs[..2].to_vec();
        devs[1].port_peer_state = "configured".into();
        let a = attributed(&devs);
        assert_eq!(a.culprit, Culprit::Unknown);
        assert_eq!(a.limiting_hub_id, None);
        assert!(!a.companion_missing);
    }

    #[test]
    fn firmware_peer_link_alone_never_names_a_culprit() {
        for state in ["configured", "suspended"] {
            let devs = [lan("2-1.1", 480), ss_hub_usb2_half("2-1", HUB_5_2, state)];
            let a = attributed(&devs);
            assert_eq!(a.culprit, Culprit::Unknown, "{state}");
            assert!(!a.companion_missing, "{state}");
            assert_eq!(a.limiting_hub_id, None, "{state}");
        }
    }

    #[test]
    fn all_zero_container_id_is_never_a_twin() {
        let devs = [
            lan("2-1.1", 480),
            ss_hub_usb2_half("2-1", HUB_ZERO_CID, "not attached"),
            ss_hub_twin("3-1", HUB_ZERO_CID),
        ];
        let a = attributed(&devs);
        assert!(a.companion_missing);
        assert_eq!(a.culprit, Culprit::Unknown);
    }

    #[test]
    fn degraded_companion_detail_points_at_the_superspeed_link() {
        let degraded = UsbDevice {
            bos: parse(LAN_SS_FLOOR),
            ..usb_dev("2-1.1", 480, "3.20")
        };
        let devs = [degraded, ss_hub_usb2_half("2-1", HUB_5_2, "not attached")];
        let a = attributed(&devs);
        assert_eq!(a.verdict, DataRateVerdict::Degraded);
        assert!(a.companion_missing);
        assert_eq!(
            a.detail,
            "Only the USB 2 half of USB3.0 Hub (2-1) enumerated; \
             its SuperSpeed link (cable or host port) did not come up"
        );
        assert!(!a.detail.contains("faster port"));
    }

    #[test]
    fn attribute_names_the_usb2_hub_nearest_the_root() {
        let devs = [
            lan("2-1.2.1", 480),
            usb_hub("2-1", 480, "2.00"),
            usb_hub("2-1.2", 480, "2.00"),
        ];
        let a = attributed(&devs);
        assert_eq!(a.culprit, Culprit::Hub);
        assert_eq!(a.limiting_hub_id.as_deref(), Some("usb:2-1"));
    }

    #[test]
    fn attribute_skips_fast_hubs_and_ignores_orphans() {
        // A 5 Gbps hub on top, a USB 2.0 hub below it.
        let devs = [
            lan("2-1.2.1", 480),
            usb_hub("2-1", 5_000, "3.20"),
            usb_hub("2-1.2", 480, "2.00"),
        ];
        let a = attributed(&devs);
        assert_eq!(a.limiting_hub_id.as_deref(), Some("usb:2-1.2"));

        // Parent hub not enumerated: the chain is unknown, nothing is named.
        let devs = [lan("2-1.1", 480)];
        let a = attributed(&devs);
        assert_eq!(a.culprit, Culprit::Unknown);
        assert_eq!(a.limiting_hub_id, None);
    }

    #[test]
    fn verdict_labels_are_stable() {
        assert_eq!(DataRateVerdict::AtCapability.label(), "AtCapability");
        assert_eq!(DataRateVerdict::BelowCapability.label(), "BelowCapability");
        assert_eq!(DataRateVerdict::Degraded.label(), "Degraded");
        assert_eq!(DataRateVerdict::Unknown.label(), "Unknown");
    }
}
