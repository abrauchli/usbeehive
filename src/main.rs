//! usbeehive CLI entry point.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::Parser;

use usbeehive::{DeviceManager, Sysfs};

mod output;

use output::{print_json, print_text, print_tree};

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

    /// Include raw sysfs attributes in the output.
    #[arg(long)]
    raw: bool,

    /// Override the sysfs root (default: /sys). Useful for fixture-based testing.
    #[arg(long, value_name = "PATH")]
    sysfs_root: Option<std::path::PathBuf>,

    /// Copy the sysfs attributes usbeehive reads into DIR (serial numbers
    /// stripped, USB Container IDs zeroed) and write DIR/usbeehive-reference.json; replay with
    /// --sysfs-root DIR. Uses --sysfs-root as the source when given. DIR must
    /// be missing or empty.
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

fn main() -> io::Result<()> {
    let cli = Cli::parse();
    let sysfs = match cli.sysfs_root.as_ref() {
        Some(p) => Sysfs::with_root(p),
        None => Sysfs::linux(),
    };
    if let Some(dir) = cli.capture_sysfs.as_deref() {
        run_capture(&sysfs, dir);
        return Ok(());
    }
    let mut mgr = DeviceManager::with_sysfs(sysfs).with_system_names();

    let use_list = cli.list;
    if cli.watch {
        #[cfg(feature = "watch")]
        return run_watch(&mut mgr, cli.json, use_list, cli.raw);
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
        print_text(&mut out, &mgr, cli.raw)
    } else {
        print_tree(&mut out, &mgr)
    }
}

/// `--capture-sysfs DIR`: copy, then render the reference JSON **from the
/// capture**, so `usbeehive --sysfs-root DIR --json` always equals the stored
/// file. Any failure prints one line to stderr and exits with status 2; a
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
#[cfg(feature = "watch")]
fn run_watch(
    mgr: &mut DeviceManager,
    use_json: bool,
    use_list: bool,
    show_raw: bool,
) -> io::Result<()> {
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
    run_loop_with(config, |reason| {
        let wake = mgr.refresh_with_hold(&mut hold, Instant::now());
        let mut frame = Vec::new();
        if use_json {
            print_json(&mut frame, mgr, show_raw)?;
        } else if use_list {
            print_text(&mut frame, mgr, show_raw)?;
        } else {
            print_tree(&mut frame, mgr)?;
        }
        let forced = matches!(reason, RefreshReason::Initial | RefreshReason::Timer);
        if forced || painted.as_deref() != Some(frame.as_slice()) {
            let stdout = io::stdout();
            let mut out = stdout.lock();
            if !use_json {
                // Clear screen + home cursor between renders so the latest
                // snapshot is always visible at the top of the terminal.
                write!(out, "\x1b[2J\x1b[H")?;
            }
            out.write_all(&frame)?;
            out.flush()?;
            painted = Some(frame);
        }
        Ok(wake)
    })
}
