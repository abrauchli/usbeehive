//! Vendor names from the system `usb.ids` database (LINK-07).
//!
//! [`parse`] reads the vendor lines of a `usb.ids` file; [`load`] reads one
//! from disk with a size cap; [`usb_ids_path`] finds the system copy in the
//! documented search order. [`NameDb`] is what the summary builders ask:
//! the `usb.ids` name first, then the built-in [`crate::vendor`] table, with
//! a [`VendorSource`] that says which one answered.
//!
//! The library default reads no name database: a
//! [`DeviceManager`](crate::DeviceManager) loads one only when asked
//! (`with_usb_ids`, `with_system_names`), so fixture snapshots never depend
//! on the host. The parsed table lives in its manager; there is no
//! process-global cache.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::fingerprints::Fingerprints;
use crate::vendor;

/// The largest `usb.ids` file [`load`] reads (8 MiB; the real database is
/// under 1 MiB). A bigger file is ignored: no names, never an error.
pub const MAX_USB_IDS_BYTES: u64 = 8 * 1024 * 1024;

/// The longest vendor name [`parse`] keeps, in characters. Longer lines are
/// skipped as malformed.
pub const MAX_VENDOR_NAME_CHARS: usize = 128;

/// Environment variable that names the `usb.ids` file explicitly. When set
/// (non-empty) it is the only path considered.
pub const USB_IDS_ENV: &str = "USBEEHIVE_USB_IDS";

/// Vendor names parsed from a `usb.ids` file, keyed by USB vendor ID.
/// Product lines are not parsed.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct UsbIds {
    vendors: BTreeMap<u16, String>,
}

impl fmt::Debug for UsbIds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Thousands of entries: print the size, not the table.
        f.debug_struct("UsbIds")
            .field("vendors", &self.vendors.len())
            .finish()
    }
}

impl UsbIds {
    /// The vendor name for `vid`, as the file spells it.
    pub fn vendor(&self, vid: u16) -> Option<&str> {
        self.vendors.get(&vid).map(String::as_str)
    }

    /// Number of vendors known.
    pub fn len(&self) -> usize {
        self.vendors.len()
    }

    /// `true` when the file held no vendor line.
    pub fn is_empty(&self) -> bool {
        self.vendors.is_empty()
    }
}

/// Parse the vendor lines of a `usb.ids` text.
///
/// A vendor line is four hex digits, two spaces and the name. Device lines
/// (tab-led), `#` comments and blank lines are skipped; parsing stops at the
/// first class section (a line starting `C `). CRLF line ends are tolerated.
/// A duplicate vendor ID keeps its first name. Never fails: a malformed line
/// is skipped, and so is a name with a control or bidirectional override
/// character (the first name of a duplicate ID then stays unset, so a later
/// clean line for it is used).
///
/// ```
/// let ids = usbeehive::usbids::parse("05ac  Apple, Inc.\n\t12a8  iPhone\n");
/// assert_eq!(ids.vendor(0x05AC), Some("Apple, Inc."));
/// ```
pub fn parse(text: &str) -> UsbIds {
    let mut vendors = BTreeMap::new();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.starts_with("C ") {
            break;
        }
        if let Some((vid, name)) = vendor_line(line) {
            vendors.entry(vid).or_insert_with(|| name.to_string());
        }
    }
    UsbIds { vendors }
}

/// `true` when a name read from a file may be published: no control
/// character (a NUL breaks a D-Bus string, ANSI and C1 controls reach
/// terminals) and no bidirectional override or isolate (U+202A-U+202E,
/// U+2066-U+2069). The data files are not trusted input.
pub(crate) fn name_is_publishable(name: &str) -> bool {
    !name
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
}

/// `Some((vid, name))` for a `hhhh  name` line.
fn vendor_line(line: &str) -> Option<(u16, &str)> {
    let hex = line.get(..4)?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let name = line.get(4..)?.strip_prefix("  ")?.trim();
    if name.is_empty() || name.chars().count() > MAX_VENDOR_NAME_CHARS || !name_is_publishable(name)
    {
        return None;
    }
    Some((u16::from_str_radix(hex, 16).ok()?, name))
}

/// Read and parse the `usb.ids` file at `path`.
///
/// `None` when the path is not a regular file (a FIFO or a device is never
/// opened), is larger than [`MAX_USB_IDS_BYTES`], or cannot be read. Invalid
/// UTF-8 is replaced, not refused.
pub fn load(path: &Path) -> Option<UsbIds> {
    let text = read_capped(path, MAX_USB_IDS_BYTES)?;
    Some(parse(&text))
}

/// Read a regular file of at most `cap` bytes as lossy UTF-8. Checks the
/// metadata before opening (so a FIFO never blocks the open) and bounds the
/// read itself (the file may grow in between).
pub(crate) fn read_capped(path: &Path, cap: u64) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > cap {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(cap + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > cap {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The system `usb.ids` to read, in this order (first existing file wins):
///
/// 1. `$USBEEHIVE_USB_IDS` when set and non-empty. It is then the only
///    candidate: a missing file gives `None`, not a host fallback.
/// 2. Each absolute `$XDG_DATA_DIRS` entry joined with `usb/usb.ids`
///    (default `/usr/local/share/:/usr/share/` when unset or empty). A
///    relative entry is ignored: it would resolve against the current
///    directory.
/// 3. `/usr/share/hwdata/usb.ids`.
/// 4. `/usr/share/misc/usb.ids`.
///
/// `env` and `exists` are injected so the order is testable without
/// touching the process environment; [`crate::DeviceManager`] passes
/// `std::env::var` and `Path::is_file`. See [`usb_ids_candidates`] for every
/// existing file in that order.
pub fn usb_ids_path(
    env: impl Fn(&str) -> Option<String>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    usb_ids_candidates(env, exists).into_iter().next()
}

/// Every existing `usb.ids` in the order of [`usb_ids_path`], so a loader
/// can fall through to the next one when the first is oversized or
/// unreadable. An explicit `$USBEEHIVE_USB_IDS` is the only candidate.
pub fn usb_ids_candidates(
    env: impl Fn(&str) -> Option<String>,
    exists: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    if let Some(p) = env(USB_IDS_ENV).filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        return if exists(&p) { vec![p] } else { Vec::new() };
    }
    let dirs = env("XDG_DATA_DIRS")
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "/usr/local/share/:/usr/share/".to_string());
    dirs.split(':')
        .filter(|d| d.starts_with('/'))
        .map(|d| Path::new(d).join("usb/usb.ids"))
        .chain([
            PathBuf::from("/usr/share/hwdata/usb.ids"),
            PathBuf::from("/usr/share/misc/usb.ids"),
        ])
        .filter(|p| exists(p))
        .collect()
}

/// Where a vendor name came from (Devices6 `identity.vendor_source` /
/// `cable.vendor_source`, spec table 4.38).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VendorSource {
    /// The device's own iManufacturer string.
    Descriptor,
    /// The system `usb.ids`.
    UsbIds,
    /// usbeehive's built-in vendor table ([`crate::vendor`]).
    BuiltinTable,
    /// A kernel-supplied name (Thunderbolt `vendor_name`).
    Kernel,
}

/// A vendor name and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorName {
    /// The name, untrusted text.
    pub name: String,
    /// Its source.
    pub source: VendorSource,
}

/// The name databases a snapshot is built with: the system `usb.ids` and a
/// user's cable fingerprints file ([`crate::fingerprints`]). Empty by
/// default; the built-in vendor table is always available.
#[derive(Debug, Clone, Default)]
pub struct NameDb {
    usb_ids: Option<UsbIds>,
    fingerprints: Option<Fingerprints>,
}

impl NameDb {
    /// A database answering from `usb_ids` first.
    pub fn with_usb_ids(usb_ids: UsbIds) -> Self {
        NameDb {
            usb_ids: Some(usb_ids),
            fingerprints: None,
        }
    }

    /// This database with a cable fingerprints table.
    pub fn and_fingerprints(mut self, fingerprints: Fingerprints) -> Self {
        self.fingerprints = Some(fingerprints);
        self
    }

    /// `true` when a cable fingerprints file was loaded.
    pub fn has_fingerprints(&self) -> bool {
        self.fingerprints.is_some()
    }

    /// The loaded cable fingerprints, if any.
    pub fn fingerprints(&self) -> Option<&Fingerprints> {
        self.fingerprints.as_ref()
    }

    /// Replace (or with `None` drop) the cable fingerprints table.
    pub fn set_fingerprints(&mut self, fingerprints: Option<Fingerprints>) {
        self.fingerprints = fingerprints;
    }

    /// The fingerprints name of a cable claiming `vid`, `pid` and `xid`
    /// ([`Fingerprints::lookup`]); `None` without a fingerprints file.
    pub fn cable_fingerprint(&self, vid: u16, pid: u16, xid: Option<u32>) -> Option<&str> {
        self.fingerprints.as_ref()?.lookup(vid, pid, xid)
    }

    /// `true` when a `usb.ids` file was loaded.
    pub fn has_usb_ids(&self) -> bool {
        self.usb_ids.is_some()
    }

    /// The loaded `usb.ids` table, if any.
    pub fn usb_ids(&self) -> Option<&UsbIds> {
        self.usb_ids.as_ref()
    }

    /// Replace (or with `None` drop) the `usb.ids` table.
    pub fn set_usb_ids(&mut self, usb_ids: Option<UsbIds>) {
        self.usb_ids = usb_ids;
    }

    /// The vendor name for `vid`: the `usb.ids` name unless it is a
    /// placeholder ("Unknown", "... Vendor ID ..."), else the built-in
    /// table, else `None`.
    pub fn vendor_name(&self, vid: u16) -> Option<VendorName> {
        if let Some(name) = self
            .usb_ids
            .as_ref()
            .and_then(|ids| ids.vendor(vid))
            .filter(|n| !is_placeholder(n))
        {
            return Some(VendorName {
                name: name.to_string(),
                source: VendorSource::UsbIds,
            });
        }
        let builtin = vendor::lookup(vid);
        (!vendor::is_hex_fallback(&builtin)).then_some(VendorName {
            name: builtin,
            source: VendorSource::BuiltinTable,
        })
    }
}

/// `usb.ids` rows that name no vendor.
fn is_placeholder(name: &str) -> bool {
    name.eq_ignore_ascii_case("unknown") || name.contains("Vendor ID")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const SAMPLE: &str = "# c\n05ac  Apple, Inc.\n\t12a8  iPhone\n0bda  Realtek\r\n\
                          C 00  (Defined at Interface level)\nffff  After class\n";

    #[test]
    fn parses_vendor_lines_only_until_the_class_section() {
        let ids = parse(SAMPLE);
        assert_eq!(ids.vendor(0x05AC), Some("Apple, Inc."));
        assert_eq!(ids.vendor(0x0BDA), Some("Realtek"));
        assert_eq!(ids.vendor(0xFFFF), None);
        assert_eq!(ids.vendor(0x12A8), None);
        assert_eq!(ids.len(), 2);
    }

    #[test]
    fn names_with_control_or_bidi_characters_are_skipped() {
        // NUL (breaks a D-Bus string), tab, ESC, C1, DEL and the bidi
        // overrides and isolates never reach a consumer (WR-03).
        for bad in [
            "Evil\0Corp",
            "Tab\tbed",
            "Esc\u{1b}[31mred",
            "C1\u{85}x",
            "Del\u{7f}",
            "Flip\u{202e}gnp",
            "Iso\u{2066}x",
            "Iso\u{2069}x",
        ] {
            let ids = parse(&format!("05ac  {bad}\n0bda  Realtek\n"));
            assert_eq!(ids.vendor(0x05AC), None, "{bad:?}");
            assert_eq!(ids.vendor(0x0BDA), Some("Realtek"), "{bad:?}");
        }
        // A skipped line does not claim the ID: a later clean one is used.
        let ids = parse("05ac  Bad\0Name\n05ac  Apple, Inc.\n");
        assert_eq!(ids.vendor(0x05AC), Some("Apple, Inc."));
        // Non-ASCII letters are fine.
        assert_eq!(parse("05ac  Zürich\n").vendor(0x05AC), Some("Zürich"));
    }

    #[test]
    fn tolerates_garbage_and_keeps_the_first_duplicate() {
        let ids =
            parse("05ac  First\n05ac  Second\nzzzz  Bad\n05a  Short\n1234 One space\n\n\t\t\n");
        assert_eq!(ids.vendor(0x05AC), Some("First"));
        assert_eq!(ids.len(), 1);
        let long = format!("1111  {}\n", "x".repeat(MAX_VENDOR_NAME_CHARS + 1));
        assert!(parse(&long).is_empty());
        // Multi-byte characters at the cut positions never panic.
        for s in [
            "é",
            "ééé",
            "05aé  x",
            "\u{FFFD}\u{FFFD}  x",
            "05ac\u{00A0} x",
        ] {
            let _ = parse(s);
        }
    }

    // The file tests use the repo's `TmpDir`, which needs the `sysfs` module.
    #[cfg(feature = "sysfs")]
    #[test]
    fn invalid_utf8_does_not_fail_the_load() {
        let dir = crate::sysfs::reader::tempdir_lite::TmpDir::new("usbeehive-usbids");
        let p = dir.path().join("usb.ids");
        std::fs::write(&p, b"05ac  Apple\xff, Inc.\n0bda  Realtek\n").unwrap();
        let ids = load(&p).expect("loads");
        assert_eq!(ids.vendor(0x0BDA), Some("Realtek"));
        assert_eq!(ids.vendor(0x05AC), Some("Apple\u{FFFD}, Inc."));
    }

    #[test]
    fn load_refuses_non_regular_files() {
        assert!(load(Path::new("/")).is_none());
        assert!(load(Path::new("/nonexistent/usb.ids")).is_none());
    }

    #[cfg(feature = "sysfs")]
    #[test]
    fn load_refuses_oversized_files() {
        let dir = crate::sysfs::reader::tempdir_lite::TmpDir::new("usbeehive-usbids-big");
        let p = dir.path().join("usb.ids");
        let f = std::fs::File::create(&p).unwrap();
        f.set_len(MAX_USB_IDS_BYTES + 1).unwrap();
        assert!(load(&p).is_none());
    }

    fn env_of(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| m.get(k).cloned()
    }

    fn exists_of(paths: &[&str]) -> impl Fn(&Path) -> bool {
        let set: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        move |p| set.iter().any(|q| q == p)
    }

    #[test]
    fn path_order_env_then_xdg_then_hwdata_then_misc() {
        assert_eq!(
            usb_ids_path(env_of(&[(USB_IDS_ENV, "/x")]), exists_of(&["/x"])),
            Some(PathBuf::from("/x"))
        );
        // An explicit path that is missing never falls back to the host.
        assert_eq!(
            usb_ids_path(
                env_of(&[(USB_IDS_ENV, "/x")]),
                exists_of(&["/usr/share/misc/usb.ids"])
            ),
            None
        );
        assert_eq!(
            usb_ids_path(
                env_of(&[("XDG_DATA_DIRS", "/a/:/b")]),
                exists_of(&["/b/usb/usb.ids", "/usr/share/misc/usb.ids"])
            ),
            Some(PathBuf::from("/b/usb/usb.ids"))
        );
        let all = [
            "/usr/local/share/usb/usb.ids",
            "/usr/share/usb/usb.ids",
            "/usr/share/hwdata/usb.ids",
            "/usr/share/misc/usb.ids",
        ];
        for i in 0..all.len() {
            assert_eq!(
                usb_ids_path(env_of(&[]), exists_of(&all[i..])),
                Some(PathBuf::from(all[i]))
            );
        }
        // Empty variables count as unset.
        assert_eq!(
            usb_ids_path(
                env_of(&[(USB_IDS_ENV, ""), ("XDG_DATA_DIRS", "")]),
                exists_of(&["/usr/share/usb/usb.ids"])
            ),
            Some(PathBuf::from("/usr/share/usb/usb.ids"))
        );
        assert_eq!(usb_ids_path(env_of(&[]), exists_of(&[])), None);
    }

    #[test]
    fn relative_xdg_entries_are_ignored_and_every_candidate_is_listed() {
        // A relative entry would resolve against the current directory.
        assert_eq!(
            usb_ids_path(
                env_of(&[("XDG_DATA_DIRS", "rel:./x:/b")]),
                exists_of(&["rel/usb/usb.ids", "./x/usb/usb.ids", "/b/usb/usb.ids"])
            ),
            Some(PathBuf::from("/b/usb/usb.ids"))
        );
        // Every existing file, in order: the loader can fall through.
        assert_eq!(
            usb_ids_candidates(
                env_of(&[("XDG_DATA_DIRS", "/a:/b")]),
                exists_of(&[
                    "/b/usb/usb.ids",
                    "/usr/share/misc/usb.ids",
                    "/a/usb/usb.ids"
                ])
            ),
            [
                PathBuf::from("/a/usb/usb.ids"),
                PathBuf::from("/b/usb/usb.ids"),
                PathBuf::from("/usr/share/misc/usb.ids"),
            ]
        );
        // An explicit path stays the only candidate.
        assert_eq!(
            usb_ids_candidates(
                env_of(&[(USB_IDS_ENV, "/x")]),
                exists_of(&["/x", "/usr/share/misc/usb.ids"])
            ),
            [PathBuf::from("/x")]
        );
    }

    #[test]
    fn name_db_prefers_usb_ids_then_builtin() {
        let db = NameDb::with_usb_ids(parse(
            "05ac  Apple, Inc.\n0001  Unknown\n0002  Vendor ID 2\n0003  Only Here\n",
        ));
        assert!(db.has_usb_ids());
        assert_eq!(
            db.vendor_name(0x05AC),
            Some(VendorName {
                name: "Apple, Inc.".into(),
                source: VendorSource::UsbIds
            })
        );
        assert_eq!(
            db.vendor_name(0x0003).map(|v| v.source),
            Some(VendorSource::UsbIds)
        );
        // Placeholders fall through (to nothing here: not built in either).
        assert_eq!(db.vendor_name(0x0001), None);
        assert_eq!(db.vendor_name(0x0002), None);
        let empty = NameDb::default();
        assert!(!empty.has_usb_ids());
        assert_eq!(
            empty.vendor_name(0x05AC),
            Some(VendorName {
                name: "Apple".into(),
                source: VendorSource::BuiltinTable
            })
        );
        assert_eq!(empty.vendor_name(0xDEAD), None);
    }
}
