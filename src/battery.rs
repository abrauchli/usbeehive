//! The system battery and the external power supplies, as the Linux
//! `power_supply` class publishes them.
//!
//! Pure model, no IO: the sysfs reader (`Sysfs::power_supplies`, behind the
//! `sysfs` feature) fills a [`PowerSupplies`], and
//! [`PowerSupplies::battery_state`] folds it into the one [`BatteryState`]
//! the Type-C port summaries carry.
//!
//! Supplies are chosen by their `type` ([`SupplyKind::from_type`]) and
//! `scope`, never by name: battery names vary (`BAT0`, `BAT1`, `CMB0`,
//! `macsmc-battery`) and so do AC adapter names (`AC`, `ACAD`, `ADP1`). A
//! `scope=Device` supply (a HID mouse or keyboard battery) is not a system
//! supply and never reaches this model.
//!
//! Every kernel string maps through an explicit `match`; anything outside
//! the known set is the `Unknown` variant, never the raw string. The
//! `wire_token` functions return the Devices6 tokens of
//! DBUS-V6-DESIGN-SPEC tables 4.26 (status), 4.27 (charge behaviour) and
//! 4.28 (charge type). Devices5 never publishes this state, but on a UCSI
//! port the battery's charge power can change Devices5 contract values: a
//! charging battery that proves the port's UCSI voltage reading wrong
//! clears the active PDO, `pd_contract` and the request figures, and with
//! them `charging_diag` (see
//! [`crate::summary::DeviceSummary::from_typec_port_in`]).
//!
//! [`BatteryHold`] is the 5 s hold ([`ON_BATTERY_HOLD`]) the daemon and
//! `usbeehive --watch` put in front of the "Charger connected but running
//! on battery" verdict, so a charger that is still negotiating or a short
//! dip raises no warning. One-shot `usbeehive` answers at once.

use std::time::{Duration, Instant};

use serde::Serialize;

/// How long "running on battery while a charger is connected" must hold
/// before the daemon and `--watch` report it (D-11).
pub const ON_BATTERY_HOLD: Duration = Duration::from_secs(5);

/// Holds a condition back until it has been true for a whole hold period.
///
/// Pure: it never sleeps and never reads a clock. The caller passes `now`
/// on every [`Self::observe`] and schedules a wake at the instant it
/// returns. The daemon and `--watch` each own one; one-shot callers need
/// none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryHold {
    /// How long the condition must hold.
    hold: Duration,
    /// When the condition was first seen true in its current run; `None`
    /// while it is false.
    since: Option<Instant>,
}

impl Default for BatteryHold {
    /// A hold of [`ON_BATTERY_HOLD`].
    fn default() -> Self {
        BatteryHold::new(ON_BATTERY_HOLD)
    }
}

impl BatteryHold {
    /// A hold of `hold`. A zero hold reports a true condition at once.
    pub fn new(hold: Duration) -> Self {
        BatteryHold { hold, since: None }
    }

    /// Feed the condition as seen at `now`. Returns whether the hold has
    /// elapsed (report the condition) and the instant to look again.
    ///
    /// - A false condition resets the hold: `(false, None)`. The next true
    ///   condition waits the full hold again.
    /// - A true condition starts the hold on first sight. Before its
    ///   deadline the result is `(false, Some(deadline))`; at or after it,
    ///   `(true, None)`. A deadline that overflows [`Instant`] counts as
    ///   elapsed, so a returned wake is always a real instant after `now`.
    pub fn observe(&mut self, condition: bool, now: Instant) -> (bool, Option<Instant>) {
        if !condition {
            self.since = None;
            return (false, None);
        }
        let since = *self.since.get_or_insert(now);
        match since.checked_add(self.hold) {
            Some(deadline) if now < deadline => (false, Some(deadline)),
            _ => (true, None),
        }
    }
}

/// Kernel `power_supply` `status` of a battery (spec table 4.26).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BatteryStatus {
    /// `Charging`: the battery is charging.
    Charging,
    /// `Discharging`: the system runs on the battery.
    Discharging,
    /// `Not charging`: on external power, the battery is not charging
    /// (a charge limit, a hold or an inhibit).
    NotCharging,
    /// `Full`: the battery is full.
    Full,
    /// `Unknown`, an absent attribute or any other string. Never a fault.
    #[default]
    Unknown,
}

impl BatteryStatus {
    /// Map a kernel `status` string (surrounding whitespace ignored).
    pub fn from_kernel(s: &str) -> Self {
        match s.trim() {
            "Charging" => BatteryStatus::Charging,
            "Discharging" => BatteryStatus::Discharging,
            "Not charging" => BatteryStatus::NotCharging,
            "Full" => BatteryStatus::Full,
            _ => BatteryStatus::Unknown,
        }
    }

    /// The Devices6 token (spec table 4.26).
    pub fn wire_token(self) -> &'static str {
        match self {
            BatteryStatus::Charging => "charging",
            BatteryStatus::Discharging => "discharging",
            BatteryStatus::NotCharging => "not_charging",
            BatteryStatus::Full => "full",
            BatteryStatus::Unknown => "unknown",
        }
    }

    /// Aggregation rank: Discharging > Charging > Not charging > Full >
    /// Unknown. The highest rank of several batteries wins.
    fn rank(self) -> u8 {
        match self {
            BatteryStatus::Discharging => 4,
            BatteryStatus::Charging => 3,
            BatteryStatus::NotCharging => 2,
            BatteryStatus::Full => 1,
            BatteryStatus::Unknown => 0,
        }
    }
}

/// The selected value of the bracketed kernel `charge_behaviour`
/// (spec table 4.27).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeBehaviour {
    /// `auto`: normal charging.
    Auto,
    /// `inhibit-charge`: charging inhibited.
    InhibitCharge,
    /// `inhibit-charge-awake`: charging inhibited while the system is awake.
    InhibitChargeAwake,
    /// `force-discharge`: discharging even on external power.
    ForceDischarge,
    /// Any other value.
    Unknown,
}

impl ChargeBehaviour {
    /// Map the selected kernel `charge_behaviour` value.
    pub fn from_kernel(s: &str) -> Self {
        match s.trim() {
            "auto" => ChargeBehaviour::Auto,
            "inhibit-charge" => ChargeBehaviour::InhibitCharge,
            "inhibit-charge-awake" => ChargeBehaviour::InhibitChargeAwake,
            "force-discharge" => ChargeBehaviour::ForceDischarge,
            _ => ChargeBehaviour::Unknown,
        }
    }

    /// The Devices6 token (spec table 4.27).
    pub fn wire_token(self) -> &'static str {
        match self {
            ChargeBehaviour::Auto => "auto",
            ChargeBehaviour::InhibitCharge => "inhibit_charge",
            ChargeBehaviour::InhibitChargeAwake => "inhibit_charge_awake",
            ChargeBehaviour::ForceDischarge => "force_discharge",
            ChargeBehaviour::Unknown => "unknown",
        }
    }

    /// `true` when the behaviour keeps the battery from charging on
    /// external power (`inhibit-charge`, `inhibit-charge-awake`,
    /// `force-discharge`).
    pub fn holds_charge(self) -> bool {
        match self {
            ChargeBehaviour::InhibitCharge
            | ChargeBehaviour::InhibitChargeAwake
            | ChargeBehaviour::ForceDischarge => true,
            ChargeBehaviour::Auto | ChargeBehaviour::Unknown => false,
        }
    }
}

/// The selected kernel `charge_types` value, or the plain `charge_type`
/// (spec table 4.28).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargeType {
    /// `Trickle`.
    Trickle,
    /// `Fast`.
    Fast,
    /// `Standard`.
    Standard,
    /// `Adaptive`: firmware-managed charging.
    Adaptive,
    /// `Custom`: custom thresholds.
    Custom,
    /// `Long_Life` (`charge_types`) or `Long Life` (`charge_type`): a
    /// capped charge set by firmware.
    LongLife,
    /// `Bypass`: the battery is bypassed, the system runs from AC.
    Bypass,
    /// `Unknown` or any other value.
    Unknown,
}

impl ChargeType {
    /// Map a kernel charge type. `N/A` is `None` (the key is left out);
    /// any other unmapped value is `Some(ChargeType::Unknown)`.
    pub fn from_kernel(s: &str) -> Option<Self> {
        Some(match s.trim() {
            "N/A" => return None,
            "Trickle" => ChargeType::Trickle,
            "Fast" => ChargeType::Fast,
            "Standard" => ChargeType::Standard,
            "Adaptive" => ChargeType::Adaptive,
            "Custom" => ChargeType::Custom,
            "Long_Life" | "Long Life" => ChargeType::LongLife,
            "Bypass" => ChargeType::Bypass,
            _ => ChargeType::Unknown,
        })
    }

    /// The Devices6 token (spec table 4.28).
    pub fn wire_token(self) -> &'static str {
        match self {
            ChargeType::Trickle => "trickle",
            ChargeType::Fast => "fast",
            ChargeType::Standard => "standard",
            ChargeType::Adaptive => "adaptive",
            ChargeType::Custom => "custom",
            ChargeType::LongLife => "long_life",
            ChargeType::Bypass => "bypass",
            ChargeType::Unknown => "unknown",
        }
    }
}

/// What a `power_supply` entry is, from its kernel `type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplyKind {
    /// `Battery`: a battery (a system battery once `scope` is not
    /// `Device`).
    Battery,
    /// An external supply that can power the system: `Mains`, the `USB*`
    /// types, `BrickID` or `Wireless`.
    External,
}

impl SupplyKind {
    /// Map a kernel `type`. `UPS`, `Unknown` and anything else are `None`
    /// (ignored).
    pub fn from_type(s: &str) -> Option<Self> {
        match s.trim() {
            "Battery" => Some(SupplyKind::Battery),
            "Mains" | "USB" | "USB_C" | "USB_PD" | "USB_PD_DRP" | "USB_DCP" | "USB_CDP"
            | "USB_ACA" | "BrickID" | "Wireless" => Some(SupplyKind::External),
            _ => None,
        }
    }
}

/// The state of a system battery, or the aggregate of several
/// ([`PowerSupplies::battery_state`]).
///
/// A missing or unparsable attribute is `None` (`status` is
/// [`BatteryStatus::Unknown`]), never an error.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BatteryState {
    /// Kernel supply name, e.g. `BAT0`. For several batteries, the first
    /// by name.
    pub name: String,
    /// Kernel `status`.
    pub status: BatteryStatus,
    /// Kernel `capacity` in percent, only when within 0..=100. For several
    /// batteries, the rounded mean of the known values.
    pub capacity_pct: Option<u8>,
    /// Kernel `charge_control_start_threshold` in percent, only when within
    /// 0..=100: the capacity below which the firmware starts charging again
    /// after it stopped at the end threshold. For several batteries, the
    /// lowest known value. Left out of the serialized model when unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charge_start_threshold_pct: Option<u8>,
    /// Kernel `charge_control_end_threshold` in percent, only when within
    /// 0..=100. For several batteries, the lowest known value.
    pub charge_end_threshold_pct: Option<u8>,
    /// Selected kernel `charge_behaviour`, when published.
    pub charge_behaviour: Option<ChargeBehaviour>,
    /// Selected kernel `charge_types` (or plain `charge_type`); `None` when
    /// neither is published or the value is `N/A`.
    pub charge_type: Option<ChargeType>,
    /// `Some(true)` when an external supply is online, `Some(false)` when
    /// external supplies exist and none is online, `None` when no external
    /// supply is published. The reader leaves it `None` on each battery of
    /// [`PowerSupplies::batteries`]; [`PowerSupplies::battery_state`] fills
    /// it from [`PowerSupplies::ac_online`].
    pub ac_online: Option<bool>,
    /// Power flowing into the battery in mW, only while its status is
    /// `Charging`: the kernel's `power_now` (microwatts, divided by 1000),
    /// or `current_now` × `voltage_now` when `power_now` is absent. A
    /// kernel-derived reading, not a measurement usbeehive makes. For
    /// several batteries, the sum over the charging ones; `None` when no
    /// battery is charging or none publishes a reading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charge_power_mw: Option<u32>,
}

/// Every system battery and the external-supply state, as read from
/// `class/power_supply`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PowerSupplies {
    /// System batteries, sorted by name.
    pub batteries: Vec<BatteryState>,
    /// `Some(true)` if any external supply (`Mains`, `USB*`, ...) is online,
    /// `Some(false)` if external supplies exist and none is online, `None`
    /// if none is published.
    pub ac_online: Option<bool>,
    /// Names of the online external supplies other than `Mains`, sorted:
    /// the USB types (a UCSI port's own `ucsi-source-psy-*` among them),
    /// `BrickID` and `Wireless`. These can feed the battery besides a given
    /// USB-C port. `Mains` is left out: laptop firmware reports its ACPI AC
    /// adapter online for a USB-C charger too, so an online `Mains` does not
    /// show a second feed.
    pub online_feeds: Vec<String>,
    /// `Some(true)` if any `Mains` supply (an ACPI AC adapter) is online,
    /// `Some(false)` if `Mains` supplies are published and none is online,
    /// `None` if none is published. Unlike [`Self::ac_online`], a USB-C
    /// charger's own UCSI supply does not count, so `Some(false)` with that
    /// supply online means the firmware does not count the charger as AC.
    pub mains_online: Option<bool>,
}

impl PowerSupplies {
    /// The one battery state the summaries carry, or `None` without a
    /// system battery.
    ///
    /// Several batteries (a two-battery ThinkPad) aggregate: `name` of the
    /// first battery, the status that ranks highest in Discharging >
    /// Charging > Not charging > Full > Unknown, the rounded mean of the
    /// known capacities, the lowest known start and end thresholds, the
    /// charge behaviour of a battery that has that status (the first known
    /// one of any battery when none of them publishes it), and the first
    /// known charge type. `ac_online` comes from [`Self::ac_online`].
    pub fn battery_state(&self) -> Option<BatteryState> {
        let first = self.batteries.first()?;
        let status = self
            .batteries
            .iter()
            .map(|b| b.status)
            .max_by_key(|s| s.rank())
            .unwrap_or_default();
        let capacities: Vec<u32> = self
            .batteries
            .iter()
            .filter_map(|b| b.capacity_pct.map(u32::from))
            .collect();
        let capacity_pct = if capacities.is_empty() {
            None
        } else {
            let n = capacities.len() as u32;
            let sum: u32 = capacities.iter().sum();
            // Round half up: (2 * sum + n) / (2 * n).
            u8::try_from((2 * sum + n) / (2 * n)).ok()
        };
        Some(BatteryState {
            name: first.name.clone(),
            status,
            capacity_pct,
            charge_start_threshold_pct: self
                .batteries
                .iter()
                .filter_map(|b| b.charge_start_threshold_pct)
                .min(),
            charge_end_threshold_pct: self
                .batteries
                .iter()
                .filter_map(|b| b.charge_end_threshold_pct)
                .min(),
            charge_behaviour: self
                .batteries
                .iter()
                .filter(|b| b.status == status)
                .chain(&self.batteries)
                .find_map(|b| b.charge_behaviour),
            charge_type: self.batteries.iter().find_map(|b| b.charge_type),
            ac_online: self.ac_online,
            charge_power_mw: charge_power_sum(&self.batteries),
        })
    }
}

/// The summed `charge_power_mw` of the batteries whose status is
/// `Charging`, saturating; `None` when none of them has a reading.
fn charge_power_sum(batteries: &[BatteryState]) -> Option<u32> {
    batteries
        .iter()
        .filter(|b| b.status == BatteryStatus::Charging)
        .filter_map(|b| b.charge_power_mw)
        .reduce(u32::saturating_add)
}

/// Convert a kernel power reading in microwatts to milliwatts, saturating
/// at `u32::MAX`. Zero, negative (some drivers sign the discharge
/// direction) or absent readings are `None`.
#[cfg_attr(not(feature = "sysfs"), allow(dead_code))]
pub(crate) fn microwatts_to_mw(uw: Option<i64>) -> Option<u32> {
    uw.filter(|&v| v > 0)
        .map(|v| u32::try_from(v / 1000).unwrap_or(u32::MAX))
        .filter(|&mw| mw > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bat(
        name: &str,
        status: BatteryStatus,
        capacity: Option<u8>,
        end: Option<u8>,
    ) -> BatteryState {
        BatteryState {
            name: name.into(),
            status,
            capacity_pct: capacity,
            charge_end_threshold_pct: end,
            ..Default::default()
        }
    }

    fn aggregate(batteries: Vec<BatteryState>) -> Option<BatteryState> {
        PowerSupplies {
            batteries,
            ..Default::default()
        }
        .battery_state()
    }

    #[test]
    fn status_tokens_round_trip_from_kernel_strings() {
        for (kernel, token) in [
            ("Charging", "charging"),
            ("Discharging", "discharging"),
            ("Not charging", "not_charging"),
            ("Full", "full"),
            ("Unknown", "unknown"),
        ] {
            assert_eq!(BatteryStatus::from_kernel(kernel).wire_token(), token);
        }
        assert_eq!(
            BatteryStatus::from_kernel(" Not charging\n"),
            BatteryStatus::NotCharging
        );
        assert_eq!(
            BatteryStatus::from_kernel("charging"),
            BatteryStatus::Unknown
        );
        assert_eq!(
            BatteryStatus::from_kernel("Not_charging"),
            BatteryStatus::Unknown
        );
        assert_eq!(
            BatteryStatus::from_kernel("\u{1b}[31m"),
            BatteryStatus::Unknown
        );
    }

    #[test]
    fn charge_behaviour_tokens_round_trip_and_hold() {
        for (kernel, token, holds) in [
            ("auto", "auto", false),
            ("inhibit-charge", "inhibit_charge", true),
            ("inhibit-charge-awake", "inhibit_charge_awake", true),
            ("force-discharge", "force_discharge", true),
            ("turbo", "unknown", false),
        ] {
            let b = ChargeBehaviour::from_kernel(kernel);
            assert_eq!(b.wire_token(), token, "{kernel}");
            assert_eq!(b.holds_charge(), holds, "{kernel}");
        }
    }

    #[test]
    fn charge_type_tokens_round_trip_and_na_is_absent() {
        for (kernel, token) in [
            ("Trickle", "trickle"),
            ("Fast", "fast"),
            ("Standard", "standard"),
            ("Adaptive", "adaptive"),
            ("Custom", "custom"),
            ("Long_Life", "long_life"),
            ("Long Life", "long_life"),
            ("Bypass", "bypass"),
            ("Unknown", "unknown"),
            ("Turbo", "unknown"),
        ] {
            assert_eq!(
                ChargeType::from_kernel(kernel).map(ChargeType::wire_token),
                Some(token),
                "{kernel}"
            );
        }
        assert_eq!(ChargeType::from_kernel("N/A"), None);
        assert_eq!(
            ChargeType::from_kernel("Long_Life"),
            Some(ChargeType::LongLife)
        );
        assert_eq!(
            ChargeType::from_kernel("Long Life"),
            Some(ChargeType::LongLife)
        );
    }

    #[test]
    fn supply_kinds_come_from_the_type() {
        assert_eq!(SupplyKind::from_type("Battery"), Some(SupplyKind::Battery));
        for t in [
            "Mains",
            "USB",
            "USB_C",
            "USB_PD",
            "USB_PD_DRP",
            "USB_DCP",
            "USB_CDP",
            "USB_ACA",
            "BrickID",
            "Wireless",
        ] {
            assert_eq!(SupplyKind::from_type(t), Some(SupplyKind::External), "{t}");
        }
        for t in ["UPS", "Unknown", "battery", ""] {
            assert_eq!(SupplyKind::from_type(t), None, "{t}");
        }
    }

    #[test]
    fn two_batteries_aggregate_into_one_state() {
        let b = aggregate(vec![
            bat("BAT0", BatteryStatus::Full, Some(100), Some(80)),
            bat("BAT1", BatteryStatus::Discharging, Some(61), Some(75)),
        ])
        .unwrap();
        assert_eq!(b.name, "BAT0");
        assert_eq!(b.status, BatteryStatus::Discharging);
        // (100 + 61) / 2 = 80.5, rounded half up.
        assert_eq!(b.capacity_pct, Some(81));
        assert_eq!(b.charge_end_threshold_pct, Some(75));
    }

    #[test]
    fn the_lowest_known_start_threshold_wins() {
        let mut b0 = bat("BAT0", BatteryStatus::Full, Some(100), Some(80));
        b0.charge_start_threshold_pct = Some(75);
        let mut b1 = bat("BAT1", BatteryStatus::Full, Some(100), Some(80));
        b1.charge_start_threshold_pct = Some(70);
        let b2 = bat("BAT2", BatteryStatus::Full, Some(100), None);
        let b = aggregate(vec![b0, b1, b2]).unwrap();
        assert_eq!(b.charge_start_threshold_pct, Some(70));
        let b = aggregate(vec![bat("BAT0", BatteryStatus::Full, None, None)]).unwrap();
        assert_eq!(b.charge_start_threshold_pct, None);
    }

    #[test]
    fn status_precedence_and_unknown_capacities() {
        let b = aggregate(vec![
            bat("BAT0", BatteryStatus::Unknown, None, None),
            bat("BAT1", BatteryStatus::Full, None, Some(90)),
        ])
        .unwrap();
        assert_eq!(b.status, BatteryStatus::Full);
        assert_eq!(b.capacity_pct, None);
        assert_eq!(b.charge_end_threshold_pct, Some(90));
        let b = aggregate(vec![
            bat("BAT0", BatteryStatus::NotCharging, Some(70), None),
            bat("BAT1", BatteryStatus::Charging, None, None),
        ])
        .unwrap();
        assert_eq!(b.status, BatteryStatus::Charging);
        assert_eq!(b.capacity_pct, Some(70), "only known capacities count");
        let b = aggregate(vec![
            bat("BAT0", BatteryStatus::Full, None, None),
            bat("BAT1", BatteryStatus::NotCharging, None, None),
        ])
        .unwrap();
        assert_eq!(b.status, BatteryStatus::NotCharging);
    }

    #[test]
    fn first_known_behaviour_and_type_win() {
        let mut b0 = bat("BAT0", BatteryStatus::Full, None, None);
        b0.charge_type = Some(ChargeType::Standard);
        let mut b1 = bat("BAT1", BatteryStatus::Full, None, None);
        b1.charge_behaviour = Some(ChargeBehaviour::InhibitCharge);
        b1.charge_type = Some(ChargeType::LongLife);
        let b = aggregate(vec![b0, b1]).unwrap();
        assert_eq!(b.charge_behaviour, Some(ChargeBehaviour::InhibitCharge));
        assert_eq!(b.charge_type, Some(ChargeType::Standard));
    }

    #[test]
    fn the_behaviour_comes_from_the_battery_that_sets_the_status() {
        let mut b0 = bat("BAT0", BatteryStatus::NotCharging, None, None);
        b0.charge_behaviour = Some(ChargeBehaviour::Auto);
        let mut b1 = bat("BAT1", BatteryStatus::Discharging, None, None);
        b1.charge_behaviour = Some(ChargeBehaviour::ForceDischarge);
        let b = aggregate(vec![b0, b1]).unwrap();
        assert_eq!(b.status, BatteryStatus::Discharging);
        assert_eq!(b.charge_behaviour, Some(ChargeBehaviour::ForceDischarge));
        // That battery publishes none: the first known one stands in.
        let mut b0 = bat("BAT0", BatteryStatus::Full, None, None);
        b0.charge_behaviour = Some(ChargeBehaviour::InhibitCharge);
        let b1 = bat("BAT1", BatteryStatus::Discharging, None, None);
        let b = aggregate(vec![b0, b1]).unwrap();
        assert_eq!(b.charge_behaviour, Some(ChargeBehaviour::InhibitCharge));
    }

    #[test]
    fn status_aggregation_prefers_discharging() {
        let supplies = PowerSupplies {
            batteries: vec![
                BatteryState {
                    name: "BAT0".into(),
                    status: BatteryStatus::Full,
                    ..Default::default()
                },
                BatteryState {
                    name: "BAT1".into(),
                    status: BatteryStatus::Discharging,
                    ..Default::default()
                },
            ],
            ac_online: Some(false),
            ..Default::default()
        };
        let b = supplies.battery_state().unwrap();
        assert_eq!(b.name, "BAT0");
        assert_eq!(b.status, BatteryStatus::Discharging);
        assert_eq!(b.ac_online, Some(false));
    }

    fn charging_at(name: &str, status: BatteryStatus, mw: Option<u32>) -> BatteryState {
        BatteryState {
            name: name.into(),
            status,
            charge_power_mw: mw,
            ..Default::default()
        }
    }

    #[test]
    fn charge_power_sums_the_charging_batteries() {
        let b = aggregate(vec![
            charging_at("BAT0", BatteryStatus::Charging, Some(20_000)),
            charging_at("BAT1", BatteryStatus::Charging, Some(9_076)),
        ])
        .unwrap();
        assert_eq!(b.charge_power_mw, Some(29_076));

        // A discharging battery's reading never counts as charge power.
        let b = aggregate(vec![
            charging_at("BAT0", BatteryStatus::Charging, Some(20_000)),
            charging_at("BAT1", BatteryStatus::Discharging, Some(5_000)),
        ])
        .unwrap();
        assert_eq!(b.charge_power_mw, Some(20_000));

        let b = aggregate(vec![
            charging_at("BAT0", BatteryStatus::Charging, Some(u32::MAX)),
            charging_at("BAT1", BatteryStatus::Charging, Some(1)),
        ])
        .unwrap();
        assert_eq!(b.charge_power_mw, Some(u32::MAX), "saturating");
    }

    #[test]
    fn charge_power_is_none_without_a_charging_battery_or_a_reading() {
        for status in [
            BatteryStatus::Discharging,
            BatteryStatus::Full,
            BatteryStatus::NotCharging,
            BatteryStatus::Unknown,
        ] {
            let b = aggregate(vec![charging_at("BAT0", status, Some(10_000))]).unwrap();
            assert_eq!(b.charge_power_mw, None, "{status:?}");
        }
        let b = aggregate(vec![charging_at("BAT0", BatteryStatus::Charging, None)]).unwrap();
        assert_eq!(b.charge_power_mw, None, "no power_now");
    }

    #[test]
    fn microwatts_convert_to_milliwatts() {
        assert_eq!(microwatts_to_mw(Some(29_076_000)), Some(29_076));
        assert_eq!(microwatts_to_mw(Some(999)), None, "below 1 mW");
        assert_eq!(microwatts_to_mw(Some(0)), None);
        assert_eq!(microwatts_to_mw(Some(-5_000_000)), None);
        assert_eq!(microwatts_to_mw(None), None);
        assert_eq!(microwatts_to_mw(Some(i64::MAX)), Some(u32::MAX));
    }

    #[test]
    fn hold_reports_only_after_five_seconds() {
        let s = Duration::from_secs;
        let t0 = Instant::now();
        let mut hold = BatteryHold::default();
        assert_eq!(hold.observe(true, t0), (false, Some(t0 + s(5))));
        assert_eq!(hold.observe(true, t0 + s(2)), (false, Some(t0 + s(5))));
        assert_eq!(hold.observe(true, t0 + s(5)), (true, None));
        assert_eq!(hold.observe(false, t0 + s(6)), (false, None));
        // A fresh occurrence waits the whole hold again.
        assert_eq!(hold.observe(true, t0 + s(7)), (false, Some(t0 + s(12))));
        assert_eq!(hold.observe(true, t0 + s(13)), (true, None));
    }

    #[test]
    fn zero_hold_reports_at_once() {
        let mut hold = BatteryHold::new(Duration::ZERO);
        assert_eq!(hold.observe(true, Instant::now()), (true, None));
    }

    #[test]
    fn an_overflowing_deadline_counts_as_elapsed() {
        let mut hold = BatteryHold::new(Duration::MAX);
        assert_eq!(hold.observe(true, Instant::now()), (true, None));
    }

    #[test]
    fn no_battery_is_no_state() {
        let supplies = PowerSupplies {
            batteries: Vec::new(),
            ac_online: Some(true),
            ..Default::default()
        };
        assert_eq!(supplies.battery_state(), None);
    }
}
