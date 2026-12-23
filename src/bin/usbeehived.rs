//! `usbeehived` — D-Bus daemon exposing the usbeehive snapshot.
//!
//! Hosts `org.usbeehive.Devices5` and `org.usbeehive.Devices6` on one
//! object path of the session bus (see [`usbeehive::dbus`]). A background thread runs the libudev hot-plug
//! loop, refreshes the [`DeviceManager`] under a mutex, plans the
//! Devices5 signals with [`usbeehive::dbus::emit::plan_v5`] and the
//! Devices6 signals with [`usbeehive::dbus::emit::plan_v6`] and, after
//! releasing the mutex, emits them in planning order across every
//! refresher ([`usbeehive::dbus::emit::refresh_and_send`]): (`DeviceAdded` / `DeviceRemoved` /
//! `DeviceChanged` / `CapabilityDegraded` / `CapabilityRestored` /
//! `DataRateDegraded` / `DataRateRestored`, then `DevicesChanged` /
//! `VerdictChanged`) as the snapshot changes.
//!
//! Run with `RUST_LOG=info` for connect/disconnect tracing on stderr.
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
//! path, then runs `systemctl --user daemon-reload`. Symmetric
//! `--uninstall-service` stops, disables, and removes it.
//!
//! The unit is wanted by both `default.target` and `graphical-session.target`:
//! it starts with the user manager (headless logins included) and again at
//! every graphical login, because a GNOME logout stops the daemon while the
//! user manager and `default.target` stay up.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use usbeehive::dbus::{emit, Devices6Iface, DevicesIface, State, BUS_NAME, OBJECT_PATH};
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

fn run_daemon() -> Result<(), Box<dyn std::error::Error>> {
    eprintln!("usbeehived {}: starting…", env!("CARGO_PKG_VERSION"));

    // Manager + state are shared between dispatch thread (zbus) and the
    // background hot-plug thread.
    if let Some(message) = usbeehive::fingerprints::check(|k| std::env::var(k).ok()) {
        eprintln!("usbeehived: {message}");
    }
    let manager = DeviceManager::new().with_system_names();
    let state = Arc::new(Mutex::new(State::new(manager)));
    let iface = DevicesIface {
        state: state.clone(),
    };
    let iface6 = Devices6Iface {
        state: state.clone(),
    };

    // Build the session-bus connection and register both interfaces on the
    // one path: `serve_at` only replaces an interface of the same name.
    // zbus 6 has no blocking API: the builder is async. Once built, the
    // connection is served by zruntime's helper thread while no thread is
    // inside `block_on`, so main() may block on the quit channel below.
    let connection = block_on(
        connection::Builder::session()
            .name(BUS_NAME)
            .serve_at(OBJECT_PATH, iface)
            .serve_at(OBJECT_PATH, iface6)
            .build(),
    )?;

    eprintln!(
        "usbeehived: registered {} (org.usbeehive.Devices5, org.usbeehive.Devices6) at {} on the session bus",
        BUS_NAME, OBJECT_PATH
    );

    // Channel used by the hot-plug thread to tell main() to exit cleanly.
    let (quit_tx, quit_rx) = std::sync::mpsc::channel::<()>();
    let watcher_state = state.clone();
    let watcher_conn = connection.clone();
    // Fault uevents (over-current, Type-C partner add / remove) travel from
    // the watcher to the fault tracker through a bounded channel: the
    // watcher never blocks on it (a full channel drops notes) and the
    // refresh below drains it on this thread.
    let (oc_tx, oc_rx) = std::sync::mpsc::sync_channel(usbeehive::fault::MAX_PENDING_NOTES);

    thread::spawn(move || {
        // The emitter is bound to the connection and the object path, so the
        // Devices5 interface's emitter also sends the Devices6 signals.
        let object_server = watcher_conn.object_server();
        let iface_ref = match block_on(object_server.interface::<_, DevicesIface>(OBJECT_PATH)) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("usbeehived: cannot resolve interface for signals: {e}");
                let _ = quit_tx.send(());
                return;
            }
        };
        let emitter = iface_ref.signal_emitter();
        let config = WatchConfig {
            subsystems: DAEMON_SUBSYSTEMS.iter().map(|s| s.to_string()).collect(),
            debounce: DAEMON_DEBOUNCE,
            max_latency: DAEMON_MAX_LATENCY,
            fault_notes: Some(oc_tx),
        };
        // `Timer` refreshes like `Hotplug`. Every refresh, the initial one
        // included, returns the next wake: the earlier of two reasons. 5 s
        // ahead while the snapshot holds a USB network adapter (its carrier
        // and speed change without a uevent), and the on-battery hold
        // deadline (`State::battery_wake`, D-11), so the held verdict
        // appears on time without a uevent. A D-Bus `Refresh` call also
        // updates the battery wake, but this loop picks it up only at its
        // own next refresh.
        let result = run_loop_with(config, |reason| {
            let origin = match reason {
                RefreshReason::Timer => emit::Origin::Timer,
                _ => emit::Origin::Hotplug,
            };
            // Refresh and plan the signals under the lock, then drop the
            // guard before any D-Bus call: a slow bus or a method call
            // waiting on the same lock must never stall the refresh thread.
            // `refresh_and_send` keeps the sends in planning order across
            // this thread and both `Refresh` methods (WR-01). Devices5
            // signals first, then Devices6 (`plan_v6`).
            let wake = block_on(emit::refresh_and_send(&watcher_state, emitter, |state| {
                state.note_faults(oc_rx.try_iter());
                let diff = state.refresh();
                let net_wake = usbeehive::net::next_refresh(
                    &state.manager.snapshot().net_adapters,
                    Instant::now(),
                );
                let wake = [net_wake, state.battery_wake].into_iter().flatten().min();
                if matches!(reason, RefreshReason::Initial) {
                    // Baseline-prime: don't fire signals for the devices
                    // that were already plugged in when we started (Devices6
                    // spec 8.2: the initial enumeration sets Generation to 1
                    // and emits nothing).
                    return (Vec::new(), wake);
                }
                let mut signals = emit::plan_v5(state.manager.devices(), &diff);
                signals.extend(emit::plan_v6(state, &diff, origin));
                (signals, wake)
            }));
            let _ = io::stderr().flush();
            Ok(wake)
        });
        if let Err(e) = result {
            eprintln!("usbeehived: hot-plug loop exited: {e}");
        }
        let _ = quit_tx.send(());
    });

    // Block here until the hot-plug thread bows out (SIGINT/SIGTERM via
    // `usbeehive::watch::install_default_signal_handlers`, or unrecoverable
    // libudev error).
    let _ = quit_rx.recv();
    eprintln!("usbeehived: shutting down");
    Ok(())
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

fn render_unit(exec_start: &std::path::Path) -> String {
    format!(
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
        exec = exec_start.display(),
    )
}

fn install_service() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot resolve current exe: {e}"))?;
    let exe = exe
        .canonicalize()
        .map_err(|e| format!("cannot canonicalize {}: {e}", exe.display()))?;

    let dir = user_unit_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    let path = dir.join(SERVICE_FILE_NAME);

    let existed = path.exists();
    let unit = render_unit(&exe);
    std::fs::write(&path, unit).map_err(|e| format!("write {}: {e}", path.display()))?;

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
    println!("  systemctl --user enable --now usbeehived.service");
    println!("  systemctl --user status usbeehived.service");
    println!("  journalctl --user -u usbeehived.service -f");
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
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::path::Path;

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
        let unit = render_unit(Path::new("/opt/usbeehived/usbeehived"));
        assert!(unit.contains("ExecStart=/opt/usbeehived/usbeehived\n"));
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
        let rendered = render_unit(Path::new("/opt/usbeehived/usbeehived"));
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
