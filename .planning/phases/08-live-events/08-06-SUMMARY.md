---
phase: 08-live-events
plan: 06
subsystem: docs
tags: [rust, dbus, devices6, smoke-test, changelog, release-gate, live-01, live-02]

# Dependency graph
requires:
  - phase: 08-live-events (08-01..08-05)
    provides: "grouping, reconnected, resume reason, fault tracker and verdict, kernel keys, daemon wiring, tests/live_events.rs"
provides:
  - "scripts/dbus-smoke.sh step 6: the live daemon's Devices6 Features lists verdict:fault"
  - "CHANGELOG [Unreleased] entries for every Phase 8 wire, JSON and library change, incl. the struct-literal breaks"
  - "README Devices6 section, src/dbus/mod.rs '# Live events', AGENTS.md layout and key-file rows for fault.rs, resume.rs, group.rs, live_events.rs"
  - "Full AGENTS.md release gate green over the phase result; 08-VALIDATION.md marked validated"
affects: [phase-8-verification, milestone-release]

actuals:
  tokens: 4450     # chars/4 over the realized diff (17312 bytes of code/docs + 468 bytes VALIDATION)
  tasks: 3
  commits: 2       # measured before the SUMMARY commit: git rev-list --count ddb6087..HEAD
plan_head_before: ddb6087be55d4a34038b9c168f4457a69ca70b4c
plan_head_after: 29db39b5a6986b2aff8fd2e9b44df216c9c4106c

tech-stack:
  added: []
  patterns:
    - "Smoke checks read a property with org.freedesktop.DBus.Properties.Get and grep the quoted token, never a device count"

key-files:
  created:
    - .planning/phases/08-live-events/08-06-SUMMARY.md
  modified:
    - scripts/dbus-smoke.sh
    - CHANGELOG.md
    - README.md
    - AGENTS.md
    - src/dbus/mod.rs
    - .planning/phases/08-live-events/08-VALIDATION.md

key-decisions:
  - "The Devices6Iface::devices_changed doc in src/dbus/v6.rs keeps 'added, removed or changed': the text renders into the pinned DEVICES6_INTROSPECTION in tests/dbus_v6_interface.rs (line 657), so mentioning reconnected would change the pinned XML; left as is"
  - "Inferred: the CHANGELOG Phase 8 Added bullets sit at the end of the Added list, the breaking bullet at the end of Changed, the wire bullets at the end of 'Wire and JSON-visible changes'; no existing line rewritten"
  - "Inferred: AGENTS.md's unsafe_code convention line now also names resume::sample (libc::clock_gettime), which 08-02 added without updating it"
  - "Open point for the spec owner (from 08-04, inferred behavior kept): on a new-bus reconnect a verdict the old id had that the new id lacks produces no cleared, and a verdict whose code changed is raised on the new id, not updated"
  - "Open point (from 08-02/08-05, inferred, kept): no polling timer samples the suspend clocks; logind PrepareForSleep deferred"

patterns-established:
  - "Each new Devices6 family gets a smoke check on Features next to its fixture tests"

requirements-completed: [LIVE-01, LIVE-02]

coverage:
  - id: D1
    description: "The live daemon on a private session bus advertises verdict:fault in Devices6 Features"
    requirement: LIVE-02
    verification:
      - kind: integration
        ref: "scripts/dbus-smoke.sh (step 6)"
        status: pass
    human_judgment: false
  - id: D2
    description: "CHANGELOG, README, AGENTS.md and the dbus module docs describe grouped events, reconnected, resume, the 1.5 s settle window, fault hints and the struct-literal breaks; both rustdoc lines pass"
    verification:
      - kind: other
        ref: "RUSTDOCFLAGS='-D warnings' cargo doc --no-deps [--all-features]; Task 2 acceptance greps; git diff e71d9e2 -- CHANGELOG.md has 0 removed lines"
        status: pass
    human_judgment: false
  - id: D3
    description: "Full AGENTS.md release gate over the phase; goldens, tests/dbus_interface.rs, Cargo.toml and Cargo.lock unchanged since e71d9e2"
    requirement: LIVE-01
    verification:
      - kind: integration
        ref: "cargo fmt/clippy x2/test x3/doc x2/+1.85 build --locked --all-features; scripts/dbus-smoke.sh; git diff --quiet e71d9e2 -- tests/dbus_interface.rs tests/golden Cargo.toml Cargo.lock"
        status: pass
    human_judgment: false
  - id: D4
    description: "Real-hardware behavior: dock hot-plug storm, quick replug, genuine over-current, suspend and resume on a UCSI laptop, partner usb_name population, stale clock sample frequency"
    verification: []
    human_judgment: true
    rationale: "Needs physical docks, a faulty load and a real sleep cycle (D-16); fixtures cannot raise kernel uevents or suspend the host"

duration: 4min
completed: 2026-12-08
status: complete
---

# Phase 8 Plan 06: Live-Event Docs, Smoke Step and Release Gate Summary

**The live-bus smoke test now proves the daemon advertises `verdict:fault`, CHANGELOG / README / AGENTS.md / `src/dbus/mod.rs` document grouped `DevicesChanged`, `reconnected` with `previous_ids`, `reason` `resume`, the 1.5 s settle window, the `fault` family and its kernel keys and the struct-literal breaks, and the full AGENTS.md release gate passes over the finished phase.**

## Performance

- **Duration:** about 4 min
- **Started:** 2026-12-08T01:40:12Z
- **Completed:** 2026-12-08T01:43:23Z
- **Tasks:** 3 of 3
- **Files modified:** 6 (plus this SUMMARY)

## Accomplishments

- `scripts/dbus-smoke.sh` step 6 reads `Devices6 Features` via `org.freedesktop.DBus.Properties.Get` and requires `'verdict:fault'`; header lists the check; final line `dbus-smoke: OK (Devices5 + Devices6 served, Generation 1, Features lists verdict:fault)`.
- CHANGELOG `[Unreleased]` (additive only, 0 removed lines since `e71d9e2`):
  - Wire: grouped `DevicesChanged` (topmost changed ancestor, dock's two bus trees and Type-C port folded), `reconnected` + `detail.previous_ids`, `reason` `resume` / `notable` false; the `fault` family (`over_current` warning, `reenumerated` notice, culprit `unknown`, raised only), `kernel.over_current_count`, `kernel.reenumeration_count`, `verdict:fault`; the daemon's 1.5 s debounce (was 500 ms; 5 s cap unchanged; library `WatchConfig` default stays 500 ms); JSON field `usb_device.over_current_count`; Devices5 unchanged.
  - Added: **Live events (LIVE-01)**, **Fault hints (LIVE-02)**, and the library bullet (`fault`, `resume` modules, `DeviceManager::enable_fault_tracking` / `note_over_current` / `refresh_with_resume`, `Watcher::drain_notes`, `State::note_over_current` / `refresh_at`, `Family::is_raised_only`).
  - Changed (breaking, for 0.13): new public fields `UsbDevice::over_current_count`, `DeviceSummary::fault`, `SnapshotDiff::reenumerated`, `WatchConfig::over_current`, `State::resumed`; `has_generation_events` ignores a `cleared` raised-only change.
- README Devices6: `fault` in the verdict list, `verdict:fault` in the `Features` row, `DevicesChanged` row with `reconnected`, `notable`, `reason` (incl. `resume`) and `previous_ids`, plus a live-events paragraph.
- AGENTS.md: layout rows for `fault.rs`, `resume.rs`, `dbus/group.rs`, `tests/live_events.rs`; key-file rows for all four; `src/dbus/state.rs` row names `resumed`, fault tracking and clock sampling.
- `src/dbus/mod.rs`: a `# Live events` section (grouping, `reconnected`, `resume`, settle window, fault hints); intra-doc links only to public items.

## Task Commits

1. **Task 1: live daemon advertises the fault family (tracer)** - `f16f1fd` (test). Tracer gate: automated verify (`bash -n` + smoke) green, expanded.
2. **Task 2: document live events and fault hints** - `29db39b` (docs)
3. **Task 3: full release gate and pending UAT** - no code change needed; `08-VALIDATION.md` frontmatter and this SUMMARY committed in the plan metadata commit.

## Files Created/Modified

- `scripts/dbus-smoke.sh` - step 6 and header bullet
- `CHANGELOG.md` - Phase 8 bullets in Wire, Added, Changed
- `README.md` - Devices6 table rows, verdict list, live-events paragraph
- `AGENTS.md` - layout tree, key files, unsafe_code convention line
- `src/dbus/mod.rs` - `# Live events` module-doc section
- `.planning/phases/08-live-events/08-VALIDATION.md` - `status: validated`, `nyquist_compliant: true`, `wave_0_complete: true` (frontmatter only)

## Gate Results (final commit `29db39b`)

| Command | Result |
|---|---|
| `cargo fmt --all --check` | pass |
| `cargo clippy --all-targets -- -D warnings` | pass |
| `cargo clippy --all-targets --all-features -- -D warnings` | pass |
| `cargo test` | 486 passed, 0 failed (golden 23 passed, no golden changed) |
| `cargo test --no-default-features` | 289 passed, 0 failed |
| `cargo test --no-default-features --features dbus` | 587 passed, 0 failed (`live_events` 15, `dbus_interface` 15 unedited, `dbus_v6_interface` 28) |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | pass |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` | pass |
| `cargo +1.85 build --locked --all-features` | pass |
| `scripts/dbus-smoke.sh` | `dbus-smoke: OK (Devices5 + Devices6 served, Generation 1, Features lists verdict:fault)` |
| `git diff --quiet e71d9e2 -- tests/dbus_interface.rs tests/golden Cargo.toml Cargo.lock` | exit 0 |
| `git status --porcelain -- src tests scripts examples CHANGELOG.md README.md AGENTS.md Cargo.toml Cargo.lock` | empty |

No dependency changed in the phase.

## Decisions Made

See `key-decisions`. The `devices_changed` signal doc in `src/dbus/v6.rs` was checked: its text ("A group of entries was added, removed or changed.") appears verbatim in the pinned `DEVICES6_INTROSPECTION` of `tests/dbus_v6_interface.rs` (line 657), so adding `reconnected` would change the pinned introspection XML. It stays as is; the kinds are documented in the module docs, README and CHANGELOG instead. Updating it is a deliberate pin change for a later plan.

## Open Points for the Spec Owner

- **New-bus reconnect verdicts (08-04, inferred):** when a dock comes back on new bus numbers and pairs into one `reconnected` event, a verdict the old id carried that the new id lacks produces no `cleared` (the old id is gone, the new id never had it), and a verdict whose code changed between the old and the new id is sent as `raised` on the new id, not `updated`. Spec 12(c) "compared with its previous self" can be read either way.
- **Spec 12(c) example drift:** the example shows `notable` `true` on a `reconnected` event, while D-03 and the code send `false`; its annotation says Devices5 fired `DeviceRemoved` / `DeviceAdded` for a same-id replug inside one window, but Devices5's id-based diff sees an unchanged id and sends neither.

## Pending human UAT

- **Dock hot-plug storm (SC1, SC2):** on a real USB 3 dock behind a Type-C port, `gdbus monitor --session --dest org.usbeehive.Devices` shows one grouped `added` on plug and one `removed` on unplug; a quick replug shows one `reconnected`.
- **Genuine over-current (SC3):** a faulty load or an overdrawn bus-powered hub raises `fault` `over_current` with the hedged text and `kernel.over_current_count`.
- **Suspend and resume on a UCSI laptop with a dock attached (SC4):** no `fault`, every event `reason` `resume`, `notable` false. Thunderbolt docks that take longer than `RESUME_SETTLE` (10 s) to come back may need the threshold retuned (assumption A3); also confirm CLOCK_MONOTONIC stops across the host's sleep state while CLOCK_BOOTTIME runs.
- **Partner USB child:** whether the target laptops populate the Type-C partner's USB child (`TypeCPartner.usb_name`); re-enumeration hints depend on it (A5).
- **Accepted behaviors to confirm with the user:** a user replugging a device inside a dock that stays attached reads as `reenumerated` (Pitfall 8); a Type-C replug faster than the 1.5 s window keeps the connection and counts as a re-enumeration; per D-10's tree-top rule a re-enumeration on the USB 2 half of a dock whose partner links the SuperSpeed half is not counted (fail-safe under-count).
- **Documented limitation, stale clock sample (inferred decision: no polling timer):** the daemon samples CLOCK_BOOTTIME and CLOCK_MONOTONIC only when it refreshes, so a sleep with no refresh in between makes the next genuine event read as resume once (`reason` `resume`, `notable` false, no fault counted). Check on hardware how often a wake goes by without a refresh; the fix would be a timer sample or logind `PrepareForSleep`, deferred.
- **Spec drift review:** the two open points above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] AGENTS.md unsafe_code convention was stale**
- **Found during:** Task 2
- **Issue:** The code-conventions line said only the watch module re-allows `unsafe`; 08-02 added `#[allow(unsafe_code)]` on `resume::sample` (`libc::clock_gettime`).
- **Fix:** The line now names `resume::sample` too.
- **Files modified:** AGENTS.md
- **Committed in:** 29db39b

Plan-level note: Task 3 says the orchestrator commits planning files; per the run instructions this executor commits the SUMMARY and the `08-VALIDATION.md` frontmatter change itself (planning-only commit, path-scoped).

**Total deviations:** 1 auto-fixed (1 stale doc).
**Impact on plan:** none; docs accuracy only.

## Issues Encountered

None. The gate passed first time; no `fix(08-06)` commit was needed.

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- Phase 8 is complete on branch `phase-8`: all six plans have SUMMARYs, the gate is green and `08-VALIDATION.md` reads validated.
- Remaining before release: the human UAT list above, the spec owner's call on the two open points, and (optionally) a deliberate update of the pinned Devices6 introspection doc for `reconnected`.

---
*Phase: 08-live-events*
*Completed: 2026-12-08*

## Self-Check: PASSED

- Files: scripts/dbus-smoke.sh, CHANGELOG.md, README.md, AGENTS.md, src/dbus/mod.rs, 08-VALIDATION.md, 08-06-SUMMARY.md exist
- Commits: f16f1fd, 29db39b are ancestors of HEAD
