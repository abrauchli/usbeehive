//! Capture a replayable sysfs fixture tree from a live system.
//!
//! [`Sysfs::capture_into`] copies the attributes and links the enumerators
//! read from five trees (`bus/usb/devices`, `class/typec`,
//! `class/usb_power_delivery`, `class/power_supply`,
//! `bus/thunderbolt/devices`) into a destination directory. Two trees they
//! read are left out on purpose:
//!
//! - `class/net`: interface names can embed a MAC address (D-20). A replay
//!   has no network data and no `network` verdict.
//! - `class/drm`: an EDID carries the monitor's serial number. A replay has
//!   no display entries and no `display` verdict.
//!
//! Of `class/power_supply` the UCSI source supplies
//! (`ucsi-source-psy-*`), system batteries and AC / USB supplies are read,
//! so only they are copied, selected by `type` and `scope` like the
//! battery reader. A `scope=Device` peripheral (the `hid-<MAC>-battery`
//! of a Bluetooth keyboard or mouse) never is, and serial numbers are
//! stripped from every supply. Replay the result with
//! `usbeehive --sysfs-root <DIR>` or [`Sysfs::with_root`].
//!
//! # Layout
//!
//! Every device directory is mirrored at its **canonical** path relative to
//! the sysfs root (`devices/pci0000:00/.../usb5/5-2`), and each class or bus
//! entry is recreated as a symlink with the original link text. The readers
//! resolve relative links such as `port -> ../5-0:1.0/usb5-port2` against
//! the real directory, and UCSI power-supply matching canonicalizes a port
//! path to find its `USBC000:00` controller, so a flat copy would not replay.
//!
//! # Privacy
//!
//! The walker is a whitelist: it copies files only at enumerated depths and
//! never follows a symlink, so network addresses, SCSI VPD pages and HID
//! descriptors never enter a capture. It drops USB `serial`, power-supply
//! `serial_number` (and every `POWER_SUPPLY_SERIAL_NUMBER=` line of its
//! `uevent`), and Thunderbolt `unique_id`, `key` and `boot_acl`. The USB BOS
//! Container ID is a UUID unique to one physical unit, so it is zeroed in
//! the copied `bos_descriptors`; the replay then lacks
//! `usb_bos_container_id`, the way it shows a blank USB serial.
//!
//! Of a USB interface only four descriptor files are copied, because class
//! drivers add their own: a printer's `ieee1284_id` holds its serial number.
//! The `device_name` of a Thunderbolt host-to-host peer is the other
//! computer's hostname, so it is dropped too, and the replay shows the peer
//! under its generic name.
//!
//! # Write safety
//!
//! Every destination path is the destination joined with a relative path
//! made only of normal components. Entries whose canonical path leaves the
//! source root are skipped. Absolute link targets inside the source root
//! are rewritten as relative links inside the destination; links that would
//! resolve outside it are skipped, and so is relative link text with a `..`
//! after a normal component, which the lexical check cannot follow through
//! another recreated link. Files are created with `create_new`, so nothing
//! pre-existing is overwritten or followed.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use super::reader::{self, EntryKind, Sysfs};
use super::typec::UCSI_PSY_PREFIX;
use crate::fault::is_bus_port;

/// Counts reported by [`Sysfs::capture_into`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CaptureReport {
    /// Attribute files written.
    pub files: usize,
    /// Symlinks recreated.
    pub links: usize,
    /// Entries or links left out because they were unresolvable or pointed
    /// outside the source root (or would resolve outside the destination).
    pub skipped: usize,
    /// Identifying attributes removed: whole files (`serial`,
    /// `serial_number`, `unique_id`, the `device_name` of a Thunderbolt
    /// peer, ...) plus each
    /// `POWER_SUPPLY_SERIAL_NUMBER=` line dropped from a `uevent` and each
    /// Container ID zeroed in a `bos_descriptors`.
    pub stripped: usize,
}

/// Binary USB attribute whose Container ID is zeroed on copy.
const BOS_DESCRIPTORS: &str = "bos_descriptors";

/// USB device attributes that identify one physical unit.
const USB_STRIP: &[&str] = &["serial"];
/// The files copied from a USB interface directory. A whitelist, unlike the
/// strip lists here: class drivers add attributes to that directory, such as
/// `usblp`'s `ieee1284_id` with the printer's serial number.
const USB_INTERFACE_FILES: &[&str] = &[
    "bInterfaceNumber",
    "bInterfaceClass",
    "bInterfaceSubClass",
    "bInterfaceProtocol",
];
/// Power-supply attributes that identify one physical unit.
const PSY_STRIP: &[&str] = &["serial_number"];
/// `uevent` line prefix carrying a power supply's serial number.
const PSY_SERIAL_UEVENT: &[u8] = b"POWER_SUPPLY_SERIAL_NUMBER=";
/// Recursion bound for `usb_power_delivery/pdN` trees (real ones are 3 deep).
const PD_MAX_DEPTH: usize = 6;

/// Which per-kind whitelist applies to a class or bus tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Usb,
    TypeC,
    Pd,
    PowerSupply,
    Thunderbolt,
}

/// The trees the enumerators read, relative to the sysfs root.
const TREES: &[(&str, Kind)] = &[
    ("bus/usb/devices", Kind::Usb),
    ("class/typec", Kind::TypeC),
    ("class/usb_power_delivery", Kind::Pd),
    ("class/power_supply", Kind::PowerSupply),
    ("bus/thunderbolt/devices", Kind::Thunderbolt),
];

impl Sysfs {
    /// Copy the sysfs attributes usbeehive reads from this root into `dest`,
    /// as a tree that [`Sysfs::with_root`]`(dest)` enumerates the same way
    /// (minus the stripped identifiers), except for USB network adapters and
    /// displays: `class/net` is not copied (interface names can embed a MAC
    /// address, D-20) and neither is `class/drm` (an EDID carries the
    /// monitor's serial number), so a replayed capture has no `network` data,
    /// no display entries and no verdict of either family.
    ///
    /// `dest` is created when missing. An existing non-empty `dest` (or a
    /// non-directory) is refused with [`io::ErrorKind::AlreadyExists`]
    /// before anything is written; a `dest` inside the source root is
    /// refused with [`io::ErrorKind::InvalidInput`]. A missing source root
    /// is [`io::ErrorKind::NotFound`]. Missing trees (no Type-C, no
    /// Thunderbolt) are simply absent from the capture. Write failures are
    /// returned as-is and leave a partial capture behind.
    ///
    /// All reads go through [`reader`]; see the [module docs](self) for the
    /// layout, privacy and write-safety rules.
    pub fn capture_into(&self, dest: &Path) -> io::Result<CaptureReport> {
        let src = reader::canonicalize(self.root()).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("sysfs root {} does not exist", self.root().display()),
            )
        })?;
        prepare_dest(dest, &src)?;
        let mut walker = Walker {
            src,
            dest: dest.to_path_buf(),
            report: CaptureReport::default(),
            seen: HashSet::new(),
        };
        for &(rel, kind) in TREES {
            walker.tree(Path::new(rel), kind)?;
        }
        Ok(walker.report)
    }
}

/// Refuse a non-empty or nested destination, then create it.
fn prepare_dest(dest: &Path, src: &Path) -> io::Result<()> {
    let created = if reader::path_exists(dest) {
        if !dest.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} exists and is not a directory", dest.display()),
            ));
        }
        if !reader::entries(dest).is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} is not empty", dest.display()),
            ));
        }
        false
    } else if reader::read_link(dest).is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is a dangling symlink", dest.display()),
        ));
    } else {
        fs::create_dir_all(dest)?;
        true
    };
    let canon = reader::canonicalize(dest).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("cannot resolve {}", dest.display()),
        )
    })?;
    if canon.starts_with(src) {
        if created {
            let _ = fs::remove_dir(dest);
        }
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} lies inside the sysfs root {}",
                dest.display(),
                src.display()
            ),
        ));
    }
    Ok(())
}

struct Walker {
    /// Canonical source root.
    src: PathBuf,
    dest: PathBuf,
    report: CaptureReport,
    /// Relative paths of directories already mirrored.
    seen: HashSet<PathBuf>,
}

impl Walker {
    /// Path of `p` relative to the source root, when `p` lies strictly
    /// inside it and the relative part has only normal components.
    fn rel_of(&self, p: &Path) -> Option<PathBuf> {
        let rel = p.strip_prefix(&self.src).ok()?;
        is_normal_rel(rel).then(|| rel.to_path_buf())
    }

    /// Destination path for a relative path; anything but normal components
    /// is rejected.
    fn dest_path(&self, rel: &Path) -> io::Result<PathBuf> {
        if !is_normal_rel(rel) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("refusing to write outside the capture: {}", rel.display()),
            ));
        }
        Ok(self.dest.join(rel))
    }

    fn mkdir(&self, rel: &Path) -> io::Result<()> {
        fs::create_dir_all(self.dest_path(rel)?)
    }

    /// Write `bytes` to a new file at `rel`. Never overwrites or follows an
    /// existing entry.
    fn write_file(&mut self, rel: &Path, bytes: &[u8]) -> io::Result<()> {
        let path = self.dest_path(rel)?;
        let mut f = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
            Err(e) => return Err(e),
        };
        f.write_all(bytes)?;
        self.report.files += 1;
        Ok(())
    }

    /// Copy one attribute byte-exact. Unreadable, write-only, empty and
    /// oversized attributes are skipped silently, like `read_all_attrs`.
    fn copy_file(&mut self, src: &Path, rel: &Path) -> io::Result<()> {
        match reader::read_bytes(src) {
            Some(bytes) => self.write_file(rel, &bytes),
            None => Ok(()),
        }
    }

    /// Recreate the symlink at `src_link` at `link_rel`. Returns `false`
    /// (and counts a skip) when the link was left out.
    fn link(&mut self, src_link: &Path, link_rel: &Path) -> io::Result<bool> {
        let Some(text) = reader::read_link(src_link) else {
            self.report.skipped += 1;
            return Ok(false);
        };
        let parent_rel = link_rel.parent().unwrap_or(Path::new(""));
        let new_text = if text.is_relative() {
            resolve_lexically(parent_rel, &text).map(|_| text)
        } else {
            self.absolute_to_relative(&text, parent_rel)
        };
        let Some(new_text) = new_text else {
            self.report.skipped += 1;
            return Ok(false);
        };
        self.mkdir(parent_rel)?;
        let path = self.dest_path(link_rel)?;
        match std::os::unix::fs::symlink(&new_text, &path) {
            Ok(()) => {
                self.report.links += 1;
                Ok(true)
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(true),
            Err(e) => Err(e),
        }
    }

    /// Rewrite an absolute link target inside the source root as a link
    /// relative to `parent_rel`. The target's parent is canonicalized and
    /// its basename kept, because the readers use the basename (`driver`,
    /// `port`) and the target itself may be a symlink or missing.
    fn absolute_to_relative(&self, target: &Path, parent_rel: &Path) -> Option<PathBuf> {
        let Some(Component::Normal(name)) = target.components().next_back() else {
            return None;
        };
        let target_parent = reader::canonicalize(target.parent()?)?;
        let rel_parent = if target_parent == self.src {
            PathBuf::new()
        } else {
            self.rel_of(&target_parent)?
        };
        Some(relative_between(parent_rel, &rel_parent.join(name)))
    }

    /// Mirror one class or bus tree.
    fn tree(&mut self, rel: &Path, kind: Kind) -> io::Result<()> {
        let dir = self.src.join(rel);
        let Some(canon) = reader::canonicalize(&dir) else {
            // The tree does not exist on this system: nothing to capture.
            return Ok(());
        };
        let Some(crel) = self.rel_of(&canon) else {
            self.report.skipped += 1;
            return Ok(());
        };
        if crel != rel && !self.link(&dir, rel)? {
            return Ok(());
        }
        self.mkdir(&crel)?;
        for e in reader::entries(&canon) {
            // Entries no enumerator reads are left out entirely: no class
            // link, no canonical device path (both can carry a Bluetooth
            // MAC, `hid-<MAC>-battery`). Kept: UCSI source supplies, and
            // system batteries and external supplies chosen by the same
            // `type` / `scope` predicate the battery reader uses.
            if kind == Kind::PowerSupply
                && !e.name.starts_with(UCSI_PSY_PREFIX)
                && super::battery::supply_kind(&e.path).is_none()
            {
                continue;
            }
            let entry_rel = crel.join(&e.name);
            match e.kind {
                EntryKind::File => {}
                EntryKind::Dir => self.entry(kind, &e.path, &entry_rel, &e.name)?,
                EntryKind::Symlink => {
                    let target = reader::canonicalize(&e.path);
                    let Some((target, trel)) = target.and_then(|t| self.rel_of(&t).map(|r| (t, r)))
                    else {
                        self.report.skipped += 1;
                        continue;
                    };
                    if !self.link(&e.path, &entry_rel)? {
                        continue;
                    }
                    // Interface bus entries: their content comes with the
                    // device, only the bus link is needed.
                    if kind == Kind::Usb && e.name.contains(':') {
                        continue;
                    }
                    if target.is_dir() {
                        self.entry(kind, &target, &trel, &e.name)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Mirror one class or bus entry with its per-kind whitelist.
    fn entry(&mut self, kind: Kind, src: &Path, rel: &Path, name: &str) -> io::Result<()> {
        if !self.seen.insert(rel.to_path_buf()) {
            return Ok(());
        }
        match kind {
            Kind::Usb if name.contains(':') => self.usb_interface(src, rel),
            Kind::Usb => self.usb_device(src, rel),
            Kind::TypeC => self.typec(src, rel, name),
            Kind::Pd => self.recursive(src, rel, 0),
            Kind::PowerSupply => self.power_supply(src, rel),
            Kind::Thunderbolt => self.thunderbolt(src, rel),
        }
    }

    /// Thunderbolt router: files minus the private ones, and each
    /// `usb4_port<N>` child with its files and its `connector` link (link
    /// text recreated, never followed, T-05-11), so a replay keeps the
    /// router-to-Type-C join. Of an XDomain peer the `device_name` goes too:
    /// Linux fills it with the other computer's hostname.
    fn thunderbolt(&mut self, src: &Path, rel: &Path) -> io::Result<()> {
        let strip = super::thunderbolt::PRIVATE_ATTRS;
        if super::thunderbolt::is_xdomain_peer(src) {
            self.files(src, rel, &[strip, &["device_name"]].concat())?;
        } else {
            self.files(src, rel, strip)?;
        }
        for e in reader::entries(src) {
            let is_usb4_port = e
                .name
                .strip_prefix("usb4_port")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if e.kind != EntryKind::Dir || !is_usb4_port {
                continue;
            }
            let child = rel.join(&e.name);
            self.files(&e.path, &child, strip)?;
            if let Some(c) = reader::entries(&e.path)
                .into_iter()
                .find(|c| c.kind == EntryKind::Symlink && c.name == "connector")
            {
                self.link(&c.path, &child.join("connector"))?;
            }
        }
        Ok(())
    }

    /// Regular files of `src`, minus `strip`, with the Container ID of a
    /// `bos_descriptors` zeroed.
    fn files(&mut self, src: &Path, rel: &Path, strip: &[&str]) -> io::Result<()> {
        self.mkdir(rel)?;
        for e in reader::entries(src) {
            if e.kind != EntryKind::File {
                continue;
            }
            if strip.contains(&e.name.as_str()) {
                self.report.stripped += 1;
                continue;
            }
            let child = rel.join(&e.name);
            if e.name == BOS_DESCRIPTORS {
                if let Some(mut bos) = reader::read_bytes(&e.path) {
                    self.report.stripped += crate::bos::zero_container_ids(&mut bos);
                    self.write_file(&child, &bos)?;
                }
            } else {
                self.copy_file(&e.path, &child)?;
            }
        }
        Ok(())
    }

    /// USB device: depth-0 files minus `serial` (with the BOS Container ID
    /// zeroed), the `port` link and every interface directory. Child devices
    /// come through their own bus entry.
    fn usb_device(&mut self, src: &Path, rel: &Path) -> io::Result<()> {
        self.files(src, rel, USB_STRIP)?;
        for e in reader::entries(src) {
            let child = rel.join(&e.name);
            match e.kind {
                EntryKind::Symlink if e.name == "port" => {
                    self.link(&e.path, &child)?;
                }
                EntryKind::Dir if e.name.contains(':') && self.seen.insert(child.clone()) => {
                    self.usb_interface(&e.path, &child)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// USB interface: the [`USB_INTERFACE_FILES`], the `driver` link and hub
    /// port objects.
    fn usb_interface(&mut self, src: &Path, rel: &Path) -> io::Result<()> {
        self.mkdir(rel)?;
        for e in reader::entries(src) {
            let child = rel.join(&e.name);
            match e.kind {
                EntryKind::File if USB_INTERFACE_FILES.contains(&e.name.as_str()) => {
                    self.copy_file(&e.path, &child)?;
                }
                EntryKind::Symlink if e.name == "driver" => {
                    self.link(&e.path, &child)?;
                }
                EntryKind::Dir if e.name.contains("-port") => {
                    self.files(&e.path, &child, &[])?;
                    if let Some(peer) = reader::entries(&e.path)
                        .into_iter()
                        .find(|p| p.kind == EntryKind::Symlink && p.name == "peer")
                    {
                        self.link(&peer.path, &child.join("peer"))?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Type-C port, partner, cable or plug: files, `identity/`, altmode
    /// children `{name}.{digits}` (with the DisplayPort altmode's
    /// `displayport/` group: `pin_assignment`, `configuration`, `hpd`), the
    /// `usb_power_delivery` link and the partner's USB bus-port children (as
    /// links, or as empty directories when they are plain directories).
    fn typec(&mut self, src: &Path, rel: &Path, name: &str) -> io::Result<()> {
        self.files(src, rel, &[])?;
        for e in reader::entries(src) {
            let child = rel.join(&e.name);
            match e.kind {
                EntryKind::File => {}
                EntryKind::Symlink => {
                    if e.name == "usb_power_delivery" || is_bus_port(&e.name) {
                        self.link(&e.path, &child)?;
                    }
                }
                EntryKind::Dir => {
                    if e.name == "identity" {
                        self.files(&e.path, &child, &[])?;
                    } else if is_altmode_child(name, &e.name) {
                        self.files(&e.path, &child, &[])?;
                        let dp = e.path.join("displayport");
                        if reader::path_exists(&dp) {
                            self.files(&dp, &child.join("displayport"), &[])?;
                        }
                    } else if is_bus_port(&e.name) {
                        self.mkdir(&child)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// `usb_power_delivery/pdN`: every file and directory, links skipped.
    fn recursive(&mut self, src: &Path, rel: &Path, depth: usize) -> io::Result<()> {
        self.files(src, rel, &[])?;
        if depth >= PD_MAX_DEPTH {
            return Ok(());
        }
        for e in reader::entries(src) {
            if e.kind == EntryKind::Dir {
                self.recursive(&e.path, &rel.join(&e.name), depth + 1)?;
            }
        }
        Ok(())
    }

    /// A UCSI source supply, system battery or external supply (the caller
    /// drops every other entry): files minus `serial_number`, with the
    /// serial line removed from `uevent`.
    fn power_supply(&mut self, src: &Path, rel: &Path) -> io::Result<()> {
        self.mkdir(rel)?;
        for e in reader::entries(src) {
            if e.kind != EntryKind::File {
                continue;
            }
            if PSY_STRIP.contains(&e.name.as_str()) {
                self.report.stripped += 1;
                continue;
            }
            let child = rel.join(&e.name);
            if e.name == "uevent" {
                if let Some(bytes) = reader::read_bytes(&e.path) {
                    let (clean, removed) = strip_uevent_serial(&bytes);
                    self.report.stripped += removed;
                    self.write_file(&child, &clean)?;
                }
            } else {
                self.copy_file(&e.path, &child)?;
            }
        }
        Ok(())
    }
}

/// `true` when `rel` is non-empty and made only of normal components.
fn is_normal_rel(rel: &Path) -> bool {
    rel.components().next().is_some() && rel.components().all(|c| matches!(c, Component::Normal(_)))
}

/// `true` for an altmode child of a Type-C entry: `{entry}.{digits}`.
fn is_altmode_child(entry: &str, child: &str) -> bool {
    child
        .strip_prefix(entry)
        .and_then(|t| t.strip_prefix('.'))
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

/// Resolve relative link text against the link's directory (both relative
/// to the root) without touching the filesystem. `None` when the result
/// would climb above the root, the text is not purely relative, or a `..`
/// follows a normal component.
///
/// That last rule is what makes the lexical check sound. A leading `..`
/// run climbs real directories (the link's parent is a mirrored canonical
/// path), so it ends where the lexical walk says. A `..` after a normal
/// component would climb out of whatever that component resolves to, and
/// it can be another recreated link (`A/port -> ../B/port/../../..`) that
/// leads elsewhere. Kernel links and [`relative_between`] only ever have a
/// leading `..` run.
fn resolve_lexically(base: &Path, text: &Path) -> Option<PathBuf> {
    let mut stack: Vec<OsString> = base
        .components()
        .map(|c| c.as_os_str().to_os_string())
        .collect();
    let mut descended = false;
    for c in text.components() {
        match c {
            Component::Normal(n) => {
                descended = true;
                stack.push(n.to_os_string());
            }
            Component::CurDir => {}
            Component::ParentDir if descended => return None,
            Component::ParentDir => {
                stack.pop()?;
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(stack.into_iter().collect())
}

/// Relative link text that leads from directory `from` to `to` (both
/// relative to the same root, normal components only).
fn relative_between(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for c in &to[common..] {
        out.push(c.as_os_str());
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// Drop every `POWER_SUPPLY_SERIAL_NUMBER=` line; returns the cleaned bytes
/// and the number of lines removed.
fn strip_uevent_serial(bytes: &[u8]) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(bytes.len());
    let mut removed = 0;
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        if line.starts_with(PSY_SERIAL_UEVENT) {
            removed += 1;
        } else {
            out.extend_from_slice(line);
        }
    }
    (out, removed)
}

#[cfg(test)]
mod tests {
    use super::super::reader::tempdir_lite::TmpDir;
    use super::*;
    use std::os::unix::fs::symlink;

    fn w(dir: &Path, name: &str, contents: &[u8]) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(name), contents).unwrap();
    }

    /// A capture destination that does not exist yet.
    fn dest_of(t: &TmpDir) -> PathBuf {
        t.path().join("capture")
    }

    fn capture(src: &Path, dest: &Path) -> CaptureReport {
        Sysfs::with_root(src).capture_into(dest).unwrap()
    }

    fn link_text(p: &Path) -> PathBuf {
        reader::read_link(p).unwrap()
    }

    /// Neither a file, a directory nor a (possibly dangling) symlink.
    fn absent(p: &Path) -> bool {
        reader::read_link(p).is_none() && !reader::path_exists(p)
    }

    /// Root hub usb5 with port usb5-port2 (peer usb6-port2), device 5-2 on
    /// it with a serial, a binary BOS and a driver-bound hub interface with
    /// one port object. Absolute links, like the fixture builder makes.
    fn usb_tree(root: &Path) {
        let devs = root.join("bus/usb/devices");
        let usb5 = devs.join("usb5");
        w(&usb5, "idVendor", b"1d6b");
        w(&usb5, "idProduct", b"0002");
        w(&usb5, "serial", b"0000:2f:00.3");
        let p52 = usb5.join("5-0:1.0/usb5-port2");
        w(&p52, "state", b"configured");
        w(&p52, "connect_type", b"hotplug");
        let p62 = devs.join("usb6/6-0:1.0/usb6-port2");
        w(&p62, "state", b"not attached");
        symlink(&p62, p52.join("peer")).unwrap();

        let d = devs.join("5-2");
        w(&d, "idVendor", b"05e3");
        w(&d, "idProduct", b"0610");
        w(&d, "serial", b"SECRET123");
        w(
            &d,
            "bos_descriptors",
            &[0x05, 0x0f, 0x16, 0x00, 0x02, 0xff, 0x00],
        );
        w(&d, "remove", b"");
        w(&d.join("power"), "control", b"auto");
        symlink(&p52, d.join("port")).unwrap();
        symlink("../../../bus/usb", d.join("subsystem")).unwrap();
        let iface = d.join("5-2:1.0");
        w(&iface, "bInterfaceClass", b"09");
        w(&iface, "bInterfaceNumber", b"00");
        w(&iface, "bInterfaceProtocol", b"00");
        w(&iface, "bInterfaceSubClass", b"00");
        w(&iface, "ieee1284_id", b"SN:SECRET123;");
        w(&iface, "interface", b"Unit SECRET123");
        let drv = root.join("bus/usb/drivers/hub");
        fs::create_dir_all(&drv).unwrap();
        symlink(&drv, iface.join("driver")).unwrap();
        w(&iface.join("5-2-port1"), "state", b"not attached");
        w(&iface.join("ep_81"), "type", b"Interrupt");
    }

    #[test]
    fn usb_device_whitelist_copy() {
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        usb_tree(src.path());
        let dest = dest_of(&out);
        let r = capture(src.path(), &dest);

        let d = dest.join("bus/usb/devices/5-2");
        assert_eq!(reader::read_bytes(d.join("idVendor")).unwrap(), b"05e3");
        assert_eq!(
            reader::read_bytes(d.join("bos_descriptors")).unwrap(),
            [0x05, 0x0f, 0x16, 0x00, 0x02, 0xff, 0x00]
        );
        assert!(!d.join("serial").exists(), "serial must be stripped");
        assert!(!d.join("remove").exists(), "empty attrs are skipped");
        assert!(!d.join("power").exists(), "non-whitelisted dirs stay out");
        assert!(absent(&d.join("subsystem")));

        // `port` is rewritten relative and resolves inside the capture.
        assert_eq!(
            link_text(&d.join("port")),
            Path::new("../usb5/5-0:1.0/usb5-port2")
        );
        assert_eq!(
            reader::read_bytes(d.join("port/connect_type")).unwrap(),
            b"hotplug"
        );
        // Interface files, driver link (basename kept) and hub port.
        let iface = d.join("5-2:1.0");
        assert_eq!(
            reader::read_bytes(iface.join("bInterfaceClass")).unwrap(),
            b"09"
        );
        assert_eq!(link_text(&iface.join("driver")).file_name().unwrap(), "hub");
        assert!(link_text(&iface.join("driver")).is_relative());
        assert_eq!(
            reader::read_bytes(iface.join("5-2-port1/state")).unwrap(),
            b"not attached"
        );
        assert!(!iface.join("ep_81").exists());
        // Hub port peer link resolves inside the capture.
        let peer = dest.join("bus/usb/devices/usb5/5-0:1.0/usb5-port2/peer");
        assert!(link_text(&peer).is_relative());
        assert_eq!(
            reader::read_bytes(peer.join("state")).unwrap(),
            b"not attached"
        );
        // Root hub serial stripped too.
        assert!(!dest.join("bus/usb/devices/usb5/serial").exists());
        assert_eq!(r.stripped, 2);
        assert_eq!(r.links, 3);
        assert_eq!(r.skipped, 0);
    }

    #[test]
    fn a_usb_interface_is_copied_by_whitelist() {
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        usb_tree(src.path());
        let dest = dest_of(&out);
        capture(src.path(), &dest);
        let mut names: Vec<String> = reader::entries(dest.join("bus/usb/devices/5-2/5-2:1.0"))
            .into_iter()
            .map(|e| e.name)
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "5-2-port1",
                "bInterfaceClass",
                "bInterfaceNumber",
                "bInterfaceProtocol",
                "bInterfaceSubClass",
                "driver"
            ]
        );
    }

    #[test]
    fn a_thunderbolt_peer_loses_its_hostname_and_a_router_keeps_its_name() {
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        let tb = src.path().join("bus/thunderbolt/devices");
        w(&tb.join("0-1"), "generation", b"4");
        w(&tb.join("0-1"), "device_name", b"TB4 Dock");
        w(&tb.join("0-3"), "maxhopid", b"15");
        w(&tb.join("0-3"), "device_name", b"alices-laptop");
        w(&tb.join("0-3"), "vendor_name", b"Linux");
        let dest = dest_of(&out);
        let r = capture(src.path(), &dest);

        let ctb = dest.join("bus/thunderbolt/devices");
        assert!(absent(&ctb.join("0-3/device_name")));
        assert_eq!(
            reader::read_bytes(ctb.join("0-3/vendor_name")).unwrap(),
            b"Linux"
        );
        assert_eq!(
            reader::read_bytes(ctb.join("0-1/device_name")).unwrap(),
            b"TB4 Dock"
        );
        assert_eq!(r.stripped, 1);

        let mut mgr = crate::DeviceManager::with_sysfs(Sysfs::with_root(&dest));
        mgr.refresh();
        let headline = |id: &str| {
            let s = mgr.devices().iter().find(|s| s.id() == id).unwrap();
            s.headline.clone()
        };
        assert_eq!(headline("tb:0-3"), "Thunderbolt peer");
        assert_eq!(headline("tb:0-1"), "TB4 Dock");
    }

    #[test]
    fn strips_power_supply_and_thunderbolt_identifiers() {
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        let bat = src
            .path()
            .join("class/power_supply/ucsi-source-psy-USBC000:001");
        w(&bat, "model_name", b"5B10W51867");
        w(&bat, "serial_number", b"  410");
        w(
            &bat,
            "uevent",
            b"POWER_SUPPLY_NAME=ucsi\nPOWER_SUPPLY_SERIAL_NUMBER=  410\nPOWER_SUPPLY_ONLINE=1\n",
        );
        let tb = src.path().join("bus/thunderbolt/devices/0-0");
        w(&tb, "generation", b"4");
        w(&tb, "unique_id", b"d6010000-0080-7708-2363-c11c3016b01e");
        w(&tb, "key", b"0123456789abcdef");
        let dest = dest_of(&out);
        let r = capture(src.path(), &dest);

        let cbat = dest.join("class/power_supply/ucsi-source-psy-USBC000:001");
        assert!(!cbat.join("serial_number").exists());
        assert_eq!(
            reader::read_bytes(cbat.join("model_name")).unwrap(),
            b"5B10W51867"
        );
        assert_eq!(
            reader::read_bytes(cbat.join("uevent")).unwrap(),
            b"POWER_SUPPLY_NAME=ucsi\nPOWER_SUPPLY_ONLINE=1\n"
        );
        let ctb = dest.join("bus/thunderbolt/devices/0-0");
        assert!(!ctb.join("unique_id").exists());
        assert!(!ctb.join("key").exists());
        assert_eq!(reader::read_bytes(ctb.join("generation")).unwrap(), b"4");
        // serial_number + uevent line + unique_id + key
        assert_eq!(r.stripped, 4);
    }

    #[test]
    fn thunderbolt_usb4_port_connector_survives_a_capture() {
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        let root = src.path();
        w(
            &root.join("class/typec/port0"),
            "data_role",
            b"[host] device",
        );
        let host = root.join("bus/thunderbolt/devices/0-0");
        w(&host, "generation", b"4");
        let p1 = host.join("usb4_port1");
        w(&p1, "link", b"usb4");
        w(&p1, "key", b"never");
        symlink("../../../../../class/typec/port0", p1.join("connector")).unwrap();
        w(&host.join("usb4_port2"), "link", b"none");
        w(&host.join("power"), "control", b"auto");
        let dev = root.join("bus/thunderbolt/devices/0-1");
        w(&dev, "generation", b"3");
        w(&dev, "rx_speed", b"20.0 Gb/s");
        w(&dev, "rx_lanes", b"2");
        let dest = dest_of(&out);
        capture(root, &dest);

        let ch = dest.join("bus/thunderbolt/devices/0-0");
        assert_eq!(
            link_text(&ch.join("usb4_port1/connector")),
            Path::new("../../../../../class/typec/port0")
        );
        assert_eq!(
            reader::read_bytes(ch.join("usb4_port1/link")).unwrap(),
            b"usb4"
        );
        assert!(absent(&ch.join("usb4_port1/key")), "private attrs stripped");
        assert!(absent(&ch.join("usb4_port2/connector")));
        assert!(absent(&ch.join("power")));

        // The replay joins the router to the port like the source does.
        let joined = |root: &Path| {
            let s = Sysfs::with_root(root);
            let (tb, ports) = (s.thunderbolt_routers(), s.typec_ports());
            let t = crate::topology::Topology::build(&[], &ports, &[], &tb);
            ports.iter().find_map(|p| {
                t.router_for_typec(p)
                    .map(|r| (p.port_name.clone(), r.route.clone()))
            })
        };
        let want = Some(("port0".to_string(), "0-1".to_string()));
        assert_eq!(joined(root), want);
        assert_eq!(joined(&dest), want);
    }

    /// The BOS Container ID identifies one unit: its 16 UUID bytes are
    /// zeroed, everything else in the blob is copied byte for byte.
    #[test]
    fn bos_container_id_is_zeroed() {
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        let uuid: Vec<u8> = (0xa0..0xb0).collect();
        // BOS header (25 bytes total, 1 cap) + Container ID cap (20 bytes).
        let mut blob = vec![0x05, 0x0f, 0x19, 0x00, 0x01, 0x14, 0x10, 0x04, 0x00];
        blob.extend_from_slice(&uuid);
        let d = src.path().join("bus/usb/devices/2-1");
        w(&d, "idVendor", b"0bda");
        w(&d, "bos_descriptors", &blob);
        let dest = dest_of(&out);
        let r = capture(src.path(), &dest);

        let copied = reader::read_bytes(dest.join("bus/usb/devices/2-1/bos_descriptors")).unwrap();
        assert_eq!(copied[..9], blob[..9]);
        assert_eq!(copied[9..], [0u8; 16]);
        assert_eq!(r.stripped, 1);
        assert_eq!(r.files, 2);
    }

    /// The UCSI supply, the laptop battery (without its serial) and the AC
    /// adapter are copied; a Bluetooth peripheral's `hid-<MAC>-battery`
    /// (`scope` Device; kernel shape: a class link into
    /// `devices/virtual/misc/uhid/...`) leaves no trace, neither the class
    /// link nor the canonical device directory.
    #[test]
    fn power_supply_copies_ucsi_battery_and_ac_but_not_device_scope() {
        const MAC: &str = "ec:3a:11:22:33:44";
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        let root = src.path();
        let class = root.join("class/power_supply");
        let hid_name = format!("hid-{MAC}-battery");
        let hid = root
            .join("devices/virtual/misc/uhid/0005:046D:B023.0001/power_supply")
            .join(&hid_name);
        w(&hid, "model_name", b"MX Keys");
        w(&hid, "scope", b"Device");
        w(&hid, "type", b"Battery");
        w(&hid, "serial_number", MAC.as_bytes());
        w(
            &hid,
            "uevent",
            format!("POWER_SUPPLY_NAME={hid_name}\nPOWER_SUPPLY_SERIAL_NUMBER={MAC}\n").as_bytes(),
        );
        fs::create_dir_all(&class).unwrap();
        symlink(
            Path::new("../../devices/virtual/misc/uhid/0005:046D:B023.0001/power_supply")
                .join(&hid_name),
            class.join(&hid_name),
        )
        .unwrap();
        let bat = class.join("BAT0");
        w(&bat, "type", b"Battery");
        w(&bat, "capacity", b"80");
        w(&bat, "serial_number", b" 1234");
        w(
            &bat,
            "uevent",
            b"POWER_SUPPLY_NAME=BAT0\nPOWER_SUPPLY_SERIAL_NUMBER= 1234\nPOWER_SUPPLY_CAPACITY=80\n",
        );
        w(&class.join("AC"), "type", b"Mains");
        w(&class.join("AC"), "online", b"1");
        let ucsi = class.join("ucsi-source-psy-USBC000:001");
        w(&ucsi, "online", b"1");

        let dest = dest_of(&out);
        let r = capture(root, &dest);
        let names: Vec<String> = reader::entries(dest.join("class/power_supply"))
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["AC", "BAT0", "ucsi-source-psy-USBC000:001"]);
        assert_eq!(
            reader::read_bytes(dest.join("class/power_supply/ucsi-source-psy-USBC000:001/online"))
                .unwrap(),
            b"1"
        );
        let bat = dest.join("class/power_supply/BAT0");
        assert!(!bat.join("serial_number").exists(), "serial stripped");
        assert_eq!(
            reader::read_bytes(bat.join("uevent")).unwrap(),
            b"POWER_SUPPLY_NAME=BAT0\nPOWER_SUPPLY_CAPACITY=80\n"
        );
        assert_eq!(
            reader::read_bytes(dest.join("class/power_supply/AC/type")).unwrap(),
            b"Mains"
        );
        assert!(!dest.join("devices").exists(), "no uhid device path");
        // AC type + online, BAT0 type + capacity + uevent, UCSI online.
        assert_eq!(r.files, 6);
        assert_eq!(r.links, 0);
        assert_eq!(r.skipped, 0);
        // BAT0 `serial_number` and its uevent serial line.
        assert_eq!(r.stripped, 2);
    }

    #[test]
    fn refuses_non_empty_destination_without_writing() {
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        usb_tree(src.path());
        w(out.path(), "keep", b"mine");
        let err = Sysfs::with_root(src.path())
            .capture_into(out.path())
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        let names: Vec<String> = reader::entries(out.path())
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["keep"]);
        assert_eq!(
            reader::read_bytes(out.path().join("keep")).unwrap(),
            b"mine"
        );

        // A file in place of the directory is refused as well.
        let err = Sysfs::with_root(src.path())
            .capture_into(&out.path().join("keep"))
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    }

    #[test]
    fn accepts_existing_empty_destination() {
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        usb_tree(src.path());
        let r = capture(src.path(), out.path());
        assert!(r.files > 0);
    }

    #[test]
    fn refuses_destination_inside_source_and_missing_source() {
        let src = TmpDir::new("cap-src");
        usb_tree(src.path());
        let err = Sysfs::with_root(src.path())
            .capture_into(&src.path().join("nested"))
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert!(!src.path().join("nested").exists());

        let out = TmpDir::new("cap-out");
        let err = Sysfs::with_root("/no/such/usbeehive/root")
            .capture_into(&dest_of(&out))
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn absolute_links_inside_root_become_relative_outside_are_skipped() {
        let src = TmpDir::new("cap-src");
        let outside = TmpDir::new("cap-outside");
        let out = TmpDir::new("cap-out");
        let devs = src.path().join("bus/usb/devices");
        let port = devs.join("usb1/1-0:1.0/usb1-port1");
        w(&port, "state", b"configured");
        w(&devs.join("usb1"), "idVendor", b"1d6b");
        w(&devs.join("1-1"), "idVendor", b"046d");
        symlink(&port, devs.join("1-1/port")).unwrap();
        w(&devs.join("1-2"), "idVendor", b"046d");
        w(outside.path(), "state", b"configured");
        symlink(outside.path(), devs.join("1-2/port")).unwrap();
        // A relative link that climbs out of the root.
        w(&devs.join("1-3"), "idVendor", b"046d");
        symlink("../../../../../../../../../etc", devs.join("1-3/port")).unwrap();

        let dest = dest_of(&out);
        let r = capture(src.path(), &dest);
        let link = dest.join("bus/usb/devices/1-1/port");
        assert_eq!(link_text(&link), Path::new("../usb1/1-0:1.0/usb1-port1"));
        let resolved = reader::canonicalize(&link).unwrap();
        assert!(resolved.starts_with(reader::canonicalize(&dest).unwrap()));
        assert!(absent(&dest.join("bus/usb/devices/1-2/port")));
        assert!(absent(&dest.join("bus/usb/devices/1-3/port")));
        assert_eq!(r.skipped, 2);
    }

    /// Every symlink under `dir`, without following any.
    fn all_links(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for e in reader::entries(dir) {
            match e.kind {
                EntryKind::Symlink => out.push(e.path),
                EntryKind::Dir => out.extend(all_links(&e.path)),
                EntryKind::File => {}
            }
        }
        out
    }

    /// A chained escape the lexical check alone accepted: `1-2/port` leads
    /// to the root (fine on its own), and `1-1/port -> ../1-2/port/../../..`
    /// climbs three more levels from there, above the capture. A `..` after
    /// a normal component is refused, so no recreated link resolves outside
    /// the destination.
    #[test]
    fn chained_relative_link_cannot_escape_the_capture() {
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        let devs = src.path().join("bus/usb/devices");
        w(&devs.join("1-1"), "idVendor", b"046d");
        w(&devs.join("1-2"), "idVendor", b"046d");
        symlink("../../../..", devs.join("1-2/port")).unwrap();
        symlink("../1-2/port/../../..", devs.join("1-1/port")).unwrap();

        let dest = dest_of(&out);
        let r = capture(src.path(), &dest);
        assert!(absent(&dest.join("bus/usb/devices/1-1/port")));
        assert_eq!(
            link_text(&dest.join("bus/usb/devices/1-2/port")),
            Path::new("../../../..")
        );
        assert_eq!(r.skipped, 1);
        let dest_canon = reader::canonicalize(&dest).unwrap();
        let links = all_links(&dest);
        assert_eq!(links.len(), 1);
        for l in links {
            let resolved = reader::canonicalize(&l).unwrap();
            assert!(resolved.starts_with(&dest_canon), "{}", l.display());
        }
    }

    #[test]
    fn class_entry_escaping_root_is_skipped() {
        let src = TmpDir::new("cap-src");
        let outside = TmpDir::new("cap-outside");
        let out = TmpDir::new("cap-out");
        w(outside.path(), "data_role", b"host");
        let class = src.path().join("class/typec");
        fs::create_dir_all(&class).unwrap();
        symlink(outside.path(), class.join("port9")).unwrap();
        symlink("missing", class.join("port8")).unwrap();
        let dest = dest_of(&out);
        let r = capture(src.path(), &dest);
        assert!(absent(&dest.join("class/typec/port9")));
        assert!(absent(&dest.join("class/typec/port8")));
        assert_eq!(r.skipped, 2);
        assert_eq!(r.files, 0);
    }

    #[test]
    fn typec_and_pd_whitelist() {
        let src = TmpDir::new("cap-src");
        let out = TmpDir::new("cap-out");
        let root = src.path();
        // Kernel-shaped: class entries are relative links into devices/.
        let port = root.join("devices/platform/USBC000:00/typec/port0");
        w(&port, "data_role", b"[host] device");
        w(&port.join("port0.0"), "svid", b"ff01");
        w(&port.join("power"), "control", b"auto");
        let partner = port.join("port0-partner");
        w(&partner, "type", b"hub");
        w(&partner.join("identity"), "id_header", b"0x6c0005ac");
        w(&partner.join("port0-partner.1"), "svid", b"8087");
        w(&partner.join("port0-partner.1/nested"), "x", b"1");
        fs::create_dir_all(partner.join("2-2")).unwrap();
        let pd = partner.join("pd2");
        w(
            &pd.join("source-capabilities/1:fixed_supply"),
            "voltage",
            b"5000mV",
        );
        fs::create_dir_all(pd.join("source-capabilities/power")).unwrap();
        symlink("pd2", partner.join("usb_power_delivery")).unwrap();
        symlink("../../../../../class/typec", partner.join("subsystem")).unwrap();
        let class = root.join("class/typec");
        fs::create_dir_all(&class).unwrap();
        symlink(
            "../../devices/platform/USBC000:00/typec/port0",
            class.join("port0"),
        )
        .unwrap();
        symlink(
            "../../devices/platform/USBC000:00/typec/port0/port0-partner",
            class.join("port0-partner"),
        )
        .unwrap();
        let pdc = root.join("class/usb_power_delivery");
        fs::create_dir_all(&pdc).unwrap();
        symlink(
            "../../devices/platform/USBC000:00/typec/port0/port0-partner/pd2",
            pdc.join("pd2"),
        )
        .unwrap();

        let dest = dest_of(&out);
        let r = capture(root, &dest);
        let cport = dest.join("class/typec/port0");
        assert_eq!(
            reader::read_bytes(cport.join("data_role")).unwrap(),
            b"[host] device"
        );
        assert_eq!(
            reader::read_bytes(cport.join("port0.0/svid")).unwrap(),
            b"ff01"
        );
        assert!(!cport.join("power").exists());
        let canon = reader::canonicalize(&cport).unwrap();
        assert!(canon.to_string_lossy().contains("USBC000:00"));
        let cpartner = dest.join("class/typec/port0-partner");
        assert_eq!(
            reader::read_bytes(cpartner.join("identity/id_header")).unwrap(),
            b"0x6c0005ac"
        );
        assert_eq!(
            reader::read_bytes(cpartner.join("port0-partner.1/svid")).unwrap(),
            b"8087"
        );
        assert!(!cpartner.join("port0-partner.1/nested").exists());
        assert!(cpartner.join("2-2").is_dir());
        assert_eq!(
            link_text(&cpartner.join("usb_power_delivery")),
            Path::new("pd2")
        );
        assert!(absent(&cpartner.join("subsystem")));
        assert_eq!(
            reader::read_bytes(
                cpartner.join("usb_power_delivery/source-capabilities/1:fixed_supply/voltage")
            )
            .unwrap(),
            b"5000mV"
        );
        assert!(dest
            .join("class/usb_power_delivery/pd2/source-capabilities/power")
            .is_dir());
        assert_eq!(r.skipped, 0);
    }

    #[test]
    fn helpers() {
        assert!(is_altmode_child("port0-partner", "port0-partner.12"));
        assert!(!is_altmode_child("port0-partner", "port0-partner."));
        assert!(!is_altmode_child("port0", "port0-partner"));
        assert_eq!(
            relative_between(Path::new("a/b/c"), Path::new("a/x/y")),
            Path::new("../../x/y")
        );
        assert_eq!(
            resolve_lexically(Path::new("a/b"), Path::new("../c")),
            Some(PathBuf::from("a/c"))
        );
        assert_eq!(
            resolve_lexically(Path::new("a"), Path::new("../../c")),
            None
        );
        assert_eq!(
            resolve_lexically(Path::new("a/b"), Path::new("../../.")),
            Some(PathBuf::new())
        );
        assert_eq!(
            resolve_lexically(Path::new("a/b/c"), Path::new("../d/../e")),
            None
        );
        assert_eq!(
            strip_uevent_serial(b"A=1\nPOWER_SUPPLY_SERIAL_NUMBER=x\nB=2"),
            (b"A=1\nB=2".to_vec(), 1)
        );
        assert!(!is_normal_rel(Path::new("")));
        assert!(!is_normal_rel(Path::new("a/../b")));
        assert!(!is_normal_rel(Path::new("/a")));
    }
}
