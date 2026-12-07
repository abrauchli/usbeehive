---
phase: 01-golden-harness-and-decode-fixes
reviewed: 2026-12-07T00:00:00Z
depth: standard
files_reviewed: 19
files_reviewed_list:
  - src/cable.rs
  - src/dbus.rs
  - src/lib.rs
  - src/main.rs
  - src/output.rs
  - src/pd.rs
  - src/summary.rs
  - src/sysfs/capture.rs
  - src/sysfs/mod.rs
  - src/sysfs/reader.rs
  - src/sysfs/typec.rs
  - src/typec.rs
  - tests/capture.rs
  - tests/golden.rs
  - tests/fixture_builder.rs
  - tests/typec_pd_scenarios.rs
  - Cargo.toml
  - .github/workflows/ci.yml
  - tests/golden/usb.ids
findings:
  critical: 1
  warning: 4
  info: 5
  total: 10
  necessity: 2
status: issues_found
---

# Phase 1: Code Review Report

**Reviewed:** 2026-12-07
**Depth:** standard
**Files Reviewed:** 19
**Status:** issues_found

## Summary

Reviewed the Phase 1 diff (`f3a265bb..HEAD`): the cable/VPD/ID-header decoders, cable classification, altmode and
product-ID readers, the terminal escaping helper, the `--capture-sysfs` walker and the golden harness. Checked
the bit layouts against the kernel `pd_vdo.h` layouts and USB-PD R3.x tables. `cargo test --test golden --test
capture`, `cargo clippy --all-targets -D warnings` and `cargo fmt --check` all pass. I also ran the built binary
against hand-made source trees to confirm the capture findings below.

Decode correctness holds up. These layouts check out:
- Passive and active PD 3.x Cable VDO (bits 8..7 and 4..3 reserved on passive, SBU and SOP'' on active).
- The PD 2.0 layout, VPD VDO bits 16..15, 14 and 12..0, and the ID Header UFP and DFP tables.
- Product VDO bits 31:16 for the PID.
- The partner altmode location and the `yes`/`no` `active` attribute.

The decoders are total: no `u32`, kind or revision input panics, and the sysfs readers return `None` or a
zero-padded VDO instead of panicking.

The weak area is the capture command. It promises that identifiers and network addresses never enter a capture,
and that links leaving the root are skipped. Both promises are broken in ways I reproduced. The golden harness
also pins a "usb.ids" input that nothing reads.

## Critical Issues

### CR-01: Capture copies every `class/power_supply` entry, leaking Bluetooth peripheral MAC addresses

**File:** `src/sysfs/capture.rs:90`, `src/sysfs/capture.rs:337`, `src/sysfs/capture.rs:444-466`
**Issue:** The module docs (lines 3-5, 21-23) say the capture copies "exactly the attributes and links the
enumerators … read" and that "network addresses … never enter a capture". The only enumerator that touches
`class/power_supply` is `read_ucsi_power_supply` (`src/sysfs/typec.rs:81`), which reads
`ucsi-source-psy-<controller><n>` only. `Kind::PowerSupply` mirrors every entry in the directory instead.

On a machine with a Bluetooth HID peripheral (keyboard, mouse, headset), the kernel creates
`class/power_supply/hid-<BT MAC>-battery`. It is a link to
`devices/virtual/misc/uhid/<bus:vid:pid.N>/power_supply/hid-<BT MAC>-battery`.

Reproduced: a source tree with `hid-ec:3a:11:22:33:44-battery` (`uevent`, `serial_number`, `model_name`) captured
the MAC address three times:
- in the directory name under `class/power_supply/`;
- in the canonical `devices/virtual/misc/uhid/.../power_supply/` path;
- in the retained `uevent` (`POWER_SUPPLY_NAME=hid-…-battery`; only the serial line is stripped).

The capture command exists to produce files users attach to issues, so this leaks a personal identifier that the
docs say is excluded. Laptop batteries (`BAT0`: `model_name`, `manufacturer`, `capacity`) are also copied
although nothing reads them.

**Fix:** Limit the power-supply whitelist to what the reader consumes, and keep the stripped-serial handling for
that subset only:
```rust
Kind::PowerSupply => {
    // Only the UCSI source PSYs are read (sysfs/typec.rs::read_ucsi_power_supply).
    if name.starts_with("ucsi-source-psy-") { self.power_supply(src, rel) } else { Ok(()) }
}
```
Apply the same name filter in `tree()` before `self.link()`, so the class link and the device path are not
created for skipped entries. Add a test with a `hid-…-battery` entry and assert that neither the name nor the
canonical path appears in the capture. Correct the module docs.

## Warnings

### WR-01: USB BOS Container ID (a per-unit UUID) is retained while `serial` is stripped

**File:** `src/sysfs/capture.rs:25-27`, `src/sysfs/capture.rs:361`
**Issue:** `usb_device` copies `bos_descriptors` byte for byte. The doc comment justifies keeping the Container
ID as "a per-device UUID, not a serial". USB 3.x defines the Container ID descriptor as the UUID identifying the
device instance, and it is unique per physical unit. That is the same property that makes `serial` identifying,
so a capture shared in a public issue can still be linked back to one physical device. The live capture I ran
kept 6 `bos_descriptors` files.

**Fix:** Zero the 16-byte UUID when copying. The container ID capability is `bDevCapabilityType == 0x04` inside
the BOS blob. The `usb_bos_container_id` property then differs on replay, like `serial`, so record it as an
intentional capture change next to the serial redaction. If keeping it is deliberate, say so in the `--help` text
and the README rather than only in a source comment.

### WR-02: The lexical in-root check for relative links is unsound, so a captured link can resolve outside the capture

**File:** `src/sysfs/capture.rs:244-249`, `src/sysfs/capture.rs:485-501`
**Issue:** `link()` accepts a relative link text if `resolve_lexically(parent_rel, &text)` stays above empty,
which collapses `..` without looking at the filesystem. The module docs promise that "links that would resolve
outside [the destination] are skipped". The check ignores that an earlier component of the text can itself be a
recreated symlink.

Reproduced with two devices:
- `B/port -> ../../../..` (lexically resolves to the root, accepted);
- `A/port -> ../B/port/../../..` (lexically `bus/usb`, accepted).

In the capture, `readlink -f A/port` resolves to a directory above the capture directory. The replay readers
then follow `A/port/...` outside the capture. Real sysfs does not produce this shape, but captures are meant to
be passed between people and replayed with `--sysfs-root`, so a hostile source tree or capture is in scope for
"path traversal / symlink safety".

**Fix:** After creating each link, verify it with the filesystem. Canonicalize the new link's path, remove the
link, and count a skip if the result is not under the canonical destination:
```rust
let resolved = reader::canonicalize(&path);
if !resolved.is_some_and(|r| r.starts_with(&self.dest_canon)) { /* remove_file + skipped */ }
```
Dangling-but-in-root links (such as `driver`) need a lexical-only fallback, because `canonicalize` fails on
them. Alternatively, reject any relative text containing a `..` that follows a `Normal` component. The captured
kernel links only ever have leading `..` runs.

### WR-03: The golden harness pins a `usb.ids` and sets `USBEEHIVE_USB_IDS`, but nothing reads either

**File:** `tests/golden.rs:105`, `tests/golden.rs:119`, `tests/golden/usb.ids`, `AGENTS.md:123`
**Category:** necessity
**Issue:** The cargo-culted guard is a phantom requirement. D-03 asked for "a pinned mini `usb.ids`" injected
into the renderers. `rg USBEEHIVE_USB_IDS src` has no matches, and `usbeehive` has no code path that opens a
`usb.ids` file. The vendor database is the compiled-in `vendor.rs` table. `product_db` comes from udev hwdb
(`src/sysfs/usb.rs:167`), and `udev::Device::from_syspath` fails on a `/tmp` fixture root, so the field is empty
regardless of the host.

The goldens are host-independent for that reason, not because of the variable. A reader of `tests/golden.rs` and
`AGENTS.md` ("cleared environment and the pinned `tests/golden/usb.ids`") believes a host database is
neutralized when nothing enforces it. If `product_db` is ever read from a fixture path, or a `usb.ids` loader is
added, the harness will silently depend on the host.

**Fix:** Remove `tests/golden/usb.ids`, the `INPUT_FILES` entry and the `.env("USBEEHIVE_USB_IDS", …)` call.
Fix the `AGENTS.md` and module-doc text to say that host independence comes from the compiled-in vendor table and
the udev lookup failing on fixture paths. Optionally add a golden assertion that `product_db` is absent.

### WR-04: Dead `Undefined` filter in the partner subtitle precedence

**File:** `src/summary.rs:896-899`
**Category:** necessity
**Issue:** The guarded state cannot occur. The code is
`hdr.ufp_product_type.filter(|t| *t != ProductType::Undefined).or(hdr.dfp_product_type)`. `ufp_product_type` is
produced only by `ufp_from_bits` (`src/pd.rs:314-324`), which returns `Some(Hub..Vpd)` or `None` and never
`Some(Undefined)`. The `.filter` is a no-op, and the test `defined_ufp_type_wins_over_dfp_type` passes without
it. The trailing `.unwrap_or(Undefined)` is the only place `Undefined` is needed.

**Fix:**
```rust
let product_type = hdr.ufp_product_type.or(hdr.dfp_product_type).unwrap_or(ProductType::Undefined);
```

## Info

### IN-01: The reserved-bits trust flag cannot fire for a passive cable on a controller that reports no cable revision

**File:** `src/pd.rs:393-399`, `src/pd.rs:414-418`
**Issue:** With `rev == None` and a passive cable, any set bit in 8..7 selects the PD 2.0 layout, so
`reserved_bits_set` is false by construction. UCSI controllers older than 2.1 report no cable revision (see the
`PdRevision::parse` docs), and that is the main laptop population. On those machines `cable.trust.reserved_bits`
is permanently off for passive cables, which is the intended D-08 trade-off. Nothing in the UI or docs says so.

The heuristic also treats a cable that sets only bits 10 or 9 (SSTX2/SSRX1 directionality in PD 2.0) as PD 3.x,
and reads them as "50 V". The effect is bounded because power is still capped at 100 W without bit 17.

**Fix:** Document in the `cable.trust.reserved_bits` description (README or CHANGELOG) that it needs a known PD
3.x revision. Optionally widen the unknown-revision inference to bits 10..7.

### IN-02: A VPD is labeled "Cable type: passive", "Cable vendor" and can raise the zero-VID cable note

**File:** `src/cable.rs:158-167`, `src/summary.rs:1031-1045`, `tests/golden/vpd_identity.list.txt`
**Issue:** The VPD branch returns early, leaving `is_passive`/`is_active` from the kernel string. The golden
(`vpd_identity.list.txt`) shows both "Cable type: passive" and "VCONN-powered device on the cable path (not a
cable)". `cable_vendor` and the `cable.trust.zero_vid` / `vid_unknown` flags also still render for a device that
is explicitly not a cable.

**Fix:** For a VPD, skip `cable_type` and the cable trust flags (or relabel them "VPD vendor"), and add a
`vpd` assertion in `vpd_identity_decodes_as_vpd_not_cable` for `trust`.

### IN-03: The terminal escape set is narrower than "invisible or reordering characters", and `\u{..}` is not unambiguous

**File:** `src/output.rs:26-37`
**Issue:**
- The set follows upstream WhatCable: C0, C1 and the bidi controls. It leaves raw U+2028 and U+2029, U+2060..2064
  and U+206A..206F (deprecated formatting), U+FEFF, U+00AD, and the tag block U+E0000..E007F. Tag characters can
  smuggle invisible ASCII into a product string.
- The backslash is not escaped, so a device string that literally contains `\u{1B}` is indistinguishable from an
  escaped ESC.
- `--json` leaves U+009B and the bidi marks raw (serde escapes only below U+0020), so `usbeehive --json` printed
  to an 8-bit-capable terminal can still carry a C1 CSI. The decision (D-15) says JSON is unchanged, so this is
  recorded rather than reported as a defect.

**Fix:** Add U+2028/2029, U+206A..206F, U+FEFF and U+E0000..E007F to `needs_escape`, and escape `\` as `\\` (or
document the ambiguity). Keep `is_marked_control` in `tests/golden.rs` in sync.

### IN-04: `cable_max_watts` reports 144 W for an EPR-capable 3 A cable, and trusts bit 17 under PD 3.0

**File:** `src/pd.rs:445-449`, `src/pd.rs:825`
**Issue:** EPR-capable cables must be 5 A, so `Some(50) + epr + ThreeAmp = 144` is a combination the spec
excludes, and the test pins it as correct. Bit 17 is read whenever the layout is PD 3.x, including `rev == 3.0`,
where the EPR bit is not yet defined and a stray bit becomes a 240 W claim. Together with the 240 W figure this
can overstate cable power on malformed e-markers. The fix is a one-line policy choice (D-09 already awaits user
confirmation).

**Fix:** Require `current == FiveAmp` for the EPR branch, and consider `epr_capable = bit(17) && rev >= 3.1`.
Otherwise leave a comment that the combination is accepted deliberately.

### IN-05: Capture leaves a partial directory on error, and non-UTF-8 names are lossy-converted

**File:** `src/main.rs:101-109`, `src/sysfs/capture.rs:353`, `src/sysfs/reader.rs:224`
**Issue:**
- On a mid-walk write failure, `run_capture` exits 2 and leaves the partial tree. The next attempt then fails
  with "not empty" until the user deletes it by hand. This is documented in the `capture_into` rustdoc, but the
  CLI message does not say so.
- `entries()` converts names with `to_string_lossy`, and `files()` writes to `rel.join(&e.name)`. Two sibling
  entries with different invalid UTF-8 bytes collide on the same `U+FFFD` name. `write_file` swallows the
  `AlreadyExists` that results, so one attribute is silently dropped. Real sysfs names are ASCII, so this only
  matters for a hostile or fuzzed source root.

**Fix:** Print "partial capture left in DIR; remove it before retrying" in the CLI failure path (or remove a
directory the command created). In `entries`, skip non-UTF-8 names and count them as skipped.

---

_Reviewed: 2026-12-07_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
