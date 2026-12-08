//! System batteries and external supplies under `/sys/class/power_supply`.
//!
//! Supplies are chosen by `type` and `scope`, never by name (CHG-01). The
//! `scope` attribute is read first: a `Device` supply (a HID mouse or
//! keyboard battery, often named after a Bluetooth MAC address) is skipped
//! before any other attribute is read. Every read goes through
//! [`super::reader`]; a missing or unparsable attribute is `None`, never an
//! error. This module never writes a charge attribute.
//!
//! The model lives in [`crate::battery`]; `supply_kind` is shared with
//! the `--capture-sysfs` filter so both select the same supplies.

use std::path::Path;

use super::reader::{self, Sysfs};
use crate::battery::{
    BatteryState, BatteryStatus, ChargeBehaviour, ChargeType, PowerSupplies, SupplyKind,
};

/// What the supply at `dir` is, or `None` when it is skipped.
///
/// Reads `scope` first: exactly `Device` gives `None` before `type` or any
/// other attribute is read. An absent, `System` or `Unknown` scope keeps
/// the supply, which is then classified by its `type`
/// ([`SupplyKind::from_type`]).
pub(crate) fn supply_kind(dir: &Path) -> Option<SupplyKind> {
    if reader::read_attr(dir.join("scope")).as_deref() == Some("Device") {
        return None;
    }
    reader::read_attr(dir.join("type")).and_then(|t| SupplyKind::from_type(&t))
}

/// A percentage attribute, kept only within 0..=100.
fn percent(dir: &Path, attr: &str) -> Option<u8> {
    reader::read_int(dir.join(attr))
        .and_then(|v| u8::try_from(v).ok())
        .filter(|v| *v <= 100)
}

/// One system battery at `dir`. `ac_online` is left `None`; the aggregate
/// fills it.
fn read_battery(dir: &Path, name: String) -> BatteryState {
    let status = reader::read_attr(dir.join("status"))
        .map_or(BatteryStatus::Unknown, |s| BatteryStatus::from_kernel(&s));
    let charge_behaviour = reader::read_bracketed(dir.join("charge_behaviour"))
        .map(|b| ChargeBehaviour::from_kernel(&b.selected));
    // `charge_types` is bracketed (`Fast [Standard] Long_Life`); the older
    // plain `charge_type` holds one value that may contain a space
    // (`Long Life`), so it is read whole, never through `read_bracketed`.
    let charge_type = reader::read_bracketed(dir.join("charge_types"))
        .map(|b| b.selected)
        .or_else(|| reader::read_attr(dir.join("charge_type")))
        .and_then(|t| ChargeType::from_kernel(&t));
    BatteryState {
        name,
        status,
        capacity_pct: percent(dir, "capacity"),
        charge_end_threshold_pct: percent(dir, "charge_control_end_threshold"),
        charge_behaviour,
        charge_type,
        ac_online: None,
    }
}

impl Sysfs {
    /// System batteries and external supplies under `class/power_supply`,
    /// sorted by name. A missing directory yields the empty default.
    ///
    /// `scope=Device` supplies are skipped before any other attribute is
    /// read; see [`PowerSupplies`] for how `ac_online` is derived.
    pub fn power_supplies(&self) -> PowerSupplies {
        let mut batteries = Vec::new();
        let mut external_online = Vec::new();
        for dir in reader::subdirs(self.power_supply_dir()) {
            let Some(kind) = supply_kind(&dir) else {
                continue;
            };
            match kind {
                SupplyKind::Battery => {
                    let name = dir
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    batteries.push(read_battery(&dir, name));
                }
                SupplyKind::External => {
                    external_online
                        .push(reader::read_int(dir.join("online")).is_some_and(|v| v != 0));
                }
            }
        }
        let ac_online = if external_online.is_empty() {
            None
        } else {
            Some(external_online.contains(&true))
        };
        PowerSupplies {
            batteries,
            ac_online,
        }
    }
}
