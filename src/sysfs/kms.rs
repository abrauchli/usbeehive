//! Live display mode over KMS (`drm` feature, DISP-03, D-12).
//!
//! Reads the mode the kernel currently drives on one DRM connector with three
//! read-only mode-setting ioctls on `/dev/dri/cardN`: `GETCONNECTOR` (the
//! connector's encoder), `GETENCODER` (the encoder's CRTC) and `GETCRTC` (the
//! CRTC's mode). None of them needs DRM master or root; the card node is
//! normally readable by the seat user through a logind ACL. When the node
//! cannot be opened the outcome is [`LiveMode::NotPermitted`].
//!
//! Three rules keep the read from disturbing the display stack:
//!
//! - Opening a card node while no compositor holds DRM master (a VT switch,
//!   a text console, a headless box) makes this process master, which would
//!   block the compositor's own `SET_MASTER`. `DROP_MASTER` runs right after
//!   the open and the descriptor closes as soon as the read is done.
//! - A successful `DROP_MASTER` means the open made us master, so no display
//!   server holds the card. If no other process has it open either, our
//!   close is the card's last close, and the kernel's `drm_lastclose`
//!   restores the fbdev console mode (a commit that can flicker or re-light
//!   a blanked console). That case reads [`LiveMode::Unknown`] without the
//!   mode reads, and the card is left alone for [`MASTERLESS_BACKOFF`]: a
//!   console or headless box pays that restore at most once a minute per
//!   card, not on every refresh. Without root nothing can tell beforehand
//!   whether another process holds the card, so the first open cannot be
//!   avoided; holding the card open instead would stop the restore when a
//!   compositor later exits.
//! - `GETCONNECTOR` with a zero mode count asks the kernel to re-probe the
//!   connector when the caller is master (slow, may flicker). It is always
//!   called with a mode count of 1 and a one-mode scratch buffer.
//!
//! The module re-allows `unsafe` for the `libc::ioctl` calls only (the crate
//! denies it elsewhere, as in `watch`). Every struct is the kernel uapi layout
//! from `include/uapi/drm/drm_mode.h`, `#[repr(C)]`, with a compile-time size
//! check, so the kernel never writes past the memory handed to it.

#![allow(unsafe_code)]

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::display::LiveMode;

/// `struct drm_mode_modeinfo` (68 bytes).
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
#[allow(dead_code)] // kernel layout: every field must exist, not all are read
struct DrmModeModeinfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    type_: u32,
    name: [u8; 32],
}

/// `struct drm_mode_get_connector` (80 bytes).
#[repr(C)]
#[derive(Debug, Default)]
#[allow(dead_code)] // kernel layout: every field must exist, not all are read
struct DrmModeGetConnector {
    encoders_ptr: u64,
    modes_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: u32,
    mm_width: u32,
    mm_height: u32,
    subpixel: u32,
    pad: u32,
}

/// `struct drm_mode_get_encoder` (20 bytes).
#[repr(C)]
#[derive(Debug, Default)]
#[allow(dead_code)] // kernel layout: every field must exist, not all are read
struct DrmModeGetEncoder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

/// `struct drm_mode_crtc` (104 bytes).
#[repr(C)]
#[derive(Debug, Default)]
#[allow(dead_code)] // kernel layout: every field must exist, not all are read
struct DrmModeCrtc {
    set_connectors_ptr: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: DrmModeModeinfo,
}

const _: () = assert!(std::mem::size_of::<DrmModeModeinfo>() == 68);
const _: () = assert!(std::mem::size_of::<DrmModeGetConnector>() == 80);
const _: () = assert!(std::mem::size_of::<DrmModeGetEncoder>() == 20);
const _: () = assert!(std::mem::size_of::<DrmModeCrtc>() == 104);

/// `DRM_IOCTL_MODE_GETCONNECTOR`: `DRM_IOWR(0xA7, struct drm_mode_get_connector)`.
const GETCONNECTOR: libc::Ioctl = libc::_IOWR::<DrmModeGetConnector>(b'd' as u32, 0xA7);
/// `DRM_IOCTL_MODE_GETENCODER`: `DRM_IOWR(0xA6, struct drm_mode_get_encoder)`.
const GETENCODER: libc::Ioctl = libc::_IOWR::<DrmModeGetEncoder>(b'd' as u32, 0xA6);
/// `DRM_IOCTL_MODE_GETCRTC`: `DRM_IOWR(0xA1, struct drm_mode_crtc)`.
const GETCRTC: libc::Ioctl = libc::_IOWR::<DrmModeCrtc>(b'd' as u32, 0xA1);
/// `DRM_IOCTL_DROP_MASTER`: `DRM_IO(0x1f)`, no argument.
const DROP_MASTER: libc::Ioctl = libc::_IO(b'd' as u32, 0x1f);

/// `DRM_MODE_FLAG_INTERLACE`.
const FLAG_INTERLACE: u32 = 1 << 4;
/// `DRM_MODE_FLAG_DBLSCAN`.
const FLAG_DBLSCAN: u32 = 1 << 5;

/// `/dev/dri/<card>` for a card name of the form `card` plus ASCII digits;
/// `None` for anything else, so no other name ever reaches `/dev`.
fn card_path(card: &str) -> Option<PathBuf> {
    let digits = card.strip_prefix("card")?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| PathBuf::from("/dev/dri").join(card))
}

/// The outcome of a failed open or ioctl: refused access reads
/// `not_permitted`, anything else `unknown`.
fn errno_status(err: &io::Error) -> LiveMode {
    match err.raw_os_error() {
        Some(libc::EACCES | libc::EPERM) => LiveMode::NotPermitted,
        _ => LiveMode::Unknown,
    }
}

/// The live mode in a `drm_mode_modeinfo`, refresh computed as the kernel's
/// `drm_mode_vrefresh` does, in `f64`: clock (kHz) x 1000 over htotal x
/// vtotal, doubled for interlace, halved for doublescan, divided by vscan
/// above 1. `None` when the clock or a total is zero.
fn live_from_modeinfo(m: &DrmModeModeinfo) -> Option<LiveMode> {
    if m.clock == 0 || m.htotal == 0 || m.vtotal == 0 {
        return None;
    }
    let mut num = f64::from(m.clock) * 1000.0;
    let mut den = f64::from(m.htotal) * f64::from(m.vtotal);
    if m.flags & FLAG_INTERLACE != 0 {
        num *= 2.0;
    }
    if m.flags & FLAG_DBLSCAN != 0 {
        den *= 2.0;
    }
    if m.vscan > 1 {
        den *= f64::from(m.vscan);
    }
    Some(LiveMode::Read {
        width_px: u32::from(m.hdisplay),
        height_px: u32::from(m.vdisplay),
        refresh_hz: num / den,
    })
}

/// The three mode-setting reads, so the chain is testable without a device.
///
/// Each method takes ids only and builds its uapi request itself, so no
/// caller can hand the kernel a pointer or count (WR-04): the memory the
/// kernel may write is owned by the method for the whole call.
trait Kms {
    /// The connector's current encoder id, `0` for none (`GETCONNECTOR`).
    fn connector_encoder(&mut self, connector_id: u32) -> io::Result<u32>;
    /// The encoder's current CRTC id, `0` for none (`GETENCODER`).
    fn encoder_crtc(&mut self, encoder_id: u32) -> io::Result<u32>;
    /// The CRTC's mode, `None` when the CRTC has no valid mode (`GETCRTC`).
    fn crtc_mode(&mut self, crtc_id: u32) -> io::Result<Option<DrmModeModeinfo>>;
}

/// The `GETCONNECTOR` request for `connector_id`: zero encoder and property
/// counts, so the kernel writes no array there, and a mode count of 1 over
/// `scratch`. Never a zero mode count: that asks the kernel to re-probe the
/// connector when the caller is master (slow, may flicker).
fn connector_request(connector_id: u32, scratch: &mut [DrmModeModeinfo; 1]) -> DrmModeGetConnector {
    DrmModeGetConnector {
        connector_id,
        count_modes: 1,
        modes_ptr: scratch.as_mut_ptr() as u64,
        ..Default::default()
    }
}

/// An open card node.
struct Card(File);

impl Card {
    /// `ioctl(fd, request, arg)`; `arg` must point at the struct `request`
    /// encodes.
    ///
    /// # Safety
    ///
    /// `arg` must be a valid, exclusive pointer to a value of the uapi type
    /// whose size `request` encodes, alive for the duration of the call, and
    /// every user pointer inside it must describe live, writable memory of
    /// the count it is paired with.
    unsafe fn ioctl<T>(&self, request: libc::Ioctl, arg: *mut T) -> io::Result<()> {
        // SAFETY: the caller guarantees `arg` points at the struct the
        // request encodes; the fd is open for the lifetime of `self`.
        if unsafe { libc::ioctl(self.0.as_raw_fd(), request, arg) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

impl Kms for Card {
    fn connector_encoder(&mut self, connector_id: u32) -> io::Result<u32> {
        let mut scratch = [DrmModeModeinfo::default()];
        let mut c = connector_request(connector_id, &mut scratch);
        // SAFETY: `c` is a local 80-byte drm_mode_get_connector (size
        // checked above). `connector_request` sets the encoder and property
        // counts to 0, so the kernel writes no array there, and pairs
        // `count_modes` 1 with `modes_ptr` at `scratch`, a local one-element
        // DrmModeModeinfo (68 bytes). Both outlive the call.
        unsafe { self.ioctl(GETCONNECTOR, &mut c) }?;
        Ok(c.encoder_id)
    }

    fn encoder_crtc(&mut self, encoder_id: u32) -> io::Result<u32> {
        let mut e = DrmModeGetEncoder {
            encoder_id,
            ..Default::default()
        };
        // SAFETY: `e` is a local 20-byte drm_mode_get_encoder (size checked
        // above) that outlives the call; it holds no pointers.
        unsafe { self.ioctl(GETENCODER, &mut e) }?;
        Ok(e.crtc_id)
    }

    fn crtc_mode(&mut self, crtc_id: u32) -> io::Result<Option<DrmModeModeinfo>> {
        let mut c = DrmModeCrtc {
            crtc_id,
            ..Default::default()
        };
        // SAFETY: `c` is a local 104-byte drm_mode_crtc (size checked above)
        // that outlives the call. GETCRTC only reads `crtc_id` and writes the
        // fixed fields; it never follows `set_connectors_ptr` (null here;
        // that is SETCRTC's input).
        unsafe { self.ioctl(GETCRTC, &mut c) }?;
        Ok((c.mode_valid != 0).then_some(c.mode))
    }
}

/// Connector, then its encoder, then its CRTC. No encoder, no CRTC or an
/// inactive CRTC reads `not_driven`.
fn read(k: &mut impl Kms, connector_id: u32) -> LiveMode {
    let encoder_id = match k.connector_encoder(connector_id) {
        Ok(0) => return LiveMode::NotDriven,
        Ok(id) => id,
        Err(e) => return errno_status(&e),
    };
    let crtc_id = match k.encoder_crtc(encoder_id) {
        Ok(0) => return LiveMode::NotDriven,
        Ok(id) => id,
        Err(e) => return errno_status(&e),
    };
    match k.crtc_mode(crtc_id) {
        Ok(Some(mode)) => live_from_modeinfo(&mode).unwrap_or(LiveMode::Unknown),
        Ok(None) => LiveMode::NotDriven,
        Err(e) => errno_status(&e),
    }
}

/// How long a card found without a DRM master is left alone: no open, so no
/// last-close console restore (module doc), and the live mode reads
/// [`LiveMode::Unknown`].
const MASTERLESS_BACKOFF: Duration = Duration::from_secs(60);

/// Cards whose open made this process DRM master, and when.
struct Masterless(Vec<(String, Instant)>);

impl Masterless {
    /// `card` was found without a master less than [`MASTERLESS_BACKOFF`]
    /// before `now`.
    fn recent(&self, card: &str, now: Instant) -> bool {
        self.0
            .iter()
            .any(|(c, at)| c == card && now.saturating_duration_since(*at) < MASTERLESS_BACKOFF)
    }

    /// Record that `card` had no master at `now`.
    fn note(&mut self, card: &str, now: Instant) {
        self.0.retain(|(c, _)| c != card);
        self.0.push((card.to_string(), now));
    }
}

/// Process-wide: the card's master state is the machine's, not a manager's.
static MASTERLESS: Mutex<Masterless> = Mutex::new(Masterless(Vec::new()));

fn masterless() -> std::sync::MutexGuard<'static, Masterless> {
    MASTERLESS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The read on an open card: when the open made us master (no display
/// server holds the card) it reads `unknown` without the mode reads.
fn read_opened(k: &mut impl Kms, became_master: bool, connector_id: u32) -> LiveMode {
    if became_master {
        return LiveMode::Unknown;
    }
    read(k, connector_id)
}

/// The live mode of connector `connector_id` on `/dev/dri/<card>`.
///
/// `card` must be `card` plus digits (the connector name's prefix); any other
/// name reads `unknown` without touching `/dev`. Opened with the caller's
/// rights only; refusal reads `not_permitted`. DRM master, if the open
/// granted it, is dropped at once, the read is skipped (`unknown`) and the
/// card is not opened again for [`MASTERLESS_BACKOFF`]; the node closes on
/// return.
pub(crate) fn read_live(card: &str, connector_id: u32) -> LiveMode {
    let Some(path) = card_path(card) else {
        return LiveMode::Unknown;
    };
    if masterless().recent(card, Instant::now()) {
        return LiveMode::Unknown;
    }
    let file = match OpenOptions::new().read(true).write(true).open(&path) {
        Ok(f) => f,
        Err(e) => return errno_status(&e),
    };
    let mut fd = Card(file);
    // SAFETY: DROP_MASTER takes no argument (a null pointer is passed and
    // never read). It succeeds only when the open made us master; under a
    // compositor it fails (EINVAL, or EACCES without CAP_SYS_ADMIN).
    let became_master = unsafe { fd.ioctl(DROP_MASTER, std::ptr::null_mut::<u8>()) }.is_ok();
    if became_master {
        masterless().note(card, Instant::now());
    }
    read_opened(&mut fd, became_master, connector_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struct_sizes_match_the_uapi() {
        assert_eq!(std::mem::size_of::<DrmModeModeinfo>(), 68);
        assert_eq!(std::mem::size_of::<DrmModeGetConnector>(), 80);
        assert_eq!(std::mem::size_of::<DrmModeGetEncoder>(), 20);
        assert_eq!(std::mem::size_of::<DrmModeCrtc>(), 104);
    }

    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    #[test]
    fn request_numbers_match_the_kernel() {
        assert_eq!(GETCONNECTOR as u32, 0xc050_64a7);
        assert_eq!(GETENCODER as u32, 0xc014_64a6);
        assert_eq!(GETCRTC as u32, 0xc068_64a1);
        assert_eq!(DROP_MASTER as u32, 0x641f);
    }

    fn mode(clock: u32, w: u16, h: u16, htotal: u16, vtotal: u16) -> DrmModeModeinfo {
        DrmModeModeinfo {
            clock,
            hdisplay: w,
            vdisplay: h,
            htotal,
            vtotal,
            ..Default::default()
        }
    }

    fn refresh(m: &DrmModeModeinfo) -> f64 {
        match live_from_modeinfo(m) {
            Some(LiveMode::Read { refresh_hz, .. }) => refresh_hz,
            other => panic!("not read: {other:?}"),
        }
    }

    #[test]
    fn refresh_follows_drm_mode_vrefresh() {
        let m = mode(543_500, 3440, 1440, 3600, 1510);
        match live_from_modeinfo(&m) {
            Some(LiveMode::Read {
                width_px,
                height_px,
                refresh_hz,
            }) => {
                assert_eq!((width_px, height_px), (3440, 1440));
                assert!((refresh_hz - 99.98).abs() < 0.01, "{refresh_hz}");
            }
            other => panic!("{other:?}"),
        }
        let base = refresh(&mode(148_500, 1920, 1080, 2200, 1125));
        assert!((base - 60.0).abs() < 1e-9);

        let mut m = mode(148_500, 1920, 1080, 2200, 1125);
        m.flags = FLAG_INTERLACE;
        assert!((refresh(&m) - 120.0).abs() < 1e-9);
        m.flags = FLAG_DBLSCAN;
        assert!((refresh(&m) - 30.0).abs() < 1e-9);
        m.flags = 0;
        m.vscan = 1;
        assert!((refresh(&m) - 60.0).abs() < 1e-9);
        m.vscan = 3;
        assert!((refresh(&m) - 20.0).abs() < 1e-9);
    }

    #[test]
    fn zero_clock_or_totals_read_nothing() {
        assert_eq!(live_from_modeinfo(&mode(0, 1920, 1080, 2200, 1125)), None);
        assert_eq!(
            live_from_modeinfo(&mode(148_500, 1920, 1080, 0, 1125)),
            None
        );
        assert_eq!(
            live_from_modeinfo(&mode(148_500, 1920, 1080, 2200, 0)),
            None
        );
    }

    #[test]
    fn only_card_names_reach_dev() {
        assert_eq!(card_path("card1"), Some(PathBuf::from("/dev/dri/card1")));
        assert_eq!(card_path("card12"), Some(PathBuf::from("/dev/dri/card12")));
        for bad in [
            "",
            "card",
            "renderD128",
            "card1/../../etc/passwd",
            "card-1",
            "card1 ",
            "../card1",
            "card1x",
            "card٣",
        ] {
            assert_eq!(card_path(bad), None, "{bad:?}");
            assert_eq!(read_live(bad, 1), LiveMode::Unknown, "{bad:?}");
        }
    }

    #[test]
    fn errno_maps_to_status() {
        for (errno, status) in [
            (libc::EACCES, LiveMode::NotPermitted),
            (libc::EPERM, LiveMode::NotPermitted),
            (libc::ENOENT, LiveMode::Unknown),
            (libc::EINVAL, LiveMode::Unknown),
            (libc::ENODEV, LiveMode::Unknown),
        ] {
            assert_eq!(errno_status(&io::Error::from_raw_os_error(errno)), status);
        }
        assert_eq!(
            errno_status(&io::Error::other("no errno")),
            LiveMode::Unknown
        );
    }

    /// A fake card: ids the chain returns, or an errno at one step.
    #[derive(Default)]
    struct Fake {
        encoder_id: u32,
        crtc_id: u32,
        mode_valid: u32,
        mode: DrmModeModeinfo,
        fail_at: Option<(u8, i32)>,
    }

    impl Fake {
        fn fail(&self, step: u8) -> io::Result<()> {
            match self.fail_at {
                Some((s, errno)) if s == step => Err(io::Error::from_raw_os_error(errno)),
                _ => Ok(()),
            }
        }
    }

    impl Kms for Fake {
        fn connector_encoder(&mut self, _connector_id: u32) -> io::Result<u32> {
            self.fail(0)?;
            Ok(self.encoder_id)
        }
        fn encoder_crtc(&mut self, _encoder_id: u32) -> io::Result<u32> {
            self.fail(1)?;
            Ok(self.crtc_id)
        }
        fn crtc_mode(&mut self, _crtc_id: u32) -> io::Result<Option<DrmModeModeinfo>> {
            self.fail(2)?;
            Ok((self.mode_valid != 0).then_some(self.mode))
        }
    }

    fn driven() -> Fake {
        Fake {
            encoder_id: 7,
            crtc_id: 9,
            mode_valid: 1,
            mode: mode(543_500, 3440, 1440, 3600, 1510),
            ..Default::default()
        }
    }

    #[test]
    fn chain_reads_the_crtc_mode() {
        let mut k = driven();
        assert!(matches!(
            read(&mut k, 129),
            LiveMode::Read {
                width_px: 3440,
                height_px: 1440,
                ..
            }
        ));
    }

    #[test]
    fn became_master_skips_the_reads() {
        // A fake that would answer not_permitted if any read ran.
        let mut k = Fake {
            fail_at: Some((0, libc::EACCES)),
            ..driven()
        };
        assert_eq!(read_opened(&mut k, true, 129), LiveMode::Unknown);
        assert_eq!(read_opened(&mut k, false, 129), LiveMode::NotPermitted);
        assert!(matches!(
            read_opened(&mut driven(), false, 129),
            LiveMode::Read { .. }
        ));
    }

    #[test]
    fn masterless_cards_back_off_per_card() {
        let t0 = Instant::now();
        let mut m = Masterless(Vec::new());
        assert!(!m.recent("card0", t0));
        m.note("card0", t0);
        assert!(m.recent("card0", t0));
        assert!(m.recent("card0", t0 + MASTERLESS_BACKOFF - Duration::from_secs(1)));
        assert!(!m.recent("card0", t0 + MASTERLESS_BACKOFF));
        assert!(!m.recent("card1", t0));
        // A later note replaces the earlier one.
        m.note("card0", t0 + MASTERLESS_BACKOFF);
        assert_eq!(m.0.len(), 1);
        assert!(m.recent("card0", t0 + MASTERLESS_BACKOFF));
    }

    #[test]
    fn connector_request_owns_its_buffer() {
        let mut scratch = [DrmModeModeinfo::default()];
        let c = connector_request(129, &mut scratch);
        assert_eq!(c.connector_id, 129);
        assert_eq!(c.count_modes, 1, "never a zero mode count");
        assert_eq!(c.modes_ptr, scratch.as_ptr() as u64);
        assert_eq!((c.count_encoders, c.encoders_ptr), (0, 0));
        assert_eq!((c.count_props, c.props_ptr, c.prop_values_ptr), (0, 0, 0));
    }

    #[test]
    fn chain_reads_not_driven() {
        let mut k = Fake {
            encoder_id: 0,
            ..driven()
        };
        assert_eq!(read(&mut k, 129), LiveMode::NotDriven);
        let mut k = Fake {
            crtc_id: 0,
            ..driven()
        };
        assert_eq!(read(&mut k, 129), LiveMode::NotDriven);
        let mut k = Fake {
            mode_valid: 0,
            ..driven()
        };
        assert_eq!(read(&mut k, 129), LiveMode::NotDriven);
        // A valid CRTC with an unusable mode is not a read.
        let mut k = Fake {
            mode: DrmModeModeinfo::default(),
            ..driven()
        };
        assert_eq!(read(&mut k, 129), LiveMode::Unknown);
    }

    #[test]
    fn chain_maps_errno_at_every_step() {
        for step in 0..3 {
            for (errno, status) in [
                (libc::EACCES, LiveMode::NotPermitted),
                (libc::EPERM, LiveMode::NotPermitted),
                (libc::ENOENT, LiveMode::Unknown),
            ] {
                let mut k = Fake {
                    fail_at: Some((step, errno)),
                    ..driven()
                };
                assert_eq!(read(&mut k, 129), status, "step {step} errno {errno}");
            }
        }
    }
}
