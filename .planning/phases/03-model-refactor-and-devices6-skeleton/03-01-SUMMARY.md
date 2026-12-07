---
phase: 03-model-refactor-and-devices6-skeleton
plan: 01
subsystem: model
tags: [rust, refactor, summary, module-split]

requires:
  - phase: 01-golden-harness-and-decode-fixes
    provides: golden harness (tests/golden.rs) that proves the move is byte-identical
provides:
  - "src/summary/ directory module: mod.rs (public types, id(), classify_usb re-export), usb.rs (USB builder), typec.rs (Type-C builder)"
  - "One file per builder family, so later plans and phases edit usb.rs or typec.rs instead of one shared file"
affects: [03-05, 03-07, phase-4, phase-5, phase-6, phase-7, phase-8]

actuals:
  tokens: 28547
  tasks: 2
  commits: 2
plan_head_before: e5f1ae753e54283ee0d2a1bd49fd18a965565c3a
plan_head_after: a798b46bee4857528768c0bee8ed2d57eb0cb50c

tech-stack:
  added: []
  patterns:
    - "Builder families as child modules of summary/, each with an inherent `impl DeviceSummary` block and its own `#[cfg(test)] mod tests`"
    - "Child modules import parent types explicitly (`use super::{...}`), not by glob"

key-files:
  created:
    - src/summary/usb.rs
    - src/summary/typec.rs
  modified:
    - src/summary/mod.rs (was src/summary.rs)

key-decisions:
  - "03-01: No helper needed pub(super) and no test_util module was created: no private helper or test fixture is shared between the USB and Type-C halves (the only cross call, from_typec_port -> from_usb_device, is already pub) (inferred)"

patterns-established:
  - "summary/<family>.rs: a builder file owns its helpers and its unit tests; mod.rs holds only the shared public types"

requirements-completed: [MODEL-03]

coverage:
  - id: D1
    description: "src/summary.rs split into src/summary/{mod,usb,typec}.rs with every public path intact, including usbeehive::summary::classify_usb"
    requirement: MODEL-03
    verification:
      - kind: unit
        ref: "cargo test; cargo test --no-default-features; cargo test --no-default-features --features dbus"
        status: pass
      - kind: other
        ref: "RUSTDOCFLAGS='-D warnings' cargo doc --no-deps [--all-features] (summary/fn.classify_usb.html generated)"
        status: pass
    human_judgment: false
  - id: D2
    description: "All 68 summary unit tests moved with the code they cover (32 in usb.rs, 36 in typec.rs) and pass"
    requirement: MODEL-03
    verification:
      - kind: unit
        ref: "cargo test --lib summary:: (68 passed)"
        status: pass
    human_judgment: false
  - id: D3
    description: "No behavior change: zero golden diff, tests/dbus_interface.rs unchanged"
    requirement: MODEL-03
    verification:
      - kind: integration
        ref: "cargo test --test golden (19 passed, no USBEEHIVE_UPDATE_GOLDEN)"
        status: pass
    human_judgment: false

duration: 12min
completed: 2026-12-07
status: complete
---

# Phase 3 Plan 01: Summary module split Summary

**`src/summary.rs` (2914 lines) split into `summary/mod.rs` (252 lines: public types, `id()`, `pub use usb::classify_usb`), `summary/usb.rs` (1182 lines) and `summary/typec.rs` (1514 lines), function bodies and tests moved verbatim, goldens byte-identical.**

## Performance

- **Duration:** about 12 min
- **Started:** 2026-12-07T22:15Z
- **Completed:** 2026-12-07T22:27Z
- **Tasks:** 2
- **Files modified:** 4 (src/summary.rs removed; mod.rs, usb.rs, typec.rs)

## Accomplishments

- `summary` is a directory module. `mod.rs` keeps `Category`, `Status`, `DeviceClass`, `PowerRole`, `PowerSummary`, `DeviceSummary` and `DeviceSummary::id`, declares `mod typec; mod usb;` and re-exports `usb::classify_usb`.
- `usb.rs` holds `classify_usb`, all its classification and naming helpers (`adds_nothing_over_product`, `canonical_usb_version`, `is_security_key`, `PHONE_VIDS`, `iface_matches`, `is_phone`, `is_capture_card`, `SERIAL_DRIVERS`, `ETHERNET_DRIVERS`, `primary_driver`, `unique_drivers`, `icon_for_class`, `refine_audio_icon`), `DeviceSummary::from_usb_device` and 32 tests (with the `dev()` and `prop()` test helpers).
- `typec.rs` holds `power_contract_string`, the private associated fn `DeviceSummary::negotiated_cable_speed`, `DeviceSummary::from_typec_port` and 36 tests (with `transport_keys_for`, `peripheral_partner_with_ufp_vdo`, `pixel_usb_device`, `partner_no_identity`, `subtitle_for_id_header`).
- A line-multiset diff against `4b4c409:src/summary.rs` shows only added lines (module docs, `use` lines, `impl`/`mod tests` wrappers): no original line was dropped or edited.

## Task Commits

1. **Task 1: Directory module and Type-C builder extraction** - `c84bf8f` (refactor)
2. **Task 2: USB builder and classify_usb extraction, full suites** - `a798b46` (refactor)

## Files Created/Modified

- `src/summary/mod.rs` - public types, `DeviceSummary::id`, submodule declarations, `classify_usb` re-export (252 lines)
- `src/summary/usb.rs` - USB classification and the USB builder with its tests (1182 lines)
- `src/summary/typec.rs` - Type-C builder and helpers with its tests (1514 lines)
- `src/summary.rs` - removed (moved via `git mv`)

## Decisions Made

- **Visibility:** no helper became `pub(super)` or `pub(crate)`. Every private helper is used by exactly one builder and moved with it; `from_typec_port` calls `DeviceSummary::from_usb_device`, which is already `pub`. `negotiated_cable_speed` stays a private associated fn inside `typec.rs`'s `impl DeviceSummary` block, which keeps it reachable from `typec::tests`.
- **No `test_util`:** the plan's inferred `#[cfg(test)] pub(crate) mod test_util` was not created, because no test fixture is shared: `dev()` and `prop()` are used only by USB tests; the Type-C fixtures are used only by Type-C tests. A later plan that needs a shared fixture can add it then.
- **Imports:** child modules name what they need (`use super::{...}` plus `crate::` paths) instead of `use super::*`, and `mod.rs` dropped the imports only the builders used (`crate::pd::*`, `TypeCPowerSupply`, `UsbInterface`, `usbclass`, `vendor`).

## Deviations from Plan

None - plan executed as written. The `test_util` module named in the plan's inferred note and must_haves artifact line was not needed (see Decisions Made).

**Total deviations:** 0. **Impact:** none.

## Issues Encountered

- Git's rename detection pairs `src/summary.rs` with `typec.rs` in commit `c84bf8f` (the larger half) rather than with `mod.rs`, so `git log --follow src/summary/typec.rs` reaches the pre-split history; `git log --follow src/summary/mod.rs` does not. Cosmetic only.
- `AGENTS.md` still names `src/summary.rs` in its layout tree and key files table; plan 03-10 rewrites both (its acceptance check `grep -c 'src/summary.rs' AGENTS.md == 0`), so it was left for that plan.

## Verification

- Task 1: `cargo test --lib summary::` 68 passed; `cargo test --test golden` 19 passed.
- Task 2 full suites: `cargo test` 359 passed (lib 271), `cargo test --no-default-features` 210 passed (lib 203), `cargo test --no-default-features --features dbus` 332 passed (lib 277); `cargo test --lib summary::` 68 passed (usb 32, typec 36).
- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo clippy --all-targets --all-features -- -D warnings`, and both `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` lines clean.
- `git rev-list --count --grep='(03-01)' HEAD -- tests/golden` = 0; `git diff --quiet 4b4c409 -- tests/dbus_interface.rs` exit 0.
- All `<acceptance_criteria>` of both tasks pass (`#[test]` count 68, `mod.rs` 252 lines < 800).

## Next Phase Readiness

Ready for 03-02. Plans 03-05 and 03-07 add `summary/context.rs` and the `_in` constructors on this layout.

## Self-Check: PASSED

- FOUND: src/summary/mod.rs, src/summary/usb.rs, src/summary/typec.rs; src/summary.rs absent
- FOUND: c84bf8f, a798b46 (ancestors of HEAD)
