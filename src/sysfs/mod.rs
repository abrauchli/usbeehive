//! Linux sysfs backend.
//!
//! Walks `/sys/bus/usb/devices`, `/sys/class/typec`, and
//! `/sys/class/usb_power_delivery`, returning the structured types from
//! the rest of the crate. Construction goes through a [`reader::Sysfs`] handle
//! that carries the root path, so tests and fixture-based tools can
//! point enumeration at a captured tree on disk. [`capture`] produces such a
//! tree from a live system (`Sysfs::capture_into`), with serial numbers
//! stripped.
//!
//! ```no_run
//! use usbeehive::DeviceManager;
//!
//! let mut mgr = DeviceManager::new();
//! mgr.refresh();
//! println!("{} devices", mgr.devices().len());
//! ```

pub mod capture;
pub mod drm;
pub mod error;
#[cfg(feature = "drm")]
mod kms;
pub mod manager;
pub mod power;
pub mod reader;
pub mod thunderbolt;
pub mod typec;
pub mod usb;
