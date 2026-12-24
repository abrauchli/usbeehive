//! Pure topology index over one snapshot's raw device lists.
//!
//! [`Topology`] is built once per refresh from the flat lists a backend
//! collected ([`UsbDevice`], [`TypeCPort`], [`PowerDeliveryPort`],
//! [`ThunderboltRouter`]) and answers the relational questions the summary
//! builders need: who is a device's parent hub, how many hubs sit above it,
//! which root hub it hangs off. It does no I/O and owns no data: every
//! accessor borrows from the slices handed to [`Topology::build`].
//!
//! Summaries are built in two passes: first the backend collects the raw
//! structs and builds one `Topology`, then every summary is built from the
//! raw struct plus a [`crate::summary::BuildContext`] that points at it. No
//! summary constructor reads sysfs.
//!
//! # Facts, not culprits
//!
//! Some joins come from firmware rather than from the kernel's own device
//! tree: the USB `port/peer` companion link (`port_peer_id`) and, later,
//! ACPI `_PLD` connector locations. Firmware tables are routinely wrong, so
//! such a join only ever attaches a fact to a device. It never, on its own,
//! names the culprit of a verdict. Culprit rules use the kernel's
//! `parent_bus_port` chain and the device's own descriptors (BOS) instead.
//!
//! Later phases append their accessors under a section header of their own
//! instead of adding new types.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use crate::display::DisplayJoin;
use crate::power::PowerDeliveryPort;
use crate::thunderbolt::ThunderboltRouter;
use crate::typec::TypeCPort;
use crate::usb::UsbDevice;

/// Hub depth of one USB device.
///
/// Both counts exclude the root hub. A device plugged straight into a root
/// port has `raw == 0` and `external == 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HubDepth {
    /// Number of hubs between this device and its root hub.
    pub raw: u32,
    /// Hubs counted in `raw` that are not built into the host.
    ///
    /// Walking from the root down, a hub counts as host-internal only while
    /// it and every hub above it are `removable == "fixed"` or have a
    /// `port_connect_type` of `hardwired`. The first hub that is removable,
    /// hotplug or of unknown mounting, and every hub below it, counts as
    /// external. A hub built into a dock is fixed relative to the dock,
    /// which is why the rule is a prefix and not a per-hub test.
    pub external: u32,
}

/// Read-only index over one snapshot's raw device lists. See the module
/// docs.
#[derive(Debug, Clone)]
pub struct Topology<'a> {
    usb_by_id: BTreeMap<&'a str, &'a UsbDevice>,
    ports: &'a [TypeCPort],
    pd: &'a [PowerDeliveryPort],
    tb: &'a [ThunderboltRouter],
}

/// `true` for a kernel root-hub name: `usb` followed by one or more digits.
fn is_root_hub_name(name: &str) -> bool {
    name.strip_prefix("usb")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The bus and port numbers of a `bus_port` name, so that names compare as
/// numbers: `2-9` before `2-10`, bus 9 before bus 10. A number that does not
/// fit sorts last.
fn bus_port_key(bus_port: &str) -> Vec<u32> {
    bus_port
        .split(['-', '.'])
        .map(|n| n.parse().unwrap_or(u32::MAX))
        .collect()
}

/// `true` when a hub is built into whatever its parent is: the kernel marks
/// it `fixed`, or its port is `hardwired`.
fn is_fixed_hub(hub: &UsbDevice) -> bool {
    hub.removable == "fixed" || hub.port_connect_type == "hardwired"
}

impl<'a> Topology<'a> {
    /// Index one snapshot. `usb` is the flat device list (every device once,
    /// root hubs included), not the `children` tree.
    ///
    /// When two devices share a `bus_port`, the first one wins.
    pub fn build(
        usb: &'a [UsbDevice],
        ports: &'a [TypeCPort],
        pd: &'a [PowerDeliveryPort],
        tb: &'a [ThunderboltRouter],
    ) -> Self {
        let mut usb_by_id = BTreeMap::new();
        for d in usb {
            usb_by_id.entry(d.bus_port.as_str()).or_insert(d);
        }
        Topology {
            usb_by_id,
            ports,
            pd,
            tb,
        }
    }

    // USB tree

    /// The USB device with this `bus_port`, if enumerated.
    pub fn usb(&self, bus_port: &str) -> Option<&'a UsbDevice> {
        self.usb_by_id.get(bus_port).copied()
    }

    /// Every indexed USB device, root hubs included, in `bus_port` order.
    pub fn usb_devices(&self) -> impl Iterator<Item = &'a UsbDevice> + '_ {
        self.usb_by_id.values().copied()
    }

    /// The non-root hubs above `bus_port`, ordered from the root side down
    /// (the hub on the root port first, the device's own parent last).
    ///
    /// Empty for a device on a root port. A parent named `usb<N>` ends the
    /// chain whether or not that root hub is enumerated. `None` for a root
    /// hub, for a device not in the index, and when any other parent is
    /// missing from the index (an orphan), because the depth is then
    /// unknown.
    ///
    /// The walk follows `parent_bus_port`: every step either drops the part
    /// after the last `.` or reaches a `usb<bus>` name, which has no parent,
    /// so a crafted name cannot make it loop. (A step can lengthen the name:
    /// `1-1` becomes `usb1`.)
    pub fn hub_chain(&self, bus_port: &str) -> Option<Vec<&'a UsbDevice>> {
        let dev = self.usb(bus_port)?;
        if dev.is_root_hub || is_root_hub_name(&dev.bus_port) {
            return None;
        }
        let mut chain = Vec::new();
        let mut parent = dev.parent_bus_port()?;
        loop {
            if is_root_hub_name(&parent) {
                break;
            }
            let hub = self.usb(&parent)?;
            if hub.is_root_hub {
                break;
            }
            chain.push(hub);
            parent = hub.parent_bus_port()?;
        }
        chain.reverse();
        Some(chain)
    }

    /// The root hub (`usb<N>`) of the bus `bus_port` is on, when that root
    /// hub is enumerated. A root hub returns itself.
    pub fn root_hub(&self, bus_port: &str) -> Option<&'a UsbDevice> {
        if is_root_hub_name(bus_port) {
            return self.usb(bus_port);
        }
        let (bus, _) = bus_port.split_once('-')?;
        if bus.is_empty() || !bus.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        self.usb(&format!("usb{bus}"))
    }

    /// Raw and external hub depth of `bus_port`. `None` wherever
    /// [`Self::hub_chain`] is `None` (root hubs, unknown devices, orphans).
    pub fn hub_depth(&self, bus_port: &str) -> Option<HubDepth> {
        let chain = self.hub_chain(bus_port)?;
        let internal = chain.iter().take_while(|h| is_fixed_hub(h)).count();
        let raw = chain.len() as u32;
        Some(HubDepth {
            raw,
            external: raw - internal as u32,
        })
    }

    /// Summary id (`usb:<bus_port>`) of the non-root hub `bus_port` hangs
    /// off. `None` under a root hub, for a root hub, and when the parent is
    /// not enumerated.
    pub fn parent_id(&self, bus_port: &str) -> Option<String> {
        let dev = self.usb(bus_port)?;
        let parent = dev.parent_bus_port()?;
        if is_root_hub_name(&parent) {
            return None;
        }
        let hub = self.usb(&parent)?;
        if hub.is_root_hub {
            return None;
        }
        Some(format!("usb:{}", hub.bus_port))
    }

    // Type-C, PD and USB joins

    /// The USB-PD port that belongs to `port`.
    ///
    /// Pairing precedence:
    ///   1. The partner's `usb_power_delivery` symlink — the kernel's
    ///      canonical linkage; real `pdN` nodes carry no `parent_port*`
    ///      attribute, so this is the only signal on live hardware.
    ///   2. `parent_port_number` — the fixture convention; -1 ("not
    ///      linked") never matches a real port number.
    ///
    /// There is no fallback for a node that neither rule pairs, not even
    /// with one port and one node: UCSI kernels also register a node for the
    /// port's own capabilities, and the kernel always links a partner's
    /// node. Pairing an unlinked one would show what this machine offers as
    /// a charger.
    pub fn pd_for_typec(&self, port: &TypeCPort) -> Option<&'a PowerDeliveryPort> {
        let pd = self.pd;
        pd.iter()
            .find(|p| {
                port.partner
                    .as_ref()
                    .is_some_and(|pa| !pa.pd_name.is_empty() && pa.pd_name == p.name)
            })
            .or_else(|| {
                pd.iter()
                    .find(|p| p.parent_port_number >= 0 && p.parent_port_number == port.port_number)
            })
    }

    /// The USB device enumerated through `port`'s partner: the one that
    /// carries the port's data link.
    ///
    /// Resolved via the partner's USB child directories (e.g. `2-2`) — the
    /// kernel's canonical port↔USB-device linkage, same shape as the
    /// `usb_power_delivery` symlink pairing. A USB 3 hub or dock has two of
    /// them, its USB 2 half and its SuperSpeed half, so the fastest
    /// enumerated one counts; at equal speed the lower bus and port does.
    /// Chargers enumerate no USB device and give `None`.
    pub fn usb_for_typec(&self, port: &TypeCPort) -> Option<&'a UsbDevice> {
        let partner = port.partner.as_ref()?;
        partner
            .usb_names
            .iter()
            .chain([&partner.usb_name])
            .filter(|name| !name.is_empty())
            .filter_map(|name| self.usb(name))
            .max_by_key(|d| (d.speed, Reverse(bus_port_key(&d.bus_port))))
    }

    /// The Type-C port whose partner enumerated as the USB device
    /// `bus_port`: the reverse of [`Self::usb_for_typec`]. `None` for a
    /// device that is not directly behind a Type-C partner (most devices,
    /// and everything behind a hub on the partner), and for the slower half
    /// of a dock whose SuperSpeed half is up.
    pub fn typec_port_for_usb(&self, bus_port: &str) -> Option<&'a TypeCPort> {
        if bus_port.is_empty() {
            return None;
        }
        self.ports.iter().find(|p| {
            self.usb_for_typec(p)
                .is_some_and(|d| d.bus_port == bus_port)
        })
    }

    /// `true` when a USB4 host and a USB4 device router are both present.
    /// The system-wide signal; [`Self::usb4_active`] answers for one port.
    pub fn system_has_usb4_link(&self) -> bool {
        crate::thunderbolt::system_has_usb4_link(self.tb)
    }

    // Companion root hub

    /// The root hub of the companion bus of `bus_port`'s port: an xHCI
    /// controller exposes its USB 2 and SuperSpeed halves as two root hubs,
    /// and a device's port `peer` (`port_peer_id`, e.g. `"usb2-port1"` or
    /// `"2-1-port3"`) names the port on the other half. `None` when the
    /// device has no peer, the peer name has no `-port<N>` suffix, or that
    /// bus's root hub is not enumerated.
    ///
    /// The peer is a firmware join: it only widens the host's known
    /// ceiling (Pitfall 5) and never names a culprit on its own.
    pub fn companion_root_hub(&self, bus_port: &str) -> Option<&'a UsbDevice> {
        let dev = self.usb(bus_port)?;
        let (owner, n) = dev.port_peer_id.rsplit_once("-port")?;
        if owner.is_empty() || n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        self.root_hub(owner)
    }

    // Thunderbolt route tree

    /// Route of the router one hop closer to the host than `route`
    /// (`"0-301"` -> `"0-1"`, `"0-1"` -> `"0-0"`), or `None` for a host
    /// router (`"<domain>-0"`) and for a name that is not
    /// `<domain>-<hex route>`.
    ///
    /// \[ASSUMED: kernel route encoding\] The route is a hex number with one
    /// byte per hop, the hop nearest the host in the lowest byte, so the
    /// parent drops the highest non-zero byte.
    pub fn tb_parent_route(route: &str) -> Option<String> {
        let (domain, hops) = parse_tb_route(route)?;
        let depth = route_depth(hops);
        if depth == 0 {
            return None;
        }
        let parent = hops & ((1u64 << (8 * (depth - 1))) - 1);
        Some(format!("{domain}-{parent:x}"))
    }

    /// Hops between the host router and `route`: `0` for the host
    /// (`"0-0"`), `1` for a router on a host port (`"0-1"`), `2` for one
    /// behind it (`"0-301"`). `None` for an unparseable name. Same encoding
    /// as [`Self::tb_parent_route`].
    pub fn tb_depth(route: &str) -> Option<u32> {
        parse_tb_route(route).map(|(_, hops)| route_depth(hops))
    }

    // Thunderbolt joins

    /// The router (or XDomain peer) on the far end of Type-C `port`: the
    /// non-host entry at depth 1 behind the host adapter whose
    /// `usb4_port<N>/connector` names `port` (D-07). `None` when no host
    /// router links a `usb4_port` to the port, or nothing is attached there.
    ///
    /// Two independent joins (Pitfall 4): the host router's `usb4_portN`
    /// gives the adapter N, and the depth-1 router whose route low byte is N
    /// sits behind it. \[ASSUMED: a route byte is the downstream adapter
    /// number of that hop, and `connector` names the Type-C port; hardware
    /// UAT pending.\]
    pub fn router_for_typec(&self, port: &TypeCPort) -> Option<&'a ThunderboltRouter> {
        if port.port_name.is_empty() {
            return None;
        }
        self.tb.iter().filter(|h| h.is_host).find_map(|host| {
            let adapter = host
                .usb4_ports
                .iter()
                .find(|u| u.connector.as_deref() == Some(port.port_name.as_str()))?
                .adapter;
            self.tb.iter().find(|r| {
                !r.is_host
                    && r.domain == host.domain
                    && parse_tb_route(&r.route).is_some_and(|(_, hops)| {
                        route_depth(hops) == 1 && hops == u64::from(adapter)
                    })
            })
        })
    }

    /// Whether the link of `port` runs USB4. `None` when nothing is attached
    /// there and when it cannot be told.
    ///
    /// A USB4 link needs a USB4 router on both ends: a generation 3 host
    /// cannot drive one, and a generation 3 dock on a USB4 host links as
    /// Thunderbolt 3. Without such a pair on the system the answer is a
    /// certain `false`. With one, the kernel's `usb4_port<N>/connector` links
    /// say which port carries it ([`Self::router_for_typec`]). When the kernel
    /// links some ports but not the one with the USB4 router, a port without
    /// a link of its own may carry it and is unknown; a linked port stays a
    /// certain `false`. A kernel that publishes no such link leaves only a
    /// count: the one port with a partner carries it, and with several it is
    /// unknown.
    pub fn usb4_active(&self, port: &TypeCPort) -> Option<bool> {
        port.partner.as_ref()?;
        if !self.system_has_usb4_link() {
            return Some(false);
        }
        let linked: Vec<&str> = self
            .tb
            .iter()
            .filter(|r| r.is_host)
            .flat_map(|h| &h.usb4_ports)
            .filter_map(|u| u.connector.as_deref())
            .collect();
        if !linked.is_empty() {
            let runs_usb4 = |r: &ThunderboltRouter| {
                r.supports_usb4()
                    && self
                        .tb_routers_in(r.domain)
                        .any(|h| h.is_host && h.supports_usb4())
            };
            if let Some(router) = self.router_for_typec(port) {
                return Some(runs_usb4(router));
            }
            // Nothing sits behind the adapter of a linked port.
            if linked.contains(&port.port_name.as_str()) {
                return Some(false);
            }
            let unplaced = self.tb.iter().any(|r| {
                Self::tb_depth(&r.route) == Some(1)
                    && runs_usb4(r)
                    && self.typec_port_for_router(&r.route).is_none()
            });
            return (!unplaced).then_some(false);
        }
        let attached = self.ports.iter().filter(|p| p.partner.is_some()).count();
        (attached == 1).then_some(true)
    }

    /// The Type-C port a depth-1 router (`"0-1"`) is attached through: the
    /// reverse of [`Self::router_for_typec`]. `None` for any other depth, a
    /// name that is not a route, and when the host router of its domain has
    /// no `usb4_port` with a `connector` for its adapter.
    pub fn typec_port_for_router(&self, route: &str) -> Option<&'a TypeCPort> {
        let (domain, hops) = parse_tb_route(route)?;
        if route_depth(hops) != 1 {
            return None;
        }
        let name = self
            .tb
            .iter()
            .filter(|h| h.is_host && h.domain == domain)
            .flat_map(|h| h.usb4_ports.iter())
            .find(|u| u64::from(u.adapter) == hops)?
            .connector
            .as_deref()?;
        self.ports.iter().find(|p| p.port_name == name)
    }

    /// The routers of `domain`, host and XDomain peers included.
    pub fn tb_routers_in(&self, domain: u32) -> impl Iterator<Item = &'a ThunderboltRouter> + '_ {
        self.tb.iter().filter(move |r| r.domain == domain)
    }

    // DRM joins
    //
    // The DRM connector join (a DisplayPort connector to the Type-C port
    // carrying it) is the free function `typec_port_for_display` in the
    // "Display joins" section below: display summaries are built outside
    // `build_summaries` (D-09), so the join takes the connector list itself.
}

/// Split a Thunderbolt router name `<domain>-<hex route>` into its domain
/// and route. Checked parsing only: anything else gives `None`, which keeps
/// XDomain services (`0-1.1`) and retimers (`0-0:1.1`) out.
pub(crate) fn parse_tb_route(name: &str) -> Option<(u32, u64)> {
    let (domain, route) = name.split_once('-')?;
    if domain.is_empty()
        || !domain.bytes().all(|b| b.is_ascii_digit())
        || route.is_empty()
        || route.len() > 16
        || !route.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some((domain.parse().ok()?, u64::from_str_radix(route, 16).ok()?))
}

/// Number of hops in a route: bytes up to the highest non-zero one.
fn route_depth(hops: u64) -> u32 {
    (64 - hops.leading_zeros()).div_ceil(8)
}

// ---------------------------------------------------------------------
// Display joins (Phase 7, DISP-02)
// ---------------------------------------------------------------------

/// The Type-C port an external monitor hangs off, when that is known
/// (D-10, D-10a).
///
/// 1. The kernel's `typec_connector` link in the connector directory
///    ([`crate::display::DrmConnector::typec_link`]) names the port; `None` when no port of
///    that name exists.
/// 2. Without a link on `connector`, a link on any other connector in `all`
///    means the firmware pairs connectors and this one is not paired:
///    `None`.
/// 3. Otherwise a heuristic joins only the unambiguous case: `connector` is
///    the only `DP` connector in `all`, and exactly one port's partner has
///    an entered DisplayPort altmode (SVID 0xFF01, active, configuration
///    present and not `USB`, `hpd` not low when the kernel exposes it).
///
/// The heuristic can still mis-join a native DisplayPort monitor to a
/// USB-C DisplayPort partner whose monitor is off when the kernel exposes
/// no `hpd`. A heuristic join therefore only adds `topology.via` and the
/// lane count to the display; the `display` verdict's `adapter_limit` needs
/// a kernel link ([`typec_join_for_display`] says which join it was), and no
/// verdict names the port as a culprit.
pub fn typec_port_for_display<'a>(
    connector: &crate::display::DrmConnector,
    all: &[crate::display::DrmConnector],
    ports: &'a [TypeCPort],
) -> Option<&'a TypeCPort> {
    typec_join_for_display(connector, all, ports).map(|(port, _)| port)
}

/// [`typec_port_for_display`] with how the join was made: step 1 is
/// [`DisplayJoin::KernelLink`], step 3 [`DisplayJoin::Heuristic`].
pub fn typec_join_for_display<'a>(
    connector: &crate::display::DrmConnector,
    all: &[crate::display::DrmConnector],
    ports: &'a [TypeCPort],
) -> Option<(&'a TypeCPort, DisplayJoin)> {
    if let Some(link) = &connector.typec_link {
        return ports
            .iter()
            .find(|p| &p.port_name == link)
            .map(|p| (p, DisplayJoin::KernelLink));
    }
    if all.iter().any(|c| c.typec_link.is_some()) {
        return None;
    }
    let is_dp = |c: &crate::display::DrmConnector| c.connector_type == "DP";
    if !is_dp(connector) || all.iter().filter(|c| is_dp(c)).count() != 1 {
        return None;
    }
    let mut entered = ports.iter().filter(|p| {
        p.partner
            .as_ref()
            .is_some_and(|partner| partner.altmodes.iter().any(dp_entered_with_sink))
    });
    match (entered.next(), entered.next()) {
        (Some(port), None) => Some((port, DisplayJoin::Heuristic)),
        _ => None,
    }
}

/// An entered, configured DisplayPort altmode whose hot-plug detect is not
/// low (07-RESEARCH Pitfall 5).
fn dp_entered_with_sink(a: &crate::typec::TypeCAltMode) -> bool {
    a.svid == 0xFF01
        && a.active
        && a.dp_configuration
            .as_deref()
            .is_some_and(|c| !c.eq_ignore_ascii_case("usb"))
        && a.dp_hpd != Some(false)
}

#[cfg(test)]
mod display_join_tests {
    use super::*;
    use crate::display::{DrmConnector, LiveMode};
    use crate::typec::{TypeCAltMode, TypeCPartner};

    fn conn(name: &str, link: Option<&str>) -> DrmConnector {
        let (kind, connector) = crate::display::split_connector_name(name).unwrap();
        DrmConnector {
            name: name.into(),
            connector_type: kind.into(),
            connector: connector.into(),
            connector_id: None,
            enabled: None,
            edid: None,
            typec_link: link.map(str::to_string),
            live: LiveMode::NotLive,
        }
    }

    fn dp_mode(configuration: &str, hpd: Option<bool>) -> TypeCAltMode {
        TypeCAltMode {
            svid: 0xFF01,
            mode: 1,
            active: true,
            dp_pin_assignment: Some("C".into()),
            dp_configuration: Some(configuration.into()),
            dp_hpd: hpd,
        }
    }

    fn port(name: &str, modes: Vec<TypeCAltMode>) -> TypeCPort {
        TypeCPort {
            port_name: name.into(),
            partner: Some(TypeCPartner {
                altmodes: modes,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn joined<'a>(
        c: &DrmConnector,
        all: &[DrmConnector],
        ports: &'a [TypeCPort],
    ) -> Option<&'a str> {
        typec_port_for_display(c, all, ports).map(|p| p.port_name.as_str())
    }

    #[test]
    fn link_wins_over_the_heuristic() {
        let all = [
            conn("card0-DP-1", Some("port0")),
            conn("card0-DP-2", None),
            conn("card0-HDMI-A-1", None),
        ];
        let ports = [
            port("port0", vec![]),
            port("port1", vec![dp_mode("source", Some(true))]),
        ];
        assert_eq!(joined(&all[0], &all, &ports), Some("port0"));
        assert_eq!(
            typec_join_for_display(&all[0], &all, &ports).map(|(_, j)| j),
            Some(DisplayJoin::KernelLink)
        );
        // A link to a port that does not exist joins nothing.
        let dangling = [conn("card0-DP-1", Some("port9"))];
        assert_eq!(joined(&dangling[0], &dangling, &ports), None);
    }

    #[test]
    fn another_connectors_link_disables_the_heuristic() {
        let all = [
            conn("card0-DP-1", None),
            conn("card1-HDMI-A-1", Some("port1")),
        ];
        let ports = [port("port0", vec![dp_mode("source", Some(true))])];
        assert_eq!(joined(&all[0], &all, &ports), None);
    }

    #[test]
    fn one_dp_connector_and_one_entered_port_join() {
        let all = [conn("card0-DP-1", None), conn("card0-HDMI-A-1", None)];
        let ports = [
            port("port0", vec![]),
            port("port1", vec![dp_mode("source", Some(true))]),
        ];
        assert_eq!(joined(&all[0], &all, &ports), Some("port1"));
        assert_eq!(
            typec_join_for_display(&all[0], &all, &ports).map(|(_, j)| j),
            Some(DisplayJoin::Heuristic)
        );
        // No hpd attribute is not "low".
        let ports = [port("port0", vec![dp_mode("source", None)])];
        assert_eq!(joined(&all[0], &all, &ports), Some("port0"));
        // The HDMI connector never joins by heuristic.
        assert_eq!(joined(&all[1], &all, &ports), None);
    }

    #[test]
    fn ambiguity_or_a_low_hpd_joins_nothing() {
        let one = [conn("card0-DP-1", None)];
        let two_dp = [conn("card0-DP-1", None), conn("card0-DP-2", None)];
        let entered = |n: &str| port(n, vec![dp_mode("source", Some(true))]);
        assert_eq!(joined(&two_dp[0], &two_dp, &[entered("port0")]), None);
        assert_eq!(
            joined(&one[0], &one, &[entered("port0"), entered("port1")]),
            None
        );
        let hpd_low = [port("port0", vec![dp_mode("source", Some(false))])];
        assert_eq!(joined(&one[0], &one, &hpd_low), None);
        let usb = [port("port0", vec![dp_mode("USB", Some(true))])];
        assert_eq!(joined(&one[0], &one, &usb), None);
        let mut inactive = dp_mode("source", Some(true));
        inactive.active = false;
        assert_eq!(
            joined(&one[0], &one, &[port("port0", vec![inactive])]),
            None
        );
        assert_eq!(joined(&one[0], &one, &[]), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(bus_port: &str) -> UsbDevice {
        UsbDevice {
            bus_port: bus_port.into(),
            is_root_hub: is_root_hub_name(bus_port),
            ..Default::default()
        }
    }

    fn hub(bus_port: &str, removable: &str, connect_type: &str) -> UsbDevice {
        UsbDevice {
            bus_port: bus_port.into(),
            is_hub: true,
            device_class: 0x09,
            removable: removable.into(),
            port_connect_type: connect_type.into(),
            ..Default::default()
        }
    }

    fn depth(raw: u32, external: u32) -> Option<HubDepth> {
        Some(HubDepth { raw, external })
    }

    #[test]
    fn hub_chain_terminates_on_names_that_grow() {
        // IN-05: `usb1-2` has the parent `usbusb1`, longer than itself and
        // not a root-hub name; it has no parent, so the walk still ends.
        let usb = [
            hub("usb1-2", "", ""),
            hub("usbusb1", "", ""),
            dev("usb1-2.3"),
        ];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_chain("usb1-2.3"), None);
        assert_eq!(t.hub_depth("usb1-2.3"), None);
    }

    #[test]
    fn device_on_root_port_has_zero_depth_and_no_parent_id() {
        let usb = [dev("usb2"), dev("2-1")];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("2-1"), depth(0, 0));
        assert_eq!(t.parent_id("2-1"), None);
        assert_eq!(t.hub_chain("2-1").map(|c| c.len()), Some(0));
    }

    #[test]
    fn root_port_ends_chain_without_enumerated_root_hub() {
        let usb = [dev("2-1")];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("2-1"), depth(0, 0));
        assert!(t.root_hub("2-1").is_none());
    }

    #[test]
    fn device_under_removable_hub() {
        let usb = [
            dev("usb2"),
            hub("2-1", "removable", "hotplug"),
            dev("2-1.1"),
        ];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("2-1.1"), depth(1, 1));
        assert_eq!(t.parent_id("2-1.1").as_deref(), Some("usb:2-1"));
        assert_eq!(t.hub_depth("2-1"), depth(0, 0));
        assert_eq!(
            t.root_hub("2-1.1").map(|d| d.bus_port.as_str()),
            Some("usb2")
        );
    }

    #[test]
    fn fixed_or_hardwired_hub_is_host_internal() {
        let fixed = [dev("usb1"), hub("1-1", "fixed", ""), dev("1-1.2")];
        let t = Topology::build(&fixed, &[], &[], &[]);
        assert_eq!(t.hub_depth("1-1.2"), depth(1, 0));

        let wired = [
            dev("usb1"),
            hub("1-1", "unknown", "hardwired"),
            dev("1-1.2"),
        ];
        let t = Topology::build(&wired, &[], &[], &[]);
        assert_eq!(t.hub_depth("1-1.2"), depth(1, 0));
    }

    #[test]
    fn external_depth_follows_the_prefix_rule() {
        // Built-in hub, then a removable dock hub, then the device.
        let usb = [
            dev("usb1"),
            hub("1-1", "fixed", "hardwired"),
            hub("1-1.3", "removable", "hotplug"),
            dev("1-1.3.2"),
        ];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("1-1.3.2"), depth(2, 1));

        // Removable dock hub with a hub fixed inside the dock: both external.
        let usb = [
            dev("usb1"),
            hub("1-1", "removable", "hotplug"),
            hub("1-1.1", "fixed", ""),
            dev("1-1.1.4"),
        ];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("1-1.1.4"), depth(2, 2));
    }

    #[test]
    fn unknown_mounting_counts_as_external() {
        let usb = [dev("usb1"), hub("1-1", "unknown", ""), dev("1-1.1")];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("1-1.1"), depth(1, 1));
    }

    #[test]
    fn orphan_and_root_hub_have_no_depth() {
        let usb = [dev("usb3"), dev("3-1.2")];
        let t = Topology::build(&usb, &[], &[], &[]);
        assert_eq!(t.hub_depth("3-1.2"), None);
        assert_eq!(t.parent_id("3-1.2"), None);
        assert_eq!(t.hub_depth("usb3"), None);
        assert_eq!(t.hub_depth("9-9"), None);
        assert_eq!(
            t.root_hub("usb3").map(|d| d.bus_port.as_str()),
            Some("usb3")
        );
    }

    fn port(number: i32, pd_name: &str, usb_name: &str) -> TypeCPort {
        TypeCPort {
            port_number: number,
            partner: Some(crate::typec::TypeCPartner {
                pd_name: pd_name.into(),
                usb_name: usb_name.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn pd(name: &str, parent: i32) -> PowerDeliveryPort {
        PowerDeliveryPort {
            name: name.into(),
            parent_port_number: parent,
            ..Default::default()
        }
    }

    #[test]
    fn pd_for_typec_keeps_the_pairing_precedence() {
        // 1. The partner's pd symlink beats a parent_port_number match.
        let ports = [port(0, "pd1", ""), port(1, "", "")];
        let pds = [pd("pd0", 0), pd("pd1", -1)];
        let t = Topology::build(&[], &ports, &pds, &[]);
        assert_eq!(
            t.pd_for_typec(&ports[0]).map(|p| p.name.as_str()),
            Some("pd1")
        );
        // 2. parent_port_number, never -1.
        assert_eq!(t.pd_for_typec(&ports[1]), None);
        let pds = [pd("pd0", 1)];
        let t = Topology::build(&[], &ports, &pds, &[]);
        assert_eq!(
            t.pd_for_typec(&ports[1]).map(|p| p.name.as_str()),
            Some("pd0")
        );
        // An unlinked node is the port's own, even as the only one of a
        // one-port machine.
        let one = [port(0, "", "")];
        let pds = [pd("pd7", -1)];
        let t = Topology::build(&[], &one, &pds, &[]);
        assert_eq!(t.pd_for_typec(&one[0]), None);
    }

    #[test]
    fn usb_and_typec_join_both_ways() {
        let usb = [dev("usb2"), dev("2-2")];
        let ports = [port(0, "", "2-2"), port(1, "", "")];
        let t = Topology::build(&usb, &ports, &[], &[]);
        assert_eq!(
            t.usb_for_typec(&ports[0]).map(|d| d.bus_port.as_str()),
            Some("2-2")
        );
        // A charger enumerates no USB device.
        assert_eq!(t.usb_for_typec(&ports[1]), None);
        assert_eq!(t.typec_port_for_usb("2-2").map(|p| p.port_number), Some(0));
        assert_eq!(t.typec_port_for_usb("2-3"), None);
        assert_eq!(t.typec_port_for_usb(""), None);
    }

    /// Both halves of a dock are linked into the partner directory: the
    /// fastest enumerated one is the port's device, in both directions.
    #[test]
    fn a_dock_joins_by_its_fastest_half() {
        let at = |bus_port: &str, speed: u32| UsbDevice {
            speed,
            ..dev(bus_port)
        };
        let mut dock = port(0, "", "1-1");
        dock.partner.as_mut().unwrap().usb_names = vec!["1-1".into(), "2-1".into()];
        let ports = [dock];
        let joined = |usb: &[UsbDevice]| -> Option<String> {
            let t = Topology::build(usb, &ports, &[], &[]);
            let name = t.usb_for_typec(&ports[0]).map(|d| d.bus_port.clone());
            for d in usb {
                let is_joined = name.as_ref() == Some(&d.bus_port);
                assert_eq!(t.typec_port_for_usb(&d.bus_port).is_some(), is_joined);
            }
            name
        };
        assert_eq!(
            joined(&[at("1-1", 480), at("2-1", 10_000)]).as_deref(),
            Some("2-1")
        );
        assert_eq!(joined(&[at("1-1", 480)]).as_deref(), Some("1-1"));
        assert_eq!(joined(&[at("2-1", 10_000)]).as_deref(), Some("2-1"));
        assert_eq!(joined(&[]), None);
    }

    #[test]
    fn equal_speeds_join_the_lowest_bus_and_port_number() {
        for (names, want) in [
            (["2-10", "2-9"], "2-9"),
            (["10-1", "9-1"], "9-1"),
            (["2-1.10", "2-1.2"], "2-1.2"),
            // Too large for a number: last, and no panic.
            (["2-1", "2-99999999999"], "2-1"),
        ] {
            let usb = names.map(dev);
            let mut p = port(0, "", names[0]);
            p.partner.as_mut().unwrap().usb_names = names.map(String::from).to_vec();
            let ports = [p];
            let t = Topology::build(&usb, &ports, &[], &[]);
            assert_eq!(
                t.usb_for_typec(&ports[0]).map(|d| d.bus_port.as_str()),
                Some(want)
            );
        }
    }

    #[test]
    fn usb4_link_reads_the_stored_routers() {
        let tb = [
            ThunderboltRouter {
                route: "0-0".into(),
                is_host: true,
                generation: 4,
                ..Default::default()
            },
            ThunderboltRouter {
                route: "0-1".into(),
                generation: 4,
                ..Default::default()
            },
        ];
        assert!(Topology::build(&[], &[], &[], &tb).system_has_usb4_link());
        assert!(!Topology::build(&[], &[], &[], &tb[..1]).system_has_usb4_link());
    }

    #[test]
    fn companion_root_hub_follows_the_port_peer() {
        let mut d = dev("1-1");
        d.port_peer_id = "usb2-port1".into();
        let mut behind = dev("2-1.3");
        behind.port_peer_id = "1-1-port3".into();
        let mut odd = dev("1-2");
        odd.port_peer_id = "usb2-portx".into();
        let usb = [dev("usb1"), dev("usb2"), d, behind, odd, dev("1-4")];
        let t = Topology::build(&usb, &[], &[], &[]);
        let name = |bp: &str| t.companion_root_hub(bp).map(|r| r.bus_port.clone());
        assert_eq!(name("1-1").as_deref(), Some("usb2"));
        assert_eq!(name("2-1.3").as_deref(), Some("usb1"));
        assert_eq!(name("1-2"), None);
        assert_eq!(name("1-4"), None);
        assert_eq!(name("9-9"), None);
    }

    #[test]
    fn thunderbolt_route_tree() {
        assert_eq!(Topology::tb_depth("0-0"), Some(0));
        assert_eq!(Topology::tb_depth("0-1"), Some(1));
        assert_eq!(Topology::tb_depth("0-301"), Some(2));
        assert_eq!(Topology::tb_parent_route("0-301").as_deref(), Some("0-1"));
        assert_eq!(Topology::tb_parent_route("0-1").as_deref(), Some("0-0"));
        assert_eq!(Topology::tb_parent_route("0-0"), None);
        assert_eq!(Topology::tb_parent_route("1-503").as_deref(), Some("1-3"));
        for bad in [
            "x",
            "0-",
            "-1",
            "0-1.1",
            "0-0:1.1",
            "0-+1",
            "0-11111111111111111",
        ] {
            assert_eq!(Topology::tb_depth(bad), None, "{bad}");
            assert_eq!(Topology::tb_parent_route(bad), None, "{bad}");
        }
    }

    fn tb(route: &str, usb4_ports: &[(u32, Option<&str>)]) -> ThunderboltRouter {
        let (domain, hops) = parse_tb_route(route).unwrap();
        ThunderboltRouter {
            route: route.into(),
            domain,
            is_host: hops == 0,
            generation: 3,
            usb4_ports: usb4_ports
                .iter()
                .map(|&(adapter, c)| crate::thunderbolt::Usb4Port {
                    adapter,
                    connector: c.map(Into::into),
                })
                .collect(),
            ..Default::default()
        }
    }

    fn named_port(name: &str) -> TypeCPort {
        TypeCPort {
            port_name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn thunderbolt_router_joins_its_typec_port() {
        let ports = [
            named_port("port0"),
            named_port("port1"),
            named_port("port2"),
        ];
        let routers = [
            tb("0-0", &[(1, Some("port0")), (3, Some("port1")), (5, None)]),
            tb("0-1", &[]),
            tb("0-301", &[]),
            tb("1-0", &[(1, Some("port2"))]),
        ];
        let t = Topology::build(&[], &ports, &[], &routers);
        let route = |p: &TypeCPort| t.router_for_typec(p).map(|r| r.route.as_str());
        assert_eq!(route(&ports[0]), Some("0-1"));
        // port1 is wired to adapter 3, but nothing is attached there; the
        // depth-2 router 0-301 behind adapter 3 of 0-1 never joins a port.
        assert_eq!(route(&ports[1]), None);
        // Domain 1 has no router behind its adapter 1.
        assert_eq!(route(&ports[2]), None);
        assert_eq!(route(&named_port("port9")), None);
        assert_eq!(route(&named_port("")), None);

        let port = |r: &str| t.typec_port_for_router(r).map(|p| p.port_name.as_str());
        assert_eq!(port("0-1"), Some("port0"));
        assert_eq!(port("0-3"), Some("port1"));
        assert_eq!(port("0-301"), None);
        assert_eq!(port("0-0"), None);
        assert_eq!(port("0-5"), None, "usb4_port5 has no connector");
        assert_eq!(port("1-1"), Some("port2"));
        assert_eq!(port("bad"), None);

        // Without any usb4_port link there is no join.
        let bare = [tb("0-0", &[]), tb("0-1", &[])];
        let t = Topology::build(&[], &ports, &[], &bare);
        assert!(t.router_for_typec(&ports[0]).is_none());
        assert!(t.typec_port_for_router("0-1").is_none());
    }

    #[test]
    fn usb4_active_is_true_only_on_the_port_with_the_usb4_router() {
        let attached = |name: &str| TypeCPort {
            partner: Some(Default::default()),
            ..named_port(name)
        };
        let gen = |generation: u8, r: ThunderboltRouter| ThunderboltRouter { generation, ..r };
        let ports = [attached("port0"), attached("port1"), named_port("port2")];
        let host_ports = [(1, Some("port0"))];
        let answers = |ports: &[TypeCPort], routers: &[ThunderboltRouter]| -> Vec<Option<bool>> {
            let t = Topology::build(&[], ports, &[], routers);
            ports.iter().map(|p| t.usb4_active(p)).collect()
        };

        // The kernel ties the USB4 dock to port0.
        let linked =
            |host: u8, dock: u8| [gen(host, tb("0-0", &host_ports)), gen(dock, tb("0-1", &[]))];
        assert_eq!(
            answers(&ports, &linked(4, 4)),
            [Some(true), Some(false), None]
        );
        // A generation 3 dock or host links as Thunderbolt 3.
        for (host, dock) in [(4, 3), (3, 4)] {
            assert_eq!(
                answers(&ports, &linked(host, dock)),
                [Some(false), Some(false), None],
                "host {host}, dock {dock}"
            );
        }
        // The generation 3 host's port says nothing about a USB4 pair in
        // another domain.
        let mut two_domains = linked(3, 4).to_vec();
        two_domains.push(gen(4, tb("1-0", &[])));
        two_domains.push(gen(4, tb("1-1", &[])));
        assert_eq!(answers(&ports[..1], &two_domains), [Some(false)]);
        // That pair's host has no links, so any port without a link of its
        // own could hold the dock 1-1.
        assert_eq!(answers(&ports, &two_domains), [Some(false), None, None]);

        // The dock sits behind adapter 3, which the kernel ties to no port.
        // Nothing sits behind port0's adapter: a certain false there.
        let unplaced = [
            gen(4, tb("0-0", &[(1, Some("port0")), (3, None)])),
            gen(4, tb("0-3", &[])),
        ];
        assert_eq!(answers(&ports, &unplaced), [Some(false), None, None]);

        // No connector links: certain only for a single port with a partner.
        let bare = [gen(4, tb("0-0", &[(1, None)])), gen(4, tb("0-1", &[]))];
        assert_eq!(
            answers(&[ports[0].clone(), ports[2].clone()], &bare),
            [Some(true), None]
        );
        assert_eq!(answers(&ports, &bare), [None, None, None]);

        // No USB4 link anywhere: a certain false on every port.
        assert_eq!(answers(&ports, &[]), [Some(false), Some(false), None]);
        assert_eq!(
            answers(&ports, &bare[..1]),
            [Some(false), Some(false), None]
        );
    }

    #[test]
    fn hub_chain_is_ordered_root_side_first() {
        let usb = [
            dev("usb2"),
            hub("2-1", "removable", "hotplug"),
            dev("2-1.1"),
            hub("2-1.4", "fixed", ""),
            dev("2-1.4.1"),
        ];
        let t = Topology::build(&usb, &[], &[], &[]);
        let names = |bp: &str| -> Vec<String> {
            t.hub_chain(bp)
                .unwrap()
                .iter()
                .map(|d| d.bus_port.clone())
                .collect()
        };
        assert_eq!(names("2-1.1"), ["2-1"]);
        assert_eq!(names("2-1.4.1"), ["2-1", "2-1.4"]);
        assert_eq!(t.parent_id("2-1.4.1").as_deref(), Some("usb:2-1.4"));
    }
}
