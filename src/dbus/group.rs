//! Pure grouping of changed entries under their topmost changed ancestor.
//!
//! Devices6 folds the entries one refresh added, removed or changed into
//! one `DevicesChanged` event per group (DBUS-V6-DESIGN-SPEC 8.2): a dock
//! plugged in arrives as one event rooted at the dock, not one per device
//! inside it. [`entry_parents`] builds the child-to-parent map over one
//! snapshot's summaries and [`group_ids`] folds a list of changed ids along
//! it.
//!
//! [`pair_groups`] then pairs a removed group with an added group that is
//! the same tree under new ids, a dock whose own controller came back on new
//! bus numbers, so the planner reports one `reconnected` event with
//! `previous_ids` instead of a `removed` and an `added`. It pairs only on a
//! full match: equal root headline and [`location_key`] (the location with
//! the bus number dropped), a one to one member match by location key,
//! headline and SuperSpeed-ness, and an old bus that is gone (no root hub
//! and no entries any more). Anything ambiguous stays unpaired, so a client
//! never maps a different device onto an old id.
//!
//! Known limitation: [`location_key`] exists only for USB and Type-C
//! entries, so [`pair_groups`] never pairs an all-`tb:` or all-`drm:` group,
//! and a Thunderbolt domain, DRM card or MST connector that comes back
//! renumbered reads as `removed` plus `added`. The ids already name their
//! location, so a key keeping the domain or card would equal the id and
//! still never pair; USB dock pairing is unaffected, because `tb:` and
//! `drm:` entries are never parents of USB entries.
//!
//! Like [`crate::topology`], this module does no I/O and owns no data
//! beyond the id strings it returns: it reads the summary slices it is
//! handed. A parent link here is a grouping fact only. It never names the
//! culprit of a verdict, even where it comes from a firmware-described join
//! such as the USB `port/peer` companion link.

use std::collections::{BTreeMap, BTreeSet};

use crate::summary::DeviceSummary;
use crate::topology::Topology;

/// Child entry id to parent entry id over `summaries`.
///
/// A link exists only when both ids are entries of `summaries`:
///
/// 1. USB bus chain: a USB entry hangs under the entry whose `bus_port` is
///    its [`crate::usb::UsbDevice::parent_bus_port`]. Kernel root hubs are
///    not entries, so a device directly under `usbN` gets no USB parent.
/// 2. USB 2 companion (a USB 3 hub or dock is two USB trees): a USB entry
///    with no bus-chain parent whose `port_peer_id` names the `port_id` of
///    a SuperSpeed entry (`speed >= 5000`) hangs under that entry when it
///    is itself slower. Only the USB 2 half moves; the SuperSpeed half
///    never hangs under it.
/// 3. Type-C: the top of the tree a port's partner enumerated hangs under
///    the Type-C entry, so a dock folds under the port it is plugged into.
///    The top is the partner's own device (`partner.usb_name`, whichever
///    half the kernel linked), or its SuperSpeed twin when link 2 hung it
///    there; it never climbs the bus chain, so an internal hub the partner
///    sits behind (and its other devices) stays out of the port's group.
///    A top that already has a parent gets no port link, and the first
///    port in `summaries` wins a tree two ports claim.
/// 4. Thunderbolt: a router or XDomain peer entry (`tb:`) hangs under its
///    parent router's entry (the route minus its last hop); a router whose
///    parent is the host (not an entry) hangs under the Type-C entry whose
///    `tb_route` names it, so a Thunderbolt dock's router folds under the
///    port as its USB tree does.
/// 5. Display: a monitor entry (`drm:`) hangs under the Type-C entry it is
///    joined to (`display.typec_port_id`), so a monitor plugged in through
///    a USB-C port or dock groups with that port.
///
/// USB network adapters are no entries of their own: the `network` section
/// rides on the adapter's USB entry, which link 1 already hangs under the
/// dock's hub. Links are applied in that order. No link depends on an id's kind or
/// prefix beyond reading the struct it describes: a future entry kind
/// folds in by adding a link here, [`group_ids`] stays as it is.
pub(super) fn entry_parents(summaries: &[DeviceSummary]) -> BTreeMap<String, String> {
    let usb_entries = || {
        summaries
            .iter()
            .filter_map(|s| s.usb_device.as_ref().map(|d| (s.id(), d)))
    };
    // USB `bus_port` and `port_id` to entry, built once.
    let by_bus_port: BTreeMap<&str, String> = usb_entries()
        .map(|(id, d)| (d.bus_port.as_str(), id))
        .collect();
    let by_port_id: BTreeMap<&str, (String, u32)> = usb_entries()
        .filter(|(_, d)| !d.port_id.is_empty())
        .map(|(id, d)| (d.port_id.as_str(), (id, d.speed)))
        .collect();

    let mut parents = BTreeMap::new();
    // 1. Bus chain.
    for (id, dev) in usb_entries() {
        if let Some(parent) = dev
            .parent_bus_port()
            .and_then(|p| by_bus_port.get(p.as_str()))
        {
            parents.insert(id, parent.clone());
        }
    }
    // 2. Companion: the USB 2 half under its SuperSpeed twin.
    let mut companions = BTreeMap::new();
    for (id, dev) in usb_entries() {
        if parents.contains_key(&id) || dev.port_peer_id.is_empty() || dev.speed >= 5000 {
            continue;
        }
        if let Some((twin, speed)) = by_port_id.get(dev.port_peer_id.as_str()) {
            if *speed >= 5000 && *twin != id {
                parents.insert(id.clone(), twin.clone());
                companions.insert(id, twin.clone());
            }
        }
    }
    // 3. Type-C: the partner's device, or its SuperSpeed twin, under the
    // port. A tree an earlier port already claimed keeps that port.
    for s in summaries {
        let Some(usb_name) = s
            .typec_port
            .as_ref()
            .and_then(|p| p.partner.as_ref())
            .map(|pa| pa.usb_name.as_str())
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        let Some(start) = by_bus_port.get(usb_name) else {
            continue;
        };
        let top = companions.get(start).unwrap_or(start).as_str();
        let port_id = s.id();
        if top != port_id && !parents.contains_key(top) {
            parents.insert(top.to_string(), port_id);
        }
    }
    // 4 and 5. Thunderbolt and display entries under their router or port.
    let ids: BTreeSet<String> = summaries.iter().map(DeviceSummary::id).collect();
    let port_for_route = |route: &str| {
        summaries
            .iter()
            .find(|t| t.typec_port.is_some() && t.tb_route.as_deref() == Some(route))
            .map(DeviceSummary::id)
    };
    for s in summaries {
        let parent = if let Some(r) = &s.tb_router {
            Topology::tb_parent_route(&r.route)
                .map(|p| format!("tb:{p}"))
                .filter(|p| ids.contains(p))
                .or_else(|| port_for_route(&r.route))
        } else if let Some(d) = &s.display {
            d.typec_port_id.clone().filter(|p| ids.contains(p))
        } else {
            None
        };
        let id = s.id();
        if let Some(parent) = parent.filter(|p| *p != id) {
            parents.entry(id).or_insert(parent);
        }
    }
    parents
}

/// One `DevicesChanged` group: its root and every member, root first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Group {
    /// The topmost changed ancestor of every member.
    pub(super) root: String,
    /// Member ids: the root first, then the others in snapshot order.
    pub(super) members: Vec<String>,
}

/// Fold `ids` (the ids of one change kind) into groups along `parents`.
///
/// Each id joins the group of its topmost ancestor that is itself in `ids`.
/// The walk passes through every entry of `summaries`: an unchanged
/// ancestor is skipped, it does not stop the walk. Every walk is bounded by
/// `parents.len() + 1` steps, so a malformed (cyclic) map cannot loop.
///
/// Groups follow the root's position in `summaries`; members are the root
/// first, then the others in `summaries` order. An id missing from
/// `summaries` forms its own group after the others, in input order.
pub(super) fn group_ids(
    ids: &[String],
    summaries: &[DeviceSummary],
    parents: &BTreeMap<String, String>,
) -> Vec<Group> {
    if ids.is_empty() {
        return Vec::new();
    }
    let position: BTreeMap<String, usize> = summaries
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id(), i))
        .collect();
    let wanted: BTreeMap<&str, ()> = ids.iter().map(|id| (id.as_str(), ())).collect();

    let root_of = |id: &str| -> String {
        let mut root = id;
        let mut cur = id;
        for _ in 0..=parents.len() {
            let Some(parent) = parents.get(cur) else {
                break;
            };
            cur = parent.as_str();
            if wanted.contains_key(cur) {
                root = cur;
            }
        }
        root.to_string()
    };

    // Root id to its members; roots in snapshot order, members in snapshot
    // order with the root moved to the front.
    let mut known: BTreeMap<usize, Vec<(usize, String)>> = BTreeMap::new();
    let mut unknown: Vec<Group> = Vec::new();
    for id in ids {
        match position.get(id) {
            Some(&pos) => {
                let root = root_of(id);
                let root_pos = position.get(&root).copied().unwrap_or(pos);
                known.entry(root_pos).or_default().push((pos, id.clone()));
            }
            None => {
                if !unknown.iter().any(|g| &g.root == id) {
                    unknown.push(Group {
                        root: id.clone(),
                        members: vec![id.clone()],
                    });
                }
            }
        }
    }

    let mut groups: Vec<Group> = known
        .into_iter()
        .map(|(root_pos, mut members)| {
            members.sort_by_key(|(pos, _)| (*pos != root_pos, *pos));
            members.dedup_by(|a, b| a.0 == b.0);
            let root = members[0].1.clone();
            Group {
                root,
                members: members.into_iter().map(|(_, id)| id).collect(),
            }
        })
        .collect();
    groups.extend(unknown);
    groups
}

/// Where an entry sits, independent of its bus number: a Type-C entry's
/// `port_name`, a USB entry's `bus_port` after its first `-` (`2-1.1`
/// gives `1.1`). `None` for anything else, a kernel root hub (`usb2`)
/// included.
pub(super) fn location_key(s: &DeviceSummary) -> Option<String> {
    if let Some(p) = &s.typec_port {
        return Some(p.port_name.clone()).filter(|n| !n.is_empty());
    }
    let d = s.usb_device.as_ref()?;
    d.bus_port
        .split_once('-')
        .map(|(_, rest)| rest.to_string())
        .filter(|rest| !rest.is_empty())
}

/// A removed group and an added group that are one tree come back under
/// new ids (spec 8.2 `reconnected`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pair {
    /// The group as the previous snapshot had it.
    pub(super) removed: Group,
    /// The group as the current snapshot has it.
    pub(super) added: Group,
    /// The id each member of `added` had before, parallel to
    /// `added.members`.
    pub(super) previous_ids: Vec<String>,
}

/// What two members must share to match: location key, headline and
/// SuperSpeed-ness (`speed >= 5000`, `false` for non-USB entries).
fn match_key(s: &DeviceSummary) -> Option<(String, &str, bool)> {
    let superspeed = s.usb_device.as_ref().is_some_and(|d| d.speed >= 5000);
    location_key(s).map(|loc| (loc, s.headline.as_str(), superspeed))
}

/// The USB bus of an entry, `None` for non-USB entries.
fn usb_bus(s: &DeviceSummary) -> Option<u32> {
    s.usb_device.as_ref().map(|d| d.bus_num)
}

/// Pair `removed` groups (ids of `prior`) with `added` groups (ids of
/// `current`) that are the same tree under new ids, such as a Thunderbolt
/// dock whose own xHCI came back on new bus numbers (D-07).
///
/// A removed group pairs with the first unused added group when:
///
/// 1. both roots have the same headline and the same [`location_key`];
/// 2. both groups have the same member count and every added member
///    matches a distinct removed member with equal location key, headline
///    and SuperSpeed-ness (so the two halves of a USB 3 hub, which share a
///    location and often a name, map SuperSpeed to SuperSpeed);
/// 3. the bus of every removed USB member is gone: no root hub of
///    `live_root_buses` (the bus numbers of the current snapshot's kernel
///    root hubs `usbN`) and no USB entry of `current` is on it. Root hubs
///    are not entries, so a bus that is merely idle (its only device just
///    moved to another controller's port of the same number) has no entry
///    left but still has its root hub, and must not pair.
///
/// Anything ambiguous or partial stays unpaired, a plain `removed` plus
/// `added`. Each group is used at most once; pairs follow `removed` order.
/// Pure, linear scans over the groups of one diff, no recursion.
pub(super) fn pair_groups(
    removed: &[Group],
    prior: &[DeviceSummary],
    added: &[Group],
    current: &[DeviceSummary],
    live_root_buses: &BTreeSet<u32>,
) -> Vec<Pair> {
    let find = |list: &'_ [DeviceSummary], id: &str| -> Option<usize> {
        list.iter().position(|s| s.id() == id)
    };
    let live_buses: BTreeMap<u32, ()> = current
        .iter()
        .filter_map(usb_bus)
        .map(|b| (b, ()))
        .collect();
    let keys = |g: &Group, list: &[DeviceSummary]| -> Option<Vec<(String, String, bool)>> {
        g.members
            .iter()
            .map(|id| {
                let s = &list[find(list, id)?];
                match_key(s).map(|(loc, headline, ss)| (loc, headline.to_string(), ss))
            })
            .collect()
    };

    let mut used = vec![false; added.len()];
    let mut pairs = Vec::new();
    for r in removed {
        let old_bus_gone = r
            .members
            .iter()
            .filter_map(|id| find(prior, id).and_then(|i| usb_bus(&prior[i])))
            .all(|b| !live_buses.contains_key(&b) && !live_root_buses.contains(&b));
        if !old_bus_gone {
            continue;
        }
        let Some(r_keys) = keys(r, prior) else {
            continue;
        };
        let Some(r_root) = find(prior, &r.root).and_then(|i| match_key(&prior[i])) else {
            continue;
        };
        for (ai, a) in added.iter().enumerate() {
            if used[ai] || a.members.len() != r.members.len() {
                continue;
            }
            let root_matches = find(current, &a.root)
                .and_then(|i| match_key(&current[i]))
                .is_some_and(|k| k.0 == r_root.0 && k.1 == r_root.1);
            if !root_matches {
                continue;
            }
            let Some(a_keys) = keys(a, current) else {
                continue;
            };
            // Equal keys are an equivalence, so first-fit finds a one to
            // one match whenever one exists.
            let mut taken = vec![false; r_keys.len()];
            let previous_ids: Option<Vec<String>> = a_keys
                .iter()
                .map(|k| {
                    let j = (0..r_keys.len()).find(|&j| !taken[j] && r_keys[j] == *k)?;
                    taken[j] = true;
                    Some(r.members[j].clone())
                })
                .collect();
            if let Some(previous_ids) = previous_ids {
                used[ai] = true;
                pairs.push(Pair {
                    removed: r.clone(),
                    added: a.clone(),
                    previous_ids,
                });
                break;
            }
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typec::{TypeCPartner, TypeCPort};
    use crate::usb::UsbDevice;

    fn usb(bus_port: &str, speed: u32, port_id: &str, port_peer_id: &str) -> DeviceSummary {
        DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: bus_port.into(),
            speed,
            port_id: port_id.into(),
            port_peer_id: port_peer_id.into(),
            ..Default::default()
        })
    }

    fn typec(port_name: &str, usb_name: &str) -> DeviceSummary {
        let port = TypeCPort {
            port_name: port_name.into(),
            partner: Some(TypeCPartner {
                usb_name: usb_name.into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        DeviceSummary::from_typec_port(&port, None, None, None)
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn parent<'a>(parents: &'a BTreeMap<String, String>, id: &str) -> Option<&'a str> {
        parents.get(id).map(String::as_str)
    }

    /// A USB 3 dock: SuperSpeed hub `2-1` on root port `usb2-port1`, its
    /// USB 2 companion hub `1-1` on `usb1-port1`, one child on each.
    fn dock() -> Vec<DeviceSummary> {
        vec![
            usb("1-1", 480, "usb1-port1", "usb2-port1"),
            usb("1-1.2", 12, "1-1-port2", ""),
            usb("2-1", 5000, "usb2-port1", "usb1-port1"),
            usb("2-1.1", 5000, "2-1-port1", ""),
        ]
    }

    /// IN-05: grouping (and the fault tracker) read a summary's
    /// `usb_device` alone, because no summary carries both a USB device
    /// and a Type-C port.
    #[test]
    fn no_summary_is_both_usb_and_type_c() {
        let port = typec("port0", "2-1");
        assert!(port.usb_device.is_none());
        let dev = usb("2-1", 5000, "usb2-port1", "");
        assert!(dev.typec_port.is_none());
        assert_eq!(usb_bus(&port), None);
        assert_eq!(usb_bus(&usb_at("2-1", 5000, "Hub")), Some(2));
    }

    #[test]
    fn bus_chain_links_each_device_to_its_parent_entry() {
        let s = vec![
            usb("1-1", 480, "usb1-port1", ""),
            usb("1-1.2", 480, "1-1-port2", ""),
            usb("1-1.2.3", 12, "1-1.2-port3", ""),
        ];
        let p = entry_parents(&s);
        assert_eq!(parent(&p, "usb:1-1.2.3"), Some("usb:1-1.2"));
        assert_eq!(parent(&p, "usb:1-1.2"), Some("usb:1-1"));
        assert_eq!(parent(&p, "usb:1-1"), None);
    }

    #[test]
    fn usb2_companion_hub_hangs_under_its_superspeed_twin() {
        let p = entry_parents(&dock());
        assert_eq!(parent(&p, "usb:1-1"), Some("usb:2-1"));
        assert_eq!(parent(&p, "usb:2-1"), None);
        assert_eq!(parent(&p, "usb:1-1.2"), Some("usb:1-1"));
        assert_eq!(parent(&p, "usb:2-1.1"), Some("usb:2-1"));
    }

    #[test]
    fn superspeed_device_with_an_empty_usb2_half_gets_no_link() {
        let s = vec![
            usb("2-1", 5000, "usb2-port1", "usb1-port1"),
            usb("1-3", 480, "usb1-port3", ""),
        ];
        assert!(entry_parents(&s).is_empty());
    }

    #[test]
    fn dock_tree_hangs_under_the_type_c_port_from_either_half() {
        for usb_name in ["2-1", "1-1"] {
            let mut s = vec![typec("port0", usb_name)];
            s.extend(dock());
            let p = entry_parents(&s);
            assert_eq!(parent(&p, "usb:2-1"), Some("typec:port0"), "{usb_name}");
            assert_eq!(parent(&p, "usb:1-1"), Some("usb:2-1"), "{usb_name}");
            assert_eq!(parent(&p, "typec:port0"), None, "{usb_name}");
        }
    }

    /// IN-03: a partner behind an internal hub (`1-3.2`) used to pull the
    /// internal hub `1-3` and its webcam `1-3.1` under the port.
    #[test]
    fn a_partner_behind_an_internal_hub_never_claims_the_hub() {
        let s = vec![
            typec("port0", "1-3.2"),
            usb("1-3", 480, "usb1-port3", ""),
            usb("1-3.1", 480, "1-3-port1", ""),
            usb("1-3.2", 480, "1-3-port2", ""),
        ];
        let p = entry_parents(&s);
        assert_eq!(parent(&p, "usb:1-3"), None);
        assert_eq!(parent(&p, "usb:1-3.1"), Some("usb:1-3"));
        assert_eq!(parent(&p, "usb:1-3.2"), Some("usb:1-3"));
    }

    #[test]
    fn first_type_c_port_wins_a_shared_tree() {
        let mut s = vec![typec("port0", "2-1"), typec("port1", "1-1")];
        s.extend(dock());
        let p = entry_parents(&s);
        assert_eq!(parent(&p, "usb:2-1"), Some("typec:port0"));
        assert_eq!(parent(&p, "typec:port1"), None);
    }

    #[test]
    fn unchanged_ancestor_is_skipped_not_a_stop() {
        let s = vec![
            usb("1-1", 480, "usb1-port1", ""),
            usb("1-1.2", 480, "1-1-port2", ""),
            usb("1-1.2.3", 12, "1-1.2-port3", ""),
        ];
        let p = entry_parents(&s);
        let groups = group_ids(&ids(&["usb:1-1.2.3", "usb:1-1.2"]), &s, &p);
        assert_eq!(
            groups,
            vec![Group {
                root: "usb:1-1.2".into(),
                members: ids(&["usb:1-1.2", "usb:1-1.2.3"]),
            }]
        );

        // `1-1.2` unchanged in between: `1-1` still collects `1-1.2.3`.
        let groups = group_ids(&ids(&["usb:1-1.2.3", "usb:1-1"]), &s, &p);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].root, "usb:1-1");
        assert_eq!(groups[0].members, ids(&["usb:1-1", "usb:1-1.2.3"]));
    }

    #[test]
    fn siblings_under_an_unchanged_hub_are_two_groups() {
        let s = vec![
            usb("1-1", 480, "usb1-port1", ""),
            usb("1-1.1", 12, "1-1-port1", ""),
            usb("1-1.2", 12, "1-1-port2", ""),
        ];
        let p = entry_parents(&s);
        let groups = group_ids(&ids(&["usb:1-1.2", "usb:1-1.1"]), &s, &p);
        let roots: Vec<_> = groups.iter().map(|g| g.root.as_str()).collect();
        assert_eq!(roots, ["usb:1-1.1", "usb:1-1.2"]);
    }

    #[test]
    fn a_parent_cycle_terminates() {
        let s = vec![usb("1-1", 480, "", ""), usb("1-2", 480, "", "")];
        let mut p = BTreeMap::new();
        p.insert("usb:1-1".to_string(), "usb:1-2".to_string());
        p.insert("usb:1-2".to_string(), "usb:1-1".to_string());
        let groups = group_ids(&ids(&["usb:1-1", "usb:1-2"]), &s, &p);
        let members: usize = groups.iter().map(|g| g.members.len()).sum();
        assert_eq!(members, 2);
    }

    #[test]
    fn members_root_first_then_snapshot_order_groups_by_root_position() {
        let mut s = vec![typec("port0", "2-1")];
        s.extend(dock());
        s.push(usb("3-1", 480, "usb3-port1", ""));
        let p = entry_parents(&s);
        let groups = group_ids(
            &ids(&["usb:3-1", "usb:2-1.1", "usb:1-1.2", "usb:1-1", "usb:2-1"]),
            &s,
            &p,
        );
        assert_eq!(
            groups,
            vec![
                Group {
                    root: "usb:2-1".into(),
                    members: ids(&["usb:2-1", "usb:1-1", "usb:1-1.2", "usb:2-1.1"]),
                },
                Group {
                    root: "usb:3-1".into(),
                    members: ids(&["usb:3-1"]),
                },
            ]
        );
    }

    // --- pairing ----------------------------------------------------------

    fn usb_at(bus_port: &str, speed: u32, product: &str) -> DeviceSummary {
        let bus_num = bus_port
            .split('-')
            .next()
            .and_then(|b| b.parse().ok())
            .unwrap_or(0);
        DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: bus_port.into(),
            bus_num,
            speed,
            product: product.into(),
            ..Default::default()
        })
    }

    fn group(members: &[&str]) -> Group {
        Group {
            root: members[0].into(),
            members: ids(members),
        }
    }

    /// A SuperSpeed hub with one child, on bus `bus`.
    fn hub_tree(bus: u32) -> Vec<DeviceSummary> {
        vec![
            usb_at(&format!("{bus}-1"), 5000, "Hub"),
            usb_at(&format!("{bus}-1.1"), 5000, "LAN"),
        ]
    }

    #[test]
    fn location_key_drops_the_bus_number_or_names_the_port() {
        assert_eq!(
            location_key(&usb_at("2-1.1", 5000, "x")).as_deref(),
            Some("1.1")
        );
        assert_eq!(location_key(&usb_at("3-4", 480, "x")).as_deref(), Some("4"));
        assert_eq!(location_key(&typec("port0", "")).as_deref(), Some("port0"));
        let bare = DeviceSummary::from_usb_device(&UsbDevice::default());
        assert_eq!(location_key(&bare), None);
        assert_eq!(location_key(&usb_at("usb2", 5000, "root hub")), None);
    }

    #[test]
    fn a_tree_returning_on_a_new_bus_pairs_with_previous_ids() {
        let removed = [group(&["usb:2-1", "usb:2-1.1"])];
        let added = [group(&["usb:4-1", "usb:4-1.1"])];
        let pairs = pair_groups(&removed, &hub_tree(2), &added, &hub_tree(4), &no_roots());
        assert_eq!(
            pairs,
            vec![Pair {
                removed: removed[0].clone(),
                added: added[0].clone(),
                previous_ids: ids(&["usb:2-1", "usb:2-1.1"]),
            }]
        );
    }

    #[test]
    fn no_pair_while_the_old_bus_still_holds_an_entry() {
        let removed = [group(&["usb:2-1", "usb:2-1.1"])];
        let added = [group(&["usb:4-1", "usb:4-1.1"])];
        let mut current = hub_tree(4);
        current.push(usb_at("2-2", 5000, "Disk"));
        assert!(pair_groups(&removed, &hub_tree(2), &added, &current, &no_roots()).is_empty());
    }

    /// No kernel root hub in the current snapshot.
    fn no_roots() -> BTreeSet<u32> {
        BTreeSet::new()
    }

    /// WR-06: a USB 3 stick moved from PCH port `2-1` to TCSS port `4-1`
    /// inside one window. Bus 2 has no entry left but its root hub is still
    /// there: the stick is a new device on a different port, not a
    /// `reconnected` one.
    #[test]
    fn no_pair_while_the_old_bus_root_hub_is_present() {
        let prior = vec![usb_at("2-1", 5000, "Flash Disk")];
        let current = vec![usb_at("4-1", 5000, "Flash Disk")];
        let removed = [group(&["usb:2-1"])];
        let added = [group(&["usb:4-1"])];
        let live: BTreeSet<u32> = [1, 2, 3, 4].into();
        assert!(pair_groups(&removed, &prior, &added, &current, &live).is_empty());
        // Bus 2's root hub gone with its controller: the same tree pairs.
        let live: BTreeSet<u32> = [1, 3, 4].into();
        assert_eq!(
            pair_groups(&removed, &prior, &added, &current, &live).len(),
            1
        );
    }

    #[test]
    fn no_pair_when_a_member_headline_differs() {
        let removed = [group(&["usb:2-1", "usb:2-1.1"])];
        let added = [group(&["usb:4-1", "usb:4-1.1"])];
        let mut current = hub_tree(4);
        current[1] = usb_at("4-1.1", 5000, "Disk");
        assert!(pair_groups(&removed, &hub_tree(2), &added, &current, &no_roots()).is_empty());
        // A root headline differs.
        let mut current = hub_tree(4);
        current[0] = usb_at("4-1", 5000, "Other hub");
        assert!(pair_groups(&removed, &hub_tree(2), &added, &current, &no_roots()).is_empty());
    }

    #[test]
    fn no_pair_when_member_counts_differ() {
        let removed = [group(&["usb:2-1", "usb:2-1.1"])];
        let added = [group(&["usb:4-1"])];
        assert!(pair_groups(&removed, &hub_tree(2), &added, &hub_tree(4), &no_roots()).is_empty());
    }

    #[test]
    fn usb3_hub_halves_match_by_superspeed_ness() {
        // Both halves of a USB 3 hub sit at location `1` with one name.
        let prior = vec![usb_at("2-1", 5000, "Hub"), usb_at("1-1", 480, "Hub")];
        let current = vec![usb_at("4-1", 5000, "Hub"), usb_at("3-1", 480, "Hub")];
        let removed = [group(&["usb:2-1", "usb:1-1"])];
        let added = [group(&["usb:4-1", "usb:3-1"])];
        let pairs = pair_groups(&removed, &prior, &added, &current, &no_roots());
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].previous_ids, ids(&["usb:2-1", "usb:1-1"]));

        // Member order alone cannot decide it: with the USB 2 half listed
        // first, SuperSpeed-ness still maps each half to its own kind.
        let removed = [Group {
            root: "usb:2-1".into(),
            members: ids(&["usb:1-1", "usb:2-1"]),
        }];
        let pairs = pair_groups(&removed, &prior, &added, &current, &no_roots());
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].previous_ids, ids(&["usb:2-1", "usb:1-1"]));
    }

    #[test]
    fn each_group_pairs_once_in_removed_order() {
        let prior: Vec<_> = hub_tree(2).into_iter().chain(hub_tree(5)).collect();
        let current: Vec<_> = hub_tree(4).into_iter().chain(hub_tree(6)).collect();
        let removed = [
            group(&["usb:5-1", "usb:5-1.1"]),
            group(&["usb:2-1", "usb:2-1.1"]),
        ];
        let added = [
            group(&["usb:4-1", "usb:4-1.1"]),
            group(&["usb:6-1", "usb:6-1.1"]),
        ];
        let pairs = pair_groups(&removed, &prior, &added, &current, &no_roots());
        let shape: Vec<(&str, &str)> = pairs
            .iter()
            .map(|p| (p.removed.root.as_str(), p.added.root.as_str()))
            .collect();
        assert_eq!(shape, [("usb:5-1", "usb:4-1"), ("usb:2-1", "usb:6-1")]);
        for p in &pairs {
            assert_eq!(p.previous_ids.len(), p.added.members.len());
        }
    }

    #[test]
    fn an_id_missing_from_the_snapshot_is_its_own_trailing_group() {
        let s = vec![usb("1-1", 480, "usb1-port1", "")];
        let groups = group_ids(&ids(&["usb:9-9", "usb:1-1"]), &s, &entry_parents(&s));
        let roots: Vec<_> = groups.iter().map(|g| g.root.as_str()).collect();
        assert_eq!(roots, ["usb:1-1", "usb:9-9"]);
    }

    /// A monitor entry `drm:<name>` joined to `typec_port` when given.
    fn display(name: &str, typec_port: Option<&str>) -> DeviceSummary {
        let c = crate::display::DrmConnector {
            name: name.into(),
            connector_type: "DP".into(),
            connector: "DP-1".into(),
            connector_id: None,
            enabled: Some(true),
            edid: None,
            typec_link: None,
            live: crate::display::LiveMode::Unknown,
        };
        let mut s = crate::display::summaries(&[c], &[]).remove(0);
        if let Some(d) = s.display.as_mut() {
            d.typec_port_id = typec_port.map(String::from);
        }
        s
    }

    /// A Thunderbolt router entry `tb:<route>`.
    fn tb(route: &str) -> DeviceSummary {
        DeviceSummary::from_thunderbolt_router_in(
            &crate::thunderbolt::ThunderboltRouter {
                route: route.into(),
                generation: 3,
                ..Default::default()
            },
            &crate::summary::BuildContext::default(),
        )
    }

    /// Known limitation (spec 8.2): `tb:` and `drm:` ids already name their
    /// location, so they have no location key and never pair. A Thunderbolt
    /// domain or DRM card that comes back renumbered reads as `removed` plus
    /// `added`.
    #[test]
    fn tb_and_drm_groups_never_pair() {
        assert_eq!(location_key(&tb("0-1")), None);
        assert_eq!(location_key(&display("card0-DP-1", None)), None);

        let prior = vec![tb("0-1")];
        let current = vec![tb("1-1")];
        assert_eq!(prior[0].headline, current[0].headline);
        let removed = [group(&["tb:0-1"])];
        let added = [group(&["tb:1-1"])];
        assert!(pair_groups(&removed, &prior, &added, &current, &no_roots()).is_empty());

        let prior = vec![display("card0-DP-1", None)];
        let current = vec![display("card1-DP-1", None)];
        assert_eq!(prior[0].headline, current[0].headline);
        let removed = [group(&["drm:card0-DP-1"])];
        let added = [group(&["drm:card1-DP-1"])];
        assert!(pair_groups(&removed, &prior, &added, &current, &no_roots()).is_empty());
    }

    /// A USB Ethernet adapter behind the dock's hub is a plain USB entry
    /// (its `network` section rides on it), so it folds into the dock's
    /// group with the rest of the dock.
    #[test]
    fn a_usb_ethernet_adapter_behind_a_dock_groups_under_the_dock() {
        let mut nic = usb("2-1.2", 5000, "2-1-port2", "");
        nic.network = Some(crate::net::NetAdapter {
            ifname: "enx001122334455".into(),
            ..Default::default()
        });
        let mut s = vec![typec("port0", "2-1")];
        s.extend(dock());
        s.push(nic);
        let p = entry_parents(&s);
        assert_eq!(parent(&p, "usb:2-1.2"), Some("usb:2-1"));
        let all: Vec<String> = s.iter().map(DeviceSummary::id).collect();
        let groups = group_ids(&all, &s, &p);
        assert_eq!(groups.len(), 1, "{groups:?}");
        assert_eq!(groups[0].root, "typec:port0");
        assert!(groups[0].members.contains(&"usb:2-1.2".to_string()));
    }

    /// A Thunderbolt dock: its router hangs under the Type-C port it is
    /// attached through, a daisy-chained router under the dock's router.
    #[test]
    fn thunderbolt_routers_hang_under_their_port_and_parent_router() {
        let mut port = typec("port0", "");
        port.tb_route = Some("0-1".into());
        let s = vec![port, tb("0-1"), tb("0-301"), tb("0-3")];
        let p = entry_parents(&s);
        assert_eq!(parent(&p, "tb:0-1"), Some("typec:port0"));
        assert_eq!(parent(&p, "tb:0-301"), Some("tb:0-1"));
        // A router on a host port with no joined Type-C entry stays a root.
        assert_eq!(parent(&p, "tb:0-3"), None);
        let groups = group_ids(&ids(&["typec:port0", "tb:0-1", "tb:0-301"]), &s, &p);
        assert_eq!(groups.len(), 1, "{groups:?}");
        assert_eq!(groups[0].members, ["typec:port0", "tb:0-1", "tb:0-301"]);
    }

    /// A monitor joined to a Type-C port groups with that port; an unjoined
    /// one, or one joined to a port that is no entry, stays a root.
    #[test]
    fn a_display_hangs_under_its_type_c_port() {
        let s = vec![
            typec("port0", ""),
            display("card1-DP-1", Some("typec:port0")),
            display("card1-HDMI-A-1", None),
            display("card1-DP-2", Some("typec:port9")),
        ];
        let p = entry_parents(&s);
        assert_eq!(parent(&p, "drm:card1-DP-1"), Some("typec:port0"));
        assert_eq!(parent(&p, "drm:card1-HDMI-A-1"), None);
        assert_eq!(parent(&p, "drm:card1-DP-2"), None);
        let groups = group_ids(&ids(&["typec:port0", "drm:card1-DP-1"]), &s, &p);
        assert_eq!(groups.len(), 1, "{groups:?}");
        assert_eq!(groups[0].root, "typec:port0");
    }
}
