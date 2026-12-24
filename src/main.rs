//! usbeehive CLI entry point.

use std::fs::File;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;

use usbeehive::{DeviceManager, Sysfs};

mod output;

use output::{color_enabled, print_json, print_text, print_tree, ColorChoice};

#[derive(Parser, Debug)]
#[command(
    name = "usbeehive",
    version,
    about = "Tells you what each USB cable / device on Linux can actually do.",
    long_about = "usbeehive — shows what each USB cable / device can do.\n\
                  Port of WhatCable (macOS) by Darryl Morley."
)]
struct Cli {
    /// Structured JSON output.
    #[arg(long)]
    json: bool,

    /// Render a flat list with full per-device details (default is a topology tree).
    #[arg(long, conflicts_with = "tree")]
    list: bool,

    /// Render the bus topology as a tree (default).
    #[arg(long, conflicts_with = "list")]
    tree: bool,

    /// Stream updates as devices change (requires the `watch` feature).
    #[arg(long)]
    watch: bool,

    /// Include raw sysfs attributes in the output. Implies --list unless
    /// --json is given.
    #[arg(long, conflicts_with = "tree")]
    raw: bool,

    /// When to color text output: auto colors only on a terminal and
    /// honors NO_COLOR and CLICOLOR_FORCE; always and never override both.
    /// --json and --report never carry color.
    #[arg(long, value_enum, value_name = "WHEN", default_value_t = ColorChoice::Auto)]
    color: ColorChoice,

    /// Override the sysfs root (default: /sys). Useful for fixture-based testing.
    #[arg(long, value_name = "PATH")]
    sysfs_root: Option<std::path::PathBuf>,

    /// Copy the sysfs attributes usbeehive reads into DIR (serial numbers
    /// and the hostname of a Thunderbolt peer stripped, USB Container IDs
    /// zeroed; displays and network interfaces left out) and write
    /// DIR/usbeehive-reference.json; replay with --sysfs-root DIR. Uses
    /// --sysfs-root as the source when given. DIR must be missing or empty.
    #[arg(
        long,
        value_name = "DIR",
        conflicts_with_all = ["watch", "json", "list", "tree", "raw"]
    )]
    capture_sysfs: Option<PathBuf>,

    /// Print a Markdown cable report and a pre-filled GitHub issue link for
    /// it. Nothing is sent: you open the link, review the form and submit
    /// it yourself. Serial numbers are never included.
    #[arg(
        long,
        conflicts_with_all = ["json", "list", "tree", "watch", "raw", "capture_sysfs"]
    )]
    report: bool,
}

/// File name of the reference JSON written inside a capture.
const REFERENCE_JSON: &str = "usbeehive-reference.json";

/// A closed pipe (`usbeehive | head -1`) is the reader's choice, not an
/// error, so it ends quietly with status 0.
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("usbeehive: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    let cli = Cli::parse();
    let sysfs = match cli.sysfs_root.as_ref() {
        Some(p) => Sysfs::try_with_root(p).unwrap_or_else(|e| {
            eprintln!("usbeehive: {e}");
            std::process::exit(2);
        }),
        None => Sysfs::linux(),
    };
    if let Some(dir) = cli.capture_sysfs.as_deref() {
        run_capture(&sysfs, dir);
        return Ok(());
    }
    // Before `with_system_names`, which skips an unusable file silently.
    if let Some(message) = usbeehive::fingerprints::check(|k| std::env::var(k).ok()) {
        eprintln!("usbeehive: {message}");
    }
    let mut mgr = DeviceManager::with_sysfs(sysfs).with_system_names();

    // The tree has no room for raw attributes.
    let use_list = cli.list || (cli.raw && !cli.json);
    let is_tty = io::stdout().is_terminal();
    let color = color_enabled(
        cli.color,
        is_tty,
        std::env::var_os("NO_COLOR").as_deref(),
        std::env::var_os("CLICOLOR_FORCE").as_deref(),
    );
    if cli.watch {
        #[cfg(feature = "watch")]
        return run_watch(
            &mut mgr,
            WatchOutput {
                json: cli.json,
                list: use_list,
                raw: cli.raw,
                color,
                clear_screen: watch_clears_screen(cli.color, is_tty),
            },
        );
        #[cfg(not(feature = "watch"))]
        {
            eprintln!("--watch is not available: built without the `watch` feature.");
            std::process::exit(2);
        }
    }
    mgr.refresh();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    if cli.report {
        // Prints only: no browser, no network (D-05).
        let report = usbeehive::report::cable_report(mgr.devices());
        out.write_all(report.markdown.as_bytes())?;
        writeln!(out)?;
        writeln!(
            out,
            "Open this link to file the report (nothing is sent automatically): {}",
            report.issue_url
        )?;
        return Ok(());
    }
    if cli.json {
        print_json(&mut out, &mgr, cli.raw)
    } else if use_list {
        print_text(&mut out, &mgr, cli.raw, color)
    } else {
        print_tree(&mut out, &mgr, color)
    }
}

/// `--capture-sysfs DIR`: copy, then render the reference JSON **from the
/// capture** and without the host's name databases (`usb.ids`, cable
/// fingerprints), so it is the same on every machine: it equals a
/// `usbeehive --sysfs-root DIR --json` replay that loads neither database.
/// Any failure prints one line to stderr and exits with status 2; a
/// failure that leaves files behind in a `DIR` that was missing or empty
/// says so on a second line, since the next attempt refuses a non-empty
/// `DIR`.
fn run_capture(source: &Sysfs, dir: &Path) {
    let is_empty = |d: &Path| std::fs::read_dir(d).is_ok_and(|mut it| it.next().is_none());
    let pristine = !dir.exists() || is_empty(dir);
    let fail = |what: &str, e: io::Error| -> ! {
        eprintln!("usbeehive: {what} {}: {e}", dir.display());
        if pristine && dir.is_dir() && !is_empty(dir) {
            eprintln!(
                "usbeehive: partial capture left in {}; remove it before retrying",
                dir.display()
            );
        }
        std::process::exit(2);
    };
    let report = source
        .capture_into(dir)
        .unwrap_or_else(|e| fail("cannot capture into", e));

    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(dir));
    mgr.refresh();
    let reference = dir.join(REFERENCE_JSON);
    let written = File::create(&reference).and_then(|f| {
        let mut out = io::BufWriter::new(f);
        print_json(&mut out, &mgr, false)?;
        out.flush()
    });
    if let Err(e) = written {
        fail("cannot write the reference JSON into", e);
    }
    eprintln!(
        "Captured {} files and {} links into {} ({} identifiers stripped, {} entries skipped). \
         Replay: usbeehive --sysfs-root {} --json",
        report.files,
        report.links,
        dir.display(),
        report.stripped,
        report.skipped,
        dir.display()
    );
}

/// `--watch`: re-render on every debounced uevent burst and at the
/// on-battery hold deadline (D-11), through its own `BatteryHold`.
///
/// A refresh repaints when it is the first one or a requested timer wake,
/// or when the rendered output differs from what was painted last. A
/// `power_supply` capacity tick renders the same output and paints
/// nothing.
///
/// It follows the daemon's subsystems (`usbeehive::watch::HOTPLUG_SUBSYSTEMS`);
/// since it repaints only when the rendered frame differs, `net`, `drm` and
/// `thunderbolt` events that change nothing paint nothing.
///
/// Text frames start with a screen clear when `out.clear_screen` (a
/// terminal, or `--color always`); otherwise every frame after the first
/// starts with a plain `---` line. JSON frames get neither.
#[cfg(feature = "watch")]
fn run_watch(mgr: &mut DeviceManager, out: WatchOutput) -> io::Result<()> {
    let WatchOutput {
        json: use_json,
        list: use_list,
        raw: show_raw,
        color,
        clear_screen,
    } = out;
    use std::time::{Duration, Instant};
    use usbeehive::battery::BatteryHold;
    use usbeehive::watch::{run_loop_with, RefreshReason, WatchConfig, HOTPLUG_SUBSYSTEMS};

    let config = WatchConfig {
        subsystems: HOTPLUG_SUBSYSTEMS.iter().map(|s| s.to_string()).collect(),
        debounce: Duration::from_millis(500),
        max_latency: Duration::from_secs(5),
        fault_notes: None,
    };
    let mut hold = BatteryHold::default();
    let mut painted: Option<Vec<u8>> = None;
    let mut first = true;
    run_loop_with(config, |reason| {
        let wake = mgr.refresh_with_hold(&mut hold, Instant::now());
        let mut frame = Vec::new();
        if use_json {
            print_json(&mut frame, mgr, show_raw)?;
        } else if use_list {
            print_text(&mut frame, mgr, show_raw, color)?;
        } else {
            print_tree(&mut frame, mgr, color)?;
        }
        let forced = matches!(reason, RefreshReason::Initial | RefreshReason::Timer);
        if forced || painted.as_deref() != Some(frame.as_slice()) {
            let stdout = io::stdout();
            let mut out = stdout.lock();
            out.write_all(watch_frame_prefix(use_json, clear_screen, first))?;
            out.write_all(&frame)?;
            out.flush()?;
            painted = Some(frame);
            first = false;
        }
        Ok(wake)
    })
}

/// How `--watch` renders each frame.
#[cfg(feature = "watch")]
struct WatchOutput {
    /// `--json` frames.
    json: bool,
    /// `--list` instead of the tree.
    list: bool,
    /// `--raw` attributes.
    raw: bool,
    /// Text frames carry the formatter's color.
    color: bool,
    /// Text frames start with a screen clear ([`watch_clears_screen`]).
    clear_screen: bool,
}

/// Whether `--watch` clears the screen before each text frame: on a
/// terminal, or when `--color always` asks for terminal output anyway.
/// `CLICOLOR_FORCE` alone colors piped frames but adds no clear.
#[cfg(feature = "watch")]
fn watch_clears_screen(choice: ColorChoice, is_tty: bool) -> bool {
    is_tty || choice == ColorChoice::Always
}

/// Screen clear + cursor home, so the latest frame sits at the top.
#[cfg(feature = "watch")]
const CLEAR_SCREEN: &[u8] = b"\x1b[2J\x1b[H";

/// Plain separator between piped text frames (a frame never starts a line
/// with `---`).
#[cfg(feature = "watch")]
const FRAME_SEPARATOR: &[u8] = b"---\n";

/// What `--watch` writes before a frame: nothing for JSON, the screen
/// clear before every text frame when `clear_screen`, else the `---` line
/// before every text frame but the first.
#[cfg(feature = "watch")]
fn watch_frame_prefix(json: bool, clear_screen: bool, first: bool) -> &'static [u8] {
    if json {
        b""
    } else if clear_screen {
        CLEAR_SCREEN
    } else if first {
        b""
    } else {
        FRAME_SEPARATOR
    }
}

#[cfg(all(test, feature = "watch"))]
mod tests {
    use super::*;

    #[test]
    fn watch_clears_screen_on_a_terminal_or_with_color_always() {
        for choice in [ColorChoice::Auto, ColorChoice::Always, ColorChoice::Never] {
            assert!(
                watch_clears_screen(choice, true),
                "{choice:?} on a terminal"
            );
        }
        assert!(watch_clears_screen(ColorChoice::Always, false));
        assert!(!watch_clears_screen(ColorChoice::Auto, false));
        assert!(!watch_clears_screen(ColorChoice::Never, false));
    }

    #[test]
    fn watch_frame_prefix_clears_separates_or_stays_empty() {
        // Text with the clear: before every frame, the first included.
        assert_eq!(watch_frame_prefix(false, true, true), CLEAR_SCREEN);
        assert_eq!(watch_frame_prefix(false, true, false), CLEAR_SCREEN);
        // Piped text: nothing before the first frame, `---` before the rest.
        assert_eq!(watch_frame_prefix(false, false, true), b"");
        assert_eq!(watch_frame_prefix(false, false, false), b"---\n");
        // JSON: never a clear or a separator.
        for clear in [false, true] {
            for first in [false, true] {
                assert_eq!(watch_frame_prefix(true, clear, first), b"");
            }
        }
    }

    #[test]
    fn color_flag_parses_auto_always_never_and_defaults_to_auto() {
        assert_eq!(Cli::parse_from(["usbeehive"]).color, ColorChoice::Auto);
        for (word, choice) in [
            ("auto", ColorChoice::Auto),
            ("always", ColorChoice::Always),
            ("never", ColorChoice::Never),
        ] {
            assert_eq!(
                Cli::parse_from(["usbeehive", "--color", word]).color,
                choice
            );
        }
        assert!(Cli::try_parse_from(["usbeehive", "--color", "sometimes"]).is_err());
    }
}
