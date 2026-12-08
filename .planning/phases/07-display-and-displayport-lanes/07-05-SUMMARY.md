---
phase: 07-display-and-displayport-lanes
plan: 05
subsystem: display
tags: [display, verdict, drm, kms, ioctl, unsafe, devices6, cli, ci, docs]

requires:
  - phase: 07-display-and-displayport-lanes
    provides: "07-04 DisplayInfo (top_mode, live, dp_lanes), live_mode_for_root seam, display goldens; 07-01 TypeCAltMode::dp_lanes"
provides:
  - "verdict::display producer in PRODUCERS: fine (info/none), adapter_limit (notice/adapter), below_monitor_maximum (notice/unknown), unknown_mode (info/unknown); spec 7.2 facts"
  - "CLI list and tree Displays block show the display verdict line; JSON display.verdict {code, severity, culprit, summary, detail}"
  - "Devices6 FEATURES gains verdict:display; dbus::v6::feature_names() adds drm when built with it (Features property)"
  - "src/sysfs/kms.rs (feature drm, private): read_live(card, connector_id) over GETCONNECTOR/GETENCODER/GETCRTC, DROP_MASTER after open, count_modes always 1"
  - "manager live_mode_for(root, connector): non-/sys root -> not_live first; /sys without drm -> feature_disabled; with drm: enabled false -> not_driven, no connector_id -> unknown, else kms::read_live"
  - "Cargo feature drm = [dep:libc, sysfs]; libc floor 0.2.172 (Cargo.lock unchanged)"
  - "CI: test matrix --features drm, lint clippy --features drm; AGENTS.md gate lines"
affects: [phase 8 (timer refresh could keep the daemon's live mode current), milestone close (hardware UAT below)]

tech-stack:
  added: []
  patterns:
    - "KMS chain behind a private Kms trait: the ioctl sequence is unit-tested with a fake card, only Card touches unsafe"
    - "Root checked before the feature so replay goldens are byte-identical with and without drm"

key-files:
  created:
    - src/sysfs/kms.rs
  modified:
    - src/verdict.rs
    - src/output.rs
    - src/dbus/v6.rs
    - src/sysfs/mod.rs
    - src/sysfs/manager.rs
    - tests/dbus_v6_interface.rs
    - tests/golden/display_hdmi_monitor.{tree.txt,list.txt,json}
    - tests/golden/display_dp_altmode_via_typec_link.{tree.txt,list.txt,json}
    - Cargo.toml
    - .github/workflows/ci.yml
    - AGENTS.md
    - CHANGELOG.md
    - README.md
    - .planning/REQUIREMENTS.md

key-decisions:
  - "fine is published at info with culprit none (D-13a, spec 7.2); facts live_* only"
  - "unknown_mode summary names the top mode when one exists ('The monitor reports up to 3440×1440 at 100 Hz; the live mode is unknown'), else 'Display connected; its top mode is unknown'; detail by live status"
  - "A Read live mode without a top mode is unknown_mode with no facts (detail: the EDID declares no usable mode)"
  - "Errno mapping per the plan: EACCES/EPERM -> not_permitted, any other open/ioctl failure (ENOENT, ENODEV, stale id) -> unknown; a valid CRTC with a zero clock or totals -> unknown"
  - "Features property is built by a new pub fn dbus::v6::feature_names() (FEATURES + drm), so the integration test can check it without a bus; FEATURES const stays the static list"
  - "CLI glyph: ✓ green for fine, ⚠ yellow for notice, dim • for unknown_mode, detail dimmed on the next line (as charging)"

requirements-completed: [DISP-03]

coverage:
  - id: V1
    description: "Four display codes with severity, culprit and spec 7.2 facts; dp_lanes fact only when known; adapter_limit only on 2 lanes and 543.5 MHz x 24 > 12.96 Gbit/s"
    requirement: DISP-03
    verification:
      - kind: unit
        ref: "src/verdict.rs#display_fine_at_the_top_mode, display_adapter_limit_on_two_lanes, display_below_monitor_maximum_otherwise, display_unknown_mode_when_the_live_mode_was_not_read"
        status: pass
    human_judgment: false
  - id: V2
    description: "No display verdict text names the cable or a remedy, culprit never cable"
    requirement: DISP-03
    verification:
      - kind: unit
        ref: "src/verdict.rs#no_display_verdict_names_the_cable"
        status: pass
    human_judgment: false
  - id: V3
    description: "Verdict in CLI list, tree, JSON and Devices6; Features lists verdict:display (and drm when built with it)"
    requirement: DISP-03
    verification:
      - kind: integration
        ref: "tests/golden.rs#display_hdmi_monitor, display_dp_altmode_via_typec_link; tests/dbus_v6_interface.rs#display_entry_carries_an_unknown_mode_verdict_when_replayed, features_lists_exactly_the_populated_sections_and_families"
        status: pass
    human_judgment: false
  - id: V4
    description: "KMS layouts (68/80/20/104 bytes), request numbers, drm_mode_vrefresh math, card-name validation, errno mapping and the not_driven chain"
    requirement: DISP-03
    verification:
      - kind: unit
        ref: "src/sysfs/kms.rs#tests (9 tests, cargo test --features drm)"
        status: pass
    human_judgment: false
  - id: V5
    description: "Replay is not_live before the feature; /sys order feature_disabled / not_driven / unknown; goldens identical with and without drm"
    requirement: DISP-03
    verification:
      - kind: unit
        ref: "src/sysfs/manager.rs#live_mode_is_not_live_off_sys, live_mode_on_sys_is_feature_disabled_without_drm, live_mode_on_sys_with_drm_decides_before_the_ioctl"
        status: pass
      - kind: integration
        ref: "cargo test --features drm --test golden; cargo test --test golden"
        status: pass
    human_judgment: false
  - id: V6
    description: "Live KMS read reads `read` with the monitor awake, and fine / below_monitor_maximum / adapter_limit on real hardware"
    requirement: DISP-03
    verification: []
    human_judgment: true
    rationale: "The host monitor was asleep during execution (enabled=disabled, dpms Off); the awake read and a Type-C pin D monitor need a human and hardware"

actuals:
  tokens: 38000
  tasks: 3
  commits: 3
plan_head_before: 3a4a91f1fabb21e11694afdd5dcf3ef5c0c85b1b
plan_head_after: 7ae1c309a507d4536568727527e5701993d96f50

duration: 35min
completed: 2026-12-08
status: complete
---

# Phase 7 Plan 05: Display verdict and the drm feature Summary

**Every monitor entry now carries a `display` verdict (fine / below_monitor_maximum / adapter_limit / unknown_mode, never the cable) in the CLI, JSON and Devices6, and the optional `drm` feature reads the live mode over read-only KMS ioctls without root, dropping DRM master at once and never forcing a probe.**

## Performance

- **Duration:** about 35 min
- **Completed:** 2026-12-08
- **Tasks:** 3 (1 tracer)
- **Files:** 18 changed (1 new source file), 1,156 insertions

## Accomplishments
- `verdict::display` producer appended to `PRODUCERS`; `Family::Display` doc describes the family. `TWO_LANE_HBR3_BPS = 2 x 8.1e9 x 0.8` documents the Linux-specific pin-D rule. Prose rounds refresh to whole hertz, facts keep the exact value.
- CLI list and the tree's Displays block print the verdict line; JSON `display.verdict`. Only the six display views changed (each gains the replay `unknown_mode` line); every other golden and every `model.json` is byte-identical.
- `src/sysfs/kms.rs`: `#[repr(C)]` uapi structs with compile-time size asserts, request numbers from `libc::_IOWR` / `libc::_IO`, `unsafe` confined to `Card::ioctl` with SAFETY comments; the connector -> encoder -> CRTC chain runs behind a private `Kms` trait so it is unit-tested with a fake card.
- Manager `live_mode_for` keeps D-13a's order (root first, then feature). `Features` gains `drm` when built with it.
- CI test matrix and lint run `--features drm`; AGENTS.md, CHANGELOG.md and README.md document displays, DP lanes, the `drm` feature and the edid-decode lineage. Version stays 0.12.1; `Cargo.lock` unchanged.

## Task Commits

1. **Task 1: display verdict family (tracer)** - `d1229ed` (feat)
2. **Task 2: drm feature reads the live mode over KMS** - `06017c3` (feat)
3. **Task 3: docs and full gate** - `7ae1c30` (docs)

## Live smoke (non-gating)

`cargo build --features drm`, then `./target/debug/usbeehive --list` / `--json` on this host (no sudo): the Samsung LS34A650U on HDMI-A-1 reads `liveModeStatus: not_driven`, verdict `unknown_mode` "No display pipe drives this monitor (off or asleep)". The monitor was asleep (`enabled` = `disabled`, `dpms` = `Off`), so the manager's sysfs shortcut answered without an ioctl. A throwaway ignored test (not committed) drove the real ioctl path: `read_live("card1", 129)` and connector 132 -> `NotDriven` (GETCONNECTOR succeeded, encoder 0), an unknown connector id -> `Unknown` (ENOENT), `card9` (absent node) -> `Unknown`. gnome-shell kept DRM master throughout.

## Verification
- `cargo test`: 607 passed; `cargo test --no-default-features`: 410; `cargo test --no-default-features --features dbus`: 675; `cargo test --features drm`: 616; 0 failed in all
- `cargo fmt --all --check`; `cargo clippy --all-targets [ | --all-features | --features drm | --no-default-features] -- -D warnings`: clean
- `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`: clean
- `cargo +1.85 build --locked --all-features`: ok; `Cargo.lock` unchanged
- `scripts/dbus-smoke.sh`: OK (Devices5 + Devices6 served, Generation 1)
- `git diff --stat c070222 HEAD -- tests/golden`: only `display_*` and `dp_altmode_pin_*`; `tests/dbus_interface.rs` unchanged vs `4b4c409`

## Deviations from Plan

### Adjusted
**1. Features getter goes through a new `pub fn dbus::v6::feature_names()`.** The zbus property method is not callable from the integration test without a bus; the free fn returns `FEATURES` plus `drm` under `cfg!(feature = "drm")` and the test asserts both. One additive item in `src/dbus/v6.rs`.

**2. KMS chain behind a private `Kms` trait** (not in the plan's sketch) so the not_driven / errno mapping at each of the three ioctls is unit-tested without a device. `Card` is the only implementor outside tests.

**3. `unknown_mode` summary** names the top mode ("The monitor reports up to … ; the live mode is unknown") instead of the research's bare "Display connected", which is kept only when no top mode exists.

**4. CHANGELOG wording fix:** the plan's text listed `transport.dp_lanes` / `transport.dp_pin_assignment` as Devices5 properties; Devices5's frozen allowlist (`DEVICES5_PROPERTY_KEYS`) leaves them out. The entry says so and keeps the true part (they join the Devices5 change fingerprint).

**5. REQUIREMENTS.md** DISP-03 marked complete (checkbox and traceability row). STATE.md and the ROADMAP progress row are left to the orchestrator, as instructed.

No auto-fixes were needed.

## Pending Human UAT (non-blocking)
- **Live KMS read awake:** with the monitor awake, `usbeehive --features drm` build shows `liveModeStatus: read`, the live mode, and verdict `fine` at 3440×1440 at 100 Hz; at a lower mode, `below_monitor_maximum`.
- **Live KMS read asleep:** confirmed `not_driven` on this host (see Live smoke).
- **Pin D adapter_limit:** a USB-C DP alt-mode adapter or dock on pin D (2 lanes) with a monitor whose top mode exceeds 12.96 Gbit/s shows `adapter_limit` (culprit `adapter`) with `dp_lanes` 2.
- **Type-C join:** a USB-C DP alt-mode monitor shows "Connected through: typec:portN" and the port's DisplayPort lanes (07-04 item, still open).

## Known Stubs
None.

## Threat Flags
None beyond the plan's register: T-07-15..18 are mitigated in `src/sysfs/kms.rs` (size asserts, count_modes 1 with a one-element buffer, zero encoder/prop counts, DROP_MASTER, RAII close, card-name validation, caller rights only), T-07-19 by `no_display_verdict_names_the_cable`, T-07-SC by the unchanged `Cargo.lock`.

## Self-Check: PASSED
- `src/sysfs/kms.rs` and this SUMMARY exist; commits d1229ed, 06017c3, 7ae1c30 are ancestors of HEAD; every acceptance grep of the three tasks returns >= 1 (`fn display(`, `hub_power, display`, `no_display_verdict_names_the_cable`, `verdict:display`, `^drm = `, `0.2.172`, `mod kms`, `feature = "drm"` in manager.rs and v6.rs, `features drm` in ci.yml and AGENTS.md, `DROP_MASTER`, `src/edid`, `THIRD_PARTY_NOTICES` in README.md, `drm:` and `dp_lanes` in CHANGELOG.md, version 0.12.1); no `External monitor mode … No producer` doc left.
