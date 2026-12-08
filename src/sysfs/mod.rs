//! Linux sysfs backend.
//!
//! Walks `/sys/bus/usb/devices`, `/sys/class/typec`,
//! `/sys/class/usb_power_delivery`, `/sys/class/power_supply` (system
//! batteries and AC supplies, see [`battery`]) and `/sys/class/net`, returning
//! the structured types from the rest of the crate. Construction goes through
//! a [`reader::Sysfs`] handle that carries the root path, so tests and
//! fixture-based tools can point enumeration at a captured tree on disk.
//! [`capture`] produces such a tree from a live system
//! (`Sysfs::capture_into`), with serial numbers stripped.
//!
//! With the `ethtool` feature, `ethtool.rs` adds one host-only query: each
//! USB network adapter's link modes over generic netlink, run only on a
//! live root ([`reader::Sysfs::is_live`]).
//!
//! ```no_run
//! use usbeehive::DeviceManager;
//!
//! let mut mgr = DeviceManager::new();
//! mgr.refresh();
//! println!("{} devices", mgr.devices().len());
//! ```

pub mod battery;
pub mod capture;
pub mod drm;
pub mod error;
#[cfg(feature = "ethtool")]
mod ethtool;
#[cfg(feature = "drm")]
mod kms;
pub mod manager;
pub mod net;
pub mod power;
pub mod reader;
pub mod thunderbolt;
pub mod typec;
pub mod usb;
