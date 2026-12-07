---
phase: 03-model-refactor-and-devices6-skeleton
plan: 03
subsystem: sysfs
tags: [rust, sysfs, reader, symlinks, parsing]

requires: []
provides:
  - "sysfs::reader::BracketedAttr, parse_bracketed, read_bracketed for `[x] y z` attributes"
  - "sysfs::reader::resolve_link: a symlink target's basename without following it"
  - "sysfs::reader::link_target_name (pub(crate)): basename of a target already read with read_link"
  - "src/sysfs/usb.rs and src/sysfs/typec.rs read only through sysfs::reader"
affects: [04, 06, 07]

actuals:
  tokens: 2543
  tasks: 2
  commits: 2
plan_head_before: 460f7df2a7831bcef6d27f62d348319caa2d4671
plan_head_after: 3d47a8c53acec55423109209f6a93d67e2e8e76a

tech-stack:
  added: []
  patterns:
    - "Panic-free token parsing with strip_prefix/strip_suffix, None on any malformed input"
    - "Read a symlink once; derive its name from the target in hand instead of re-reading"

key-files:
  created: []
  modified:
    - src/sysfs/reader.rs
    - src/sysfs/typec.rs
    - src/sysfs/usb.rs

key-decisions:
  - "03-03: parse_bracketed returns None for no selection, two selections, an empty `[]` selection, or a selection containing further brackets (`[[a]]`); options keep every token in file order with the selection's brackets removed (inferred, reversible)"
  - "03-03: read_port_view keeps one read_link per link and names it with reader::link_target_name instead of a second resolve_link read, avoiding a hotplug race between the port id and the joined port directory"

patterns-established:
  - "New sysfs readers in Phases 4, 6, 7 call read_bracketed / resolve_link rather than adding I/O primitives"

requirements-completed: [MODEL-04]

coverage:
  - id: D1
    description: "resolve_link returns the target basename; None for files, directories, missing paths, and targets ending in `..` or `/`"
    requirement: MODEL-04
    verification:
      - kind: unit
        ref: "cargo test --lib sysfs::reader:: (17 passed after task 1)"
        status: pass
    human_judgment: false
  - id: D2
    description: "parse_bracketed / read_bracketed per the behavior list, including the six malformed inputs"
    requirement: MODEL-04
    verification:
      - kind: unit
        ref: "cargo test --lib sysfs:: (71 passed after task 2)"
        status: pass
    human_judgment: false
  - id: D3
    description: "No raw fs::read_dir / read_link / canonicalize left in usb.rs or typec.rs; goldens unchanged"
    requirement: MODEL-04
    verification:
      - kind: integration
        ref: "grep counts 0/0; cargo test --test golden (19 passed); --test typec_pd_scenarios (5); --test usb_enumeration (18); no (03-03) commit touches tests/golden"
        status: pass
    human_judgment: false

duration: 2min
completed: 2026-12-07
status: complete
---

# Phase 3 Plan 03: Reader helpers and sysfs read reroute Summary

**`sysfs::reader` gained `resolve_link` and the `BracketedAttr` / `parse_bracketed` / `read_bracketed` trio; the six raw `std::fs` reads in `src/sysfs/usb.rs` and `src/sysfs/typec.rs` now go through the reader, with zero golden diff.**

## Performance

- **Duration:** about 2 min
- **Started:** 2026-12-07T22:34Z
- **Completed:** 2026-12-07T22:36Z
- **Tasks:** 2
- **Files modified:** 3

## Helper signatures as shipped (for Phases 4, 6, 7)

```rust
// src/sysfs/reader.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BracketedAttr {
    pub selected: String,     // active choice, brackets removed
    pub options: Vec<String>, // every choice in file order, selected included
}
pub fn parse_bracketed(s: &str) -> Option<BracketedAttr>;
pub fn read_bracketed(path: impl AsRef<Path>) -> Option<BracketedAttr>;
pub fn resolve_link(path: impl AsRef<Path>) -> Option<String>;
pub(crate) fn link_target_name(target: &Path) -> Option<String>;
```

`read_bracketed` is `read_attr(path).and_then(|s| parse_bracketed(&s))`, so a missing or empty file is `None`. `parse_bracketed` splits on ASCII whitespace and needs exactly one `[non-empty]` token. `resolve_link` is `link_target_name(&read_link(path)?)` and never follows or canonicalizes the link.

## Accomplishments

- `typec.rs`: `partner_pd_name` uses `reader::resolve_link(partner_path.join("usb_power_delivery"))`, with the `pdN` subdirectory fallback unchanged; the UCSI power-supply lookup uses `reader::canonicalize(port_path)?`.
- `usb.rs`: `read_interfaces` lists with `reader::entries` (same `':'` filter, same `sort_by_key(number)`), driver via `reader::resolve_link`; `read_port_view` reads `port` and `peer` with `reader::read_link` and names them with `reader::link_target_name`. `link_basename` and `use std::fs` are gone.
- Six new unit tests in `reader.rs` (three for `resolve_link`, three for the bracketed parser).

## Task Commits

1. **Task 1: resolve_link end to end through the Type-C partner PD name** - `f1e66a5` (feat)
2. **Task 2: read_bracketed and the USB reader reroute** - `3d47a8c` (feat)

## Files Created/Modified

- `src/sysfs/reader.rs` - `resolve_link`, `link_target_name`, `BracketedAttr`, `parse_bracketed`, `read_bracketed`, 6 tests
- `src/sysfs/typec.rs` - two call sites rerouted
- `src/sysfs/usb.rs` - three call sites rerouted, `link_basename` and the `std::fs` import removed

## Decisions Made

See frontmatter `key-decisions`. `reader::entries` drops sockets, FIFOs and device nodes where the old `read_dir` kept them; interface entries are real directories, so no output changes (goldens confirm).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug avoided] Single link read in read_port_view**
- **Found during:** Task 2
- **Issue:** The plan's literal step (read the link with `read_link` for the join, then `resolve_link` for the name) reads each of `port` and `peer` twice; a hotplug between the reads could pair one port's id with another port's directory.
- **Fix:** Added `pub(crate) fn reader::link_target_name(&Path)`, which `resolve_link` is built on, and named the already-read targets with it. `resolve_link` is still used in `usb.rs` for the driver name.
- **Files modified:** src/sysfs/reader.rs, src/sysfs/usb.rs
- **Commit:** 3d47a8c

**Total deviations:** 1. **Impact:** none on output; one extra crate-private helper.

## Issues Encountered

None.

## TDD Gate Compliance

- Task 2: the three bracketed tests ran RED first (8 compile errors: `BracketedAttr`, `parse_bracketed`, `read_bracketed` missing), then GREEN. Single commit per the plan.
- Task 1 (tracer): verify re-run end to end before expanding; passed.

## Verification

- Task 1: `cargo test --lib sysfs::reader::` 17 passed; `--test typec_pd_scenarios` 5 passed; `--test golden` 19 passed.
- Task 2 full suites: `cargo test` 365 passed, `cargo test --no-default-features` 210 passed, `cargo test --no-default-features --features dbus` 347 passed, 0 failed (each +6 over 03-02 where `sysfs` is on).
- `cargo fmt --all --check`, `cargo clippy --all-targets --all-features -- -D warnings` and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` clean.
- Acceptance: `fs::(read_dir|read_link|canonicalize)` count 0 in `typec.rs` and `usb.rs`; `reader::resolve_link` 1 in `typec.rs`; `reader::entries` 1 in `usb.rs`; `git rev-list --count --grep='(03-03)' HEAD -- tests/golden` 0; `tests/dbus_interface.rs` untouched.

## Next Phase Readiness

Ready for 03-04. Phases 4, 6 and 7 can read `charge_behaviour`, `charge_type`, DRM and netdev attributes with `read_bracketed` and driver/device links with `resolve_link`.

## Self-Check: PASSED

- FOUND: src/sysfs/reader.rs, src/sysfs/typec.rs, src/sysfs/usb.rs
- FOUND: f1e66a5, 3d47a8c (ancestors of HEAD)
