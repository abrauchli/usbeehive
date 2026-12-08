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
pub(super) fn entry_parents(summaries: &[DeviceSummary]) -> BTreeMap<String, String> {
    // USB `bus_port` to entry id, built once.
    let usb_ids: BTreeMap<&str, String> = summaries
        .iter()
        .filter(|s| s.typec_port.is_none())
        .filter_map(|s| s.usb_device.as_ref().map(|d| (d.bus_port.as_str(), s.id())))
        .collect();

    let mut parents = BTreeMap::new();
    for s in summaries.iter().filter(|s| s.typec_port.is_none()) {
        let Some(dev) = s.usb_device.as_ref() else {
            continue;
        };
        if let Some(parent) = dev.parent_bus_port().and_then(|p| usb_ids.get(p.as_str())) {
            parents.insert(s.id(), parent.clone());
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
