//! Pure grouping of changed entries under their topmost changed ancestor.
//!
//! Devices6 folds the entries one refresh added, removed or changed into
//! one `DevicesChanged` event per group (DBUS-V6-DESIGN-SPEC 8.2): a dock
//! plugged in arrives as one event rooted at the dock, not one per device
//! inside it. [`entry_parents`] builds the child-to-parent map over one
//! snapshot's summaries and [`group_ids`] folds a list of changed ids along
//! it.
//!
//! Like [`crate::topology`], this module does no I/O and owns no data
//! beyond the id strings it returns: it reads the summary slices it is
//! handed. A parent link here is a grouping fact only. It never names the
//! culprit of a verdict, even where it comes from a firmware-described join
//! such as the USB `port/peer` companion link.

use std::collections::BTreeMap;

use crate::summary::DeviceSummary;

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
/// 3. Type-C: the top of the tree a port's partner enumerated (its
///    `partner.usb_name`, whichever half the kernel linked) hangs under the
///    Type-C entry, so a dock folds under the port it is plugged into. Tops
///    come from links 1 and 2; the first port in `summaries` wins a tree
///    two ports claim.
///
/// Links are applied in that order. No link depends on an id's kind or
/// prefix beyond reading the struct it describes: a future entry kind
/// folds in by adding a link here, [`group_ids`] stays as it is.
pub(super) fn entry_parents(summaries: &[DeviceSummary]) -> BTreeMap<String, String> {
    let usb_entries = || {
        summaries
            .iter()
            .filter_map(|s| match (&s.typec_port, &s.usb_device) {
                (None, Some(d)) => Some((s.id(), d)),
                _ => None,
            })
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
    for (id, dev) in usb_entries() {
        if parents.contains_key(&id) || dev.port_peer_id.is_empty() || dev.speed >= 5000 {
            continue;
        }
        if let Some((twin, speed)) = by_port_id.get(dev.port_peer_id.as_str()) {
            if *speed >= 5000 && *twin != id {
                parents.insert(id, twin.clone());
            }
        }
    }
    // 3. Type-C: the partner's tree top under the port. Tops are read from
    // links 1 and 2 only, so a tree an earlier port already claimed keeps
    // that port.
    let usb_links = parents.clone();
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
        let top = top_of(start, &usb_links);
        let port_id = s.id();
        if top != port_id && !parents.contains_key(top) {
            parents.insert(top.to_string(), port_id);
        }
    }
    parents
}

/// The top of `id`'s chain in `parents`, bounded by `parents.len() + 1`
/// steps so a cycle cannot loop.
fn top_of<'a>(id: &'a str, parents: &'a BTreeMap<String, String>) -> &'a str {
    let mut cur = id;
    for _ in 0..=parents.len() {
        match parents.get(cur) {
            Some(parent) => cur = parent.as_str(),
            None => break,
        }
    }
    cur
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

    #[test]
    fn an_id_missing_from_the_snapshot_is_its_own_trailing_group() {
        let s = vec![usb("1-1", 480, "usb1-port1", "")];
        let groups = group_ids(&ids(&["usb:9-9", "usb:1-1"]), &s, &entry_parents(&s));
        let roots: Vec<_> = groups.iter().map(|g| g.root.as_str()).collect();
        assert_eq!(roots, ["usb:1-1", "usb:9-9"]);
    }
}
