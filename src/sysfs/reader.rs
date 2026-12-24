//! Thin helpers over `/sys` attribute reads, plus the [`Sysfs`] handle that
//! threads an injectable root path through every enumeration.
//!
//! sysfs files are tiny line-oriented pseudo-files; we trim trailing
//! whitespace and parse on demand. Anything missing or malformed yields
//! `None` rather than an error — callers treat absence as "this attribute
//! isn't available on this kernel/hardware combination."

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use super::error::{Error, Result};

/// A handle to a sysfs root directory.
///
/// Real systems should use [`Sysfs::linux`] (root = `/sys`). Tests and
/// fixture-driven tools can use [`Sysfs::with_root`] (or
/// [`Sysfs::try_with_root`] for validating existence) to point the
/// enumeration at a captured tree on disk.
///
/// ```no_run
/// use usbeehive::Sysfs;
///
/// let sysfs = Sysfs::linux();
/// let devices = sysfs.usb_devices();
/// for d in &devices {
///     println!("{} {}", d.bus_port, d.display_name());
/// }
/// ```
#[derive(Debug, Clone)]
pub struct Sysfs {
    root: PathBuf,
    /// True only for [`Sysfs::linux`]; see [`Sysfs::is_live`].
    live: bool,
}

impl Sysfs {
    /// Bind to the standard Linux sysfs root, `/sys`.
    pub fn linux() -> Self {
        Sysfs {
            root: PathBuf::from("/sys"),
            live: true,
        }
    }

    /// Bind to an arbitrary root path. Does not validate that the path
    /// exists; useful for tests where the directory is created on the fly.
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Sysfs {
            root: root.into(),
            live: false,
        }
    }

    /// Like [`Sysfs::with_root`], but returns [`Error::InvalidRoot`] if the
    /// supplied path is not an existing directory.
    pub fn try_with_root(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        if !root.is_dir() {
            return Err(Error::InvalidRoot(root));
        }
        Ok(Sysfs { root, live: false })
    }

    /// Whether this handle reads the running system: true only for
    /// [`Sysfs::linux`], false for [`Sysfs::with_root`] and
    /// [`Sysfs::try_with_root`] even when their path is `/sys`.
    ///
    /// Queries that bypass sysfs and ask the host kernel directly, such as
    /// the `ethtool` feature's link-mode probe, run only on a live handle,
    /// so `--sysfs-root`, captures and fixtures never read the host.
    pub fn is_live(&self) -> bool {
        self.live
    }

    /// Sysfs root path supplied at construction.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Path to `/sys/bus/usb/devices` under this root.
    pub fn usb_devices_dir(&self) -> PathBuf {
        self.root.join("bus/usb/devices")
    }

    /// Path to `/sys/class/typec` under this root.
    pub fn typec_dir(&self) -> PathBuf {
        self.root.join("class/typec")
    }

    /// Path to `/sys/class/usb_power_delivery` under this root.
    pub fn pd_dir(&self) -> PathBuf {
        self.root.join("class/usb_power_delivery")
    }

    /// Path to `/sys/class/power_supply` under this root.
    pub fn power_supply_dir(&self) -> PathBuf {
        self.root.join("class/power_supply")
    }

    /// Path to `/sys/bus/thunderbolt/devices` under this root.
    pub fn thunderbolt_dir(&self) -> PathBuf {
        self.root.join("bus/thunderbolt/devices")
    }

    /// Path to `/sys/class/drm` under this root.
    pub fn drm_dir(&self) -> PathBuf {
        self.root.join("class/drm")
    }
}

/// Upper bound on one attribute read by [`read_attr`] or [`read_bytes`].
///
/// A text attribute is at most one page, and `bos_descriptors` is a
/// `wTotalLength`-bounded blob of a few hundred bytes; 64 KiB is generous
/// headroom that still refuses to slurp anything else into memory.
const MAX_ATTR_BYTES: u64 = 64 * 1024;

/// The content of a regular file of at most [`MAX_ATTR_BYTES`], else `None`.
///
/// A replayed capture may come from someone else, and its links can point
/// anywhere: at `/dev/zero`, which never ends, or at a FIFO, which blocks.
/// The file type is checked before the open, because opening a FIFO blocks
/// already. The length is checked on what was read, because many sysfs files
/// report 0 or 4096 bytes whatever they hold.
fn read_capped(path: &Path) -> Option<Vec<u8>> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_ATTR_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_ATTR_BYTES).then_some(bytes)
}

/// Read a sysfs attribute as a trimmed string. Returns `None` if it is
/// missing, unreadable, empty, not UTF-8, not a regular file, or larger than
/// 64 KiB.
pub fn read_attr(path: impl AsRef<Path>) -> Option<String> {
    let raw = String::from_utf8(read_capped(path.as_ref())?).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Read a base-10 integer attribute.
pub fn read_int(path: impl AsRef<Path>) -> Option<i64> {
    parse_int(&read_attr(path)?)
}

/// The rule of [`read_int`] for a value already read.
pub(crate) fn parse_int(s: &str) -> Option<i64> {
    s.parse().ok()
}

/// Read a hex attribute (with or without a `0x` prefix).
pub fn read_hex(path: impl AsRef<Path>) -> Option<u32> {
    parse_hex(&read_attr(path)?)
}

/// The rule of [`read_hex`] for a value already read.
pub(crate) fn parse_hex(s: &str) -> Option<u32> {
    let stripped = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    u32::from_str_radix(stripped, 16).ok()
}

/// Read a **binary** sysfs attribute (e.g. `bos_descriptors`) as raw bytes.
///
/// Returns `None` when it is missing, unreadable, empty, not a regular file,
/// or larger than 64 KiB. Same convention as [`read_attr`]: absence is
/// normal, not an error — see [`super::error::Error`], which is reserved for
/// misconfiguration rather than missing attributes.
pub fn read_bytes(path: impl AsRef<Path>) -> Option<Vec<u8>> {
    read_capped(path.as_ref()).filter(|bytes| !bytes.is_empty())
}

/// A sysfs attribute listing its choices with the active one in brackets,
/// such as power_supply `charge_behaviour` (`auto [inhibit-charge]
/// force-discharge`) or `charge_type`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BracketedAttr {
    /// The bracketed (currently active) choice, brackets removed.
    pub selected: String,
    /// Every choice in file order, brackets removed, the selected one
    /// included.
    pub options: Vec<String>,
}

/// Parse a `[x] y z` attribute value into a [`BracketedAttr`].
///
/// Tokens are separated by ASCII whitespace. Exactly one token must be
/// wrapped in `[` and `]` with a non-empty inside free of further brackets;
/// anything else (no selection, two selections, `[]`, empty input) yields
/// `None`. Never panics.
pub fn parse_bracketed(s: &str) -> Option<BracketedAttr> {
    let mut selected: Option<String> = None;
    let mut options = Vec::new();
    for token in s.split_ascii_whitespace() {
        let inner = token
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'));
        match inner {
            Some(inner) => {
                if inner.is_empty() || inner.contains(['[', ']']) || selected.is_some() {
                    return None;
                }
                selected = Some(inner.to_string());
                options.push(inner.to_string());
            }
            None => options.push(token.to_string()),
        }
    }
    Some(BracketedAttr {
        selected: selected?,
        options,
    })
}

/// Read a bracketed sysfs attribute such as power_supply `charge_behaviour`
/// or `charge_type`. Returns `None` when the file is missing, empty or
/// malformed (see [`parse_bracketed`]).
pub fn read_bracketed(path: impl AsRef<Path>) -> Option<BracketedAttr> {
    read_attr(path).and_then(|s| parse_bracketed(&s))
}

/// `true` when the path exists.
pub fn path_exists(path: impl AsRef<Path>) -> bool {
    path.as_ref().exists()
}

/// List immediate subdirectories of `path`, sorted by name. Returns an
/// empty vec when the directory is missing or unreadable.
pub fn subdirs(path: impl AsRef<Path>) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .filter_map(std::result::Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// [`subdirs`] with each directory's name, lossily converted to UTF-8.
pub(crate) fn named_subdirs(path: impl AsRef<Path>) -> Vec<(PathBuf, String)> {
    subdirs(path)
        .into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            Some((p, name))
        })
        .collect()
}

/// Read the raw target text of a symlink, without resolving it.
///
/// Returns `None` when the path is missing or is not a symlink. Callers
/// that only need the target's basename (`driver`, `port`, `peer`) use this
/// rather than [`canonicalize`], which needs the target to exist.
pub fn read_link(path: impl AsRef<Path>) -> Option<PathBuf> {
    fs::read_link(path).ok()
}

/// Read a symlink and return the basename of its target, e.g. `"pd3"` for
/// `usb_power_delivery -> ../../usb_power_delivery/pd3` or `"usb"` for a
/// `driver` link.
///
/// Built on [`read_link`]: the link is never followed or canonicalized, so
/// the target need not exist and a crafted target cannot redirect later
/// reads. Returns `None` when the path is missing, is not a symlink, or its
/// target has no final file name (`..`, `/`). Never panics.
pub fn resolve_link(path: impl AsRef<Path>) -> Option<String> {
    link_target_name(&read_link(path)?)
}

/// The final file name of a link target already read with [`read_link`],
/// for callers that need both the raw target (to join against) and its
/// name without reading the link twice. `None` for `..` or `/`.
pub(crate) fn link_target_name(target: &Path) -> Option<String> {
    target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

/// Resolve a path to its canonical, symlink-free absolute form.
///
/// Returns `None` when the path (or any component it passes through) is
/// missing or unreadable.
pub fn canonicalize(path: impl AsRef<Path>) -> Option<PathBuf> {
    fs::canonicalize(path).ok()
}

/// What a directory entry is, as reported **without following symlinks**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A regular file (a sysfs attribute).
    File,
    /// A real directory (not a symlink to one).
    Dir,
    /// A symlink, whatever it points at (possibly nothing).
    Symlink,
}

/// One entry of a directory listing produced by [`entries`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntryInfo {
    /// Full path of the entry (`dir` joined with `name`).
    pub path: PathBuf,
    /// The entry's file name, lossily converted to UTF-8.
    pub name: String,
    /// Entry kind, determined without following symlinks.
    pub kind: EntryKind,
}

/// List the files, directories and symlinks directly inside `dir`, sorted
/// by name. Symlinks are reported as [`EntryKind::Symlink`] and never
/// followed; other kinds (sockets, FIFOs, devices) are left out.
///
/// Returns an empty vec when the directory is missing or unreadable.
pub fn entries(dir: impl AsRef<Path>) -> Vec<DirEntryInfo> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<DirEntryInfo> = rd
        .filter_map(std::result::Result::ok)
        .filter_map(|e| {
            // `DirEntry::file_type` does not traverse symlinks.
            let ft = e.file_type().ok()?;
            let kind = if ft.is_symlink() {
                EntryKind::Symlink
            } else if ft.is_dir() {
                EntryKind::Dir
            } else if ft.is_file() {
                EntryKind::File
            } else {
                return None;
            };
            Some(DirEntryInfo {
                path: e.path(),
                name: e.file_name().to_string_lossy().into_owned(),
                kind,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Read every regular file in `dir` as a sysfs attribute, keyed by filename.
/// Used for `--raw` rendering; silently skips unreadable entries.
pub fn read_all_attrs(dir: impl AsRef<Path>) -> BTreeMap<String, String> {
    read_all_attrs_except(dir, &[])
}

/// [`read_all_attrs`] without the files named in `skip`: those are never
/// opened, so a secret attribute (a Thunderbolt `key`) is not even read.
pub fn read_all_attrs_except(dir: impl AsRef<Path>, skip: &[&str]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(rd) = fs::read_dir(&dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if !ft.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if skip.contains(&name.as_str()) {
            continue;
        }
        if let Some(val) = read_attr(entry.path()) {
            out.insert(name, val);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp() -> tempdir_lite::TmpDir {
        tempdir_lite::TmpDir::new("wcsys")
    }

    fn write(p: &Path, s: &str) {
        let mut f = fs::File::create(p).unwrap();
        f.write_all(s.as_bytes()).unwrap();
    }

    #[test]
    fn only_the_linux_handle_is_live() {
        assert!(Sysfs::linux().is_live());
        assert!(Sysfs::default().is_live());
        assert!(!Sysfs::with_root("/sys").is_live());
        assert!(!Sysfs::try_with_root("/sys").unwrap().is_live());
        let d = tmp();
        assert!(!Sysfs::try_with_root(d.path()).unwrap().is_live());
    }

    #[test]
    fn reads_and_trims_attr() {
        let d = tmp();
        let p = d.path().join("a");
        write(&p, "  hello\n");
        assert_eq!(read_attr(&p).as_deref(), Some("hello"));
    }

    #[test]
    fn empty_attr_yields_none() {
        let d = tmp();
        let p = d.path().join("a");
        write(&p, "\n");
        assert!(read_attr(&p).is_none());
    }

    #[test]
    fn hex_strips_prefix() {
        let d = tmp();
        let p = d.path().join("h");
        write(&p, "0x1A2b\n");
        assert_eq!(read_hex(&p), Some(0x1A2B));
        write(&p, "ff\n");
        assert_eq!(read_hex(&p), Some(0xFF));
    }

    #[test]
    fn int_parses_decimal() {
        let d = tmp();
        let p = d.path().join("i");
        write(&p, "480\n");
        assert_eq!(read_int(&p), Some(480));
    }

    #[test]
    fn missing_paths_are_none() {
        assert!(read_attr("/no/such/path/usbeehive").is_none());
        assert!(read_int("/no/such/path/usbeehive").is_none());
        assert!(read_hex("/no/such/path/usbeehive").is_none());
        assert!(read_bytes("/no/such/path/usbeehive").is_none());
        assert!(!path_exists("/no/such/path/usbeehive"));
    }

    #[test]
    fn read_bytes_returns_raw_binary() {
        let d = tmp();
        let p = d.path().join("bos_descriptors");
        let blob: &[u8] = &[0x05, 0x0f, 0x16, 0x00, 0x02, 0xff, 0x00, 0x80];
        fs::File::create(&p).unwrap().write_all(blob).unwrap();
        assert_eq!(read_bytes(&p).as_deref(), Some(blob));
    }

    #[test]
    fn read_bytes_rejects_empty() {
        let d = tmp();
        let p = d.path().join("empty");
        fs::File::create(&p).unwrap();
        assert!(read_bytes(&p).is_none());
    }

    #[test]
    fn attributes_are_read_up_to_the_size_limit() {
        let d = tmp();
        let p = d.path().join("a");
        let mut text = "x".repeat(MAX_ATTR_BYTES as usize);
        write(&p, &text);
        assert_eq!(read_attr(&p).as_deref(), Some(text.as_str()));
        assert_eq!(read_bytes(&p).as_deref(), Some(text.as_bytes()));
        text.push('x');
        write(&p, &text);
        assert!(read_attr(&p).is_none());
        assert!(read_bytes(&p).is_none());
    }

    /// A crafted capture can link an attribute to anything: `/dev/zero`
    /// would be read until memory runs out, and opening a named pipe blocks
    /// until someone writes to it. The pipe is read in a thread that is never
    /// joined, so that a read that blocks fails the test instead of hanging
    /// it.
    #[test]
    fn only_regular_files_are_attributes() {
        let d = tmp();
        let zero = d.path().join("product");
        std::os::unix::fs::symlink("/dev/zero", &zero).unwrap();
        assert!(read_attr(&zero).is_none());
        assert!(read_bytes(&zero).is_none());
        assert!(read_attr(d.path()).is_none());
        assert!(read_bytes(d.path()).is_none());

        let pipe = d.path().join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let link = d.path().join("manufacturer");
        std::os::unix::fs::symlink(&pipe, &link).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send((read_attr(&link), read_bytes(&link))));
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(5)),
            Ok((None, None))
        );
    }

    #[test]
    fn read_all_attrs_collects_files() {
        let d = tmp();
        write(&d.path().join("speed"), "480");
        write(&d.path().join("idVendor"), "05ac");
        let attrs = read_all_attrs(d.path());
        assert_eq!(attrs.get("speed").map(String::as_str), Some("480"));
        assert_eq!(attrs.get("idVendor").map(String::as_str), Some("05ac"));
    }

    #[test]
    fn named_subdirs_lists_directories_by_name() {
        let d = tmp();
        write(&d.path().join("a_file"), "x");
        for name in ["port1", "port0", "port10"] {
            fs::create_dir_all(d.path().join(name)).unwrap();
        }
        let want: Vec<(PathBuf, String)> = ["port0", "port1", "port10"]
            .iter()
            .map(|n| (d.path().join(n), n.to_string()))
            .collect();
        assert_eq!(named_subdirs(d.path()), want);
        assert!(named_subdirs("/no/such/path/usbeehive").is_empty());
    }

    #[test]
    fn read_link_returns_raw_text_only_for_symlinks() {
        let d = tmp();
        write(&d.path().join("file"), "x");
        std::os::unix::fs::symlink("../some/where/usb5-port2", d.path().join("port")).unwrap();
        assert_eq!(
            read_link(d.path().join("port")),
            Some(PathBuf::from("../some/where/usb5-port2"))
        );
        assert!(read_link(d.path().join("file")).is_none());
        assert!(read_link("/no/such/path/usbeehive").is_none());
    }

    fn bracketed(selected: &str, options: &[&str]) -> BracketedAttr {
        BracketedAttr {
            selected: selected.to_string(),
            options: options.iter().map(|o| o.to_string()).collect(),
        }
    }

    #[test]
    fn parse_bracketed_picks_the_selection() {
        assert_eq!(
            parse_bracketed("[a] b c"),
            Some(bracketed("a", &["a", "b", "c"]))
        );
        assert_eq!(
            parse_bracketed("auto [inhibit-charge] force-discharge\n"),
            Some(bracketed(
                "inhibit-charge",
                &["auto", "inhibit-charge", "force-discharge"]
            ))
        );
        assert_eq!(
            parse_bracketed("[only]"),
            Some(bracketed("only", &["only"]))
        );
    }

    #[test]
    fn parse_bracketed_rejects_malformed_input() {
        for s in ["", "[", "]]", "[] a", "a b c", "[a] [b]"] {
            assert!(parse_bracketed(s).is_none(), "{s:?} must not parse");
        }
    }

    #[test]
    fn read_bracketed_reads_files() {
        let d = tmp();
        let p = d.path().join("charge_behaviour");
        write(&p, "x [y]\n");
        assert_eq!(read_bracketed(&p), Some(bracketed("y", &["x", "y"])));
        assert!(read_bracketed("/no/such/path/usbeehive").is_none());
    }

    #[test]
    fn resolve_link_returns_target_basename() {
        let d = tmp();
        std::os::unix::fs::symlink("../../x/pd3", d.path().join("a")).unwrap();
        assert_eq!(resolve_link(d.path().join("a")).as_deref(), Some("pd3"));
    }

    #[test]
    fn resolve_link_rejects_non_links_and_missing() {
        let d = tmp();
        write(&d.path().join("file"), "x");
        fs::create_dir_all(d.path().join("dir")).unwrap();
        assert!(resolve_link(d.path().join("file")).is_none());
        assert!(resolve_link(d.path().join("dir")).is_none());
        assert!(resolve_link("/no/such/path/usbeehive").is_none());
    }

    #[test]
    fn resolve_link_rejects_targets_without_a_file_name() {
        let d = tmp();
        std::os::unix::fs::symlink("../..", d.path().join("up")).unwrap();
        std::os::unix::fs::symlink("/", d.path().join("root")).unwrap();
        assert!(resolve_link(d.path().join("up")).is_none());
        assert!(resolve_link(d.path().join("root")).is_none());
    }

    #[test]
    fn canonicalize_resolves_links_and_rejects_missing() {
        let d = tmp();
        fs::create_dir_all(d.path().join("real/dir")).unwrap();
        std::os::unix::fs::symlink("real/dir", d.path().join("alias")).unwrap();
        let canon = canonicalize(d.path().join("alias")).unwrap();
        assert_eq!(canon, canonicalize(d.path().join("real/dir")).unwrap());
        assert!(canonicalize("/no/such/path/usbeehive").is_none());
        // A dangling link has no canonical form.
        std::os::unix::fs::symlink("gone", d.path().join("dangling")).unwrap();
        assert!(canonicalize(d.path().join("dangling")).is_none());
    }

    #[test]
    fn entries_lists_without_following_links_sorted() {
        let d = tmp();
        write(&d.path().join("b_file"), "1");
        fs::create_dir_all(d.path().join("c_dir")).unwrap();
        // A link to a directory must still report as a symlink.
        std::os::unix::fs::symlink("c_dir", d.path().join("a_link")).unwrap();
        std::os::unix::fs::symlink("nowhere", d.path().join("d_dangling")).unwrap();
        let got: Vec<(String, EntryKind)> = entries(d.path())
            .into_iter()
            .map(|e| (e.name, e.kind))
            .collect();
        assert_eq!(
            got,
            vec![
                ("a_link".to_string(), EntryKind::Symlink),
                ("b_file".to_string(), EntryKind::File),
                ("c_dir".to_string(), EntryKind::Dir),
                ("d_dangling".to_string(), EntryKind::Symlink),
            ]
        );
        assert_eq!(entries(d.path())[1].path, d.path().join("b_file"));
        assert!(entries("/no/such/path/usbeehive").is_empty());
    }

    #[test]
    fn try_with_root_rejects_missing() {
        let err = Sysfs::try_with_root("/no/such/path/usbeehive").unwrap_err();
        match err {
            Error::InvalidRoot(_) => {}
        }
    }

    #[test]
    fn try_with_root_accepts_directory() {
        let d = tmp();
        let s = Sysfs::try_with_root(d.path()).unwrap();
        assert_eq!(s.root(), d.path());
    }

    #[test]
    fn sysfs_path_helpers() {
        let s = Sysfs::with_root("/some/root");
        assert_eq!(s.usb_devices_dir(), Path::new("/some/root/bus/usb/devices"));
        assert_eq!(s.typec_dir(), Path::new("/some/root/class/typec"));
        assert_eq!(s.pd_dir(), Path::new("/some/root/class/usb_power_delivery"));
        assert_eq!(
            s.power_supply_dir(),
            Path::new("/some/root/class/power_supply")
        );
        assert_eq!(
            s.thunderbolt_dir(),
            Path::new("/some/root/bus/thunderbolt/devices")
        );
    }
}

#[cfg(test)]
pub(crate) mod tempdir_lite {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    static N: AtomicU64 = AtomicU64::new(0);

    pub struct TmpDir {
        path: PathBuf,
    }

    impl TmpDir {
        pub fn new(prefix: &str) -> Self {
            let n = N.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let path = std::env::temp_dir().join(format!("{prefix}-{pid}-{n}"));
            fs::create_dir_all(&path).unwrap();
            TmpDir { path }
        }
        pub fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
