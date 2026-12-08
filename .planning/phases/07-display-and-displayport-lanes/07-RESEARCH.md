# Phase 7: Display and DisplayPort lanes - Research

**Researched:** 2026-12-07
**Domain:** Linux DRM/KMS (sysfs + read-only ioctls), USB Type-C DisplayPort alt mode sysfs, EDID parsing (port of WhatCable's Swift parsers), usbeehive model/verdict/Devices6 seams
**Confidence:** HIGH for kernel facts, ioctl layouts, upstream port scope and repo seams (all read or probed this session); MEDIUM for verdict thresholds and the top-mode rule (judgment calls, two of them conflict with CONTEXT, see Open Questions)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Lane count (LINK-09)
- **D-01:** `TypeCAltMode` gains `dp_pin_assignment: Option<String>` (the bracketed pin from `<altmode>/displayport/pin_assignment`, read via `reader::read_bracketed`) and `dp_configuration: Option<String>`; read only for SVID 0xFF01. (inferred: additive field, literals in tests are fixed in the same commit)
- **D-02:** Lanes derive only from an ACTIVE DP altmode: pin C or E = 4, D = 2; A, B (deprecated) and F (reserved) = no lane count. Advertised-only or no bracketed pin = no `typec.dp_lanes`. Properties `typec.dp_lanes`-style keys: summary property `transport.dp_lanes` (u32 text) and `transport.dp_pin_assignment` (lowercase token); Devices6 `typec.dp_lanes` (`u`) and `typec.dp_pin_assignment` (`s`, table 4.40).

#### EDID parsers (DISP-01)
- **D-03:** Port from upstream whatcable (`EDIDBaseBlockParser`, `EDIDCTAParser`, `EDIDDisplayIDParser` plus its timing decoders, `EDIDTimingFormulas`, `EDIDEstablishedTimings`, `EDIDBlockWalker`, timing tables) into `src/edid/` as pure, always-compiled modules (no feature gate). Each ported file keeps an attribution header (WhatCable, MIT; edid-decode, MIT, v4l-utils) and `THIRD_PARTY_NOTICES.md` gets the edid-decode entry copied in form from upstream's. `EDIDVTBParser`, pixel-encoding and the macOS IOKit-specific files are not ported. (inferred: ROADMAP note left the port scope open; research-confirmed minimum for "top mode" and "name")
- **D-04:** Parsers never panic: every index goes through checked slicing, short/truncated/over-long input returns a best-effort `EdidInfo` or an error value, bad checksum is a recorded flag not a failure. Fuzz-style tests: every prefix length of the real fixtures, random bytes, 0xFF fill, oversized extension counts.
- **D-05:** "Top mode" = highest pixel count, ties broken by refresh, across base-block detailed timings, CTA detailed timings and VICs, DisplayID timings. Estabished/standard timings count too. Exposed as `max_width_px`, `max_height_px`, `max_refresh_hz`.
- **D-06:** EDID serial number and the descriptor serial string are parsed to nothing the model stores or prints (T-02-02). Test fixtures are real EDIDs from this host's `/sys/class/drm/*/edid` with serial bytes (ID serial 12..16 and any 0xFF descriptor) zeroed and checksum fixed.

#### DRM reader and entries (DISP-02)
- **D-07:** `src/sysfs/drm.rs` reads `/sys/class/drm/card*-*` (skip entries without `-`; skip `Writer`/render nodes): `status`, `enabled`, raw `edid`, `connector_id`, `modes`. Only `status == connected` connectors become `display` entries (category `display`, id `drm:<connector name>` e.g. `drm:card1-DP-1`). Internal panels (`eDP`, `LVDS`, `DSI`) are excluded: "external monitors" per U-04.
- **D-08:** `Category::Display` is added. Devices5 is frozen: the Devices5 list/get/signals filter out `Display` entries so its output and `tests/dbus_interface.rs` are unchanged. CLI tree lists display entries after USB; `--list`, `--json` include them.
- **D-09:** `Snapshot` gets `displays: Vec<DrmConnector>` (raw), filled by the manager from the sysfs handle, and `build_summaries` stays unchanged: display summaries are appended by a new `display::summaries(...)` call in the manager so other phases' edits to `build_summaries` do not collide. (inferred)
- **D-10:** Join to Type-C (`topology.via`): a display joins a Type-C port only when unambiguous: the connector is `DP` type, and exactly one port has DP altmode active and exactly one connected non-eDP DP connector exists; or sysfs gives a direct link. Otherwise no `via`. Kept in a separate `Topology` section from Phase 5's TB tree. (inferred; research should look for a kernel sysfs link first)
- **D-11:** `DAEMON_SUBSYSTEMS` gains `drm` (one entry).

#### Verdict (DISP-03)
- **D-12:** `drm` Cargo feature (off by default, implied by none) = `dep:libc` plus `sysfs`. The live mode is read with raw KMS ioctls (`GETCONNECTOR`, `GETENCODER`, `GETCRTC`) on `/dev/dri/cardN` opened read/write; no new crate (MSRV 1.85 risk). Unsafe is allowed locally in that one module, as in `watch`. A refused open gives `not_permitted`, no CRTC gives `not_driven`, success `read`, feature absent `feature_disabled` (table 4.35). Under `--sysfs-root` (non-`/sys` root) the live read is never attempted. (inferred)
- **D-13:** Verdict logic: no EDID top mode or live mode not `read` -> `unknown_mode` (info). Live mode >= top mode (pixels, refresh within 1 Hz) -> `fine` (not published, as the other families' Fine). Live below top mode -> `adapter_limit` (culprit `adapter`) only when the DP alt-mode lane count is known to be 2 AND the top mode's uncompressed 8 bpc bandwidth exceeds 2 lanes at HBR3; otherwise `below_monitor_maximum` (culprit `unknown`). Wording hedged ("may", "reads"), never "cable". Link rate and DSC never read; `unknown` facts omitted. (inferred thresholds)
- **D-14:** Verdict is derived on demand from typed fields on `DeviceSummary` (a new `display: Option<DisplayInfo>` typed field), like the other families; one `PRODUCERS` line and `verdict:display` + `display` in `FEATURES`.

#### Output
- **D-15:** CLI text shows monitor name, connector, top mode, live mode (when read) and lane count on the Type-C port line, with `output.rs` labels one per property. Goldens regenerate only for new fixture scenarios plus intended diffs.
- **D-16:** Devices6 `display` section per spec rows 1089-1099 (`display.connector`, `connector_type`, `pnp_id`, `edid_version`, `max_*`, `live_*`, `live_mode_status`); product name from the EDID monitor-name descriptor in `identity.product` (untrusted text).

### Claude's Discretion
Internal struct names, test layout, error type of the parsers, exact bandwidth formula constants.

### Deferred Ideas (OUT OF SCOPE)
- Capturing EDIDs in `--capture-sysfs` (needs serial scrubbing inside the EDID); until then replay fixtures are hand-built.
- DP link rate and DSC (debugfs/DPCD, root).
- VTB/pixel-encoding EDID extras.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| LINK-09 | DisplayPort lane count from `displayport/{configuration,pin_assignment}` (bracketed pin is current: C/E = 4 lanes, D = 2) | Kernel ABI + `displayport.c` show functions (section "Kernel facts: DP alt mode sysfs"); the `displayport/` group lives on the PARTNER altmode dir, so `read_altmodes` already visits it; capture whitelist gap; pitfall "pin bracketed before configuration" |
| DISP-01 | Pure `src/edid/` parsers (base block, CTA, DisplayID, timing formulas, established timings), attribution headers, no-panic, THIRD_PARTY_NOTICES entry | Upstream port map with sizes and dependency graph; generated-table plan (88 DMT rows, 154 VIC rows); Swift-to-Rust porting pitfalls; real host EDID decoded with expected name/top mode; zeroed fixture hex |
| DISP-02 | `sysfs/drm.rs` reads `/sys/class/drm/card*-*/edid` and connector facts | Host sysfs layout listing, `drm_sysfs.c` attribute list, connector name/type table, `typec_connector` symlink (direct join) |
| DISP-03 | Display verdicts (fine, below monitor maximum, adapter limit, unknown mode) from EDID top mode vs live KMS mode (`drm` feature, no root); else unknown mode; never blame the cable; link rate/DSC unknown | ioctl numbers/struct sizes verified by a live non-root probe on this host; DRM-master-on-open hazard; verdict wording; bandwidth constants; replay-status token gap |
</phase_requirements>

## Project Constraints (from AGENTS.md)

The repo uses `AGENTS.md` (no project `CLAUDE.md`). Directives the plans must honor:

- Rust 2021, **MSRV 1.85**; `#![warn(missing_docs)]`, `#![deny(unsafe_code)]` crate-wide; unsafe only re-allowed locally (as `watch`). `resolver = "3"`; check every `Cargo.lock` change with `cargo +1.85 build --locked --all-features`.
- **All sysfs reads go through `crate::sysfs::reader`**; never raw `std::fs` on `/sys` outside it. Missing paths return `None`/empty, never panic.
- Files derived from Swift keep the attribution header (WhatCable / Zetaphor lineage).
- Prefer `Option`/`Result`, iterator chains; `serde` derive for anything that can reach `--json`.
- Golden rule: any change to CLI text, CLI JSON or the model lands as a reviewed golden diff **in the same commit**; new scenario = one `#[test]` fn with a doc comment naming the real-world case + name in `SCENARIOS`.
- Devices6 recipe: section = one `src/dbus/v6/<section>.rs` + one `SECTION_BUILDERS` line + one `FEATURES` name; verdict family = one producer fn + one `PRODUCERS` line + `verdict:<family>` in `FEATURES`; enums map through explicit `match` to spec tokens; empty/absent fact = no key; unmapped = `unknown`.
- New uevent subsystem = one `DAEMON_SUBSYSTEMS` entry.
- **Devices5 frozen:** never add to `DEVICES5_PROPERTY_KEYS`, never edit `tests/dbus_interface.rs` or any Devices5 doc comment (they render into pinned introspection XML).
- Release gate (run per plan at the end): `cargo fmt --all --check`; `cargo clippy --all-targets -- -D warnings`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test`; `cargo test --no-default-features`; `cargo test --no-default-features --features dbus`; `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` (and `--all-features`); `cargo +1.85 build --locked --all-features`. Run `scripts/dbus-smoke.sh` after any `src/dbus/` or daemon change.
- Global user rules: conventional commits, path-scoped `git commit -- <paths>`, US spelling, no human-pace estimates.

## Summary

Everything this phase needs is readable without root on a current kernel, and the kernel even offers a **direct DRM-to-Type-C join**: `drm_sysfs.c` creates a `typec_connector` symlink in the connector's sysfs dir (and `drm_connector` in the Type-C port dir) whenever firmware (ACPI `_PLD` / DT) describes the pairing. That link is still in mainline (7.4-rc6) and must be the first join rule; the D-10 heuristic is the fallback. DP alt mode lanes come from `displayport/pin_assignment` on the **partner** altmode directory (`port0-partner/port0-partner.N/displayport/`), which `read_altmodes` already iterates; the bracket can appear before the mode is configured, so the configuration bracket must also be checked.

The live-mode read works as a non-master seat user: a Python probe on this host (user `blk` with the `video` ACL on `/dev/dri/card1`, gnome-shell holding DRM master) ran `GETCONNECTOR` on the real HDMI monitor and got `connection 1`, `count_modes 32`, `encoder_id 0` (the monitor is in DPMS Off, so `not_driven`), both with `O_RDWR` and `O_RDONLY`; the render node is refused (EACCES). Struct sizes are 68 (modeinfo), 64 (card_res), 104 (crtc), 20 (encoder), 80 (connector); request numbers `0xc04064a0`, `0xc06864a1`, `0xc01464a6`, `0xc05064a7`. Two kernel hazards shape the code: opening a primary node **when no DRM master exists makes the opener master** (drop it immediately), and `count_modes == 0` asks for a forced probe (always pass 1 with a scratch buffer).

The upstream EDID port is ~2,750 Swift lines (incl. 329 lines of generated tables, 88 DMT + 154 VIC rows) with a tight dependency graph: the base block needs the formulas (GTF/CVT) and DMT table; CTA needs the VIC table and three DisplayID decoders; DisplayID needs CTA's data-block walker. Nothing smaller is faithful. The real monitor on this host (Samsung `LS34A650U`, a 3440x1440 ultrawide) exposes a serious issue with D-05: by pixel count, and also by upstream's pixel-rate chain, its top mode is **CTA VIC 97, 3840x2160 @ 60 Hz** (a scaler-accepted input), not its native **3440x1440 @ 99.98 Hz** (CTA DTD). A verdict built on D-05 would call a user running native 3440x1440@100 "below the monitor's maximum". The research recommends a native-picture-first rule (see Open Question 1).

**Primary recommendation:** Build in four layers: pure `src/edid/` (faithful port, slices + `get()`), pure `src/display.rs` (`DrmConnector` raw type, `DisplayInfo`, join, top-mode/verdict logic, tokens), `src/sysfs/drm.rs` (reader), and `#[cfg(feature = "drm")] src/sysfs/kms.rs` (the only `unsafe`, using `libc::_IOWR`); join via `typec_connector` first, heuristic second; keep every new serde field `skip_serializing_if` and filter `drm:` entries out of every Devices5 surface.

## Architectural Responsibility Map

usbeehive is a library + CLI + session daemon, so the tiers are its layers, not web tiers.

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| EDID decode (name, PnP, version, modes, top mode) | Pure decoders (`src/edid/`, always compiled) | — | D-03; testable under `--no-default-features`; untrusted monitor bytes stay in a no-panic pure layer |
| DP lane count from pin assignment | Pure model (`src/typec.rs` helper) | sysfs reader (`src/sysfs/typec.rs` reads the attrs) | One derivation shared by summary, Devices6 `typec` section and the display verdict |
| DRM connector enumeration (status, edid bytes, connector_id, typec link) | sysfs backend (`src/sysfs/drm.rs`) | — | AGENTS rule: all `/sys` reads through `reader` |
| Live mode (KMS) | `drm` feature module (`src/sysfs/kms.rs`, local `unsafe`) | manager decides whether to call it (`/sys` root only) | Only code touching `/dev/dri`; skipped on replay roots |
| Display-to-Type-C join, lane copy | Pure display module (`display::summaries`) | — | Needs only raw `DrmConnector` + `TypeCPort` lists; keeps `build_summaries` untouched (D-09) |
| Display verdict | `src/verdict.rs` producer | `src/display.rs` comparison helpers | D-14 recipe: derived on demand from `DeviceSummary::display` |
| Devices6 `display` section, `typec.dp_*` keys, `topology.via` | `src/dbus/v6/display.rs`, `v6/typec.rs`, `v6/topology.rs` | — | Section recipe |
| Devices5 invisibility of displays | `src/dbus/v5.rs` + `src/dbus/emit.rs::plan_v5` | — | Frozen interface (D-08) |
| English text | `src/output.rs` (CLI binary) | — | "Summary carries machine keys, output.rs owns English" |

## Standard Stack

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| `std` (`fs`, `os::fd::AsRawFd`) | Rust 1.85+ | Open `/dev/dri/cardN`, read sysfs via `reader` | No crate needed; `OpenOptions` gives the fd without unsafe |
| `libc` (already a dependency, optional) | lock: 0.2.186; **raise the floor to `0.2.172`** | `libc::ioctl`, `libc::_IOWR::<T>()` (arch-correct ioctl encoding) | `_IOWR` was exported for Linux in 0.2.172 [VERIFIED: libc-0.2.186 CHANGELOG.md line 489, "Linux: Add `_IO`, `_IOW`, `_IOR`, `_IOWR` to the exported API (#4325)", inside the 0.2.172 section]; libc's `rust-version = "1.65"` [VERIFIED: libc-0.2.186 Cargo.toml line 14] |
| `serde` (existing) | 1 | `Serialize` for `DisplayInfo`, `EdidInfo` subsets | Existing convention |

### Supporting
None. No new crate is added (D-12). Fuzz-style tests use an in-test xorshift PRNG, not `proptest`/`arbitrary`.

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| `libc::_IOWR::<T>(b'd' as u32, nr)` | Hand-rolled `(3<<30)|(size<<16)|('d'<<8)|nr` | Hand-rolled numbers are **wrong on powerpc, mips, sparc** (3-bit dir field, 13-bit size, READ=2/WRITE=4) [VERIFIED: libc-0.2.186 src/unix/linux_like/mod.rs:1656-1680]; use libc's helper |
| `drm`/`drm-rs` crate | — | Locked out by D-12 (MSRV and lock-drift risk) |
| `edid-rs`/`edid` crates | — | Locked out by D-03 (port upstream); also none port DisplayID/CTA VIC tables faithfully [ASSUMED] |

**Installation:** none. `Cargo.toml` change only:

```toml
libc = { version = "0.2.172", optional = true }
# `drm` reads the live KMS mode for the display verdict (raw ioctls on
# /dev/dri/cardN, no root). Off by default.
drm = ["dep:libc", "sysfs"]
```

## Package Legitimacy Audit

No external package is installed or added by this phase. `libc` is already in `Cargo.toml`/`Cargo.lock` (0.2.186); only its version floor rises within the same major.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| libc (existing) | crates.io | — | — | github.com/rust-lang/libc | not re-audited (already locked) | Approved (existing dependency) |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Architecture Patterns

### System Architecture Diagram

```
                       DeviceManager::refresh()  (CLI one-shot, --watch, usbeehived uevent incl. "drm")
                                     |
     +-------------------+-----------+-------------+------------------------------+
     |                   |                         |                              |
 sysfs.usb/typec/pd/tb   sysfs.typec_ports()        sysfs.drm_connectors()         |
 (unchanged)             + displayport/{pin_assign,   /sys/class/drm/cardN-<TYPE>-<n>/
                           configuration[,hpd]}       status, enabled, connector_id,
     |                   on partner altmode dirs      edid (bytes), typec_connector -> link
     |                         |                         |
     |                         |              is root == /sys AND feature "drm"?
     |                         |                 yes -> kms::read_live(card, connector_id)
     |                         |                        open /dev/dri/cardN -> DROP_MASTER
     |                         |                        GETCONNECTOR -> GETENCODER -> GETCRTC
     |                         |                        -> Read{w,h,Hz} | NotDriven | NotPermitted
     |                         |                 no  -> FeatureDisabled | NotLive(replay)
     v                         v                         v
 build_summaries(...)   (typec summaries gain      Snapshot.displays: Vec<DrmConnector>
 (unchanged signature)   transport.dp_lanes)                 |
     |                                                       v
     |                               display::summaries(&displays, &typec_ports)
     |                                 - edid::parse(bytes) -> EdidInfo (never panics)
     |                                 - join: typec_connector link  >  D-10 heuristic  >  none
     |                                 - copy dp_lanes from the joined port
     |                                 -> DeviceSummary{category: Display, display: Some(DisplayInfo)}
     v                                                       |
 Snapshot.summaries = typec + usb + display  <---------------+
     |
     +--> verdict.rs PRODUCERS: display(s) -> fine | below_monitor_maximum | adapter_limit | unknown_mode
     |
     +--> CLI: output.rs (tree: displays after USB; --list; --json "display" object)
     +--> Devices6: identity (product = monitor name), topology.via, display section, typec.dp_*, verdicts
     +--> Devices5: entries/count/SnapshotJson/signals FILTER OUT drm:* (frozen)
```

### Recommended Project Structure

```
src/
├── edid/                     # pure, always compiled (D-03), attribution header in every file
│   ├── mod.rs                # EdidInfo, parse(), pnp_id, version, top mode, re-exports
│   ├── mode.rs               # EdidMode + Source (EDIDMode.swift)
│   ├── base_block.rs         # EDIDBaseBlockParser.swift
│   ├── cta.rs                # EDIDCTAParser.swift
│   ├── displayid.rs          # EDIDDisplayIDParser.swift
│   ├── displayid_timing.rs   # EDIDDisplayIDTimingDecoders.swift
│   ├── established.rs        # EDIDEstablishedTimings.swift
│   ├── formulas.rs           # EDIDTimingFormulas.swift (GTF/CVT, edid-decode port)
│   ├── tables.rs             # DMT (88) + VIC (154) const slices + lookups (generated + Lookup)
│   └── walker.rs             # EDIDBlockWalker.swift (VTB case -> unknown block)
├── display.rs                # pure: DrmConnector, LiveMode, DisplayInfo, tokens, join, compare, summaries()
├── sysfs/drm.rs              # cfg(sysfs): Sysfs::drm_connectors()
├── sysfs/kms.rs              # cfg(feature = "drm"): #![allow(unsafe_code)], read_live()
└── dbus/v6/display.rs        # cfg(dbus): `display` section builder
THIRD_PARTY_NOTICES.md        # new: edid-decode entry + VESA/CTA tables note
tests/fixtures/edid/samsung-ls34a650u.bin   # zeroed-serial real EDID (or a hex const)
```

### Pattern 1: Faithful port with Rust slices
**What:** Port the Swift parsers function-for-function, but every Swift `ArraySlice` becomes a Rust `&[u8]` **re-based to 0**, and every index is `bytes.get(i)` / `bytes.get(a..b)` returning `Option`.
**When to use:** every file in `src/edid/`.
**Example:**
```rust
// Port of EDIDBaseBlockParser.detailedTiming (WhatCable, MIT; layout from
// edid-decode parse-base-block.cpp f341ed8e, MIT).
pub(crate) fn detailed_timing(d: &[u8], block: u8, index: u8) -> Option<EdidMode> {
    let d: &[u8; 18] = d.get(..18)?.try_into().ok()?;
    let pclk_khz = u32::from(u16::from_le_bytes([d[0], d[1]])) * 10;
    if pclk_khz < 10_000 { return None; } // edid-decode: below 10 MHz is invalid data
    let h_active = u32::from(d[2]) | (u32::from(d[4] & 0xF0) << 4);
    let h_blank  = u32::from(d[3]) | (u32::from(d[4] & 0x0F) << 8);
    let v_field  = u32::from(d[5]) | (u32::from(d[7] & 0xF0) << 4);
    let v_blank  = u32::from(d[6]) | (u32::from(d[7] & 0x0F) << 8);
    let interlaced = d[17] & 0x80 != 0;
    let (height, v_total) = if interlaced {
        (2 * v_field, 2 * (v_field + v_blank) + 1)
    } else {
        (v_field, v_field + v_blank)
    };
    Some(EdidMode { width: h_active, height, h_total: h_active + h_blank, v_total,
        pixel_clock_hz: u64::from(pclk_khz) * 1000, interlaced,
        source: Source::DetailedTiming { block, index } })
}
```
(Byte math copied from upstream `EDIDBaseBlockParser.swift:138-166` [VERIFIED: whatcable origin/main 96c118e2].)

### Pattern 2: Raw fact in the sysfs layer, judgment in the pure layer
**What:** `Sysfs::drm_connectors()` returns `Vec<DrmConnector>` with `name`, `status`, `edid: Option<Vec<u8>>`, `connector_id: Option<u32>`, `typec_link: Option<String>` (basename of `typec_connector`), and `live: LiveMode` (filled by the manager, not by the reader). `display::summaries` is pure and unit-testable with literal `DrmConnector`s, which is how `fine`/`below`/`adapter` get tested (goldens can only ever show the replay status).
**When to use:** the manager calls `display::summaries(&displays, &typec_ports)` after `build_summaries` and appends.

### Pattern 3: Live read is decided once, by root and feature
```rust
// manager.rs refresh(), after reading displays
let live_allowed = self.sysfs.root() == std::path::Path::new("/sys");
for c in &mut displays {
    c.live = if !live_allowed { LiveMode::NotLive }           // replay: never touch /dev
             else { kms_or_disabled(c) };                      // cfg(feature="drm") -> kms::read_live, else FeatureDisabled
}
```
Check the root **before** the feature so `--sysfs-root` output is identical with and without `drm` (goldens, `cargo test --all-features`). See Open Question 2 for the token.

### Pattern 4: Join order
1. `typec_connector` symlink in the connector dir: `reader::resolve_link(dir.join("typec_connector"))` gives `port0` -> `typec:port0` [VERIFIED: drm_sysfs.c `typec_connector_bind` creates `sysfs_create_link(&dev->kobj, &typec_connector->kobj, "typec_connector")`, torvalds master 7.4-rc6].
2. D-10 heuristic, all must hold: connector type `DP`; exactly one Type-C port whose DP altmode is active **and** whose `dp_configuration` bracket is not `USB` **and** whose `hpd` (when present) is not `0`; exactly one connected non-eDP `DP` connector across all cards.
3. Otherwise no `via`. MST (two monitors via one dock) and TB-tunneled DP (no DP altmode) fall out naturally as "no via".

### Anti-Patterns to Avoid
- **`fs::read` on `/sys/class/drm/...` outside `reader`:** use `reader::read_bytes` (already caps at 64 KiB; EDID max is 256 x 128 = 32 KiB; sysfs reports size 0 for `edid`, which `read_bytes` handles).
- **Swift `ArraySlice` index semantics carried into Rust:** Swift slices keep parent indices (`p[p.startIndex]`); a literal port to `&p[..]` with the same offsets reads the wrong byte. Re-base and test against the real fixture.
- **`as` casts of `f64` in formulas:** Swift `Int(double)` traps on NaN/inf (upstream guards with `exactInt`); Rust `as` saturates silently. Port `exactInt` as `fn exact_int(d: f64) -> Option<i64>` and keep every guard.
- **Unchecked integer multiply:** Swift traps on overflow, Rust release wraps. Widen to `u32`/`u64` before multiplying (tiled composite `pixel_clock * tiles`, `width * height * refresh`).
- **Calling `GETCONNECTOR` with `count_modes = 0`:** forces a probe when we are master (flicker, slow).
- **Leaving DRM master on the fd:** if no compositor holds master (VT switch, headless), our open makes us master; a compositor's `SET_MASTER` then fails with EBUSY until we close.

## Upstream Port Map (research ask 1)

Upstream `whatcable` `origin/main` @ `96c118e2` (2026-12-07). `Sources/WhatCableCore/Display/` has no own LICENSE, so it is MIT under the repo default [VERIFIED: whatcable `LICENSE` "The MIT licence reproduced below is the default for files in this repository"; only `Sources/WhatCablePlugins/` is proprietary].

| Upstream file | Lines | Port? | Needed for | Notes |
|---|---|---|---|---|
| `EDIDInfo.swift` | 311 | yes (core only) | name, version, modes, top mode | Upstream returns `nil` when no mode is found; D-04 wants best-effort, so return `Ok` with empty modes and `top_mode() == None`. Drop `RangeLimits` detail fields you do not use? Keep them: `standardTiming` needs `timingSupport` |
| `EDIDMode.swift` | 126 | yes | every mode | `refreshHz = clock / (hTotal*vTotal)`, x2 interlaced |
| `EDIDBaseBlockParser.swift` | 430 | yes | DTDs, 0xFC name, 0xFD limits, std/est timings, 0xF8 CVT codes | Port of edid-decode `parse-base-block.cpp`; uses formulas + DMT table + established |
| `EDIDBlockWalker.swift` | 162 | yes | extension walk, checksums, tiled composite | Walks `(len-128)/128` complete blocks, never byte 126. VTB (`0x10`) case: no VTB port, record as `Unknown { tag }` |
| `EDIDCTAParser.swift` | 263 | yes | VICs (Samsung's 4K60 lives here), CTA DTDs (its 3440x1440@100 lives here) | Calls DisplayID Type VII/VIII/X decoders for CTA-embedded VTDBs |
| `EDIDDisplayIDParser.swift` | 335 | yes | DisplayID-only panels (Apple XDR, LG UltraFine tiles) | Calls `EDIDCTAParser.dataBlocks` for tag 0x81 |
| `EDIDDisplayIDTimingDecoders.swift` | 268 | yes | Types I-X | Types III/IX/X need CVT |
| `EDIDEstablishedTimings.swift` | 106 | yes | est. timings I/II/III | 4 legacy rows + DMT ids; upstream `preconditionFailure` on a missing DMT id becomes a unit test asserting every id resolves |
| `EDIDTimingFormulas.swift` | 389 | yes | GTF/CVT for std timings, CVT codes, DisplayID III/IX/X | Port of edid-decode `calc-gtf-cvt.cpp`; keep its round/floor/ceil choices |
| `EDIDTimingTables.generated.swift` | 329 | yes (as data) | DMT by id/std code, VIC by number | Generate Rust `const` slices from `data/edid-timings/vesa-dmt.csv` (88 rows) and `cta-861-vic.csv` (154 rows); tables were transcribed from VESA DMT 1.13 / CTA-861-H, not copied from edid-decode or the kernel |
| `EDIDTimingTables+Lookup.swift` | 34 | yes | `dmt(standardCode:)` | linear scan is fine (88 rows) |
| `EDIDVTBParser.swift` | 84 | **no** (D-03) | — | walker records the block as unknown |
| `DisplayPixelEncoding.swift` | 81 | no | — | macOS colour modes |
| `DisplayTimingStatement.swift` | 430 | no | — | macOS display node |
| `IOPortTransportStateDisplayPort.swift` | 313 | no | — | IOKit |
| `DisplayCurrentMode.swift` | 108 | no | — | CoreGraphics |
| `DisplayDiagnostic.swift` | 1241 | no (wording reference only) | — | see "Upstream verdict semantics" |
| `DisplayPortLaneConfig.swift` | 47 | no | — | macOS infers lanes from USB3 coexistence because IOKit's pin integer is unreliable (#228); Linux has the real bracketed pin, so not needed |

Ported total: ~2,750 Swift lines (about 2,400 code + 329 data). Not smaller-able: base block -> formulas+tables+established; CTA -> tables+DisplayID decoders; DisplayID -> CTA walker. Dropping DisplayID would lose the top mode of DisplayID-only panels; dropping formulas loses every non-DMT standard timing and every CVT code.

Table generation: write a tiny build-free generator (a `#[test] #[ignore]` that reads the CSVs and prints Rust, or a one-off script kept in `scripts/edid-timings/`), commit the generated `tables.rs` with a "DO NOT EDIT, generated from ..." header and the CSVs under `data/edid-timings/` (copied from upstream, MIT) so regeneration is reproducible. A unit test checks row counts (88/154) and spot values (VIC 97 = 3840x2160, 4400x2250, 594000 kHz).

Upstream tests worth porting as vectors: `EDIDInfoTests.swift` (2203 lines, includes the G34w-10, LG UltraFine, MAG274Q, HG573T42 hex fixtures), `EDIDTimingFormulasTests.swift` (230), `EDIDDisplayIDTimingDecoderTests.swift` (430), `EDIDTimingTablesTests.swift` (53). Their hex EDIDs are upstream-test data (MIT); reuse a few as extra fixtures for DisplayID and tiled panels.

### Upstream THIRD_PARTY_NOTICES (model for ours)
Upstream records three ported files and the edid-decode MIT licence verbatim, plus a "VESA DMT and CTA-861 timing tables" paragraph [VERIFIED: whatcable `THIRD_PARTY_NOTICES.md`]. Copy its structure: section `## edid-decode (v4l-utils)` naming our ported files (`src/edid/formulas.rs` <- `calc-gtf-cvt.cpp`; `src/edid/base_block.rs`, `src/edid/established.rs` <- `parse-base-block.cpp`; also `cta.rs`/`displayid*.rs` cite `parse-cta-block.cpp` / `parse-displayid-block.cpp` in their headers), commit `f341ed8e3742118a86619e5f499017db2de30d94`, the copyright lines, the MIT text verbatim, then the tables paragraph, then a WhatCable line (the Swift source is MIT, Copyright (c) 2026 Darryl Morley). usbeehive has no `THIRD_PARTY_NOTICES.md` yet [VERIFIED: `ls` in worktree root]; it ships in the crate by default (Cargo `exclude` lists only `.gsd/`, `.planning/quick/`, `.planning/config.json`).

### Upstream verdict semantics (wording reference)
- Upstream ranks the top mode by **active pixel rate** (width x height x rounded refresh), then area, refresh, clock, list order, and **excludes 4:2:0-only VICs** (`isYCbCr420Only`, Y420VDB entries) [VERIFIED: whatcable `EDIDInfo.swift` `isHigherPriority`; `DisplayDiagnostic.swift:804`, `resolveTopMode`]. On macOS it then drops scaler-accepted entries the display node does not list (step 1b) — Linux has no such statement.
- "Meets top mode" is an identity test: same width and height, refresh within 0.5 Hz or at top/1.001 [VERIFIED: `DisplayDiagnostic.swift` `meetsTopMode`].
- `adapterLimit` upstream means a DP-to-HDMI/DVI/VGA converter (`dfpType`) is in the chain and macOS does not offer the top mode; it is never derived from lanes. D-13's lane-based `adapter_limit` is a Linux-specific rule (pin D is the partner/adapter's choice to keep USB 3 alongside), so word it as such.
- Upstream never convicts the cable from passive data ("we can only ever exonerate the cable") and keeps `belowMonitorMax` "informational, not accusatory" [VERIFIED: `DisplayDiagnostic.swift:38-46,218-233`].
- Upstream sentences contain remedies ("Trying the monitor over native DisplayPort..."); usbeehive's verdict text must not (`REMEDY_WORDS` test: `"move ", "try ", "use a", "replace", "plug "` [VERIFIED: src/verdict.rs:553]).

## Kernel facts (research asks 2-4)

### DP alt mode sysfs (LINK-09)
[VERIFIED: Documentation/ABI/testing/sysfs-driver-typec-displayport, torvalds master]
- `/sys/bus/typec/devices/.../displayport/configuration`: "All supported configurations are listed as space separated list with the active one wrapped in square brackets", values `USB`, `source`, `sink`; example `USB [source] sink`.
- `.../displayport/pin_assignment`: "listed as space separated list with the active one wrapped in square brackets", example `C [D]`. "It is possible to set pin assignment before configuration has been set, but the assignment will not be active before the connector is actually configured." "pin assignments A, B, and F are deprecated. Only pin assignment D can now carry simultaneously one channel of USB SuperSpeed protocol. ... C and E are equal, where all channels on the connector are used for carrying DisplayPort".
- `.../displayport/hpd` (Dec 2022): `1` HPD high, `0` low.

[VERIFIED: drivers/usb/typec/altmodes/displayport.c, torvalds master]
- `pin_assignment_show` brackets index `cur = get_count_order(DP_CONF_GET_PIN_ASSIGN(dp->data.conf))`; with no pin in `conf` nothing is bracketed, and an empty list prints just `\n` (so `read_attr` yields `None`).
- `configuration_show` prints `[USB]` when the current configuration is 0, else brackets `source`/`sink`.
- The group is attached to `dp->alt`, the **partner** altmode (`dp_altmode_probe(struct typec_altmode *alt)` gets the port's altmode via `typec_altmode_get_partner(alt)`), i.e. `/sys/class/typec/port0-partner/port0-partner.N/displayport/`. `read_altmodes` already visits `port0-partner.N` [VERIFIED: src/sysfs/typec.rs:225-232 `fn read_altmodes(owner_dir: &Path) -> Vec<TypeCAltMode>` ... `let needle = format!("{prefix}.");`].
- The directory exists only when the `typec_displayport` driver bound (port DFP_U with compatible pin capabilities). On UCSI firmware-managed laptops whether the group appears is [ASSUMED] (unknown); treat absence as "no lane count".

Recommended pure helper (`src/typec.rs`):
```rust
/// DisplayPort lanes from an ENTERED DP altmode's bracketed pin assignment.
pub fn dp_lanes(a: &TypeCAltMode) -> Option<u32> {
    if a.svid != 0xFF01 || !a.active { return None; }
    if a.dp_configuration.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("USB")) { return None; }
    match a.dp_pin_assignment.as_deref()? {
        "C" | "E" => Some(4),
        "D" => Some(2),
        _ => None, // A, B, F deprecated; anything else unknown
    }
}
```
Token for `typec.dp_pin_assignment` (table 4.40): explicit `match` `A..F` -> `a..f`, other -> `unknown`. Spec 4.40 calls F "deprecated", CONTEXT D-02 says "reserved"; the kernel ABI says deprecated. Use "deprecated" in docs.

### DRM connector sysfs (DISP-02)
Host listing [VERIFIED: `ls /sys/class/drm` on this host, Linux 7.0.0-44]: `card1`, `card1-DP-1`, `card1-DP-2`, `card1-DP-3`, `card1-HDMI-A-1`, `renderD128`, `version` (file). Each connector dir: `connector_id`, `device -> ../../card1`, `dpms`, `edid`, `enabled`, `modes`, `power/`, `status`, `subsystem`, `uevent`. `card1-HDMI-A-1`: `status` `connected`, `enabled` `disabled`, `dpms` `Off`, `connector_id` `129`, 32 lines in `modes` (first `3440x1440`), `edid` 256 bytes (sysfs size 0).
[VERIFIED: drm_sysfs.c, torvalds master] attributes `status` (RW: writing forces a probe; we only read), `enabled` = `connector->encoder ? "enabled" : "disabled"`, `dpms`, `edid` (bin), `modes`, `connector_id`, plus the `typec_connector` link when firmware pairs them. `status` strings: `connected`, `disconnected`, `unknown` [VERIFIED: drm_connector.c `drm_get_connector_status_name`]. `connector_id` was merged to drm-misc-next on 2023-04-28 [CITED: lists.openwall.net/linux-kernel/2023/04/28/842], so kernels before ~6.5 lack it [ASSUMED version]; fall back to `GETRESOURCES` + `GETCONNECTOR` matching `(connector_type, connector_type_id)` parsed from the name.

Connector names are `card<N>-<TYPE>-<n>` where `<TYPE>` is from this list [VERIFIED: drm_connector.c `drm_connector_enum_list`]: `Unknown`, `VGA`, `DVI-I`, `DVI-D`, `DVI-A`, `Composite`, `SVIDEO`, `LVDS`, `Component`, `DIN`, `DP`, `HDMI-A`, `HDMI-B`, `TV`, `eDP`, `Virtual`, `DSI`, `DPI`, `Writeback`, `SPI`, `USB`. Parse: strip `card<digits>-`, then strip the trailing `-<digits>`. Use an **allowlist** of external types matching table 4.36: `DP`->`displayport`, `HDMI-A`->`hdmi_a`, `HDMI-B`->`hdmi_b`, `DVI-D`->`dvi_d`, `DVI-I`->`dvi_i`, `VGA`->`vga`, `USB`->`usb`; exclude `eDP`, `LVDS`, `DSI` (D-07) and also `Virtual`, `Writeback`, `DPI`, `SPI`, TV-family types (not external monitors). `display.connector` is the name without `card<N>-` (spec example `DP-1`); the entry id keeps it (`drm:card1-DP-1`).

### Direct DRM -> Type-C link (research ask 3)
**Exists in mainline:** `typec_connector` in the DRM connector dir and `drm_connector` in the Type-C port dir, created by the component framework when `dev_fwnode(kdev)` exists [VERIFIED: drm_sysfs.c lines 104-130, 379-380, torvalds master 7.4-rc6]. Merged 2023 (Won Chung, for ChromeOS); a 2023 RFC proposed reverting it, but the code is still in master [CITED: patchew.org/linux/20221108185004.2263578-1-wonchung@google.com; lkml.iu.edu 2304.3/05204]. This host has no Type-C class, so the link is not observable here; fixtures must build it as a symlink `card0-DP-1/typec_connector -> ../../../typec/port0` (only the basename matters). On x86 it needs ACPI `_PLD` on both sides; many non-Chromebook laptops do not provide it [ASSUMED].

### KMS ioctls (research ask 4)
[VERIFIED: /usr/src/linux-headers-7.0.0-44/include/uapi/drm/drm.h:1094-1098,1145-1146,1214-1221 and drm_mode.h:246-300,379-386,462-520]

| Ioctl | Definition | Size | Number (x86_64/arm64) |
|---|---|---|---|
| `DRM_IOCTL_MODE_GETRESOURCES` | `DRM_IOWR(0xA0, struct drm_mode_card_res)` | 64 | `0xc04064a0` |
| `DRM_IOCTL_MODE_GETCRTC` | `DRM_IOWR(0xA1, struct drm_mode_crtc)` | 104 | `0xc06864a1` |
| `DRM_IOCTL_MODE_GETENCODER` | `DRM_IOWR(0xA6, struct drm_mode_get_encoder)` | 20 | `0xc01464a6` |
| `DRM_IOCTL_MODE_GETCONNECTOR` | `DRM_IOWR(0xA7, struct drm_mode_get_connector)` | 80 | `0xc05064a7` |
| `DRM_IOCTL_DROP_MASTER` | `DRM_IO(0x1f)` | 0 | `0x641f` |

Sizes and numbers [VERIFIED: ctypes probe on this host printed `modeinfo 68`, `card_res 64`, `crtc 104`, `encoder 20`, `connector 80`, `ioctl numbers 0xc04064a0 0xc06864a1 0xc01464a6 0xc05064a7`].

```rust
// src/sysfs/kms.rs  (cfg(feature = "drm")), layouts verbatim from include/uapi/drm/drm_mode.h
#![allow(unsafe_code)]
#[repr(C)] #[derive(Default)]
struct DrmModeModeinfo { clock: u32, hdisplay: u16, hsync_start: u16, hsync_end: u16, htotal: u16,
    hskew: u16, vdisplay: u16, vsync_start: u16, vsync_end: u16, vtotal: u16, vscan: u16,
    vrefresh: u32, flags: u32, type_: u32, name: [u8; 32] }                       // 68 bytes
#[repr(C)] #[derive(Default)]
struct DrmModeGetConnector { encoders_ptr: u64, modes_ptr: u64, props_ptr: u64, prop_values_ptr: u64,
    count_modes: u32, count_props: u32, count_encoders: u32, encoder_id: u32, connector_id: u32,
    connector_type: u32, connector_type_id: u32, connection: u32, mm_width: u32, mm_height: u32,
    subpixel: u32, pad: u32 }                                                       // 80 bytes
#[repr(C)] #[derive(Default)]
struct DrmModeGetEncoder { encoder_id: u32, encoder_type: u32, crtc_id: u32, possible_crtcs: u32,
    possible_clones: u32 }                                                          // 20 bytes
#[repr(C)] #[derive(Default)]
struct DrmModeCrtc { set_connectors_ptr: u64, count_connectors: u32, crtc_id: u32, fb_id: u32,
    x: u32, y: u32, gamma_size: u32, mode_valid: u32, mode: DrmModeModeinfo }       // 104 bytes
const _: () = assert!(std::mem::size_of::<DrmModeGetConnector>() == 80);
const _: () = assert!(std::mem::size_of::<DrmModeCrtc>() == 104);
const GETCONNECTOR: libc::Ioctl = libc::_IOWR::<DrmModeGetConnector>(b'd' as u32, 0xA7);
const GETENCODER:   libc::Ioctl = libc::_IOWR::<DrmModeGetEncoder>(b'd' as u32, 0xA6);
const GETCRTC:      libc::Ioctl = libc::_IOWR::<DrmModeCrtc>(b'd' as u32, 0xA1);
const DROP_MASTER:  libc::Ioctl = libc::_IO(b'd' as u32, 0x1f);

pub(crate) fn read_live(card: &str, connector_id: u32) -> LiveMode {
    let path = format!("/dev/dri/{card}");                // card from the connector name prefix
    let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(&path) else {
        return LiveMode::NotPermitted;                     // EACCES/ENOENT (D-12)
    };
    let fd = std::os::fd::AsRawFd::as_raw_fd(&f);
    // SAFETY: DROP_MASTER takes no argument; EINVAL when we are not master is expected.
    unsafe { libc::ioctl(fd, DROP_MASTER) };
    let mut scratch = DrmModeModeinfo::default();
    let mut c = DrmModeGetConnector { connector_id, count_modes: 1,
        modes_ptr: &mut scratch as *mut _ as u64, ..Default::default() };
    // SAFETY: `c` is a valid drm_mode_get_connector; counts 0 for encoders/props mean the kernel
    // writes no array; count_modes 1 with a 1-element scratch buffer (never 0: forced probe).
    if unsafe { libc::ioctl(fd, GETCONNECTOR, &mut c) } != 0 { return LiveMode::NotPermitted; }
    if c.encoder_id == 0 { return LiveMode::NotDriven; }
    let mut e = DrmModeGetEncoder { encoder_id: c.encoder_id, ..Default::default() };
    if unsafe { libc::ioctl(fd, GETENCODER, &mut e) } != 0 || e.crtc_id == 0 { return LiveMode::NotDriven; }
    let mut crtc = DrmModeCrtc { crtc_id: e.crtc_id, ..Default::default() };
    if unsafe { libc::ioctl(fd, GETCRTC, &mut crtc) } != 0 || crtc.mode_valid == 0 { return LiveMode::NotDriven; }
    live_from_modeinfo(&crtc.mode)                           // pure, unit-tested
}
```
`libc::Ioctl` is `c_ulong` on glibc and `c_int` on musl [VERIFIED: libc-0.2.186 linux/gnu/mod.rs:18, linux/musl/mod.rs:51]; using `libc::Ioctl` keeps both building. Error mapping refinement: map `ENOENT` from `GETCONNECTOR` (stale id after hotplug) to `NotDriven`, `EACCES`/`EPERM` to `NotPermitted`; read `std::io::Error::last_os_error()`.

Kernel behavior [VERIFIED: drm_ioctl.c:678-694 — `GETRESOURCES`, `GETCRTC`, `GETENCODER`, `GETCONNECTOR` all have flags `0`, i.e. no AUTH/MASTER requirement; drm_connector.c `drm_mode_getconnector`: copies modes only `if ((out_resp->count_modes >= mode_count) && mode_count)`, encoders only `if ((out_resp->count_encoders >= encoders_count) && encoders_count)`, and `if (out_resp->count_modes == 0) { if (is_current_master) connector->funcs->fill_modes(...)`; drm_crtc.c `drm_mode_getcrtc`: atomic drivers set `mode_valid = 1` iff `crtc->state->enable`; drm_auth.c `drm_master_open`: "if there is no current master make this fd it"; `drm_dropmaster_ioctl` allowed via `drm_master_check_perm` when `file_priv->was_master` and same tgid].

Live refresh from modeinfo, exactly as the kernel computes it [VERIFIED: drm_modes.c `drm_mode_vrefresh`]: `num = clock_khz * 1000`, `den = htotal * vtotal`; `num *= 2` if `flags & DRM_MODE_FLAG_INTERLACE (1<<4)`; `den *= 2` if `DRM_MODE_FLAG_DBLSCAN (1<<5)`; `den *= vscan` if `vscan > 1`; return 0 (unknown) when `htotal` or `vtotal` is 0. Compute as `f64` for `display.live_refresh_hz`; do not use the integer `vrefresh` field.

Live probe on this host [VERIFIED: python ctypes probe, user `blk`, gnome-shell holds master]:
```
opened /dev/dri/card1 RDWR      -> connector 129 type 11 type_id 1 connection 1 encoder_id 0 count_modes 32 mm 800 340 -> no encoder: not driven
opened /dev/dri/card1 RDONLY    -> same result
connector 132 (DP-1)            -> type 10 connection 2 encoder_id 0 count_modes 0
/dev/dri/renderD128             -> PermissionError: [Errno 13] Permission denied
```
`/dev/dri/card1` is `root:video 660` with ACL `user:blk:rw-` [VERIFIED: getfacl]. A `read` result needs the monitor awake; that is a hardware UAT item.

## Real-hardware sanity (research ask 5)

`/sys/class/drm/card1-HDMI-A-1/edid`, 256 bytes, decoded with a throwaway Python decoder (no `edid-decode` installed) [VERIFIED: this host]:

| Fact | Value |
|---|---|
| Header / checksums | valid; block 0 and block 1 (CTA, tag 0x02) checksums OK |
| PnP id (bytes 8-9) | `SAM`; product code 0x7144; made week 6 of 2022 |
| EDID version | `1.3`; extension count 1 |
| Monitor name (0xFC) | `LS34A650U` |
| Serial | bytes 12..16 `4e414230` and 0xFF descriptor at offset 108 (payload 113..126): **both zeroed in the fixture** |
| Preferred (base DTD 0) | 3440x1440 @ 59.97 Hz, 319.75 MHz |
| 0xFD range limits | V 50-100 Hz, H 30-151 kHz, max pixel clock 600 MHz |
| CTA VDB | VICs 16 (native flag), 31, 4, 19, 3, 18, 93, 96, 97; no Y420VDB (only the 0x0F 4:2:0 capability map) |
| CTA DTDs | 3440x1440 @ 99.98 Hz (543.5 MHz, 3600x1510 total); 2560x1440 @ 59.95; 1920x1080 @ 60; 3440x1440 @ 49.99 |
| Top mode by D-05 (pixel count) | **VIC 97, 3840x2160 @ 60 Hz** (594 MHz) |
| Top mode by upstream pixel-rate chain | **VIC 97, 3840x2160 @ 60 Hz** (497.7 Mpx/s beats 3440x1440@100 at 495.4) |
| Native-picture-first (recommended) | **3440x1440 @ 99.98 Hz** (CTA DTD 0) |
| 2-lane HBR3 check | 543.5 MHz x 24 bit = 13.04 Gbps > 12.96 Gbps -> 3440x1440@100 needs more than 2 HBR3 lanes; 3440x1440@60 (7.67 Gbps) fits |

Zeroed-serial fixture (byte 127 recomputed to `0xf6`, both block checksums verified; sha256 `0ee7096257de7e4347d36f77183d8a5a1916a8d17d62b3b7b917b0d31de4284d`):
```
00ffffffffffff004c2d44710000000006200103805022782aee95a3544c9926
0f5054bfef80714f810081c081809500a9c0b3000101e77c70a0d0a029503020
3a001e4e3100001a000000fd0032641e973c000a202020202020000000fc004c
53333441363530550a202020000000ff000000000000000000000000000001f6
020336f149901f041303125d60612309070783010000e305c0006b030c001000
b83c2000200367d85dc401788001e3060501e30f80014ed470a0d0a046503020
3a001e4e3100001a565e00a0a0a02950302035001e4e3100001a023a80187138
2d40582c45001e4e3100001e9d6770a0d0a0225030203a001e4e3100001a0048
```
Only one monitor is attached to this host, so a second real fixture (a DP/USB-C monitor, DisplayID) comes from upstream's test hex (`EDIDInfoTests.swift`: G34w-10, LG UltraFine tile, MAG274Q, HG573T42).

## Repo seams and exact edit points (research ask 6)

| # | File:anchor | Edit | Risk |
|---|---|---|---|
| 1 | `Cargo.toml` `[features]` | add `drm = ["dep:libc", "sysfs"]`; raise `libc` floor to `0.2.172` | MSRV check with `cargo +1.85 build --locked --all-features`; `Cargo.lock` must not change (lock already 0.2.186) |
| 2 | `src/lib.rs:53-71` | `pub mod edid;` `pub mod display;` (always); re-exports | `missing_docs` on every pub item |
| 3 | `src/typec.rs:33-43` `TypeCAltMode { svid, mode, active }` | add `dp_pin_assignment: Option<String>`, `dp_configuration: Option<String>` (optionally `dp_hpd: Option<bool>`), each `#[serde(default, skip_serializing_if = "Option::is_none")]`; add `dp_lanes()` helper | Struct literals in `src/sysfs/typec.rs` tests (~line 459), `src/summary/typec.rs:517`, `src/dbus/v6/typec.rs:351` need `..Default::default()` or the fields. Public struct without `#[non_exhaustive]`: additive field is a semver-minor break for downstream literals; note in CHANGELOG. Without `skip_serializing_if` the `altmode_dp_active_tb_advertised.model.json` golden churns |
| 4 | `src/sysfs/typec.rs:225-262` `read_altmodes` | for `svid == 0xFF01` read `sub.join("displayport/pin_assignment")` and `configuration` via `reader::read_bracketed(...).map(|b| b.selected)`, `hpd` via `read_int` | existing decoy test (sibling layout) unaffected |
| 5 | `src/summary/typec.rs:194-216` (transport flags) | after the flags push `transport.dp_lanes` (`"4"`) and `transport.dp_pin_assignment` (`"c"`) only when lanes/pin known for the active mode | `transport.*` keys are in `state_fingerprint` (`k.starts_with("transport.")`, src/sysfs/manager.rs:347), so a pin change fires Devices5 `DeviceChanged` on the port: acceptable, pin changes coincide with altmode entry; mention in CHANGELOG |
| 6 | `src/summary/mod.rs:41-48` `enum Category { UsbDevice, TypeCPort, Hub }` | add `Display` | Exhaustive matches break: `src/output.rs:222-226` and `:516-520`, `src/dbus/v6.rs:149-155` (`category_token` -> `"display"`). `Category` serializes as `"Display"` in SnapshotJson |
| 7 | `src/summary/mod.rs:177-241` `DeviceSummary` | add `#[serde(default, skip_serializing_if = "Option::is_none")] pub display: Option<crate::display::DisplayInfo>`; `id()` (243-253) gains `else if let Some(d) = &self.display { format!("drm:{}", d.connector) }` | Every `DeviceSummary {..}` literal (builders in `summary/usb.rs`, `summary/typec.rs`) needs `display: None`; without `skip_serializing_if` every `model.json` golden and Devices5 `SnapshotJson` gains `"display": null` |
| 8 | `src/sysfs/manager.rs:16-29` `Snapshot` | add `pub displays: Vec<DrmConnector>` | Literals at manager.rs:417, 682, 686, 716, 735, 758, 763 (tests) need the field (they use full literals) |
| 9 | `src/sysfs/manager.rs:410-424` `refresh()` | read `self.sysfs.drm_connectors()`, set `live`, `summaries.extend(display::summaries(&displays, &typec_ports))` | keep `build_summaries` signature (D-09) |
| 10 | `src/sysfs/reader.rs:65-88` | `pub fn drm_dir(&self) -> PathBuf { self.root.join("class/drm") }` | — |
| 11 | `src/sysfs/mod.rs` | `pub mod drm;` and `#[cfg(feature = "drm")] mod kms;` | `kms` private keeps unsafe surface out of the API |
| 12 | `src/verdict.rs:390` `const PRODUCERS: &[fn(&DeviceSummary) -> Option<VerdictRef>] = &[charging, data_rate, hub_power];` | append `display` | Phases 4-6/8 append to the same line: textual merge conflict, trivial resolution |
| 13 | `src/dbus/v6.rs:114-123` `SECTION_BUILDERS`, `:130-143` `FEATURES` | add `display::display`; add `"display"` and `"verdict:display"` | Two equality tests pin the list: `src/dbus/v6.rs` `features_list_the_phase_3_sections_and_families` (also `assert_eq!(SECTION_BUILDERS.len(), 8, ...)` at line 453) and `tests/dbus_v6_interface.rs:1087-1114`; parallel phases edit both |
| 14 | `src/dbus/v6/identity.rs:32` `if s.category != Category::TypeCPort {` | also skip `device_class` for `Category::Display` (spec row: "Type-C port, Thunderbolt and display entries (not classified)") | — |
| 15 | `src/dbus/v6/topology.rs:28-39` | before `let dev = s.usb_device.as_ref()?;` add a display branch publishing `via` from `DisplayInfo::typec_port_id`; return `None` (no section) when there is no join | Phase 5 adds `via` for TB in the same file |
| 16 | `src/dbus/v6/typec.rs:73-90` `partner_keys` | add `dp_lanes` (`u`) and `dp_pin_assignment` (`s`, table 4.40 via `match`) from the active DP altmode | — |
| 17 | new `src/dbus/v6/display.rs` | keys per spec rows 1089-1099 | `display.max_refresh_hz`/`live_refresh_hz` are `d` (f64) |
| 18 | `src/dbus/v5.rs:300-308` `snapshot_entries`, `:312-315` `snapshot_json_string`, `:379` Refresh count, `:392-399` `device_count` | filter `s.category != Category::Display` | Do **not** touch any Devices5 doc comment (`/// Return one [DeviceEntry] per summary ...`, `/// Number of summaries in the latest snapshot.`): they are pinned XML |
| 19 | `src/dbus/emit.rs:279` `pub fn plan_v5(current: &[DeviceSummary], diff: &SnapshotDiff)` | skip ids starting with `drm:` in `added`/`removed`/`changed` | removed ids have no summary in `current`, so filter by prefix |
| 20 | `src/bin/usbeehived.rs:49` `const DAEMON_SUBSYSTEMS: &[&str] = &["usb", "typec"];` | append `"drm"` (D-11) | `WatchConfig::default()` (`src/watch.rs:105`, `vec!["usb".into(), "typec".into()]`) stays as is (03-04 decision, pinned by watch.rs test at :623) |
| 21 | `src/output.rs:58-108` `property_label`, `:213-304` list, `:310-346` tree, `:515-727` `device_json` | labels for `transport.dp_lanes` ("DisplayPort lanes"), `transport.dp_pin_assignment`, `display.*`; display verdict line (like charging, `✓`/`⚠`); tree prints displays after the USB tree; JSON `category: "display"` + a `display` object incl. verdict | Only new scenarios change goldens; existing ones have no `class/drm` |
| 22 | `src/sysfs/capture.rs:431-452` `typec()` altmode children | copy `displayport/{pin_assignment,configuration,hpd}` inside altmode dirs (whitelist) | `tests/capture.rs` round trip; `class/drm` stays uncaptured (EDID capture deferred) |
| 23 | `tests/fixture_builder.rs` | `write_drm_connector(root, card, name, status, edid: Option<&[u8]>, connector_id)`, `link_drm_typec(root, connector, port)`, `write_partner_dp(root, port, idx, pin, conf)` | `class/drm/<name>` can be a plain dir in fixtures; `subdirs` follows symlinks on real `/sys` |
| 24 | `tests/golden.rs:85-106` `SCENARIOS` | add display scenarios | `every_golden_file_belongs_to_a_scenario` enforces naming |
| 25 | `AGENTS.md` (Features table, layout, release gate), `CHANGELOG.md` `[Unreleased]`, `README.md` | document `drm` feature, display entries, `typec.dp_*` | — |
| 26 | `.github/workflows/ci.yml:18` `features: ["", "--no-default-features"]` | add `--features drm` (or `--all-features` test job) | Otherwise `kms.rs` unit tests (struct sizes, `live_from_modeinfo`) never run in CI |

### Model shape (recommended, discretion area)
```rust
// src/display.rs (pure)
pub enum LiveMode { Read { width_px: u32, height_px: u32, refresh_hz: f64 },
                    NotPermitted, NotDriven, FeatureDisabled, NotLive }   // token per 4.35 (+ Open Q2)
pub struct DrmConnector { pub name: String /* card1-DP-1 */, pub status: String,
    pub connector_id: Option<u32>, pub edid: Option<Vec<u8>>, pub typec_link: Option<String>,
    pub live: LiveMode }
pub struct DisplayInfo { pub connector: String /* card1-DP-1 */, pub connector_type: String /* DP */,
    pub pnp_id: Option<String>, pub edid_version: Option<String>, pub monitor_name: Option<String>,
    pub top_mode: Option<ModeSummary>, pub live: LiveMode,
    pub typec_port_id: Option<String> /* typec:port0 */, pub dp_lanes: Option<u32> }
```
`DisplayInfo` must not hold the EDID bytes or a serial (D-06): parse in `display::summaries`, keep only the derived facts. `DeviceSummary` for a display: `category: Display`, `device_class: Unknown`, `status: Connected`, `headline` = monitor name or `"Display on HDMI-A-1"`, `product` = monitor name (untrusted, escaped by `term()` in text), `vendor` empty (no PNP database in scope; `display.pnp_id` carries the code), `vendor_id`/`product_id` 0 (spec: absent for display entries), `icon` `"video-display"`.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| EDID decoding | A fresh "DTD-only" parser | Faithful port of upstream (D-03) | VIC/DisplayID/tiled/CVT/GTF edge cases; upstream tests are the oracle |
| DMT/VIC tables | Typing tables from memory | Generate from upstream CSVs | 242 rows; one typo shifts a top mode |
| ioctl request numbers | `(3<<30)|...` constants | `libc::_IOWR::<T>` | Arch-specific encodings |
| Bracketed sysfs parsing | Ad-hoc `split('[')` | `reader::read_bracketed` / `parse_bracketed` | Already handles no/two/empty brackets |
| Symlink basename | `canonicalize` + path math | `reader::resolve_link` | Never follows the link; target need not exist |
| Text escaping of monitor names | New sanitizer | `term()` in output.rs (text) + upstream's ASCII-only 0xFC decode | Hostile EDID strings |
| Random-input tests | `proptest` | in-test xorshift over fixed seeds | No new dev-dependency; deterministic |

**Key insight:** every hard part here (EDID formats, ioctl ABI, sysfs brackets) already has an authoritative implementation in reach; the phase's own logic is only the join and the verdict.

## Common Pitfalls

### Pitfall 1: The top mode is a scaler input, not the panel
**What goes wrong:** D-05's "highest pixel count" (and upstream's pixel-rate chain) picks VIC 97 3840x2160@60 for this host's 3440x1440 ultrawide; the verdict then reads `below_monitor_maximum` for a user at native 3440x1440@100.
**Why:** CTA VDBs list TV formats the monitor's scaler accepts; macOS upstream filters them with the display node's own list, Linux has no equivalent.
**How to avoid:** rank only among modes with the preferred (base DTD 0) picture when the EDID has one, falling back to all modes; exclude 4:2:0-only VICs. Pin with the Samsung fixture: top = 3440x1440@99.98. See Open Question 1.
**Warning signs:** a top mode whose width/height ratio differs from the preferred mode's.

### Pitfall 2: Replay status depends on the build
**What goes wrong:** under `--sysfs-root`, `feature_disabled` without `drm` and something else with it: goldens differ between `cargo test` and `cargo test --all-features`.
**How to avoid:** check the root before the feature (Pattern 3) and give replay its own status (Open Question 2).

### Pitfall 3: Displays leak into Devices5
**What goes wrong:** `ListDevices`, `DeviceCount`, `SnapshotJson`, `Refresh`'s return value, or `DeviceAdded/Removed/Changed` start showing `drm:` entries; `SnapshotJson` gains `"display": null` on every entry.
**How to avoid:** seams #7, #18, #19; add a test in `tests/dbus_v6_interface.rs` (or a v5 unit test) with a display fixture asserting Devices5 counts/ids/JSON exclude it. Never edit `tests/dbus_interface.rs`.

### Pitfall 4: Pin bracket without a configured mode
**What goes wrong:** writing `pin_assignment` before configuration brackets it while the mode is not active; `configuration` reads `[USB]`.
**How to avoid:** lanes need `active == true`, configuration bracket != `USB`, and a C/D/E bracket.

### Pitfall 5: False heuristic join
**What goes wrong:** a laptop with a native mini-DP monitor and a USB-C DP partner whose monitor is off (HPD low): exactly one connected DP connector and one active DP altmode, wrongly joined.
**How to avoid:** prefer `typec_connector`; in the heuristic require `hpd != 0` when the attribute exists; document that without `hpd` the heuristic can still mis-join in that corner (hence no verdict ever names the port, only `via`).

### Pitfall 6: Becoming DRM master / forcing a probe
**What goes wrong:** on a headless box or during a VT switch the daemon's open makes it master and blocks the compositor; `count_modes = 0` forces a connector probe (flicker, blocking).
**How to avoid:** `DROP_MASTER` right after open (ignore `EINVAL`), `count_modes = 1` with a scratch buffer, close immediately (RAII `File`).

### Pitfall 7: Stale live mode in the daemon
**What goes wrong:** a resolution change sends no uevent, so the daemon's display verdict keeps the old live mode until the next hotplug or `Refresh`.
**How to avoid:** document it in the verdict's doc and CHANGELOG; the CLI one-shot is always current. (A timer refresh is Phase 8 territory.)

### Pitfall 8: Swift-to-Rust semantic drift
**What goes wrong:** slice re-basing, `Int(Double)` vs `as`, overflow, `.rounded()` (Swift: half away from zero = Rust `f64::round`), `Character(UnicodeScalar(b))` vs Rust `char::from(b)` (same for 0x20..=0x7E).
**How to avoid:** port the upstream unit-test vectors (formulas, decoders, G34w-10) as Rust tests before wiring.

### Pitfall 9: Every prefix of the fixture must not panic
**What goes wrong:** walker loops on `(len - 128) / 128` with `len < 128` underflow in `usize`.
**How to avoid:** `len.saturating_sub(128) / 128`; tests over every prefix length 0..=256, random bytes (seeded xorshift), all-0xFF, extension count 255 with 1 block present, DisplayID declared length > 121, CTA `d` < 4 and > 127.

### Pitfall 10: The `drm` code is never compiled in tests
**What goes wrong:** CI matrix tests `""` and `--no-default-features` only; clippy/doc all-features compile it but run no tests.
**How to avoid:** seam #26 and add `cargo test --features drm` to the AGENTS release gate.

### Pitfall 11: Remedy words and the cable
**What goes wrong:** porting upstream sentences ("Trying the monitor over native DisplayPort...", "a different cable") fails `REMEDY_WORDS` and violates DISP-03.
**How to avoid:** finding-only text, hedged ("may"), no "cable" token in any display verdict; add a test that no display verdict `summary`/`detail` contains "cable".

### Pitfall 12: `fine` publication
**What goes wrong:** D-13 says `fine` is "not published, as the other families' Fine", but charging `fine` is published at `info` (`Bottleneck::Fine => Severity::Info`, src/verdict.rs:372) and spec 7.2 lists display `fine` as `info` with live facts. Only `Severity::Fine` is unpublished (src/verdict.rs:93-95 "Nothing worth publishing: a producer that returns this severity publishes no verdict").
**How to avoid:** Open Question 3.

## Code Examples

### Verdict producer (D-13/D-14)
```rust
// src/verdict.rs; append `display` to PRODUCERS
const TWO_LANE_HBR3_GBPS: f64 = 2.0 * 8.1 * 0.8; // 12.96 usable Gbps (8b/10b), upstream codingEfficiency 0.8
fn display(s: &DeviceSummary) -> Option<VerdictRef> {
    let d = s.display.as_ref()?;
    let top = d.top_mode.as_ref();
    let (code, severity, culprit) = match (&d.live, top) {
        (LiveMode::Read { width_px, height_px, refresh_hz }, Some(t)) => {
            let at_top = u64::from(*width_px) * u64::from(*height_px) >= u64::from(t.width_px) * u64::from(t.height_px)
                && *refresh_hz >= t.refresh_hz - 1.0;
            if at_top { ("fine", Severity::Info, Culprit::None) }
            else if d.dp_lanes == Some(2) && t.pixel_clock_hz as f64 * 24.0 / 1e9 > TWO_LANE_HBR3_GBPS {
                ("adapter_limit", Severity::Notice, Culprit::Adapter)
            } else { ("below_monitor_maximum", Severity::Notice, Culprit::Unknown) }
        }
        _ => ("unknown_mode", Severity::Info, Culprit::Unknown),
    };
    // facts per spec 7.2: fine -> live_*; below/adapter -> max_*, live_*, dp_lanes (only when known);
    // unknown_mode -> max_* (when a top mode exists). Float facts as FactValue::Float.
    /* ... */
}
```
Suggested text (remedy-free, never "cable"):
- `fine`: summary "Running at the monitor's top mode, 3440×1440 at 100 Hz".
- `below_monitor_maximum`: summary "Running 2560×1440 at 60 Hz; the monitor reports up to 3440×1440 at 100 Hz"; detail "The selected mode, this computer's graphics, an adapter or the link may hold it there; the link rate and compression are not readable without root".
- `adapter_limit`: same summary; detail "DisplayPort runs on 2 lanes here (pin assignment D, sharing the connector with USB data); uncompressed at 8 bits per color, the monitor's top mode needs more than 2 lanes carry, so the adapter's lane choice may be the limit".
- `unknown_mode`: summary "Display connected"; detail by status: "The live mode was not read (built without the drm feature)", "The live mode could not be read: no access to the display device", "No display pipe drives this monitor (off or asleep)", "Read from a captured tree; the live mode was not read", or "The monitor's EDID declares no usable mode".

### sysfs reader
```rust
// src/sysfs/drm.rs
impl Sysfs {
    /// Connected external connectors under `class/drm`.
    pub fn drm_connectors(&self) -> Vec<DrmConnector> {
        reader::subdirs(self.drm_dir()).into_iter().filter_map(|dir| {
            let name = dir.file_name()?.to_str()?.to_string();
            let (card, rest) = name.split_once('-')?;          // skips card1, renderD128, version
            if !card.starts_with("card") { return None; }
            let kind = connector_kind(rest)?;                   // allowlist; None for eDP/LVDS/DSI/Virtual/Writeback...
            (reader::read_attr(dir.join("status"))? == "connected").then_some(())?;
            Some(DrmConnector { name: name.clone(),
                connector_id: reader::read_int(dir.join("connector_id")).and_then(|v| u32::try_from(v).ok()),
                edid: reader::read_bytes(dir.join("edid")),
                typec_link: reader::resolve_link(dir.join("typec_connector")),
                live: LiveMode::NotLive, /* manager overwrites */ ..Default::default() })
        }).collect()
    }
}
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| Guess the DRM <-> USB-C pairing | `typec_connector` / `drm_connector` sysfs links (firmware-described) | 2023 (drm-misc-next) | Direct join where firmware supports it |
| Map connector id via `GETRESOURCES` | `connector_id` sysfs attribute | 2023 (~6.5) | Skip one ioctl on current kernels |
| Non-master `GETCONNECTOR` with `count_modes=0` probes | Kernel demotes to read-only probe for non-master ("demoting to read-only probe") | current drm_connector.c | Still pass 1 to be safe when we might be master |
| macOS infers DP lanes from USB3 coexistence | Linux reads the bracketed pin | — | Lanes are a fact here, not an inference |

**Deprecated/outdated:** DP pin assignments A, B, F (VESA DPAM 1.0b) — no lane count.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | On UCSI firmware-managed laptops the partner `displayport/` group may be absent | Kernel facts | No lane count on those machines (safe: shows nothing) |
| A2 | Many non-Chromebook x86 laptops lack the ACPI `_PLD` pairing, so `typec_connector` is often absent | Join | Heuristic carries more weight; covered by Pitfall 5 |
| A3 | `connector_id` sysfs first shipped around Linux 6.5 | DRM sysfs | Fallback path needed either way |
| A4 | Native-picture-first ranking is the right top-mode rule for Linux (TVs whose base DTD is 1080p would under-report their top) | Pitfall 1 | Under-report is the safe direction (never a false "below") |
| A5 | Pin D chosen by a dock/adapter justifies culprit `adapter` | Verdict | Wording is hedged ("may"); a host-side pin choice would mislabel |
| A6 | DP 2.x UHBR over 2 lanes could carry modes the HBR3 threshold flags | Verdict | `adapter_limit` hedged; UHBR alt mode is rare today |
| A7 | No existing Rust EDID crate ports DisplayID/CTA tables faithfully | Alternatives | Irrelevant: D-03 locks the port |

## Open Questions (RESOLVED: 1-3 by CONTEXT amendments D-05a, D-13a and the not_live token; 4 by leaving WatchConfig alone and adding --features drm to CI and the gate)

1. **Top-mode rule (conflicts with locked D-05).**
   - What we know: D-05 and upstream's chain both pick a scaler-accepted VIC (3840x2160@60) on this host's 3440x1440 ultrawide; upstream relies on macOS's node list to drop it, which Linux lacks.
   - What's unclear: whether the user wants D-05 literally.
   - Recommendation: planner records an inferred amendment of D-05: candidates = non-4:2:0-only modes with the preferred (base DTD 0) picture when one exists, else all non-4:2:0-only modes; rank by upstream's chain (pixel rate, area, refresh, clock). Expose the same `max_*` keys. Flag it in the plan as a decision for the user to confirm; it changes verdict output, not wire shape.

2. **Status token for replay roots (`--sysfs-root`).**
   - What we know: table 4.35 has `read`, `feature_disabled`, `not_permitted`, `not_driven`, `unknown`; `display.live_mode_status` is "Never [absent] on a display entry"; D-12 says replay never attempts the read.
   - Recommendation: add an additive token `not_live` ("live mode not read: replayed sysfs tree") to spec 4.35 in the same plan (Phase 7 owns the table; tokens are additive). Alternative without a spec edit: `unknown`. Either way the status must not depend on the `drm` feature.

3. **Publish `fine`?**
   - What we know: spec 7.2 has display `fine` at `info` with live facts; charging `fine` is published at `info`; D-13's parenthetical says not published.
   - Recommendation: follow spec 7.2 (publish at `info`, `Culprit::None`) and note that D-13's premise does not match the code; if the user wants silence, map it to `Severity::Fine` instead (one line).

4. **Should the CLI `--watch` default gain `drm`?** D-11 names only the daemon; `WatchConfig::default()` is pinned at usb+typec by a 03-04 decision and a test. Recommendation: leave it (monitor hotplug still refreshes via the timer-less one-shot); revisit in Phase 8.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Rust stable | build/test | ✓ | 1.99.1 | — |
| Rust 1.85 toolchain | MSRV gate | ✓ | `1.85-x86_64-unknown-linux-gnu` | — |
| libudev (pkg-config) | default `watch` feature tests | ✓ | 259 | `--no-default-features --features cli,sysfs` |
| `dbus-run-session`, `gdbus` | `scripts/dbus-smoke.sh` | ✓ | — | — |
| Kernel headers | layout cross-check only | ✓ | 7.0.0-44 | kernel.org sources |
| Real monitor (HDMI) + `/dev/dri/card1` ACL | live-read UAT | ✓ (monitor currently DPMS Off -> `not_driven`) | Linux 7.0 | wake the monitor for `read` |
| Type-C / DP alt mode hardware | LINK-09 + `via` UAT | ✗ | — | fixtures only; human UAT on a laptop |
| `edid-decode` | cross-check decoding | ✗ | — | upstream test vectors; `apt install edid-decode` optional |
| Python 3 | throwaway probes | ✓ | 3.14.4 | — |

**Missing dependencies with no fallback:** none blocking implementation; Type-C DP hardware UAT needs the user.
**Missing dependencies with fallback:** `edid-decode` (use upstream's edid-decode-verified vectors).

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust built-in `#[test]` (cargo test), golden harness `tests/golden.rs` |
| Config file | none (Cargo features select suites) |
| Quick run command | `cargo test --lib edid` / `cargo test --lib display` / `cargo test --test golden <scenario>` |
| Full suite command | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus && cargo test --features drm` |

### Phase Requirements -> Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| LINK-09 | `dp_lanes`: C/E=4, D=2, A/B/F none, inactive none, `[USB]` config none | unit | `cargo test --lib typec::tests::dp_lanes` | ❌ Wave 0 |
| LINK-09 | `read_altmodes` reads `displayport/{pin_assignment,configuration}` only for FF01 | unit (tempdir) | `cargo test --lib sysfs::typec` | ❌ |
| LINK-09 | `transport.dp_lanes` on the port, absent when only advertised | golden | `cargo test --test golden dp_altmode_pin_` | ❌ |
| LINK-09 | Devices6 `typec.dp_lanes` (`u`), `typec.dp_pin_assignment` token | integration | `cargo test --no-default-features --features dbus --test dbus_v6_interface dp_` | ❌ |
| LINK-09 | capture copies `displayport/` attrs and replays lanes | integration | `cargo test --test capture` | ✅ file, ❌ case |
| DISP-01 | Samsung fixture: name `LS34A650U`, PnP `SAM`, version `1.3`, checksums valid, top mode per OQ1 | unit | `cargo test --lib edid::tests::samsung` | ❌ |
| DISP-01 | No panic: every prefix 0..=256, random seeds, 0xFF fill, ext count 255, DisplayID len>121, CTA d<4 | unit | `cargo test --lib edid::tests::never_panics` | ❌ |
| DISP-01 | Formula/decoder vectors ported from upstream tests; tables 88/154 rows | unit | `cargo test --lib edid::` | ❌ |
| DISP-01 | Attribution header in every `src/edid/*.rs`; `THIRD_PARTY_NOTICES.md` has `edid-decode` | unit (reads files) or plan-checker grep | `cargo test --lib edid::tests::attribution_headers` | ❌ |
| DISP-02 | `drm_connectors()` keeps connected external, skips eDP/LVDS/DSI/Virtual/Writeback, `card1`, `renderD128`, `version` | unit (tempdir) | `cargo test --lib sysfs::drm` | ❌ |
| DISP-02 | display entry in tree/list/json/model; Devices5 surfaces exclude it | golden + integration | `cargo test --test golden display_`; `cargo test --no-default-features --features dbus --test dbus_v6_interface devices5_ignores_displays` | ❌ |
| DISP-02 | join: `typec_connector` link wins; heuristic only when unambiguous; MST/2 ports/hpd 0 -> no via | unit | `cargo test --lib display::tests::join` | ❌ |
| DISP-03 | verdict codes fine/below/adapter/unknown_mode with facts, no "cable", remedy-free | unit | `cargo test --lib verdict::tests::display` | ❌ |
| DISP-03 | replay root -> `unknown_mode` with the replay status, identical with/without `drm` | golden + unit | `cargo test --test golden` and `cargo test --features drm --test golden` | ❌ |
| DISP-03 | `live_from_modeinfo` refresh math (interlace, dblscan, vscan, zero totals); struct sizes; ioctl numbers | unit | `cargo test --features drm --lib sysfs::kms` | ❌ |
| DISP-03 | live read on real hardware (`read` with monitor awake, `not_driven` asleep, `not_permitted` without ACL) | manual UAT | `./target/debug/usbeehive --list` built with `--features drm` | manual |

### Sampling Rate
- **Per task commit:** the targeted command from the table.
- **Per plan:** full suite command above, plus `cargo clippy --all-targets --all-features -- -D warnings`.
- **Phase gate:** full AGENTS release gate (incl. both rustdoc lines and `cargo +1.85 build --locked --all-features`) plus `scripts/dbus-smoke.sh`.

### Wave 0 Gaps
- [ ] `tests/fixtures/edid/samsung-ls34a650u.bin` (hex above) and a few upstream hex fixtures (DisplayID, tiled)
- [ ] `tests/fixture_builder.rs`: `write_drm_connector`, `link_drm_typec`, `write_partner_dp`
- [ ] Golden scenarios: `display_hdmi_monitor` (HDMI + eDP panel excluded), `dp_altmode_pin_c_display_via_link` (lanes 4 + `via` from `typec_connector`), `dp_altmode_pin_d_heuristic_join` (lanes 2 + heuristic `via`), `dp_altmode_pin_advertised_only` (no lanes)
- [ ] CI matrix entry `--features drm`; AGENTS gate line `cargo test --features drm`

## Security Domain

`security_enforcement` is not set in `.planning/config.json` (absent = enabled).

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | — |
| V3 Session Management | no | — |
| V4 Access Control | yes (local) | No privilege escalation: open `/dev/dri/cardN` with the caller's rights only, drop DRM master, never root; skip `/dev` entirely on replay roots |
| V5 Input Validation | yes | EDID bytes are attacker-controllable (a malicious monitor/adapter): bounded reads (`read_bytes` 64 KiB cap), checked indexing, no panics, ASCII-only name decode, `term()` escaping in text, D-Bus `identity.product` as untrusted text |
| V6 Cryptography | no | — |
| V8 Data Protection | yes | EDID serials (bytes 12-15, 0xFF descriptor) never stored, printed or published (D-06, T-02-02); fixtures zeroed |

### Known Threat Patterns for this stack

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Crafted EDID crashes the daemon (panic on index/overflow) | Denial of service | Pure no-panic parser + prefix/random/oversize tests (D-04) |
| Crafted monitor name with escapes/bidi | Spoofing/Tampering of terminal output | Existing `term()` escaping; upstream 0xFC decode stops at first non-printable |
| ioctl memory safety (kernel writing past our buffers) | Tampering | Counts 0 for encoders/props, 1 for modes with a 1-element buffer; `repr(C)` + size asserts |
| Holding DRM master blocks the compositor | Denial of service | `DROP_MASTER` after open, short-lived fd |
| Serial number leakage via JSON/D-Bus/fixtures | Information disclosure | Parse-to-nothing, zeroed fixtures, no `--capture-sysfs` of `class/drm` (deferred) |

## Sources

### Primary (HIGH confidence)
- whatcable `origin/main` @ 96c118e2: `Sources/WhatCableCore/Display/*.swift` (all files sized and the parsers/diagnostic read), `THIRD_PARTY_NOTICES.md`, `LICENSE`, `data/edid-timings/*.csv`
- Linux master (7.4-rc6) via raw.githubusercontent.com/torvalds/linux: `drivers/gpu/drm/drm_sysfs.c`, `drm_connector.c`, `drm_crtc.c`, `drm_modes.c`, `drm_ioctl.c`, `drm_auth.c`, `drivers/usb/typec/altmodes/displayport.c`, `Documentation/ABI/testing/sysfs-driver-typec-displayport`
- `/usr/src/linux-headers-7.0.0-44/include/uapi/drm/{drm.h,drm_mode.h}`
- libc 0.2.186 source and CHANGELOG (cargo registry)
- Host probes: `/sys/class/drm`, EDID decode, ctypes KMS probe, `getfacl /dev/dri/card1`
- usbeehive worktree source (files and lines cited in the seams table)

### Secondary (MEDIUM confidence)
- [patchew: drm/sysfs: Link DRM connectors to corresponding Type-C connectors v4](https://patchew.org/linux/20221108185004.2263578-1-wonchung@google.com/)
- [LKML v6 reply: merged to drm-misc-next](https://lkml.iu.edu/hypermail/linux/kernel/2304.3/05204.html)
- [LKML: drm/sysfs: Expose DRM connector id](https://lists.openwall.net/linux-kernel/2023/04/28/842)

### Tertiary (LOW confidence)
- Kernel version of first `connector_id` release (inferred from merge date)

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH - no new crates; libc API checked in source
- Architecture: HIGH - every seam read in the worktree; join link confirmed in kernel source
- Kernel/ioctl facts: HIGH - headers + source + live probe
- Verdict thresholds and top-mode rule: MEDIUM - judgment calls, flagged as Open Questions 1-3
- Pitfalls: HIGH - each tied to code or a probe

**Research date:** 2026-12-07
**Valid until:** 2027-01-06 (kernel DRM/Type-C sysfs is stable; upstream whatcable moves fast, re-check `origin/main` before porting)
