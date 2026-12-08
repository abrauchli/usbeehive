---
phase: 05-thunderbolt-link-data-link-verdict-and-cable-trust
fixed_at: 2026-12-07T00:00:00Z
review_path: .planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-REVIEW.md
iteration: 1
findings_in_scope: 11
fixed: 11
skipped: 0
status: all_fixed
---

# Phase 5: Code Review Fix Report

**Fixed at:** 2026-12-07
**Source review:** `.planning/phases/05-thunderbolt-link-data-link-verdict-and-cable-trust/05-REVIEW.md`
**Iteration:** 1

**Summary:**
- Findings in scope: 11 (CR-01, WR-01..WR-05, IN-01..IN-05)
- Fixed: 11
- Skipped: 0

**Verification ran in:** the isolated worktree `.claude/worktrees/agent-p5-70d69d` on branch
`phase-5` (full gates, all commands run with the worktree's own `target/`):
`cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, the same with
`--all-features`, `cargo test` (553 passed), `cargo test --no-default-features` (336 passed),
`cargo test --no-default-features --features dbus` (610 passed), and
`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` with and without `--all-features`. All pass.
Devices5 output is byte-identical: no existing `*.model.json` golden changed (only the new
`gen2x1_over_gen1_cable.model.json` was added) and `tests/dbus_interface.rs` is unedited.

Logic findings (CR-01, WR-01, WR-02, WR-04, WR-05, IN-05) pass the syntax tiers by construction;
each carries table or unit tests for the changed behavior, but the judgment calls below should be
confirmed by a human.

## Fixed Issues

### CR-01: Cable ceiling infers two lanes whenever the rate exceeds one lane

**Status:** fixed: requires human verification
**Files modified:** `src/datalink.rs`, `tests/golden.rs`, `tests/golden/gen2x1_over_gen1_cable.*`
**Commit:** 28f8773
**Applied fix:** `cable_ceiling_mbps` now treats `rx_lanes` as authoritative: `1` is one lane, `2`
or more is two, and only `0` (unknown) infers from the link's rate. `assess_router` passes `0`
(its `rx_lanes` counts bonded Thunderbolt lanes, not USB 3 lanes). The unit-test row that pinned
the wrong behavior now expects `Some(5000)` for `(Usb32Gen1, 10_000, 1)`; the active-cable VDO2
"one lane" row follows. New golden `gen2x1_over_gen1_cable` (Gen 2x1 SSD at 10 Gbps over a Gen 1
e-marked cable, `rx_lanes` 1) gives `cable_contradicts_active` and no longer proves the cable.

### WR-01: Live-Thunderbolt cable flooring hides contradictions and makes `proven` tautological

**Status:** fixed: requires human verification
**Files modified:** `src/datalink.rs`, `src/trust.rs`
**Commit:** 7938c0c
**Applied fix:** The real e-marker figure is kept in `Ceilings.cable` (published as
`cable_max_mbps`, CLI JSON `cableMaxMbps`, Devices6 `link.cable_max_mbps`). Rule 4 runs for
Thunderbolt too. A new `LinkPath::cable_may_exceed_emarker` flag (set by `assess_router` only
when the e-marker reads exactly USB 3.2 Gen 2, how TBT3 cables are marked, and the plug's TBT3
mode VDO gave no figure) makes `classify` compare a cable figure below the link as the link's own
rate, so a TBT3 cable at 20 Gb/s per lane still never produces `cable_limit` or a contradiction.
Everything else (USB 2.0, Gen 1, a TBT3 figure below the link, a 40 Gbps USB4 cable on an 80 Gbps
link) now yields `cable_contradicts_active`, which `proven_speed` never proves. For a flagged
cable the proof stands with the e-marker figure as the reported rating (the link did carry the
rate); `finding()` and the `cable_limit` fact use the compared figure so prose stays coherent.
**Judgment call:** limiting the floor to the Gen 2 e-marker is the reviewer's narrow reading; a
TBT3 cable marked Gen 1 would now read as a contradiction.

### WR-02: "Proven by power" uses the sink's requested current

**Status:** fixed: requires human verification
**Files modified:** `src/power.rs`, `src/trust.rs`, `src/summary/typec.rs`,
`tests/dbus_v6_interface.rs`, `CHANGELOG.md`, `tests/golden/cable_proven_by_contract.{list,tree}.txt`
**Commit:** 862d5d7
**Applied fix:** The power proof reads the maximum power of the source PDO the live
`voltage_now` selects (`PowerDeliveryPort::contract_power_mw`, sharing the matching rules of
`infer_active_source_pdo`), not `voltage_now * current_now`. `grade` takes the port's PD
capabilities for it. It needs a PD port with matching PDOs (no PD port, no proof), is skipped when
a link proof exists or any warning flag is present (a contract never lifts a warned cable), and
the text says it is a contract, not a test. New tests show a 1 A, 3 A or 5 A request all give the
same grade.

### WR-03: usb.ids and fingerprint names are not filtered for control characters

**Status:** fixed
**Files modified:** `src/usbids.rs`, `src/fingerprints.rs`
**Commit:** 69b248a
**Applied fix:** Both parsers skip a name with any control character or a bidi override or
isolate (U+202A-U+202E, U+2066-U+2069) through a shared `name_is_publishable`. A skipped
`usb.ids` line does not claim its VID, so a later clean line is used.

### WR-04: A generation 3 router is labeled "USB4 ... (Thunderbolt 4 class)"

**Status:** fixed
**Files modified:** `src/thunderbolt.rs`, `src/output.rs`, `CHANGELOG.md`, 14 files under `tests/golden/`
**Commits:** c67810e, 822bfcc (changelog wording)
**Applied fix:** New `TbClass::label_for_generation` and `ThunderboltRouter::class_label`: a
generation 3 router reads "Thunderbolt 3 (40 Gbps) class" (or 20 Gbps), never USB4 or Thunderbolt
4/5; generation 4, XDomain peers and legacy keep their labels. The Devices6 `tb_class` token is
unchanged. Golden diffs are exactly the class line in text and the `class` JSON string.

### WR-05: `proven` overrides `warned` and the verdict envelope reports no warnings

**Status:** fixed: requires human verification
**Files modified:** `src/trust.rs`, `src/output.rs`, `tests/dbus_v6_interface.rs`,
`.planning/specs/DBUS-V6-DESIGN-SPEC.md`, 10 files under `tests/golden/`
**Commit:** 7ebc92b
**Applied fix:** Precedence kept as locked in D-15: a link proof beats `warned`. The verdict now
always carries `notes_count` and `warnings_count` next to the proof facts; with a warning-severity
flag it reads `notice` with culprit `cable` (below `warning`, D-02/U-02; only `epr_contradiction`
reaches `warning`); the CLI line is yellow instead of green. Documented in the module doc and in
the spec's `cable_trust` section. Golden diffs are the line color only; the contract wording says
"negotiated" again (CHG-04).

### IN-01: Stale harness comment says nothing reads `USBEEHIVE_USB_IDS`

**Status:** fixed
**Files modified:** `tests/golden.rs`
**Commit:** 733ff91
**Applied fix:** Module doc now describes both pinned inputs (`USBEEHIVE_USB_IDS`,
`USBEEHIVE_CABLE_FINGERPRINTS`) and the in-process equivalents.

### IN-02: New unit tests use predictable shared-temp names

**Status:** fixed
**Files modified:** `src/usbids.rs`, `src/fingerprints.rs`, `src/dbus/v6.rs`
**Commit:** bc37495
**Applied fix:** The tests use `sysfs::reader::tempdir_lite::TmpDir` (removes on drop). The two
`usb.ids` file tests that need it are gated on the `sysfs` feature, since `tempdir_lite` lives
there; the non-regular-file check stays feature-independent.

### IN-03: usb.ids loader gives up on an oversized first candidate

**Status:** fixed
**Files modified:** `src/usbids.rs`, `src/sysfs/manager.rs`, `README.md`, `CHANGELOG.md`
**Commit:** 360ec98
**Applied fix:** New `usb_ids_candidates` lists every existing file in search order;
`with_system_names` loads the first that loads. Relative `XDG_DATA_DIRS` entries are ignored.
An explicit `USBEEHIVE_USB_IDS` stays the only candidate.

### IN-04: Fingerprint hex strings accept a sign; name line does not say it is a claim

**Status:** fixed
**Files modified:** `src/fingerprints.rs`, `src/output.rs`, `README.md`, `CHANGELOG.md`,
`tests/golden.rs`, `tests/golden/cable_fingerprint_match.{list,tree}.txt`
**Commits:** c080081, a2f22bc (test fix: my first test edit rebound a shared variable)
**Applied fix:** `"0x"` values must be hex digits only. The CLI line reads "Cable matches
fingerprint: NAME (by the e-marker's own claims)" ("claims" rather than "VID/PID" because an XID
can match too).

### IN-05: Generation 4 device ceiling is domain-wide

**Status:** fixed: requires human verification
**Files modified:** `src/datalink.rs`
**Commit:** 6b0ec60
**Applied fix:** A non-host router needs a 40 Gb/s lane on its own link for the 80 Gbps
generation 4 ceiling; the domain-wide flag stands only for the host router. A USB4 v1 device behind
a Thunderbolt 5 hop is now left without a device ceiling instead of being given 80 Gbps. Hardware
UAT remains pending.

---

_Fixed: 2026-12-07_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
