---
phase: 01-golden-harness-and-decode-fixes
fixed_at: 2026-12-07T21:08:51Z
review_path: .planning/phases/01-golden-harness-and-decode-fixes/01-REVIEW.md
iteration: 1
findings_in_scope: 6
fixed: 6
skipped: 0
status: all_fixed
---

# Phase 1: Code Review Fix Report

**Fixed at:** 2026-12-07T21:08:51Z
**Source review:** .planning/phases/01-golden-harness-and-decode-fixes/01-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 6 (CR-01, WR-01, WR-02, WR-03, WR-04, and the partial-capture half of IN-05)
- Fixed: 6
- Skipped: 0
- Left as informational: IN-01, IN-02, IN-03, IN-04, and the non-UTF-8 half of IN-05

No golden file changed (`git diff adc53a8 -- tests/golden` is empty).

## Fixed Issues

### CR-01: Capture copies every `class/power_supply` entry, leaking Bluetooth peripheral MAC addresses

**Files modified:** `src/sysfs/capture.rs`, `src/sysfs/typec.rs`, `tests/capture.rs`, `CHANGELOG.md`, `AGENTS.md`
**Commit:** ecfa5cb (plus ab1d74a, a clippy-only follow-up in the new test)
**Applied fix:** `tree()` skips every `class/power_supply` entry whose name lacks the
`ucsi-source-psy-` prefix before it creates the class link or the canonical device directory.
The prefix is now the shared `UCSI_PSY_PREFIX` constant, which `read_ucsi_power_supply` also uses.
Updated the module docs, CHANGELOG and AGENTS.md.
Tests:
- Unit `power_supply_copies_only_ucsi_source_supplies`: a kernel-shaped `hid-<MAC>-battery` uhid link
  plus `BAT0`. Only the UCSI entry is copied, and no `devices/` path is created. Confirmed to fail
  without the filter.
- Integration `capture_leaves_out_non_ucsi_power_supplies`: no MAC, `uhid` or `BAT0` in any capture
  path or file, and the replay JSON equals the live JSON.

### WR-01: USB BOS Container ID (a per-unit UUID) is retained while `serial` is stripped

**Files modified:** `src/bos.rs`, `src/sysfs/capture.rs`, `src/main.rs`, `tests/capture.rs`, `README.md`, `CHANGELOG.md`, `AGENTS.md`
**Commit:** 63117e0
**Applied fix:** Added `bos::zero_container_ids` (`pub(crate)`, gated on the `sysfs` feature). It
walks the blob within the same bounds as `parse`, zeroes the 16 UUID bytes of each `0x04`
capability, and counts each one as `stripped`. The capture's `files()` routes `bos_descriptors`
through it. On replay, `usb_bos_container_id` is absent and the decoded `uuid` is all zeros. This
is recorded as an intentional capture change next to the serial redaction in `--help`, the README,
the CHANGELOG, AGENTS.md and the module docs.
Tests:
- `bos` unit test: only the UUID bytes change, the function is idempotent, and non-BOS or
  Container-ID-free blobs are untouched.
- Capture unit test `bos_container_id_is_zeroed`.
- Integration test `capture_zeroes_bos_container_id`: the UUID is in the live JSON and absent from
  the replay and from every captured byte. The JSON is otherwise equal.

### WR-02: The lexical in-root check for relative links is unsound

**Files modified:** `src/sysfs/capture.rs`
**Commit:** c1da456
**Applied fix:** `resolve_lexically` now refuses link text with a `..` after a normal component and
accepts only a leading `..` run. Such a run climbs real, mirrored canonical directories, so the
lexical result is where the link actually resolves, and any later component that is itself a link
was checked under the same rule. Kernel links and `relative_between` output only ever have leading
runs. I chose this over the canonicalize-after-create variant because that check cannot see
dangling links or links created later.
Tests:
- Unit test `chained_relative_link_cannot_escape_the_capture`: the reviewer's `1-2/port ->
  ../../../..` plus `1-1/port -> ../1-2/port/../../..` case. The second link is skipped, and every
  remaining link canonicalizes inside the destination. Confirmed to fail without the fix.
- The `helpers` test has new cases.

### WR-03: The golden harness pins a `usb.ids` and sets `USBEEHIVE_USB_IDS`, but nothing reads either

**Files modified:** `tests/golden.rs`, `AGENTS.md`
**Commit:** 320cfd1
**Applied fix:** As instructed, this is a docs-only fix. It does not add a reader, and the pinned
`tests/golden/usb.ids`, the `INPUT_FILES` entry and the env var all stay. The `golden.rs` module
docs, a comment at the `.env(...)` call and AGENTS.md now say:
- Goldens are host-independent because of the cleared environment, the compiled-in `vendor.rs`
  table, and the udev hwdb lookup failing on non-`/sys` paths.
- Each USB device in the `model.json` goldens pins `"product_db": ""`.
- `USBEEHIVE_USB_IDS` is a harness pin for the planned `usb.ids` reader (LINK-07) that nothing reads
  yet.

The pinned file's own header already said this.

### WR-04: Dead `Undefined` filter in the partner subtitle precedence

**Files modified:** `src/summary.rs`
**Commit:** f2a3811
**Applied fix:** Removed `.filter(|t| *t != ProductType::Undefined)`. `ufp_from_bits` and
`dfp_from_bits` return `None`, never `Some(Undefined)`. `defined_ufp_type_wins_over_dfp_type` now
pins that invariant for all 8 field values, and the case where a reserved UFP value falls through
to the DFP type ("Apple — Power Brick").

### IN-05 (partial): Capture leaves a partial directory on error

**Files modified:** `src/main.rs`, `tests/capture.rs`
**Commit:** 864d8c3
**Applied fix:** If `DIR` was missing or empty when the run started and the run fails with files
left behind, `run_capture` now prints a second stderr line: `partial capture left in DIR; remove
it before retrying`. When a non-empty `DIR` is refused up front, there is no such line.
Tests:
- Integration test `mid_walk_failure_reports_the_partial_capture`: the destination is deep enough
  that the second device's path exceeds PATH_MAX.
- `second_capture_into_non_empty_dir_fails_and_changes_nothing` now asserts the hint is absent.

## Left as informational (not fixed)

These are listed in REVIEW.md and were out of scope for this pass:

- **IN-01:** The reserved-bits trust flag cannot fire for a passive cable when the controller
  reports no cable revision. This is the intended D-08 trade-off and is still undocumented in the
  user-facing docs.
- **IN-02:** A VPD still renders "Cable type: passive", "Cable vendor" and the cable trust flags.
- **IN-03:** The terminal escape set is narrower than "invisible or reordering characters", and
  `\` is not escaped.
- **IN-04:** `cable_max_watts` gives 144 W for EPR + 3 A and trusts bit 17 under PD 3.0. This is a
  policy choice that waits on D-09.
- **IN-05 (rest):** `entries()` still converts names lossily, so sibling non-UTF-8 names can collide
  and one attribute gets dropped. Only a hostile source root has such names. A fix changes every
  enumerator, not just the capture.

## Verification

All gates ran in the main checkout (`/home/blk/projects/oss/usbeehive`, no worktree, as
instructed for this run), after the last commit:

| Gate | Result |
|---|---|
| `cargo fmt --all --check` | pass |
| `cargo clippy --all-targets -- -D warnings` | pass |
| `cargo clippy --all-targets --all-features -- -D warnings` | pass |
| `cargo test` | pass: 359 tests (lib 271, golden 19, capture 8) |
| `cargo test --no-default-features` | pass: 210 tests |
| `cargo test --no-default-features --features dbus` | pass: 332 tests |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` (and `--all-features`) | pass |
| `cargo +1.85 build --locked --all-features` | pass |

---

_Fixed: 2026-12-07T21:08:51Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
