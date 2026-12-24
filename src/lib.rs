//! usbeehive: USB / USB-C / USB Power Delivery diagnostics for Linux.
//!
//! This crate ships the [`usbeehive`](https://crates.io/crates/usbeehive) CLI
//! plus a library API. Everything beyond the data types and decoders is
//! toggled by a Cargo feature, so consumers pull in only what they need:
//!
//! | Feature | Default | What it adds |
//! |---|---|---|
//! | (none) | always on | Pure data types ([`UsbDevice`], [`TypeCPort`], [`PowerDeliveryPort`], …), USB-PD VDO decoders ([`pd::decode_id_header`], [`pd::decode_cable_vdo`]), [`ChargingDiagnostic`], [`DeviceSummary`]. No IO. |
//! | `sysfs` | yes | [`Sysfs`] handle and [`DeviceManager`] — Linux `/sys` enumeration with an injectable root path. |
//! | `watch` | yes | libudev hotplug monitor: [`watch::Watcher`] + [`watch::run_loop`]. |
//! | `cli` | yes | The `usbeehive` binary (clap + JSON / text rendering). |
//! | `ethtool` | no | Each USB Ethernet adapter's best supported link mode over generic netlink, without root. Live `/sys` only; implies `sysfs`. |
//! | `dbus` | no | The `usbeehive::dbus` module and the `usbeehived` daemon, publishing `org.usbeehive.Devices6` and the deprecated `org.usbeehive.Devices5` on the session bus. Implies `watch`. |
//! | `drm` | no | The live display mode over KMS on `/dev/dri/cardN` for the display verdict: read-only ioctls, no root. Implies `sysfs`. |
//!
//! Library-only consumers can drop the binary deps:
//!
//! ```sh
//! cargo add usbeehive --no-default-features
//! # for the sysfs backend without the bin / hotplug:
//! cargo add usbeehive --no-default-features --features sysfs
//! ```
//!
//! # Example — decode a Cable VDO
//!
//! ```
//! use usbeehive::pd::{decode_cable_vdo, CableCurrent, CableKind, CableSpeed, PdRevision};
//!
//! // Passive Gen 2, 5 A, 50 V, EPR-capable (bit 17), PD 3.1 e-marker.
//! let raw = 2 | (2 << 5) | (3 << 9) | (1 << 17);
//! let v = decode_cable_vdo(raw, CableKind::Passive, PdRevision::parse("3.1"));
//! assert_eq!(v.speed, CableSpeed::Usb32Gen2);
//! assert_eq!(v.current_rating, CableCurrent::FiveAmp);
//! assert_eq!(v.max_watts, 240); // 48 V x 5 A; 100 W without the EPR bit
//! ```
//!
//! # Example — enumerate `/sys`
//!
//! ```no_run
//! # #[cfg(feature = "sysfs")] {
//! use usbeehive::DeviceManager;
//!
//! let mut mgr = DeviceManager::new();
//! mgr.refresh();
//! for s in mgr.devices() {
//!     println!("{}: {}", s.headline, s.subtitle);
//! }
//! # }
//! ```

#![warn(missing_docs)]
#![deny(unsafe_code)]

pub mod battery;
pub mod bos;
pub mod cable;
pub mod datalink;
pub mod diagnostic;
pub mod display;
pub mod edid;
pub mod emarker_silicon;
pub mod fault;
pub mod fingerprints;
pub mod net;
pub mod pd;
pub mod power;
pub mod report;
pub mod sources;
pub mod summary;
pub mod text;
pub mod thunderbolt;
pub mod topology;
pub mod trust;
pub mod typec;
pub mod usb;
pub mod usbclass;
pub mod usbids;
pub mod vendor;
pub mod verdict;

#[cfg(feature = "sysfs")]
pub mod sysfs;

#[cfg(feature = "watch")]
pub mod resume;
#[cfg(feature = "watch")]
pub mod watch;

pub use bos::{BosCapability, BosDescriptors, DataRateAssessment, DataRateVerdict};
pub use cable::CableInfo;
pub use diagnostic::{Bottleneck, ChargingDiagnostic};
pub use fault::{FaultHint, FaultNote, FaultTracker, OverCurrentNote, PartnerNote};
pub use net::NetAdapter;
pub use power::{PdoType, PowerDataObject, PowerDeliveryPort};
pub use summary::{Category, DeviceSummary, Status};
pub use thunderbolt::ThunderboltRouter;
pub use typec::{TypeCCable, TypeCIdentity, TypeCPartner, TypeCPort, TypeCPowerSupply};
pub use usb::{LinkSpeed, UsbDevice, UsbInterface};
pub use verdict::{Culprit, Family, Severity, VerdictRef};

#[cfg(feature = "sysfs")]
pub use sysfs::{
    error::{Error, Result},
    manager::{
        build_summaries, build_summaries_with, build_summaries_with_net, DeviceManager, Snapshot,
        SnapshotDiff,
    },
    reader::Sysfs,
    typec::ucsi_controller,
};

#[cfg(feature = "dbus")]
pub mod dbus;
