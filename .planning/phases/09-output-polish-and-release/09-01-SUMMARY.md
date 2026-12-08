---
phase: 09-output-polish-and-release
plan: 01
subsystem: cli-output, watch, dbus-docs
tags: [rust, golden-tests, udev, dbus, devices6, changelog]
status: complete

requires:
  - phase: 08
    provides: Devices6 grouping and reconnected pairing (src/dbus/group.rs), emit notable rule
provides:
  - CLI text output (list, list --raw, tree) without a trailing blank line; 97 goldens trimmed
  - usbeehive::watch::HOTPLUG_SUBSYSTEMS shared by usbeehive --watch and usbeehived
  - Spec 12(c)/8.2 match the code for reconnected notable; tb:/drm: pairing limitation pinned and documented
affects: [09-02, 09-03, 09-04, 09-05, 09-06, 09-07]

actuals:
  tokens: 13542
  tasks: 3
  commits: 3
plan_head_before: 75a73515396c5faca9d4d6c3ba7964a5792d72d2
plan_head_after: b44a7d3e6a97eeef2ade6f48b804bcf1ae7cd098

tech-stack:
  added: []
  patterns:
    - "Separator before every entry but the first, never a trailing one"
    - "One shared library constant for the udev subsystems both binaries follow"

key-files:
  created: []
  modified:
    - src/output.rs
    - tests/golden/ (97 files)
    - src/watch.rs
    - src/main.rs
    - src/bin/usbeehived.rs
    - AGENTS.md
    - src/dbus/group.rs
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
    - CHANGELOG.md

key-decisions:
  - "F6: print_tree writes the Type-C/Thunderbolt gap only when a root block, the legend or the Displays block follows; the no-roots branch keeps print_displays(gap=false) since the gap above already separates it"
  - "F3: DAEMON_SUBSYSTEMS kept as a name, now aliasing usbeehive::watch::HOTPLUG_SUBSYSTEMS; WatchConfig::default() stays usb + typec"
  - "F8: no pairing code change; tb:/drm: pairing recorded as a known limitation (D-27), pinned by tb_and_drm_groups_never_pair"

requirements-completed: [OUT-03, WIRE-05]

duration: 5min
completed: 2026-12-08
---

# Phase 9 Plan 01: F6, F3, F4/F8 follow-ups Summary

**CLI text output ends without a blank line (97 one-line golden deletions), `--watch` follows the daemon's six udev subsystems through `usbeehive::watch::HOTPLUG_SUBSYSTEMS`, and the spec plus a pinning test record that `reconnected` is never notable and `tb:`/`drm:` groups never pair.**

## Performance

- **Duration:** about 5 min of commit time
- **Completed:** 2026-12-08
- **Tasks:** 3
- **Files modified:** 105 (97 of them goldens)

## Accomplishments

- F6: `print_text_iter` writes the blank separator before every entry but the first; `print_tree` writes the gap after the Type-C/Thunderbolt block only when something follows it.
- F3: `pub const HOTPLUG_SUBSYSTEMS` (`usb`, `typec`, `net`, `power_supply`, `drm`, `thunderbolt`) in `src/watch.rs`, used by `run_watch` and as `DAEMON_SUBSYSTEMS`; AGENTS.md and CHANGELOG updated.
- F4: spec 12(c) `reconnected` example reads `'notable': <false>` with an annotation; 8.2 `notable` row names every `changed` and every `reconnected` event.
- F8: module-doc limitation paragraph and `tb_and_drm_groups_never_pair` in `src/dbus/group.rs`; spec 8.2 note; CHANGELOG `### Known limitations`.

## Task Commits

1. **Task 1: F6 trailing blank line** - `91cd7bc` (fix)
2. **Task 2: F3 shared hot-plug subsystems** - `d458d49` (feat)
3. **Task 3: F4 spec example, F8 known limitation** - `b44a7d3` (docs)

## Golden numstat

`git diff --numstat -- tests/golden` before the Task 1 commit: 97 files, every line `0	1` (no insertion, one deletion): 59 `list.txt`, 2 `list-raw.txt`, 36 `tree.txt`. No `json`, `json-raw.json` or `model.json` change. After the commit no golden file ends in `\n\n`.

**Inner-separator surprise in `print_tree`:** none. Moving the gap condition after `tree_roots` kept every other separator byte-identical (the numstat guard would have shown an insertion or a second deletion otherwise). One pre-existing quirk left as is: when every root is a skipped empty root hub, the Type-C gap and the pre-legend `writeln` both fire, giving two blank lines before the legend; the plan required those separators to stay byte-identical, and no golden scenario hits it.

## Verification

- Task 1: `cargo test --test golden`, `cargo test --bin usbeehive`, `cargo test --test cli_smoke` pass; trailing-blank scan returns 0.
- Task 2: `cargo test --lib watch::` (20 passed, including `hotplug_subsystems_match_the_daemon_and_default_stays_usb_typec`, red before the constant existed), `cargo test --no-default-features --features dbus --bin usbeehived`, `cargo build --no-default-features --features cli,sysfs`, all-features rustdoc with `-D warnings` pass.
- Task 3: `tb_and_drm_groups_never_pair` passes on current code and fails under two temporary `location_key` mutations (a domain-free key and the id itself); reverted.
- Plan suites: `cargo test`, `cargo test --no-default-features --features dbus`, `cargo test --features drm`, `cargo fmt --all --check`, both clippy lines, `scripts/dbus-smoke.sh` (OK) all exit 0. `tests/dbus_interface.rs` unchanged since `bcdce2b`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] STATE.md Current Position held three `Phase:` lines**
- **Found during:** state updates after Task 3
- **Issue:** `state.advance-plan` refused (`ambiguous_position_phase`): the begin-phase edit left stale `Phase: 04` and `Phase: 07` lines from earlier merges under Current Position.
- **Fix:** relabeled the stale lines as `Phase 04 detail` / `Phase 07 detail` history (content kept), then re-ran `state.advance-plan`.
- **Files modified:** .planning/STATE.md (tracking commit)

The plan code itself executed exactly as written.

## Issues Encountered

None.

## Next Phase Readiness

Goldens are clean of the trailing blank line, so later golden-changing plans (09-02 onward) each carry one cause per diff.

## Self-Check: PASSED

- FOUND: src/output.rs, src/watch.rs, src/dbus/group.rs, .planning/specs/DBUS-V6-DESIGN-SPEC.md, CHANGELOG.md
- FOUND commits: 91cd7bc, d458d49, b44a7d3 (ancestors of HEAD)
