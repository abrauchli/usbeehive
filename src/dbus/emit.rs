//! Signal emission for the `usbeehived` daemon.
//!
//! Emission is split in two so the daemon never holds the state lock while
//! it talks to the bus:
//!
//! 1. [`plan_v5`] is pure: it turns a [`SnapshotDiff`] plus the current
//!    summaries into an ordered list of [`Signal`]s, copying every argument
//!    (headline, diagnostic text) out of the snapshot. The daemon calls it
//!    under the lock, right after `State::refresh`.
//! 2. [`send`] is async I/O: it logs and emits each planned signal. The
//!    daemon calls it after the lock guard has dropped.
//!
//! [`refresh_and_send`] runs both steps for every refresher (the hot-plug
//! thread and both `Refresh` methods) under one process-wide emission
//! order, so signals reach the bus in the order their refreshes were
//! planned.
//!
//! Signal order is the Devices5 order the daemon has always used:
//! `DeviceAdded`, `DeviceRemoved`, `DeviceChanged`, `CapabilityDegraded`,
//! `CapabilityRestored`, `DataRateDegraded`, `DataRateRestored`.
//!
//! [`plan_v6`] plans the Devices6 signals of the same refresh
//! (DBUS-V6-DESIGN-SPEC 8.1, 8.2): `DevicesChanged` `removed`, then
//! `reconnected`, then `added`, then `changed`, then one `VerdictChanged`
//! per raised, updated or cleared verdict in snapshot order. Each
//! `DevicesChanged` carries one group: the changed entries of one kind that
//! share a topmost changed ancestor, so a dock plugged in is one event, not
//! one per device. The root is that ancestor (a hub, the SuperSpeed half of
//! a USB 3 dock, or the Type-C port the dock's partner enumerated on); the
//! members are the root first, then the others in snapshot order. Unrelated
//! entries form separate groups. A replug inside one refresh (one settle
//! window) that keeps the location and the name is one `reconnected` group
//! instead of a `removed` and an `added`; every id lands in at most one
//! event of a refresh. The daemon sends the Devices5 plan first, then the
//! Devices6 plan.

use std::collections::{BTreeMap, BTreeSet};

use zbus::object_server::SignalEmitter;

use super::v6::{ov, verdict_map, Devices6Iface, SectionMap};
use super::{group, DevicesIface, State};
use crate::summary::{is_devices5_id, DeviceSummary};
use crate::sysfs::manager::SnapshotDiff;
use crate::text::escape_controls;
use crate::verdict::{Family, VerdictRef};

/// One D-Bus signal to emit, with owned arguments.
///
/// One variant per `org.usbeehive.Devices5` signal; the fields match the
/// signal arguments in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    /// `DeviceAdded (ss)`: a new device or port became visible.
    DeviceAdded {
        /// Summary id.
        id: String,
        /// The summary's headline, or the id when no summary matched.
        headline: String,
    },
    /// `DeviceRemoved (s)`: a device or port disappeared.
    DeviceRemoved {
        /// Summary id.
        id: String,
    },
    /// `DeviceChanged (s)`: a present device or port changed user-visible state.
    DeviceChanged {
        /// Summary id.
        id: String,
    },
    /// `CapabilityDegraded (iss)`: a port's charging diagnostic newly warns.
    CapabilityDegraded {
        /// Type-C port number.
        port: i32,
        /// Diagnostic headline, empty when the port has none.
        summary: String,
        /// Diagnostic detail, empty when the port has none.
        detail: String,
    },
    /// `CapabilityRestored (i)`: a port's charging warning cleared.
    CapabilityRestored {
        /// Type-C port number.
        port: i32,
    },
    /// `DataRateDegraded (sss)`: a device's data-rate assessment newly warns.
    DataRateDegraded {
        /// Summary id.
        id: String,
        /// Assessment headline, empty when the device has none.
        summary: String,
        /// Assessment detail, empty when the device has none.
        detail: String,
    },
    /// `DataRateRestored (s)`: a device's data-rate warning cleared.
    DataRateRestored {
        /// Summary id.
        id: String,
    },
    /// Devices6 `VerdictChanged (sssa{sv})` (spec 8.1).
    VerdictChanged {
        /// Entry id.
        id: String,
        /// Family token (spec 4.41).
        family: String,
        /// `raised`, `updated` or `cleared` (spec 4.44).
        change: String,
        /// The verdict envelope (spec 7.1); for `cleared`, the last verdict
        /// with its last `since_generation`.
        verdict: SectionMap,
    },
    /// Devices6 `DevicesChanged (ussa(ss)a{sv})` (spec 8.2).
    DevicesChanged {
        /// The `Generation` after the refresh.
        generation: u32,
        /// `added`, `removed`, `changed` or `reconnected` (spec 4.45).
        kind: String,
        /// The group root: the topmost changed ancestor of every member.
        root_id: String,
        /// `(id, headline)` of every member: the root first, then the
        /// others in snapshot order.
        members: Vec<(String, String)>,
        /// `notable` (`b`) and `reason` (`s`, spec 4.46); for `reconnected`
        /// also `previous_ids` (`as`): the id each member had before,
        /// parallel to `members` (spec 8.2). Other kinds carry no
        /// `previous_ids`.
        detail: SectionMap,
    },
}

/// What triggered the refresh behind a Devices6 plan (spec 4.46 `reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// udev events: `hotplug` for added and removed entries,
    /// `state_change` for changed ones.
    Hotplug,
    /// A timer refresh: `state_change` for every event.
    Timer,
    /// A client `Refresh` call on either interface: `refresh`.
    Method,
}

impl Origin {
    /// `reason` of an `added`, `removed` or `reconnected` event.
    fn membership_reason(self) -> &'static str {
        match self {
            Origin::Hotplug => "hotplug",
            Origin::Timer => "state_change",
            Origin::Method => "refresh",
        }
    }

    /// `reason` of a `changed` event.
    fn change_reason(self) -> &'static str {
        match self {
            Origin::Hotplug | Origin::Timer => "state_change",
            Origin::Method => "refresh",
        }
    }
}

/// Everything [`plan_v6`] reads from [`State`], borrowed.
struct V6View<'a> {
    current: &'a [DeviceSummary],
    prior: &'a [DeviceSummary],
    generation: u32,
    since: &'a BTreeMap<(String, Family), u32>,
    prior_since: &'a BTreeMap<(String, Family), u32>,
    /// The refresh fell inside the suspend and resume window
    /// (`State::resumed`).
    resumed: bool,
    /// Bus numbers of the kernel root hubs (`usbN`) in the current snapshot.
    /// Root hubs are not entries, so this is how pairing tells an idle bus
    /// from a gone one.
    live_root_buses: BTreeSet<u32>,
}

/// Plan the Devices6 signals for `diff`, the diff `state.refresh()` just
/// returned.
///
/// Pure: no locking, no I/O. Reads the current summaries, `state.prior`
/// (removed headlines, cleared verdicts), `state.generation`,
/// `state.verdict_since`, `state.prior_since` and `state.resumed`: inside
/// the resume window every `DevicesChanged` carries `reason` `resume` and
/// `notable` false (D-04), whatever `origin` says. A diff without
/// [`SnapshotDiff::has_generation_events`] plans nothing. The initial
/// enumeration emits nothing either (spec 8.2, no replay): callers skip
/// the plan of the refresh that set the generation to `1`.
pub fn plan_v6(state: &State, diff: &SnapshotDiff, origin: Origin) -> Vec<Signal> {
    plan_v6_view(
        &V6View {
            current: state.manager.devices(),
            prior: &state.prior.summaries,
            generation: state.generation,
            since: &state.verdict_since,
            prior_since: &state.prior_since,
            resumed: state.resumed,
            live_root_buses: state
                .manager
                .usb_devices()
                .iter()
                .filter(|d| d.is_root_hub)
                .map(|d| d.bus_num)
                .collect(),
        },
        diff,
        origin,
    )
}

/// The Devices6 plan over `view`.
///
/// `DevicesChanged` events go out as `removed`, `reconnected`, `added`,
/// `changed` (spec 8.2), and every id is placed once, in the first of
/// those kinds that claims it (a `consumed` set): an id both re-enumerated
/// and state-changed is a `reconnected` only.
///
/// `diff.reenumerated` (same id, new USB address) splits by headline: ids
/// whose headline is the same before and after group into `reconnected`
/// events whose `previous_ids` equal the member ids (the location kept its
/// id); ids whose headline changed join `diff.state_changed` as `changed`
/// (D-07). Removed and added groups that [`group::pair_groups`] pairs (the
/// same tree back under new bus numbers) follow as `reconnected` events
/// whose `previous_ids` name the old ids, and leave `removed` and `added`.
///
/// Verdicts of a paired new id compare with its previous self (spec 12(c),
/// Pitfall 6): a `raised` change is skipped when the paired previous id
/// carried a verdict of the same family with an equal
/// [`VerdictRef::key`] in `view.prior`. Any other verdict of the new id is
/// published as usual.
fn plan_v6_view(view: &V6View<'_>, diff: &SnapshotDiff, origin: Origin) -> Vec<Signal> {
    if !diff.has_generation_events() {
        return Vec::new();
    }
    let find = |list: &'_ [DeviceSummary], id: &str| -> Option<usize> {
        list.iter().position(|s| s.id() == id)
    };
    let headline = |list: &'_ [DeviceSummary], id: &str| -> Option<String> {
        find(list, id).map(|i| list[i].headline.clone())
    };
    let prior_parents = group::entry_parents(view.prior);
    let current_parents = group::entry_parents(view.current);
    let (membership_reason, change_reason) = reasons(origin, view.resumed);
    let event = |kind: &str,
                 g: &group::Group,
                 list: &[DeviceSummary],
                 reason: &str,
                 previous_ids: Option<&[String]>|
     -> Signal {
        let summary_of = |id: &str| find(list, id).map(|i| &list[i]);
        let members = g
            .members
            .iter()
            .map(|id| {
                let headline = summary_of(id).map_or_else(|| id.clone(), |s| s.headline.clone());
                (id.clone(), headline)
            })
            .collect();
        // `changed` and `reconnected` are never notable, and nothing is
        // inside the resume window (D-03).
        let notable =
            !view.resumed && matches!(kind, "added" | "removed") && is_notable(summary_of(&g.root));
        let mut detail = SectionMap::new();
        if let Some(v) = ov(notable) {
            detail.insert("notable".into(), v);
        }
        if let Some(v) = previous_ids.and_then(|ids| ov(ids.to_vec())) {
            detail.insert("previous_ids".into(), v);
        }
        if let Some(v) = ov(reason) {
            detail.insert("reason".into(), v);
        }
        Signal::DevicesChanged {
            generation: view.generation,
            kind: kind.into(),
            root_id: g.root.clone(),
            members,
            detail,
        }
    };

    // Same-id re-enumerations: an unchanged headline is a reconnect, a
    // changed one a rename reported as `changed` (D-07).
    let (reconnects, renamed): (Vec<String>, Vec<String>) =
        diff.reenumerated.iter().cloned().partition(|id| {
            let before = headline(view.prior, id);
            before.is_some() && before == headline(view.current, id)
        });

    // A removed group and an added group that are one tree under new ids
    // (a dock back on new bus numbers) pair into one `reconnected` event;
    // their ids are placed there, never in `removed` or `added` (D-07).
    let pairs = group::pair_groups(
        &group::group_ids(&diff.removed, view.prior, &prior_parents),
        view.prior,
        &group::group_ids(&diff.added, view.current, &current_parents),
        view.current,
        &view.live_root_buses,
    );
    let previous_of: BTreeMap<&str, &str> = pairs
        .iter()
        .flat_map(|p| p.added.members.iter().zip(&p.previous_ids))
        .map(|(id, prev)| (id.as_str(), prev.as_str()))
        .collect();

    let mut signals = Vec::new();
    let mut consumed: BTreeSet<String> = pairs
        .iter()
        .flat_map(|p| p.removed.members.iter().chain(&p.added.members))
        .cloned()
        .collect();
    let unplaced = |ids: &mut dyn Iterator<Item = &String>, consumed: &BTreeSet<String>| {
        let mut seen = BTreeSet::new();
        ids.filter(|id| !consumed.contains(*id) && seen.insert(id.as_str()))
            .cloned()
            .collect::<Vec<String>>()
    };

    let removed = unplaced(&mut diff.removed.iter(), &consumed);
    for g in group::group_ids(&removed, view.prior, &prior_parents) {
        signals.push(event("removed", &g, view.prior, membership_reason, None));
        consumed.extend(g.members);
    }
    let reconnects = unplaced(&mut reconnects.iter(), &consumed);
    for g in group::group_ids(&reconnects, view.current, &current_parents) {
        signals.push(event(
            "reconnected",
            &g,
            view.current,
            membership_reason,
            Some(&g.members),
        ));
        consumed.extend(g.members);
    }
    for p in &pairs {
        signals.push(event(
            "reconnected",
            &p.added,
            view.current,
            membership_reason,
            Some(&p.previous_ids),
        ));
    }
    let added = unplaced(&mut diff.added.iter(), &consumed);
    for g in group::group_ids(&added, view.current, &current_parents) {
        signals.push(event("added", &g, view.current, membership_reason, None));
        consumed.extend(g.members);
    }
    let changed = unplaced(&mut diff.state_changed.iter().chain(&renamed), &consumed);
    for g in group::group_ids(&changed, view.current, &current_parents) {
        signals.push(event("changed", &g, view.current, change_reason, None));
        consumed.extend(g.members);
    }

    // A paired new id compares with its previous self (Pitfall 6): its
    // previous id carried a verdict of the same family with an equal key.
    let carried_before = |id: &str, v: &VerdictRef| -> bool {
        previous_of
            .get(id)
            .and_then(|prev| find(view.prior, prev))
            .is_some_and(|i| {
                view.prior[i]
                    .verdicts()
                    .iter()
                    .any(|old| old.family == v.family && old.key() == v.key())
            })
    };

    // Verdict transitions, re-ordered into snapshot order, then family
    // order. A removed entry is not in `current`, so it gets no `cleared`.
    let mut transitions: BTreeMap<(&str, Family), &'static str> = BTreeMap::new();
    for (list, change) in [
        (&diff.verdict_raised, "raised"),
        (&diff.verdict_updated, "updated"),
        (&diff.verdict_cleared, "cleared"),
    ] {
        // A raised-only family (`fault`) never fires `cleared` (spec 8.1).
        for c in list
            .iter()
            .filter(|c| change != "cleared" || !c.family.is_raised_only())
        {
            transitions.insert((c.id.as_str(), c.family), change);
        }
    }
    for s in view.current {
        let id = s.id();
        let changes: Vec<(Family, &'static str)> = Family::ALL
            .iter()
            .filter_map(|f| transitions.get(&(id.as_str(), *f)).map(|c| (*f, *c)))
            .collect();
        if changes.is_empty() {
            continue;
        }
        let now = s.verdicts();
        let before = find(view.prior, &id).map(|i| view.prior[i].verdicts());
        for (family, change) in changes {
            let key = (id.clone(), family);
            let found = if change == "cleared" {
                before
                    .as_ref()
                    .and_then(|vs| vs.iter().find(|v| v.family == family))
                    .map(|v| (v, view.prior_since.get(&key)))
            } else {
                now.iter()
                    .find(|v| v.family == family)
                    .filter(|v| change != "raised" || !carried_before(&id, v))
                    .map(|v| (v, view.since.get(&key)))
            };
            if let Some((v, since)) = found {
                signals.push(Signal::VerdictChanged {
                    id: id.clone(),
                    family: family.wire_token().into(),
                    change: change.into(),
                    verdict: verdict_map(v, since.copied().unwrap_or(view.generation)),
                });
            }
        }
    }
    signals
}

/// `reason` of membership events (`added`, `removed`, `reconnected`) and of
/// `changed` events: `resume` for every kind inside the resume window
/// (D-04, D-13), else the [`Origin`] reasons.
fn reasons(origin: Origin, resumed: bool) -> (&'static str, &'static str) {
    if resumed {
        ("resume", "resume")
    } else {
        (origin.membership_reason(), origin.change_reason())
    }
}

/// `notable` of an added or removed entry: `false` when its port is
/// hardwired (a hub or device built into the host or a dock), `true`
/// otherwise.
fn is_notable(s: Option<&DeviceSummary>) -> bool {
    !s.and_then(|s| s.usb_device.as_ref())
        .is_some_and(|d| d.port_connect_type == "hardwired")
}

/// Plan the Devices5 signals for `diff`, reading argument text from
/// `current` (the summaries of the snapshot the diff ends at).
///
/// Pure: no locking, no I/O. An empty diff plans no signal. Ids that are
/// not on Devices5 ([`is_devices5_id`]: the `tb:` and `drm:` entries) plan
/// nothing.
pub fn plan_v5(current: &[DeviceSummary], diff: &SnapshotDiff) -> Vec<Signal> {
    let by_id = |id: &str| current.iter().find(|s| s.id() == id);
    let on_v5 = |id: &&String| is_devices5_id(id);
    let mut signals = Vec::new();

    for id in diff.added.iter().filter(on_v5) {
        let headline = by_id(id)
            .map(|s| s.headline.clone())
            .unwrap_or_else(|| id.clone());
        signals.push(Signal::DeviceAdded {
            id: id.clone(),
            headline,
        });
    }
    for id in diff.removed.iter().filter(on_v5) {
        signals.push(Signal::DeviceRemoved { id: id.clone() });
    }
    for id in diff.changed.iter().filter(on_v5) {
        signals.push(Signal::DeviceChanged { id: id.clone() });
    }
    for &port in &diff.newly_degraded {
        let (summary, detail) = current
            .iter()
            .find(|s| s.typec_port.as_ref().is_some_and(|p| p.port_number == port))
            .and_then(|s| {
                s.charging_diag
                    .as_ref()
                    .map(|d| (d.summary.clone(), d.detail.clone()))
            })
            .unwrap_or_default();
        signals.push(Signal::CapabilityDegraded {
            port,
            summary,
            detail,
        });
    }
    for &port in &diff.resolved {
        signals.push(Signal::CapabilityRestored { port });
    }
    // Data-rate warnings are keyed on the summary id, not a port number:
    // the device is typically a plain USB device behind a hub.
    for id in diff.newly_rate_degraded.iter().filter(on_v5) {
        let (summary, detail) = by_id(id)
            .and_then(|s| {
                s.data_rate
                    .as_ref()
                    .map(|d| (d.summary.clone(), d.detail.clone()))
            })
            .unwrap_or_default();
        signals.push(Signal::DataRateDegraded {
            id: id.clone(),
            summary,
            detail,
        });
    }
    for id in diff.rate_restored.iter().filter(on_v5) {
        signals.push(Signal::DataRateRestored { id: id.clone() });
    }
    signals
}

/// Log and emit `signals` in order on `emitter`.
///
/// The emitter is bound to the connection and the object path, not to an
/// interface, so one emitter sends both the Devices5 and the Devices6
/// signals. A failed emission is logged and does not stop the remaining
/// signals. Device-supplied text is escaped in the log, which may be a
/// terminal; the signals carry it raw.
pub async fn send(emitter: &SignalEmitter<'_>, signals: &[Signal]) {
    for signal in signals {
        let (name, result) = match signal {
            Signal::DeviceAdded { id, headline } => {
                eprintln!("usbeehived: + {id} ({})", escape_controls(headline));
                (
                    "device_added",
                    DevicesIface::device_added(emitter, id.clone(), headline.clone()).await,
                )
            }
            Signal::DeviceRemoved { id } => {
                eprintln!("usbeehived: - {id}");
                (
                    "device_removed",
                    DevicesIface::device_removed(emitter, id.clone()).await,
                )
            }
            Signal::DeviceChanged { id } => {
                eprintln!("usbeehived: ~ {id} changed");
                (
                    "device_changed",
                    DevicesIface::device_changed(emitter, id.clone()).await,
                )
            }
            Signal::CapabilityDegraded {
                port,
                summary,
                detail,
            } => {
                eprintln!(
                    "usbeehived: ! port {port} degraded — {}",
                    escape_controls(summary)
                );
                (
                    "capability_degraded",
                    DevicesIface::capability_degraded(
                        emitter,
                        *port,
                        summary.clone(),
                        detail.clone(),
                    )
                    .await,
                )
            }
            Signal::CapabilityRestored { port } => {
                eprintln!("usbeehived: ✓ port {port} restored");
                (
                    "capability_restored",
                    DevicesIface::capability_restored(emitter, *port).await,
                )
            }
            Signal::DataRateDegraded {
                id,
                summary,
                detail,
            } => {
                eprintln!(
                    "usbeehived: ! {id} data rate degraded — {}",
                    escape_controls(summary)
                );
                (
                    "data_rate_degraded",
                    DevicesIface::data_rate_degraded(
                        emitter,
                        id.clone(),
                        summary.clone(),
                        detail.clone(),
                    )
                    .await,
                )
            }
            Signal::DataRateRestored { id } => {
                eprintln!("usbeehived: ✓ {id} data rate restored");
                (
                    "data_rate_restored",
                    DevicesIface::data_rate_restored(emitter, id.clone()).await,
                )
            }
            Signal::DevicesChanged {
                generation,
                kind,
                root_id,
                members,
                detail,
            } => {
                eprintln!("usbeehived: v6 {kind} {root_id} (generation {generation})");
                (
                    "devices_changed",
                    Devices6Iface::devices_changed(
                        emitter,
                        *generation,
                        kind.clone(),
                        root_id.clone(),
                        members.clone(),
                        detail.clone(),
                    )
                    .await,
                )
            }
            Signal::VerdictChanged {
                id,
                family,
                change,
                verdict,
            } => {
                eprintln!("usbeehived: v6 {id} {family} verdict {change}");
                (
                    "verdict_changed",
                    Devices6Iface::verdict_changed(
                        emitter,
                        id.clone(),
                        family.clone(),
                        change.clone(),
                        verdict.clone(),
                    )
                    .await,
                )
            }
        };
        if let Err(e) = result {
            eprintln!("usbeehived: {name} emit failed: {e}");
        }
    }
}

/// Serializes every refresh-plan-send sequence in the process (WR-01).
///
/// Every refresher (the hot-plug thread, Devices5 `Refresh` and Devices6
/// `Refresh`) takes it before the state lock and holds it through
/// [`send`], so signals reach the bus in the order their refreshes were
/// planned. It is an async mutex: holding it across the `.await` of
/// [`send`] never blocks the zbus executor, and the `std` state lock is
/// never held across an `.await`.
static EMISSION: async_lock::Mutex<()> = async_lock::Mutex::new(());

/// Refresh and plan under `state`'s lock, then send the planned signals
/// on `emitter` after that lock has dropped, in planning order across
/// every refresher.
///
/// `plan` runs with the state locked and returns the signals to send and
/// the caller's result. While one refresher sends, the next one waits
/// before it refreshes, so a later generation's signals can never overtake
/// an earlier one's.
pub async fn refresh_and_send<R>(
    state: &std::sync::Mutex<State>,
    emitter: &SignalEmitter<'_>,
    plan: impl FnOnce(&mut State) -> (Vec<Signal>, R),
) -> R {
    in_emission_order(state, plan, |signals| async move {
        send(emitter, &signals).await;
    })
    .await
}

/// [`refresh_and_send`] with the send step injected, so the ordering can
/// be tested without a bus.
async fn in_emission_order<T, R, F, Fut>(
    state: &std::sync::Mutex<T>,
    plan: impl FnOnce(&mut T) -> (Vec<Signal>, R),
    send_planned: F,
) -> R
where
    F: FnOnce(Vec<Signal>) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let _order = EMISSION.lock().await;
    let (signals, result) = {
        let mut guard = state.lock().expect("state mutex poisoned");
        plan(&mut guard)
    };
    if !signals.is_empty() {
        send_planned(signals).await;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    use crate::bos::{DataRateAssessment, DataRateVerdict};

    /// WR-01: a refresh planned while an earlier refresh is still sending
    /// waits for that send, so its signals can never overtake the earlier
    /// ones on the bus.
    #[test]
    fn sends_follow_planning_order_across_refreshers() {
        let state = Arc::new(Mutex::new(0u32));
        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let (planned_tx, planned_rx) = mpsc::channel();
        let marker = |id: &str| vec![Signal::DeviceRemoved { id: id.to_string() }];

        // First refresher: plans generation 1, then sends slowly.
        let (s, l) = (state.clone(), log.clone());
        let first = thread::spawn(move || {
            zbus::block_on(in_emission_order(
                &s,
                |g| {
                    *g += 1;
                    planned_tx.send(()).unwrap();
                    (marker("x"), *g)
                },
                |_| async move {
                    thread::sleep(Duration::from_millis(100));
                    l.lock().unwrap().push("sent 1".into());
                },
            ))
        });

        // Second refresher: starts once the first has planned.
        planned_rx.recv().unwrap();
        let l = log.clone();
        let second = zbus::block_on(in_emission_order(
            &state,
            |g| {
                *g += 1;
                (marker("x"), *g)
            },
            |_| async move {
                l.lock().unwrap().push("sent 2".into());
            },
        ));

        assert_eq!(first.join().unwrap(), 1);
        assert_eq!(second, 2);
        assert_eq!(*log.lock().unwrap(), ["sent 1", "sent 2"]);
    }
    use crate::diagnostic::{Bottleneck, ChargingDiagnostic};
    use crate::typec::{TypeCPartner, TypeCPort};
    use crate::usb::UsbDevice;

    fn usb(bus_port: &str, product: &str) -> DeviceSummary {
        DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: bus_port.into(),
            product: product.into(),
            ..Default::default()
        })
    }

    fn typec(port_number: i32) -> DeviceSummary {
        DeviceSummary::from_typec_port(
            &TypeCPort {
                port_number,
                port_name: format!("port{port_number}"),
                partner: Some(TypeCPartner::default()),
                ..Default::default()
            },
            None,
            None,
            None,
        )
    }

    fn diag(summary: &str, detail: &str) -> ChargingDiagnostic {
        ChargingDiagnostic {
            bottleneck: Bottleneck::CableLimit,
            summary: summary.into(),
            detail: detail.into(),
            is_warning: true,
        }
    }

    fn rate(summary: &str, detail: &str) -> DataRateAssessment {
        DataRateAssessment {
            verdict: DataRateVerdict::Degraded,
            negotiated_mbps: 480,
            capable_mbps: 5000,
            functional_floor_mbps: 5000,
            capable_gen: String::new(),
            summary: summary.into(),
            detail: detail.into(),
            is_warning: true,
            culprit: crate::verdict::Culprit::Unknown,
            limiting_hub_id: None,
            limiting_hub_mbps: None,
            companion_missing: false,
        }
    }

    fn full_diff() -> SnapshotDiff {
        SnapshotDiff {
            added: vec!["usb:1-1".into()],
            removed: vec!["usb:2-2".into()],
            changed: vec!["typec:0".into()],
            newly_degraded: vec![0],
            resolved: vec![1],
            newly_rate_degraded: vec!["usb:1-1".into()],
            rate_restored: vec!["usb:3-3".into()],
            ..Default::default()
        }
    }

    /// D-08: Devices5 never hears of a display entry, added, removed or
    /// changed.
    #[test]
    fn plan_v5_skips_display_ids() {
        let diff = SnapshotDiff {
            added: vec!["drm:card1-HDMI-A-1".into(), "usb:1-1".into()],
            removed: vec!["drm:card0-DP-1".into()],
            changed: vec!["drm:card1-HDMI-A-1".into()],
            ..Default::default()
        };
        assert_eq!(
            plan_v5(&[usb("1-1", "Webcam")], &diff),
            vec![Signal::DeviceAdded {
                id: "usb:1-1".into(),
                headline: "Webcam".into(),
            }]
        );
    }

    #[test]
    fn full_diff_plans_seven_signals_in_devices5_order() {
        let mut cam = usb("1-1", "Webcam");
        cam.data_rate = Some(rate("Running below its rated speed", "Linked at 480 Mbps"));
        let mut port0 = typec(0);
        port0.charging_diag = Some(diag("Cable is limiting", "Cable rated for 60W"));
        let current = vec![cam, port0];

        let signals = plan_v5(&current, &full_diff());
        assert_eq!(
            signals,
            vec![
                Signal::DeviceAdded {
                    id: "usb:1-1".into(),
                    headline: "Webcam".into(),
                },
                Signal::DeviceRemoved {
                    id: "usb:2-2".into()
                },
                Signal::DeviceChanged {
                    id: "typec:0".into()
                },
                Signal::CapabilityDegraded {
                    port: 0,
                    summary: "Cable is limiting".into(),
                    detail: "Cable rated for 60W".into(),
                },
                Signal::CapabilityRestored { port: 1 },
                Signal::DataRateDegraded {
                    id: "usb:1-1".into(),
                    summary: "Running below its rated speed".into(),
                    detail: "Linked at 480 Mbps".into(),
                },
                Signal::DataRateRestored {
                    id: "usb:3-3".into()
                },
            ]
        );
    }

    #[test]
    fn plan_v5_skips_tb_ids() {
        let dock = DeviceSummary::from_thunderbolt_router_in(
            &crate::thunderbolt::ThunderboltRouter {
                route: "0-1".into(),
                generation: 3,
                ..Default::default()
            },
            &crate::summary::BuildContext::default(),
        );
        let diff = SnapshotDiff {
            added: vec!["tb:0-1".into(), "usb:1-1".into()],
            removed: vec!["tb:0-3".into()],
            changed: vec!["tb:0-301".into()],
            ..Default::default()
        };
        assert_eq!(
            plan_v5(&[dock, usb("1-1", "Webcam")], &diff),
            vec![Signal::DeviceAdded {
                id: "usb:1-1".into(),
                headline: "Webcam".into(),
            }]
        );
    }

    #[test]
    fn device_added_falls_back_to_the_id_without_a_summary() {
        let diff = SnapshotDiff {
            added: vec!["usb:9-9".into()],
            ..Default::default()
        };
        assert_eq!(
            plan_v5(&[usb("1-1", "Webcam")], &diff),
            vec![Signal::DeviceAdded {
                id: "usb:9-9".into(),
                headline: "usb:9-9".into(),
            }]
        );
    }

    #[test]
    fn degraded_signals_carry_empty_text_without_a_diagnostic() {
        let diff = SnapshotDiff {
            newly_degraded: vec![0, 5],
            newly_rate_degraded: vec!["usb:1-1".into(), "usb:7-7".into()],
            ..Default::default()
        };
        // Port 0 and usb:1-1 exist but carry no diagnostic; port 5 and
        // usb:7-7 do not exist at all.
        let current = vec![typec(0), usb("1-1", "Webcam")];
        let empty_port = |port| Signal::CapabilityDegraded {
            port,
            summary: String::new(),
            detail: String::new(),
        };
        let empty_rate = |id: &str| Signal::DataRateDegraded {
            id: id.into(),
            summary: String::new(),
            detail: String::new(),
        };
        assert_eq!(
            plan_v5(&current, &diff),
            vec![
                empty_port(0),
                empty_port(5),
                empty_rate("usb:1-1"),
                empty_rate("usb:7-7"),
            ]
        );
    }

    #[test]
    fn capability_degraded_reads_the_matching_port_only() {
        let mut port0 = typec(0);
        port0.charging_diag = Some(diag("port zero", "zero detail"));
        let mut port1 = typec(1);
        port1.charging_diag = Some(diag("port one", "one detail"));
        let diff = SnapshotDiff {
            newly_degraded: vec![1],
            ..Default::default()
        };
        assert_eq!(
            plan_v5(&[port0, port1], &diff),
            vec![Signal::CapabilityDegraded {
                port: 1,
                summary: "port one".into(),
                detail: "one detail".into(),
            }]
        );
    }

    #[test]
    fn empty_diff_plans_no_signal() {
        assert!(plan_v5(&[usb("1-1", "Webcam")], &SnapshotDiff::default()).is_empty());
    }

    // --- Devices6 ---------------------------------------------------------

    use crate::verdict::{VerdictChange, VerdictRef};
    use zbus::Variant;

    fn change(id: &str, family: Family, v: &VerdictRef) -> VerdictChange {
        VerdictChange {
            id: id.into(),
            family,
            key: v.key(),
        }
    }

    fn verdict(s: &DeviceSummary, family: Family) -> VerdictRef {
        s.verdicts()
            .into_iter()
            .find(|v| v.family == family)
            .expect("verdict")
    }

    /// Current: a webcam with a degraded data rate (added), port 0
    /// (state changed) and port 1, whose charging warning cleared. Prior:
    /// a removed device with its own verdict, port 0, and port 1 still
    /// warning.
    struct Fixture {
        current: Vec<DeviceSummary>,
        prior: Vec<DeviceSummary>,
        since: BTreeMap<(String, Family), u32>,
        prior_since: BTreeMap<(String, Family), u32>,
        diff: SnapshotDiff,
    }

    fn fixture() -> Fixture {
        let mut cam = usb("1-1", "Webcam");
        cam.data_rate = Some(rate("Running below its rated speed", "Linked at 480 Mbps"));
        let mut old = usb("3-3", "Old drive");
        old.data_rate = Some(rate("old", "old"));
        let mut port1_before = typec(1);
        port1_before.charging_diag = Some(diag("Cable is limiting", "Cable rated for 60W"));

        let cam_rate = verdict(&cam, Family::DataRate);
        let port1_charging = verdict(&port1_before, Family::Charging);
        let diff = SnapshotDiff {
            added: vec!["usb:1-1".into()],
            removed: vec!["usb:3-3".into()],
            changed: vec!["typec:port0".into()],
            state_changed: vec!["typec:port0".into()],
            verdict_raised: vec![change("usb:1-1", Family::DataRate, &cam_rate)],
            verdict_cleared: vec![change("typec:port1", Family::Charging, &port1_charging)],
            ..Default::default()
        };
        let mut since = BTreeMap::new();
        since.insert(("usb:1-1".to_string(), Family::DataRate), 5);
        let mut prior_since = BTreeMap::new();
        prior_since.insert(("typec:port1".to_string(), Family::Charging), 2);
        prior_since.insert(("usb:3-3".to_string(), Family::DataRate), 1);
        Fixture {
            current: vec![cam, typec(0), typec(1)],
            prior: vec![old, typec(0), port1_before],
            since,
            prior_since,
            diff,
        }
    }

    fn plan(f: &Fixture, origin: Origin) -> Vec<Signal> {
        plan_v6_view(
            &V6View {
                current: &f.current,
                prior: &f.prior,
                generation: 5,
                since: &f.since,
                prior_since: &f.prior_since,
                resumed: false,
                live_root_buses: BTreeSet::new(),
            },
            &f.diff,
            origin,
        )
    }

    fn detail(notable: bool, reason: &str) -> SectionMap {
        let mut d = SectionMap::new();
        d.insert("notable".into(), ov(notable).unwrap());
        d.insert("reason".into(), ov(reason).unwrap());
        d
    }

    fn devices_changed(kind: &str, id: &str, headline: &str, detail: SectionMap) -> Signal {
        Signal::DevicesChanged {
            generation: 5,
            kind: kind.into(),
            root_id: id.into(),
            members: vec![(id.into(), headline.into())],
            detail,
        }
    }

    #[test]
    fn v6_plan_orders_removed_added_changed_then_verdicts() {
        let f = fixture();
        let cam_rate = verdict(&f.current[0], Family::DataRate);
        let port1_charging = verdict(&f.prior[2], Family::Charging);
        assert_eq!(
            plan(&f, Origin::Hotplug),
            vec![
                // Removed: headline from the prior snapshot.
                devices_changed("removed", "usb:3-3", "Old drive", detail(true, "hotplug")),
                devices_changed("added", "usb:1-1", "Webcam", detail(true, "hotplug")),
                // `changed` is never notable.
                devices_changed(
                    "changed",
                    "typec:port0",
                    &f.current[1].headline,
                    detail(false, "state_change")
                ),
                Signal::VerdictChanged {
                    id: "usb:1-1".into(),
                    family: "data_rate".into(),
                    change: "raised".into(),
                    verdict: verdict_map(&cam_rate, 5),
                },
                // Cleared: the last verdict with its last since_generation.
                Signal::VerdictChanged {
                    id: "typec:port1".into(),
                    family: "charging".into(),
                    change: "cleared".into(),
                    verdict: verdict_map(&port1_charging, 2),
                },
            ]
        );
    }

    #[test]
    fn v6_verdicts_follow_snapshot_order_not_list_order() {
        let mut f = fixture();
        // Port 1 now comes first in the snapshot.
        f.current.rotate_left(2);
        let kinds: Vec<String> = plan(&f, Origin::Hotplug)
            .into_iter()
            .filter_map(|s| match s {
                Signal::VerdictChanged { id, change, .. } => Some(format!("{change} {id}")),
                _ => None,
            })
            .collect();
        assert_eq!(kinds, ["cleared typec:port1", "raised usb:1-1"]);
    }

    #[test]
    fn v6_reason_follows_the_origin() {
        let f = fixture();
        let reasons = |origin| -> Vec<(String, Variant<'static>)> {
            plan(&f, origin)
                .into_iter()
                .filter_map(|s| match s {
                    Signal::DevicesChanged { kind, detail, .. } => {
                        Some((kind, (*detail["reason"]).try_clone().unwrap()))
                    }
                    _ => None,
                })
                .collect()
        };
        let r = |k: &str, v: &str| (k.to_string(), Variant::from(v.to_string()));
        assert_eq!(
            reasons(Origin::Timer),
            [
                r("removed", "state_change"),
                r("added", "state_change"),
                r("changed", "state_change")
            ]
        );
        assert_eq!(
            reasons(Origin::Method),
            [
                r("removed", "refresh"),
                r("added", "refresh"),
                r("changed", "refresh")
            ]
        );
    }

    #[test]
    fn v6_hardwired_entries_are_not_notable() {
        let mut f = fixture();
        f.current[0].usb_device.as_mut().unwrap().port_connect_type = "hardwired".into();
        let added = plan(&f, Origin::Hotplug)
            .into_iter()
            .find(|s| matches!(s, Signal::DevicesChanged { kind, .. } if kind == "added"))
            .unwrap();
        let Signal::DevicesChanged { detail, .. } = added else {
            unreachable!()
        };
        assert_eq!(*detail["notable"], Variant::Bool(false));
    }

    #[test]
    fn v6_removed_entry_gets_no_verdict_signal() {
        let mut f = fixture();
        // Even a (malformed) cleared transition for the removed id is not
        // published: removal is its only signal.
        let old_rate = verdict(&f.prior[0], Family::DataRate);
        f.diff
            .verdict_cleared
            .push(change("usb:3-3", Family::DataRate, &old_rate));
        assert!(!plan(&f, Origin::Hotplug)
            .iter()
            .any(|s| matches!(s, Signal::VerdictChanged { id, .. } if id == "usb:3-3")));
    }

    #[test]
    fn v6_diff_without_generation_events_plans_nothing() {
        let mut f = fixture();
        f.diff = SnapshotDiff::default();
        assert!(plan(&f, Origin::Hotplug).is_empty());
        // `changed` alone (only the Devices5 `usb_link_verdict` moved).
        f.diff.changed = vec!["usb:1-1".into()];
        f.diff.newly_rate_degraded = vec!["usb:1-1".into()];
        assert!(plan(&f, Origin::Hotplug).is_empty());
    }

    #[test]
    fn v6_updated_verdict_carries_the_new_envelope_and_since() {
        let mut f = fixture();
        let cam_rate = verdict(&f.current[0], Family::DataRate);
        f.diff = SnapshotDiff {
            verdict_updated: vec![change("usb:1-1", Family::DataRate, &cam_rate)],
            ..Default::default()
        };
        assert_eq!(
            plan(&f, Origin::Hotplug),
            vec![Signal::VerdictChanged {
                id: "usb:1-1".into(),
                family: "data_rate".into(),
                change: "updated".into(),
                verdict: verdict_map(&cam_rate, 5),
            }]
        );
    }

    #[test]
    fn v6_cleared_raised_only_verdict_plans_no_verdict_changed() {
        let mut f = fixture();
        let baseline = plan(&f, Origin::Hotplug);
        let charging = verdict(&f.prior[2], Family::Charging);
        f.diff.verdict_cleared.push(VerdictChange {
            family: Family::Fault,
            ..change("typec:port1", Family::Charging, &charging)
        });
        let signals = plan(&f, Origin::Hotplug);
        assert!(!signals
            .iter()
            .any(|s| matches!(s, Signal::VerdictChanged { family, .. } if family == "fault")));
        assert_eq!(signals, baseline);

        // A diff whose only content is that transition plans nothing.
        f.diff = SnapshotDiff {
            verdict_cleared: vec![VerdictChange {
                family: Family::Fault,
                ..change("typec:port1", Family::Charging, &charging)
            }],
            ..Default::default()
        };
        assert!(plan(&f, Origin::Hotplug).is_empty());
    }

    /// D-04, D-13: a refresh inside the resume window reports every
    /// `DevicesChanged` with `reason` `resume` and `notable` false, whatever
    /// the origin; the signals are otherwise the same, in the same order.
    #[test]
    fn v6_resumed_refresh_reports_reason_resume_and_nothing_notable() {
        let f = fixture();
        for origin in [Origin::Hotplug, Origin::Timer, Origin::Method] {
            let resumed = plan_v6_view(
                &V6View {
                    current: &f.current,
                    prior: &f.prior,
                    generation: 5,
                    since: &f.since,
                    prior_since: &f.prior_since,
                    resumed: true,
                    live_root_buses: BTreeSet::new(),
                },
                &f.diff,
                origin,
            );
            let plain = plan(&f, origin);
            assert_eq!(resumed.len(), plain.len());
            let mut events = 0;
            for (r, p) in resumed.iter().zip(&plain) {
                match (r, p) {
                    (
                        Signal::DevicesChanged {
                            generation,
                            kind,
                            root_id,
                            members,
                            detail: d,
                        },
                        Signal::DevicesChanged {
                            generation: pg,
                            kind: pk,
                            root_id: pr,
                            members: pm,
                            ..
                        },
                    ) => {
                        events += 1;
                        assert_eq!((generation, kind, root_id, members), (pg, pk, pr, pm));
                        assert_eq!(*d, detail(false, "resume"), "{kind} {origin:?}");
                    }
                    _ => assert_eq!(r, p),
                }
            }
            assert_eq!(events, 3);
        }
    }
}
