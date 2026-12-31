//! USB Power Delivery PDO enumeration from `/sys/class/usb_power_delivery/`.

use std::path::{Path, PathBuf};

use crate::power::{PdoType, PowerDataObject, PowerDeliveryPort};

use super::reader::{self, Sysfs};

impl Sysfs {
    /// PD ports under this root; empty when no controller driver publishes the directory.
    pub fn pd_ports(&self) -> Vec<PowerDeliveryPort> {
        enumerate_in(&self.pd_dir())
    }
}

fn parse_pdo_type(raw: &str) -> PdoType {
    match raw {
        "fixed_supply" => PdoType::FixedSupply,
        "battery" => PdoType::Battery,
        "variable_supply" => PdoType::VariableSupply,
        // The kernel's directory-name form is `programmable_supply`; older
        // descriptions spell out `... (pps)`.
        s if s.contains("pps") || s.contains("programmable") => PdoType::Pps,
        _ => PdoType::Unknown,
    }
}

/// The kernel's typec pd class adds unit suffixes (`5000mV`, `drivers/usb/typec/pd.c`); bare
/// integers parse too.
fn read_pdo_int(path: PathBuf) -> Option<i64> {
    let s = reader::read_attr(path)?;
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s[..end].parse().ok()
}

/// PDOs of one `*-capabilities` directory in index order. Without a power file: voltage × current,
/// a PPS/variable/battery APDO at its maximum voltage, capped at the highest fixed PDO when
/// `pps_power_limited`.
fn parse_pdos(caps_path: &Path) -> Vec<PowerDataObject> {
    if !reader::path_exists(caps_path) {
        return Vec::new();
    }
    let mut entries = reader::subdirs(caps_path);
    // The kernel also puts a runtime-PM `power` directory here, which must not become an all-zero
    // PDO.
    entries.retain(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
    });
    entries.sort();
    // Each PDO with a flag: `true` when its power was computed (no power
    // file) and `pps_power_limited` is set, so the cap applies.
    let parsed: Vec<(PowerDataObject, bool)> = entries
        .into_iter()
        .map(|p| {
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let (idx_part, type_part) = name.split_once(':').unwrap_or((name.as_str(), ""));
            let idx = idx_part.parse().unwrap_or(0);
            // Real kernels publish no `type` attribute, the type is in the directory name
            // (`5:programmable_supply`); an explicit one (fixtures) wins.
            let r#type = reader::read_attr(p.join("type"))
                .map(|s| parse_pdo_type(&s))
                .unwrap_or_else(|| parse_pdo_type(type_part));

            let voltage = read_pdo_int(p.join("voltage")).map(|v| v as u32);
            let mut voltage_mv = voltage.unwrap_or(0);
            let max_voltage_mv = read_pdo_int(p.join("maximum_voltage"))
                .map(|v| v as u32)
                .unwrap_or(0);
            // PPS and variable supplies have no `voltage`; use `minimum_voltage` as the low end.
            if voltage.is_none() {
                if let Some(v) = read_pdo_int(p.join("minimum_voltage")) {
                    voltage_mv = v as u32;
                }
            }

            let current_ma = read_pdo_int(p.join("maximum_current"))
                .or_else(|| read_pdo_int(p.join("current")))
                .or_else(|| read_pdo_int(p.join("operational_current")))
                .map(|v| v as u32)
                .unwrap_or(0);

            let explicit_power = read_pdo_int(p.join("maximum_power"))
                .or_else(|| read_pdo_int(p.join("operational_power")))
                .map(|v| v as u32);
            // `voltage_mv` stays the minimum, which `infer_active_source_pdo` relies on; only known
            // range types are rated at the maximum.
            let range = matches!(
                r#type,
                PdoType::Pps | PdoType::VariableSupply | PdoType::Battery
            );
            let rating_mv = if range && max_voltage_mv > 0 {
                max_voltage_mv
            } else {
                voltage_mv
            };
            let power_mw = explicit_power.unwrap_or_else(|| {
                if rating_mv > 0 && current_ma > 0 {
                    ((rating_mv as u64 * current_ma as u64) / 1000) as u32
                } else {
                    0
                }
            });
            let pps_power_limited =
                read_pdo_int(p.join("pps_power_limited")).is_some_and(|v| v == 1);

            let pdo = PowerDataObject {
                r#type,
                voltage_mv,
                max_voltage_mv,
                current_ma,
                power_mw,
                is_active: false,
                index: idx,
            };
            (pdo, pps_power_limited && explicit_power.is_none())
        })
        .collect();

    // A power-limited APDO never offers more than the source's highest
    // fixed PDO. Without a fixed PDO there is nothing to cap against.
    let fixed_max_mw = parsed
        .iter()
        .filter(|(p, _)| p.r#type == PdoType::FixedSupply)
        .map(|(p, _)| p.power_mw)
        .max();
    parsed
        .into_iter()
        .map(|(mut pdo, capped)| {
            if let (true, Some(cap)) = (capped, fixed_max_mw) {
                pdo.power_mw = pdo.power_mw.min(cap);
            }
            pdo
        })
        .collect()
}

/// Charger rating: the highest fixed PDO (else the highest of any). An APDO can read above it
/// (3.3-21 V × 3 A on a 60 W charger reads 63 W), which would make every 3 A cable the bottleneck.
fn charger_rating_mw(source_capabilities: &[PowerDataObject]) -> u32 {
    let highest = |fixed_only: bool| {
        source_capabilities
            .iter()
            .filter(|p| !fixed_only || p.r#type == PdoType::FixedSupply)
            .map(|p| p.power_mw)
            .max()
    };
    highest(true).or_else(|| highest(false)).unwrap_or(0)
}

fn from_sysfs(path: &Path, name: &str) -> Option<PowerDeliveryPort> {
    let source_capabilities = parse_pdos(&path.join("source-capabilities"));
    let sink_capabilities = parse_pdos(&path.join("sink-capabilities"));
    if source_capabilities.is_empty() && sink_capabilities.is_empty() {
        return None;
    }
    let max_source_power_mw = charger_rating_mw(&source_capabilities);
    // `parent_port_number` is a fixture convention (real kernels link through the partner's
    // symlink); -1 never matches a port.
    let parent_port_number = reader::read_int(path.join("parent_port_number"))
        .map(|v| v as i32)
        .unwrap_or(-1);
    Some(PowerDeliveryPort {
        sysfs_path: path.to_path_buf(),
        name: name.to_string(),
        parent_port_number,
        source_capabilities,
        sink_capabilities,
        max_source_power_mw,
        raw_attributes: reader::read_all_attrs(path),
        ..Default::default()
    })
}

pub(crate) fn enumerate_in(base: &Path) -> Vec<PowerDeliveryPort> {
    reader::named_subdirs(base)
        .iter()
        .filter_map(|(p, n)| from_sysfs(p, n))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdo_type_parses_known_strings() {
        assert_eq!(parse_pdo_type("fixed_supply"), PdoType::FixedSupply);
        assert_eq!(parse_pdo_type("battery"), PdoType::Battery);
        assert_eq!(parse_pdo_type("variable_supply"), PdoType::VariableSupply);
        assert_eq!(parse_pdo_type("programmable_supply (pps)"), PdoType::Pps);
        assert_eq!(parse_pdo_type("programmable_supply"), PdoType::Pps);
        assert_eq!(parse_pdo_type("???"), PdoType::Unknown);
    }

    #[test]
    fn missing_pd_dir_returns_empty() {
        assert!(enumerate_in(Path::new("/no/such/usbeehive/path")).is_empty());
    }

    #[test]
    fn parse_pdos_tolerates_unit_suffixes_and_skips_power_dir() {
        // Unit suffixes and the runtime-PM `power` directory must not derail parsing.
        let dir = std::env::temp_dir().join(format!("usbeehive-pdo-suffix-{}", std::process::id()));
        let caps = dir.join("source-capabilities");
        let pdo = caps.join("1:fixed_supply");
        std::fs::create_dir_all(&pdo).unwrap();
        std::fs::write(pdo.join("type"), "fixed_supply\n").unwrap();
        std::fs::write(pdo.join("voltage"), "5000mV\n").unwrap();
        std::fs::write(pdo.join("maximum_current"), "3000mA\n").unwrap();
        std::fs::create_dir_all(caps.join("power")).unwrap();

        // PPS entry the way real kernels publish it: no `type` attribute
        // (the type lives in the directory name), range voltages only.
        let pps = caps.join("5:programmable_supply");
        std::fs::create_dir_all(&pps).unwrap();
        std::fs::write(pps.join("minimum_voltage"), "5000mV\n").unwrap();
        std::fs::write(pps.join("maximum_voltage"), "21000mV\n").unwrap();
        std::fs::write(pps.join("maximum_current"), "3000mA\n").unwrap();

        let pdos = parse_pdos(&caps);
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(pdos.len(), 2, "the `power` dir must not become a PDO");
        assert_eq!(pdos[0].r#type, PdoType::FixedSupply);
        assert_eq!(pdos[0].index, 1);
        assert_eq!(pdos[0].voltage_mv, 5_000);
        assert_eq!(pdos[0].current_ma, 3_000);
        assert_eq!(pdos[0].power_mw, 15_000);
        assert_eq!(pdos[1].r#type, PdoType::Pps);
        assert_eq!(pdos[1].index, 5);
        assert_eq!(pdos[1].voltage_mv, 5_000);
        assert_eq!(pdos[1].max_voltage_mv, 21_000);
    }

    /// A scratch PD port directory, removed on drop.
    struct PdDir(PathBuf);

    impl PdDir {
        fn new(label: &str) -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("usbeehive-pdo-{label}-{}-{n}", std::process::id()));
            std::fs::create_dir_all(dir.join("source-capabilities")).unwrap();
            PdDir(dir)
        }

        /// Write one source PDO directory `<entry>` with `attrs`, the way
        /// the kernel lays it out (unit-suffixed values, type in the name).
        fn pdo(&self, entry: &str, attrs: &[(&str, &str)]) -> &Self {
            let d = self.0.join("source-capabilities").join(entry);
            std::fs::create_dir_all(&d).unwrap();
            for (k, v) in attrs {
                std::fs::write(d.join(k), format!("{v}\n")).unwrap();
            }
            self
        }

        fn caps(&self) -> PathBuf {
            self.0.join("source-capabilities")
        }
    }

    impl Drop for PdDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A real Lenovo 65 W charger (UCSI, kernel 7.0), its PPS APDO without `maximum_power`;
    /// `pps_power_limited` is `limited`, absent when `None`.
    fn lenovo_caps(label: &str, limited: Option<&str>) -> PdDir {
        let d = PdDir::new(label);
        for (i, v) in ["5000mV", "9000mV", "12000mV", "15000mV"]
            .iter()
            .enumerate()
        {
            d.pdo(
                &format!("{}:fixed_supply", i + 1),
                &[("voltage", v), ("maximum_current", "3000mA")],
            );
        }
        d.pdo(
            "5:fixed_supply",
            &[("voltage", "20000mV"), ("maximum_current", "3250mA")],
        );
        let mut pps = vec![
            ("minimum_voltage", "3300mV"),
            ("maximum_voltage", "21000mV"),
            ("maximum_current", "3250mA"),
        ];
        if let Some(l) = limited {
            pps.push(("pps_power_limited", l));
        }
        d.pdo("6:programmable_supply", &pps);
        d
    }

    /// Sink PDOs carry what the sink asks for in `operational_current` and
    /// `operational_power`, and no `type` file.
    #[test]
    fn sink_pdos_carry_their_operational_values() {
        let d = PdDir::new("sink");
        d.pdo(
            "1:fixed_supply",
            &[("voltage", "5000mV"), ("operational_current", "3000mA")],
        )
        .pdo(
            "2:variable_supply",
            &[
                ("minimum_voltage", "5000mV"),
                ("maximum_voltage", "20000mV"),
                ("operational_current", "2000mA"),
            ],
        )
        .pdo(
            "3:battery",
            &[
                ("minimum_voltage", "5000mV"),
                ("maximum_voltage", "20000mV"),
                ("operational_power", "45000mW"),
            ],
        )
        .pdo(
            "4:fixed_supply",
            &[
                ("voltage", "9000mV"),
                ("maximum_current", "3000mA"),
                ("operational_current", "1000mA"),
            ],
        );
        let sink = d.0.join("sink-capabilities");
        std::fs::rename(d.caps(), &sink).unwrap();
        let figures: Vec<(u32, u32)> = parse_pdos(&sink)
            .iter()
            .map(|p| (p.current_ma, p.power_mw))
            .collect();
        assert_eq!(
            figures,
            [
                (3_000, 15_000),
                (2_000, 40_000),
                (0, 45_000),
                (3_000, 27_000)
            ]
        );
    }

    #[test]
    fn pps_without_maximum_power_is_rated_from_its_maximum_voltage() {
        for (label, limited) in [("absent", None), ("zero", Some("0"))] {
            let d = lenovo_caps(label, limited);
            let pdos = parse_pdos(&d.caps());
            let pps = &pdos[5];
            assert_eq!(pps.r#type, PdoType::Pps, "{label}");
            assert_eq!(pps.power_mw, 68_250, "{label}: 21 V x 3.25 A");
            // The range low end stays the canonical voltage.
            assert_eq!(pps.voltage_mv, 3_300, "{label}");
            assert_eq!(pps.max_voltage_mv, 21_000, "{label}");
        }
    }

    #[test]
    fn power_limited_pps_is_capped_at_the_highest_fixed_pdo() {
        let d = lenovo_caps("limited", Some("1"));
        let pdos = parse_pdos(&d.caps());
        assert_eq!(pdos[5].power_mw, 65_000, "capped at the 20 V x 3.25 A PDO");
        assert_eq!(pdos[5].voltage_mv, 3_300);
        // Fixed PDOs keep voltage x current.
        let fixed: Vec<u32> = pdos[..5].iter().map(|p| p.power_mw).collect();
        assert_eq!(fixed, [15_000, 27_000, 36_000, 45_000, 65_000]);
    }

    #[test]
    fn power_limited_pps_without_fixed_pdos_is_not_capped() {
        let d = PdDir::new("nofixed");
        d.pdo(
            "1:programmable_supply",
            &[
                ("minimum_voltage", "3300mV"),
                ("maximum_voltage", "21000mV"),
                ("maximum_current", "3250mA"),
                ("pps_power_limited", "1"),
            ],
        );
        assert_eq!(parse_pdos(&d.caps())[0].power_mw, 68_250);
    }

    #[test]
    fn unknown_pdo_type_is_not_rated_at_its_maximum_voltage() {
        // Only known range types are rated at their maximum voltage; an unknown one keeps its low
        // end.
        let d = PdDir::new("unknown");
        d.pdo(
            "1:adjustable_voltage_supply",
            &[
                ("minimum_voltage", "15000mV"),
                ("maximum_voltage", "28000mV"),
                ("maximum_current", "5000mA"),
            ],
        );
        d.pdo(
            "2:variable_supply",
            &[
                ("minimum_voltage", "5000mV"),
                ("maximum_voltage", "12000mV"),
                ("maximum_current", "2000mA"),
            ],
        );
        let pdos = parse_pdos(&d.caps());
        assert_eq!(pdos[0].r#type, PdoType::Unknown);
        assert_eq!(pdos[0].power_mw, 75_000, "15 V x 5 A, not 28 V x 5 A");
        assert_eq!(pdos[1].r#type, PdoType::VariableSupply);
        assert_eq!(pdos[1].power_mw, 24_000, "variable: 12 V x 2 A");
    }

    #[test]
    fn explicit_maximum_power_wins_over_fallback_and_cap() {
        let d = PdDir::new("explicit");
        d.pdo(
            "1:fixed_supply",
            &[("voltage", "20000mV"), ("maximum_current", "3250mA")],
        );
        d.pdo(
            "2:programmable_supply",
            &[
                ("minimum_voltage", "3300mV"),
                ("maximum_voltage", "21000mV"),
                ("maximum_current", "3250mA"),
                ("maximum_power", "100000mW"),
                ("pps_power_limited", "1"),
            ],
        );
        d.pdo(
            "3:fixed_supply",
            &[
                ("voltage", "9000mV"),
                ("maximum_current", "3000mA"),
                ("maximum_power", "20000mW"),
            ],
        );
        let pdos = parse_pdos(&d.caps());
        assert_eq!(pdos[0].power_mw, 65_000);
        assert_eq!(pdos[1].power_mw, 100_000, "explicit maximum_power wins");
        assert_eq!(
            pdos[2].power_mw, 20_000,
            "fixed PDO keeps its explicit power"
        );
    }

    /// A 60 W charger: fixed 5/9/15/20 V at 3 A and a 3.3-21 V × 3 A APDO,
    /// with `pps_power_limited` as given (or absent when `None`).
    fn charger_60w(label: &str, limited: Option<&str>) -> PdDir {
        let d = PdDir::new(label);
        for (i, v) in ["5000mV", "9000mV", "15000mV", "20000mV"]
            .iter()
            .enumerate()
        {
            d.pdo(
                &format!("{}:fixed_supply", i + 1),
                &[("voltage", v), ("maximum_current", "3000mA")],
            );
        }
        let mut pps = vec![
            ("minimum_voltage", "3300mV"),
            ("maximum_voltage", "21000mV"),
            ("maximum_current", "3000mA"),
        ];
        if let Some(l) = limited {
            pps.push(("pps_power_limited", l));
        }
        d.pdo("5:programmable_supply", &pps);
        d
    }

    #[test]
    fn charger_rating_is_the_highest_fixed_pdo_whatever_the_pps_flag() {
        // An unlimited 21 V × 3 A APDO reads 63 W, yet the charger is 60 W: rated at 63 W, every 3
        // A cable would be the bottleneck.
        for (label, limited) in [
            ("60-absent", None),
            ("60-zero", Some("0")),
            ("60-one", Some("1")),
        ] {
            let d = charger_60w(label, limited);
            let port = from_sysfs(&d.0, "pd0").expect("source caps present");
            assert_eq!(port.max_source_power_mw, 60_000, "{label}");
        }
        // The profile list keeps the per-PDO figure.
        let d = charger_60w("60-list", None);
        let port = from_sysfs(&d.0, "pd0").unwrap();
        assert_eq!(port.source_capabilities[4].power_mw, 63_000);
    }

    #[test]
    fn charger_rating_without_fixed_pdos_is_the_highest_pdo() {
        let d = PdDir::new("rating-nofixed");
        d.pdo(
            "1:programmable_supply",
            &[
                ("minimum_voltage", "3300mV"),
                ("maximum_voltage", "11000mV"),
                ("maximum_current", "3000mA"),
            ],
        );
        let port = from_sysfs(&d.0, "pd0").unwrap();
        assert_eq!(port.max_source_power_mw, 33_000);
    }

    #[test]
    fn lenovo_max_source_power_is_65w() {
        // 65 W with the flag set, and also without it (the APDO alone
        // reads 68.25 W then).
        for (label, limited) in [("port", Some("1")), ("port-unlimited", None)] {
            let d = lenovo_caps(label, limited);
            let port = from_sysfs(&d.0, "pd2").expect("source caps present");
            assert_eq!(port.max_source_power_mw, 65_000, "{label}");
            assert_eq!(port.source_capabilities.len(), 6, "{label}");
        }
    }
}
