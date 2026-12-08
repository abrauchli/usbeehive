---
phase: 07-display-and-displayport-lanes
verified: 2026-12-08T03:00:00Z
status: human_needed
score: 4/4 must-haves verified
covered_files:
  - .planning/phases/07-display-and-displayport-lanes/07-01-PLAN.md
  - .planning/phases/07-display-and-displayport-lanes/07-01-SUMMARY.md
  - .planning/phases/07-display-and-displayport-lanes/07-02-PLAN.md
  - .planning/phases/07-display-and-displayport-lanes/07-02-SUMMARY.md
  - .planning/phases/07-display-and-displayport-lanes/07-03-PLAN.md
  - .planning/phases/07-display-and-displayport-lanes/07-03-SUMMARY.md
  - .planning/phases/07-display-and-displayport-lanes/07-04-PLAN.md
  - .planning/phases/07-display-and-displayport-lanes/07-04-SUMMARY.md
  - .planning/phases/07-display-and-displayport-lanes/07-05-PLAN.md
  - .planning/phases/07-display-and-displayport-lanes/07-05-SUMMARY.md
  - src/dbus/v6/display.rs
  - src/display.rs
  - src/edid/mod.rs
  - src/sysfs/drm.rs
  - src/sysfs/kms.rs
  - src/sysfs/typec.rs
  - src/topology.rs
  - src/typec.rs
  - src/verdict.rs
covered_digest: "v4:sha256:39f231187da58cd71f82a4ffc1da81f917530c022fbeee9835e3179fdeabe7cf"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "On a real USB-C DisplayPort alt-mode port (laptop to monitor or dock), run `usbeehive --json` (and `--features drm` build) while the monitor is awake, then repeat with an adapter or a USB-C monitor that selects pin assignment D."
    expected: "Type-C port shows `transport.dp_lanes` 4 (pin C/E) or 2 (pin D); the monitor's `drm:` entry shows `topology.via` to that port via the kernel `typec_connector` link (when the kernel provides it); a 2-lane link with a top mode above 2xHBR3 bandwidth reads `adapter_limit` (culprit `adapter` only for an Alternate Mode Adapter partner, else `unknown`), never naming the cable."
    why_human: "This host has no `/sys/class/typec` and no USB-C DisplayPort partner. Lane derivation, the join and the `adapter_limit` threshold are covered by fixtures and unit tests, but pin D and the real kernel link layout were never seen on hardware."
  - test: "Run the `drm` build on a box where no display server holds the card (console or headless) and confirm no visible flicker or console re-light on repeated refreshes."
    expected: "First read may pay one fbdev restore; later reads within 60 s are skipped (live mode `unknown`)."
    why_human: "Kernel last-close behavior (WR-03) cannot be asserted by a unit test; only the DROP_MASTER decision and the backoff are tested."
---

# Phase 7: Display and DisplayPort lanes Verification Report

**Phase Goal:** Users see whether an external monitor on USB-C gets its best mode and how many DisplayPort lanes it uses. This works without root, and the cable is never blamed on a guess.
**Verified:** 2026-12-08
**Status:** human_needed (all four roadmap success criteria verified in code and tests; real USB-C DP hardware checks remain)
**Re-verification:** No, initial verification

Worktree: `/home/blk/projects/oss/usbeehive/.claude/worktrees/agent-p7-a79c7f` (branch `phase-7`), 07-REVIEW-FIX.md applied (HEAD 3ff83d2).

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | A Type-C port with DisplayPort active shows lane count from the bracketed pin (C/E = 4, D = 2); none when only advertised | VERIFIED | `TypeCAltMode::dp_entered_pin`/`dp_lanes` in `src/typec.rs:70-92` require SVID 0xFF01, `active`, configuration not `USB` (D-02a); A/B/F give `None`. `src/sysfs/typec.rs:255-275` reads `displayport/{pin_assignment,configuration,hpd}` via `read_bracketed`/`read_int`. Wired to `transport.dp_lanes` (`src/summary/typec.rs:225`), Devices6 `typec.dp_lanes` (`src/dbus/v6/typec.rs:98`), `--capture-sysfs` (`src/sysfs/capture.rs:429-450`). Goldens: `dp_altmode_pin_d_two_lanes` (lanes 2, pin d), `display_dp_altmode_via_typec_link` (lanes 4, pin c), `dp_altmode_pin_unconfigured` and pre-existing `altmode_dp_active_tb_advertised` (no lane line). |
| 2 | Each connected external monitor appears with EDID facts (name, top mode) from pure `src/edid/` parsers that never panic; ported files carry attribution headers; THIRD_PARTY_NOTICES has the edid-decode entry | VERIFIED | `src/edid/` (base_block, cta, displayid, displayid_timing, established, formulas, tables, walker, mode, mod). Always compiled (passes under `--no-default-features`, 408 tests). `no_panic.rs` suite passes in a debug build (every prefix of every vector, 4096 seeded random buffers, 0xFF fills, ext count 255, DisplayID length 250, CTA offsets 0/3/128/255). Test `every_edid_file_has_an_attribution_header` passes; all files except test-only `no_panic.rs` name WhatCable/edid-decode in the first 12 lines. `THIRD_PARTY_NOTICES.md:6` "edid-decode (v4l-utils)" with parse-base-block, parse-cta-block, parse-displayid-block and calc-gtf-cvt provenance and the MIT text. No serial field in `EdidInfo` (D-06; test `serial_bytes_never_reach_the_model`). `src/sysfs/drm.rs` reads connected non-internal connectors into `drm:` entries; live on this host's HDMI Samsung: name `LS34A650U`, PnP `SAM`, top mode 3440x1440 at 99.98 Hz (not VIC 97's scaled 3840x2160, per D-05a). |
| 3 | With `drm` feature and seat access the verdict compares live KMS mode with EDID top mode and reads fine / below monitor maximum / adapter limit; without access, feature, or under `--sysfs-root` it reads unknown mode | VERIFIED | `src/verdict.rs:576-720` `display()`; `src/sysfs/kms.rs` (GETCONNECTOR/GETENCODER/GETCRTC, DROP_MASTER, per-card backoff); `src/sysfs/manager.rs:518-542` checks the non-`/sys` root first (`not_live`) then feature (`feature_disabled`) then KMS. Behavioral evidence: `cargo run --bin usbeehive --features drm -- --json` on this host, without root, returned `liveModeStatus: read`, live 3440x1440 at 59.97 Hz vs top 99.98 Hz, verdict `below_monitor_maximum` (culprit `unknown`). Default build on the same host reads `unknown_mode` ("built without the drm feature"). Replay goldens read `not_live` / `unknown_mode`, byte-identical with and without `drm`. Tests: `display_fine_at_the_top_mode`, `display_adapter_limit_on_two_lanes`, `display_adapter_limit_needs_a_kernel_link`, `display_refresh_shortfall_never_claims_a_smaller_maximum`, `live_mode_is_not_live_off_sys`. |
| 4 | Link rate and DSC stay unknown; no display verdict names the cable unless proven; verdicts appear in CLI, JSON and Devices6 | VERIFIED | No code path reads link rate or DSC (detail text says "not readable without root"). `no_display_verdict_names_the_cable` sweeps top/live/lane/adapter combinations: no "cable" in summary or detail, culprit never `Cable`. `adapter_limit` requires a kernel-link join (heuristic joins give `below_monitor_maximum`) and names `adapter` only for a declared Alternate Mode Adapter (WR-02 fix). CLI tree/list/JSON goldens (`display_*`) carry the verdict; Devices6 `display` section (`src/dbus/v6/display.rs`) plus `verdict:display` and `drm` in `FEATURES` (`src/dbus/v6.rs:146-154`). |

**Score:** 4/4 truths verified, 0 present-but-behavior-unverified. Plan-level truths (07-01..07-05 must_haves) were also spot-checked: Devices5 frozen (`src/dbus/v5.rs:294` filters `Category::Display`; `tests/dbus_interface.rs` has no diff against the merge base), daemon watches `drm` (`DAEMON_SUBSYSTEMS = ["usb","typec","drm"]`), `Snapshot::displays` and `display::summaries` wiring in the manager, display fingerprints produce `changed` (WR-01), no pre-existing golden changed (only `display_*` and `dp_altmode_*` files added), version stays 0.12.1.

### Required Artifacts

| Artifact | Status | Details |
|----------|--------|---------|
| `src/typec.rs` (dp fields, `dp_lanes`, `dp_pin_token`) | VERIFIED | substantive, wired to summary, Devices6, capture |
| `src/edid/*` (12 files, about 6.3k lines) | VERIFIED | pure, tested, attributed |
| `tests/fixtures/edid/samsung-ls34a650u.bin` | VERIFIED | used by test vectors; serial zeroed |
| `src/display.rs`, `src/sysfs/drm.rs` | VERIFIED | wired from manager, topology, output, Devices6 |
| `src/sysfs/kms.rs` + `Cargo.toml` `drm = ["dep:libc","sysfs"]` | VERIFIED | live-tested on this host; libc floor 0.2.172 |
| `src/verdict.rs` `display()` in PRODUCERS | VERIFIED | |
| `src/dbus/v6/display.rs` | VERIFIED | SECTION_BUILDERS entry present |
| `.github/workflows/ci.yml`, `AGENTS.md` | VERIFIED | `--features drm` in test matrix, clippy and release gate |
| `THIRD_PARTY_NOTICES.md` edid-decode entry | VERIFIED | |
| Golden scenarios `dp_altmode_*`, `display_*` | VERIFIED | model.json cross-checked against Devices5 snapshot (IN-05) |

### Key Link Verification

| From | To | Status |
|------|----|--------|
| `sysfs/typec.rs` -> `typec.rs` dp fields | WIRED |
| `summary/typec.rs` / `dbus/v6/typec.rs` -> `dp_lanes`/`dp_pin_token` | WIRED |
| `edid/mod.rs` -> walker -> base_block/cta/displayid (-> tables, formulas, displayid_timing) | WIRED |
| `sysfs/manager.rs` -> `display::summaries`, `kms::read_live` (drm feature) | WIRED |
| `display.rs` -> `topology::typec_join_for_display` | WIRED |
| `dbus/v6.rs` -> `display::display`, `verdict:display` | WIRED |
| `dbus/v5.rs` -> Category::Display filter | WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| Display entry top mode / name | `EdidInfo` | `/sys/class/drm/card*-*/edid` via `edid::parse` | yes (live host shows LS34A650U) | FLOWING |
| Live mode | `LiveMode::Read` | KMS ioctls on `/dev/dri/card1` | yes (3440x1440 at 59.97 Hz observed) | FLOWING |
| DP lanes | `TypeCAltMode.dp_*` | `displayport/` sysfs group | yes via fixtures (no typec on this host) | FLOWING (fixture-proven) |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Default build lists the monitor with unknown mode | `cargo run --bin usbeehive -- --list` | `LS34A650U`, `built without the drm feature` | PASS |
| drm build reads live mode without root | `cargo run --bin usbeehive --features drm -- --json` | `liveModeStatus: read`, verdict `below_monitor_maximum` | PASS |
| Tests, default | `cargo test` | 512 lib + integration, 0 failed | PASS |
| Tests, `--features drm` | `cargo test --features drm` | all passed | PASS |
| Tests, `--all-features` (incl. dbus) | `cargo test --all-features` | 603 lib + goldens/dbus, 0 failed | PASS |
| Tests, `--no-default-features` | `cargo test --no-default-features` | 408 lib, 0 failed | PASS |
| `cargo fmt --all --check`; `cargo clippy --all-targets --features drm -- -D warnings` | | clean | PASS |

### Probe Execution

No probes declared; step skipped.

### Requirements Coverage

| Requirement | Source Plan | Status | Evidence |
|-------------|-------------|--------|----------|
| LINK-09 | 07-01 | SATISFIED | Truth 1 |
| DISP-01 | 07-02, 07-03, 07-04 | SATISFIED | Truth 2 |
| DISP-02 | 07-04 | SATISFIED | Truth 2 (`drm.rs`, `drm:` entries, Devices5 frozen) |
| DISP-03 | 07-05 | SATISFIED | Truths 3 and 4 |

All four requirement IDs appear in plan frontmatter and in REQUIREMENTS.md; no orphaned requirement is mapped to Phase 7.

### Anti-Patterns Found

None blocking. No TBD/FIXME/XXX/TODO in files changed by the phase. Unwraps in `src/edid` are in test modules. `unsafe` is confined to `src/sysfs/kms.rs` with a local allow (`#![deny(unsafe_code)]` crate-wide).

Informational (accepted, not blockers):
- IN-02 (07-REVIEW-FIX): top mode ignores CTA's native-VIC flag; wording stays true via WR-05.
- IN-04: the live mode stays `unknown` when sysfs gives no `connector_id` (kernels before about 6.5); the `GETRESOURCES` fallback is deferred.
- Cosmetic: the CLI line "Connected through: typec:port0" prints an id, not a friendly port name.
- `Category` is not `#[non_exhaustive]` (flagged for the 0.13 release review, in the CHANGELOG as breaking).

### Human Verification Required

1. **Real USB-C DisplayPort hardware.** Test: run the CLI/JSON with a laptop or dock driving a monitor over USB-C alt mode, once with pin C/E (4 lanes) and once with a pin D (2 lanes) adapter or monitor. Expected: lane counts as above, the `drm:` entry joins to its port via the kernel `typec_connector` link, and `adapter_limit` appears only on a 2-lane link with a demanding top mode and never names the cable. Why human: this host has no `/sys/class/typec` and no USB-C DP partner.
2. **Console/headless last-close behavior** with the `drm` build (WR-03). Expected: at most one fbdev restore per card per minute. Why human: kernel-side effect, not testable in unit tests.

The live KMS read on an awake monitor (a listed hardware check) was exercised here on the host's HDMI monitor and works without root.

### Bookkeeping Left Open (not judged against the phase)

- `.planning/ROADMAP.md`: Phase 7 line 32 is `[ ]`; plan checkboxes 07-02 to 07-05 are `[ ]` (07-01 is `[x]`); header says "1/5 plans executed"; the progress table row reads "7. ... 0/TBD Not started".
- `.planning/REQUIREMENTS.md`: LINK-09 and DISP-01..03 are already `[x]` and "Complete" in the traceability table.
- `.planning/STATE.md`, `.planning/config.json` modified and `.planning/state.json` untracked in the worktree (not phase artifacts).

### Gaps Summary

No gaps. The four success criteria hold in the code, backed by 600+ passing tests under four feature configurations and a live no-root KMS read on this host. Status is `human_needed` solely for the real USB-C DisplayPort hardware checks, which cannot be verified here.

---

_Verified: 2026-12-08_
_Verifier: Claude (gsd-verifier)_
