---
phase: 07-display-and-displayport-lanes
fixed_at: 2026-12-08T02:22:38Z
review_path: .planning/phases/07-display-and-displayport-lanes/07-REVIEW.md
iteration: 1
findings_in_scope: 8
fixed: 8
skipped: 0
deferred: 2
status: all_fixed
---

# Phase 7: Code Review Fix Report

**Fixed at:** 2026-12-08T02:22:38Z
**Source review:** .planning/phases/07-display-and-displayport-lanes/07-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 8 (WR-01 to WR-05, IN-01, IN-03, IN-05)
- Fixed: 8
- Deferred (accepted): IN-02, IN-04

No golden file changed (`git diff ceb35a6 -- tests/golden` is empty): the
fixtures replay a captured tree, so their display verdicts are `unknown_mode`
with an EDID and a top mode, a path no fix changed. `DisplayInfo` is not part
of any golden (the CLI JSON renders displays itself and `model.json` leaves
them out).

| Finding | Status | Commit |
|---|---|---|
| WR-01 | fixed | 1f58a0d |
| WR-02 | fixed | c9f80f5 |
| WR-03 | fixed | 282b62e |
| WR-04 | fixed | ba3cf7e |
| WR-05 | fixed | 0ba79bc |
| IN-01 | fixed | df85a4b |
| IN-02 | deferred | none |
| IN-03 | fixed | 13da8f7 |
| IN-04 | deferred | none |
| IN-05 | fixed | 6d9fe40 |

## Fixed Issues

### WR-01: A display entry never produces a Devices6 `changed` event

**Files modified:** `src/sysfs/manager.rs`
**Commit:** 1f58a0d
**Applied fix:** `state_fingerprint_with` appends `display_fingerprint` for
display entries: EDID identity (PnP id, monitor name, EDID version), top mode,
live status token, live mode (refresh to two decimals, as the
`display.*_mode` properties), Type-C port, DP lanes, join kind and the
partner-adapter flag. Devices5 is unaffected (`plan_v5` drops `drm:` ids).
Test `display_changes_are_state_changed`: a live-mode change, a refresh-only
change, read to `not_driven`, `not_permitted` to `not_driven`, a lane change,
a lost join and another monitor on the connector each put the `drm:` id in
`state_changed`; an unchanged snapshot diffs empty.

### WR-02: `adapter_limit` names an adapter from a guessed join or from a monitor's own pin choice

**Files modified:** `src/display.rs`, `src/topology.rs`, `src/verdict.rs`, `CHANGELOG.md`, `.planning/specs/DBUS-V6-DESIGN-SPEC.md`
**Commit:** c9f80f5
**Applied fix:** New `DisplayJoin { KernelLink, Heuristic }` and
`topology::typec_join_for_display` (the old `typec_port_for_display` wraps
it). `DisplayInfo` gains `typec_join` and `dp_partner_is_adapter` (the
partner's ID Header UFP product type is Alternate Mode Adapter).
`adapter_limit` now needs a kernel-link join; a heuristic join gives
`below_monitor_maximum`. Its culprit is `adapter` only for a declared
Alternate Mode Adapter, otherwise `unknown`, with the detail naming "the
device on this USB-C port, an adapter or the monitor itself". The
`topology.rs` doc sentence, the spec's `adapter_limit` row and the CHANGELOG
say so. Never-blame-cable holds: `no_display_verdict_names_the_cable` now
also covers the adapter case. Tests: kernel-link and heuristic join kinds in
`topology`, `partner_adapter_comes_from_the_id_header`,
`display_adapter_limit_hedges_when_the_partner_is_no_adapter`,
`display_adapter_limit_needs_a_kernel_link`.
Decision (inferred): a partner's identity cannot reliably tell a dongle from a
USB-C monitor (both often report hub or peripheral), so the firm `adapter`
culprit is kept for the one proof the identity gives.

### WR-03: Every live read can trigger the kernel's last-close fbdev restore

**Files modified:** `src/sysfs/kms.rs`, `AGENTS.md`, `CHANGELOG.md`
**Commit:** 282b62e
**Applied fix:** The `DROP_MASTER` result is honored: success means the open
made us master, so no display server holds the card. That read returns
`unknown` without the three mode reads, and the card is not opened again for
`MASTERLESS_BACKOFF` (60 s, process-wide, per card), so a console or headless
box pays the last-close console restore at most once a minute per card
instead of once per connector per refresh. Under a compositor nothing
changes (its fd keeps our close from being the last). The module doc names
the third rule and why the first open cannot be avoided without root, and why
a long-lived fd was not chosen (it would stop the restore when a compositor
later exits). Tests: `became_master_skips_the_reads`,
`masterless_cards_back_off_per_card`.
Decision (inferred): least invasive of the review's options; avoiding the
first restore completely needs root (`/proc/*/fd` of other users or debugfs).

### WR-04: The safe `Kms::get_connector` passes caller-supplied raw pointers to the kernel

**Files modified:** `src/sysfs/kms.rs`
**Commit:** ba3cf7e
**Applied fix:** The `Kms` trait takes ids only (`connector_encoder`,
`encoder_crtc`, `crtc_mode`); each `Card` method builds its uapi struct and
scratch buffer locally. `connector_request` is the one place that sets the
zero encoder/property counts and the one-mode buffer. Test
`connector_request_owns_its_buffer` replaces the Fake's count-modes spy.

### WR-05: `below_monitor_maximum` says the monitor goes "up to" a mode the live mode already exceeds

**Files modified:** `src/verdict.rs`
**Commit:** 0ba79bc
**Applied fix:** When the live mode has at least the top mode's pixels but a
lower refresh, the summary reads "the monitor's native picture runs
3440×1440 at up to 100 Hz". Test
`display_refresh_shortfall_never_claims_a_smaller_maximum` covers a larger
live picture, the same picture at a lower refresh and a larger picture at
full refresh (`fine`).

### IN-01: `unknown_mode` drops a read live mode and blames a missing EDID

**Files modified:** `src/display.rs`, `src/verdict.rs`, `.planning/specs/DBUS-V6-DESIGN-SPEC.md`
**Commit:** df85a4b
**Applied fix:** `DisplayInfo::has_edid`; with no top mode, `unknown_mode`
pushes the `live_*` facts when the live mode was read ("Running … ; the
monitor's top mode is unknown") and says "No EDID was read from the monitor"
when there is none. Spec row updated. Tests
`display_unknown_top_mode_keeps_a_read_live_mode`,
`display_without_an_edid_says_so`.

### IN-03: The CHANGELOG lists only `TypeCAltMode` as breaking

**Files modified:** `CHANGELOG.md`
**Commit:** 13da8f7
**Applied fix:** A "breaking, for 0.13" entry for `Category::Display`,
`DeviceSummary::display` and `Snapshot::displays`. `#[non_exhaustive]` on
`Category` was not added: it is an API decision for the 0.13 release (it
also forces a wildcard arm on every downstream `match`), not a fix, and is
left to the release review.

### IN-05: The golden harness copies the Devices5 display filter

**Files modified:** `tests/golden.rs`, `AGENTS.md`
**Commit:** 6d9fe40
**Applied fix:** With the `dbus` feature, `model_json` asserts that its view
equals `DevicesIface::snapshot_json_string` for every scenario
(`cargo test --features dbus --test golden`, 27 passed). The stale header row
and the AGENTS.md golden paragraph are corrected.

## Deferred (accepted)

### IN-02: The top mode ignores CTA's native-VIC flag

Accepted as a known limit (D-05a judgment call, made for the ultrawide case).
WR-05's wording keeps the effect true: a TV whose first DTD is 1080p and that
runs 4K now reads "the monitor's native picture runs 1920×1080 at up to …",
never a false "up to". Revisit with a real EDID that marks a larger native
VIC.

### IN-04: The live mode stays `unknown` without the sysfs `connector_id`

Deferred: the `GETRESOURCES` fallback is a new ioctl path (more `unsafe`, a
variable-length array) for kernels before about 6.5, and the `drm` feature is
opt-in. Candidate for a later phase together with a distinct detail string.

## Verification

- `cargo test`: 614 passed
- `cargo test --no-default-features`: 416 passed
- `cargo test --no-default-features --features dbus`: 682 passed
- `cargo test --features drm`: 626 passed
- `cargo fmt --all --check`, the three clippy lines (default, `--all-features`,
  `--features drm`) and both rustdoc lines: clean
