---
phase: 09-output-polish-and-release
plan: 06
subsystem: report, text, cli, golden, issue-template
tags: [rust, out-02, cable-report, markdown, percent-encoding, issue-form, golden-tests]
status: complete

requires:
  - phase: 09-05
    provides: usbeehive::sources::sources_for and Source::label for the Source column
provides:
  - usbeehive::text::escape_controls, the FIX-09 escaper shared by the CLI and the report
  - usbeehive::report (Report, cable_report, MAX_URL_LEN), pure and unit-tested
  - usbeehive --report (Markdown plus a pre-filled issue link, no network, no browser)
  - report.md golden view for epr_charger_epr_cable, usb_behind_hub, hostile_strings
  - .github/ISSUE_TEMPLATE/cable-report.yml issue form (report textarea, no render)
affects: [09-07]

actuals:
  tokens: 12400
  tasks: 3
  commits: 3
plan_head_before: 3c2ca96aa1ffe1c73ef66785acaf4899266c85f3
plan_head_after: 5baab75652af5aee27157226a8b12a61ac4bd4e4

tech-stack:
  added: []
  patterns:
    - "Device strings only inside fenced blocks whose fence is one backtick longer than their longest backtick run; tables hold fixed vocabulary and numbers"
    - "Hand-written RFC 3986 percent-encoder (no new dependency); the link is cut at a line boundary outside any fence, the Markdown never"

key-files:
  created:
    - src/text.rs
    - src/report.rs
    - tests/golden/epr_charger_epr_cable.report.md
    - tests/golden/usb_behind_hub.report.md
    - tests/golden/hostile_strings.report.md
    - .github/ISSUE_TEMPLATE/cable-report.yml
    - .planning/phases/09-output-polish-and-release/09-USER-SETUP.md
  modified:
    - src/lib.rs
    - src/output.rs
    - src/main.rs
    - tests/golden.rs
    - tests/cli_smoke.rs
    - README.md
    - CHANGELOG.md

key-decisions:
  - "Report facts table adds two unlabeled rows, Partner connected and Cable present, so a partner-only port still says what was found (inferred)"
  - "Report link truncation cuts only between lines outside a fenced block, so a cut never leaves a fence open (stricter than the plan's line boundary)"
  - "Verdict bullets read `- <family> (<severity>): <summary>` with the summary escaped; trust flag sentences are escaped too although they are fixed vocabulary (inferred)"

requirements-completed: [OUT-02]

coverage:
  - deliverable: "Pure cable report: Markdown, fences, percent-encoding, 7500-byte cap, no serials"
    human_judgment: false
    verification:
      - kind: unit
        ref: "src/report.rs#tests (8 tests: percent_encode_keeps_only_unreserved, fence_is_longer_than_any_backtick_run, no_port_says_so_and_still_links_the_form, emarked_cable_report_has_facts_vdos_trust_and_title, trust_profiles_and_verdicts_appear, serials_and_container_ids_never_appear_and_strings_stay_fenced, issue_url_has_no_labels_or_body_and_fits_the_cap, oversized_report_is_cut_at_a_line_boundary)"
        status: pass
      - kind: command
        ref: "cargo test --no-default-features --lib report::"
        status: pass
  - deliverable: "Shared escaper with CLI output unchanged"
    human_judgment: false
    verification:
      - kind: unit
        ref: "src/text.rs#tests"
        status: pass
      - kind: golden
        ref: "cargo test --test golden (no existing golden changed)"
        status: pass
  - deliverable: "--report CLI flag, conflicts and goldens"
    human_judgment: false
    verification:
      - kind: integration
        ref: "tests/cli_smoke.rs#report_prints_markdown_then_the_issue_link, #report_conflicts_with_the_other_output_modes"
        status: pass
      - kind: golden
        ref: "tests/golden/{epr_charger_epr_cable,usb_behind_hub,hostile_strings}.report.md"
        status: pass
  - deliverable: "GitHub issue form cable-report.yml"
    human_judgment: true
    rationale: "YAML shape is checked by the plan's python assertion; whether GitHub renders the form and prefills `report=` can only be seen on github.com after the user pushes"

duration: 7min
completed: 2026-12-08
---

# Phase 9 Plan 06: OUT-02 cable report Summary

**`usbeehive --report` prints a Markdown cable report (fenced, escaped names; facts with their sources; raw identity VDOs; trust; charger profiles; verdicts) and a percent-encoded, at most 7500-byte link to a new `cable-report` issue form, without sending anything.**

## Performance

- Started: 2026-12-08T05:13:36Z
- Completed: 2026-12-08T05:20:11Z
- Tasks: 3, commits: 3
- Files: 7 created, 7 modified

## Accomplishments

- `src/text.rs`: `escape_controls`, the former private `output::term` with its doc and two tests; `output.rs` imports it as `term`, so no call site changed and no golden moved.
- `src/report.rs` (always compiled, no I/O): `Report { markdown, issue_url }`, `MAX_URL_LEN = 7500`, `cable_report`. One `## USB-C port <n>` section per Type-C summary with a partner or cable; private `percent_encode`, `fence_for`, `truncated_body`. It reads no serial, BOS Container ID, Thunderbolt id or raw attribute map.
- `--report` in `src/main.rs`: conflicts with `--json`, `--list`, `--tree`, `--watch`, `--raw`, `--capture-sysfs`; prints the Markdown, an empty line, then `Open this link to file the report (nothing is sent automatically): <url>`; exits 0.
- Goldens: `report.md` view for three scenarios via `REPORT_SCENARIOS`; CLI smoke tests for output and conflicts.
- `.github/ISSUE_TEMPLATE/cable-report.yml`: required `report` textarea without `render:`, required `cable` input, optional `host`, `charger`, `device`, `notes`; `labels: ["cable-report"]`; no `config.yml`. README usage line and paragraph; CHANGELOG Added entries.

## Sample (epr_charger_epr_cable.report.md, excerpt)

````markdown
## USB-C port 0

Names (device-supplied, escaped):

```text
Headline: USB-C Port 0
Subtitle: Device connected
Cable vendor: Apple, Inc.
```

| Fact | Value | Source |
|---|---|---|
| Cable speed | USB 3.2 Gen 2 (10 Gbps) | emarker claim |
| Cable max power | 240W | emarker claim |
| Cable max VBUS | 50V | emarker claim |
| Cable VID | 0x05AC | emarker claim |
| Charger maximum | 140W | charger claim |

| Identity | Index | Role | Value |
|---|---|---|---|
| cable (SOP') | 0 | ID Header | 0x180005AC |
| cable (SOP') | 3 | Cable VDO | 0x00022642 |

Cable trust: clean, no flags

- 28.0V at 5.00A = 140W
- charging (info): Charging at up to 140W
````

Title: `[Cable report] VID 0x05AC, USB 3.2 Gen 2 (10 Gbps)`.

## URL length of each golden report

| Scenario | URL bytes (version 0.12.1) |
|---|---|
| epr_charger_epr_cable | 2265 |
| usb_behind_hub | 270 |
| hostile_strings | 677 |

All far below `MAX_URL_LEN` (7500); the truncation path is covered by the 60-port unit test.

## Task Commits

1. Task 1: pure report module on a shared escaper - `fad0064` (feat)
2. Task 2: `--report` flag, `report.md` goldens, CLI smoke tests - `eaa8bb3` (feat)
3. Task 3: issue form, README, CHANGELOG - `5baab75` (docs)

## Golden changes

Three new files, no existing golden changed:
- `epr_charger_epr_cable.report.md`: the e-marked 240 W EPR cable with `emarker claim` / `charger claim` sources, four cable VDOs, clean trust, five charger profiles, two verdicts.
- `usb_behind_hub.report.md`: the no-port sentence and a link that still opens the form.
- `hostile_strings.report.md`: the hostile descriptor strings only escaped (`\u{1B}`, `\u{202E}`, ...) inside the Names fence; the fixture's serial (`SN`, U+2066, `123`) appears nowhere. CHG-04 scan passes (no "measured"/"delivered" prose).

## Verification

- `cargo test --lib report::` (8), `--lib text::` (2), `--no-default-features --lib report::` (8), `--bin usbeehive`, `--test golden` (66), `--test cli_smoke` (9): pass.
- `cargo build --no-default-features --features cli,sysfs`: pass.
- Issue form python YAML assertion: ok.
- Plan suites: `cargo test`, `cargo test --no-default-features`, `cargo test --no-default-features --features dbus`, `cargo test --features drm`, `cargo fmt --all --check`, both clippy lines, both rustdoc lines: all green.
- `tests/dbus_interface.rs` untouched (Devices5 frozen).

## Deviations from Plan

### Auto-fixed Issues

None needed. Additions beyond the plan's letter, all inside its intent:

**1. [Rule 2 - Correctness] Truncation never leaves a fence open**
- **Found during:** Task 1
- **Issue:** a cut at any line boundary could land inside the Names fence, putting the truncation note inside a code block.
- **Fix:** `truncated_body` only cuts after a line outside a fence; the unit test asserts an even fence count in the kept part.
- **Commit:** fad0064

**2. [Inferred] Extra unlabeled rows and Names lines**
- `Partner connected` and `Cable present` rows (empty Source) so a partner-only port still reports something; the Names block also carries `Vendor (name database)`, `E-marker chip by` and `Cable fingerprint` when present.
- **Commit:** fad0064

**3. [Inferred] Conflict smoke test also covers `--tree` and `--raw`**
- The plan listed `--json`, `--list`, `--watch`, `--capture-sysfs`; the test loops over all six conflicting flags.
- **Commit:** eaa8bb3

**TDD note:** tests and implementation of Tasks 1 and 2 landed in the same task commit, as the plan's one-commit-per-task rule asks; there is no separate RED commit.

**Total deviations:** 0 auto-fixed bugs, 3 documented additions. **Impact:** none on the plan's contract.

## User Setup Required

See `09-USER-SETUP.md`: after the user pushes, create the `cable-report` label in GitHub (abrauchli/usbeehive -> Issues -> Labels -> New label). The template's `labels:` attaches it only when the label exists; the link carries no `labels=` on purpose.

## Known Stubs

None.

## Next

Ready for 09-07 (ledger, AGENTS.md layout for `src/text.rs` and `src/report.rs`, 0.13.0, release gate).

## Self-Check: PASSED
