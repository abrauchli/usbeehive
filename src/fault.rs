//! Mid-session fault hints (LIVE-02).
//!
//! A fault hint is evidence that a connection misbehaved *during this
//! session*, which a single snapshot cannot show: a hub port's lifetime
//! over-current counter rose since the device was first seen, or a device
//! behind an attached Type-C partner came back with a new device number.
//! [`FaultTracker`] keeps the bookkeeping between refreshes and turns it into
//! one [`FaultHint`] per entry.
//!
//! The module is pure: it reads only the [`DeviceSummary`] slices and the
//! [`OverCurrentNote`]s it is handed and does no I/O. The tracker runs only
//! where `DeviceManager` fault tracking is enabled (the daemon), so the
//! one-shot CLI never shows a hint. How a hint is worded lives in the `fault`
//! verdict producer, not here.
//!
//! # Over-current rules
//!
//! State is keyed by location (`bus_port`), not by entry presence, because an
//! over-current power-cycles the port and the device often disappears and
//! re-enumerates (it must not be primed afresh on return). That allowance is
//! short: a location keeps its state only while its device was last seen at
//! most [`VANISH_ALLOWANCE`] ago, so a count never outlives the connection
//! it was made on.
//!
//! - The first observation only primes baselines and raises nothing, and so
//!   does the first sight of a device at a location.
//! - A rising counter adds its rise; a falling one (a wrap or a hub reset)
//!   rebases and keeps what was already counted, so it never raises.
//! - An `OVER_CURRENT_*` uevent ([`OverCurrentNote`]) moves through the same
//!   baseline as the sysfs counter, so the two together count each event
//!   once (the effective count is the max of both, never the sum). A note
//!   for a known connection with no baseline (no readable counter) counts
//!   one event. A note at or below the baseline is stale and changes
//!   nothing: only a sysfs reading can rebase a baseline down. A note counts
//!   only for a connection seen before this observation, never for a
//!   location where no device was seen (a shorted cable that never
//!   enumerated) or for a device seen there for the first time, so the next
//!   device plugged in never inherits it.
//! - A different `vid:pid` at a location starts a new connection there.
//! - A location is forgotten once its device has been absent for longer than
//!   [`VANISH_ALLOWANCE`], on a resumed observation while it is absent, and
//!   at once when its parent hub entry leaves the snapshot.
//!
//! # Re-enumeration rules
//!
//! - Counted per Type-C partner connection, only for USB devices in the
//!   partner's trees: the partner's `usb_name` and everything below it,
//!   plus the same for its companion twin on the other bus (the kernel links
//!   only one half of a USB 3 partner, and a partner may sit behind an
//!   internal hub, `2-2.1`). USB-A devices never count.
//! - One count when a device seen at the previous observation is there
//!   again with a new `(bus_num, dev_num)` and the same `vid:pid`; a
//!   different `vid:pid` is a user swapping devices, not a fault. A device
//!   absent at the previous observation primes afresh on return: a device
//!   unplugged and plugged back later is not a fault, and a hint is better
//!   missed than wrong.
//! - A partner detach or (re)attach starts a new connection: counts reset.
//!   A [`PartnerNote`] (the partner's `add` or `remove` uevent) does the
//!   same when the snapshots never show the port without a partner, as
//!   for a dock replugged inside one settle window.
//! - While the partner stays, its `usb_name` going empty (the linked device
//!   dropped) or flipping to the companion half continues the connection;
//!   a name outside the partner's trees starts a new one.
//!
//! # Resume
//!
//! An observation inside the resume window (`resumed`) counts nothing: it
//! rebases every counter baseline, drops pending notes and forgets the
//! records of absent devices, but keeps every count already made, so a raised
//! hint never disappears because of a rebase.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::summary::DeviceSummary;
use crate::usb::UsbDevice;

/// Fault evidence for one entry, counted since its connection was first seen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FaultHint {
    /// Over-current events reported by the hub port since the connection was
    /// first seen (0 included). `None` when the port has no readable
    /// over-current counter and nothing was counted at its location. Always
    /// `None` on a Type-C port entry.
    pub over_current_count: Option<u32>,
    /// Re-enumerations since the connection was first seen: the same device
    /// came back with a new device number while its Type-C partner stayed
    /// attached. On a Type-C port entry, the number of re-enumeration
    /// events in its partner's trees: refreshes in which at least one of
    /// their devices re-enumerated, so a dock whose devices all renumber
    /// together counts once.
    pub reenumeration_count: u32,
}

/// How long an over-current location keeps its state after its device was
/// last seen there: long enough for a port the over-current power-cycled
/// to bring the device back (cool-down, re-power, enumeration and the
/// daemon's settle window), short enough that a device plugged in there
/// later starts a new connection instead of inheriting the old count. A
/// threshold UAT may retune.
pub const VANISH_ALLOWANCE: Duration = Duration::from_secs(10);

/// The most distinct locations [`FaultTracker::note`] queues between two
/// observations. Notes for a queued location still coalesce; a note for a
/// new location beyond the cap is dropped.
pub const MAX_PENDING_NOTES: usize = 256;

/// One `OVER_CURRENT_PORT` / `OVER_CURRENT_COUNT` uevent, mapped to the
/// location of the device on that port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverCurrentNote {
    /// Location (`bus_port`) of the device on the port that reported
    /// over-current, e.g. `"1-2"` for port `usb1-port2`.
    pub bus_port: String,
    /// The port's lifetime over-current counter at the time of the event (the
    /// same figure as the sysfs `over_current_count`), not a delta.
    pub count: u32,
}

impl OverCurrentNote {
    /// Parse the two uevent properties: `port` is `OVER_CURRENT_PORT`, a
    /// kobject path whose basename is the port (`usb1-port2`), `count` is
    /// `OVER_CURRENT_COUNT`, 1 to 10 ASCII digits within `u32`. Anything
    /// else (signs, whitespace, overflow, a malformed port name) is `None`.
    pub fn from_uevent(port: &str, count: &str) -> Option<Self> {
        let bus_port = port_name_to_bus_port(port)?;
        if count.len() > 10 || !is_digits(count) {
            return None;
        }
        let count = count.parse().ok()?;
        Some(OverCurrentNote { bus_port, count })
    }
}

/// A Type-C partner registered on or unregistered from a port (a `typec`
/// `add` or `remove` uevent of a `typec_partner` device): that port's
/// partner connection ended or began, whatever the next snapshot shows.
///
/// A dock unplugged and plugged back inside one settle window looks
/// continuously attached in the snapshots; this note is what tells the
/// tracker it was a new connection, so its devices' new device numbers are
/// not counted as re-enumerations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerNote {
    /// The Type-C port's name, e.g. `"port0"` for partner `port0-partner`.
    pub port_name: String,
}

impl PartnerNote {
    /// Parse a partner uevent: `devtype` must be `typec_partner` and
    /// `sysname` `port<digits>-partner` (the kernel's `"%s-partner"` after
    /// the port name, at most 10 digits). Anything else is `None`. The
    /// caller checks that the action is `add` or `remove`.
    pub fn from_uevent(devtype: &str, sysname: &str) -> Option<Self> {
        if devtype != "typec_partner" {
            return None;
        }
        let port_name = sysname.strip_suffix("-partner")?;
        let number = port_name.strip_prefix("port")?;
        if number.len() > 10 || !is_digits(number) {
            return None;
        }
        Some(PartnerNote {
            port_name: port_name.to_string(),
        })
    }
}

/// One uevent fact queued for [`FaultTracker::note`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaultNote {
    /// A hub port reported over-current.
    OverCurrent(OverCurrentNote),
    /// A Type-C partner came or went.
    Partner(PartnerNote),
}

impl From<OverCurrentNote> for FaultNote {
    fn from(note: OverCurrentNote) -> Self {
        FaultNote::OverCurrent(note)
    }
}

impl From<PartnerNote> for FaultNote {
    fn from(note: PartnerNote) -> Self {
        FaultNote::Partner(note)
    }
}

/// Map a hub-port name (or a path ending in one) to the location of the
/// device plugged into it.
///
/// The kernel names ports `"%s-port%d"` after the hub's device name:
/// `usb1-port2` is root port 2 of bus 1 (device `1-2`), `1-1-port3` is port 3
/// of hub `1-1` (device `1-1.3`), `1-1.2-port3` gives `1-1.2.3`. The port
/// number must be 1 to 10 ASCII digits and non-zero; anything else is `None`.
pub fn port_name_to_bus_port(path_or_name: &str) -> Option<String> {
    let name = path_or_name.rsplit('/').next()?;
    let (hub, port) = name.rsplit_once("-port")?;
    if port.len() > 10 || !is_digits(port) {
        return None;
    }
    let port: u32 = port.parse().ok()?;
    if port == 0 {
        return None;
    }
    if let Some(bus) = hub.strip_prefix("usb") {
        return is_digits(bus).then(|| format!("{bus}-{port}"));
    }
    is_bus_port(hub).then(|| format!("{hub}.{port}"))
}

/// One or more ASCII digits.
fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// A non-root USB device name: `<digits>-<digits>` with optional
/// `.<digits>` groups.
pub(crate) fn is_bus_port(s: &str) -> bool {
    match s.split_once('-') {
        Some((bus, chain)) => is_digits(bus) && chain.split('.').all(is_digits),
        None => false,
    }
}

/// `bus_port` is `top` or a device below it (`2-1.4` is below `2-1`, `2-10`
/// and `2-1` are not below each other).
fn in_tree(bus_port: &str, top: &str) -> bool {
    bus_port
        .strip_prefix(top)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Over-current bookkeeping for one location: one connection, created when
/// a device is seen there.
#[derive(Debug)]
struct OcState {
    /// Last counter reading, `None` until one is seen (or after a rebase at
    /// an absent location).
    baseline: Option<u32>,
    /// Events counted since the connection was first seen.
    accumulated: u32,
    /// `(vendor_id, product_id)` of the device last seen here.
    vid_pid: (u16, u16),
    /// Monotonic time of the last observation that saw the device here.
    last_seen: Duration,
    /// The device was missing at the latest observation.
    absent: bool,
}

impl OcState {
    /// A new connection of `vid_pid`, seen at `now`, nothing counted.
    fn new(vid_pid: (u16, u16), now: Duration) -> Self {
        OcState {
            baseline: None,
            accumulated: 0,
            vid_pid,
            last_seen: now,
            absent: false,
        }
    }

    /// Whether the device seen here last is still this connection at `now`:
    /// present at the latest observation, or absent since then for no
    /// longer than [`VANISH_ALLOWANCE`].
    fn continues_at(&self, now: Duration) -> bool {
        !self.absent || now.saturating_sub(self.last_seen) <= VANISH_ALLOWANCE
    }

    /// Move one counter reading through the baseline: a rise is counted, a
    /// drop rebases and keeps what was counted.
    fn reading(&mut self, count: u32) {
        if let Some(b) = self.baseline {
            if count >= b {
                self.accumulated = self.accumulated.saturating_add(count - b);
            }
        }
        self.baseline = Some(count);
    }
}

/// `bus_port` to `(bus_num, dev_num, vendor_id, product_id)`.
type Seen = BTreeMap<String, (u32, u32, u16, u16)>;

/// Re-enumeration bookkeeping for one Type-C partner connection.
#[derive(Debug, Default)]
struct Session {
    /// The partner's latest non-empty `usb_name`: the USB device the kernel
    /// linked to it.
    usb_name: String,
    /// The tops of the trees the partner carries: `usb_name` and its
    /// companion twin on the other bus (a USB 3 partner is a USB 2 and a
    /// SuperSpeed device, and the kernel links either one as `usb_name`).
    /// Kept for the whole connection, so a twin absent for an observation
    /// still covers its tree.
    tops: BTreeSet<String>,
    /// The partner's devices at the latest observation.
    seen: Seen,
    /// Re-enumerations counted per `bus_port`.
    counts: BTreeMap<String, u32>,
    /// Re-enumeration events of the connection: observations in which at
    /// least one device of the partner's trees was counted. A dock whose
    /// devices all renumber together is one event, not one per device.
    events: u32,
}

impl Session {
    /// `bus_port` sits in one of the partner's trees.
    fn covers(&self, bus_port: &str) -> bool {
        self.tops.iter().any(|top| in_tree(bus_port, top))
    }
}

/// The companion twins of the device at `usb_name`: the present devices on
/// the other bus whose hub port is peer-linked with its own
/// (`port_peer_id` / `port_id`, in either direction).
fn twins<'a>(usb_name: &str, present: &BTreeMap<&'a str, &UsbDevice>) -> Vec<&'a str> {
    let Some(dev) = present.get(usb_name) else {
        return Vec::new();
    };
    present
        .iter()
        .filter(|(loc, d)| {
            **loc != usb_name
                && ((!dev.port_peer_id.is_empty() && d.port_id == dev.port_peer_id)
                    || (!dev.port_id.is_empty() && d.port_peer_id == dev.port_id))
        })
        .map(|(loc, _)| *loc)
        .collect()
}

/// Per-location fault bookkeeping between refreshes.
///
/// Feed it every refreshed snapshot with [`FaultTracker::observe`] (queue
/// uevent notes with [`FaultTracker::note`] before), then read hints with
/// [`FaultTracker::hint`] or fill them in with [`FaultTracker::apply`]. See
/// the [module docs](self) for the counting rules.
#[derive(Debug, Default)]
pub struct FaultTracker {
    /// `false` until the first [`FaultTracker::observe`] returned.
    primed: bool,
    /// Over-current state by location (`bus_port`).
    over_current: BTreeMap<String, OcState>,
    /// Pending uevent notes: location to the highest count seen.
    notes: BTreeMap<String, u32>,
    /// Pending partner notes: Type-C ports whose partner came or went.
    partner_notes: BTreeSet<String>,
    /// Re-enumeration sessions by Type-C `port_name`.
    sessions: BTreeMap<String, Session>,
}

impl FaultTracker {
    /// Queue one uevent note ([`OverCurrentNote`] or [`PartnerNote`]) for
    /// the next [`FaultTracker::observe`].
    ///
    /// Over-current notes coalesce per location to the highest count, and
    /// partner notes per port; at most [`MAX_PENDING_NOTES`] distinct
    /// locations and as many ports are queued.
    pub fn note(&mut self, note: impl Into<FaultNote>) {
        match note.into() {
            FaultNote::OverCurrent(note) => {
                if let Some(c) = self.notes.get_mut(&note.bus_port) {
                    *c = (*c).max(note.count);
                } else if self.notes.len() < MAX_PENDING_NOTES {
                    self.notes.insert(note.bus_port, note.count);
                }
            }
            FaultNote::Partner(note) => {
                if self.partner_notes.len() < MAX_PENDING_NOTES {
                    self.partner_notes.insert(note.port_name);
                }
            }
        }
    }

    /// Fold one refreshed snapshot into the tracker.
    ///
    /// `resumed` is `true` for a refresh inside the resume window: like the
    /// first observation it only rebases and counts nothing (pending notes
    /// are dropped unapplied), but it keeps every count already made.
    ///
    /// `now` is the monotonic time of the observation (any fixed origin, it
    /// is only compared with earlier `now`s); it bounds how long an absent
    /// device's location keeps its state ([`VANISH_ALLOWANCE`]).
    pub fn observe(&mut self, summaries: &[DeviceSummary], resumed: bool, now: Duration) {
        let rebase_only = !self.primed || resumed;
        let present: BTreeMap<&str, &UsbDevice> = summaries
            .iter()
            .filter_map(|s| s.usb_device.as_ref())
            .map(|d| (d.bus_port.as_str(), d))
            .collect();

        self.observe_over_current(&present, rebase_only, resumed, now);
        self.observe_sessions(summaries, &present, rebase_only);
        self.primed = true;
    }

    fn observe_over_current(
        &mut self,
        present: &BTreeMap<&str, &UsbDevice>,
        rebase_only: bool,
        resumed: bool,
        now: Duration,
    ) {
        // (a) Connections. Every present device has one at its location; a
        // device seen there for the first time, a different `vid:pid` there,
        // or a device back after more than the vanish allowance starts a new
        // one. `known` keeps the connections seen at an earlier observation,
        // present or not: only those take notes.
        let mut known: BTreeSet<String> = self.over_current.keys().cloned().collect();
        for (loc, dev) in present {
            let vid_pid = (dev.vendor_id, dev.product_id);
            match self.over_current.get_mut(*loc) {
                Some(st) if st.vid_pid == vid_pid && st.continues_at(now) => {
                    st.last_seen = now;
                    st.absent = false;
                }
                Some(st) => {
                    *st = OcState::new(vid_pid, now);
                    known.remove(*loc);
                }
                None => {
                    self.over_current
                        .insert((*loc).to_string(), OcState::new(vid_pid, now));
                }
            }
        }

        // Uevent notes move through the same baseline as the counter, so a
        // note and the sysfs reading of the same event count it once. With
        // no baseline, a note counts one event. A note only ever raises the
        // baseline: one at or below it is stale (udev delivered it late, or
        // a newer note was dropped at a full channel) and was already
        // counted, while lowering the baseline would count it again at the
        // next sysfs reading. Only a sysfs reading rebases down. A note for
        // no known connection is dropped: nobody was seen there to own it.
        let notes = std::mem::take(&mut self.notes);
        if !rebase_only {
            for (loc, count) in notes {
                if !known.contains(&loc) {
                    continue;
                }
                let Some(st) = self.over_current.get_mut(&loc) else {
                    continue;
                };
                match st.baseline {
                    None => {
                        st.baseline = Some(count.saturating_sub(1));
                        st.reading(count);
                    }
                    Some(b) if count > b => st.reading(count),
                    Some(_) => {}
                }
            }
        }

        // (b) Counter readings, or (c) a rebase on the first or a resumed
        // observation.
        if rebase_only {
            for (loc, st) in self.over_current.iter_mut() {
                st.baseline = present.get(loc.as_str()).and_then(|d| d.over_current_count);
            }
        }
        for (loc, dev) in present {
            let Some(count) = dev.over_current_count else {
                continue;
            };
            let Some(st) = self.over_current.get_mut(*loc) else {
                continue;
            };
            if rebase_only {
                st.baseline = Some(count);
            } else {
                st.reading(count);
            }
        }

        // (d) Forget a connection whose device has been gone for longer than
        // the vanish allowance, or is gone on a resumed observation, or
        // whose parent hub entry is gone.
        self.over_current.retain(|loc, st| {
            st.absent = !present.contains_key(loc.as_str());
            let absent_ok = !st.absent || (!resumed && st.continues_at(now));
            absent_ok && parent_hub_present(loc, present)
        });
    }

    fn observe_sessions(
        &mut self,
        summaries: &[DeviceSummary],
        present: &BTreeMap<&str, &UsbDevice>,
        rebase_only: bool,
    ) {
        // Type-C ports with a partner, by port name, with the partner's
        // `usb_name`. A port without one (or gone) ends its session.
        let partners: BTreeMap<&str, &str> = summaries
            .iter()
            .filter_map(|s| s.typec_port.as_ref())
            .filter_map(|p| {
                p.partner
                    .as_ref()
                    .map(|partner| (p.port_name.as_str(), partner.usb_name.as_str()))
            })
            .collect();
        // A partner that came or went since the last observation ends its
        // session even when the port has a partner again (a dock replugged
        // inside one settle window): the session below starts afresh.
        let partner_notes = std::mem::take(&mut self.partner_notes);
        self.sessions.retain(|name, _| {
            partners.contains_key(name.as_str()) && !partner_notes.contains(name)
        });
        for (name, usb_name) in &partners {
            let session = self.sessions.entry((*name).to_string()).or_default();
            if usb_name.is_empty() {
                // The linked device dropped, the partner did not.
                continue;
            }
            if !session.usb_name.is_empty() && !session.tops.contains(*usb_name) {
                // A different partner tree on the same port: a new connection.
                *session = Session::default();
            }
            session.usb_name = (*usb_name).to_string();
            session.tops.insert((*usb_name).to_string());
            for twin in twins(usb_name, present) {
                session.tops.insert(twin.to_string());
            }
        }

        // `seen` holds the devices of the previous observation only: a
        // device absent at that observation primes afresh on return, so a
        // device unplugged and plugged back later is never counted.
        let mut previous: BTreeMap<String, Seen> = self
            .sessions
            .iter_mut()
            .map(|(name, s)| (name.clone(), std::mem::take(&mut s.seen)))
            .collect();
        let mut counted: BTreeSet<String> = BTreeSet::new();
        for (loc, dev) in present {
            let Some((name, session)) = self.sessions.iter_mut().find(|(_, s)| s.covers(loc))
            else {
                continue;
            };
            let now = (dev.bus_num, dev.dev_num, dev.vendor_id, dev.product_id);
            session.seen.insert((*loc).to_string(), now);
            let prev = previous.get_mut(name).and_then(|seen| seen.remove(*loc));
            let renumbered = prev.is_some_and(|p| (p.0, p.1) != (now.0, now.1));
            let same_device = prev.is_some_and(|p| (p.2, p.3) == (now.2, now.3));
            if renumbered && same_device && !rebase_only {
                let c = session.counts.entry((*loc).to_string()).or_default();
                *c = c.saturating_add(1);
                counted.insert(name.clone());
            }
        }
        for name in &counted {
            if let Some(session) = self.sessions.get_mut(name) {
                session.events = session.events.saturating_add(1);
            }
        }
    }

    /// The fault hint for one entry: `Some` for every USB entry and for a
    /// Type-C port entry with a partner, `None` for every other entry.
    pub fn hint(&self, s: &DeviceSummary) -> Option<FaultHint> {
        if let Some(port) = &s.typec_port {
            port.partner.as_ref()?;
            let reenumeration_count = self
                .sessions
                .get(&port.port_name)
                .map_or(0, |session| session.events);
            return Some(FaultHint {
                over_current_count: None,
                reenumeration_count,
            });
        }
        let dev = s.usb_device.as_ref()?;
        let st = self.over_current.get(&dev.bus_port);
        let over_current_count = match st {
            Some(st) if dev.over_current_count.is_some() || st.accumulated > 0 => {
                Some(st.accumulated)
            }
            _ => dev.over_current_count.map(|_| 0),
        };
        let reenumeration_count = self
            .sessions
            .values()
            .find(|session| session.covers(&dev.bus_port))
            .and_then(|session| session.counts.get(&dev.bus_port).copied())
            .unwrap_or(0);
        Some(FaultHint {
            over_current_count,
            reenumeration_count,
        })
    }

    /// Set [`DeviceSummary::fault`] on every summary from
    /// [`FaultTracker::hint`].
    pub fn apply(&self, summaries: &mut [DeviceSummary]) {
        for s in summaries.iter_mut() {
            s.fault = self.hint(s);
        }
    }
}

/// `true` when `loc` hangs off a root port, or its parent hub is present.
fn parent_hub_present(loc: &str, present: &BTreeMap<&str, &UsbDevice>) -> bool {
    match loc.rsplit_once('.') {
        Some((parent, _)) => present.contains_key(parent),
        // `B-P` hangs off root hub `usbB`, which has no summary entry.
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(bus_port: &str, vid: u16, pid: u16, oc: Option<u32>) -> UsbDevice {
        UsbDevice {
            bus_port: bus_port.into(),
            vendor_id: vid,
            product_id: pid,
            bus_num: bus_port
                .split('-')
                .next()
                .and_then(|b| b.parse().ok())
                .unwrap_or(1),
            dev_num: 2,
            over_current_count: oc,
            ..Default::default()
        }
    }

    fn hub(bus_port: &str) -> UsbDevice {
        UsbDevice {
            device_class: 0x09,
            is_hub: true,
            ..dev(bus_port, 0x05e3, 0x0610, None)
        }
    }

    fn summaries(devs: &[UsbDevice]) -> Vec<DeviceSummary> {
        devs.iter().map(DeviceSummary::from_usb_device).collect()
    }

    fn oc_of(t: &FaultTracker, devs: &[UsbDevice], bus_port: &str) -> Option<u32> {
        summaries(devs)
            .iter()
            .find(|s| {
                s.usb_device
                    .as_ref()
                    .is_some_and(|d| d.bus_port == bus_port)
            })
            .and_then(|s| t.hint(s))
            .and_then(|h| h.over_current_count)
    }

    /// Observe `devs` and return the over-current count of `bus_port`.
    fn step(
        t: &mut FaultTracker,
        devs: &[UsbDevice],
        resumed: bool,
        bus_port: &str,
    ) -> Option<u32> {
        t.observe(&summaries(devs), resumed, Duration::ZERO);
        oc_of(t, devs, bus_port)
    }

    #[test]
    fn bus_port_name_accepts_simple() {
        assert!(is_bus_port("2-2"));
        assert!(is_bus_port("1-1"));
        assert!(is_bus_port("10-3"));
    }

    #[test]
    fn bus_port_name_accepts_hub_chain() {
        assert!(is_bus_port("2-2.1.4"));
        assert!(is_bus_port("1-1.2"));
    }

    #[test]
    fn bus_port_name_rejects_non_matching() {
        assert!(!is_bus_port("identity"));
        assert!(!is_bus_port("pd1"));
        assert!(!is_bus_port("port0-partner.0"));
        assert!(!is_bus_port("foo"));
        assert!(!is_bus_port(""));
        assert!(!is_bus_port("-2"));
        assert!(!is_bus_port("2-"));
    }

    #[test]
    fn first_observe_raises_nothing() {
        let mut t = FaultTracker::default();
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(7))], false, "1-1"),
            Some(0)
        );
    }

    #[test]
    fn a_rise_from_0_to_2_counts_two() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(2))], false, "1-1"),
            Some(2)
        );
    }

    #[test]
    fn a_drop_rebases_without_counting() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(5))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(1))], false, "1-1"),
            Some(0)
        );
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(2))], false, "1-1"),
            Some(1)
        );
    }

    #[test]
    fn a_drop_after_a_counted_event_keeps_the_count() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(1))], false, "1-1"),
            Some(1)
        );
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1"),
            Some(1)
        );
    }

    #[test]
    fn a_different_device_at_the_same_location_resets() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(1))], false, "1-1"),
            Some(1)
        );
        // A different vid:pid primes afresh: its counter reading is the new
        // baseline, nothing counted.
        assert_eq!(
            step(&mut t, &[dev("1-1", 2, 2, Some(3))], false, "1-1"),
            Some(0)
        );
        assert_eq!(
            step(&mut t, &[dev("1-1", 2, 2, Some(4))], false, "1-1"),
            Some(1)
        );
    }

    #[test]
    fn a_resumed_observe_rebases_and_keeps_earlier_counts() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(1))], false, "1-1"),
            Some(1)
        );
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(9))], true, "1-1"),
            Some(1)
        );
        // The rebase moved the baseline to 9: the next rise counts from there.
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(10))], false, "1-1"),
            Some(2)
        );
    }

    #[test]
    fn a_location_absent_for_one_observe_keeps_its_baseline() {
        let mut t = FaultTracker::default();
        let h = hub("1-1");
        step(
            &mut t,
            &[h.clone(), dev("1-1.2", 1, 1, Some(0))],
            false,
            "1-1.2",
        );
        // The port power-cycled: the device is gone for one refresh.
        t.observe(&summaries(std::slice::from_ref(&h)), false, Duration::ZERO);
        assert_eq!(
            step(&mut t, &[h, dev("1-1.2", 1, 1, Some(1))], false, "1-1.2"),
            Some(1)
        );
    }

    #[test]
    fn a_location_is_forgotten_once_its_parent_hub_is_gone() {
        let mut t = FaultTracker::default();
        let h = hub("1-1");
        step(
            &mut t,
            &[h.clone(), dev("1-1.2", 1, 1, Some(0))],
            false,
            "1-1.2",
        );
        assert_eq!(
            step(
                &mut t,
                &[h.clone(), dev("1-1.2", 1, 1, Some(1))],
                false,
                "1-1.2"
            ),
            Some(1)
        );
        // The hub left: the location is dropped, so its return primes afresh.
        t.observe(&[], false, Duration::ZERO);
        assert_eq!(
            step(&mut t, &[h, dev("1-1.2", 1, 1, Some(2))], false, "1-1.2"),
            Some(0)
        );
    }

    /// [`step`] at monotonic time `secs`.
    fn step_at(t: &mut FaultTracker, secs: u64, devs: &[UsbDevice], bus_port: &str) -> Option<u32> {
        t.observe(&summaries(devs), false, Duration::from_secs(secs));
        oc_of(t, devs, bus_port)
    }

    #[test]
    fn a_root_port_location_survives_a_short_absence() {
        let mut t = FaultTracker::default();
        step_at(&mut t, 100, &[dev("1-1", 1, 1, Some(0))], "1-1");
        // The over-current power-cycled the port: gone for two refreshes.
        step_at(&mut t, 102, &[], "1-1");
        step_at(&mut t, 104, &[], "1-1");
        assert_eq!(
            step_at(&mut t, 105, &[dev("1-1", 1, 1, Some(1))], "1-1"),
            Some(1)
        );
    }

    /// WR-02 (1): a root-port location used to keep its count forever, so
    /// the same model replugged much later got the warning again.
    #[test]
    fn a_count_ends_with_its_connection_on_a_root_port() {
        let mut t = FaultTracker::default();
        step_at(&mut t, 100, &[dev("1-1", 1, 1, Some(0))], "1-1");
        assert_eq!(
            step_at(&mut t, 101, &[dev("1-1", 1, 1, Some(1))], "1-1"),
            Some(1)
        );
        // Unplugged; the same model comes back an hour later.
        step_at(&mut t, 102, &[], "1-1");
        assert_eq!(
            step_at(&mut t, 3700, &[dev("1-1", 1, 1, Some(1))], "1-1"),
            Some(0)
        );
        // Back after exactly the allowance: still the same connection; one
        // second later: a new one, whether or not a refresh ran between.
        let back = 101 + VANISH_ALLOWANCE.as_secs();
        for (refresh_between, at, want) in [
            (false, back, Some(1)),
            (false, back + 1, Some(0)),
            (true, back + 1, Some(0)),
        ] {
            let mut t = FaultTracker::default();
            step_at(&mut t, 100, &[dev("1-1", 1, 1, Some(0))], "1-1");
            step_at(&mut t, 101, &[dev("1-1", 1, 1, Some(1))], "1-1");
            step_at(&mut t, 102, &[], "1-1");
            if refresh_between {
                step_at(&mut t, at, &[], "1-1");
            }
            assert_eq!(
                step_at(&mut t, at, &[dev("1-1", 1, 1, Some(1))], "1-1"),
                want,
                "back at {at}, refresh between: {refresh_between}"
            );
        }
        // A device present all along keeps its count however long no
        // refresh ran.
        let mut t = FaultTracker::default();
        step_at(&mut t, 100, &[dev("1-1", 1, 1, Some(0))], "1-1");
        step_at(&mut t, 101, &[dev("1-1", 1, 1, Some(1))], "1-1");
        assert_eq!(
            step_at(&mut t, 3700, &[dev("1-1", 1, 1, Some(1))], "1-1"),
            Some(1)
        );
    }

    /// WR-02 (2): a note at an empty port used to create a state the next
    /// device plugged in there adopted.
    #[test]
    fn a_note_at_an_empty_port_is_never_adopted() {
        let mut t = FaultTracker::default();
        step_at(&mut t, 100, &[], "1-1");
        // A shorted cable that never enumerates trips the port.
        t.note(note("1-1", 1));
        step_at(&mut t, 101, &[], "1-1");
        // A keyboard plugged in there next carries no warning.
        assert_eq!(
            step_at(&mut t, 103, &[dev("1-1", 1, 1, Some(1))], "1-1"),
            Some(0)
        );
        // Nor does a device seen for the first time with the note.
        let mut t = FaultTracker::default();
        step_at(&mut t, 100, &[], "1-2");
        t.note(note("1-2", 1));
        assert_eq!(step_at(&mut t, 101, &[dev("1-2", 1, 1, None)], "1-2"), None);
        // A resume forgets an absent connection at once.
        let mut t = FaultTracker::default();
        step_at(&mut t, 100, &[dev("1-1", 1, 1, Some(0))], "1-1");
        step_at(&mut t, 101, &[dev("1-1", 1, 1, Some(1))], "1-1");
        t.observe(&[], true, Duration::from_secs(102));
        assert_eq!(
            step_at(&mut t, 103, &[dev("1-1", 1, 1, Some(1))], "1-1"),
            Some(0)
        );
    }

    #[test]
    fn no_readable_counter_is_none() {
        let mut t = FaultTracker::default();
        assert_eq!(step(&mut t, &[dev("1-1", 1, 1, None)], false, "1-1"), None);
        let s = DeviceSummary::from_usb_device(&dev("1-1", 1, 1, None));
        assert_eq!(
            t.hint(&s),
            Some(FaultHint {
                over_current_count: None,
                reenumeration_count: 0
            })
        );
    }

    // ---- Port names and uevent notes ------------------------------------

    #[test]
    fn port_names_map_to_the_device_location() {
        let ok = |s: &str| port_name_to_bus_port(s);
        assert_eq!(ok("usb1-port2").as_deref(), Some("1-2"));
        assert_eq!(ok("1-1-port3").as_deref(), Some("1-1.3"));
        assert_eq!(ok("1-1.2-port3").as_deref(), Some("1-1.2.3"));
        assert_eq!(
            ok("/devices/pci0000:00/0000:00:14.0/usb1/1-0:1.0/usb1-port2").as_deref(),
            Some("1-2")
        );
        assert_eq!(ok("usb12-port10").as_deref(), Some("12-10"));
        for bad in [
            "usb-port1",
            "usb1-port",
            "usb1-port0x1",
            "1-1-port+3",
            "foo-port1",
            "1--1-port2",
            "",
            "usb1-port0",
            "usb1-port 1",
            "usb1-port12345678901",
            "1-1.-port2",
            "1.1-port2",
            "-1-port2",
            "/devices/usb1/",
        ] {
            assert_eq!(ok(bad), None, "{bad:?} must not map");
        }
    }

    #[test]
    fn uevent_counts_are_strict_u32_digits() {
        for bad in ["+3", " 3", "-1", "4294967296", "", "3 ", "0x3"] {
            assert_eq!(
                OverCurrentNote::from_uevent("usb1-port1", bad),
                None,
                "{bad:?}"
            );
        }
        assert_eq!(
            OverCurrentNote::from_uevent("/devices/x/usb1/1-0:1.0/usb1-port1", "3"),
            Some(OverCurrentNote {
                bus_port: "1-1".into(),
                count: 3
            })
        );
        assert_eq!(OverCurrentNote::from_uevent("bogus", "3"), None);
    }

    fn note(bus_port: &str, count: u32) -> OverCurrentNote {
        OverCurrentNote {
            bus_port: bus_port.into(),
            count,
        }
    }

    #[test]
    fn a_note_for_a_known_connection_without_a_baseline_counts_one_event() {
        let mut t = FaultTracker::default();
        let h = hub("1-1");
        step(
            &mut t,
            &[h.clone(), dev("1-1.3", 1, 1, None)],
            false,
            "1-1.3",
        );
        // The over-current cut the port: the device is gone when the note
        // is applied.
        t.note(note("1-1.3", 7));
        step(&mut t, std::slice::from_ref(&h), false, "1-1.3");
        // The device is back on the port, without a readable counter.
        assert_eq!(
            step(&mut t, &[h, dev("1-1.3", 1, 1, None)], false, "1-1.3"),
            Some(1)
        );
    }

    #[test]
    fn a_note_and_the_sysfs_counter_count_once() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(2))], false, "1-1");
        t.note(note("1-1", 3));
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(3))], false, "1-1"),
            Some(1)
        );
        // Coalesced to the highest count per location.
        t.note(note("1-1", 5));
        t.note(note("1-1", 4));
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(5))], false, "1-1"),
            Some(3)
        );
    }

    /// WR-01: a note older than the sysfs reading (late udev delivery, or a
    /// newer note dropped at a full channel) must not rebase the baseline
    /// down, or the next sysfs reading counts the same event again.
    #[test]
    fn a_stale_note_below_the_baseline_counts_nothing() {
        let mut t = FaultTracker::default();
        step(&mut t, &[dev("1-1", 1, 1, Some(2))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(3))], false, "1-1"),
            Some(1)
        );
        // The note of that same event arrives one refresh late.
        t.note(note("1-1", 2));
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(3))], false, "1-1"),
            Some(1)
        );
        // A duplicate of the current count changes nothing either.
        t.note(note("1-1", 3));
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(3))], false, "1-1"),
            Some(1)
        );
        // A sysfs drop still rebases, and the next rise counts from there.
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(1))], false, "1-1"),
            Some(2)
        );
    }

    #[test]
    fn notes_are_dropped_on_the_first_and_on_a_resumed_observe() {
        let mut t = FaultTracker::default();
        t.note(note("1-1", 4));
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(4))], false, "1-1"),
            Some(0)
        );
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(4))], false, "1-1"),
            Some(0)
        );
        t.note(note("1-1", 6));
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(6))], true, "1-1"),
            Some(0)
        );
        assert_eq!(
            step(&mut t, &[dev("1-1", 1, 1, Some(6))], false, "1-1"),
            Some(0)
        );
    }

    #[test]
    fn the_note_queue_is_capped_per_location() {
        let mut t = FaultTracker::default();
        // Prime `1-1` at 0 so the coalesced note's full rise shows.
        step(&mut t, &[dev("1-1", 1, 1, Some(0))], false, "1-1");
        for port in 1..=MAX_PENDING_NOTES {
            t.note(note(&format!("1-{port}"), 1));
        }
        let over = format!("1-{}", MAX_PENDING_NOTES + 1);
        t.note(note(&over, 1));
        // A queued location still coalesces past the cap.
        t.note(note("1-1", 2));
        let devs = [dev("1-1", 1, 1, None), dev(&over, 1, 1, None)];
        t.observe(&summaries(&devs), false, Duration::ZERO);
        assert_eq!(oc_of(&t, &devs, "1-1"), Some(2));
        assert_eq!(oc_of(&t, &devs, &over), None);
    }

    // ---- Re-enumerations under an attached Type-C partner -------------------

    use crate::typec::{TypeCPartner, TypeCPort};

    fn port0(usb_name: Option<&str>) -> TypeCPort {
        TypeCPort {
            port_name: "port0".into(),
            port_number: 0,
            partner: usb_name.map(|u| TypeCPartner {
                usb_name: u.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn at(bus_port: &str, dev_num: u32, vid: u16) -> UsbDevice {
        UsbDevice {
            dev_num,
            ..dev(bus_port, vid, 1, None)
        }
    }

    fn snap(port: Option<TypeCPort>, devs: &[UsbDevice]) -> Vec<DeviceSummary> {
        port.iter()
            .map(|p| DeviceSummary::from_typec_port(p, None, None, None))
            .chain(devs.iter().map(DeviceSummary::from_usb_device))
            .collect()
    }

    fn reenum(t: &FaultTracker, snap: &[DeviceSummary], id: &str) -> Option<u32> {
        snap.iter()
            .find(|s| s.id() == id)
            .and_then(|s| t.hint(s))
            .map(|h| h.reenumeration_count)
    }

    /// Observe and return `(usb:<bus_port>, typec:port0)` re-enumeration counts.
    fn obs(
        t: &mut FaultTracker,
        port: Option<TypeCPort>,
        devs: &[UsbDevice],
        resumed: bool,
        bus_port: &str,
    ) -> (Option<u32>, Option<u32>) {
        let s = snap(port, devs);
        t.observe(&s, resumed, Duration::ZERO);
        (
            reenum(t, &s, &format!("usb:{bus_port}")),
            reenum(t, &s, "typec:port0"),
        )
    }

    #[test]
    fn a_new_device_number_under_an_attached_partner_counts_once() {
        let mut t = FaultTracker::default();
        let p = || Some(port0(Some("2-1")));
        let dock = |n| [at("2-1", 2, 0x2109), at("2-1.1", n, 0x0bda)];
        assert_eq!(
            obs(&mut t, p(), &dock(3), false, "2-1.1"),
            (Some(0), Some(0))
        );
        assert_eq!(
            obs(&mut t, p(), &dock(3), false, "2-1.1"),
            (Some(0), Some(0))
        );
        assert_eq!(
            obs(&mut t, p(), &dock(4), false, "2-1.1"),
            (Some(1), Some(1))
        );
        assert_eq!(reenum(&t, &snap(p(), &dock(4)), "usb:2-1"), Some(0));
    }

    /// WR-05: the port counted one per renumbered device, so one dock
    /// event with N devices read N.
    #[test]
    fn the_port_counts_events_not_devices() {
        let mut t = FaultTracker::default();
        let p = || Some(port0(Some("2-1")));
        let dock = |n: u32| {
            [
                at("2-1", n, 0x2109),
                at("2-1.1", n + 1, 0x0bda),
                at("2-1.2", n + 2, 0x0781),
            ]
        };
        obs(&mut t, p(), &dock(2), false, "2-1.1");
        // The whole dock renumbers in one refresh: one event on the port,
        // one count on each device.
        let s = snap(p(), &dock(5));
        t.observe(&s, false, Duration::ZERO);
        assert_eq!(reenum(&t, &s, "typec:port0"), Some(1));
        for id in ["usb:2-1", "usb:2-1.1", "usb:2-1.2"] {
            assert_eq!(reenum(&t, &s, id), Some(1), "{id}");
        }
        // A later event of one device is the second event.
        let mut later = dock(5);
        later[2].dev_num = 9;
        let s = snap(p(), &later);
        t.observe(&s, false, Duration::ZERO);
        assert_eq!(reenum(&t, &s, "typec:port0"), Some(2));
        assert_eq!(reenum(&t, &s, "usb:2-1.2"), Some(2));
        assert_eq!(reenum(&t, &s, "usb:2-1.1"), Some(1));
    }

    #[test]
    fn a_different_device_at_the_location_is_not_a_reenumeration() {
        let mut t = FaultTracker::default();
        let p = || Some(port0(Some("2-1")));
        obs(&mut t, p(), &[at("2-1.1", 3, 0x0bda)], false, "2-1.1");
        assert_eq!(
            obs(&mut t, p(), &[at("2-1.1", 4, 0x0781)], false, "2-1.1"),
            (Some(0), Some(0))
        );
    }

    #[test]
    fn a_device_outside_the_partner_tree_never_counts() {
        let mut t = FaultTracker::default();
        let p = || Some(port0(Some("2-1")));
        // `1-1` is a USB-A port (not peer-linked to the partner's device):
        // not the partner's tree.
        obs(&mut t, p(), &[at("1-1", 3, 0x0bda)], false, "1-1");
        assert_eq!(
            obs(&mut t, p(), &[at("1-1", 4, 0x0bda)], false, "1-1"),
            (Some(0), Some(0))
        );
        // No Type-C port at all.
        let mut t = FaultTracker::default();
        obs(&mut t, None, &[at("2-1", 3, 0x0bda)], false, "2-1");
        assert_eq!(
            obs(&mut t, None, &[at("2-1", 4, 0x0bda)], false, "2-1").0,
            Some(0)
        );
    }

    /// [`at`] on hub port `port_id`, peer-linked with `peer`.
    fn at_port(bus_port: &str, dev_num: u32, vid: u16, port_id: &str, peer: &str) -> UsbDevice {
        UsbDevice {
            port_id: port_id.into(),
            port_peer_id: peer.into(),
            ..at(bus_port, dev_num, vid)
        }
    }

    /// WR-03 (1): the kernel links a USB 3 partner to one half, often the
    /// USB 2 hub; the SuperSpeed tree, found through the companion link,
    /// counts too.
    #[test]
    fn both_halves_of_a_usb3_partner_count() {
        let p = || Some(port0(Some("1-1")));
        let dock = |lan: u32, receiver: u32| {
            [
                at_port("1-1", 2, 0x2109, "usb1-port1", "usb2-port1"),
                at_port("2-1", 2, 0x2109, "usb2-port1", "usb1-port1"),
                at_port("2-1.1", lan, 0x0bda, "2-1-port1", ""),
                at_port("1-1.2", receiver, 0x046d, "1-1-port2", ""),
            ]
        };
        let mut t = FaultTracker::default();
        obs(&mut t, p(), &dock(3, 3), false, "2-1.1");
        obs(&mut t, p(), &dock(3, 3), false, "2-1.1");
        assert_eq!(obs(&mut t, p(), &dock(4, 3), false, "2-1.1").0, Some(1));
        assert_eq!(obs(&mut t, p(), &dock(4, 4), false, "1-1.2").0, Some(1));
        // The SuperSpeed hub was the one the kernel linked: the same.
        let mut t = FaultTracker::default();
        let p = || Some(port0(Some("2-1")));
        obs(&mut t, p(), &dock(3, 3), false, "1-1.2");
        assert_eq!(obs(&mut t, p(), &dock(3, 4), false, "1-1.2").0, Some(1));
    }

    /// WR-03 (2): a partner behind an internal hub (`usb_name` `1-3.2`)
    /// used to match no location at all.
    #[test]
    fn a_partner_behind_an_internal_hub_counts_its_own_tree_only() {
        let p = || Some(port0(Some("1-3.2")));
        let tree = |child: u32, webcam: u32| {
            [
                at("1-3", 2, 0x8087),
                at("1-3.1", webcam, 0x04f2),
                at("1-3.2", 4, 0x2109),
                at("1-3.2.1", child, 0x0bda),
            ]
        };
        let mut t = FaultTracker::default();
        obs(&mut t, p(), &tree(5, 3), false, "1-3.2.1");
        obs(&mut t, p(), &tree(5, 3), false, "1-3.2.1");
        assert_eq!(obs(&mut t, p(), &tree(6, 3), false, "1-3.2.1").0, Some(1));
        // The internal hub's webcam is not the partner's.
        assert_eq!(obs(&mut t, p(), &tree(6, 7), false, "1-3.1").0, Some(0));
    }

    #[test]
    fn in_tree_needs_a_whole_chain_segment() {
        assert!(in_tree("2-1", "2-1"));
        assert!(in_tree("2-1.4.2", "2-1"));
        assert!(!in_tree("2-10", "2-1"));
        assert!(!in_tree("2-1", "2-1.4"));
        assert!(!in_tree("12-1", "2-1"));
    }

    #[test]
    fn a_partner_detach_and_reattach_resets_the_counts() {
        let mut t = FaultTracker::default();
        let p = || Some(port0(Some("2-1")));
        obs(&mut t, p(), &[at("2-1", 3, 0x2109)], false, "2-1");
        assert_eq!(
            obs(&mut t, p(), &[at("2-1", 4, 0x2109)], false, "2-1"),
            (Some(1), Some(1))
        );
        // Detached: the port has no partner and the dock is gone.
        assert_eq!(
            obs(&mut t, Some(port0(None)), &[], false, "2-1"),
            (None, None)
        );
        // Re-attached with a new device number: a fresh connection.
        assert_eq!(
            obs(&mut t, p(), &[at("2-1", 5, 0x2109)], false, "2-1"),
            (Some(0), Some(0))
        );
    }

    /// The partner's device drops for longer than one refresh while the
    /// Type-C partner stays: the same connection.
    #[test]
    fn an_empty_usb_name_keeps_the_counts() {
        let mut t = FaultTracker::default();
        let p = || Some(port0(Some("2-1")));
        obs(&mut t, p(), &[at("2-1", 3, 0x2109)], false, "2-1");
        assert_eq!(
            obs(&mut t, p(), &[at("2-1", 4, 0x2109)], false, "2-1"),
            (Some(1), Some(1))
        );
        assert_eq!(
            obs(&mut t, Some(port0(Some(""))), &[], false, "2-1"),
            (None, Some(1))
        );
        assert_eq!(
            obs(&mut t, p(), &[at("2-1", 5, 0x2109)], false, "2-1"),
            (Some(1), Some(1))
        );
    }

    /// The half the kernel linked drops, so `usb_name` names the other one:
    /// the same connection. A device outside it is a new one.
    #[test]
    fn a_flip_to_the_companion_half_keeps_the_counts() {
        let mut t = FaultTracker::default();
        let p = |name: &str| Some(port0(Some(name)));
        let usb2 = |n| at_port("1-1", n, 0x2109, "usb1-port1", "usb2-port1");
        let usb3 = at_port("2-1", 2, 0x2109, "usb2-port1", "usb1-port1");
        obs(&mut t, p("1-1"), &[usb2(3), usb3.clone()], false, "1-1");
        assert_eq!(
            obs(&mut t, p("1-1"), &[usb2(4), usb3.clone()], false, "1-1"),
            (Some(1), Some(1))
        );
        assert_eq!(
            obs(&mut t, p("2-1"), std::slice::from_ref(&usb3), false, "2-1"),
            (Some(0), Some(1))
        );
        assert_eq!(
            obs(&mut t, p("1-1"), &[usb2(5), usb3], false, "1-1"),
            (Some(1), Some(1))
        );
        assert_eq!(
            obs(&mut t, p("3-1"), &[at("3-1", 2, 0x2109)], false, "3-1"),
            (Some(0), Some(0))
        );
    }

    /// WR-04 (2): a device unplugged from an attached dock and plugged back
    /// later (absent at an observation in between) is not a fault.
    #[test]
    fn a_device_absent_at_the_previous_observe_primes_afresh() {
        let mut t = FaultTracker::default();
        let p = || Some(port0(Some("2-1")));
        let hub = at("2-1", 2, 0x2109);
        obs(
            &mut t,
            p(),
            &[hub.clone(), at("2-1.1", 3, 0x0bda)],
            false,
            "2-1.1",
        );
        obs(&mut t, p(), std::slice::from_ref(&hub), false, "2-1.1");
        assert_eq!(
            obs(
                &mut t,
                p(),
                &[hub.clone(), at("2-1.1", 4, 0x0bda)],
                false,
                "2-1.1"
            ),
            (Some(0), Some(0))
        );
        // Present at the previous observation: a new number counts.
        assert_eq!(
            obs(&mut t, p(), &[hub, at("2-1.1", 5, 0x0bda)], false, "2-1.1"),
            (Some(1), Some(1))
        );
    }

    /// WR-04 (1): a dock replugged inside one settle window looks
    /// continuously attached; the partner's uevent note starts a new
    /// connection, so its devices' new numbers count nothing.
    #[test]
    fn a_partner_note_starts_a_new_connection() {
        let mut t = FaultTracker::default();
        let p = || Some(port0(Some("2-1")));
        let dock = |n| [at("2-1", n, 0x2109), at("2-1.1", n + 1, 0x0bda)];
        obs(&mut t, p(), &dock(2), false, "2-1.1");
        assert_eq!(obs(&mut t, p(), &dock(4), false, "2-1.1").0, Some(1));
        // Unplugged and plugged back between two refreshes.
        t.note(PartnerNote::from_uevent("typec_partner", "port0-partner").unwrap());
        assert_eq!(
            obs(&mut t, p(), &dock(6), false, "2-1.1"),
            (Some(0), Some(0))
        );
        // A note for another port leaves this one alone.
        t.note(PartnerNote {
            port_name: "port1".into(),
        });
        assert_eq!(obs(&mut t, p(), &dock(8), false, "2-1.1").0, Some(1));
    }

    #[test]
    fn partner_notes_parse_only_typec_partners() {
        assert_eq!(
            PartnerNote::from_uevent("typec_partner", "port12-partner"),
            Some(PartnerNote {
                port_name: "port12".into()
            })
        );
        for (devtype, sysname) in [
            ("typec_port", "port0"),
            ("typec_cable", "port0-cable"),
            ("typec_partner", "port0"),
            ("typec_partner", "port-partner"),
            ("typec_partner", "portx-partner"),
            ("typec_partner", "port0-partner-x"),
            ("typec_partner", "port12345678901-partner"),
            ("", "port0-partner"),
        ] {
            assert_eq!(
                PartnerNote::from_uevent(devtype, sysname),
                None,
                "{devtype:?} {sysname:?}"
            );
        }
    }

    #[test]
    fn a_resumed_observe_counts_nothing_and_keeps_earlier_counts() {
        let mut t = FaultTracker::default();
        let p = || Some(port0(Some("2-1")));
        let hub = at("2-1", 2, 0x2109);
        obs(
            &mut t,
            p(),
            &[hub.clone(), at("2-1.1", 3, 0x0bda)],
            false,
            "2-1.1",
        );
        assert_eq!(
            obs(
                &mut t,
                p(),
                &[hub.clone(), at("2-1.1", 4, 0x0bda)],
                false,
                "2-1.1"
            ),
            (Some(1), Some(1))
        );
        // Resume: a new device number counts nothing, the earlier count stays.
        assert_eq!(
            obs(
                &mut t,
                p(),
                &[hub.clone(), at("2-1.1", 5, 0x0bda)],
                true,
                "2-1.1"
            ),
            (Some(1), Some(1))
        );
        // Resume while the device is away drops its record, so its return
        // after the window primes afresh.
        obs(&mut t, p(), std::slice::from_ref(&hub), true, "2-1.1");
        assert_eq!(
            obs(&mut t, p(), &[hub, at("2-1.1", 6, 0x0bda)], false, "2-1.1"),
            (Some(1), Some(1))
        );
    }

    #[test]
    fn apply_fills_usb_entries_and_type_c_ports_with_a_partner() {
        let mut t = FaultTracker::default();
        let mut s = snap(Some(port0(Some("2-1"))), &[at("2-1", 2, 0x2109)]);
        s.push(DeviceSummary::from_typec_port(
            &TypeCPort {
                port_name: "port1".into(),
                port_number: 1,
                ..Default::default()
            },
            None,
            None,
            None,
        ));
        t.observe(&s, false, Duration::ZERO);
        t.apply(&mut s);
        let fault = |id: &str| s.iter().find(|x| x.id() == id).unwrap().fault;
        assert_eq!(
            fault("usb:2-1"),
            Some(FaultHint {
                over_current_count: None,
                reenumeration_count: 0
            })
        );
        assert_eq!(
            fault("typec:port0"),
            Some(FaultHint {
                over_current_count: None,
                reenumeration_count: 0
            })
        );
        assert_eq!(fault("typec:port1"), None);
    }
}
