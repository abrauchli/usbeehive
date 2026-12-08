//! Thunderbolt / USB4 router enumeration from `/sys/bus/thunderbolt/devices/`.

use std::path::{Path, PathBuf};

use crate::thunderbolt::{parse_tb_lane_speed_mbps, ThunderboltRouter};

use super::reader::{self, Sysfs};

/// Router attributes that identify one unit or hold a secret: `key` is the
/// secure-connect key, `unique_id` the stable unit id, `boot_acl` a list of
/// `unique_id`s. They are never read into `raw_attributes` and never copied
/// by `--capture-sysfs` (one list for both).
pub(crate) const PRIVATE_ATTRS: &[&str] = &["unique_id", "key", "boot_acl"];

impl Sysfs {
    /// Walk this sysfs root's Thunderbolt devices directory and return every
    /// router (host adapters and connected devices). Empty `Vec` when the
    /// subsystem isn't loaded.
    pub fn thunderbolt_routers(&self) -> Vec<ThunderboltRouter> {
        enumerate_in(&self.thunderbolt_dir())
    }
}

fn from_sysfs(path: &Path, name: &str) -> Option<ThunderboltRouter> {
    // Route format: `<domain>-<segment>[-<segment>...]`. Strip any non-router
    // entries first (the bus directory exposes service nodes too — they
    // don't carry a `generation` attribute).
    let (domain_str, _rest) = name.split_once('-')?;
    let domain: u32 = domain_str.parse().ok()?;
    let generation = reader::read_int(path.join("generation")).map(|v| v.clamp(0, 255) as u8)?;
    if generation == 0 {
        return None;
    }

    // Host adapter route always terminates in `-0` (`0-0`, `1-0`, …).
    let is_host = name.rsplit('-').next() == Some("0");

    let vendor_id = reader::read_hex(path.join("vendor"))
        .map(|v| (v & 0xFFFF) as u16)
        .unwrap_or(0);
    let device_id = reader::read_hex(path.join("device"))
        .map(|v| (v & 0xFFFF) as u16)
        .unwrap_or(0);

    Some(ThunderboltRouter {
        sysfs_path: path.to_path_buf(),
        route: name.to_string(),
        domain,
        is_host,
        generation,
        vendor_id,
        device_id,
        vendor_name: reader::read_attr(path.join("vendor_name")).unwrap_or_default(),
        device_name: reader::read_attr(path.join("device_name")).unwrap_or_default(),
        unique_id: reader::read_attr(path.join("unique_id")).unwrap_or_default(),
        // PRIVATE_ATTRS are skipped before reading: `key` is never opened.
        raw_attributes: reader::read_all_attrs_except(path, PRIVATE_ATTRS),
        rx_lane_speed_mbps: read_lane_speed(path, "rx_speed"),
        tx_lane_speed_mbps: read_lane_speed(path, "tx_speed"),
        rx_lanes: read_lanes(path, "rx_lanes"),
        tx_lanes: read_lanes(path, "tx_lanes"),
        authorized: reader::read_int(path.join("authorized")).map(|v| v != 0),
        // Presence only: the key content is never read.
        key_present: reader::path_exists(path.join("key")),
        xdomain: false,
    })
}

/// Per-lane Mbps from `rx_speed` / `tx_speed`; `None` when absent or garbled.
fn read_lane_speed(path: &Path, attr: &str) -> Option<u32> {
    reader::read_attr(path.join(attr)).and_then(|s| parse_tb_lane_speed_mbps(&s))
}

/// Lane count from `rx_lanes` / `tx_lanes`, kept only when 1..=255.
fn read_lanes(path: &Path, attr: &str) -> Option<u32> {
    reader::read_int(path.join(attr))
        .filter(|v| (1..=255).contains(v))
        .map(|v| v as u32)
}

pub(crate) fn enumerate_in(base: &Path) -> Vec<ThunderboltRouter> {
    if !reader::path_exists(base) {
        return Vec::new();
    }
    let mut entries: Vec<(PathBuf, String)> = reader::subdirs(base)
        .into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            // Skip subsystem links (`domain0`, etc.) and anything that
            // doesn't look like a route string.
            if !name.contains('-') {
                return None;
            }
            Some((p, name))
        })
        .collect();
    entries.sort_by(|a, b| a.1.cmp(&b.1));
    entries
        .iter()
        .filter_map(|(p, n)| from_sysfs(p, n))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;

    fn write_file(p: &Path, s: &str) {
        let mut f = fs::File::create(p).unwrap();
        f.write_all(s.as_bytes()).unwrap();
    }

    fn write_router(base: &Path, route: &str, generation: u8, extras: &[(&str, &str)]) {
        let dir = base.join(route);
        fs::create_dir_all(&dir).unwrap();
        write_file(&dir.join("generation"), &generation.to_string());
        for (k, v) in extras {
            write_file(&dir.join(k), v);
        }
    }

    #[test]
    fn missing_thunderbolt_dir_returns_empty() {
        assert!(enumerate_in(Path::new("/no/such/usbeehive/path")).is_empty());
    }

    #[test]
    fn enumerates_host_and_device_routers() {
        let d = super::super::reader::tempdir_lite::TmpDir::new("tb-enum");
        write_router(
            d.path(),
            "0-0",
            4,
            &[("vendor_name", "Intel"), ("device_name", "Maple Ridge")],
        );
        write_router(
            d.path(),
            "0-1",
            4,
            &[("vendor_name", "OWC"), ("unique_id", "abcd")],
        );
        write_router(d.path(), "0-1-1", 3, &[]);
        // Subsystem link without a generation file → ignored.
        fs::create_dir_all(d.path().join("domain0")).unwrap();

        let routers = enumerate_in(d.path());
        assert_eq!(routers.len(), 3);

        let host = routers.iter().find(|r| r.route == "0-0").unwrap();
        assert!(host.is_host);
        assert_eq!(host.generation, 4);
        assert_eq!(host.vendor_name, "Intel");

        let dev = routers.iter().find(|r| r.route == "0-1").unwrap();
        assert!(!dev.is_host);
        assert_eq!(dev.unique_id, "abcd");

        let nested = routers.iter().find(|r| r.route == "0-1-1").unwrap();
        assert!(!nested.is_host);
        assert_eq!(nested.generation, 3);
    }

    #[test]
    fn key_content_is_never_in_raw_attributes() {
        let d = super::super::reader::tempdir_lite::TmpDir::new("tb-key");
        write_router(
            d.path(),
            "0-1",
            3,
            &[
                ("key", "SECRET-KEY"),
                ("unique_id", "SERIAL"),
                ("boot_acl", "SERIAL,,"),
                ("vendor_name", "Example"),
            ],
        );
        let routers = enumerate_in(d.path());
        let r = &routers[0];
        for private in PRIVATE_ATTRS {
            assert!(!r.raw_attributes.contains_key(*private), "{private}");
        }
        assert!(r.raw_attributes.values().all(|v| !v.contains("SECRET")));
        assert!(r.key_present);
        assert_eq!(
            r.raw_attributes.get("vendor_name").map(String::as_str),
            Some("Example")
        );
    }

    #[test]
    fn reads_lanes_speed_and_authorized() {
        let d = super::super::reader::tempdir_lite::TmpDir::new("tb-link");
        write_router(
            d.path(),
            "0-1",
            3,
            &[
                ("rx_speed", "20.0 Gb/s\n"),
                ("tx_speed", "20.0 Gb/s\n"),
                ("rx_lanes", "2\n"),
                ("tx_lanes", "2\n"),
                ("authorized", "0\n"),
            ],
        );
        write_router(
            d.path(),
            "0-3",
            3,
            &[("rx_speed", "fast"), ("rx_lanes", "0"), ("tx_lanes", "999")],
        );
        let routers = enumerate_in(d.path());
        let a = routers.iter().find(|r| r.route == "0-1").unwrap();
        assert_eq!(a.rx_lane_speed_mbps, Some(20_000));
        assert_eq!(a.tx_lane_speed_mbps, Some(20_000));
        assert_eq!((a.rx_lanes, a.tx_lanes), (Some(2), Some(2)));
        assert_eq!(a.authorized, Some(false));
        assert!(!a.key_present);
        assert_eq!(a.link_mbps(), Some(40_000));
        let b = routers.iter().find(|r| r.route == "0-3").unwrap();
        assert_eq!(b.rx_lane_speed_mbps, None);
        assert_eq!((b.rx_lanes, b.tx_lanes), (None, None));
        // Absent `authorized` is not `false`.
        assert_eq!(b.authorized, None);
    }

    #[test]
    fn routers_without_generation_are_skipped() {
        let d = super::super::reader::tempdir_lite::TmpDir::new("tb-no-gen");
        fs::create_dir_all(d.path().join("0-0")).unwrap();
        // No `generation` file written.
        let routers = enumerate_in(d.path());
        assert!(routers.is_empty());
    }
}
