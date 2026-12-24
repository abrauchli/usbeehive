//! USB Type-C port enumeration from `/sys/class/typec/`.

use std::path::{Path, PathBuf};

use crate::typec::{
    TypeCAltMode, TypeCCable, TypeCIdentity, TypeCPartner, TypeCPort, TypeCPowerSupply,
};

use super::reader::{self, Sysfs};

impl Sysfs {
    /// Walk this sysfs root's Type-C ports directory and return a snapshot.
    ///
    /// Many systems lack `/sys/class/typec` (it's published only when a
    /// supporting controller driver is loaded). In that case this returns
    /// an empty `Vec`.
    pub fn typec_ports(&self) -> Vec<TypeCPort> {
        let psy_root = self.power_supply_dir();
        enumerate_in(&self.typec_dir(), &psy_root)
    }
}

fn read_identity(path: &Path) -> Option<TypeCIdentity> {
    let id_path = path.join("identity");
    if !reader::path_exists(&id_path) {
        return None;
    }
    let mut id = TypeCIdentity::default();
    if let Some(v) = reader::read_hex(id_path.join("id_header")) {
        id.vendor_id = (v & 0xFFFF) as u16;
    }
    if let Some(v) = reader::read_hex(id_path.join("product")) {
        // Product VDO: bits 31:16 USB Product ID, bits 15:0 bcdDevice. The
        // kernel reads it the same way: `PD_PRODUCT_PID(vdo) (((vdo) >> 16)
        // & 0xffff)` in include/linux/usb/pd_vdo.h. bcdDevice stays
        // recoverable as `vdos[2] & 0xFFFF`.
        id.product_id = (v >> 16) as u16;
    }
    // Push VDOs in USB-PD spec order — *not* alphabetical filename order,
    // which would put cert_stat ahead of id_header. Decoders rely on this
    // (CableInfo reads vdos[0] as the ID Header and vdos[3] as Cable VDO).
    const SPEC_ORDER: &[&str] = &[
        "id_header",
        "cert_stat",
        "product",
        "product_type_vdo1",
        "product_type_vdo2",
        "product_type_vdo3",
    ];
    for entry in SPEC_ORDER {
        if let Some(v) = reader::read_hex(id_path.join(entry)) {
            id.vdos.push(v);
        } else {
            // Preserve indexing for downstream consumers (vdos[3] must be
            // product_type_vdo1 for cables); pad with zero when a slot is
            // missing.
            id.vdos.push(0);
        }
    }
    while id.vdos.last() == Some(&0) {
        id.vdos.pop();
    }
    if id.vendor_id == 0 && id.vdos.is_empty() {
        None
    } else {
        Some(id)
    }
}

/// Name prefix of the UCSI source power supplies, the only
/// `class/power_supply` entries usbeehive reads.
pub(super) const UCSI_PSY_PREFIX: &str = "ucsi-source-psy-";

/// One `port<N>` directory of the typec class.
struct PortDir {
    path: PathBuf,
    /// `port<N>`.
    name: String,
    /// `N`, or -1 when it does not fit.
    number: i32,
    /// Name of the device the port belongs to (`USBC000:00`,
    /// `pmic_glink.ucsi.0`); see [`port_controller`].
    controller: Option<String>,
}

impl PortDir {
    /// `None` for sibling entries like `port0-partner` / `port0-cable` /
    /// `port0-plug0`: only `port<digits>` is a port.
    fn new((path, name): (PathBuf, String)) -> Option<Self> {
        let digits = name.strip_prefix("port")?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(PortDir {
            number: digits.parse().unwrap_or(-1),
            controller: port_controller(&path),
            path,
            name,
        })
    }
}

/// Name of the device that registered the port: the directory above the
/// port's real one, past the class directory `typec` the kernel puts in
/// between (`.../USBC000:00/typec/port0`).
fn port_controller(port_path: &Path) -> Option<String> {
    let real = reader::canonicalize(port_path)?;
    let mut parent = real.parent()?;
    if parent.file_name()? == "typec" {
        parent = parent.parent()?;
    }
    Some(parent.file_name()?.to_string_lossy().into_owned())
}

/// The UCSI supply directory of `port`, one of `ports`.
///
/// The kernel names it `ucsi-source-psy-<controller><connector>`. The
/// connector number starts at 1 within the controller, while `port<N>` counts
/// across all Type-C controllers, so the number is the port's rank among the
/// ports of its controller. When that supply does not exist, `N + 1` is
/// tried, for a tree that lacks some ports of the controller, unless that
/// number is another port's rank: it would name a neighbor's supply.
fn ucsi_supply_dir(port: &PortDir, ports: &[PortDir], psy_root: &Path) -> Option<PathBuf> {
    let controller = port.controller.as_deref()?;
    let number = usize::try_from(port.number).ok()?;
    let siblings = || {
        ports
            .iter()
            .filter(|p| p.number >= 0 && p.controller.as_deref() == Some(controller))
    };
    let supply = |connector: usize| {
        let dir = psy_root.join(format!("{UCSI_PSY_PREFIX}{controller}{connector}"));
        reader::path_exists(&dir).then_some(dir)
    };
    let rank = 1 + siblings().filter(|p| p.number < port.number).count();
    supply(rank).or_else(|| {
        let fallback = number + 1;
        (fallback > siblings().count())
            .then(|| supply(fallback))
            .flatten()
    })
}

fn read_ucsi_power_supply(psy_path: PathBuf) -> TypeCPowerSupply {
    let name = psy_path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    TypeCPowerSupply {
        name,
        online: reader::read_int(psy_path.join("online")).unwrap_or(0) != 0,
        voltage_now_uv: reader::read_int(psy_path.join("voltage_now")),
        current_now_ua: reader::read_int(psy_path.join("current_now")),
        current_max_ua: reader::read_int(psy_path.join("current_max")),
        voltage_min_uv: reader::read_int(psy_path.join("voltage_min")),
        voltage_max_uv: reader::read_int(psy_path.join("voltage_max")),
        charge_type: reader::read_attr(psy_path.join("charge_type")).unwrap_or_default(),
        usb_type: reader::read_attr(psy_path.join("usb_type")).unwrap_or_default(),
        raw_attributes: reader::read_all_attrs(&psy_path),
        sysfs_path: psy_path,
    }
}

/// Extract a UCSI controller id like `USBC000:00` from a canonical sysfs
/// path. Returns `None` when the path doesn't look like a UCSI device.
pub fn ucsi_controller(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let needle = b"USBC";
    let start = (0..bytes.len()).find(|&i| bytes[i..].starts_with(needle))?;
    let mut end = start + needle.len();
    let mut saw_colon = false;
    let mut hex_after_colon = 0usize;
    while end < bytes.len() {
        let c = bytes[end];
        if c == b':' && !saw_colon {
            saw_colon = true;
            end += 1;
            continue;
        }
        if c.is_ascii_hexdigit() {
            if saw_colon {
                hex_after_colon += 1;
            }
            end += 1;
        } else {
            break;
        }
    }
    if saw_colon && hex_after_colon > 0 {
        Some(path[start..end].to_string())
    } else {
        None
    }
}

/// Resolve the basename of the partner's `usb_power_delivery` symlink
/// target (e.g. `"pd2"`) — the kernel's linkage from a partner to its
/// node under `/sys/class/usb_power_delivery/`. The `pdN` nodes carry no
/// `parent_port*` attribute, so this symlink is the only pairing signal
/// on real kernels.
///
/// Fallback when the symlink is absent: the `pdN` device directory is a
/// child of the partner directory (`.../port1-partner/pd2`), so scan for
/// a subdirectory named `pd<digits>` and take the first (sorted) match.
/// Both lookups are best-effort — failure returns an empty string.
fn partner_pd_name(partner_path: &Path) -> String {
    if let Some(name) = reader::resolve_link(partner_path.join("usb_power_delivery")) {
        return name;
    }
    let mut candidates: Vec<String> = reader::subdirs(partner_path)
        .into_iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| {
            n.strip_prefix("pd")
                .is_some_and(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next().unwrap_or_default()
}

/// The names of the partner's enumerated USB device child directories (a
/// `bus-port` like `"2-2"`), sorted: the kernel's canonical linkage from a
/// Type-C partner to its USB device nodes. The kernel links both halves of a
/// USB 3 hub or dock. Empty when the partner enumerates no USB device.
fn partner_usb_names(partner_path: &Path) -> Vec<String> {
    reader::named_subdirs(partner_path)
        .into_iter()
        .map(|(_, name)| name)
        .filter(|n| is_bus_port_name(n))
        .collect()
}

/// Returns `true` when `s` matches the kernel bus-port pattern
/// `<digits>-<port>` where `<port>` is `<digits>` optionally followed by
/// `.<digits>` hub-chain groups (e.g. `"2-2"`, `"2-2.1.4"`).
///
/// Implemented with byte checks — the codebase avoids the regex crate.
pub(super) fn is_bus_port_name(s: &str) -> bool {
    let b = s.as_bytes();
    // Must have at least two bytes and contain a '-'.
    let Some(dash) = b.iter().position(|&c| c == b'-') else {
        return false;
    };
    if dash == 0 {
        return false;
    }
    // Bus part (before '-'): all ASCII digits, non-empty.
    if !b[..dash].iter().all(|c| c.is_ascii_digit()) {
        return false;
    }
    // Port part (after '-'): `<digits>` optionally followed by `.<digits>`
    // groups. Split on '.' and verify each segment is non-empty all-digits.
    let port_part = &s[dash + 1..];
    if port_part.is_empty() {
        return false;
    }
    port_part
        .split('.')
        .all(|seg| !seg.is_empty() && seg.bytes().all(|c| c.is_ascii_digit()))
}

/// Enumerate the alternate modes of a partner (or cable plug) directory.
///
/// Alternate modes are child devices of the partner, not members of the
/// typec class: Documentation/driver-api/usb/typec.rst says "the Alternate
/// Mode devices will not be attached to the typec class" and that partner
/// modes are presented under `/sys/class/typec/port0-partner/`. Each mode is
/// a child directory named `<owner>.<index>` (e.g.
/// `port0-partner/port0-partner.0/`). Per
/// Documentation/ABI/testing/sysfs-bus-typec the kernel prints `svid` as
/// hex and `active` as `yes`/`no`.
///
/// Entries are returned in index order. Returns an empty vec when the
/// directory is unreadable or carries no altmodes.
fn read_altmodes(owner_dir: &Path) -> Vec<TypeCAltMode> {
    let Some(prefix) = owner_dir.file_name().and_then(|n| n.to_str()) else {
        return Vec::new();
    };
    let needle = format!("{prefix}.");
    let mut indexed: Vec<(u64, TypeCAltMode)> = Vec::new();
    for sub in reader::subdirs(owner_dir) {
        let Some(name) = sub.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(tail) = name.strip_prefix(&needle) else {
            continue;
        };
        if tail.is_empty() || !tail.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Some(svid) = reader::read_hex(sub.join("svid")) else {
            continue;
        };
        let mode = reader::read_int(sub.join("mode")).unwrap_or(0) as u32;
        let active = reader::read_attr(sub.join("active"))
            .map(|s| matches!(s.as_str(), "yes" | "1"))
            .unwrap_or(false);
        let svid = (svid & 0xFFFF) as u16;
        let mut altmode = TypeCAltMode {
            svid,
            mode,
            active,
            ..Default::default()
        };
        if svid == 0xFF01 {
            read_displayport_group(&sub.join("displayport"), &mut altmode);
        }
        indexed.push((tail.parse().unwrap_or(u64::MAX), altmode));
    }
    // `subdirs` sorts by name, which puts `.10` before `.2`.
    indexed.sort_by_key(|(i, _)| *i);
    indexed.into_iter().map(|(_, a)| a).collect()
}

/// Fill the DisplayPort facts of a `0xFF01` altmode from its `displayport/`
/// attribute group (kernel
/// `Documentation/ABI/testing/sysfs-driver-typec-displayport`):
/// `pin_assignment` and `configuration` bracket the active choice
/// (`C [D]`, `USB [source] sink`), `hpd` is `1` or `0`. A missing group or
/// attribute leaves the field `None`.
fn read_displayport_group(dp: &Path, altmode: &mut TypeCAltMode) {
    altmode.dp_pin_assignment =
        reader::read_bracketed(dp.join("pin_assignment")).map(|b| b.selected);
    altmode.dp_configuration = reader::read_bracketed(dp.join("configuration")).map(|b| b.selected);
    altmode.dp_hpd = reader::read_int(dp.join("hpd")).map(|v| v != 0);
}

/// Read `dir`, one of the class's `ports`.
fn from_sysfs(dir: &PortDir, ports: &[PortDir], psy_root: &Path) -> TypeCPort {
    let PortDir { path, name, .. } = dir;
    let mut port = TypeCPort {
        sysfs_path: path.clone(),
        port_name: name.clone(),
        port_number: dir.number,
        data_role: reader::read_attr(path.join("data_role")).unwrap_or_default(),
        power_role: reader::read_attr(path.join("power_role")).unwrap_or_default(),
        port_type: reader::read_attr(path.join("port_type")).unwrap_or_default(),
        power_op_mode: reader::read_attr(path.join("power_operation_mode")).unwrap_or_default(),
        orientation: reader::read_attr(path.join("orientation")).unwrap_or_default(),
        pd_revision: reader::read_attr(path.join("usb_power_delivery_revision"))
            .unwrap_or_default(),
        usb_typec_rev: reader::read_attr(path.join("usb_typec_revision")).unwrap_or_default(),
        usb_capability: reader::read_attr(path.join("usb_capability")).unwrap_or_default(),
        power_supply: ucsi_supply_dir(dir, ports, psy_root).map(read_ucsi_power_supply),
        partner: None,
        cable: None,
        raw_attributes: reader::read_all_attrs(path),
    };

    let partner_path = path.with_file_name(format!("{name}-partner"));
    if reader::path_exists(&partner_path) {
        let usb_names = partner_usb_names(&partner_path);
        port.partner = Some(TypeCPartner {
            r#type: reader::read_attr(partner_path.join("type")).unwrap_or_default(),
            pd_name: partner_pd_name(&partner_path),
            usb_name: usb_names.first().cloned().unwrap_or_default(),
            usb_names,
            identity: read_identity(&partner_path),
            altmodes: read_altmodes(&partner_path),
            raw_attributes: reader::read_all_attrs(&partner_path),
        });
    }
    let cable_path = path.with_file_name(format!("{name}-cable"));
    if reader::path_exists(&cable_path) {
        port.cable = Some(TypeCCable {
            r#type: reader::read_attr(cable_path.join("type")).unwrap_or_default(),
            plug_type: reader::read_attr(cable_path.join("plug_type")).unwrap_or_default(),
            identity: read_identity(&cable_path),
            pd_revision: reader::read_attr(cable_path.join("usb_power_delivery_revision"))
                .unwrap_or_default(),
            raw_attributes: reader::read_all_attrs(&cable_path),
            tbt3_mode_vdo: read_tbt3_mode_vdo(&path.with_file_name(format!("{name}-plug0"))),
        });
    }

    port
}

/// The `vdo` of the first (lowest index) `<plug>.<N>` alternate mode of the
/// cable plug `plug_dir` whose `svid` is the Thunderbolt 3 SVID `8087`.
/// `None` when the plug, the mode or a readable `vdo` is missing.
fn read_tbt3_mode_vdo(plug_dir: &Path) -> Option<u32> {
    let prefix = plug_dir.file_name()?.to_str()?;
    let needle = format!("{prefix}.");
    let mut modes: Vec<(u64, PathBuf)> = reader::subdirs(plug_dir)
        .into_iter()
        .filter_map(|sub| {
            let tail = sub.file_name()?.to_str()?.strip_prefix(&needle)?;
            if tail.is_empty() || !tail.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            Some((tail.parse().unwrap_or(u64::MAX), sub))
        })
        .collect();
    modes.sort_by_key(|(i, _)| *i);
    modes.into_iter().find_map(|(_, sub)| {
        let svid = reader::read_hex(sub.join("svid"))?;
        if (svid & 0xFFFF) as u16 != crate::pd::TBT3_SVID {
            return None;
        }
        reader::read_hex(sub.join("vdo"))
    })
}

pub(crate) fn enumerate_in(base: &Path, psy_root: &Path) -> Vec<TypeCPort> {
    let ports: Vec<PortDir> = reader::named_subdirs(base)
        .into_iter()
        .filter_map(PortDir::new)
        .collect();
    ports
        .iter()
        .map(|dir| from_sysfs(dir, &ports, psy_root))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ucsi_controller_extracts_id() {
        let p = "/sys/devices/platform/USBC000:00/typec/port0";
        assert_eq!(ucsi_controller(p).as_deref(), Some("USBC000:00"));
    }

    #[test]
    fn ucsi_controller_none_when_missing() {
        assert!(ucsi_controller("/sys/class/typec/port0").is_none());
        assert!(ucsi_controller("USBCnope").is_none());
    }

    /// Voltage each port reads (`None` without a supply), for ports given as
    /// (controller, port name) and supplies as (name suffix, volts). A port
    /// is a class link to its real directory below the controller.
    fn port_volts(ports: &[(&str, &str)], supplies: &[(&str, i64)]) -> Vec<(String, Option<i64>)> {
        let d = reader::tempdir_lite::TmpDir::new("typec-ucsi");
        let (class, psy) = (
            d.path().join("class/typec"),
            d.path().join("class/power_supply"),
        );
        std::fs::create_dir_all(&class).unwrap();
        for (controller, name) in ports {
            let real = d
                .path()
                .join(format!("devices/platform/{controller}/typec/{name}"));
            std::fs::create_dir_all(&real).unwrap();
            std::os::unix::fs::symlink(&real, class.join(name)).unwrap();
        }
        for (suffix, volts) in supplies {
            let supply = psy.join(format!("{UCSI_PSY_PREFIX}{suffix}"));
            std::fs::create_dir_all(&supply).unwrap();
            let uv = (volts * 1_000_000).to_string();
            std::fs::write(supply.join("voltage_now"), uv).unwrap();
        }
        enumerate_in(&class, &psy)
            .into_iter()
            .map(|p| {
                let uv = p.power_supply.and_then(|s| s.voltage_now_uv);
                (p.port_name, uv.map(|uv| uv / 1_000_000))
            })
            .collect()
    }

    fn volts(rows: &[(&str, Option<i64>)]) -> Vec<(String, Option<i64>)> {
        rows.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    /// The supply is numbered within its controller, the port across all of
    /// them.
    #[test]
    fn ucsi_supply_follows_the_rank_within_the_controller() {
        let ports = [
            ("tcpm-source", "port0"),
            ("USBC000:00", "port1"),
            ("USBC000:00", "port2"),
        ];
        assert_eq!(
            port_volts(&ports, &[("USBC000:001", 5), ("USBC000:002", 20)]),
            volts(&[("port0", None), ("port1", Some(5)), ("port2", Some(20))])
        );
        // The second supply alone is port2's, never port1's.
        assert_eq!(
            port_volts(&ports, &[("USBC000:002", 20)]),
            volts(&[("port0", None), ("port1", None), ("port2", Some(20))])
        );
    }

    #[test]
    fn ucsi_supply_falls_back_to_the_port_number() {
        assert_eq!(
            port_volts(&[("USBC000:00", "port1")], &[("USBC000:002", 9)]),
            volts(&[("port1", Some(9))])
        );
    }

    #[test]
    fn ucsi_supply_of_a_controller_without_an_acpi_name() {
        assert_eq!(
            port_volts(
                &[("pmic_glink.ucsi.0", "port0")],
                &[("pmic_glink.ucsi.01", 9)]
            ),
            volts(&[("port0", Some(9))])
        );
    }

    #[test]
    fn ucsi_rank_follows_the_port_number_not_the_name() {
        assert_eq!(
            port_volts(
                &[("USBC000:00", "port10"), ("USBC000:00", "port9")],
                &[("USBC000:001", 5), ("USBC000:002", 20)]
            ),
            volts(&[("port10", Some(20)), ("port9", Some(5))])
        );
    }

    #[test]
    fn cable_tbt3_mode_vdo_comes_from_the_plug_altmode() {
        let d = super::super::reader::tempdir_lite::TmpDir::new("typec-tbt3");
        let base = d.path();
        let w = |dir: &Path, name: &str, v: &str| {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(name), v).unwrap();
        };
        w(&base.join("port0"), "data_role", "[host] device");
        w(&base.join("port0-cable"), "type", "passive");
        // DisplayPort first, then the TBT3 mode.
        let dp = base.join("port0-plug0/port0-plug0.0");
        w(&dp, "svid", "ff01");
        w(&dp, "vdo", "0x00000405");
        let tbt = base.join("port0-plug0/port0-plug0.1");
        w(&tbt, "svid", "8087");
        w(&tbt, "vdo", "0x00030001");
        w(&base.join("port1"), "data_role", "[host] device");
        w(&base.join("port1-cable"), "type", "passive");
        w(&base.join("port1-plug0/port1-plug0.0"), "svid", "ff01");

        let ports = enumerate_in(base, Path::new("/no/such"));
        let vdo = |n: &str| {
            ports
                .iter()
                .find(|p| p.port_name == n)
                .and_then(|p| p.cable.as_ref())
                .and_then(|c| c.tbt3_mode_vdo)
        };
        assert_eq!(vdo("port0"), Some(0x0003_0001));
        assert_eq!(vdo("port1"), None);
    }

    #[test]
    fn missing_typec_dir_returns_empty() {
        let result = enumerate_in(Path::new("/no/such/usbeehive/path"), Path::new("/no/such"));
        assert!(result.is_empty());
    }

    // --- is_bus_port_name / partner_usb_names tests ---

    #[test]
    fn bus_port_name_accepts_simple() {
        assert!(is_bus_port_name("2-2"));
        assert!(is_bus_port_name("1-1"));
        assert!(is_bus_port_name("10-3"));
    }

    #[test]
    fn bus_port_name_accepts_hub_chain() {
        assert!(is_bus_port_name("2-2.1.4"));
        assert!(is_bus_port_name("1-1.2"));
    }

    #[test]
    fn bus_port_name_rejects_non_matching() {
        assert!(!is_bus_port_name("identity"));
        assert!(!is_bus_port_name("pd1"));
        assert!(!is_bus_port_name("port0-partner.0"));
        assert!(!is_bus_port_name("foo"));
        assert!(!is_bus_port_name(""));
        assert!(!is_bus_port_name("-2"));
        assert!(!is_bus_port_name("2-"));
    }

    fn make_tmp(label: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let p = std::env::temp_dir().join(format!("usbee-typec-{label}-{pid}-{n}"));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    struct TmpDir(std::path::PathBuf);
    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn partner_usb_names_finds_bus_port_children() {
        let root = TmpDir(make_tmp("usb-name-a"));
        let partner = root.0.join("port0-partner");
        std::fs::create_dir_all(partner.join("2-2")).unwrap();
        assert_eq!(partner_usb_names(&partner), ["2-2"]);
        std::fs::create_dir_all(partner.join("1-2")).unwrap();
        assert_eq!(partner_usb_names(&partner), ["1-2", "2-2"]);
    }

    #[test]
    fn partner_usb_names_is_empty_when_only_pd_node() {
        let root = TmpDir(make_tmp("usb-name-b"));
        let partner = root.0.join("port0-partner");
        std::fs::create_dir_all(partner.join("pd1")).unwrap();
        assert!(partner_usb_names(&partner).is_empty());
    }

    #[test]
    fn partner_usb_names_hub_chain_returned_verbatim() {
        let root = TmpDir(make_tmp("usb-name-c"));
        let partner = root.0.join("port0-partner");
        std::fs::create_dir_all(partner.join("2-2.1.4")).unwrap();
        assert_eq!(partner_usb_names(&partner), ["2-2.1.4"]);
    }

    #[test]
    fn partner_usb_names_rejects_non_matching_names() {
        let root = TmpDir(make_tmp("usb-name-d"));
        let partner = root.0.join("port0-partner");
        std::fs::create_dir_all(partner.join("identity")).unwrap();
        std::fs::create_dir_all(partner.join("port0-partner.0")).unwrap();
        std::fs::create_dir_all(partner.join("foo")).unwrap();
        assert!(partner_usb_names(&partner).is_empty());
    }

    fn write_altmode(dir: &Path, svid: &str, active: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("svid"), format!("{svid}\n")).unwrap();
        std::fs::write(dir.join("mode"), "1\n").unwrap();
        std::fs::write(dir.join("active"), format!("{active}\n")).unwrap();
    }

    #[test]
    fn partner_altmodes_read_from_partner_children() {
        let d = reader::tempdir_lite::TmpDir::new("typec-altmodes");
        let typec = d.path().join("class/typec");
        std::fs::create_dir_all(typec.join("port0")).unwrap();
        let partner = typec.join("port0-partner");
        // Kernel layout: altmodes are children of the partner device.
        write_altmode(&partner.join("port0-partner.0"), "ff01", "yes");
        write_altmode(&partner.join("port0-partner.1"), "8087", "no");
        // Decoy: the sibling layout 0.12.1 scanned; no kernel produces it.
        write_altmode(&typec.join("port0-partner.2"), "ff01", "yes");

        let ports = enumerate_in(&typec, Path::new("/no/such/usbeehive/psy"));
        assert_eq!(ports.len(), 1);
        let partner = ports[0].partner.as_ref().expect("partner");
        assert_eq!(
            partner.altmodes,
            vec![
                TypeCAltMode {
                    svid: 0xFF01,
                    mode: 1,
                    active: true,
                    ..Default::default()
                },
                TypeCAltMode {
                    svid: 0x8087,
                    mode: 1,
                    active: false,
                    ..Default::default()
                },
            ]
        );
    }

    fn write_dp_group(altmode_dir: &Path, pin: &str, configuration: &str, hpd: &str) {
        let dp = altmode_dir.join("displayport");
        std::fs::create_dir_all(&dp).unwrap();
        std::fs::write(dp.join("pin_assignment"), format!("{pin}\n")).unwrap();
        std::fs::write(dp.join("configuration"), format!("{configuration}\n")).unwrap();
        std::fs::write(dp.join("hpd"), format!("{hpd}\n")).unwrap();
    }

    #[test]
    fn displayport_group_read_for_ff01() {
        let d = reader::tempdir_lite::TmpDir::new("typec-dp-group");
        let partner = d.path().join("port0-partner");
        let dp = partner.join("port0-partner.0");
        write_altmode(&dp, "ff01", "yes");
        write_dp_group(&dp, "C [D]", "USB [source] sink", "1");
        let modes = read_altmodes(&partner);
        assert_eq!(modes[0].dp_pin_assignment.as_deref(), Some("D"));
        assert_eq!(modes[0].dp_configuration.as_deref(), Some("source"));
        assert_eq!(modes[0].dp_hpd, Some(true));
    }

    #[test]
    fn displayport_hpd_zero_reads_false() {
        let d = reader::tempdir_lite::TmpDir::new("typec-dp-hpd0");
        let partner = d.path().join("port0-partner");
        let dp = partner.join("port0-partner.0");
        write_altmode(&dp, "ff01", "yes");
        write_dp_group(&dp, "[C] D", "[USB] source sink", "0");
        let modes = read_altmodes(&partner);
        assert_eq!(modes[0].dp_hpd, Some(false));
        assert_eq!(modes[0].dp_configuration.as_deref(), Some("USB"));
    }

    #[test]
    fn displayport_group_absent_or_other_svid_reads_none() {
        let d = reader::tempdir_lite::TmpDir::new("typec-dp-none");
        let partner = d.path().join("port0-partner");
        write_altmode(&partner.join("port0-partner.0"), "ff01", "yes");
        let tb = partner.join("port0-partner.1");
        write_altmode(&tb, "8087", "yes");
        write_dp_group(&tb, "C [D]", "USB [source] sink", "1");
        for m in read_altmodes(&partner) {
            assert_eq!(m.dp_pin_assignment, None, "svid {:#x}", m.svid);
            assert_eq!(m.dp_configuration, None, "svid {:#x}", m.svid);
            assert_eq!(m.dp_hpd, None, "svid {:#x}", m.svid);
        }
    }

    #[test]
    fn partner_altmodes_sorted_by_numeric_index() {
        let d = reader::tempdir_lite::TmpDir::new("typec-altmodes-order");
        let partner = d.path().join("port0-partner");
        write_altmode(&partner.join("port0-partner.10"), "8087", "no");
        write_altmode(&partner.join("port0-partner.2"), "ff01", "no");
        let svids: Vec<u16> = read_altmodes(&partner).iter().map(|a| a.svid).collect();
        assert_eq!(svids, vec![0xFF01, 0x8087]);
    }
}
