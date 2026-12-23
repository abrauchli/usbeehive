//! End-to-end smoke tests for the `usbeehive` binary.
//!
//! Builds a tiny sysfs tree on disk, invokes the binary with `--sysfs-root`
//! pointed at it, and asserts on the stdout. Lifts coverage from "code
//! compiles" up to "the program runs and produces the right output".

#![cfg(feature = "cli")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        let n = N.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("wccli-{label}-{pid}-{n}"));
        fs::create_dir_all(&path).unwrap();
        TempRoot { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_attr(dir: &Path, name: &str, value: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(name), value).unwrap();
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_usbeehive"))
}

/// The binary without any host environment, so no host `usb.ids` override or
/// fingerprints file leaks in.
fn bare_cli(root: &Path) -> Command {
    let mut c = cli();
    c.env_clear().arg("--sysfs-root").arg(root);
    c
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn write_keyboard_fixture(root: &Path) {
    let usb_dir = root.join("bus/usb/devices/1-1");
    fs::create_dir_all(&usb_dir).unwrap();
    write_attr(&usb_dir, "idVendor", "046d");
    write_attr(&usb_dir, "idProduct", "c31c");
    write_attr(&usb_dir, "product", "USB Keyboard");
    write_attr(&usb_dir, "manufacturer", "Logitech");
    write_attr(&usb_dir, "speed", "12");
    write_attr(&usb_dir, "bMaxPower", "100mA");
    write_attr(&usb_dir, "version", "2.00");
    write_attr(&usb_dir, "bDeviceClass", "00");
    write_attr(&usb_dir, "busnum", "1");
    write_attr(&usb_dir, "devnum", "2");
    write_attr(&usb_dir, "removable", "removable");
    write_attr(&usb_dir, "bNumInterfaces", "1");
    let if_dir = usb_dir.join("1-1:1.0");
    fs::create_dir_all(&if_dir).unwrap();
    write_attr(&if_dir, "bInterfaceClass", "03");
    write_attr(&if_dir, "bInterfaceSubClass", "01");
    write_attr(&if_dir, "bInterfaceProtocol", "01");
}

#[test]
fn empty_root_says_no_devices() {
    let root = TempRoot::new("empty");
    let out = cli()
        .arg("--sysfs-root")
        .arg(root.path())
        .output()
        .expect("binary runs");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("No USB devices found."),
        "unexpected stdout: {stdout}"
    );
}

#[test]
fn keyboard_renders_in_list_mode() {
    let root = TempRoot::new("kb-list");
    write_keyboard_fixture(root.path());

    let out = cli()
        .arg("--list")
        .arg("--sysfs-root")
        .arg(root.path())
        .output()
        .expect("binary runs");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("USB Keyboard"));
    assert!(stdout.contains("Logitech"));
    assert!(stdout.contains("HID"));
    assert!(stdout.contains("VID:PID 046d:c31c"));
}

#[test]
fn report_prints_markdown_then_the_issue_link() {
    let root = TempRoot::new("kb-report");
    write_keyboard_fixture(root.path());

    let out = cli()
        .arg("--report")
        .arg("--sysfs-root")
        .arg(root.path())
        .output()
        .expect("binary runs");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.starts_with("# usbeehive cable report\n"), "{stdout}");
    assert!(
        stdout.contains("No USB-C port with a partner or cable was found."),
        "{stdout}"
    );
    let last = stdout.lines().last().unwrap_or("");
    assert!(
        last.contains(
            "https://github.com/abrauchli/usbeehive/issues/new?template=cable-report.yml&title="
        ),
        "{last}"
    );
    assert!(last.contains("&report="), "{last}");
}

#[test]
fn report_conflicts_with_the_other_output_modes() {
    let root = TempRoot::new("report-conflicts");
    let capture = root.path().join("capture");
    let capture = capture.to_str().unwrap();
    for other in [
        &["--json"][..],
        &["--list"],
        &["--tree"],
        &["--raw"],
        &["--watch"],
        &["--capture-sysfs", capture],
    ] {
        let out = cli()
            .arg("--report")
            .args(other)
            .arg("--sysfs-root")
            .arg(root.path())
            .output()
            .expect("binary runs");
        assert!(!out.status.success(), "--report {other:?} was accepted");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("cannot be used with"),
            "{other:?}: {stderr}"
        );
    }
}

#[test]
fn keyboard_renders_in_tree_mode() {
    let root = TempRoot::new("kb-tree");
    write_keyboard_fixture(root.path());

    let out = cli()
        .arg("--sysfs-root")
        .arg(root.path())
        .output()
        .expect("binary runs");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("USB Keyboard"));
    // Legend line confirms tree rendering ran.
    assert!(stdout.contains("Link:"));
    assert!(stdout.contains("480M"));
}

#[test]
fn keyboard_renders_in_json_mode() {
    let root = TempRoot::new("kb-json");
    write_keyboard_fixture(root.path());

    let out = cli()
        .arg("--json")
        .arg("--sysfs-root")
        .arg(root.path())
        .output()
        .expect("binary runs");
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let arr = parsed.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    let obj = &arr[0];
    assert_eq!(obj["category"], "usb");
    assert_eq!(obj["headline"], "USB Keyboard");
    assert_eq!(obj["usb"]["vendorId"], "0x046d");
    assert_eq!(obj["usb"]["speed"], 12);
}

#[test]
fn raw_flag_includes_sysfs_attributes() {
    let root = TempRoot::new("kb-raw");
    write_keyboard_fixture(root.path());

    let out = cli()
        .arg("--json")
        .arg("--raw")
        .arg("--sysfs-root")
        .arg(root.path())
        .output()
        .expect("binary runs");
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(parsed[0]["usb"]["raw"]["idVendor"].as_str() == Some("046d"));
    assert!(parsed[0]["usb"]["raw"]["product"].as_str() == Some("USB Keyboard"));
}

/// `NO_COLOR`, `CLICOLOR_FORCE` and `--color` reach the text views through
/// the real binary: CLICOLOR_FORCE colors a pipe and wins over NO_COLOR,
/// the flag wins over both. Stdout is a pipe here, so the baseline (both
/// variables removed) is plain.
#[test]
fn color_follows_no_color_clicolor_force_and_the_flag() {
    let root = TempRoot::new("kb-color");
    write_keyboard_fixture(root.path());
    let run = |env: &[(&str, &str)], args: &[&str]| -> bool {
        let out = cli()
            .env_remove("NO_COLOR")
            .env_remove("CLICOLOR_FORCE")
            .envs(env.iter().copied())
            .args(args)
            .arg("--sysfs-root")
            .arg(root.path())
            .output()
            .expect("binary runs");
        assert!(
            out.status.success(),
            "{env:?} {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("USB Keyboard"));
        out.stdout.contains(&0x1b)
    };
    assert!(!run(&[], &[]), "piped, no env: plain");
    assert!(!run(&[], &["--list"]), "piped list, no env: plain");
    assert!(run(&[("NO_COLOR", "1")], &["--color", "always"]));
    assert!(run(&[("CLICOLOR_FORCE", "1")], &[]));
    assert!(run(&[("CLICOLOR_FORCE", "1")], &["--list"]));
    assert!(!run(&[("CLICOLOR_FORCE", "1")], &["--color", "never"]));
    assert!(!run(&[("CLICOLOR_FORCE", "0")], &[]));
    assert!(run(&[("NO_COLOR", "1"), ("CLICOLOR_FORCE", "1")], &[]));
}

#[test]
fn version_flag_works() {
    let out = cli().arg("--version").output().expect("binary runs");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("usbeehive"));
}

#[test]
fn help_flag_works() {
    let out = cli().arg("--help").output().expect("binary runs");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("--json"));
    assert!(stdout.contains("--sysfs-root"));
}

/// Every one-shot view, as its arguments.
const VIEWS: [&[&str]; 4] = [&[], &["--list"], &["--json"], &["--report"]];

/// `usbeehive | true`: the reader is gone before the first write.
#[test]
fn a_closed_pipe_ends_quietly_with_success() {
    let root = TempRoot::new("closed-pipe");
    write_keyboard_fixture(root.path());
    for view in VIEWS {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let out = bare_cli(root.path())
            .args(view)
            .stdout(writer)
            .stderr(Stdio::piped())
            .output()
            .expect("binary runs");
        assert_eq!(stderr_of(&out), "", "{view:?}");
        assert_eq!(out.status.code(), Some(0), "{view:?}");
    }
}

#[test]
fn a_full_disk_is_one_plain_error_line() {
    let root = TempRoot::new("full-disk");
    write_keyboard_fixture(root.path());
    for view in VIEWS {
        let full = fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let out = bare_cli(root.path())
            .args(view)
            .stdout(full)
            .stderr(Stdio::piped())
            .output()
            .expect("binary runs");
        let stderr = stderr_of(&out);
        assert_eq!(out.status.code(), Some(1), "{view:?}: {stderr}");
        assert_eq!(stderr.lines().count(), 1, "{view:?}: {stderr}");
        assert!(stderr.starts_with("usbeehive: "), "{view:?}: {stderr}");
        assert!(!stderr.contains("Os {"), "{view:?}: {stderr}");
    }
}

#[test]
fn a_missing_sysfs_root_is_an_error() {
    let root = TempRoot::new("missing-root");
    let missing = root.path().join("captrue");
    let dest = root.path().join("dest");
    for capture in [false, true] {
        let mut cmd = bare_cli(&missing);
        if capture {
            cmd.arg("--capture-sysfs").arg(&dest);
        }
        let out = cmd.output().expect("binary runs");
        let stderr = stderr_of(&out);
        assert_eq!(out.status.code(), Some(2), "capture {capture}: {stderr}");
        assert!(out.stdout.is_empty(), "capture {capture}");
        assert!(
            stderr.contains("is not a directory"),
            "capture {capture}: {stderr}"
        );
        assert!(!dest.exists(), "capture {capture}");
    }
}

#[test]
fn raw_alone_prints_the_list_with_raw_attributes() {
    let root = TempRoot::new("raw-list");
    write_keyboard_fixture(root.path());
    let run = |args: &[&str]| bare_cli(root.path()).args(args).output().unwrap();

    let raw = run(&["--raw"]);
    assert!(raw.status.success(), "{}", stderr_of(&raw));
    assert_eq!(raw.stdout, run(&["--list", "--raw"]).stdout);
    let text = String::from_utf8_lossy(&raw.stdout);
    assert!(text.contains("Raw sysfs attributes:"), "{text}");

    let with_tree = run(&["--raw", "--tree"]);
    assert!(!with_tree.status.success());
    let stderr = stderr_of(&with_tree);
    assert!(stderr.contains("cannot be used with"), "{stderr}");
}

#[test]
fn an_unusable_fingerprints_file_is_one_stderr_line() {
    let root = TempRoot::new("fingerprints");
    let sysfs = root.path().join("sysfs");
    write_keyboard_fixture(&sysfs);
    let baseline = bare_cli(&sysfs).output().unwrap();
    assert_eq!(stderr_of(&baseline), "");

    let missing = root.path().join("missing.json");
    let broken = root.path().join("broken.json");
    fs::write(&broken, r#"[{"vid":1,"pid":2,"name":"A"},]"#).unwrap();
    for path in [&missing, &broken] {
        let out = bare_cli(&sysfs)
            .env("USBEEHIVE_CABLE_FINGERPRINTS", path)
            .output()
            .unwrap();
        let stderr = stderr_of(&out);
        assert_eq!(out.status.code(), Some(0), "{stderr}");
        assert_eq!(out.stdout, baseline.stdout);
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        assert!(stderr.contains(path.to_str().unwrap()), "{stderr}");
    }

    // A default file that does not exist is the normal case: silent.
    let home = root.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let out = bare_cli(&sysfs).env("HOME", &home).output().unwrap();
    assert_eq!(stderr_of(&out), "");
    assert_eq!(out.stdout, baseline.stdout);
}
