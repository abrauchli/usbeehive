---
phase: 05-thunderbolt-link-data-link-verdict-and-cable-trust
reviewed: 2026-12-07T00:00:00Z
depth: standard
files_reviewed: 41
files_reviewed_list:
  - src/datalink.rs
  - src/trust.rs
  - src/usbids.rs
  - src/fingerprints.rs
  - src/emarker_silicon.rs
  - src/thunderbolt.rs
  - src/topology.rs
  - src/cable.rs
  - src/pd.rs
  - src/typec.rs
  - src/verdict.rs
  - src/output.rs
  - src/main.rs
  - src/lib.rs
  - src/bin/usbeehived.rs
  - src/summary/mod.rs
  - src/summary/context.rs
  - src/summary/thunderbolt.rs
  - src/summary/typec.rs
  - src/summary/usb.rs
  - src/sysfs/reader.rs
  - src/sysfs/thunderbolt.rs
  - src/sysfs/typec.rs
  - src/sysfs/capture.rs
  - src/sysfs/manager.rs
  - src/dbus/emit.rs
  - src/dbus/v5.rs
  - src/dbus/v6.rs
  - src/dbus/v6/cable.rs
  - src/dbus/v6/identity.rs
  - src/dbus/v6/link.rs
  - src/dbus/v6/topology.rs
  - src/dbus/v6/trust.rs
  - examples/cable_info.rs
  - tests/golden.rs
  - tests/fixture_builder.rs
  - tests/dbus_v6_interface.rs
  - .planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-01-SUMMARY.md
  - .planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-02-SUMMARY.md
  - .planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-03-SUMMARY.md
  - .planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-04-SUMMARY.md
  - .planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-05-SUMMARY.md
findings:
  critical: 1
  warning: 5
  info: 5
  total: 11
status: issues_found
---

# Phase 5: Code Review Report

**Reviewed:** 2026-12-07
**Depth:** standard
**Files Reviewed:** 41 (source and test code; golden data files only sanity-checked)

## Summary

The phase is well built in the places the brief singles out as risky:

- **Thunderbolt `key` file:** it is never opened. `read_all_attrs_except(path, PRIVATE_ATTRS)` skips it by name before any read, `key_present` uses an existence check only, and capture strips the same list (including inside `usb4_portN`).
- **Devices5 freeze:** no `*.model.json` golden and no `tests/dbus_interface.rs` change since `f19f754`. Every new `DeviceSummary` field is `#[serde(skip)]`. `ListDevices`, `SnapshotJson`, `DeviceCount`, `Refresh` and `plan_v5` all filter on `is_devices5_id`.
- **Route parsing:** `parse_tb_route` is checked (digits only, at most 16 hex digits, no overflow). `tb_parent_route` shifts at most 56 bits. The parent walk in `chain_end` terminates.
- **`usb.ids` and fingerprints readers:** both are size-capped (8 MiB and 4 MiB). They use metadata-first regular-file checks and a bounded read. Invalid UTF-8 is replaced, not refused. Parsing is panic-free on multi-byte input. The CLI text path escapes names through `term()`.
- **Sysfs reads:** new Thunderbolt and Type-C reads all go through `src/sysfs/reader`. The only direct `std::fs` use is the non-sysfs `usb.ids` and fingerprints readers.

Defects found, in order of weight:

- **Verdict logic (CR-01, WR-01, WR-02, WR-05).** The USB cable ceiling guesses a second lane even when the kernel says the link has one lane. On a live Thunderbolt link the cable ceiling is floored to the active rate. The power-based "proven" proof reads the sink's requested current. A `proven` grade hides warnings from the verdict envelope. Together these let a cable whose e-marker contradicts the link be graded green "proven", and make the verdict toggle with battery state.
- **Output (WR-03, WR-04).** Names from `usb.ids` and the fingerprints file are not filtered for control characters on the D-Bus path. A Thunderbolt 3 (generation 3) router is labeled "USB4 ... (Thunderbolt 4 class)".

## Critical Issues

### CR-01: Cable ceiling infers two lanes whenever the rate exceeds one lane, overriding a known `rx_lanes == 1`

**File:** `src/datalink.rs:300-304` (lane choice at line 302; test pinning the behavior at lines 1279-1283)
**Issue:** `cable_ceiling_mbps` uses `lanes = if rx_lanes >= 2 || active > rate { 2 } else { 1 }`.

- The kernel sets `rx_lanes` to 1 for every SuperSpeed device and 2 only for Gen x2. A value of 1 is therefore a known single lane, not an unknown one.
- A Gen 2x1 device linked at 10 Gbps over a cable whose e-marker says USB 3.2 Gen 1 (5 Gbps) gets `rate = 5000`. Since `active (10000) > 5000`, the code assumes 2 lanes and returns a ceiling of 10000.
- The result is that the contradiction between the e-marker (5G per lane, single lane) and the link (10G over one lane) is erased. `classify` returns `Fine`, not `cable_contradicts_active`.
- `trust::proven_speed` then grades the cable `proven` ("negotiated 10 Gbps over this cable meets its rating"), shown green, for a cable whose own e-marker says half that.
- This is the exact case `cable_contradicts_active` exists for. Only a link above `2 * rate` (Gen 2x2 over Gen 1) can still trigger it.
- The unit test `cable_ceiling_counts_the_lanes_in_use` asserts the wrong behavior for `(Usb32Gen1, 10_000, rx_lanes = 1) -> 10_000`, so the suite cannot catch it.

**Fix:** treat `rx_lanes` as authoritative when it is known, and infer only when it is 0 (unknown):
```rust
let per_lane = |rate: u32| {
    let lanes = match rx_lanes {
        0 => if active > rate { 2 } else { 1 }, // unknown: infer
        1 => 1,                                 // known single lane
        _ => 2,
    };
    rate.checked_mul(lanes)
};
```
Change the test row to expect `Some(5000)` for `(Usb32Gen1, 10_000, 1)`. Add a table row and a golden for a Gen 2x1 device on a Gen 1 cable expecting `cable_contradicts_active`. Note that `assess_router` passes the Thunderbolt `rx_lanes` (bonded lanes, 2) into the same function. That is a different lane concept, so pass 0 there or add a Thunderbolt-specific path.

## Warnings

### WR-01: Live-Thunderbolt cable flooring hides contradictions and makes `proven` tautological

**File:** `src/datalink.rs:223-229` (the flooring), `src/trust.rs:371-379` (`proven_speed`)
**Issue:** When `p.live_tb` is true and the cable ceiling is meaningfully below the active rate, the cable ceiling is silently replaced by `active`.

- This is intended for TBT3 cables whose e-marker reads Gen 2.
- It also applies to a USB 2.0 e-marker (480) on a 40 Gbps link, and to a USB4 Gen 3 (40G) cable on an 80 Gbps TB5 link.
- Rule 4 (`cable_contradicts_active`) is disabled for all Thunderbolt links (`!p.live_tb`).
- The floored value flows into `ceilings.cable`, so `proven_speed` always passes (`active >= rated`) and the cable is graded `proven`.
- The published `cable_max_mbps` fact, the CLI JSON `cableMaxMbps` and Devices6 `link.cable_max_mbps` then report the active rate as the cable's rating, not what the e-marker claimed.
- Any e-marked cable on any live Thunderbolt link is therefore "proven", whatever its e-marker says.

**Fix:**
- Keep the e-marker figure in the stored ceilings. Apply the floor only for the comparison inside `classify`.
- Allow the floor only when a TBT3-style explanation exists, for example when the e-marker is exactly Gen 2 and the router is generation 3, or when the TBT3 mode VDO was read.
- Otherwise let rule 4 run for Thunderbolt too.
- Make `proven_speed` use the e-marker figure, not the floored one.

### WR-02: "Proven by power" uses the sink's requested current, so the grade depends on load and flaps

**File:** `src/trust.rs:383-390` (`proven_power_mw`), `src/typec.rs:122-145` (`negotiated_power_mw`)
**Issue:** `negotiated_power_mw` is `voltage_now * current_now`. Its own doc says `current_now` is the operating current the sink put in its RDO and that a battery-limited sink "may request far less than the contract allows".

- Whether a 100 W cable is `proven` therefore depends on how much the laptop is asking for at that moment.
- As the battery tops off, the state moves `proven` -> `clean`/`warned`, so the `cable_trust` verdict is raised and cleared on charge state. That is the poll-jitter churn the state fingerprint tries to avoid, here sent as `VerdictChanged` signals on Devices6.
- It is also weak evidence. The source caps the contract to the cable's own e-marker, so reaching the rated power says nothing about the cable's physical ability. A cloned e-marker claiming 5 A earns a green "proven".

**Fix:**
- Prefer dropping the power proof. If it is kept, use the static contract (the selected PDO with `current_max_ua` and the active-PDO index) instead of the instantaneous request.
- Say in the text that this is a contract, not a test of the cable.
- Make it unable to override a `warned` state.

### WR-03: `usb.ids` and fingerprint names are not filtered for control characters; a NUL breaks the D-Bus message

**File:** `src/usbids.rs:95-105` (`vendor_line`), `src/fingerprints.rs:112-115` (`name`), consumed by `src/dbus/v6/identity.rs:44-47` and `src/dbus/v6/cable.rs` (`vendor`, `fingerprint_name`)
**Issue:** Both parsers bound the name length (128 characters) but accept any characters.

- `String::from_utf8_lossy` keeps U+0000, and JSON `"\u0000"` decodes to a NUL.
- The name goes straight into a D-Bus `s` value (`put("vendor", ...)`). zvariant 5.9 does not reject interior NULs when serializing a string, and a D-Bus peer treats such a message as malformed.
- A poisoned file (an explicit `USBEEHIVE_USB_IDS` or `USBEEHIVE_CABLE_FINGERPRINTS` path, or the user-writable fingerprints file) can therefore break `ListDevices`/`GetAll` or get the daemon disconnected.
- These are the first file-sourced strings that can contain NUL (sysfs strings cannot).
- The CLI text path is safe (`term()`); the D-Bus and CLI-JSON paths are not.
- Escaped bidi controls, ANSI and C1 characters also pass through to D-Bus consumers unchanged.

**Fix:** reject names containing any control character at parse time:
```rust
if name.chars().any(char::is_control) { return None; }
```
Apply it in `vendor_line` and in `fingerprints::row`. Optionally also drop bidi override characters (U+202A-U+202E, U+2066-U+2069).

### WR-04: A Thunderbolt 3 (generation 3) router is labeled "USB4 ... (Thunderbolt 4 class)"

**File:** `src/thunderbolt.rs:157` (label), `src/thunderbolt.rs:171-182` (`tb_class`); visible in `tests/golden/tb_dock_gen3_40g.tree.txt`
**Issue:** `tb_class` decides from the lane speed alone for generations 3 and 4.

- A generation 3 dock at 2 x 20 Gb/s is a TBT3-only router, not USB4. The golden output reads "Thunderbolt link: 2 x 20 Gb/s (USB4 40 Gbps (Thunderbolt 4 class))" under the headline "TB3 Dock".
- A generation 3 router at 10 Gb/s per lane reads "USB4 20 Gbps class".
- This tells the user a Thunderbolt 3 device is USB4/Thunderbolt 4. The module doc itself states that `generation == 3` is TBT3-only.
- The spec token (`gen3_class`) may stay; only the English label is wrong.

**Fix:** make the label generation-aware. For generation 3 use "Thunderbolt 3 (40 Gbps) class". Keep "USB4 ... class" for generation 4 and for peers (generation 0). Update the affected goldens.

### WR-05: `proven` overrides `warned` and the verdict envelope then reports no warnings

**File:** `src/trust.rs:352-364` (state assignment), `src/trust.rs:514-522` (`Verdict::severity`/`culprit`), `src/trust.rs:526-543` (producer facts)
**Issue:** After flags are graded, a proof sets `report.state = Proven` even when `warnings() > 0`. Examples: `vid_unknown`, `reserved_bits`, `invalid_vdo_version`.

- For `Proven`, the producer emits only `proven_*` and `cable_max_mbps` facts, with no `notes_count` or `warnings_count`.
- Severity is `Info` and culprit is `None`.
- A Devices6 client that reads only the verdict sees a clean green cable with `culprit none` while the same cable has warning-level flags.
- The flags appear only in the free-text `detail` and in `trust.flags`.
- Precedence `proven > warned` is a locked decision (D-15), but the envelope should still carry the counts.

**Fix:** always emit `notes_count` and `warnings_count` in the facts. Consider holding the state at `Warned` when a decode-kind or `reserved_bits` warning is present. If `Proven` is kept, set the verdict severity to at least `Notice` when `warnings() > 0`.

## Info

### IN-01: Stale harness comment says nothing reads `USBEEHIVE_USB_IDS`

**File:** `tests/golden.rs:30-33`
**Issue:** The module doc says "Nothing reads that variable yet: it is a harness pin for the planned `usb.ids` reader (LINK-07)". The reader exists since 05-05.
**Fix:** reword, and mention `USBEEHIVE_CABLE_FINGERPRINTS`, which `run_cli` now also pins.

### IN-02: New unit tests use predictable shared-temp names instead of the repo's `TmpDir` helper

**File:** `src/usbids.rs:321,335`, `src/fingerprints.rs:270`, `src/dbus/v6.rs:467`
**Issue:** These tests build paths like `/tmp/usbeehive-usbids-<pid>` with `create_dir_all`/`remove_dir_all`.

- Names are guessable in a shared directory.
- Cleanup is skipped if an assert fails first, leaving stale directories.
- `remove_dir_all` on a pre-existing directory with the same pid-based name is the hazard the `tempdir_lite::TmpDir` helper (used elsewhere) avoids.

**Fix:** use `sysfs::reader::tempdir_lite::TmpDir`.

### IN-03: `usb.ids` loader gives up on an oversized first candidate instead of trying the next

**File:** `src/usbids.rs:154-166` (`usb_ids_path`), `src/sysfs/manager.rs` (`with_system_names`)
**Issue:**

- `usb_ids_path` returns the first path where `is_file()` is true. If that file exceeds the 8 MiB cap or is unreadable, `load` returns `None` and no later candidate is tried.
- Relative `XDG_DATA_DIRS` entries are accepted and resolve against the current directory. `fingerprints_path` correctly ignores a relative `XDG_DATA_HOME`, so the two readers disagree.

**Fix:** filter relative entries (`d.starts_with('/')`) and try each candidate until `load` succeeds.

### IN-04: Fingerprint hex strings accept a sign, and the name line does not say it is a claim

**File:** `src/fingerprints.rs:101-103` (`number`), `src/output.rs` (`write_trust`, "Cable fingerprint: {name}")
**Issue:**

- `u64::from_str_radix("+ff", 16)` succeeds, so `"0x+ff"` is accepted as a number. The documented grammar is `"0x"` plus hex digits.
- The CLI prints "Cable fingerprint: NAME" for a match on the e-marker's own VID/PID/XID claims. A cloned e-marker is then named as the genuine product. The data model correctly says "a name only", but the line should read like a claim, as the XID line does ("Cable claimed XID").

**Fix:** require `hex.bytes().all(|b| b.is_ascii_hexdigit())` before parsing. Word the line as "Cable matches fingerprint: NAME (by its own VID/PID)".

### IN-05: Generation 4 device ceiling is domain-wide, so a USB4 v1 router behind a TB5 hop reads 80 Gbps

**File:** `src/datalink.rs:479-486`
**Issue:** `lane_40g_seen` is true if any router in the domain reports a 40 Gb/s lane. `ceiling(end)` then gives every generation 4 router, including a USB4 v1 (40 Gbps) device at the end of a chain behind a TB5 dock, an 80 Gbps ceiling. A multi-hop `device_limit`/`Fine` call then rests on a wrong number. Evidence is only a unit-level assumption; hardware UAT is pending.
**Fix:** use the router's own `rx_lane_speed_mbps` (or the speed seen on its own link) for its ceiling, and use the domain-wide flag only for the host router, which has no speed attribute.

---

_Reviewed: 2026-12-07_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
