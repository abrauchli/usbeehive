//! libudev hotplug monitor for usbeehive (originally inspired by
//! [Zetaphor/whatcable-linux](https://github.com/Zetaphor/whatcable-linux)).
//!
//! This module is a thin wrapper around the [`udev`] crate that watches the
//! `usb` and `typec` subsystems and notifies the caller when devices come
//! and go. The intended usage is:
//!
//! 1. Take an initial snapshot (e.g. via `usbeehive::DeviceManager::refresh`).
//! 2. Open a [`Watcher`] and treat it as a "did anything change?" signal.
//! 3. Whenever the watcher fires, re-snapshot with `refresh()` and re-render.
//!
//! The module does not call the `sysfs` module (feature `sysfs`) — you can
//! use it with any re-enumeration strategy.
//!
//! # Quick start
//!
//! ```no_run
//! use std::time::Duration;
//! use usbeehive::watch::{Watcher, WaitResult};
//!
//! let mut watcher = Watcher::new().unwrap();
//! loop {
//!     match watcher.wait(Some(Duration::from_secs(60))) {
//!         WaitResult::Readable => {
//!             watcher.drain();
//!             println!("usb / typec changed");
//!         }
//!         WaitResult::Timeout => {}
//!         WaitResult::Interrupted => break,
//!     }
//! }
//! ```
//!
//! For a complete debounced render-loop, use [`run_loop`], or
//! [`run_loop_with`] to choose the subsystems, the debounce and its cap.
//!
//! # Refresh timing
//!
//! [`run_loop_with`] takes a [`WatchConfig`]:
//!
//! - **Debounce.** After a burst of uevents the callback runs once,
//!   `debounce` after the last event.
//! - **Max-latency cap.** Every event restarts the debounce, but never past
//!   `max_latency` after the first pending event, so a device that keeps
//!   emitting uevents (a flapping cable, a chatty battery) cannot starve
//!   refreshes.
//! - **Timer wakes.** The callback returns the next wake it wants
//!   (`Some(instant)`), or `None` for none; each return replaces the
//!   previous request. A due wake runs the callback with
//!   [`RefreshReason::Timer`] with no uevent. A wake that is due when an
//!   event-driven refresh fires is absorbed by that refresh.
//!
//! The timing logic is the pure [`Debounce`]; it takes the clock as an
//! argument and is tested without udev.
//!
//! ```no_run
//! use std::time::Duration;
//! use usbeehive::watch::{run_loop_with, RefreshReason, WatchConfig};
//!
//! let config = WatchConfig {
//!     debounce: Duration::from_millis(500),
//!     max_latency: Duration::from_secs(5),
//!     ..WatchConfig::default()
//! };
//! run_loop_with(config, |reason| {
//!     if reason == RefreshReason::Timer {
//!         println!("timer wake");
//!     }
//!     Ok(None)
//! })
//! .unwrap();
//! ```

#![allow(unsafe_code)]

use std::ffi::OsStr;
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

use udev::MonitorBuilder;

use crate::fault::{FaultNote, OverCurrentNote, PartnerNote};

/// Outcome of a single [`Watcher::wait`] call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitResult {
    /// The udev socket has data — drain it and re-render.
    Readable,
    /// `wait` returned because the supplied timeout elapsed.
    Timeout,
    /// `poll(2)` was interrupted (e.g. by a signal); caller should loop.
    Interrupted,
}

/// Subscriptions for [`Watcher`]. Defaults to `usb` + `typec`, which is the
/// pair usbeehive cares about.
#[derive(Debug, Clone)]
pub struct WatcherConfig {
    /// Subsystems to subscribe to (passed to `udev_monitor_filter_add_match_subsystem_devtype`).
    pub subsystems: Vec<String>,
}

impl Default for WatcherConfig {
    fn default() -> Self {
        WatcherConfig {
            subsystems: vec!["usb".into(), "typec".into()],
        }
    }
}

/// Live udev hotplug subscription.
///
/// Holds an open netlink socket. Drop the value to close the subscription.
pub struct Watcher {
    socket: udev::MonitorSocket,
}

impl Watcher {
    /// Open a watcher with the default subsystem set (`usb` + `typec`).
    pub fn new() -> io::Result<Self> {
        Self::with_config(&WatcherConfig::default())
    }

    /// Open a watcher subscribing to `config.subsystems`.
    pub fn with_config(config: &WatcherConfig) -> io::Result<Self> {
        let mut builder = MonitorBuilder::new()?;
        for s in &config.subsystems {
            builder = builder.match_subsystem(s)?;
        }
        let socket = builder.listen()?;
        Ok(Watcher { socket })
    }

    /// Raw fd suitable for `poll(2)` / `epoll(7)` integration.
    pub fn fd(&self) -> RawFd {
        self.socket.as_raw_fd()
    }

    /// Consume any pending events. Returns the number drained — a non-zero
    /// value confirms that at least one matching kernel event arrived.
    /// Most callers can ignore the count and just re-enumerate.
    ///
    /// Fault notes carried by the events are discarded; use
    /// [`Watcher::drain_notes`] to keep them.
    pub fn drain(&mut self) -> usize {
        self.drain_notes().0
    }

    /// Consume any pending events, like [`Watcher::drain`], and also return
    /// the [`FaultNote`]s they carry: an [`OverCurrentNote`] for every event
    /// that carries both `OVER_CURRENT_PORT` and `OVER_CURRENT_COUNT` (the
    /// kernel's hub-port over-current uevent), and a [`PartnerNote`] for
    /// every `add` or `remove` of a `typec` partner. Events that give no
    /// note still count.
    pub fn drain_notes(&mut self) -> (usize, Vec<FaultNote>) {
        let mut count = 0;
        let mut notes = Vec::new();
        for event in self.socket.iter() {
            count += 1;
            if let Some(note) = note_from(
                event.property_value("OVER_CURRENT_PORT"),
                event.property_value("OVER_CURRENT_COUNT"),
            ) {
                notes.push(note.into());
            }
            let add_or_remove = matches!(
                event.event_type(),
                udev::EventType::Add | udev::EventType::Remove
            );
            if let Some(note) = partner_note_from(
                add_or_remove,
                event.subsystem(),
                event.devtype(),
                event.sysname(),
            ) {
                notes.push(note.into());
            }
        }
        (count, notes)
    }

    /// Block until the socket becomes readable or `timeout` elapses.
    ///
    /// Pass `None` for an infinite wait. The implementation uses a single
    /// `poll(2)` syscall; signals like `SIGINT` will return
    /// [`WaitResult::Interrupted`] without consuming any pending data.
    pub fn wait(&self, timeout: Option<Duration>) -> WaitResult {
        let timeout_ms: i32 = match timeout {
            Some(d) => d.as_millis().min(i32::MAX as u128) as i32,
            None => -1,
        };
        let mut pfd = libc::pollfd {
            fd: self.fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `pfd` is one valid, writable local `pollfd`, matching the
        // count of 1, and `self` keeps its socket open for the whole call.
        let r = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
        if r < 0 {
            WaitResult::Interrupted
        } else if r == 0 {
            WaitResult::Timeout
        } else if (pfd.revents & libc::POLLIN) != 0 {
            WaitResult::Readable
        } else {
            WaitResult::Timeout
        }
    }
}

static GLOBAL_RUNNING: AtomicBool = AtomicBool::new(true);
// Self-pipe so the signal handler can wake [`run_loop`]'s poll(2) regardless
// of which thread the kernel chose to deliver the signal to. -1 means the
// pipe hasn't been created yet.
static SHUTDOWN_PIPE_READ: AtomicI32 = AtomicI32::new(-1);
static SHUTDOWN_PIPE_WRITE: AtomicI32 = AtomicI32::new(-1);

extern "C" fn on_signal(_: libc::c_int) {
    GLOBAL_RUNNING.store(false, Ordering::SeqCst);
    let wfd = SHUTDOWN_PIPE_WRITE.load(Ordering::SeqCst);
    if wfd >= 0 {
        let byte: u8 = 1;
        // Single async-signal-safe write(2); ignore EAGAIN/EPIPE — the
        // pipe is non-blocking and one byte is enough to wake any poller.
        // SAFETY: `byte` is a live local and the length is its size. The
        // pipe is never closed, so `wfd` stays ours. The handler only calls
        // `write`, which is async-signal-safe, and touches atomics.
        unsafe {
            libc::write(wfd, &byte as *const u8 as *const libc::c_void, 1);
        }
    }
}

/// Hook `SIGINT` and `SIGTERM` to exit the next [`run_loop`] cleanly.
///
/// Safe to call multiple times.
pub fn install_default_signal_handlers() {
    GLOBAL_RUNNING.store(true, Ordering::SeqCst);
    if SHUTDOWN_PIPE_READ.load(Ordering::SeqCst) < 0 {
        let mut fds: [libc::c_int; 2] = [-1, -1];
        // SAFETY: `fds` is a valid, writable array of the two ints `pipe2`
        // fills in; they are read only when it succeeded.
        let r = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) };
        if r == 0 {
            SHUTDOWN_PIPE_READ.store(fds[0], Ordering::SeqCst);
            SHUTDOWN_PIPE_WRITE.store(fds[1], Ordering::SeqCst);
        }
    }
    // SAFETY: `on_signal` has the `extern "C" fn(c_int)` signature `signal`
    // expects, lives for the whole program and is async-signal-safe.
    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as usize);
        libc::signal(libc::SIGTERM, on_signal as *const () as usize);
    }
}

/// Pure, clock-injected refresh timing for [`run_loop_with`].
///
/// A trailing debounce restarts on every event, but never past
/// `max_latency` after the first event of the pending burst, so a chatty
/// device cannot starve refreshes. Independently, a timer requested by the
/// refresh callback fires a [`RefreshReason::Timer`] refresh with no event.
/// When a pending burst and the timer are both due, one
/// [`RefreshReason::Hotplug`] refresh absorbs the timer.
///
/// No method reads the clock; callers pass `now`.
#[derive(Debug, Clone)]
pub struct Debounce {
    debounce: Duration,
    max_latency: Duration,
    /// Instant of the first event since the last event-driven refresh.
    first_pending: Option<Instant>,
    /// When the pending burst is flushed (debounce, capped by max_latency).
    deadline: Option<Instant>,
    /// Wake requested by the refresh callback.
    timer: Option<Instant>,
}

impl Debounce {
    /// Timing with a trailing `debounce` window capped at `max_latency`
    /// after the first pending event.
    pub fn new(debounce: Duration, max_latency: Duration) -> Self {
        Debounce {
            debounce,
            max_latency,
            first_pending: None,
            deadline: None,
            timer: None,
        }
    }

    /// Record an event at `now`: the deadline moves to `now + debounce`,
    /// but never past `first_pending + max_latency`.
    ///
    /// Never panics on a huge duration (`Duration::MAX` as "no cap"): a
    /// bound past what [`Instant`] can represent drops out, and if both do
    /// the burst is due at once.
    pub fn on_event(&mut self, now: Instant) {
        let first = *self.first_pending.get_or_insert(now);
        let trailing = now.checked_add(self.debounce);
        let cap = first.checked_add(self.max_latency);
        self.deadline = match (trailing, cap) {
            (Some(t), Some(c)) => Some(t.min(c)),
            (t, c) => t.or(c).or(Some(now)),
        };
    }

    /// Replace the requested timer wake (`None` cancels it).
    pub fn set_timer(&mut self, at: Option<Instant>) {
        self.timer = at;
    }

    /// The earliest instant at which [`Debounce::due`] can return a reason,
    /// or `None` when nothing is pending and no timer is set.
    pub fn next_deadline(&self) -> Option<Instant> {
        match (self.deadline, self.timer) {
            (Some(d), Some(t)) => Some(d.min(t)),
            (d, t) => d.or(t),
        }
    }

    /// The refresh due at `now`, if any, clearing the state it consumes.
    ///
    /// A passed event deadline yields [`RefreshReason::Hotplug`] and also
    /// clears a timer that is due by then (the refresh covers it); a timer
    /// still in the future stays set. Otherwise a passed timer yields
    /// [`RefreshReason::Timer`].
    pub fn due(&mut self, now: Instant) -> Option<RefreshReason> {
        if self.deadline.is_some_and(|d| now >= d) {
            self.deadline = None;
            self.first_pending = None;
            if self.timer.is_some_and(|t| now >= t) {
                self.timer = None;
            }
            return Some(RefreshReason::Hotplug);
        }
        if self.timer.is_some_and(|t| now >= t) {
            self.timer = None;
            return Some(RefreshReason::Timer);
        }
        None
    }
}

/// The udev subsystems both `usbeehived` and `usbeehive --watch` follow.
///
/// `net` brings netdev add, remove and rename; carrier and speed changes
/// send no uevent, and only the daemon has a refresh timer for them
/// ([`crate::net::next_refresh`]). `power_supply` follows the battery and
/// the AC supplies (a capacity tick alone changes nothing), `drm` a monitor
/// plug or unplug, and `thunderbolt` router and XDomain hot-plug.
/// [`WatchConfig::default`] stays `usb` and `typec`.
pub const HOTPLUG_SUBSYSTEMS: &[&str] =
    &["usb", "typec", "net", "power_supply", "drm", "thunderbolt"];

/// Configuration for [`run_loop_with`].
#[derive(Debug, Clone)]
pub struct WatchConfig {
    /// udev subsystems to watch.
    pub subsystems: Vec<String>,
    /// Trailing debounce: a refresh waits this long after the last event.
    pub debounce: Duration,
    /// Upper bound from the first pending event to its refresh, however
    /// often events keep arriving.
    pub max_latency: Duration,
    /// Where fault notes ([`Watcher::drain_notes`]: over-current and Type-C
    /// partner uevents) go, sent as the events arrive, before the refresh
    /// they trigger. A bounded channel, because the loop must never block on
    /// it: a full or closed channel drops the notes. `None` drops them all.
    pub fault_notes: Option<SyncSender<FaultNote>>,
}

impl Default for WatchConfig {
    /// `usb` + `typec`, 500 ms debounce, 5 s max latency, no fault-note
    /// sink.
    fn default() -> Self {
        WatchConfig {
            subsystems: WatcherConfig::default().subsystems,
            debounce: Duration::from_millis(500),
            max_latency: Duration::from_secs(5),
            fault_notes: None,
        }
    }
}

/// The over-current note of one uevent, from its `OVER_CURRENT_PORT` and
/// `OVER_CURRENT_COUNT` values: `None` when either is missing, not UTF-8
/// or does not parse ([`OverCurrentNote::from_uevent`]).
fn note_from(port: Option<&OsStr>, count: Option<&OsStr>) -> Option<OverCurrentNote> {
    OverCurrentNote::from_uevent(port?.to_str()?, count?.to_str()?)
}

/// The partner note of one uevent: `Some` only for an `add` or `remove`
/// (`add_or_remove`) in the `typec` subsystem whose `DEVTYPE` and sysname
/// parse ([`PartnerNote::from_uevent`]).
fn partner_note_from(
    add_or_remove: bool,
    subsystem: Option<&OsStr>,
    devtype: Option<&OsStr>,
    sysname: &OsStr,
) -> Option<PartnerNote> {
    if !add_or_remove || subsystem? != "typec" {
        return None;
    }
    PartnerNote::from_uevent(devtype?.to_str()?, sysname.to_str()?)
}

/// Send `notes` to `sink` without blocking: stop at the first note the
/// channel cannot take (full or disconnected) and drop the rest. Never
/// `send`: the daemon drains the receiver only when something refreshes, on
/// this loop's own thread or in a D-Bus `Refresh`, so a blocking send could
/// stall the loop for good.
fn forward_notes(sink: Option<&SyncSender<FaultNote>>, notes: Vec<FaultNote>) {
    let Some(sink) = sink else {
        return;
    };
    for note in notes {
        if sink.try_send(note).is_err() {
            break;
        }
    }
}

/// Run a debounced render loop until `SIGINT` / `SIGTERM` arrives, or
/// `on_refresh` returns an error.
///
/// `on_refresh` is invoked exactly once at startup and again at most once
/// per `debounce` window after each burst of kernel events. Callers
/// typically perform a full sysfs re-enumeration + render inside this
/// callback.
///
/// This is [`run_loop_with`] on the default subsystems with a 5 s
/// max-latency cap and no timer wakes.
///
/// ```no_run
/// use std::time::Duration;
/// use usbeehive::watch::run_loop;
///
/// run_loop(Duration::from_millis(500), |reason| {
///     println!("refresh because: {reason:?}");
///     Ok(())
/// }).unwrap();
/// ```
pub fn run_loop<F>(debounce: Duration, mut on_refresh: F) -> io::Result<()>
where
    F: FnMut(RefreshReason) -> io::Result<()>,
{
    run_loop_with(
        WatchConfig {
            debounce,
            ..WatchConfig::default()
        },
        |reason| on_refresh(reason).map(|()| None),
    )
}

/// Poll timeout in milliseconds until `deadline`, rounded up so the loop
/// does not spin through the final sub-millisecond; `None` waits forever.
fn poll_timeout_ms(deadline: Option<Instant>, now: Instant) -> i32 {
    match deadline.map(|d| d.saturating_duration_since(now)) {
        Some(d) => d.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128) as i32,
        None => -1,
    }
}

/// Run a debounced render loop on `config` until `SIGINT` / `SIGTERM`
/// arrives, or `on_refresh` returns an error.
///
/// `on_refresh` runs once at startup with [`RefreshReason::Initial`], after
/// each burst of events on `config.subsystems` with
/// [`RefreshReason::Hotplug`] (no later than `config.max_latency` after the
/// burst's first event), and with [`RefreshReason::Timer`] when a wake it
/// requested comes due. Each call returns the next wake it wants, or
/// `None` for none; the returned value replaces any earlier request.
///
/// ```no_run
/// use std::time::Duration;
/// use usbeehive::watch::{run_loop_with, WatchConfig};
///
/// let config = WatchConfig {
///     subsystems: vec!["usb".into(), "typec".into()],
///     debounce: Duration::from_millis(500),
///     max_latency: Duration::from_secs(5),
///     fault_notes: None,
/// };
/// run_loop_with(config, |reason| {
///     println!("refresh because: {reason:?}");
///     Ok(None)
/// }).unwrap();
/// ```
pub fn run_loop_with<F>(config: WatchConfig, mut on_refresh: F) -> io::Result<()>
where
    F: FnMut(RefreshReason) -> io::Result<Option<Instant>>,
{
    install_default_signal_handlers();

    let mut watcher = Watcher::with_config(&WatcherConfig {
        subsystems: config.subsystems.clone(),
    })?;
    let mut timing = Debounce::new(config.debounce, config.max_latency);
    timing.set_timer(on_refresh(RefreshReason::Initial)?);

    let shutdown_fd = SHUTDOWN_PIPE_READ.load(Ordering::SeqCst);

    while GLOBAL_RUNNING.load(Ordering::SeqCst) {
        let timeout_ms = poll_timeout_ms(timing.next_deadline(), Instant::now());
        let mut pfds = [
            libc::pollfd {
                fd: watcher.fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: shutdown_fd,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let nfds: libc::nfds_t = if shutdown_fd >= 0 { 2 } else { 1 };
        // SAFETY: `pfds` is a valid, writable array of 2 and `nfds` is at
        // most 2; `watcher` and the never-closed pipe keep both fds open.
        let r = unsafe { libc::poll(pfds.as_mut_ptr(), nfds, timeout_ms) };
        if r < 0 {
            // EINTR or other transient; loop and re-check GLOBAL_RUNNING.
            continue;
        }
        if shutdown_fd >= 0 && (pfds[1].revents & libc::POLLIN) != 0 {
            // Signal handler woke us — drain the pipe and exit. The pipe is
            // non-blocking so this can't get stuck.
            let mut buf = [0u8; 64];
            loop {
                // SAFETY: `buf` is a valid, writable local of `buf.len()`
                // bytes, and the pipe behind `shutdown_fd` is never closed.
                let n = unsafe {
                    libc::read(
                        shutdown_fd,
                        buf.as_mut_ptr() as *mut libc::c_void,
                        buf.len(),
                    )
                };
                if n <= 0 {
                    break;
                }
            }
            break;
        }
        if (pfds[0].revents & libc::POLLIN) != 0 {
            let (_, notes) = watcher.drain_notes();
            forward_notes(config.fault_notes.as_ref(), notes);
            timing.on_event(Instant::now());
        }
        if let Some(reason) = timing.due(Instant::now()) {
            timing.set_timer(on_refresh(reason)?);
        }
    }
    Ok(())
}

/// Why [`run_loop`] / [`run_loop_with`] is invoking the refresh callback.
///
/// Non-exhaustive: later releases may add reasons (e.g. resume).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RefreshReason {
    /// First call, before the watcher starts blocking.
    Initial,
    /// One or more kernel uevents arrived inside the previous debounce window.
    Hotplug,
    /// A wake the refresh callback requested; no udev event.
    Timer,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_config_defaults_to_usb_and_typec() {
        let cfg = WatcherConfig::default();
        assert!(cfg.subsystems.iter().any(|s| s == "usb"));
        assert!(cfg.subsystems.iter().any(|s| s == "typec"));
    }

    const DEBOUNCE: Duration = Duration::from_millis(500);
    const MAX_LATENCY: Duration = Duration::from_secs(5);

    #[test]
    fn debounce_fires_hotplug_after_the_window() {
        let t0 = Instant::now();
        let mut d = Debounce::new(DEBOUNCE, MAX_LATENCY);
        d.on_event(t0);
        assert_eq!(d.next_deadline(), Some(t0 + DEBOUNCE));
        assert_eq!(d.due(t0 + Duration::from_millis(499)), None);
        assert_eq!(d.due(t0 + DEBOUNCE), Some(RefreshReason::Hotplug));
        assert_eq!(d.next_deadline(), None);
    }

    #[test]
    fn debounce_timer_fires_without_an_event() {
        let t0 = Instant::now();
        let mut d = Debounce::new(DEBOUNCE, MAX_LATENCY);
        d.set_timer(Some(t0 + Duration::from_secs(2)));
        assert_eq!(d.due(t0 + Duration::from_millis(1999)), None);
        assert_eq!(
            d.due(t0 + Duration::from_secs(2)),
            Some(RefreshReason::Timer)
        );
        assert_eq!(d.next_deadline(), None);
    }

    #[test]
    fn poll_timeout_rounds_up_and_waits_forever_without_deadline() {
        let t0 = Instant::now();
        assert_eq!(poll_timeout_ms(None, t0), -1);
        assert_eq!(poll_timeout_ms(Some(t0), t0), 0);
        assert_eq!(
            poll_timeout_ms(Some(t0 + Duration::from_micros(400)), t0),
            1
        );
        assert_eq!(poll_timeout_ms(Some(t0 + DEBOUNCE), t0), 500);
    }

    /// Feed an event every `DEBOUNCE / 2` from `start`, checking `due` at
    /// each step as `run_loop_with` does, and return when it fired. The
    /// deadline must never move past `start + MAX_LATENCY`.
    fn stream_until_refresh(d: &mut Debounce, start: Instant) -> Instant {
        let step = DEBOUNCE / 2;
        let mut t = start;
        while t <= start + MAX_LATENCY * 2 {
            d.on_event(t);
            let deadline = d.next_deadline().expect("an event is pending");
            assert!(
                deadline <= start + MAX_LATENCY,
                "deadline {:?} past the cap",
                deadline - start
            );
            if let Some(reason) = d.due(t) {
                assert_eq!(reason, RefreshReason::Hotplug);
                return t;
            }
            t += step;
        }
        panic!("a continuous event stream starved the refresh");
    }

    #[test]
    fn debounce_continuous_events_refresh_at_the_max_latency_cap() {
        let t0 = Instant::now();
        let mut d = Debounce::new(DEBOUNCE, MAX_LATENCY);
        let fired = stream_until_refresh(&mut d, t0);
        // Steps are DEBOUNCE / 2 apart and divide MAX_LATENCY, so the
        // first step at or after the cap is the cap itself.
        assert_eq!(fired, t0 + MAX_LATENCY);
        assert_eq!(d.next_deadline(), None);
    }

    #[test]
    fn debounce_next_event_after_a_refresh_starts_a_fresh_window() {
        let t0 = Instant::now();
        let mut d = Debounce::new(DEBOUNCE, MAX_LATENCY);
        let fired = stream_until_refresh(&mut d, t0);

        let e = fired + Duration::from_millis(100);
        d.on_event(e);
        assert_eq!(d.next_deadline(), Some(e + DEBOUNCE));
        assert_eq!(d.due(e + DEBOUNCE), Some(RefreshReason::Hotplug));

        // A new burst is capped from its own first event, not from t0.
        let e2 = e + Duration::from_secs(1);
        assert_eq!(stream_until_refresh(&mut d, e2), e2 + MAX_LATENCY);
    }

    #[test]
    fn debounce_event_and_due_timer_coalesce_into_one_hotplug() {
        let t0 = Instant::now();
        let mut d = Debounce::new(DEBOUNCE, MAX_LATENCY);
        d.on_event(t0);
        d.set_timer(Some(t0 + Duration::from_millis(100)));
        let now = t0 + DEBOUNCE;
        assert_eq!(d.due(now), Some(RefreshReason::Hotplug));
        assert_eq!(d.due(now), None);
        assert_eq!(d.next_deadline(), None);
    }

    #[test]
    fn debounce_hotplug_keeps_a_timer_that_is_not_due_yet() {
        // IN-06: only a due timer is absorbed by an event-driven refresh.
        let t0 = Instant::now();
        let mut d = Debounce::new(DEBOUNCE, MAX_LATENCY);
        let wake = t0 + Duration::from_secs(10);
        d.on_event(t0);
        d.set_timer(Some(wake));
        assert_eq!(d.due(t0 + DEBOUNCE), Some(RefreshReason::Hotplug));
        assert_eq!(d.next_deadline(), Some(wake));
        assert_eq!(d.due(wake), Some(RefreshReason::Timer));
    }

    #[test]
    fn debounce_huge_durations_never_panic() {
        // WR-05: `Duration::MAX` as "no cap" must not overflow `Instant`.
        let t0 = Instant::now();
        let mut d = Debounce::new(DEBOUNCE, Duration::MAX);
        d.on_event(t0);
        assert_eq!(d.next_deadline(), Some(t0 + DEBOUNCE));
        assert_eq!(d.due(t0 + DEBOUNCE), Some(RefreshReason::Hotplug));

        let mut d = Debounce::new(Duration::MAX, MAX_LATENCY);
        d.on_event(t0);
        assert_eq!(d.next_deadline(), Some(t0 + MAX_LATENCY));

        let mut d = Debounce::new(Duration::MAX, Duration::MAX);
        d.on_event(t0);
        assert_eq!(d.due(t0), Some(RefreshReason::Hotplug));
    }

    #[test]
    fn debounce_set_timer_none_cancels_the_wake() {
        let t0 = Instant::now();
        let mut d = Debounce::new(DEBOUNCE, MAX_LATENCY);
        d.set_timer(Some(t0 + Duration::from_secs(1)));
        assert_eq!(d.next_deadline(), Some(t0 + Duration::from_secs(1)));
        d.set_timer(None);
        assert_eq!(d.next_deadline(), None);
        assert_eq!(d.due(t0 + Duration::from_secs(10)), None);
    }

    #[test]
    fn watch_config_defaults() {
        let cfg = WatchConfig::default();
        assert_eq!(cfg.subsystems, vec!["usb".to_string(), "typec".to_string()]);
        assert_eq!(cfg.debounce, Duration::from_millis(500));
        assert_eq!(cfg.max_latency, Duration::from_secs(5));
        assert!(cfg.fault_notes.is_none());
    }

    #[test]
    fn hotplug_subsystems_match_the_daemon_and_default_stays_usb_typec() {
        assert_eq!(
            HOTPLUG_SUBSYSTEMS,
            &["usb", "typec", "net", "power_supply", "drm", "thunderbolt"]
        );
        assert_eq!(
            WatchConfig::default().subsystems,
            vec!["usb".to_string(), "typec".to_string()]
        );
    }

    fn os(s: &str) -> Option<&OsStr> {
        Some(OsStr::new(s))
    }

    #[test]
    fn note_from_parses_a_valid_pair() {
        let note = note_from(os("/devices/pci0000:00/usb1/1-0:1.0/usb1-port2"), os("3")).unwrap();
        assert_eq!(note.bus_port, "1-2");
        assert_eq!(note.count, 3);
    }

    #[test]
    fn note_from_needs_both_values() {
        assert_eq!(note_from(os("usb1-port2"), None), None);
        assert_eq!(note_from(None, os("3")), None);
        assert_eq!(note_from(None, None), None);
    }

    #[test]
    fn note_from_rejects_non_utf8_and_malformed_values() {
        use std::os::unix::ffi::OsStrExt;
        let bad_port = OsStr::from_bytes(b"usb1-port\xff2");
        assert_eq!(note_from(Some(bad_port), os("3")), None);
        let bad_count = OsStr::from_bytes(b"\xff");
        assert_eq!(note_from(os("usb1-port2"), Some(bad_count)), None);
        assert_eq!(note_from(os("usb1-port2"), os("-3")), None);
        assert_eq!(note_from(os("usb1-port2"), os("3 ")), None);
        assert_eq!(note_from(os("usb1-port2"), os("")), None);
        assert_eq!(note_from(os("not-a-port"), os("3")), None);
    }

    fn note(bus_port: &str, count: u32) -> FaultNote {
        OverCurrentNote {
            bus_port: bus_port.into(),
            count,
        }
        .into()
    }

    #[test]
    fn partner_note_from_takes_typec_partner_adds_and_removes() {
        let partner = |add_or_remove, subsystem, devtype| {
            partner_note_from(
                add_or_remove,
                subsystem,
                devtype,
                OsStr::new("port1-partner"),
            )
        };
        let typec = os("typec");
        let devtype = os("typec_partner");
        assert_eq!(
            partner(true, typec, devtype),
            Some(PartnerNote {
                port_name: "port1".into()
            })
        );
        // A `change` (identity discovered, role swap) is not a new partner.
        assert_eq!(partner(false, typec, devtype), None);
        assert_eq!(partner(true, os("usb"), devtype), None);
        assert_eq!(partner(true, None, devtype), None);
        assert_eq!(partner(true, typec, os("typec_cable")), None);
        assert_eq!(partner(true, typec, None), None);
    }

    #[test]
    fn forward_notes_stops_at_a_full_channel() {
        let (tx, rx) = std::sync::mpsc::sync_channel(2);
        forward_notes(
            Some(&tx),
            vec![note("1-1", 1), note("1-2", 2), note("1-3", 3)],
        );
        let got: Vec<_> = rx.try_iter().collect();
        assert_eq!(got, vec![note("1-1", 1), note("1-2", 2)]);
    }

    #[test]
    fn forward_notes_survives_a_dropped_receiver() {
        let (tx, rx) = std::sync::mpsc::sync_channel(2);
        drop(rx);
        forward_notes(Some(&tx), vec![note("1-1", 1), note("1-2", 2)]);
    }

    #[test]
    fn forward_notes_without_a_sink_is_a_no_op() {
        forward_notes(None, vec![note("1-1", 1)]);
    }

    // Real watcher construction needs libudev. Inside this repo's CI we have
    // it (CI installs libudev-dev), so this test runs there. On systems
    // without libudev or in sandboxed builds it'll fail gracefully — that's
    // an environmental error, not a logic bug.
    #[test]
    #[cfg(target_os = "linux")]
    fn watcher_can_open_and_close() {
        match Watcher::new() {
            Ok(w) => {
                assert!(w.fd() >= 0);
            }
            Err(e) => {
                eprintln!("Watcher::new failed (libudev unavailable?): {e}");
            }
        }
    }
}
