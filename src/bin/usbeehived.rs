//! `usbeehived` — D-Bus daemon exposing the usbeehive snapshot.
//!
//! Hosts `org.usbeehive.Devices5` and `org.usbeehive.Devices6` on one
//! object path of the session bus (see [`usbeehive::dbus`]). The first
//! enumeration runs before the bus name is requested, so a client that sees
//! the name finds the complete list and `Generation` 1; it emits no signal.
//! The name is exclusive: a second daemon exits with an error.
//!
//! A background thread runs the libudev hot-plug
//! loop, refreshes the [`DeviceManager`] under a mutex, plans the
//! Devices5 signals with [`usbeehive::dbus::emit::plan_v5`] and the
//! Devices6 signals with [`usbeehive::dbus::emit::plan_v6`] and, after
//! releasing the mutex, emits them in planning order across every
//! refresher ([`usbeehive::dbus::emit::refresh_and_send`]): (`DeviceAdded` / `DeviceRemoved` /
//! `DeviceChanged` / `CapabilityDegraded` / `CapabilityRestored` /
//! `DataRateDegraded` / `DataRateRestored`, then `DevicesChanged` /
//! `VerdictChanged`) as the snapshot changes. Its first pass runs once the
//! udev monitor is open and signals what changed since the first
//! enumeration. The daemon exits with status 0 only after SIGINT or SIGTERM;
//! when the thread fails or panics, the status is 1.
//!
//! Connect and disconnect events are always logged to stderr.
//!
//! ```sh
//! cargo run --no-default-features --features dbus --bin usbeehived
//! gdbus call --session --dest org.usbeehive.Devices \
//!     --object-path /org/usbeehive/Devices \
//!     --method org.usbeehive.Devices5.ListDevices
//! ```
//!
//! ## systemd user service
//!
//! `usbeehived --install-service` writes a unit to
//! `$XDG_CONFIG_HOME/systemd/user/usbeehived.service` (default
//! `~/.config/systemd/user/`) with `ExecStart` set to the current binary
//! path, then runs `systemctl --user daemon-reload` and prints the next
//! steps. A path systemd cannot run is refused. Symmetric
//! `--uninstall-service` stops, disables, and removes it.
//!
//! The unit is wanted by both `default.target` and `graphical-session.target`:
//! it starts with the user manager (headless logins included) and again at
//! every graphical login, because a GNOME logout stops the daemon while the
//! user manager and `default.target` stay up.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc::{RecvError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use usbeehive::dbus::{emit, Devices6Iface, DevicesIface, State, BUS_NAME, OBJECT_PATH};
use usbeehive::fault::FaultNote;
use usbeehive::watch::{run_loop_with, RefreshReason, WatchConfig};
use usbeehive::DeviceManager;

use zbus::{block_on, connection};

const SERVICE_FILE_NAME: &str = "usbeehived.service";

/// udev subsystems the daemon watches: the shared
/// [`usbeehive::watch::HOTPLUG_SUBSYSTEMS`], which `usbeehive --watch`
/// follows too. Feature phases append there.
const DAEMON_SUBSYSTEMS: &[&str] = usbeehive::watch::HOTPLUG_SUBSYSTEMS;

/// Trailing debounce of the hot-plug loop: about 1.5 s, the settle window
/// that folds a dock's burst into one refresh (LIVE-01).
const DAEMON_DEBOUNCE: Duration = Duration::from_millis(1500);

/// Longest a continuous event stream may delay a refresh.
const DAEMON_MAX_LATENCY: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None => match run_daemon() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("usbeehived: {e}");
                ExitCode::FAILURE
            }
        },
        Some("--install-service") => match install_service() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("usbeehived: install failed: {e}");
                ExitCode::FAILURE
            }
        },
        Some("--uninstall-service") => match uninstall_service() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("usbeehived: uninstall failed: {e}");
                ExitCode::FAILURE
            }
        },
        Some("--help" | "-h") => {
            print_help();
            ExitCode::SUCCESS
        }
        Some("--version" | "-V") => {
            println!("usbeehived {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("usbeehived: unknown argument: {other}");
            print_help();
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!(
        "usbeehived {} — D-Bus daemon for usbeehive\n\
         \n\
         USAGE:\n\
         \x20   usbeehived                     Run the daemon (default)\n\
         \x20   usbeehived --install-service   Install systemd user unit and reload\n\
         \x20   usbeehived --uninstall-service Stop, disable, and remove the unit\n\
         \x20   usbeehived --help              Show this help\n\
         \x20   usbeehived --version           Show version",
        env!("CARGO_PKG_VERSION")
    );
}

/// The state the daemon starts serving with: `manager` refreshed once, so
/// `Generation` is 1 and the snapshot is complete before any client can ask.
/// The refresh plans no signal (Devices6 spec 8.2: the initial enumeration
/// emits nothing).
fn primed_state(manager: DeviceManager) -> State {
    let mut state = State::new(manager);
    state.refresh();
    state
}

/// Refresh `state` and plan the signals of what changed: Devices5 first,
/// then Devices6. Also returns the next wake: the earlier of two reasons.
/// 5 s ahead while the snapshot holds a USB network adapter (its carrier and
/// speed change without a uevent), and the on-battery hold deadline
/// (`State::battery_wake`, D-11), so the held verdict appears on time
/// without a uevent. A D-Bus `Refresh` call also updates the battery wake,
/// but the hot-plug loop picks it up only at its own next refresh.
fn refresh_and_plan(
    state: &mut State,
    origin: emit::Origin,
) -> (Vec<emit::Signal>, Option<Instant>) {
    let diff = state.refresh();
    let net_wake =
        usbeehive::net::next_refresh(&state.manager.snapshot().net_adapters, Instant::now());
    let wake = [net_wake, state.battery_wake].into_iter().flatten().min();
    let mut signals = emit::plan_v5(state.manager.devices(), &diff);
    signals.extend(emit::plan_v6(state, &diff, origin));
    (signals, wake)
}

/// The message for a failed connection setup. A taken bus name says who has
/// it and how to stop that one; any other error keeps its own text.
fn connection_error(e: zbus::Error) -> String {
    match e {
        zbus::Error::NameTaken => format!(
            "another usbeehived already owns {BUS_NAME} \
             (stop it with: systemctl --user stop usbeehived)"
        ),
        e => e.to_string(),
    }
}

/// How the daemon ends, from what the hot-plug thread left on the quit
/// channel: its result, or an error when it panicked (the panic drops the
/// sender unused).
fn worker_exit(received: Result<Result<(), String>, RecvError>) -> Result<(), String> {
    received.unwrap_or_else(|RecvError| Err("the hot-plug thread panicked".into()))
}

fn run_daemon() -> Result<(), String> {
    eprintln!("usbeehived {}: starting…", env!("CARGO_PKG_VERSION"));

    // Manager + state are shared between dispatch thread (zbus) and the
    // background hot-plug thread.
    if let Some(message) = usbeehive::fingerprints::check(|k| std::env::var(k).ok()) {
        eprintln!("usbeehived: {message}");
    }
    // Enumerate before the bus name appears: clients list the devices as
    // soon as they see it.
    let mut state = primed_state(DeviceManager::new().with_system_names());
    // Fault uevents (over-current, Type-C partner add / remove) travel from
    // the watcher to the fault tracker through a bounded channel: the
    // watcher never blocks on it (a full channel drops notes) and every
    // refresh, a D-Bus `Refresh` included, drains it first.
    let (notes_tx, notes_rx) = std::sync::mpsc::sync_channel(usbeehive::fault::MAX_PENDING_NOTES);
    state.set_fault_notes(notes_rx);
    let state = Arc::new(Mutex::new(state));
    let iface = DevicesIface {
        state: state.clone(),
    };
    let iface6 = Devices6Iface {
        state: state.clone(),
    };

    // Build the session-bus connection and register both interfaces on the
    // one path: `serve_at` only replaces an interface of the same name.
    // The name is exclusive: zbus would by default take it from a running
    // daemon, which then lives on unreachable.
    // zbus 6 has no blocking API: the builder is async. Once built, the
    // connection is served by zruntime's helper thread while no thread is
    // inside `block_on`, so main() may block on the quit channel below.
    let connection = block_on(
        connection::Builder::session()
            .name(BUS_NAME)
            .allow_name_replacements(false)
            .replace_existing_names(false)
            .serve_at(OBJECT_PATH, iface)
            .serve_at(OBJECT_PATH, iface6)
            .build(),
    )
    .map_err(connection_error)?;

    eprintln!(
        "usbeehived: registered {} (org.usbeehive.Devices5, org.usbeehive.Devices6) at {} on the session bus",
        BUS_NAME, OBJECT_PATH
    );

    // The hot-plug thread sends its result here when it ends.
    let (quit_tx, quit_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let watcher_state = state.clone();
    let watcher_conn = connection.clone();
    thread::spawn(move || {
        let result = watch_and_signal(&watcher_conn, &watcher_state, notes_tx);
        let _ = quit_tx.send(result);
    });

    // Block here until the hot-plug thread ends: `Ok` after SIGINT/SIGTERM
    // (`usbeehive::watch::install_default_signal_handlers`), an error for
    // anything else, so systemd's `Restart=on-failure` applies.
    worker_exit(quit_rx.recv())?;
    eprintln!("usbeehived: shutting down");
    Ok(())
}

/// The hot-plug thread: follow uevents, refresh `state` and send the signals
/// on `conn`. Returns `Ok` only when a signal ended the loop.
fn watch_and_signal(
    conn: &zbus::Connection,
    state: &Mutex<State>,
    notes: SyncSender<FaultNote>,
) -> Result<(), String> {
    // The emitter is bound to the connection and the object path, so the
    // Devices5 interface's emitter also sends the Devices6 signals.
    let object_server = conn.object_server();
    let iface_ref = block_on(object_server.interface::<_, DevicesIface>(OBJECT_PATH))
        .map_err(|e| format!("cannot resolve interface for signals: {e}"))?;
    let emitter = iface_ref.signal_emitter();
    let config = WatchConfig {
        subsystems: DAEMON_SUBSYSTEMS.iter().map(|s| s.to_string()).collect(),
        debounce: DAEMON_DEBOUNCE,
        max_latency: DAEMON_MAX_LATENCY,
        fault_notes: Some(notes),
    };
    run_loop_with(config, |reason| {
        // The first pass (`RefreshReason::Initial`) is an ordinary refresh:
        // it runs after the udev monitor opened and diffs against the primed
        // snapshot, so it signals exactly what changed in between and
        // nothing on an unchanged tree.
        let origin = match reason {
            RefreshReason::Timer => emit::Origin::Timer,
            _ => emit::Origin::Hotplug,
        };
        // Refresh and plan the signals under the lock, then drop the guard
        // before any D-Bus call: a slow bus or a method call waiting on the
        // same lock must never stall the refresh thread. `refresh_and_send`
        // keeps the sends in planning order across this thread and both
        // `Refresh` methods (WR-01).
        let wake = block_on(emit::refresh_and_send(state, emitter, |state| {
            refresh_and_plan(state, origin)
        }));
        let _ = io::stderr().flush();
        Ok(wake)
    })
    .map_err(|e| format!("hot-plug loop exited: {e}"))
}

fn user_unit_dir() -> Result<PathBuf, String> {
    resolve_unit_dir(
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

fn resolve_unit_dir(
    xdg_config_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> Result<PathBuf, String> {
    if let Some(dir) = xdg_config_home {
        let p = PathBuf::from(dir);
        if p.is_absolute() {
            return Ok(p.join("systemd/user"));
        }
    }
    let home = home.ok_or("HOME is not set")?;
    Ok(PathBuf::from(home).join(".config/systemd/user"))
}

/// The `ExecStart=` value for the binary at `path`: in double quotes, with
/// `%` doubled so systemd reads no specifier. `$` stays single: systemd
/// substitutes no variable in the executable path, and `$$` would name
/// another file.
///
/// A path systemd cannot run is an error. It refuses an executable path with
/// quotes or a backslash even when they are escaped, a control character can
/// end the line, and a unit file is UTF-8.
fn exec_start_value(path: &Path) -> Result<String, String> {
    match path.to_str() {
        Some(p) if !p.contains(|c: char| c.is_control() || matches!(c, '"' | '\'' | '\\')) => {
            Ok(format!("\"{}\"", p.replace('%', "%%")))
        }
        _ => Err(format!(
            "systemd cannot run a binary at {path:?}: the path holds a quote, a backslash, \
             a control character or invalid UTF-8. Move usbeehived to another directory and \
             run --install-service from there"
        )),
    }
}

fn render_unit(exec_start: &Path) -> Result<String, String> {
    Ok(format!(
        "[Unit]\n\
         Description=usbeehive D-Bus daemon (USB device watcher)\n\
         Documentation=https://github.com/abrauchli/usbeehive\n\
         After=dbus.socket graphical-session.target\n\
         Requires=dbus.socket\n\
         \n\
         [Service]\n\
         Type=dbus\n\
         BusName={bus}\n\
         ExecStart={exec}\n\
         Restart=on-failure\n\
         RestartSec=2\n\
         \n\
         [Install]\n\
         WantedBy=default.target graphical-session.target\n",
        bus = BUS_NAME,
        exec = exec_start_value(exec_start)?,
    ))
}

/// Write the unit for the binary `exe` into `dir`. Returns its path and
/// whether it replaced an existing unit. An unusable `exe` fails before
/// anything is created.
fn write_unit(dir: &Path, exe: &Path) -> Result<(PathBuf, bool), String> {
    let unit = render_unit(exe)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    let path = dir.join(SERVICE_FILE_NAME);
    let existed = path.exists();
    std::fs::write(&path, unit).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok((path, existed))
}

/// The commands to run after `--install-service`. An update must restart the
/// daemon (`enable --now` leaves a running one alone) and re-create the
/// links of a changed `[Install]` section.
fn next_steps(existed: bool) -> Vec<&'static str> {
    let mut steps = if existed {
        vec![
            "systemctl --user reenable usbeehived.service",
            "systemctl --user restart usbeehived.service",
        ]
    } else {
        vec!["systemctl --user enable --now usbeehived.service"]
    };
    steps.extend([
        "systemctl --user status usbeehived.service",
        "journalctl --user -u usbeehived.service -f",
    ]);
    steps
}

fn install_service() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot resolve current exe: {e}"))?;
    let exe = exe
        .canonicalize()
        .map_err(|e| format!("cannot canonicalize {}: {e}", exe.display()))?;

    let (path, existed) = write_unit(&user_unit_dir()?, &exe)?;

    eprintln!(
        "usbeehived: {} {}",
        if existed { "updated" } else { "installed" },
        path.display()
    );
    eprintln!("usbeehived:   ExecStart={}", exe.display());

    match Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .status()
    {
        Ok(s) if s.success() => {}
        Ok(s) => eprintln!("usbeehived: systemctl --user daemon-reload exited with {s}"),
        Err(e) => eprintln!("usbeehived: could not run systemctl ({e}); skip daemon-reload"),
    }

    println!("Next steps:");
    for step in next_steps(existed) {
        println!("  {step}");
    }
    Ok(())
}

fn uninstall_service() -> Result<(), String> {
    let dir = user_unit_dir()?;
    let path = dir.join(SERVICE_FILE_NAME);

    // Best-effort stop+disable+reset before removing. The unit may not be
    // enabled, loaded, or systemctl may be absent — suppress noise from
    // those expected "nothing to do" cases.
    let quiet = |args: &[&str]| {
        let _ = Command::new("systemctl")
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    };
    quiet(&["--user", "disable", "--now", SERVICE_FILE_NAME]);

    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("remove {}: {e}", path.display()))?;
        eprintln!("usbeehived: removed {}", path.display());
    } else {
        eprintln!(
            "usbeehived: no unit at {} (already uninstalled)",
            path.display()
        );
    }

    quiet(&["--user", "daemon-reload"]);
    quiet(&["--user", "reset-failed", SERVICE_FILE_NAME]);
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/fixture_builder.rs"]
mod fixture_builder;

#[cfg(test)]
mod tests {
    use super::fixture_builder::{TempRoot, UsbDeviceFixture};
    use super::*;
    use std::ffi::OsStr;
    use usbeehive::Sysfs;

    /// Plug a USB stick in at `bus_port`.
    fn plug(root: &Path, bus_port: &str, dev_num: u32) {
        UsbDeviceFixture {
            bus_port,
            vendor: 0x0781,
            product: 0x5581,
            product_name: "Ultra",
            manufacturer: "SanDisk",
            serial: "",
            speed_mbps: 5000,
            max_power_ma: 896,
            version: " 3.20",
            device_class: 0x00,
            bus_num: 2,
            dev_num,
            removable: "removable",
            interfaces: &[],
        }
        .write(root);
    }

    fn primed_fixture(root: &Path) -> State {
        primed_state(DeviceManager::with_sysfs(Sysfs::with_root(root)))
    }

    #[test]
    fn the_served_state_starts_complete_at_generation_one() {
        let root = TempRoot::new("daemon-primed");
        plug(root.path(), "2-1", 2);
        let state = primed_fixture(root.path());
        assert_eq!(state.generation, 1);
        let ids: Vec<String> = state.manager.devices().iter().map(|d| d.id()).collect();
        assert_eq!(ids, ["usb:2-1"]);
    }

    #[test]
    fn the_first_loop_pass_announces_what_was_plugged_since_priming() {
        let root = TempRoot::new("daemon-gap");
        plug(root.path(), "2-1", 2);
        let mut state = primed_fixture(root.path());
        plug(root.path(), "2-2", 3);
        let (signals, _) = refresh_and_plan(&mut state, emit::Origin::Hotplug);
        assert!(
            signals
                .iter()
                .any(|s| matches!(s, emit::Signal::DeviceAdded { id, .. } if id == "usb:2-2")),
            "{signals:?}"
        );
        assert!(
            signals.iter().any(|s| matches!(
                s,
                emit::Signal::DevicesChanged { generation: 2, kind, root_id, .. }
                    if kind == "added" && root_id == "usb:2-2"
            )),
            "{signals:?}"
        );
    }

    #[test]
    fn the_first_loop_pass_over_an_unchanged_tree_signals_nothing() {
        let root = TempRoot::new("daemon-quiet");
        plug(root.path(), "2-1", 2);
        let mut state = primed_fixture(root.path());
        let (signals, _) = refresh_and_plan(&mut state, emit::Origin::Hotplug);
        assert!(signals.is_empty(), "{signals:?}");
        assert_eq!(state.generation, 1);
    }

    #[test]
    fn only_a_clean_worker_end_is_a_clean_exit() {
        assert_eq!(worker_exit(Ok(Ok(()))), Ok(()));
        assert_eq!(
            worker_exit(Ok(Err("hot-plug loop exited: no udev".into()))),
            Err("hot-plug loop exited: no udev".into())
        );
        // A panicking thread drops its sender without sending.
        let (tx, rx) = std::sync::mpsc::channel();
        drop(tx);
        let err = worker_exit(rx.recv()).unwrap_err();
        assert!(err.contains("hot-plug thread panicked"), "{err}");
    }

    #[test]
    fn a_taken_name_says_who_owns_it_and_how_to_stop_it() {
        let taken = connection_error(zbus::Error::NameTaken);
        assert!(taken.contains(BUS_NAME), "{taken}");
        assert!(
            taken.contains("systemctl --user stop usbeehived"),
            "{taken}"
        );
        let other = zbus::Error::Failure("no bus".into());
        let text = other.to_string();
        assert_eq!(connection_error(other), text);
    }

    #[test]
    fn daemon_watches_usb_typec_net_power_supply_drm_and_thunderbolt() {
        assert_eq!(
            DAEMON_SUBSYSTEMS,
            ["usb", "typec", "net", "power_supply", "drm", "thunderbolt"]
        );
    }

    #[test]
    fn daemon_debounce_is_about_one_and_a_half_seconds() {
        assert_eq!(DAEMON_DEBOUNCE, Duration::from_millis(1500));
        assert_eq!(DAEMON_MAX_LATENCY, Duration::from_secs(5));
    }

    #[test]
    fn render_unit_substitutes_exec_start() {
        let unit = render_unit(Path::new("/opt/usbeehived/usbeehived")).unwrap();
        assert!(unit.contains("\nExecStart=\"/opt/usbeehived/usbeehived\"\n"));
        assert!(unit.contains(&format!("BusName={BUS_NAME}\n")));
        assert!(unit.contains("Type=dbus\n"));
        assert!(unit.contains("[Install]\nWantedBy=default.target graphical-session.target\n"));
        assert!(unit.contains("\nAfter=dbus.socket graphical-session.target\n"));
        assert!(unit.contains("\nRequires=dbus.socket\n"));
        // Ordered after the graphical session, never stopped with it: a
        // logout must not take down a daemon started for headless use.
        assert!(!unit.contains("PartOf="));
        assert!(!unit.contains("BindsTo="));
    }

    #[test]
    fn exec_start_quotes_spaces_and_doubles_percent_signs() {
        for (path, value) in [
            (
                "/home/u/My Apps/usbeehived",
                r#""/home/u/My Apps/usbeehived""#,
            ),
            ("/opt/100%h/usbeehived", r#""/opt/100%%h/usbeehived""#),
            ("/opt/$HOME/usbeehived", r#""/opt/$HOME/usbeehived""#),
        ] {
            assert_eq!(exec_start_value(Path::new(path)).as_deref(), Ok(value));
        }
    }

    #[test]
    fn an_unusable_binary_path_is_refused_before_anything_is_written() {
        use std::os::unix::ffi::OsStrExt;
        let root = TempRoot::new("daemon-refused-path");
        let dir = root.path().join("systemd/user");
        for path in [
            &b"/opt/a\nb/usbeehived"[..],
            b"/opt/a\x1bb/usbeehived",
            b"/opt/a\"b/usbeehived",
            b"/opt/a'b/usbeehived",
            b"/opt/a\\b/usbeehived",
            b"/opt/a\xffb/usbeehived",
        ] {
            let path = Path::new(OsStr::from_bytes(path));
            let err = write_unit(&dir, path).unwrap_err();
            assert!(err.contains(&format!("{path:?}")), "{err}");
            assert!(!err.contains(char::is_control), "{err:?}");
        }
        assert!(!dir.exists());
    }

    #[test]
    fn an_update_restarts_the_daemon_and_a_first_install_starts_it() {
        let root = TempRoot::new("daemon-install");
        let dir = root.path().join("systemd/user");
        let exe = Path::new("/opt/usbeehived/usbeehived");
        let (path, existed) = write_unit(&dir, exe).unwrap();
        assert_eq!(path, dir.join(SERVICE_FILE_NAME));
        assert!(!existed);
        assert!(write_unit(&dir, exe).unwrap().1);

        let first = next_steps(false).join("\n");
        assert!(first.contains("enable --now"), "{first}");
        assert!(!first.contains("restart"), "{first}");
        let update = next_steps(true).join("\n");
        assert!(update.contains("--user reenable"), "{update}");
        assert!(update.contains("--user restart"), "{update}");
        assert!(!update.contains("enable --now"), "{update}");
    }

    #[test]
    fn render_unit_matches_reference_unit() {
        const REFERENCE: &str = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/systemd/usbeehived.service"
        ));
        fn key_lines(unit: &str) -> Vec<&str> {
            unit.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("ExecStart="))
                .collect()
        }
        let rendered = render_unit(Path::new("/opt/usbeehived/usbeehived")).unwrap();
        assert_eq!(
            key_lines(REFERENCE),
            key_lines(&rendered),
            "systemd/usbeehived.service and render_unit (src/bin/usbeehived.rs) disagree"
        );
    }

    #[test]
    fn resolve_unit_dir_prefers_absolute_xdg() {
        let xdg = OsStr::new("/srv/xdg");
        let home = OsStr::new("/home/u");
        let dir = resolve_unit_dir(Some(xdg), Some(home)).unwrap();
        assert_eq!(dir, PathBuf::from("/srv/xdg/systemd/user"));
    }

    #[test]
    fn resolve_unit_dir_ignores_relative_xdg() {
        let xdg = OsStr::new("relative/config");
        let home = OsStr::new("/home/u");
        let dir = resolve_unit_dir(Some(xdg), Some(home)).unwrap();
        assert_eq!(dir, PathBuf::from("/home/u/.config/systemd/user"));
    }

    #[test]
    fn resolve_unit_dir_falls_back_to_home() {
        let home = OsStr::new("/home/u");
        let dir = resolve_unit_dir(None, Some(home)).unwrap();
        assert_eq!(dir, PathBuf::from("/home/u/.config/systemd/user"));
    }

    #[test]
    fn resolve_unit_dir_errors_without_home_or_absolute_xdg() {
        assert!(resolve_unit_dir(None, None).is_err());
        assert!(resolve_unit_dir(Some(OsStr::new("rel")), None).is_err());
    }
}
