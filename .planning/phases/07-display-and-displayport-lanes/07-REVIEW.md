---
phase: 07-display-and-displayport-lanes
reviewed: 2026-12-08T02:11:04Z
depth: standard
files_reviewed: 41
files_reviewed_list:
  - .github/workflows/ci.yml
  - Cargo.toml
  - src/bin/usbeehived.rs
  - src/dbus/emit.rs
  - src/dbus/v5.rs
  - src/dbus/v6.rs
  - src/dbus/v6/display.rs
  - src/dbus/v6/identity.rs
  - src/dbus/v6/topology.rs
  - src/dbus/v6/typec.rs
  - src/display.rs
  - src/edid/base_block.rs
  - src/edid/cta.rs
  - src/edid/displayid.rs
  - src/edid/displayid_timing.rs
  - src/edid/established.rs
  - src/edid/formulas.rs
  - src/edid/mod.rs
  - src/edid/mode.rs
  - src/edid/no_panic.rs
  - src/edid/tables.rs
  - src/edid/test_vectors.rs
  - src/edid/walker.rs
  - src/lib.rs
  - src/output.rs
  - src/summary/mod.rs
  - src/summary/typec.rs
  - src/summary/usb.rs
  - src/sysfs/capture.rs
  - src/sysfs/drm.rs
  - src/sysfs/kms.rs
  - src/sysfs/manager.rs
  - src/sysfs/mod.rs
  - src/sysfs/reader.rs
  - src/sysfs/typec.rs
  - src/topology.rs
  - src/typec.rs
  - src/verdict.rs
  - tests/capture.rs
  - tests/dbus_v6_interface.rs
  - tests/fixture_builder.rs
  - tests/golden.rs
findings:
  critical: 0
  warning: 5
  info: 5
  total: 10
  necessity: 0
status: issues_found
---

# Phase 7: Code Review Report

**Reviewed:** 2026-12-08T02:11:04Z
**Depth:** standard
**Files Reviewed:** 41
**Status:** issues_found

## Summary

I reviewed the phase 7 diff (`ac5b8a2..HEAD`, goldens excluded): the KMS live-mode reader, the DRM connector reader and display join, the EDID parser port, the display verdict, the Devices5 isolation and the Devices6 display and lane keys.

What holds up:

- **KMS layouts and ioctls.** The `kms.rs` struct layouts match `drm_mode.h`: 68, 80, 20 and 104 bytes, with checks at compile time. The request numbers are correct. `GETCONNECTOR` always runs with `count_modes = 1` and a one-mode scratch buffer, and with zero encoder and property counts. Against the kernel's `drm_mode_getconnector` copy conditions, the kernel can never write past the memory handed to it and never forces a probe. `card_path` lets only `card<digits>` reach `/dev`. A replayed root never reaches the ioctl path, because `live_mode_for` checks the root first and compares path components, so `/sys/` counts as `/sys`.
- **EDID parsers.** The serial bytes 12-15 and the 0xFF descriptor are never decoded. DisplayID product-ID blocks are skipped, and `DrmConnector` keeps only parsed facts. I ran a separate fuzz harness with overflow checks on: 300k random 1-4 block EDIDs with forced CTA and DisplayID tags and biased descriptors. It produced no panic, and every walker loop makes progress.
- **Devices5.** `tests/dbus_interface.rs` is untouched. Every Devices5 list, count, JSON and signal path filters display entries.
- **Wording.** No display verdict wording names the cable.
- **Tests.** `cargo test --features drm --lib` passes: 514 tests.

What needs fixing:

- **Devices6 never signals display changes.** Display facts are left out of the change fingerprint, so Devices6 sends no `changed` event when they move.
- **`adapter_limit` can blame the wrong party.** Its culprit `adapter` can come from a guessed (heuristic) port join, or from a USB-C monitor that picked pin D itself.
- **The KMS read has an unhandled side effect.** Closing the card can trigger the kernel's last-close fbdev restore on a machine with no other DRM client.
- **A safe function can be handed bad pointers.** The safe `Kms::get_connector` passes whatever pointers it receives to the kernel.
- **One verdict summary can be false.** The below-maximum summary says "up to" when the live mode has more pixels than the top mode.

## Narrative Findings (AI reviewer)

## Warnings

### WR-01: A display entry never produces a Devices6 `changed` event: `display.*` is outside the state fingerprint

**File:** `src/sysfs/manager.rs:315-372` (with `src/display.rs:220-280`)
**Issue:** `state_fingerprint_with` hashes only `status`, power role, link speed, USB version, driver, active PDO, `FINGERPRINTED_PROPERTY_KEYS` and `transport.*`. A display summary always has `status: Connected`, empty or zero values in every other field, and only `display.*` properties. Its fingerprint is therefore constant for the life of the entry, and `diff()` never puts a `drm:` id in `state_changed`.

These changes all reach Devices6 clients with no `DevicesChanged kind=changed`:

- the live mode changes (`display.live_*`), or the live status changes from `not_permitted` to `not_driven`;
- the Type-C join appears or goes (`topology.via`, `dp_lanes`);
- a different monitor shows up on the same connector between two refreshes.

A client that caches `ListDevices` keeps stale data. Only a verdict code or severity change reaches it, through `VerdictChanged`, and two different `below_monitor_maximum` live modes do not change the code. Spec 8.2 says `changed` applies "the Devices5 fingerprint idea ... to the Devices6 sections", and the `display` section is one of them. Devices5 is not at risk here: `plan_v5` already drops `drm:` ids.
**Fix:** Fingerprint the stable display facts without the volatile float. For example, in `state_fingerprint_with`:
```rust
let display_fp = s.display.as_ref().map(|d| format!(
    "{}|{:?}|{:?}|{:?}|{}",
    d.live.status_token(),
    match d.live { LiveMode::Read { width_px, height_px, refresh_hz } =>
        Some((width_px, height_px, refresh_hz.round() as i64)), _ => None },
    d.top_mode.map(|m| (m.width_px, m.height_px)),
    d.typec_port_id, d.dp_lanes.unwrap_or(0),
)).unwrap_or_default();
```
Then append `display_fp` to the format string. Alternatively, add `display.connector`, `display.top_mode`, `display.live_mode`, `display.via` and a `display.live_mode_status` property to the fingerprinted keys. Add a `dbus_v6_interface` test showing that a live-mode change produces `state_changed`.

### WR-02: `adapter_limit` names an adapter from a guessed join or from a monitor's own pin choice

**File:** `src/verdict.rs:611-629`, `src/display.rs:197-200`, `src/topology.rs:320-328`
**Issue:** `dp_lanes` reaches the verdict from whichever port `typec_port_for_display` returns, including the step-3 heuristic. The heuristic's own doc (`topology.rs:323-328`) admits it "can still mis-join a native DisplayPort monitor to a USB-C DisplayPort partner whose monitor is off". The same doc then justifies this with "no verdict ever names the port as a culprit".

That justification does not hold. With a mis-joined pin-D port, a native DP monitor that the user simply runs below its top mode gets `adapter_limit` with `Culprit::Adapter`, a firm culprit token on Devices6 and JSON. Its detail text also says "sharing the connector with USB data".

Separately, when the Type-C partner is the monitor itself (a USB-C monitor with a USB hub that selects pin D), no adapter exists at all. D-13 requires the lane count to be "known to be 2". A heuristic join does not make it known.
**Fix:** Record how the join was made, and allow `adapter_limit` only on a kernel-proven join:
```rust
pub enum DisplayJoin { KernelLink, Heuristic }
// DisplayInfo { ..., typec_join: Option<DisplayJoin>, ... }
if d.dp_lanes == Some(2)
    && d.typec_join == Some(DisplayJoin::KernelLink)
    && t.pixel_clock_hz as f64 * 24.0 > TWO_LANE_HBR3_BPS { /* adapter_limit */ }
```
Otherwise fall back to `below_monitor_maximum` with culprit `unknown`. Correct the `topology.rs:327` doc sentence. Consider `Culprit::Unknown` with "the DisplayPort partner's lane choice" wording when the partner identity says it is a display rather than an adapter.

### WR-03: Every live read can trigger the kernel's last-close fbdev restore on a machine with no other DRM client

**File:** `src/sysfs/kms.rs:270-284`
**Issue:** The module doc promises that two rules keep the read from disturbing the display stack. It misses a third effect. When no other process has the primary node open, our `open` makes this process DRM master; the doc covers that. Our `close`, though, drops `dev->open_count` to 0, and the kernel's `drm_release` then calls `drm_lastclose` → `drm_client_dev_restore`, which makes the fbdev helper re-commit its console mode. This applies to a text-console or headless box, or one where the compositor has exited.

The daemon does this on every refresh triggered by `usb`, `typec` or `drm` uevents, with one open and close per connector. Usually the console is already showing that mode and the commit is a no-op. On some drivers a forced commit flickers or briefly re-lights a blanked console. Either way, this is exactly the kind of disturbance the module claims to avoid.

A successful `DROP_MASTER` is the signal this case happened: the open made us master, so no compositor holds the node. That result is ignored (`let _ =`).
**Fix:** Treat a successful `DROP_MASTER` as "no display server": return `LiveMode::NotDriven` or `Unknown` without the three reads. Keep at most one long-lived card fd per manager, so last-close happens once at exit instead of on every refresh. At minimum, document the last-close restore in the module doc and in the AGENTS.md `drm` feature row:
```rust
let became_master = unsafe { card.ioctl(DROP_MASTER, std::ptr::null_mut::<u8>()) }.is_ok();
if became_master {
    // No compositor holds the node; closing will run drm_lastclose (fbdev restore).
    return LiveMode::Unknown;
}
```
The read still pays one last-close in that case. Holding the fd open across refreshes is the only way to avoid it completely.

### WR-04: The safe trait method `Kms::get_connector` passes caller-supplied raw pointers to the kernel

**File:** `src/sysfs/kms.rs:170-205`
**Issue:** `fn get_connector(&mut self, c: &mut DrmModeGetConnector)` is a safe fn. Its soundness depends on `c.modes_ptr` and `c.count_modes` (and the encoder and property pointer/count pairs) describing live, writable memory. The SAFETY comment says the buffer is "owned by `read`", which is an invariant of the one current caller, not of the function. Any future safe caller in the module can build a `DrmModeGetConnector` with `count_modes: 4` and a one-element buffer, or a dangling `modes_ptr`, and the kernel will `copy_to_user` past it. That is memory corruption from safe code. `#![deny(unsafe_code)]` was relaxed for this module, so the encapsulation must hold on its own.
**Fix:** Make the boundary own the pointer invariants. Either mark the trait method `unsafe fn` with a `# Safety` section, or change the signature so the struct is built inside `Card`:
```rust
trait Kms {
    /// Returns the connector's current encoder id (0 = none).
    fn connector_encoder(&mut self, connector_id: u32) -> io::Result<u32>;
    ...
}
impl Kms for Card {
    fn connector_encoder(&mut self, connector_id: u32) -> io::Result<u32> {
        let mut scratch = [DrmModeModeinfo::default()];
        let mut c = DrmModeGetConnector { connector_id, count_modes: 1,
            modes_ptr: scratch.as_mut_ptr() as u64, ..Default::default() };
        // SAFETY: c and scratch are local and outlive the call; counts match buffers.
        unsafe { self.ioctl(GETCONNECTOR, &mut c) }?;
        Ok(c.encoder_id)
    }
}
```
The `Fake` test double keeps working against the new signature, and the "never a zero mode count" property then lives in one place.

### WR-05: `below_monitor_maximum` says the monitor goes "up to" a mode the live mode already exceeds

**File:** `src/verdict.rs:593-617`
**Issue:** `at_top` requires both `live_pixels >= top_pixels` and `live_refresh >= top_refresh - 1`. A live mode with more pixels but a lower refresh fails `at_top` and gets `Running 3840×2160 at 60 Hz; the monitor reports up to 3440×1440 at 100 Hz`. On the phase's own Samsung fixture, that is VIC 97, a mode the EDID declares. The summary reads as a false claim: the monitor does not top out at fewer pixels than it is showing. The same applies to a TV whose top mode is the 1080p preferred DTD while it runs 4K at 30 Hz (see IN-02). The `max_*` facts carry the same misleading framing on Devices6.
**Fix:** Split the case. When the live picture has at least as many pixels as the top mode but a lower refresh, word it as a refresh shortfall, for example `Running 3840×2160 at 60 Hz; the monitor's native picture runs 3440×1440 at up to 100 Hz`. Better still, compare the native picture explicitly: `width == top.width && height == top.height` for the refresh check, and anything else is "not the native picture". Add verdict tests for a live mode larger than the top mode, and for one with the same pixels and lower refresh.

## Info

### IN-01: `unknown_mode` drops a read live mode, and blames the EDID when there is no EDID at all

**File:** `src/verdict.rs:644-664`
**Issue:** When `top` is `None` but `live` is `Read`, the catch-all arm pushes no `live_*` facts, even though they are known, and the summary says only "its top mode is unknown". The detail "The monitor's EDID declares no usable mode" is also used when `DisplayInfo` has no EDID at all (`edid: None`: empty, missing or bad-header `edid` file, common behind KVMs and some adapters). It then states something that was never observed.
**Fix:** Push `live_*` facts whenever `live` is `Read`. Carry an `edid_present: bool` (or keep `Option<EdidInfo>` presence) on `DisplayInfo`, and say "No EDID was read from the monitor" in that case.

### IN-02: Restricting the top mode to the native size ignores CTA's native-VIC flag

**File:** `src/edid/mod.rs:252-262`
**Issue:** D-05a restricts candidates to the base block's first DTD size. Some TVs keep a 1920x1080 first DTD for legacy sources and mark 3840x2160 as native only through the CTA SVD native bit (`ModeSource::CtaVic { native: true }`) or the CTA preference. For those TVs `top_mode` reports 1920x1080 as the maximum, which feeds `max_*_px` and WR-05's wording. This is a judgment call on how common such EDIDs are. The decision was made for the ultrawide case.
**Fix:** When a CTA VIC with `native: true` has a larger area than the preferred DTD, use its size as the native picture. Alternatively, document the limitation in the `top_mode` doc and the CHANGELOG.

### IN-03: The CHANGELOG lists only `TypeCAltMode` as breaking

**File:** `src/summary/mod.rs:48`, `src/summary/mod.rs:247`, `src/sysfs/manager.rs:32`
**Issue:** `Category` is an exhaustive public enum. Adding `Display` breaks every downstream exhaustive `match`; `src/output.rs` needed three new arms itself. `DeviceSummary.display` and `Snapshot.displays` are new public fields on structs without `#[non_exhaustive]`, which breaks struct literals. The "Changed" section marks only `TypeCAltMode` as "(breaking, for 0.13)".
**Fix:** List all three under the breaking note. Consider `#[non_exhaustive]` on `Category` now, while the version is breaking anyway.

### IN-04: The live mode stays `unknown` on kernels without the sysfs `connector_id` attribute

**File:** `src/sysfs/manager.rs` (`live_mode_on_sys`), `src/sysfs/drm.rs:39-40`
**Issue:** Without `connector_id`, the `drm` build always reports `unknown`, even with full seat access. The doc's own estimate is kernels before about 6.5. In that case the feature quietly does nothing, and the verdict detail ("The live mode was not read") gives no hint why.
**Fix:** Fall back to `DRM_IOCTL_MODE_GETRESOURCES` plus a `GETCONNECTOR` type/type-id match against the sysfs name. Alternatively, give the case a distinct detail string ("this kernel does not expose the connector id").

### IN-05: The golden harness copies the Devices5 display filter instead of calling it, and its header doc is stale

**File:** `tests/golden.rs:11`, `tests/golden.rs:156-167`
**Issue:** `model_json` hand-filters `Category::Display`. A regression in the real filter, `v5::devices5` / `snapshot_json_string`, would not show up in any `model.json` golden, because the goldens pin the test's own copy. The module table at line 11 still says the payload is `serde_json::to_string_pretty(mgr.devices())`. The real path is covered only by the single `device_count_leaves_displays_out` unit test, which runs under `dbus` only.
**Fix:** Update the line-11 doc. Add a `dbus`-gated golden check, or extend `tests/dbus_v6_interface.rs`, to run a display fixture through `DevicesIface::snapshot_json_string` and compare it with `model_json`.

---

_Reviewed: 2026-12-08T02:11:04Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
