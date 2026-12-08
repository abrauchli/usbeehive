---
phase: 09-output-polish-and-release
verified: 2026-12-08T06:30:00Z
status: passed
score: 4/4 roadmap success criteria and 8/8 follow-ups verified
covered_files:
  - ".github/ISSUE_TEMPLATE/cable-report.yml"
  - ".planning/phases/09-output-polish-and-release/09-01-PLAN.md"
  - ".planning/phases/09-output-polish-and-release/09-01-SUMMARY.md"
  - ".planning/phases/09-output-polish-and-release/09-02-PLAN.md"
  - ".planning/phases/09-output-polish-and-release/09-02-SUMMARY.md"
  - ".planning/phases/09-output-polish-and-release/09-03-PLAN.md"
  - ".planning/phases/09-output-polish-and-release/09-03-SUMMARY.md"
  - ".planning/phases/09-output-polish-and-release/09-04-PLAN.md"
  - ".planning/phases/09-output-polish-and-release/09-04-SUMMARY.md"
  - ".planning/phases/09-output-polish-and-release/09-05-PLAN.md"
  - ".planning/phases/09-output-polish-and-release/09-05-SUMMARY.md"
  - ".planning/phases/09-output-polish-and-release/09-06-PLAN.md"
  - ".planning/phases/09-output-polish-and-release/09-06-SUMMARY.md"
  - ".planning/phases/09-output-polish-and-release/09-07-PLAN.md"
  - ".planning/phases/09-output-polish-and-release/09-07-SUMMARY.md"
  - "CHANGELOG.md"
  - "Cargo.toml"
  - "src/dbus/v6/battery.rs"
  - "src/dbus/v6/power.rs"
  - "src/dbus/v6/sources.rs"
  - "src/diagnostic.rs"
  - "src/display.rs"
  - "src/main.rs"
  - "src/output.rs"
  - "src/report.rs"
  - "src/sources.rs"
  - "src/watch.rs"
  - "tests/golden.rs"
covered_digest: "v4:sha256:bfad07f5fa93606de601743b05c087b0bdd9b85ecae5209571fb816f7cce9b3a"
behavior_unverified: 0
overrides_applied: 0
---

# Phase 9: Output polish and release Verification Report

**Phase Goal:** Users can tell a cable's or charger's claim from a measurement in every output and can turn an odd cable into a ready-to-file report. usbeehive 0.13.0 ships with every wire change documented.
**Verified:** 2026-12-08
**Status:** passed (hardware UAT pending, non-blocking; see below)
**Re-verification:** No, initial verification

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Every labeled fact in text, JSON and Devices6 carries its source, and the goldens pin it | VERIFIED | `src/sources.rs::sources_for` is the single decision point. It is called by `src/output.rs` (text tags, JSON `sources`), `src/report.rs` and `src/dbus/v6/sources.rs` (Devices6 section). `sources` is in `FEATURES`. Golden `epr_charger_epr_cable.tree.txt` shows `[emarker claim]`, `[charger claim]`, `[database]`; its `.json` carries a `sources` object (`cable.max_power_mw: emarker_claim`, `power.charger_max_mw: charger_claim`, ...); `battery_charge_paused` shows `[negotiated]`. `tests/dbus_v6_interface.rs::assert_sources_match_sections` checks the Devices6 section against `LABELED_KEYS`. |
| 2 | `--report` prints Markdown plus a pre-filled issue URL, posts nothing; device strings fenced, URL percent-encoded and capped, serials stripped; `cable-report.yml` exists | VERIFIED | `target/debug/usbeehive --report` ran: exit 0, prints Markdown and `https://github.com/abrauchli/usbeehive/issues/new?template=cable-report.yml&title=...&report=...`. `report.rs` has `MAX_URL_LEN = 7500`, a line-boundary truncation with the "(report truncated ...)" line, `fence_for` (fence longer than any backtick run) and a unit test that a serial and container id never appear. No network or process spawn in `report.rs` or `main.rs` (grep). `--report --json` is rejected by clap. Goldens `epr_charger_epr_cable.report.md`, `hostile_strings.report.md` and `usb_behind_hub.report.md` pin the output. `.github/ISSUE_TEMPLATE/cable-report.yml` exists and has a required textarea with id `report` (the URL parameter name, per D-22). |
| 3 | CHANGELOG lists every ledger entry, the Devices6 interface and every new signal | VERIFIED | `## [0.13.0]` section (about 1000 lines) covers PID, 240 W/EPR, DFP Host, active-only transport flags, reserved values, hub-limited advice, the Devices6 interface, `DevicesChanged`, `VerdictChanged`, `reconnected`, `fault`, `sources`, `charge_start_threshold_pct`, `charge_paused`, `contract_trusted`, the Studio Display top mode. Spot-checks of ledger rows (entry shape, moved keys, `transport.usb2`, `ListPorts`/`Diagnose`, milliwatt rename, settle window) all found. The CapabilityDegraded/Restored replacement is described as "verdict signals keyed on the entry id" and the signal set is named. |
| 4 | AGENTS.md pre-release gate passes; `Cargo.toml` is 0.13.0; Unreleased moved to 0.13.0 | VERIFIED | See gate table. `Cargo.toml` and `Cargo.lock` both read 0.13.0; `usbeehive --version` prints 0.13.0. `## [Unreleased]` is empty and directly followed by `## [0.13.0] - 2026-12-07`; compare links updated (`[Unreleased]: .../v0.13.0...HEAD`). |

**Score:** 4/4 truths verified, 0 present-but-behavior-unverified.

### Release gate (run by the verifier, raw output via `rtk bypass`)

| Command | Result |
|---------|--------|
| `cargo test` | exit 0, all suites ok (770 lib tests plus integration and doctests) |
| `cargo test --no-default-features --features dbus` | exit 0, 1115 passed, 0 failed |
| `cargo test --all-features` | exit 0, 1239 passed, 0 failed |
| `cargo test --no-default-features` | exit 0, 626 passed |
| `cargo test --features ethtool` | exit 0, 995 passed |
| `cargo test --features drm` | exit 0, 1002 passed |
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo clippy --all-targets --all-features -- -D warnings` | clean |
| `cargo clippy --all-targets --features drm -- -D warnings` | clean |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` (and `--all-features`) | clean |
| `cargo +1.85 build --locked --all-features` | builds |
| `scripts/dbus-smoke.sh` | "OK (Devices5 + Devices6 served, Generation 1, Features lists verdict:fault)" |

No tag `v0.13.0` exists (`git tag` ends at v0.9.0 and older plus earlier tags; none matching 0.13). `master` is 368 commits ahead of `usbeehive/master`, so nothing is pushed. `tests/dbus_interface.rs` has no diff since the phase began (Devices5 byte-identical). `git status` shows only the pre-existing untracked files (`.planning/quick/20260509-rename-to-usbeehive/`, `.planning/state.json`, `yogi-charging*.json`). The phase added no `TBD`, `FIXME`, `XXX`, `TODO` or `HACK` markers.

### Follow-ups F1 to F8

| # | Follow-up | Status | Evidence |
|---|-----------|--------|----------|
| F1 | Devices6 `power` omits the distrusted UCSI contract | VERIFIED | `src/dbus/v6/power.rs` gates `requested_mw`, `contract_mv` and `requested_ma` on `summary::distrusted_ucsi_reading(s).is_none()` (the rule the `charging` verdict and `sources_for` use) and publishes `contract_trusted` whenever a UCSI reading exists. `charger_max_mw` and `pdos` stay. Tests in `tests/battery_scenarios.rs` `mod devices6`: `distrusted_ucsi_contract_is_not_published`, `trusted_ucsi_contract_is_published_and_marked_trusted`, `a_distrusted_contract_is_never_labeled_negotiated`, all passing. |
| F2 | `charge_start_threshold_pct` plus `charge_paused` rule | VERIFIED | Read in `src/sysfs/battery.rs` (`charge_control_start_threshold`), carried in `BatteryState`, published as Devices6 `battery.charge_start_threshold_pct` (type `u`, per D-23). `diagnostic.rs` adds `Bottleneck::ChargePaused` between the start and end thresholds, with unit tests and goldens `battery_charge_paused` (78/80/75, "Charging paused ... charging resumes below 75% and stops at 80%") and `battery_charge_limit_reached`. The review fixes WR-01 (discharging band) and IN-06 (start threshold 0) are in. |
| F3 | `--watch` subsystems | VERIFIED | One shared `usbeehive::watch::HOTPLUG_SUBSYSTEMS = [usb, typec, net, power_supply, drm, thunderbolt]`, used by `src/main.rs` (`--watch`) and `src/bin/usbeehived.rs` (`DAEMON_SUBSYSTEMS`), so the two cannot drift. |
| F4 | Spec 12(c) | VERIFIED | `.planning/specs/DBUS-V6-DESIGN-SPEC.md` ~2128: the `reconnected` example reads `'notable': <false>`. The `notable` table row and the annotation (line 2149) say `reconnected` is never notable. No other copy reads true. |
| F5 | Studio Display 5120x2880 | VERIFIED | Golden `display_studio_display_5k.tree.txt` reads "Top mode: 5120×2880 at 60.00 Hz [descriptor]". Commits 94f6f4b and e8374d1 plus the review fix cfa9094 (tile guard: one tile is `fine` only when every tile is live; otherwise `below_monitor_maximum`). Real tiled-hardware behavior is UAT. |
| F6 | No trailing blank line in goldens | VERIFIED | Scanned every `tests/golden/*.txt`: each ends with exactly one newline and the last line is non-blank. The blank lines that remain are separators between devices. |
| F7 | Only two goldens keep the reserved-latency warning | VERIFIED | `grep` for the reserved-latency warning finds it only in `reserved_values_cable` and `zero_vid_cable` (tree and list, and the matching `.json`). The two other goldens that read "Cable trust: warned" (`active_usb4_cable`: termination value 0; `cable_fingerprint_match`: unknown vendor ID 0x1234) warn for unrelated reasons, not latency. |
| F8 | Documented limitation | VERIFIED | CHANGELOG 0.13.0 "Known limitations" says Devices6 never pairs a `tb:` or `drm:` group as `reconnected`; the spec (~1645) and the `src/dbus/group.rs` module doc say the same (D-27). |

### Requirements Coverage

| Requirement | Status | Evidence |
|-------------|--------|----------|
| OUT-01 | SATISFIED | Truth 1 |
| OUT-02 | SATISFIED | Truth 2 |
| OUT-03 | SATISFIED | Truth 4 and the gate table |
| WIRE-05 | SATISFIED | Truth 3 |

No orphaned requirements: REQUIREMENTS.md maps only these four to Phase 9, and all four are claimed by the plans.

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| `--report` on the host sysfs (no Type-C port) | `target/debug/usbeehive --report` | Prints "No USB-C port with a partner or cable was found." and a template-pointing URL, exit 0 | PASS |
| `--report` conflicts with `--json` | `usbeehive --report --json` | clap error | PASS |
| Report with a cable (fixture) | golden `epr_charger_epr_cable.report.md` | Fenced names, facts table with Source column, raw VDOs, charger profiles, verdicts, percent-encoded URL | PASS |
| Version | `usbeehive --version` | `usbeehive 0.13.0` | PASS |

There is no sysfs fixture tree on disk (`tests/fixtures/` holds only `edid/`; trees are built by `tests/fixture_builder.rs`), so the typec spot-check used the golden that the test suite renders and compares byte for byte.

### Anti-Patterns Found

None blocking. Open, non-blocking review items recorded in `09-REVIEW-FIX.md`: IN-02 (start/end thresholds aggregated from different batteries) and IN-05 (the golden "measured" carve-out in `tests/golden.rs` is wider than needed). Both are info-level.

## Human verification / UAT pending (does not block)

The dev box has no UCSI laptop, Type-C or Thunderbolt hardware, and the ROADMAP notes make hardware UAT a user task. Fixture tests cover the logic; none of the following contradicts a passing verification.

1. **F1 on the UCSI laptop** (Lenovo Yogi): `busctl --user introspect`/`gdbus call` Devices6 `GetDevice` on the charging port while the battery draws more than the 5 V UCSI reading allows. Expect `power.contract_trusted = false` and no `contract_mv`, `requested_ma`, `requested_mw`.
2. **F2 on the ThinkPad**: battery between the start and end thresholds, AC online, not charging. Expect the "Charging paused" verdict and `battery.charge_start_threshold_pct` on the wire.
3. **F5 on a real Studio Display** (and any other tiled monitor): confirm "Top mode: 5120x2880" and the tile-guard verdict with one and both tiles live.
4. **Live `--watch`** hot-plugging a network adapter or monitor now produces events (F3).
5. **GitHub setup** (`09-USER-SETUP.md`, still "Incomplete"): create the `cable-report` label, open a `--report` link while signed in, and confirm the form opens with the Report field filled. The form works without the label; GitHub just does not attach it.

## Release state (left for the user)

Not pushed, not tagged, not published, as ordered. Remaining manual steps: push, `git tag v0.13.0`, `cargo publish`, create the label above.

## Gaps Summary

No gaps. All four ROADMAP success criteria and all eight follow-ups are backed by code, goldens and test runs in this verification, not by SUMMARY claims. Hardware UAT is pending but does not block the phase.

---

_Verified: 2026-12-08_
_Verifier: Claude (gsd-verifier)_
