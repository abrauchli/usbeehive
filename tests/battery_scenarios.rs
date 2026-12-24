//! Integration tests: the system battery and external supplies under
//! `class/power_supply` (CHG-01), from a sysfs fixture to the Type-C port
//! summary and the Devices6 `battery` section.

#![cfg(feature = "sysfs")]

mod fixture_builder;
use fixture_builder::*;

use std::path::Path;

use usbeehive::battery::{BatteryState, BatteryStatus, ChargeBehaviour, ChargeType};
use usbeehive::diagnostic::Bottleneck;
use usbeehive::summary::{Category, PowerRole, Status};
use usbeehive::verdict::{Culprit, FactValue, Family, Severity};
use usbeehive::{DeviceManager, Sysfs};

/// An empty Type-C `port0`, the summary that carries `battery`.
fn write_port0(root: &Path) {
    write_typec_port(
        root,
        "port0",
        &[
            ("data_role", "[host] device"),
            ("power_role", "[source] sink"),
            ("port_type", "dual"),
            ("orientation", "unknown"),
        ],
    );
}

/// A laptop on AC at its 80 % charge limit: `BAT0` plus `AC`.
fn write_laptop_at_limit(root: &Path) {
    write_port0(root);
    write_power_supply(
        root,
        "BAT0",
        &[
            ("type", "Battery"),
            ("scope", "System"),
            ("status", "Not charging"),
            ("capacity", "80"),
            ("charge_control_end_threshold", "80"),
            ("charge_types", "Fast [Standard] Long_Life"),
        ],
    );
    write_power_supply(root, "AC", &[("type", "Mains"), ("online", "1")]);
}

/// The `battery` of the `typec_port` summary after a refresh of `root`.
fn port_battery(root: &Path) -> Option<BatteryState> {
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
    mgr.refresh();
    let port = mgr
        .devices()
        .iter()
        .find(|s| s.category == Category::TypeCPort)
        .expect("typec_port summary");
    port.battery.clone()
}

#[test]
fn laptop_battery_reaches_the_port_summary() {
    let root = TempRoot::new("bat-limit");
    write_laptop_at_limit(root.path());
    let b = port_battery(root.path()).expect("battery");
    assert_eq!(b.name, "BAT0");
    assert_eq!(b.status, BatteryStatus::NotCharging);
    assert_eq!(b.capacity_pct, Some(80));
    assert_eq!(b.charge_end_threshold_pct, Some(80));
    assert_eq!(b.charge_type, Some(ChargeType::Standard));
    assert_eq!(b.charge_behaviour, None);
    assert_eq!(b.ac_online, Some(true));
}

#[test]
fn no_power_supply_directory_means_no_battery() {
    let root = TempRoot::new("bat-none");
    write_port0(root.path());
    assert_eq!(port_battery(root.path()), None);
}

#[test]
fn usb_device_summaries_never_carry_the_battery() {
    let root = TempRoot::new("bat-usb");
    write_laptop_at_limit(root.path());
    UsbDeviceFixture {
        bus_port: "1-1",
        vendor: 0x046d,
        product: 0xc52b,
        product_name: "USB Receiver",
        manufacturer: "Logitech",
        serial: "",
        speed_mbps: 12,
        max_power_ma: 98,
        version: "2.00",
        device_class: 0,
        bus_num: 1,
        dev_num: 2,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x03,
            sub_class: 1,
            protocol: 2,
            driver: "usbhid",
        }],
    }
    .write(root.path());
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root.path()));
    mgr.refresh();
    let usb: Vec<_> = mgr
        .devices()
        .iter()
        .filter(|s| s.category != Category::TypeCPort)
        .collect();
    assert!(!usb.is_empty(), "the USB device has a summary");
    assert!(usb.iter().all(|s| s.battery.is_none()));
}

// --- selection and parsing matrix (D-01, D-02, D-03, D-05) ---------------

type Supply<'a> = (&'a str, &'a [(&'a str, &'a str)]);

/// Refresh a fixture of `port0` plus `supplies` and return the port's
/// `battery`.
fn battery_with(label: &str, supplies: &[Supply<'_>]) -> Option<BatteryState> {
    let root = TempRoot::new(label);
    write_port0(root.path());
    for (name, fields) in supplies {
        write_power_supply(root.path(), name, fields);
    }
    port_battery(root.path())
}

/// The fields of a battery with only a `type` and a `status`.
fn plain_battery(status: &str) -> [(&str, &str); 2] {
    [("type", "Battery"), ("status", status)]
}

#[test]
fn hid_device_scope_battery_is_never_the_system_battery() {
    // A Bluetooth HID mouse: type Battery, scope Device, named after its MAC.
    // Everything but `scope` says "a discharging battery"; it must not count.
    let b = battery_with(
        "bat-hid",
        &[(
            "hid-00:00:00:00:00:00-battery",
            &[
                ("scope", "Device"),
                ("type", "Battery"),
                ("status", "Discharging"),
                ("capacity", "42"),
            ],
        )],
    );
    assert_eq!(b, None);
}

#[test]
fn device_scope_usb_supply_is_not_ac() {
    // An Apple MFi fast-charge peripheral: type USB, scope Device, online.
    let b = battery_with(
        "bat-mfi",
        &[
            ("BAT0", &plain_battery("Discharging")),
            (
                "apple_mfi_fastcharge",
                &[("scope", "Device"), ("type", "USB"), ("online", "1")],
            ),
        ],
    )
    .expect("battery");
    assert_eq!(b.ac_online, None);
}

#[test]
fn system_unknown_and_absent_scope_keep_the_battery() {
    // ACPI batteries publish `scope` inconsistently: absent, System or Unknown.
    for (i, scope) in [None, Some("System"), Some("Unknown")]
        .into_iter()
        .enumerate()
    {
        let mut fields = vec![("type", "Battery"), ("status", "Full")];
        if let Some(scope) = scope {
            fields.push(("scope", scope));
        }
        let b = battery_with(&format!("bat-scope-{i}"), &[("BAT0", &fields)]);
        assert_eq!(b.map(|b| b.status), Some(BatteryStatus::Full), "{scope:?}");
    }
}

#[test]
fn acad_offline_on_battery() {
    // An ACPI laptop whose adapter is called ACAD, unplugged.
    let b = battery_with(
        "bat-acad",
        &[
            ("ACAD", &[("type", "Mains"), ("online", "0")]),
            ("BAT0", &plain_battery("Discharging")),
        ],
    )
    .expect("battery");
    assert_eq!(b.status, BatteryStatus::Discharging);
    assert_eq!(b.ac_online, Some(false));
}

#[test]
fn macsmc_battery_and_ac() {
    // Apple silicon (Asahi): macsmc-battery and macsmc-ac.
    let b = battery_with(
        "bat-macsmc",
        &[
            ("macsmc-ac", &[("type", "Mains"), ("online", "1")]),
            (
                "macsmc-battery",
                &[
                    ("type", "Battery"),
                    ("status", "Charging"),
                    ("capacity", "55"),
                ],
            ),
        ],
    )
    .expect("battery");
    assert_eq!(b.name, "macsmc-battery");
    assert_eq!(b.status, BatteryStatus::Charging);
    assert_eq!(b.capacity_pct, Some(55));
    assert_eq!(b.ac_online, Some(true));
}

#[test]
fn two_battery_thinkpad_aggregates() {
    // A ThinkPad with an internal BAT0 and a removable BAT1.
    let b = battery_with(
        "bat-two",
        &[
            (
                "BAT1",
                &[
                    ("type", "Battery"),
                    ("status", "Discharging"),
                    ("capacity", "61"),
                    ("charge_control_start_threshold", "70"),
                    ("charge_control_end_threshold", "75"),
                ],
            ),
            (
                "BAT0",
                &[
                    ("type", "Battery"),
                    ("status", "Full"),
                    ("capacity", "100"),
                    ("charge_control_start_threshold", "75"),
                    ("charge_control_end_threshold", "80"),
                ],
            ),
            ("AC", &[("type", "Mains"), ("online", "0")]),
        ],
    )
    .expect("battery");
    assert_eq!(b.name, "BAT0");
    assert_eq!(b.status, BatteryStatus::Discharging);
    assert_eq!(b.capacity_pct, Some(81));
    assert_eq!(b.charge_start_threshold_pct, Some(70), "the lowest start");
    assert_eq!(b.charge_end_threshold_pct, Some(75));
    assert_eq!(b.ac_online, Some(false));
}

#[test]
fn out_of_range_capacity_is_dropped() {
    // A confused firmware reporting impossible percentages.
    for (i, capacity) in ["101", "-1", "eighty"].into_iter().enumerate() {
        let b = battery_with(
            &format!("bat-cap-{i}"),
            &[("BAT0", &[("type", "Battery"), ("capacity", capacity)])],
        )
        .expect("battery");
        assert_eq!(b.capacity_pct, None, "{capacity}");
    }
}

#[test]
fn zero_end_threshold_is_kept() {
    // A driver that reports 0 for an end threshold is a value, not absence.
    let b = battery_with(
        "bat-end0",
        &[(
            "BAT0",
            &[("type", "Battery"), ("charge_control_end_threshold", "0")],
        )],
    )
    .expect("battery");
    assert_eq!(b.charge_end_threshold_pct, Some(0));
}

#[test]
fn start_threshold_is_read_and_range_checked() {
    // thinkpad_acpi: charging restarts below `charge_control_start_threshold`.
    let b = battery_with(
        "bat-start",
        &[(
            "BAT0",
            &[
                ("type", "Battery"),
                ("charge_control_start_threshold", "75"),
                ("charge_control_end_threshold", "80"),
            ],
        )],
    )
    .expect("battery");
    assert_eq!(b.charge_start_threshold_pct, Some(75));
    // Missing: most drivers publish only the end threshold, or neither.
    let b = battery_with("bat-start-none", &[("BAT0", &[("type", "Battery")])]).expect("battery");
    assert_eq!(b.charge_start_threshold_pct, None);
    for (i, start) in ["101", "abc", "-1"].into_iter().enumerate() {
        let b = battery_with(
            &format!("bat-start-bad-{i}"),
            &[(
                "BAT0",
                &[
                    ("type", "Battery"),
                    ("charge_control_start_threshold", start),
                ],
            )],
        )
        .expect("battery");
        assert_eq!(b.charge_start_threshold_pct, None, "{start}");
    }
}

#[test]
fn ideapad_conservation_mode_is_long_life() {
    // Lenovo IdeaPad / Yoga (ideapad-laptop GBMD v2): `charge_types`.
    let b = battery_with(
        "bat-ideapad",
        &[(
            "BAT1",
            &[
                ("type", "Battery"),
                ("charge_types", "Fast Standard [Long_Life]"),
            ],
        )],
    )
    .expect("battery");
    assert_eq!(b.charge_type, Some(ChargeType::LongLife));
}

#[test]
fn plain_charge_type_long_life_with_a_space() {
    // An older kernel: no `charge_types`, plain `charge_type` "Long Life".
    let b = battery_with(
        "bat-chgtype",
        &[("BAT0", &[("type", "Battery"), ("charge_type", "Long Life")])],
    )
    .expect("battery");
    assert_eq!(b.charge_type, Some(ChargeType::LongLife));
}

#[test]
fn charge_type_na_is_absent() {
    // Most ACPI batteries: `charge_type` N/A.
    let b = battery_with(
        "bat-na",
        &[("BAT0", &[("type", "Battery"), ("charge_type", "N/A")])],
    )
    .expect("battery");
    assert_eq!(b.charge_type, None);
}

#[test]
fn thinkpad_inhibit_charge_behaviour() {
    // thinkpad_acpi with charging inhibited by the user.
    let b = battery_with(
        "bat-inhibit",
        &[(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Not charging"),
                ("charge_behaviour", "auto [inhibit-charge] force-discharge"),
            ],
        )],
    )
    .expect("battery");
    assert_eq!(b.charge_behaviour, Some(ChargeBehaviour::InhibitCharge));
    assert_eq!(b.status, BatteryStatus::NotCharging);
}

#[test]
fn bare_battery_has_unknown_status_and_no_facts() {
    // A minimal driver that publishes nothing but its type.
    let b = battery_with("bat-bare", &[("BAT0", &[("type", "Battery")])]).expect("battery");
    assert_eq!(
        b,
        BatteryState {
            name: "BAT0".into(),
            status: BatteryStatus::Unknown,
            capacity_pct: None,
            charge_start_threshold_pct: None,
            charge_end_threshold_pct: None,
            charge_behaviour: None,
            charge_type: None,
            ac_online: None,
            charge_power_mw: None,
        }
    );
}

// --- battery-aware charging verdicts (CHG-02) ----------------------------

/// Apple's USB-IF vendor ID.
const APPLE_VID: u32 = 0x05AC;
/// ID header product type (bits 29..27): passive cable.
const PASSIVE_CABLE: u32 = 3 << 27;

fn fixed_pdo(voltage_mv: u32, current_ma: u32) -> PdoFixture {
    PdoFixture {
        voltage_mv,
        current_ma,
        power_mw: voltage_mv * current_ma / 1000,
        kind: "fixed_supply",
        min_voltage_mv: 0,
        max_voltage_mv: 0,
    }
}

/// The 140 W EPR charger PDOs: 5/9/15 V at 3 A, 20/28 V at 5 A.
fn epr_charger_pdos() -> [PdoFixture; 5] {
    [
        fixed_pdo(5000, 3000),
        fixed_pdo(9000, 3000),
        fixed_pdo(15_000, 3000),
        fixed_pdo(20_000, 5000),
        fixed_pdo(28_000, 5000),
    ]
}

/// `port0-cable`: passive, Type-C plug, the given Cable VDO.
fn write_cable_vdo(root: &Path, vdo: u32) {
    write_typec_cable(
        root,
        "port0",
        "passive",
        "type-c",
        &[
            ("id_header", PASSIVE_CABLE | APPLE_VID),
            ("cert_stat", 0),
            ("product", 0),
            ("product_type_vdo1", vdo),
        ],
    );
    write_cable_pd_revision(root, "port0", "3.1");
}

/// The golden `epr_charger_epr_cable` layout: the sink port0 of a laptop
/// with a 140 W EPR charger through a 240 W EPR cable. No UCSI supply, so
/// no PDO is active and nothing is requested.
fn write_epr_charger_epr_cable(root: &Path) {
    write_typec_port(
        root,
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("port_type", "dual"),
            ("orientation", "normal"),
            ("usb_power_delivery_revision", "3.1"),
            ("power_operation_mode", "usb_power_delivery"),
        ],
    );
    write_typec_partner(root, "port0", "device", &[]);
    write_pd_port(root, "pd0", 0, &epr_charger_pdos());
    write_cable_vdo(root, 2 | (2 << 5) | (3 << 9) | (1 << 17));
}

/// The refreshed `typec_port` summary of `root`.
fn port_summary(root: &Path) -> usbeehive::summary::DeviceSummary {
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
    mgr.refresh();
    mgr.devices()
        .iter()
        .find(|s| s.category == Category::TypeCPort)
        .expect("typec_port summary")
        .clone()
}

#[test]
fn full_battery_on_a_charger_port_is_battery_full() {
    // A laptop left on its 140 W charger at 100 %.
    let root = TempRoot::new("chg-full");
    let r = root.path();
    write_epr_charger_epr_cable(r);
    write_power_supply(
        r,
        "BAT0",
        &[("type", "Battery"), ("status", "Full"), ("capacity", "100")],
    );
    write_power_supply(r, "AC", &[("type", "Mains"), ("online", "1")]);
    let s = port_summary(r);

    let charging = s.charging.as_ref().expect("charging verdict");
    assert_eq!(charging.bottleneck, Bottleneck::BatteryFull);
    assert_eq!(charging.summary, "Battery full");
    // Devices5's value is the frozen classifier, untouched by the battery.
    let legacy = s.charging_diag.as_ref().expect("charging_diag");
    assert_eq!(legacy.bottleneck, Bottleneck::Fine);
    assert_eq!(legacy.summary, "Charging at up to 140W");

    let v = s.verdicts();
    let v = v
        .iter()
        .find(|v| v.family == Family::Charging)
        .expect("charging verdict");
    assert_eq!(v.code, "battery_full");
    assert_eq!(v.severity, Severity::Info);
    assert_eq!(v.culprit, Culprit::Battery);
    assert_eq!(
        v.fact("battery_status"),
        Some(&FactValue::Str("full".into()))
    );
    assert_eq!(v.fact("capacity_pct"), Some(&FactValue::UInt(100)));
}

/// The UCSI sink-limit layout: port0 under a UCSI controller with the 140 W
/// EPR charger and EPR cable, its UCSI supply online at 28 V / 0.25 A, so
/// the 140 W contract is active and the laptop requests 7 W (`SinkLimit`
/// without a battery).
fn write_ucsi_sink_limit(root: &Path) {
    let controller = "USBC000:00";
    write_typec_port_under_ucsi(
        root,
        controller,
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("port_type", "dual"),
            ("orientation", "normal"),
            ("usb_power_delivery_revision", "3.1"),
            ("power_operation_mode", "usb_power_delivery"),
        ],
    );
    write_typec_partner(root, "port0", "device", &[]);
    write_ucsi_source_psy(
        root,
        controller,
        1,
        &[
            ("online", "1"),
            ("voltage_now", "28000000"),
            ("current_now", "250000"),
        ],
    );
    write_pd_port(root, "pd0", 0, &epr_charger_pdos());
    write_cable_vdo(root, 2 | (2 << 5) | (3 << 9) | (1 << 17));
}

/// A 50 V 5 A cable without the EPR bit (100 W) on the 140 W charger.
fn write_epr_charger_spr_cable(root: &Path) {
    write_epr_charger_epr_cable(root);
    write_cable_vdo(root, 2 | (2 << 5) | (3 << 9));
}

fn write_bat0(root: &Path, fields: &[(&str, &str)]) {
    let mut all = vec![("type", "Battery")];
    all.extend_from_slice(fields);
    write_power_supply(root, "BAT0", &all);
}

fn write_ac(root: &Path) {
    write_power_supply(root, "AC", &[("type", "Mains"), ("online", "1")]);
}

/// The battery-aware `charging` of the port and the code of its charging
/// verdict.
fn charging_of(root: &Path) -> (Bottleneck, String) {
    let s = port_summary(root);
    let b = s.charging.as_ref().expect("charging").bottleneck;
    let code = s
        .verdicts()
        .into_iter()
        .find(|v| v.family == Family::Charging)
        .expect("charging verdict")
        .code
        .to_string();
    (b, code)
}

#[test]
fn thinkpad_at_its_threshold_on_a_dock_is_charge_limit_reached() {
    let root = TempRoot::new("chg-limit");
    let r = root.path();
    write_ucsi_sink_limit(r);
    write_bat0(
        r,
        &[
            ("status", "Not charging"),
            ("capacity", "80"),
            ("charge_control_end_threshold", "80"),
        ],
    );
    write_ac(r);
    let s = port_summary(r);
    assert_eq!(
        s.charging_diag.as_ref().unwrap().bottleneck,
        Bottleneck::SinkLimit,
        "the fixture really is the hedged SinkLimit case"
    );
    assert_eq!(
        charging_of(r),
        (
            Bottleneck::ChargeLimitReached,
            "charge_limit_reached".into()
        )
    );
}

#[test]
fn discharging_just_under_the_threshold_is_charge_paused() {
    // No start threshold: the hedged five-point band (D-29).
    let root = TempRoot::new("chg-limit-dis");
    let r = root.path();
    write_ucsi_sink_limit(r);
    write_bat0(
        r,
        &[
            ("status", "Discharging"),
            ("capacity", "79"),
            ("charge_control_end_threshold", "80"),
        ],
    );
    write_ac(r);
    assert_eq!(
        charging_of(r),
        (Bottleneck::ChargePaused, "charge_paused".into())
    );
}

/// The ThinkPad from the F2 hardware UAT: 78 % with a 75 % start and an
/// 80 % end threshold on a USB-C dock, the firmware waiting for 75 %.
fn write_thinkpad_charge_paused(root: &Path) {
    write_ucsi_sink_limit(root);
    write_bat0(
        root,
        &[
            ("status", "Not charging"),
            ("capacity", "78"),
            ("charge_control_start_threshold", "75"),
            ("charge_control_end_threshold", "80"),
        ],
    );
    write_ac(root);
}

#[test]
fn thinkpad_between_its_thresholds_is_charge_paused() {
    let root = TempRoot::new("chg-paused");
    let r = root.path();
    write_thinkpad_charge_paused(r);
    assert_eq!(
        charging_of(r),
        (Bottleneck::ChargePaused, "charge_paused".into())
    );
    let c = port_summary(r).charging.expect("charging");
    assert_eq!(c.summary, "Charging paused");
    assert_eq!(
        c.detail,
        "The battery is at 78%; charging resumes below 75% and stops at 80%"
    );
}

/// WR-03: thinkpad_acpi publishes `charge_control_end_threshold` 100 when no
/// limit is set. A laptop at 97 % discharging on a charger that cannot keep
/// up is on battery, not at a charge limit.
#[test]
fn a_100_percent_end_threshold_is_no_charge_limit() {
    let root = TempRoot::new("chg-end-100");
    let r = root.path();
    write_epr_charger_epr_cable(r);
    write_bat0(
        r,
        &[
            ("status", "Discharging"),
            ("capacity", "97"),
            ("charge_control_end_threshold", "100"),
        ],
    );
    write_ac(r);
    assert_eq!(
        charging_of(r),
        (
            Bottleneck::OnBatteryWithCharger,
            "on_battery_with_charger".into()
        )
    );
    let texts = charging_texts(&port_summary(r));
    assert!(!texts.contains("charge limit of 100%"), "{texts}");
}

#[test]
fn ideapad_conservation_mode_is_firmware_charge_limit() {
    let root = TempRoot::new("chg-longlife");
    let r = root.path();
    write_epr_charger_epr_cable(r);
    write_bat0(
        r,
        &[
            ("status", "Not charging"),
            ("capacity", "79"),
            ("charge_types", "Fast Standard [Long_Life]"),
        ],
    );
    write_ac(r);
    assert_eq!(
        charging_of(r),
        (
            Bottleneck::FirmwareChargeLimit,
            "firmware_charge_limit".into()
        )
    );
}

#[test]
fn inhibit_charge_is_charging_on_hold() {
    let root = TempRoot::new("chg-hold");
    let r = root.path();
    write_epr_charger_epr_cable(r);
    write_bat0(
        r,
        &[
            ("status", "Not charging"),
            ("capacity", "55"),
            ("charge_behaviour", "auto [inhibit-charge] force-discharge"),
        ],
    );
    write_ac(r);
    assert_eq!(
        charging_of(r),
        (Bottleneck::ChargingOnHold, "charging_on_hold".into())
    );
}

#[test]
fn force_discharge_is_charging_on_hold_not_on_battery() {
    let root = TempRoot::new("chg-force");
    let r = root.path();
    write_epr_charger_epr_cable(r);
    write_bat0(
        r,
        &[
            ("status", "Discharging"),
            ("capacity", "60"),
            ("charge_behaviour", "auto inhibit-charge [force-discharge]"),
        ],
    );
    write_ac(r);
    assert_eq!(charging_of(r).0, Bottleneck::ChargingOnHold);
}

#[test]
fn unexplained_not_charging_is_not_charging() {
    let root = TempRoot::new("chg-not");
    let r = root.path();
    write_epr_charger_epr_cable(r);
    write_bat0(r, &[("status", "Not charging"), ("capacity", "60")]);
    write_ac(r);
    assert_eq!(
        charging_of(r),
        (Bottleneck::NotCharging, "not_charging".into())
    );
}

#[test]
fn discharging_on_a_charger_is_on_battery_with_charger_at_once() {
    // One-shot: no hold, the warning appears on the first refresh.
    let root = TempRoot::new("chg-onbat");
    let r = root.path();
    write_epr_charger_epr_cable(r);
    write_bat0(r, &[("status", "Discharging"), ("capacity", "60")]);
    write_ac(r);
    let s = port_summary(r);
    let v = s
        .verdicts()
        .into_iter()
        .find(|v| v.family == Family::Charging)
        .unwrap();
    assert_eq!(v.code, "on_battery_with_charger");
    assert_eq!(v.severity, Severity::Warning);
    assert_eq!(v.culprit, Culprit::Unknown);
    assert_eq!(v.fact("charger_max_mw"), Some(&FactValue::UInt(140_000)));
}

/// A laptop on battery that powers a dual-role partner (a phone, a power
/// bank): `port0` with role `[source] sink`, and a partner that publishes a
/// 5 V x 1.5 A source PDO all the same.
fn write_source_role_dual_partner(root: &Path) {
    write_typec_port(
        root,
        "port0",
        &[
            ("data_role", "[host] device"),
            ("power_role", "[source] sink"),
            ("port_type", "dual"),
            ("orientation", "normal"),
            ("power_operation_mode", "usb_power_delivery"),
        ],
    );
    write_typec_partner(
        root,
        "port0",
        "device",
        &[("id_header", 0), ("cert_stat", 0), ("product", 0)],
    );
    write_pd_port(root, "pd0", 0, &[fixed_pdo(5000, 1500)]);
    write_bat0(root, &[("status", "Discharging"), ("capacity", "61")]);
    write_power_supply(root, "AC", &[("type", "Mains"), ("online", "0")]);
}

/// CR-02: a laptop on battery powering a dual-role phone. Port0 is the
/// source (`[source] sink`), and the phone's PD node still publishes a
/// 5 V × 1.5 A source capability, so the port status reads charging. The
/// laptop is not on a charger: no `on_battery_with_charger` warning.
#[test]
fn source_role_port_on_battery_is_not_on_battery_with_charger() {
    let root = TempRoot::new("chg-source-role");
    let r = root.path();
    write_source_role_dual_partner(r);

    // No charging verdict of any kind: this laptop is the one that charges.
    let s = port_summary(r);
    assert!(s.is_sourcing());
    assert!(s.charging.is_none(), "{:?}", s.charging);
    assert!(s.charging_verdict().is_none());
    assert!(!s.verdicts().iter().any(|v| v.family == Family::Charging));
    assert_eq!(s.live_status(), Status::Sourcing);
    let live = s.live_power();
    assert_eq!(live.power_role, PowerRole::Source);
    assert_eq!((live.power_in_mw, live.contract_mw), (0, 0));

    // The fields keep the frozen Devices5 values.
    assert_eq!(s.status, Status::Charging);
    assert_eq!(s.power.power_role, PowerRole::Sink);
    assert_eq!(s.power.power_in_mw, 7_500);
    assert_eq!(
        s.charging_diag.as_ref().unwrap().summary,
        "Charging at up to 7W"
    );

    // The same port as the sink, on the same battery, still warns.
    write_typec_port(r, "port0", &[("power_role", "source [sink]")]);
    assert_eq!(
        charging_of(r),
        (
            Bottleneck::OnBatteryWithCharger,
            "on_battery_with_charger".into()
        )
    );
}

#[test]
fn cable_limit_wins_over_a_full_battery() {
    let root = TempRoot::new("chg-cable-full");
    let r = root.path();
    write_epr_charger_spr_cable(r);
    write_bat0(r, &[("status", "Full"), ("capacity", "100")]);
    write_ac(r);
    assert_eq!(
        charging_of(r),
        (Bottleneck::CableLimit, "cable_limit".into())
    );
}

#[test]
fn cable_limit_wins_over_discharging() {
    let root = TempRoot::new("chg-cable-dis");
    let r = root.path();
    write_epr_charger_spr_cable(r);
    write_bat0(r, &[("status", "Discharging"), ("capacity", "60")]);
    write_ac(r);
    assert_eq!(charging_of(r).0, Bottleneck::CableLimit);
}

#[test]
fn unknown_and_charging_status_keep_the_base_verdict() {
    for (i, status) in ["Unknown", "Charging"].into_iter().enumerate() {
        let root = TempRoot::new(&format!("chg-base-{i}"));
        let r = root.path();
        write_ucsi_sink_limit(r);
        write_bat0(
            r,
            &[
                ("status", status),
                ("capacity", "80"),
                ("charge_control_end_threshold", "80"),
            ],
        );
        write_ac(r);
        assert_eq!(
            charging_of(r),
            (Bottleneck::SinkLimit, "sink_limit".into()),
            "{status}"
        );
    }
}

#[test]
fn no_battery_keeps_the_previous_verdict() {
    for (i, layout) in [
        write_ucsi_sink_limit as fn(&Path),
        write_epr_charger_epr_cable,
        write_epr_charger_spr_cable,
    ]
    .into_iter()
    .enumerate()
    {
        let root = TempRoot::new(&format!("chg-nobat-{i}"));
        layout(root.path());
        let s = port_summary(root.path());
        let legacy = s.charging_diag.as_ref().unwrap();
        let charging = s.charging.as_ref().unwrap();
        assert_eq!(charging.bottleneck, legacy.bottleneck);
        assert_eq!(charging.summary, legacy.summary);
        assert_eq!(charging.is_warning, legacy.is_warning);
    }
}

#[test]
fn hid_battery_alone_changes_nothing() {
    // A Bluetooth mouse battery on a desktop: scope Device, never the system
    // battery, so the verdict stays the charger's.
    let root = TempRoot::new("chg-hid");
    let r = root.path();
    write_epr_charger_epr_cable(r);
    write_power_supply(
        r,
        "hid-00:00:00:00:00:00-battery",
        &[
            ("scope", "Device"),
            ("type", "Battery"),
            ("status", "Discharging"),
            ("capacity", "40"),
        ],
    );
    assert_eq!(charging_of(r), (Bottleneck::Fine, "fine".into()));
    assert!(port_summary(r).battery.is_none());
}

// ---------------------------------------------------------------------
// The Lenovo UCSI finding (04-04): a battery charging faster than the PDO
// the UCSI voltage points at proves that reading wrong.
// ---------------------------------------------------------------------

/// Index of the active source PDO of the port's PD node, if any.
fn active_pdo(s: &usbeehive::summary::DeviceSummary) -> Option<usize> {
    s.power_delivery
        .as_ref()
        .expect("pd port")
        .source_capabilities
        .iter()
        .position(|p| p.is_active)
}

/// Every charging summary and detail text of the port, battery-aware and
/// frozen Devices5 alike.
fn charging_texts(s: &usbeehive::summary::DeviceSummary) -> String {
    [s.charging.as_ref(), s.charging_diag.as_ref()]
        .into_iter()
        .flatten()
        .map(|d| format!("{} / {}", d.summary, d.detail))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The Lenovo UCSI supply reading 9 V instead of 5 V: the 9 V × 3 A = 27 W
/// PDO. The vSafe5V rule leaves a 9 V reading alone, so only the battery
/// judges it; tests of the battery proof and its latch start from here.
fn ucsi_reads_9v(root: &Path) {
    write_ucsi_source_psy(root, "USBC000:00", 2, &[("voltage_now", "9000000")]);
}

/// The Lenovo charger with its UCSI supply at 9 V × 3 A (the 27 W PDO,
/// [`ucsi_reads_9v`]) and `BAT0` in `status`, charging at `power_now` µW.
fn lenovo_with_bat0(root: &Path, status: &str, power_now: &str) {
    lenovo_ucsi_65w_pps_charger(root);
    ucsi_reads_9v(root);
    write_bat0(root, &[("status", status), ("power_now", power_now)]);
}

#[test]
fn lenovo_battery_charging_at_29w_distrusts_the_5v_ucsi_reading() {
    let root = TempRoot::new("lenovo-29w");
    let r = root.path();
    lenovo_ucsi_65w_pps(r);
    let s = port_summary(r);

    assert_eq!(s.battery.as_ref().unwrap().charge_power_mw, Some(29_076));
    assert_eq!(active_pdo(&s), None, "no 15 W contract inferred");
    assert_eq!(
        s.power_delivery.as_ref().unwrap().active_source_pdo_index,
        None
    );
    assert_eq!(s.power.contract_mw, 0);
    assert!(!s.properties.iter().any(|(k, _)| k == "pd_contract"));

    let texts = charging_texts(&s);
    assert!(!texts.contains("Contract limited to 15W"), "{texts}");
    assert!(
        !texts.contains("Device is limiting its draw to 15W"),
        "{texts}"
    );
    assert_eq!(charging_of(r), (Bottleneck::Fine, "fine".into()));
    assert_eq!(
        s.charging.as_ref().unwrap().summary,
        "Charging at up to 65W"
    );
}

/// The user's Lenovo at its 80 % limit: UCSI still reads the stale
/// vSafe5V 5 V × 3 A contract while the charger offers up to 20 V. Nothing
/// contradicts it, yet it is not taken as the contract.
#[test]
fn lenovo_not_charging_distrusts_the_vsafe5v_ucsi_reading() {
    let root = TempRoot::new("lenovo-vsafe5v");
    let r = root.path();
    lenovo_ucsi_65w_pps_not_charging(r);
    let s = port_summary(r);

    assert_eq!(active_pdo(&s), None, "no 15 W contract inferred");
    assert_eq!(s.power.contract_mw, 0);
    assert!(!s.properties.iter().any(|(k, _)| k == "pd_contract"));
    assert_eq!(s.power.power_in_mw, 65_000);
    assert_eq!(
        charging_of(r),
        (
            Bottleneck::ChargeLimitReached,
            "charge_limit_reached".into()
        )
    );
    assert!(!s.charging.as_ref().unwrap().is_warning);
}

/// 9 W into the battery fits a 15 W contract, so the battery proves
/// nothing, but the 5 V reading is still the unconfirmed vSafe5V contract.
/// Before the vSafe5V rule this case kept the 15 W inference.
#[test]
fn a_battery_charging_below_15w_still_distrusts_the_vsafe5v_reading() {
    let root = TempRoot::new("lenovo-vsafe5v-9w");
    let r = root.path();
    lenovo_ucsi_65w_pps_charger(r);
    write_bat0(r, &[("status", "Charging"), ("power_now", "9000000")]);
    let s = port_summary(r);
    assert_eq!(s.battery.as_ref().unwrap().charge_power_mw, Some(9_000));
    assert_eq!(active_pdo(&s), None);
    assert_eq!(s.power.contract_mw, 0);
}

/// A UCSI port sinking from a partner whose source PDOs are `pdos`, the UCSI
/// supply at 5 V × 3 A, `BAT0` not charging and `AC` online.
fn write_ucsi_5v_with_battery(root: &Path, pdos: &[PdoFixture]) {
    let controller = "USBC000:00";
    write_typec_port_under_ucsi(
        root,
        controller,
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("power_operation_mode", "usb_power_delivery"),
        ],
    );
    write_attr(
        &root.join("class/typec/port0-partner"),
        "supports_usb_power_delivery",
        "yes",
    );
    link_partner_pd(root, "port0", "pd0");
    write_pd_port(root, "pd0", -1, pdos);
    write_ucsi_source_psy(
        root,
        controller,
        1,
        &[
            ("type", "USB"),
            ("online", "1"),
            ("voltage_now", "5000000"),
            ("current_now", "3000000"),
        ],
    );
    write_ac(root);
    write_bat0(root, &[("status", "Not charging"), ("capacity", "60")]);
}

#[test]
fn a_5v_only_charger_keeps_the_vsafe5v_reading() {
    let root = TempRoot::new("ucsi-5v-only");
    let r = root.path();
    write_ucsi_5v_with_battery(r, &[fixed_pdo(5000, 3000)]);
    let s = port_summary(r);
    assert_eq!(active_pdo(&s), Some(0), "nothing higher is offered");
    assert_eq!(s.power.contract_mw, 15_000);
    assert!(s.properties.iter().any(|(k, _)| k == "pd_contract"));
}

#[test]
fn a_pps_charger_topping_out_below_9v_keeps_the_vsafe5v_reading() {
    let root = TempRoot::new("ucsi-5v-pps-low");
    let r = root.path();
    write_ucsi_5v_with_battery(
        r,
        &[
            fixed_pdo(5000, 3000),
            PdoFixture {
                voltage_mv: 0,
                current_ma: 3000,
                power_mw: 0,
                kind: "programmable_supply",
                min_voltage_mv: 3300,
                max_voltage_mv: 5900,
            },
        ],
    );
    let s = port_summary(r);
    assert!(s.battery.is_some());
    assert_eq!(active_pdo(&s), Some(0), "a 5.9 V APDO is not a higher PDO");
}

/// A weak 5 V charger without USB PD: the UCSI supply's 5 V × 0.1 A is the
/// Type-C default-power placeholder, not a PD contract.
#[test]
fn a_non_pd_port_publishes_no_pd_contract() {
    let root = TempRoot::new("lenovo-non-pd");
    let r = root.path();
    lenovo_ucsi_5v_default_power_discharging(r);
    let s = port_summary(r);
    assert!(
        !s.properties.iter().any(|(k, _)| k == "pd_contract"),
        "{:?}",
        s.properties
    );
    assert_eq!(s.power.power_in_mw, 0);
    assert_eq!(s.power.contract_mw, 0);
    assert_eq!(s.status, usbeehive::summary::Status::Charging);
    // The Devices5 input keeps the port's PD revision (Devices5 is frozen);
    // the CLI and Devices6 hide it because the port runs without USB PD.
    assert!(
        s.properties
            .iter()
            .any(|(k, v)| k == "pd_revision" && v == "2.0"),
        "{:?}",
        s.properties
    );
    assert!(!s.typec_port.as_ref().unwrap().uses_usb_pd());
}

/// The weak charger leaves the battery discharging above its limit while
/// the ACPI AC adapter reads offline: that is the on-battery warning, not
/// the limit.
#[test]
fn a_weak_charger_the_firmware_does_not_count_as_ac_is_on_battery() {
    let root = TempRoot::new("lenovo-weak-charger");
    let r = root.path();
    lenovo_ucsi_5v_default_power_discharging(r);
    assert_eq!(
        Sysfs::with_root(r).power_supplies().mains_online,
        Some(false)
    );
    assert_eq!(
        charging_of(r),
        (
            Bottleneck::OnBatteryWithCharger,
            "on_battery_with_charger".into()
        )
    );
    assert!(port_summary(r).charging.as_ref().unwrap().is_warning);
}

#[test]
fn discharging_at_the_limit_on_ac_stays_charge_limit_reached() {
    // D-19: the same discharge while the AC adapter reads online.
    let root = TempRoot::new("lenovo-weak-charger-ac");
    let r = root.path();
    lenovo_ucsi_5v_default_power_discharging(r);
    write_power_supply(r, "AC", &[("type", "Mains"), ("online", "1")]);
    assert_eq!(
        Sysfs::with_root(r).power_supplies().mains_online,
        Some(true)
    );
    assert_eq!(
        charging_of(r),
        (
            Bottleneck::ChargeLimitReached,
            "charge_limit_reached".into()
        )
    );
}

#[test]
fn discharging_at_the_limit_without_a_mains_supply_stays_charge_limit_reached() {
    // No Mains supply published: no fact, no change.
    let root = TempRoot::new("lenovo-weak-charger-no-ac");
    let r = root.path();
    lenovo_ucsi_5v_default_power_discharging(r);
    std::fs::remove_dir_all(r.join("class/power_supply/AC")).unwrap();
    assert_eq!(Sysfs::with_root(r).power_supplies().mains_online, None);
    assert_eq!(
        charging_of(r),
        (
            Bottleneck::ChargeLimitReached,
            "charge_limit_reached".into()
        )
    );
}

#[test]
fn a_typec_1_5a_or_3_0a_port_reports_its_current_level() {
    for (mode, mw) in [("1.5A", 7_500), ("3.0A", 15_000)] {
        let root = TempRoot::new("lenovo-typec-current");
        let r = root.path();
        lenovo_ucsi_5v_default_power_discharging(r);
        write_attr(&r.join("class/typec/port1"), "power_operation_mode", mode);
        let s = port_summary(r);
        assert_eq!(s.power.power_in_mw, mw, "{mode}");
        assert_eq!(s.power.contract_mw, 0, "{mode}");
        assert!(
            !s.properties.iter().any(|(k, _)| k == "pd_contract"),
            "{mode}: {:?}",
            s.properties
        );
        assert!(!s.typec_port.as_ref().unwrap().uses_usb_pd(), "{mode}");
    }
}

/// The 65 W Lenovo charger before PD negotiation, or after it failed: the
/// partner's PD node is linked, but the port runs in `mode`, so its 5 V
/// UCSI reading is no contract.
fn lenovo_65w_without_a_contract(root: &Path, mode: &str) {
    lenovo_ucsi_65w_pps_charger(root);
    write_attr(
        &root.join("class/typec/port1"),
        "power_operation_mode",
        mode,
    );
}

#[test]
fn a_pd_charger_without_a_contract_reports_the_typec_current_level() {
    for battery in [false, true] {
        for (mode, mw) in [("default", 0), ("1.5A", 7_500), ("3.0A", 15_000)] {
            let root = TempRoot::new("lenovo-no-contract");
            let r = root.path();
            lenovo_65w_without_a_contract(r, mode);
            if battery {
                write_bat0(r, &[("status", "Charging"), ("power_now", "5000000")]);
            }
            let s = port_summary(r);
            let case = format!("{mode}, battery {battery}");
            assert_eq!(s.status, Status::Charging, "{case}");
            assert_eq!(s.power.power_role, PowerRole::Sink, "{case}");
            assert_eq!(s.power.power_in_mw, mw, "{case}");
            assert_eq!(s.power.contract_mw, 0, "{case}");
            assert_eq!(active_pdo(&s), None, "{case}");
            assert!(s.charging_diag.is_none(), "{case}");
            let texts = charging_texts(&s);
            assert!(!texts.contains("65W"), "{case}: {texts}");
            // The charger's own claims stay.
            assert!(s
                .properties
                .iter()
                .any(|(k, v)| k == "charger_max" && v == "65W"));
        }
    }
}

#[test]
fn a_battery_rule_still_speaks_for_a_pd_charger_without_a_contract() {
    let root = TempRoot::new("lenovo-no-contract-limit");
    let r = root.path();
    lenovo_ucsi_65w_pps_not_charging(r);
    write_attr(&r.join("class/typec/port1"), "power_operation_mode", "1.5A");
    assert_eq!(
        charging_of(r),
        (
            Bottleneck::ChargeLimitReached,
            "charge_limit_reached".into()
        )
    );
}

#[test]
fn lenovo_battery_charging_below_the_contract_keeps_the_27w_inference() {
    // 9 W into the battery fits a 27 W contract: nothing is impossible.
    let root = TempRoot::new("lenovo-9w");
    let r = root.path();
    lenovo_with_bat0(r, "Charging", "9000000");
    let s = port_summary(r);

    assert_eq!(s.battery.as_ref().unwrap().charge_power_mw, Some(9_000));
    assert_eq!(active_pdo(&s), Some(1), "9 V PDO inferred as before");
    assert_eq!(s.power.contract_mw, 27_000);
    assert!(s.properties.iter().any(|(k, _)| k == "pd_contract"));
    assert_eq!(
        charging_of(r),
        (Bottleneck::DeviceLimit, "device_limit".into())
    );
}

#[test]
fn a_distrusted_ucsi_reading_stays_distrusted_while_it_reads_the_same() {
    // The battery tapers through the 27 W the 9 V reading implies: the
    // contract must not flip back to 27 W, and no change is reported.
    let root = TempRoot::new("lenovo-latch");
    let r = root.path();
    lenovo_ucsi_65w_pps(r);
    ucsi_reads_9v(r);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    let port = |mgr: &DeviceManager| {
        mgr.devices()
            .iter()
            .find(|s| s.category == Category::TypeCPort)
            .unwrap()
            .clone()
    };
    mgr.refresh();
    assert_eq!(active_pdo(&port(&mgr)), None, "29 W proves 9 V wrong");
    let before = mgr.snapshot().clone();

    for power_now in ["16000000", "14000000", "9000000"] {
        write_bat0(r, &[("power_now", power_now)]);
        mgr.refresh();
        let s = port(&mgr);
        assert_eq!(active_pdo(&s), None, "{power_now}: still distrusted");
        assert_eq!(s.power.contract_mw, 0);
        assert_eq!(s.charging.as_ref().unwrap().bottleneck, Bottleneck::Fine);
        assert!(
            mgr.snapshot().diff(&before).is_empty(),
            "{power_now}: no change"
        );
    }
    // A full battery reads no charge power; the reading is still the same.
    write_bat0(r, &[("status", "Full")]);
    mgr.refresh();
    assert_eq!(active_pdo(&port(&mgr)), None, "full: still distrusted");

    // Unplug and replug at 9 W: a new reading, judged on its own.
    write_ucsi_source_psy(r, "USBC000:00", 2, &[("online", "0")]);
    mgr.refresh();
    write_bat0(r, &[("status", "Charging")]);
    write_ucsi_source_psy(r, "USBC000:00", 2, &[("online", "1")]);
    mgr.refresh();
    assert_eq!(active_pdo(&port(&mgr)), Some(1), "fresh 9 W reading");
}

/// WR-02: the latched distrust must reach the Devices6 `charging` facts.
/// The battery charges at 29 W (latching the distrust of the 9 V reading),
/// then discharges at 50 %: the summary still rejects the 9 V × 3 A
/// reading, so the verdict must not publish it as `requested_mw`.
#[test]
fn a_distrusted_ucsi_reading_never_reaches_the_verdict_facts() {
    let root = TempRoot::new("lenovo-facts");
    let r = root.path();
    lenovo_ucsi_65w_pps(r);
    ucsi_reads_9v(r);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    mgr.refresh();
    write_bat0(r, &[("status", "Discharging"), ("capacity", "50")]);
    mgr.refresh();

    let s = port_of(&mgr);
    assert_eq!(active_pdo(s), None, "still distrusted");
    assert_eq!(s.power.power_in_mw, 65_000);
    let v = s
        .verdicts()
        .into_iter()
        .find(|v| v.family == Family::Charging)
        .expect("charging verdict");
    assert_eq!(v.code, "on_battery_with_charger");
    assert_eq!(v.fact("charger_max_mw"), Some(&FactValue::UInt(65_000)));
    assert_eq!(v.fact("requested_mw"), None, "{:?}", v.facts);
    assert_eq!(v.fact("requested_ma"), None, "{:?}", v.facts);

    // A trusted reading still publishes its request.
    let root = TempRoot::new("lenovo-facts-trusted");
    let r = root.path();
    lenovo_with_bat0(r, "Discharging", "0");
    let s = port_summary(r);
    assert_eq!(active_pdo(&s), Some(1));
    let v = s
        .verdicts()
        .into_iter()
        .find(|v| v.family == Family::Charging)
        .unwrap();
    assert_eq!(v.code, "on_battery_with_charger");
    assert_eq!(v.fact("requested_mw"), Some(&FactValue::UInt(27_000)));
}

/// WR-04: on the Lenovo, the battery's charge power decides the Devices5
/// contract values, as the docs now say. A charge power crossing the 9 V
/// PDO's 27 W changes `charging_diag`, `pd_contract` and the active PDO,
/// and lists the port in the Devices5 `changed`.
#[test]
fn charge_power_crossing_the_inferred_pdo_changes_devices5_values() {
    let root = TempRoot::new("lenovo-d5");
    let r = root.path();
    lenovo_with_bat0(r, "Charging", "9000000");
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    let diff = diff_after(&mut mgr, || write_bat0(r, &[("power_now", "29076000")]));
    let port = "typec:port1".to_string();
    assert_eq!(diff.changed, vec![port.clone()], "{diff:?}");
    assert_eq!(diff.state_changed, vec![port]);

    let s = port_of(&mgr);
    assert_eq!(active_pdo(s), None);
    assert!(!s.properties.iter().any(|(k, _)| k == "pd_contract"));
    assert_eq!(
        s.charging_diag.as_ref().unwrap().summary,
        "Charging at up to 65W"
    );
}

#[test]
fn lenovo_without_a_battery_is_unchanged() {
    let root = TempRoot::new("lenovo-nobat");
    let r = root.path();
    lenovo_ucsi_65w_pps_charger(r);
    let s = port_summary(r);

    assert!(s.battery.is_none());
    assert_eq!(active_pdo(&s), Some(0));
    assert_eq!(s.power.contract_mw, 15_000);
    assert_eq!(
        s.charging_diag.as_ref().unwrap().summary,
        "Contract limited to 15W"
    );
}

#[test]
fn lenovo_discharging_or_full_battery_never_distrusts() {
    // Only a charging battery proves power flows in; a discharge or a
    // full battery reading says nothing about the contract.
    for status in ["Discharging", "Full"] {
        let root = TempRoot::new("lenovo-nocharge");
        let r = root.path();
        lenovo_with_bat0(r, status, "29076000");
        let s = port_summary(r);

        assert_eq!(
            s.battery.as_ref().unwrap().charge_power_mw,
            None,
            "{status}"
        );
        assert_eq!(active_pdo(&s), Some(1), "{status}");
        assert_eq!(s.power.contract_mw, 27_000, "{status}");
    }
}

/// WR-01: a UCSI port at a correct 5 V × 3 A contract from a 15 W partner,
/// while a barrel adapter (`AC`, `Mains`) charges the battery at 40 W. The
/// battery charges faster than this charger offers at all, so it is not
/// this port's battery feed alone: the 5 V reading stands.
fn write_barrel_and_15w_partner(root: &Path, power_now: &str) {
    let controller = "USBC000:00";
    write_typec_port_under_ucsi(
        root,
        controller,
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("power_operation_mode", "usb_power_delivery"),
        ],
    );
    write_attr(
        &root.join("class/typec/port0-partner"),
        "supports_usb_power_delivery",
        "yes",
    );
    link_partner_pd(root, "port0", "pd0");
    write_pd_port(root, "pd0", -1, &[fixed_pdo(5000, 3000)]);
    write_ucsi_source_psy(
        root,
        controller,
        1,
        &[
            ("type", "USB"),
            ("online", "1"),
            ("voltage_now", "5000000"),
            ("current_now", "3000000"),
        ],
    );
    write_ac(root);
    write_bat0(root, &[("status", "Charging"), ("power_now", power_now)]);
}

#[test]
fn a_barrel_adapter_charging_the_battery_keeps_a_correct_ucsi_reading() {
    for power_now in ["40000000", "10000000"] {
        let root = TempRoot::new("ucsi-barrel");
        let r = root.path();
        write_barrel_and_15w_partner(r, power_now);
        let s = port_summary(r);
        assert_eq!(active_pdo(&s), Some(0), "{power_now}: 5 V PDO inferred");
        assert_eq!(
            s.power_delivery.as_ref().unwrap().active_source_pdo_index,
            Some(1),
            "{power_now}"
        );
        assert!(
            s.properties
                .iter()
                .any(|(k, v)| k == "pd_contract" && v == "5.0V @ 3.00A"),
            "{power_now}: {:?}",
            s.properties
        );
        assert_eq!(s.power.contract_mw, 15_000, "{power_now}");
    }
}

/// [`lenovo_ucsi_65w_pps`] plus the controller's first port, `port0`, and its
/// supply: a second USB-C charger can feed the battery too.
fn write_second_usb_c_supply(root: &Path, online: &str) {
    write_typec_port_under_ucsi(root, "USBC000:00", "port0", &[]);
    write_ucsi_source_psy(
        root,
        "USBC000:00",
        1,
        &[("type", "USB"), ("online", online)],
    );
}

/// The Lenovo's charging port, `port1`; `port0` comes first in the snapshot.
fn port1_of(mgr: &DeviceManager) -> &usbeehive::summary::DeviceSummary {
    mgr.devices()
        .iter()
        .find(|s| s.id() == "typec:port1")
        .expect("port1 summary")
}

fn lenovo_port(root: &Path) -> usbeehive::summary::DeviceSummary {
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
    mgr.refresh();
    port1_of(&mgr).clone()
}

#[test]
fn a_second_usb_c_charger_keeps_the_ucsi_reading() {
    let root = TempRoot::new("ucsi-second");
    let r = root.path();
    lenovo_ucsi_65w_pps(r);
    write_second_usb_c_supply(r, "1");
    let s = lenovo_port(r);
    assert_eq!(s.battery.as_ref().unwrap().charge_power_mw, Some(29_076));
    assert_eq!(active_pdo(&s), Some(0), "another feed explains the 29 W");
    assert!(s.properties.iter().any(|(k, _)| k == "pd_contract"));

    // The same second supply offline: the Lenovo case, distrusted.
    write_second_usb_c_supply(r, "0");
    assert_eq!(active_pdo(&lenovo_port(r)), None);
}

#[test]
fn a_second_feed_drops_the_latch() {
    let root = TempRoot::new("ucsi-latch-drop");
    let r = root.path();
    lenovo_ucsi_65w_pps(r);
    ucsi_reads_9v(r);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    mgr.refresh();
    assert_eq!(
        active_pdo(port1_of(&mgr)),
        None,
        "29 W latches the distrust"
    );

    // A second USB-C charger comes online: the battery is no proof now.
    write_second_usb_c_supply(r, "1");
    mgr.refresh();
    assert_eq!(active_pdo(port1_of(&mgr)), Some(1), "latch dropped");

    // It goes away again at 9 W, which fits the 27 W contract: the
    // reading is judged on its own, and the dropped latch stays dropped.
    write_second_usb_c_supply(r, "0");
    write_bat0(r, &[("power_now", "9000000")]);
    mgr.refresh();
    assert_eq!(active_pdo(port1_of(&mgr)), Some(1));
}

#[test]
fn online_feeds_list_every_online_supply_but_mains() {
    let root = TempRoot::new("ucsi-feeds");
    let r = root.path();
    lenovo_ucsi_65w_pps(r);
    write_second_usb_c_supply(r, "0");
    write_power_supply(r, "wireless", &[("type", "Wireless"), ("online", "1")]);
    write_power_supply(
        r,
        "hid-usb-battery",
        &[("scope", "Device"), ("type", "USB"), ("online", "1")],
    );
    let supplies = Sysfs::with_root(r).power_supplies();
    assert_eq!(supplies.ac_online, Some(true));
    assert_eq!(
        supplies.online_feeds,
        vec![
            "ucsi-source-psy-USBC000:002".to_string(),
            "wireless".to_string()
        ]
    );
}

#[test]
fn charge_power_falls_back_to_current_times_voltage() {
    // No `power_now`: 2.5 A at 11.6 V is 29 W.
    let root = TempRoot::new("lenovo-ixv");
    let r = root.path();
    lenovo_ucsi_65w_pps_charger(r);
    write_bat0(
        r,
        &[
            ("status", "Charging"),
            ("current_now", "2500000"),
            ("voltage_now", "11600000"),
        ],
    );
    let s = port_summary(r);
    assert_eq!(s.battery.as_ref().unwrap().charge_power_mw, Some(29_000));
    assert_eq!(active_pdo(&s), None);
}

/// IN-01: a malformed, hugely negative `current_now` × `voltage_now` must
/// not saturate to the maximum charge power (which would "prove" every UCSI
/// reading wrong); it is no reading at all.
#[test]
fn a_huge_negative_current_times_voltage_is_no_charge_power() {
    let root = TempRoot::new("lenovo-neg");
    let r = root.path();
    lenovo_ucsi_65w_pps_charger(r);
    ucsi_reads_9v(r);
    write_bat0(
        r,
        &[
            ("status", "Charging"),
            ("current_now", "-9000000000000000000"),
            ("voltage_now", "9000000000000000000"),
        ],
    );
    let s = port_summary(r);
    assert_eq!(s.battery.as_ref().unwrap().charge_power_mw, None);
    assert_eq!(active_pdo(&s), Some(1), "the 9 V reading is not disproved");
}

// --- the 5 s on-battery hold (CHG-03, D-11) -------------------------------

/// The 140 W charger port with BAT0 discharging at 60 % and AC online: the
/// `on_battery_with_charger` condition.
fn write_on_battery_with_charger(root: &Path) {
    write_epr_charger_epr_cable(root);
    write_bat0(root, &[("status", "Discharging"), ("capacity", "60")]);
    write_ac(root);
}

/// The port summary of the manager's latest snapshot.
fn port_of(mgr: &DeviceManager) -> &usbeehive::summary::DeviceSummary {
    mgr.devices()
        .iter()
        .find(|s| s.category == Category::TypeCPort)
        .expect("typec_port summary")
}

fn charging_bottleneck(mgr: &DeviceManager) -> Bottleneck {
    port_of(mgr).charging.as_ref().expect("charging").bottleneck
}

#[test]
fn on_battery_verdict_waits_for_the_hold() {
    use std::time::{Duration, Instant};
    use usbeehive::battery::BatteryHold;

    let s = Duration::from_secs;
    let root = TempRoot::new("hold-mgr");
    let r = root.path();
    write_on_battery_with_charger(r);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    let mut hold = BatteryHold::default();
    let t0 = Instant::now();

    assert_eq!(mgr.refresh_with_hold(&mut hold, t0), Some(t0 + s(5)));
    assert_ne!(charging_bottleneck(&mgr), Bottleneck::OnBatteryWithCharger);
    let legacy = format!("{:?}", port_of(&mgr).charging_diag);

    assert_eq!(mgr.refresh_with_hold(&mut hold, t0 + s(5)), None);
    assert_eq!(charging_bottleneck(&mgr), Bottleneck::OnBatteryWithCharger);
    assert_eq!(
        format!("{:?}", port_of(&mgr).charging_diag),
        legacy,
        "Devices5 value"
    );

    // The condition clears: no wake, no warning.
    write_bat0(r, &[("status", "Charging")]);
    assert_eq!(mgr.refresh_with_hold(&mut hold, t0 + s(6)), None);
    assert_ne!(charging_bottleneck(&mgr), Bottleneck::OnBatteryWithCharger);
    assert_eq!(
        format!("{:?}", port_of(&mgr).charging_diag),
        legacy,
        "Devices5 value"
    );

    // It returns: the full hold again.
    write_bat0(r, &[("status", "Discharging")]);
    assert_eq!(
        mgr.refresh_with_hold(&mut hold, t0 + s(7)),
        Some(t0 + s(12))
    );
    assert_ne!(charging_bottleneck(&mgr), Bottleneck::OnBatteryWithCharger);
    assert_eq!(
        format!("{:?}", port_of(&mgr).charging_diag),
        legacy,
        "Devices5 value"
    );
}

#[test]
fn one_shot_refresh_never_holds() {
    let root = TempRoot::new("hold-oneshot");
    let r = root.path();
    write_on_battery_with_charger(r);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    mgr.refresh();
    assert_eq!(charging_bottleneck(&mgr), Bottleneck::OnBatteryWithCharger);
}

#[test]
fn no_condition_means_no_wake() {
    use std::time::Instant;
    use usbeehive::battery::BatteryHold;

    let root = TempRoot::new("hold-none");
    let r = root.path();
    write_epr_charger_epr_cable(r);
    write_bat0(r, &[("status", "Full"), ("capacity", "100")]);
    write_ac(r);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    let mut hold = BatteryHold::default();
    assert_eq!(mgr.refresh_with_hold(&mut hold, Instant::now()), None);
    assert_eq!(charging_bottleneck(&mgr), Bottleneck::BatteryFull);
}

// --- change fingerprints: capacity-free, Devices6 only (D-12, D-17) --------

/// Refresh `mgr`, change the tree with `change`, refresh again and return
/// the diff of the second snapshot against the first.
fn diff_after(
    mgr: &mut DeviceManager,
    change: impl FnOnce(),
) -> usbeehive::sysfs::manager::SnapshotDiff {
    mgr.refresh();
    let before = mgr.snapshot().clone();
    change();
    mgr.refresh();
    mgr.snapshot().diff(&before)
}

/// The 140 W charger port with BAT0 charging at 50 % on AC.
fn write_charging_at_50(root: &Path) {
    write_epr_charger_epr_cable(root);
    write_bat0(root, &[("status", "Charging"), ("capacity", "50")]);
    write_ac(root);
}

#[test]
fn a_capacity_tick_alone_changes_nothing() {
    let root = TempRoot::new("fp-capacity");
    let r = root.path();
    write_charging_at_50(r);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    let diff = diff_after(&mut mgr, || {
        write_bat0(r, &[("capacity", "51"), ("power_now", "20000000")])
    });
    assert!(diff.is_empty(), "{diff:?}");
    assert!(!diff.has_generation_events());
}

/// A dual-role partner swaps the power role: status and role of the frozen
/// Devices5 fields stay `Charging` and `Sink`, but Devices6 publishes the
/// live direction and has to announce it.
#[test]
fn a_power_role_swap_reaches_devices6_only() {
    let root = TempRoot::new("fp-role-swap");
    let r = root.path();
    write_source_role_dual_partner(r);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    let diff = diff_after(&mut mgr, || {
        write_typec_port(r, "port0", &[("power_role", "source [sink]")]);
    });
    assert_eq!(diff.state_changed, vec!["typec:port0".to_string()]);
    assert!(diff.changed.is_empty(), "{:?}", diff.changed);
}

#[test]
fn a_battery_status_change_reaches_devices6_only() {
    let root = TempRoot::new("fp-status");
    let r = root.path();
    write_charging_at_50(r);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    let diff = diff_after(&mut mgr, || write_bat0(r, &[("status", "Not charging")]));
    let port = "typec:port0".to_string();
    assert_eq!(diff.state_changed, vec![port.clone()]);
    assert!(
        diff.changed.is_empty(),
        "Devices5 changed: {:?}",
        diff.changed
    );
    assert!(diff
        .verdict_updated
        .iter()
        .any(|c| c.id == port && c.family == Family::Charging));
    assert!(diff.newly_degraded.is_empty() && diff.resolved.is_empty());
    assert!(diff.has_generation_events());
}

#[test]
fn an_end_threshold_change_on_an_idle_port_is_a_devices6_state_change() {
    let root = TempRoot::new("fp-threshold");
    let r = root.path();
    write_port0(r);
    write_bat0(
        r,
        &[
            ("status", "Discharging"),
            ("capacity", "70"),
            ("charge_control_end_threshold", "80"),
        ],
    );
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    let diff = diff_after(&mut mgr, || {
        write_bat0(r, &[("charge_control_end_threshold", "60")])
    });
    assert_eq!(diff.state_changed, vec!["typec:port0".to_string()]);
    assert!(diff.changed.is_empty());
    assert!(diff.verdict_raised.is_empty());
    assert!(diff.verdict_updated.is_empty());
    assert!(diff.verdict_cleared.is_empty());
    assert!(!diff.is_empty());
}

#[test]
fn a_start_threshold_change_on_an_idle_port_is_a_devices6_state_change() {
    let root = TempRoot::new("fp-start-threshold");
    let r = root.path();
    write_port0(r);
    write_bat0(
        r,
        &[
            ("status", "Discharging"),
            ("capacity", "70"),
            ("charge_control_start_threshold", "75"),
            ("charge_control_end_threshold", "80"),
        ],
    );
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    let diff = diff_after(&mut mgr, || {
        write_bat0(r, &[("charge_control_start_threshold", "40")])
    });
    assert_eq!(diff.state_changed, vec!["typec:port0".to_string()]);
    assert!(
        diff.changed.is_empty(),
        "Devices5 changed: {:?}",
        diff.changed
    );
    assert!(!diff.is_empty());
}

#[test]
fn a_devices5_visible_change_is_in_both_lists() {
    let root = TempRoot::new("fp-role");
    let r = root.path();
    write_charging_at_50(r);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    let diff = diff_after(&mut mgr, || {
        write_typec_port(r, "port0", &[("data_role", "[host] device")]);
    });
    let port = vec!["typec:port0".to_string()];
    assert_eq!(diff.changed, port);
    assert_eq!(diff.state_changed, port);
}

#[cfg(feature = "dbus")]
mod devices6 {
    use super::*;

    use std::collections::HashMap;

    use usbeehive::dbus::v6::Entry;
    use usbeehive::dbus::State;
    use zbus::OwnedVariant;

    fn port_entry(root: &Path) -> Entry {
        let mut state = State::new(DeviceManager::with_sysfs(Sysfs::with_root(root)));
        state.refresh();
        usbeehive::dbus::v6::entries(&state)
            .into_iter()
            .find(|e| e.category == "typec_port")
            .expect("typec_port entry")
    }

    fn battery_section(e: &Entry) -> Option<HashMap<String, OwnedVariant>> {
        e.sections
            .get("battery")
            .map(|v| HashMap::try_from(v.try_clone().unwrap()).unwrap())
    }

    fn string(v: &OwnedVariant) -> String {
        String::try_from(v.try_clone().unwrap()).unwrap()
    }

    fn uint(v: &OwnedVariant) -> u32 {
        u32::try_from(v.try_clone().unwrap()).unwrap()
    }

    fn boolean(v: &OwnedVariant) -> bool {
        bool::try_from(v.try_clone().unwrap()).unwrap()
    }

    #[test]
    fn port_entry_publishes_the_battery_section() {
        let root = TempRoot::new("bat-dbus6");
        write_laptop_at_limit(root.path());
        let b = battery_section(&port_entry(root.path())).expect("battery section");
        assert_eq!(string(&b["name"]), "BAT0");
        assert_eq!(string(&b["status"]), "not_charging");
        assert_eq!(uint(&b["capacity_pct"]), 80);
        assert_eq!(uint(&b["charge_end_threshold_pct"]), 80);
        assert_eq!(string(&b["charge_type"]), "standard");
        assert!(boolean(&b["ac_online"]));
        assert!(!b.contains_key("charge_behaviour"));
        assert!(!b.contains_key("charge_start_threshold_pct"));
    }

    #[test]
    fn a_known_start_threshold_is_a_u32_key() {
        let root = TempRoot::new("bat-dbus6-start");
        write_laptop_at_limit(root.path());
        write_bat0(root.path(), &[("charge_control_start_threshold", "75")]);
        let b = battery_section(&port_entry(root.path())).expect("battery section");
        assert_eq!(uint(&b["charge_start_threshold_pct"]), 75);
        assert_eq!(uint(&b["charge_end_threshold_pct"]), 80);
    }

    #[test]
    fn no_battery_means_no_section() {
        let root = TempRoot::new("bat-dbus6-none");
        write_port0(root.path());
        assert!(battery_section(&port_entry(root.path())).is_none());
    }

    fn power_section(e: &Entry) -> HashMap<String, OwnedVariant> {
        e.sections
            .get("power")
            .map(|v| HashMap::try_from(v.try_clone().unwrap()).unwrap())
            .unwrap_or_default()
    }

    #[test]
    fn distrusted_ucsi_contract_is_not_published() {
        // The battery charges at 29 W, more than the 15 W the 5 V UCSI
        // reading allows: the summary distrusts it, so Devices6 must not
        // publish it as the operating point (F1).
        let root = TempRoot::new("bat-dbus6-distrusted");
        lenovo_ucsi_65w_pps(root.path());
        let p = power_section(&port_entry(root.path()));
        for key in ["requested_mw", "contract_mv", "requested_ma"] {
            assert!(!p.contains_key(key), "{key} published: {p:?}");
        }
        assert!(!boolean(&p["contract_trusted"]));
        assert_eq!(uint(&p["charger_max_mw"]), 65_000);
        let pdos: Vec<OwnedVariant> = Vec::try_from(p["pdos"].try_clone().unwrap()).unwrap();
        assert!(!pdos.is_empty());

        // A port without a UCSI supply has no reading to grade.
        let root = TempRoot::new("bat-dbus6-no-ucsi");
        write_laptop_at_limit(root.path());
        let p = power_section(&port_entry(root.path()));
        assert!(!p.contains_key("contract_trusted"), "{p:?}");
    }

    #[test]
    fn vsafe5v_unconfirmed_contract_is_not_published() {
        // The Lenovo at its charge limit: the 5 V × 3 A vSafe5V reading
        // is not confirmed, so Devices6 publishes it as untrusted.
        let root = TempRoot::new("bat-dbus6-vsafe5v");
        lenovo_ucsi_65w_pps_not_charging(root.path());
        let port = port_entry(root.path());
        let p = power_section(&port);
        for key in ["requested_mw", "contract_mv", "requested_ma"] {
            assert!(!p.contains_key(key), "{key} published: {p:?}");
        }
        assert!(!boolean(&p["contract_trusted"]));
        assert_eq!(uint(&p["charger_max_mw"]), 65_000);
        let src = sources_section(&port);
        for key in [
            "power.requested_mw",
            "power.contract_mv",
            "power.requested_ma",
        ] {
            assert!(!src.contains_key(key), "{key} labeled: {src:?}");
        }
    }

    #[test]
    fn a_non_pd_reading_publishes_no_contract() {
        // No USB PD, no contract: not even an untrusted mark.
        let root = TempRoot::new("bat-dbus6-non-pd");
        lenovo_ucsi_5v_default_power_discharging(root.path());
        let port = port_entry(root.path());
        let p = power_section(&port);
        for key in [
            "requested_mw",
            "contract_mv",
            "requested_ma",
            "contract_trusted",
            "contract_mw",
        ] {
            assert!(!p.contains_key(key), "{key} published: {p:?}");
        }
        let typec: HashMap<String, OwnedVariant> =
            HashMap::try_from(port.sections["typec"].try_clone().unwrap()).unwrap();
        assert_eq!(string(&typec["power_op_mode"]), "default");
        assert!(
            !typec.contains_key("pd_revision"),
            "pd_revision published without USB PD: {typec:?}"
        );
        assert_two_way(&port);
        let src = sources_section(&port);
        assert!(
            !src.keys().any(|k| k.starts_with("power.")),
            "power keys labeled: {src:?}"
        );
    }

    #[test]
    fn a_zeroed_partner_identity_still_hides_the_pd_revision() {
        // UCSI can publish the identity directory with zeroed VDOs for a
        // partner that never answered Discover Identity: no PD evidence.
        let root = TempRoot::new("bat-dbus6-non-pd-zero-identity");
        let r = root.path();
        lenovo_ucsi_5v_default_power_discharging(r);
        let identity = r.join("class/typec/port1-partner/identity");
        for vdo in ["id_header", "cert_stat", "product"] {
            write_attr(&identity, vdo, "0x00000000");
        }
        // The sysfs reader already reads an all-zero identity as none;
        // `TypeCPort::uses_usb_pd` also treats a zero ID Header as no
        // evidence for a port built without the reader.
        let s = port_summary(r);
        let partner = s.typec_port.as_ref().unwrap().partner.as_ref().unwrap();
        assert_eq!(partner.identity, None);
        assert!(!s.typec_port.as_ref().unwrap().uses_usb_pd());
        let port = port_entry(r);
        let typec: HashMap<String, OwnedVariant> =
            HashMap::try_from(port.sections["typec"].try_clone().unwrap()).unwrap();
        assert_eq!(string(&typec["power_op_mode"]), "default");
        assert!(
            !typec.contains_key("pd_revision"),
            "pd_revision published without USB PD: {typec:?}"
        );
    }

    #[test]
    fn trusted_ucsi_contract_is_published_and_marked_trusted() {
        // 9 W into the battery fits the 27 W the 9 V reading implies.
        let root = TempRoot::new("bat-dbus6-trusted");
        lenovo_with_bat0(root.path(), "Charging", "9000000");
        let p = power_section(&port_entry(root.path()));
        assert!(boolean(&p["contract_trusted"]));
        assert_eq!(uint(&p["requested_mw"]), 27_000);
        assert_eq!(uint(&p["contract_mv"]), 9000);
        assert_eq!(uint(&p["requested_ma"]), 3000);
    }

    fn sources_section(e: &Entry) -> HashMap<String, String> {
        let map: HashMap<String, OwnedVariant> = e
            .sections
            .get("sources")
            .map(|v| HashMap::try_from(v.try_clone().unwrap()).unwrap())
            .unwrap_or_default();
        map.iter().map(|(k, v)| (k.clone(), string(v))).collect()
    }

    /// The OUT-01 two-way rule on one entry: a labeled key is in
    /// `sources` exactly when its section publishes it.
    fn assert_two_way(e: &Entry) {
        let src = sources_section(e);
        for key in usbeehive::sources::LABELED_KEYS {
            let (sec, k) = key.split_once('.').unwrap();
            let published = e.sections.get(sec).is_some_and(|v| {
                HashMap::<String, OwnedVariant>::try_from(v.try_clone().unwrap())
                    .unwrap()
                    .contains_key(k)
            });
            assert_eq!(src.contains_key(*key), published, "{}: {key}", e.id);
        }
    }

    #[test]
    fn a_port_that_powers_a_dual_role_partner_is_published_as_the_source() {
        let root = TempRoot::new("bat-dbus6-sourcing");
        write_source_role_dual_partner(root.path());
        let port = port_entry(root.path());
        assert_eq!(port.status, "sourcing");
        let p = power_section(&port);
        assert_eq!(string(&p["role"]), "source");
        assert!(p.contains_key("pdos"), "{p:?}");
        assert_two_way(&port);
        let src = sources_section(&port);
        for key in ["requested_mw", "contract_mw", "charger_max_mw"] {
            assert!(!p.contains_key(key), "{key} published: {p:?}");
            assert!(!src.contains_key(&format!("power.{key}")), "{src:?}");
        }
    }

    #[test]
    fn a_distrusted_contract_is_never_labeled_negotiated() {
        // OUT-01 over F1: the charger's maximum stays the charger's claim,
        // and the distrusted UCSI request carries no label at all.
        let root = TempRoot::new("bat-dbus6-src-distrusted");
        lenovo_ucsi_65w_pps(root.path());
        let port = port_entry(root.path());
        assert_two_way(&port);
        let src = sources_section(&port);
        assert_eq!(src["power.charger_max_mw"], "charger_claim");
        for key in [
            "power.requested_mw",
            "power.contract_mv",
            "power.requested_ma",
        ] {
            assert!(!src.contains_key(key), "{key} labeled: {src:?}");
        }

        let root = TempRoot::new("bat-dbus6-src-trusted");
        lenovo_with_bat0(root.path(), "Charging", "9000000");
        let port = port_entry(root.path());
        assert_two_way(&port);
        let src = sources_section(&port);
        assert_eq!(src["power.requested_mw"], "negotiated");
        assert_eq!(src["power.contract_mv"], "negotiated");
    }

    #[test]
    fn battery_capacity_is_labeled_measured() {
        let root = TempRoot::new("bat-dbus6-src-capacity");
        write_laptop_at_limit(root.path());
        let port = port_entry(root.path());
        assert_two_way(&port);
        let src = sources_section(&port);
        assert_eq!(src["battery.capacity_pct"], "measured");
        assert_eq!(src["battery.charge_end_threshold_pct"], "kernel");
    }

    #[test]
    fn charge_limit_reached_is_the_devices6_charging_verdict() {
        let root = TempRoot::new("chg-dbus6");
        let r = root.path();
        write_ucsi_sink_limit(r);
        write_bat0(
            r,
            &[
                ("status", "Not charging"),
                ("capacity", "80"),
                ("charge_control_end_threshold", "80"),
            ],
        );
        write_ac(r);
        let e = port_entry(r);
        let list: Vec<OwnedVariant> = Vec::try_from(
            e.sections
                .get("verdicts")
                .expect("verdicts")
                .try_clone()
                .unwrap(),
        )
        .unwrap();
        let v = list
            .iter()
            .map(|v| HashMap::<String, OwnedVariant>::try_from(v.try_clone().unwrap()).unwrap())
            .find(|v| string(&v["family"]) == "charging")
            .expect("charging verdict");
        assert_eq!(string(&v["code"]), "charge_limit_reached");
        assert_eq!(string(&v["severity"]), "info");
        assert_eq!(string(&v["culprit"]), "battery");
        let facts =
            HashMap::<String, OwnedVariant>::try_from(v["facts"].try_clone().unwrap()).unwrap();
        assert_eq!(uint(&facts["capacity_pct"]), 80);
        assert_eq!(uint(&facts["charge_end_threshold_pct"]), 80);
    }

    #[test]
    fn charge_paused_is_the_devices6_charging_verdict() {
        let root = TempRoot::new("chg-dbus6-paused");
        let r = root.path();
        write_thinkpad_charge_paused(r);
        let e = port_entry(r);
        let list: Vec<OwnedVariant> = Vec::try_from(
            e.sections
                .get("verdicts")
                .expect("verdicts")
                .try_clone()
                .unwrap(),
        )
        .unwrap();
        let v = list
            .iter()
            .map(|v| HashMap::<String, OwnedVariant>::try_from(v.try_clone().unwrap()).unwrap())
            .find(|v| string(&v["family"]) == "charging")
            .expect("charging verdict");
        assert_eq!(string(&v["code"]), "charge_paused");
        assert_eq!(string(&v["severity"]), "info");
        assert_eq!(string(&v["culprit"]), "battery");
        let facts =
            HashMap::<String, OwnedVariant>::try_from(v["facts"].try_clone().unwrap()).unwrap();
        assert_eq!(uint(&facts["capacity_pct"]), 78);
        assert_eq!(uint(&facts["charge_start_threshold_pct"]), 75);
        assert_eq!(uint(&facts["charge_end_threshold_pct"]), 80);
        let b = battery_section(&e).expect("battery section");
        assert_eq!(uint(&b["charge_start_threshold_pct"]), 75);
    }

    /// The Devices6 `charging` verdict code of `state`'s port entry.
    fn charging_code(state: &State) -> String {
        let e = usbeehive::dbus::v6::entries(state)
            .into_iter()
            .find(|e| e.category == "typec_port")
            .expect("typec_port entry");
        let list: Vec<OwnedVariant> =
            Vec::try_from(e.sections.get("verdicts").unwrap().try_clone().unwrap()).unwrap();
        list.iter()
            .map(|v| HashMap::<String, OwnedVariant>::try_from(v.try_clone().unwrap()).unwrap())
            .find(|v| string(&v["family"]) == "charging")
            .map(|v| string(&v["code"]))
            .expect("charging verdict")
    }

    #[test]
    fn the_daemon_state_holds_the_on_battery_verdict() {
        let root = TempRoot::new("hold-state");
        write_on_battery_with_charger(root.path());
        let mut state = State::new(DeviceManager::with_sysfs(Sysfs::with_root(root.path())));
        state.refresh();
        assert!(state.battery_wake.is_some(), "a wake at the hold deadline");
        assert_ne!(charging_code(&state), "on_battery_with_charger");
    }

    #[test]
    fn an_elapsed_hold_publishes_the_on_battery_verdict() {
        use usbeehive::battery::BatteryHold;

        let root = TempRoot::new("hold-state-zero");
        write_on_battery_with_charger(root.path());
        let mut state = State::new(DeviceManager::with_sysfs(Sysfs::with_root(root.path())));
        state.battery_hold = BatteryHold::new(std::time::Duration::ZERO);
        state.refresh();
        assert_eq!(state.battery_wake, None);
        assert_eq!(charging_code(&state), "on_battery_with_charger");
    }

    #[test]
    fn a_battery_status_change_plans_no_devices5_signal() {
        let root = TempRoot::new("fp-status-v5");
        let r = root.path();
        write_charging_at_50(r);
        let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
        let diff = diff_after(&mut mgr, || write_bat0(r, &[("status", "Not charging")]));
        assert!(!diff.state_changed.is_empty());
        assert!(usbeehive::dbus::emit::plan_v5(mgr.devices(), &diff).is_empty());
    }

    /// WR-04: the documented exception to D-17. On the Lenovo, a battery
    /// charge power crossing the inferred PDO's power plans a Devices5
    /// signal.
    #[test]
    fn a_charge_power_crossing_the_inferred_pdo_plans_a_devices5_signal() {
        let root = TempRoot::new("lenovo-d5-plan");
        let r = root.path();
        lenovo_with_bat0(r, "Charging", "9000000");
        let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
        let diff = diff_after(&mut mgr, || write_bat0(r, &[("power_now", "29076000")]));
        assert!(!usbeehive::dbus::emit::plan_v5(mgr.devices(), &diff).is_empty());
    }

    #[test]
    fn features_list_battery_after_kernel() {
        let f = usbeehive::dbus::v6::FEATURES;
        let kernel = f.iter().position(|&n| n == "kernel").unwrap();
        assert_eq!(f[kernel + 1], "battery");
    }
}

/// Devices5 is frozen (D-17): a system battery changes nothing it publishes,
/// except, on a UCSI port, a charge power that proves the UCSI voltage
/// wrong (see `charge_power_crossing_the_inferred_pdo_changes_devices5_values`).
#[cfg(feature = "dbus")]
mod devices5_isolation {
    use super::*;

    use std::sync::{Arc, Mutex};

    use usbeehive::dbus::{DevicesIface, State};

    fn iface(root: &Path) -> DevicesIface {
        let mut state = State::new(DeviceManager::with_sysfs(Sysfs::with_root(root)));
        state.refresh();
        DevicesIface {
            state: Arc::new(Mutex::new(state)),
        }
    }

    /// `ListDevices`, `Diagnose(0)` and `SnapshotJson`, serialized.
    fn devices5_view(root: &Path) -> (String, String, String) {
        let iface = iface(root);
        (
            serde_json::to_string(&iface.snapshot_entries()).unwrap(),
            serde_json::to_string(&iface.diagnose_port(0)).unwrap(),
            iface.snapshot_json_string().unwrap(),
        )
    }

    #[test]
    fn a_battery_changes_nothing_on_devices5() {
        let root = TempRoot::new("chg-dbus5");
        let r = root.path();
        write_ucsi_sink_limit(r);

        let diag = iface(r).diagnose_port(0);
        assert_eq!(diag.bottleneck, "SinkLimit");
        assert!(
            diag.detail
                .contains("often a battery charge limit or thermal policy"),
            "{}",
            diag.detail
        );
        let before = devices5_view(r);

        write_bat0(
            r,
            &[
                ("status", "Not charging"),
                ("capacity", "80"),
                ("charge_control_end_threshold", "80"),
            ],
        );
        write_ac(r);
        let after = devices5_view(r);
        assert_eq!(before.0, after.0, "ListDevices");
        assert_eq!(before.1, after.1, "Diagnose");
        assert_eq!(before.2, after.2, "SnapshotJson");
        assert_eq!(iface(r).diagnose_port(0).bottleneck, "SinkLimit");
    }
}
