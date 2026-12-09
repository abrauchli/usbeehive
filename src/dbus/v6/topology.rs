//! The Devices6 `topology` section (DBUS-V6-DESIGN-SPEC section 5,
//! topology rows): where an entry sits in the USB tree and which other
//! entries it is joined to.
//!
//! Hub depth, `parent_id` and the Type-C joins come from the snapshot's
//! [`crate::topology::Topology`] through the same accessors the CLI
//! properties use, so the CLI and the wire share one derivation. Without a
//! topology in the context those keys are absent.
//!
//! Thunderbolt entries carry `tb_route`, `tb_depth` and a `tb:` `parent_id`,
//! all derived from the route string ([`crate::topology::Topology::tb_depth`],
//! [`crate::topology::Topology::tb_parent_route`]). A Type-C port entry
//! whose host router links a `usb4_port` to it carries `via` = `tb:<route>`
//! of the router behind it ([`crate::topology::Topology::router_for_typec`],
//! stored on [`DeviceSummary::tb_route`]); without the join there is no key.
//!
//! Display entries (Phase 7) publish `via` only: the `typec:` id of the
//! Type-C port a DisplayPort alt-mode monitor hangs off, when the join is
//! known ([`crate::topology::typec_port_for_display`]).
//!
//! Every enum goes through an explicit `match` to its section 4 token
//! (tables 4.12, 4.13). An empty string (the kernel's own `unknown`
//! connect type included) publishes no key; any other unmapped kernel
//! string is the table's `unknown` row (spec section 4).

use super::{put, SectionMap};
use crate::summary::{BuildContext, DeviceSummary};
use crate::topology::Topology;

/// Build the `topology` section of `s`.
///
/// USB entries: `parent_id`, `hub_depth_raw`, `hub_depth_external`,
/// `typec_port_id`, `port_id`, `peer_port_id`, `peer_port_state`,
/// `connect_type`, and on hubs `hub_ports_total`, `hub_ports_used`,
/// `hub_power_budget_ma`, `hub_power_committed_ma`. Type-C port entries:
/// `usb_device_id`, and `via` (`tb:<route>`) when a Thunderbolt router is
/// joined to the port. Display entries joined to a Type-C port: `via` (the
/// port's id); an unjoined display has no section. Thunderbolt entries:
/// `tb_route`, `tb_depth`, and `parent_id` when the parent router is itself
/// an entry (not a host).
pub(super) fn topology(
    s: &DeviceSummary,
    ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let mut map = SectionMap::new();

    if let Some(port) = &s.typec_port {
        if let Some(dev) = ctx.topology.and_then(|t| t.usb_for_typec(port)) {
            put(&mut map, "usb_device_id", format!("usb:{}", dev.bus_port));
        }
        if let Some(route) = &s.tb_route {
            put(&mut map, "via", format!("tb:{route}"));
        }
        return Some(("topology", map));
    }

    if let Some(r) = &s.tb_router {
        put_tb_topology(&mut map, &r.route);
        return Some(("topology", map));
    }

    if let Some(display) = &s.display {
        let via = display.typec_port_id.as_ref()?;
        put(&mut map, "via", via.clone());
        return Some(("topology", map));
    }

    let dev = s.usb_device.as_ref()?;

    if let Some(topo) = ctx.topology {
        if let Some(parent) = topo.parent_id(&dev.bus_port) {
            put(&mut map, "parent_id", parent);
        }
        if let Some(depth) = topo.hub_depth(&dev.bus_port) {
            put(&mut map, "hub_depth_raw", depth.raw);
            put(&mut map, "hub_depth_external", depth.external);
        }
        if let Some(port) = topo.typec_port_for_usb(&dev.bus_port) {
            put(
                &mut map,
                "typec_port_id",
                format!("typec:{}", port.port_name),
            );
        }
    }

    if !dev.port_id.is_empty() {
        put(&mut map, "port_id", dev.port_id.clone());
    }
    if !dev.port_peer_id.is_empty() {
        put(&mut map, "peer_port_id", dev.port_peer_id.clone());
        if let Some(state) = peer_port_state_token(&dev.port_peer_state) {
            put(&mut map, "peer_port_state", state);
        }
    }
    if let Some(ct) = connect_type_token(&dev.port_connect_type) {
        put(&mut map, "connect_type", ct);
    }

    if dev.is_hub {
        if dev.max_child > 0 {
            put(&mut map, "hub_ports_total", dev.max_child);
        }
        // `0` is a real answer here: an empty hub (spec 3, rule 4).
        if let Some(used) = dev.ports_used {
            put(&mut map, "hub_ports_used", used);
        }
        if let Some(budget) = dev.hub_power_budget_ma() {
            put(&mut map, "hub_power_budget_ma", budget);
        }
        if let Some(committed) = dev.hub_power_committed_ma() {
            put(&mut map, "hub_power_committed_ma", committed);
        }
    }

    Some(("topology", map))
}

/// The Thunderbolt chain keys from a route string. Host routers are not
/// entries, so a router on a host port (depth 1) has no `parent_id`.
fn put_tb_topology(map: &mut SectionMap, route: &str) {
    put(map, "tb_route", route.to_string());
    if let Some(depth) = Topology::tb_depth(route) {
        put(map, "tb_depth", depth);
    }
    if let Some(parent) = Topology::tb_parent_route(route) {
        if Topology::tb_depth(&parent).is_some_and(|d| d >= 1) {
            put(map, "parent_id", format!("tb:{parent}"));
        }
    }
}

/// Spec table 4.12, from the kernel port `connect_type`. `None` for the
/// kernel's own `unknown` (the reader already maps it to `""`); any other
/// string outside the table is the table's `unknown` row.
pub(super) fn connect_type_token(kernel: &str) -> Option<&'static str> {
    match kernel {
        "" | "unknown" => None,
        "hotplug" => Some("hotplug"),
        "hardwired" => Some("hardwired"),
        "not used" => Some("not_used"),
        _ => Some("unknown"),
    }
}

/// Spec table 4.13, from the companion port's kernel `state`. `None` for an
/// empty string; an unmapped state is the table's `unknown` row.
pub(super) fn peer_port_state_token(kernel: &str) -> Option<&'static str> {
    match kernel {
        "not attached" => Some("not_attached"),
        "attached" => Some("attached"),
        "powered" => Some("powered"),
        "reconnecting" => Some("reconnecting"),
        "unauthenticated" => Some("unauthenticated"),
        "default" => Some("default"),
        "addressed" => Some("addressed"),
        "configured" => Some("configured"),
        "suspended" => Some("suspended"),
        "" => None,
        _ => Some("unknown"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::Topology;
    use crate::typec::{TypeCPartner, TypeCPort};
    use crate::usb::UsbDevice;
    use zbus::Variant;

    fn get<'a>(map: &'a SectionMap, key: &str) -> Option<&'a Variant<'static>> {
        map.get(key).map(|v| &**v)
    }

    fn dev(bus_port: &str) -> UsbDevice {
        UsbDevice {
            bus_port: bus_port.into(),
            ..Default::default()
        }
    }

    /// Root hub `usb1`, removable hub `1-1` with `maxchild` 4, leaf
    /// `1-1.2`, and a device `1-2` on a Type-C partner of `port0`.
    fn fixture() -> (Vec<UsbDevice>, Vec<TypeCPort>) {
        let root = UsbDevice {
            is_root_hub: true,
            is_hub: true,
            ..dev("usb1")
        };
        let leaf = UsbDevice {
            max_power_ma: 100,
            bm_attributes: 0x80,
            port_id: "1-1-port2".into(),
            ..dev("1-1.2")
        };
        let hub = UsbDevice {
            is_hub: true,
            removable: "removable".into(),
            port_connect_type: "hotplug".into(),
            port_id: "usb1-port1".into(),
            port_peer_id: "usb2-port1".into(),
            port_peer_state: "not attached".into(),
            max_child: 4,
            ports_used: Some(1),
            bm_attributes: 0x80,
            speed: 480,
            children: vec![leaf.clone()],
            ..dev("1-1")
        };
        let phone = dev("1-2");
        let port = TypeCPort {
            port_name: "port0".into(),
            partner: Some(TypeCPartner {
                usb_name: "1-2".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        (vec![root, hub, leaf, phone], vec![port])
    }

    #[test]
    fn hub_and_leaf_carry_depth_parent_ports_and_budget() {
        let (usb, ports) = fixture();
        let topo = Topology::build(&usb, &ports, &[], &[]);
        let ctx = BuildContext::with_topology(&topo);

        let hub = DeviceSummary::from_usb_device_in(&usb[1], &ctx);
        let (name, map) = topology(&hub, &ctx).unwrap();
        assert_eq!(name, "topology");
        assert_eq!(get(&map, "hub_depth_raw"), Some(&Variant::U32(0)));
        assert_eq!(get(&map, "hub_depth_external"), Some(&Variant::U32(0)));
        assert!(!map.contains_key("parent_id"), "parent is the root hub");
        assert_eq!(get(&map, "port_id"), Some(&Variant::from("usb1-port1")));
        assert_eq!(
            get(&map, "peer_port_id"),
            Some(&Variant::from("usb2-port1"))
        );
        assert_eq!(
            get(&map, "peer_port_state"),
            Some(&Variant::from("not_attached"))
        );
        assert_eq!(get(&map, "connect_type"), Some(&Variant::from("hotplug")));
        assert_eq!(get(&map, "hub_ports_total"), Some(&Variant::U32(4)));
        assert_eq!(get(&map, "hub_ports_used"), Some(&Variant::U32(1)));
        assert_eq!(get(&map, "hub_power_budget_ma"), Some(&Variant::U32(500)));
        assert_eq!(
            get(&map, "hub_power_committed_ma"),
            Some(&Variant::U32(100))
        );

        let leaf = DeviceSummary::from_usb_device_in(&usb[2], &ctx);
        let (_, map) = topology(&leaf, &ctx).unwrap();
        assert_eq!(get(&map, "hub_depth_raw"), Some(&Variant::U32(1)));
        assert_eq!(get(&map, "hub_depth_external"), Some(&Variant::U32(1)));
        assert_eq!(get(&map, "parent_id"), Some(&Variant::from("usb:1-1")));
        for key in [
            "hub_ports_total",
            "hub_ports_used",
            "hub_power_budget_ma",
            "hub_power_committed_ma",
            "peer_port_id",
            "peer_port_state",
            "connect_type",
            "typec_port_id",
        ] {
            assert!(!map.contains_key(key), "{key} must be absent on the leaf");
        }
    }

    #[test]
    fn typec_join_both_directions() {
        let (usb, ports) = fixture();
        let topo = Topology::build(&usb, &ports, &[], &[]);
        let ctx = BuildContext::with_topology(&topo);

        let phone = DeviceSummary::from_usb_device_in(&usb[3], &ctx);
        let (_, map) = topology(&phone, &ctx).unwrap();
        assert_eq!(
            get(&map, "typec_port_id"),
            Some(&Variant::from("typec:port0"))
        );

        let port = DeviceSummary::from_typec_port(&ports[0], None, None, None);
        let (_, map) = topology(&port, &ctx).unwrap();
        assert_eq!(get(&map, "usb_device_id"), Some(&Variant::from("usb:1-2")));
        assert_eq!(map.len(), 1, "{map:?}");
    }

    #[test]
    fn typec_port_joined_to_a_router_carries_via() {
        use crate::thunderbolt::{ThunderboltRouter, Usb4Port};
        let (usb, ports) = fixture();
        let tb = [
            ThunderboltRouter {
                route: "0-0".into(),
                is_host: true,
                generation: 4,
                usb4_ports: vec![Usb4Port {
                    adapter: 1,
                    connector: Some("port0".into()),
                }],
                ..Default::default()
            },
            ThunderboltRouter {
                route: "0-1".into(),
                generation: 3,
                ..Default::default()
            },
        ];
        let topo = Topology::build(&usb, &ports, &[], &tb);
        let ctx = BuildContext::with_topology(&topo);
        let port = DeviceSummary::from_typec_port_in(&ports[0], None, None, None, &ctx);
        let (_, map) = topology(&port, &ctx).unwrap();
        assert_eq!(get(&map, "via"), Some(&Variant::from("tb:0-1")));

        // Without the usb4_port link: no key.
        let topo = Topology::build(&usb, &ports, &[], &tb[1..]);
        let ctx = BuildContext::with_topology(&topo);
        let port = DeviceSummary::from_typec_port_in(&ports[0], None, None, None, &ctx);
        let (_, map) = topology(&port, &ctx).unwrap();
        assert!(!map.contains_key("via"));
    }

    #[test]
    fn without_a_topology_the_context_keys_are_absent() {
        let (usb, ports) = fixture();
        let ctx = BuildContext::default();
        let leaf = DeviceSummary::from_usb_device(&usb[2]);
        let (_, map) = topology(&leaf, &ctx).unwrap();
        for key in [
            "parent_id",
            "hub_depth_raw",
            "hub_depth_external",
            "typec_port_id",
        ] {
            assert!(!map.contains_key(key), "{key} must be absent");
        }
        assert_eq!(get(&map, "port_id"), Some(&Variant::from("1-1-port2")));

        let port = DeviceSummary::from_typec_port(&ports[0], None, None, None);
        let (_, map) = topology(&port, &ctx).unwrap();
        assert!(map.is_empty());
    }

    #[test]
    fn tokens_follow_tables_4_12_and_4_13() {
        assert_eq!(connect_type_token("hotplug"), Some("hotplug"));
        assert_eq!(connect_type_token("hardwired"), Some("hardwired"));
        assert_eq!(connect_type_token("not used"), Some("not_used"));
        assert_eq!(connect_type_token("unknown"), None);
        assert_eq!(connect_type_token(""), None);
        assert_eq!(connect_type_token("wireless"), Some("unknown"));

        assert_eq!(peer_port_state_token("not attached"), Some("not_attached"));
        assert_eq!(peer_port_state_token("configured"), Some("configured"));
        assert_eq!(peer_port_state_token("suspended"), Some("suspended"));
        assert_eq!(peer_port_state_token(""), None);
        assert_eq!(peer_port_state_token("error"), Some("unknown"));
    }
}
