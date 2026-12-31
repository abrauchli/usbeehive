//! System batteries and external supplies, chosen by `type` and `scope`, never by name. `scope` is
//! read first, so a `Device` battery (often named after a Bluetooth MAC) is skipped before any
//! other read. Never writes a charge attribute.

use std::path::Path;

use super::reader::{self, Sysfs};
use crate::battery::{
    microwatts_to_mw, BatteryState, BatteryStatus, ChargeBehaviour, ChargeType, PowerSupplies,
    SupplyKind,
};

/// What the supply at `dir` is; `None` for `scope` `Device`, checked before any other attribute is
/// read.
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

/// `ac_online` stays `None`; the aggregate fills it.
fn read_battery(dir: &Path, name: String) -> BatteryState {
    let status = reader::read_attr(dir.join("status"))
        .map_or(BatteryStatus::Unknown, |s| BatteryStatus::from_kernel(&s));
    let charge_behaviour = reader::read_bracketed(dir.join("charge_behaviour"))
        .map(|b| ChargeBehaviour::from_kernel(&b.selected));
    // `charge_types` is bracketed; the older `charge_type` holds one value that may contain a space
    // (`Long Life`), so read it whole.
    let charge_type = reader::read_bracketed(dir.join("charge_types"))
        .map(|b| b.selected)
        .or_else(|| reader::read_attr(dir.join("charge_type")))
        .and_then(|t| ChargeType::from_kernel(&t));
    // Only a charging battery has power flowing into it.
    let charge_power_mw = if status == BatteryStatus::Charging {
        charge_power_mw(dir)
    } else {
        None
    };
    BatteryState {
        name,
        status,
        capacity_pct: percent(dir, "capacity"),
        charge_start_threshold_pct: percent(dir, "charge_control_start_threshold"),
        charge_end_threshold_pct: percent(dir, "charge_control_end_threshold"),
        charge_behaviour,
        charge_type,
        ac_online: None,
        charge_power_mw,
    }
}

/// The battery's power reading in mW: `power_now` (µW), or `current_now`
/// (µA) × `voltage_now` (µV) when `power_now` is absent.
fn charge_power_mw(dir: &Path) -> Option<u32> {
    let uw = reader::read_int(dir.join("power_now")).or_else(|| {
        let ua = reader::read_int(dir.join("current_now"))?;
        let uv = reader::read_int(dir.join("voltage_now"))?;
        // µA × µV = pW, hence / 10^6. i128 cannot overflow; saturation keeps the sign, so a
        // negative reading is still dropped.
        let uw = (i128::from(ua) * i128::from(uv)) / 1_000_000;
        Some(i64::try_from(uw).unwrap_or(if uw < 0 { i64::MIN } else { i64::MAX }))
    });
    microwatts_to_mw(uw)
}

impl Sysfs {
    /// System batteries and external supplies under `class/power_supply`, sorted by name;
    /// `scope=Device` ones are skipped.
    pub fn power_supplies(&self) -> PowerSupplies {
        let mut batteries = Vec::new();
        let mut external_online = Vec::new();
        let mut online_feeds = Vec::new();
        let mut mains_online = None;
        for dir in reader::subdirs(self.power_supply_dir()) {
            let Some(kind) = supply_kind(&dir) else {
                continue;
            };
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match kind {
                SupplyKind::Battery => batteries.push(read_battery(&dir, name)),
                SupplyKind::External => {
                    let online = reader::read_int(dir.join("online")).is_some_and(|v| v != 0);
                    external_online.push(online);
                    let mains = reader::read_attr(dir.join("type")).as_deref() == Some("Mains");
                    if mains {
                        mains_online = Some(mains_online == Some(true) || online);
                    }
                    if online && !mains {
                        online_feeds.push(name);
                    }
                }
            }
        }
        online_feeds.sort();
        let ac_online = if external_online.is_empty() {
            None
        } else {
            Some(external_online.contains(&true))
        };
        PowerSupplies {
            batteries,
            ac_online,
            online_feeds,
            mains_online,
        }
    }
}
