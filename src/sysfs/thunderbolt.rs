//! Thunderbolt / USB4 router enumeration from `/sys/bus/thunderbolt/devices/`.

use std::path::{Path, PathBuf};

use crate::thunderbolt::{parse_tb_lane_speed_mbps, ThunderboltRouter, Usb4Port};
use crate::topology::parse_tb_route;

use super::reader::{self, Sysfs};

/// Router attributes that identify one unit or hold a secret: `key` is the
/// secure-connect key, `unique_id` the stable unit id, `boot_acl` a list of
/// `unique_id`s. They are never read into `raw_attributes` and never copied
/// by `--capture-sysfs` (one list for both).
pub(crate) const PRIVATE_ATTRS: &[&str] = &["unique_id", "key", "boot_acl"];

impl Sysfs {
    /// Walk this sysfs root's Thunderbolt devices directory and return every
    /// router (host adapters and connected devices) and XDomain peer
    /// (`xdomain` set). XDomain services and retimers are skipped. Empty
    /// `Vec` when the subsystem isn't loaded.
    pub fn thunderbolt_routers(&self) -> Vec<ThunderboltRouter> {
        enumerate_in(&self.thunderbolt_dir())
    }
}

/// `uevent` line naming an XDomain (host-to-host) peer.
const XDOMAIN_DEVTYPE: &str = "DEVTYPE=thunderbolt_xdomain";

fn from_sysfs(path: &Path, name: &str) -> Option<ThunderboltRouter> {
    // Name grammar first: `<domain>-<hex route>` (kernel `"%u-%llx"`). It
    // rejects XDomain services (`0-1.1`) and retimers (`0-0:1.1`), which
    // share the bus directory.
    let (domain, hops) = parse_tb_route(name)?;

    // A router has a non-zero `generation`. Without one, keep the entry
    // (with `xdomain: true`) only when it is an XDomain peer: `maxhopid`
    // exists, or its `uevent` names the xdomain device type. Anything else
    // is skipped.
    let generation = reader::read_int(path.join("generation"))
        .map(|v| v.clamp(0, 255) as u8)
        .unwrap_or(0);
    let xdomain = generation == 0 && is_xdomain_peer(path);
    if generation == 0 && !xdomain {
        return None;
    }

    // Host adapter: route 0 (`0-0`, `1-0`, …). A peer is never a host.
    let is_host = hops == 0 && !xdomain;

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
        xdomain,
        usb4_ports: read_usb4_ports(path),
    })
}

/// The `usb4_port<N>` children of a router, in adapter order. `connector`
/// is read with [`reader::resolve_link`] only: the basename of the link
/// text, never followed (T-05-10).
fn read_usb4_ports(path: &Path) -> Vec<Usb4Port> {
    let mut ports: Vec<Usb4Port> = reader::subdirs(path)
        .into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_str()?;
            let n = name.strip_prefix("usb4_port")?;
            if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            Some(Usb4Port {
                adapter: n.parse().ok()?,
                connector: reader::resolve_link(p.join("connector")),
            })
        })
        .collect();
    ports.sort_by_key(|u| u.adapter);
    ports
}

/// `true` when the generation-less entry at `path` is an XDomain peer.
pub(super) fn is_xdomain_peer(path: &Path) -> bool {
    reader::path_exists(path.join("maxhopid"))
        || reader::read_attr(path.join("uevent"))
            .is_some_and(|u| u.lines().any(|l| l.trim() == XDOMAIN_DEVTYPE))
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
        write_router(d.path(), "0-301", 3, &[]);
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

        let nested = routers.iter().find(|r| r.route == "0-301").unwrap();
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

    /// An XDomain peer dir: no `generation`, the given extra attributes.
    fn write_peer(base: &Path, name: &str, extras: &[(&str, &str)]) {
        let dir = base.join(name);
        fs::create_dir_all(&dir).unwrap();
        for (k, v) in extras {
            write_file(&dir.join(k), v);
        }
    }

    #[test]
    fn xdomain_peers_are_kept() {
        let d = super::super::reader::tempdir_lite::TmpDir::new("tb-xd");
        write_router(d.path(), "0-0", 4, &[]);
        write_peer(
            d.path(),
            "0-1",
            &[
                ("maxhopid", "15"),
                ("device_name", "Other Laptop"),
                ("rx_speed", "20.0 Gb/s"),
                ("rx_lanes", "2"),
            ],
        );
        let routers = enumerate_in(d.path());
        assert_eq!(routers.len(), 2);
        let peer = routers.iter().find(|r| r.route == "0-1").unwrap();
        assert!(peer.xdomain);
        assert!(!peer.is_host);
        assert_eq!(peer.generation, 0);
        assert_eq!(peer.domain, 0);
        assert_eq!(peer.device_name, "Other Laptop");
        assert_eq!(peer.link_mbps(), Some(40_000));
        assert_eq!(peer.authorized, None);
        let host = routers.iter().find(|r| r.route == "0-0").unwrap();
        assert!(!host.xdomain);
    }

    #[test]
    fn xdomain_detected_from_uevent_devtype() {
        let d = super::super::reader::tempdir_lite::TmpDir::new("tb-xd-uevent");
        write_peer(
            d.path(),
            "1-3",
            &[(
                "uevent",
                "DEVTYPE=thunderbolt_xdomain\nDRIVER=thunderbolt-net\n",
            )],
        );
        // A DEVTYPE that only starts with the xdomain token does not count.
        write_peer(
            d.path(),
            "1-5",
            &[("uevent", "DEVTYPE=thunderbolt_xdomain_service\n")],
        );
        let routers = enumerate_in(d.path());
        assert_eq!(routers.len(), 1);
        assert_eq!(routers[0].route, "1-3");
        assert_eq!(routers[0].domain, 1);
        assert!(routers[0].xdomain);
    }

    #[test]
    fn services_and_retimers_are_skipped() {
        let d = super::super::reader::tempdir_lite::TmpDir::new("tb-svc");
        write_router(d.path(), "0-0", 4, &[]);
        write_peer(d.path(), "0-1.1", &[("maxhopid", "15"), ("key", "x")]);
        write_peer(
            d.path(),
            "0-0:1.1",
            &[("maxhopid", "15"), ("vendor", "0x8087")],
        );
        write_router(d.path(), "0-0:1.1x", 4, &[]);
        write_peer(d.path(), "domain0", &[("maxhopid", "15")]);
        let routes: Vec<_> = enumerate_in(d.path())
            .into_iter()
            .map(|r| r.route)
            .collect();
        assert_eq!(routes, ["0-0"]);
    }

    #[test]
    fn usb4_port_connector_names_the_typec_port() {
        let d = super::super::reader::tempdir_lite::TmpDir::new("tb-usb4-port");
        let host = d.path().join("0-0");
        write_router(d.path(), "0-0", 4, &[]);
        let p1 = host.join("usb4_port1");
        fs::create_dir_all(&p1).unwrap();
        std::os::unix::fs::symlink("../../../../../class/typec/port0", p1.join("connector"))
            .unwrap();
        // A port without a connector link, and dirs that are not usb4 ports.
        fs::create_dir_all(host.join("usb4_port3")).unwrap();
        fs::create_dir_all(host.join("usb4_portx")).unwrap();
        fs::create_dir_all(host.join("usb4_port")).unwrap();
        fs::create_dir_all(host.join("power")).unwrap();
        let routers = enumerate_in(d.path());
        assert_eq!(
            routers[0].usb4_ports,
            [
                Usb4Port {
                    adapter: 1,
                    connector: Some("port0".into()),
                },
                Usb4Port {
                    adapter: 3,
                    connector: None,
                },
            ]
        );
        // The usb4_port dirs never land in raw_attributes.
        assert!(routers[0]
            .raw_attributes
            .keys()
            .all(|k| !k.contains("usb4")));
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
