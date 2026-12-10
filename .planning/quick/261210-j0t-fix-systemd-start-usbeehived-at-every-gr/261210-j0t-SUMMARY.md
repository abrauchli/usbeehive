---
phase: quick-261210-j0t
plan: 01
subsystem: daemon / systemd
tags: [systemd, usbeehived, graphical-session, login]
status: complete
requires: []
provides:
  - "usbeehived user unit wanted by default.target and graphical-session.target"
  - "drift test between render_unit and systemd/usbeehived.service"
affects: [usbee GNOME extension "Start and enable at login"]
tech-stack:
  added: []
  patterns: ["include_str! drift test pinning a shipped reference file to generated output"]
key-files:
  created: []
  modified:
    - src/bin/usbeehived.rs
    - systemd/usbeehived.service
    - CHANGELOG.md
    - README.md
decisions:
  - "Unit lines exactly `After=dbus.socket graphical-session.target` and `WantedBy=default.target graphical-session.target`; no PartOf=/BindsTo=/Requires= on graphical-session.target (no stop coupling)"
  - "install_service's printed next step stays `systemctl --user enable --now usbeehived.service` (enable adds missing [Install] symlinks)"
metrics:
  duration: 4min
  completed: 2026-12-10
  tasks: 2
  files: 4
estimate:
  tokens: 35000
  tasks: 2
actuals:
  tokens: 39800   # chars/4 over the four changed files (159339 chars); the diff itself is ~1.3k
  tasks: 2
  commits: 2
plan_head_before: 133e5ac468d94e18060ac67ef47c48159f3bd1a3
plan_head_after: cc2b8b762f0f122e1d072426fd35b79b481675d5
---

# Phase quick-261210-j0t Plan 01: Start usbeehived at every graphical login Summary

The usbeehived user unit is now ordered after and wanted by `graphical-session.target` in addition to `default.target`, so the user manager starts the daemon again at each GNOME login after a logout stopped it; a new test pins the reference unit to `render_unit`.

## Tasks

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 (tracer, TDD) | Install the unit into graphical-session.target too (render_unit, reference unit, tests, module doc) | cf12788 | src/bin/usbeehived.rs, systemd/usbeehived.service |
| 2 | CHANGELOG Fixed entry and README login note, full suites | cc2b8b7 | CHANGELOG.md, README.md |

## TDD Gate Compliance

- RED: updated `render_unit_substitutes_exec_start` (exact `After=` / `WantedBy=` / `Requires=` lines, no `PartOf=` / `BindsTo=`) and added `render_unit_matches_reference_unit`; targeted run gave `test result: FAILED. 1 passed; 1 failed` (the substitution test failed at the new `WantedBy=` assertion, the drift test passed because both files still matched each other).
- GREEN: changed both lines in `render_unit` and the reference unit; targeted run `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out`.
- RED and GREEN landed in one task commit (cf12788), as the plan's Task 1 commit spec prescribes.

## Verification (raw counts, via `rtk bypass`)

Task 1 checks:
- `cargo test --no-default-features --features dbus --bin usbeehived render_unit`: 2 passed, 0 failed
- reference unit: `^After=dbus.socket graphical-session.target$` 1, `^WantedBy=default.target graphical-session.target$` 1, `^WantedBy=default.target$` 0
- `src/bin/usbeehived.rs`: `WantedBy=default.target graphical-session.target` 2 hits, `^//!.*graphical-session.target` 1 hit
- `systemd-analyze --user verify systemd/usbeehived.service`: exit 0; its only diagnostic names `/usr/lib/systemd/user/spice-vdagent.service` (unrelated system unit), 0 lines name usbeehived
- `cargo fmt --all --check` and `cargo clippy --all-targets --all-features -- -D warnings`: clean

Full suites (once, after Task 2 edits; sums of all `test result:` lines per command):

| Command | Passed | Failed | Ignored | Exit |
|---------|--------|--------|---------|------|
| `cargo fmt --all --check` | - | - | - | 0 |
| `cargo clippy --all-targets --all-features -- -D warnings` | - | - | - | 0 |
| `cargo test` | 1028 | 0 | 0 | 0 |
| `cargo test --no-default-features` | 643 | 0 | 0 | 0 |
| `cargo test --no-default-features --features dbus` | 1145 | 0 | 0 | 0 |
| `cargo test --features ethtool` | 1033 | 0 | 1 | 0 |
| `cargo test --features drm` | 1040 | 0 | 0 | 0 |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` | - | - | - | 0 |
| `scripts/dbus-smoke.sh` | OK (Devices5 + Devices6 served, Generation 1, Features lists verdict:fault) | | | 0 |

Task 2 checks: CHANGELOG `[Unreleased]` has 1 `### Fixed`, 1 `systemctl --user reenable usbeehived`, 2 `graphical-session.target`; README has 1 `usbeehived --install-service`; `Cargo.toml` still `version = "0.14.0"` (1). No Cargo.toml / Cargo.lock change, no tag, no push.

## User action (this machine, after merge)

The installed unit at `~/.config/systemd/user/usbeehived.service` was not touched. To pick up the new symlink:

```bash
usbeehived --install-service
systemctl --user reenable usbeehived.service
```

(or press usbee's "Start and enable at login" again after the re-install).

## Pending human UAT

Needs a real desktop logout: after the two commands above, check that `~/.config/systemd/user/graphical-session.target.wants/usbeehived.service` exists, log out of GNOME and back in, then `systemctl --user is-active usbeehived` reads `active` and usbee shows devices.

## Deviations from Plan

None - plan executed exactly as written.

Note: the worktree was created on `33992f7` (the `whatcable-eol-final` / `origin/master` line) instead of the expected base; it had no commits of its own, so it was reset to `133e5ac` before starting, as the orchestrator's base check instructs.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: src/bin/usbeehived.rs, systemd/usbeehived.service, CHANGELOG.md, README.md
- FOUND: cf12788, cc2b8b7 (both ancestors of HEAD)
