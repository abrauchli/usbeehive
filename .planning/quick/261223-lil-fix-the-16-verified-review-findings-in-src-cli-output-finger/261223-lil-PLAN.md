---
phase: quick-261223-lil
plan: 01
type: execute
wave: 1
depends_on: ["261223-lik"]
files_modified:
  - src/main.rs
  - src/output.rs
  - src/fingerprints.rs
  - src/bin/usbeehived.rs
  - src/lib.rs
  - src/pd.rs
  - src/power.rs
  - src/report.rs
  - src/summary/typec.rs
  - src/dbus/v6/typec.rs
  - tests/cli_smoke.rs
  - tests/golden.rs
  - tests/golden
  - README.md
  - CHANGELOG.md
  - Cargo.toml
  - .planning/specs/DBUS-V6-DESIGN-SPEC.md
autonomous: true
requirements: [QUICK-261223-lil]

must_haves:
  truths:
    - "`usbeehive` into a closed pipe exits 0 with empty stderr; any other output error prints one `usbeehive: <error>` line and exits 1, never Rust debug text"
    - "`--sysfs-root` naming a missing directory prints `usbeehive: sysfs root <path> is not a directory` and exits 2, also as the source of `--capture-sysfs` (no destination is created)"
    - "`usbeehive --raw` prints the flat list with raw sysfs attributes; `--raw --json` stays JSON; `--raw --tree` is refused"
    - "A broken, oversized or explicitly named but missing cable fingerprints file gives one stderr line from the CLI and from usbeehived, and the exit status and stdout do not change; a missing default file stays silent"
    - "The default tree shows the charging verdict under a Type-C port, `Ethernet link up` for an adapter with carrier but no speed, and `No USB devices found.` when only empty root hubs exist"
    - "`--list` prints the data-rate summary and detail as prose, an over-budget hub as a finding line, and plain words for power mode, carrier and linked entries; every hub name shown today is still shown"
    - "CLI JSON keeps every existing key and value; the only addition is `hubPower` on a hub that has the verdict"
    - "A partner with UFP product type 3 reads `Power Sink Device`; Devices6 `typec.partner_ufp_type` tokens are unchanged for every bit pattern"
    - "Variable and battery PDOs print their voltage range, and a PDO that declares no current prints no `0.00A`"
  artifacts:
    - path: src/fingerprints.rs
      provides: "`check`: the reason the fingerprints file in use gives no names"
      contains: "pub fn check"
    - path: src/output.rs
      provides: "`write_charging`, prose data-rate and hub-power findings, `hubPower` JSON, text-only value mapping"
      contains: "fn write_charging"
    - path: src/pd.rs
      provides: "`ProductType::Psd` and the partner-side mapping"
      contains: "Psd"
    - path: tests/golden/root_hub_only.tree.txt
      provides: "Golden of a machine with one empty root hub"
      contains: "No USB devices found."
    - path: tests/golden/hub_over_budget.json
      provides: "Golden of the `hubPower` object"
      contains: "over_budget"
  key_links:
    - from: src/main.rs
      to: src/fingerprints.rs
      via: "`fingerprints::check` called before `with_system_names`, whose `is_file` filter would hide a missing explicit path"
      pattern: "fingerprints::check"
    - from: src/bin/usbeehived.rs
      to: src/fingerprints.rs
      via: "same `fingerprints::check` call at daemon start"
      pattern: "fingerprints::check"
    - from: src/summary/typec.rs
      to: src/pd.rs
      via: "the partner subtitle and `partner_ufp_type_token` share one partner-side product type mapping"
      pattern: "partner_ufp_type"
---

<objective>
Fix 16 verified review findings in the CLI entry point, the text and JSON renderer, the fingerprints loader, the PD and PDO labels, and the crate docs.

Purpose: the CLI reports user errors instead of hiding them, and its default views show the findings the crate already computes.
Output: the fixes below with tests, reviewed golden diffs, and CHANGELOG `[Unreleased]` entries. No release, version bump, tag or push.

Findings, by task (none is skipped):

| # | Finding | Task |
|---|---|---|
| 1 | A broken or explicitly named but missing cable fingerprints file is ignored without any message | 1 |
| 2 | Output errors, including a closed pipe, print as Rust debug text | 1 |
| 3 | A nonexistent `--sysfs-root` is reported as an empty machine | 1 |
| 4 | A mistyped `--sysfs-root` is accepted silently; `InvalidRoot` is never used (same defect as 3, one fix) | 1 |
| 5 | `--raw` does nothing in the default tree view | 1 |
| 6 | The capture's reference JSON does not equal the replay on hosts with `usb.ids` or a fingerprints file | 1 |
| 7 | With only empty root hubs the tree prints a speed legend and no "No USB devices found." | 2 |
| 8 | The default tree view omits the charging verdict | 2 |
| 9 | `--list` prints the data-rate verdict as an enum name and never its sentence or advice | 2 |
| 10 | The CLI never shows the hub over-budget finding | 2 |
| 11 | Tree says "no Ethernet link" for an adapter that is up but reports no speed | 2 |
| 12 | The text views print machine tokens as user-facing values | 2 |
| 13 | `write_power_lines` carries two merged doc comments | 2 |
| 14 | A partner of UFP type 3 (PSD) is shown as "Passive Cable" | 3 |
| 15 | Variable and battery PDOs show only their minimum voltage | 3 |
| 16 | Dependency snippets and feature tables are stale | 3 |

Where the plan departs from the reviewed fix (checked against the code at b567aae):

- **Finding 9, "Limited by" line.** The review drops `usb_link_limited_by` from the list because the prose names the hub. That holds only for a `Degraded` verdict: `bos::attribute` leaves the detail of a `BelowCapability` verdict alone, so goldens `usb_behind_hub`, `net_behind_usb2_hub` and `usb_hub_limit` would lose the hub's name. Drop the line only when the printed detail already contains it.
- **Finding 14, UFP type 4.** The review maps type 4 to undefined. Devices6 publishes `other` for it today and the spec (table 4.25) documents `other` as "Reserved or vendor-specific value", so dropping the key would change the published interface. Map 4 to `ProductType::Other`: the token stays, and only the subtitle treats it as undefined.
- **Finding 6, comparison command.** After finding 1, `USBEEHIVE_CABLE_FINGERPRINTS=/nonexistent` prints one stderr line. Stdout, the part being compared, is unaffected; the README sentence says so.

Ownership across the batch:

- The `Cargo.toml` `dbus` feature comment is also a finding of 261223-lik, which **owns** it. Touch it here only if it still names Devices5 alone after that item.
- `watts_label` and `power_label` belong to 261223-lim, the Low-Speed (1.5 Mbps) reader and the `speed_color` comment to 261223-lio, per-port USB4 marking to 261223-lin and 261223-lio, and moving `root_hub` and other fixture helpers out of `tests/golden.rs` to 261223-lip. Leave all of these as they are.
- `depends_on` 261223-lik: it edits the same README, CHANGELOG and `Cargo.toml` regions, and its data-link fix changes goldens that Task 2 regenerates.
</objective>

<context>
@.planning/STATE.md
@AGENTS.md

Line numbers are from b567aae; 261223-lik lands first, so locate code by name.

- `src/main.rs`: `main() -> io::Result<()>` (78), `Sysfs::with_root(p)` (81), `run_capture` (146, already exits 2 through `std::process::exit`), `run_watch` (202; `run_loop_with` returns a callback error unchanged).
- `src/fingerprints.rs`: `parse` (88), `load` (144), `fingerprints_path` (159). `usbids::read_capped` checks the metadata before it opens, so a FIFO never blocks. `DeviceManager::with_system_names` filters the path with `is_file`.
- `Sysfs::try_with_root` returns `Error::InvalidRoot`, displayed as `sysfs root <path> is not a directory`.
- `src/output.rs`: `write_property` (187) has three callers: `print_text_iter`, `print_displays`, `print_typec_summary`. `hidden_property` (668) also filters the CLI JSON, so text-only rules must not go into it. Every device string printed as text goes through `term`.
- `verdict.rs` `hub_power` needs both a budget (`bmAttributes` says bus-powered) and enumerated children. No current golden has both, so no existing JSON golden gains `hubPower`.
- `pd::decode_id_header` shares one UFP table between cable (SOP') and partner (SOP). `cable.rs` and `trust.rs` rely on 3 = `PassiveCable`: do not change it.
- `tests/golden.rs`: `SCENARIOS`, `render_scenario`, `root_hub`, `HUB_IFACE`. A view file without a `SCENARIOS` entry fails the suite.

Constraints:

- Devices5 is frozen: do not edit `tests/dbus_interface.rs` or a Devices5 doc comment. No Devices6 name, member, signature, key or token changes. Entry subtitles are documented display prose, so finding 14 may change one.
- Never restart, stop or reinstall a running usbeehived. `scripts/dbus-smoke.sh` uses a private bus and is fine.
- Run builds and tests as `heavy <command>` with a 10-minute timeout. An output filter may strip cargo lines: rely on exit status, or prefix a command with `rtk bypass` when you need its raw text.
- Commit with explicit paths (`git commit -- <paths>`), conventional messages, US spelling. Leave untracked files in the repo root and `.planning/` alone.
- The full release gate runs once after the whole batch, not here.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: CLI entry point reports user errors (findings 1 to 6)</name>
  <files>src/main.rs, src/fingerprints.rs, src/bin/usbeehived.rs, tests/cli_smoke.rs, README.md, CHANGELOG.md</files>
  <behavior>
    New `tests/cli_smoke.rs` tests, each running the binary with `env_clear()` so host files cannot leak in:
    - Closed pipe: stdout is the writer of a `std::io::pipe()` whose reader was dropped before the spawn (no race). For the tree, `--list`, `--json` and `--report`: exit 0, stderr empty.
    - Full disk: stdout is `/dev/full` opened for writing. Exit 1, stderr is one line starting with `usbeehive: `, without `Os {`.
    - Missing root: `--sysfs-root <missing>` exits 2, stdout empty, stderr contains `is not a directory`. The same with `--capture-sysfs <dest>` added, and `<dest>` does not exist afterwards.
    - `--raw` stdout equals `--list --raw` stdout and contains `Raw sysfs attributes:`; `--raw --tree` fails with `cannot be used with`.
    - Fingerprints: with the variable naming a missing file, and naming a file with a trailing comma, exit 0, stdout equal to a run without the variable, stderr exactly one line containing the path. With only `HOME` set to an empty directory, stderr is empty.
    Unit tests of `fingerprints::check` in `src/fingerprints.rs`:
    - Reason: explicit missing path, explicit directory, invalid JSON, a JSON object, a file over the cap.
    - `None`: variable empty or unset with no default file, a valid list, a valid list with skipped rows.
  </behavior>
  <action>
    Write the tests first and see them fail, except where a new function is needed to compile.

    Finding 1: in `src/fingerprints.rs`, move the JSON step of `parse` into a private helper that returns the rows or a reason (invalid JSON with serde's message, or not a JSON list). `parse` keeps its tolerant result. Add `pub fn check(env: impl Fn(&str) -> Option<String>) -> Option<String>` under the same `cli` / `dbus` cfg as `load`. It resolves the path with `fingerprints_path` and returns a one-line message naming the path and the reason when the file is unreadable, larger than `MAX_FINGERPRINT_BYTES` or not a JSON list, or when `FINGERPRINTS_ENV` is set and non-empty and the path is not a regular file. A default path that is not a regular file returns `None`. Check the metadata before opening, so a FIFO is never opened. Skipped rows are not a problem. Leave `load`, `fingerprints_path` and `with_system_names` unchanged. Call it with the process environment in `src/main.rs` after the capture branch and before `with_system_names`, printing `usbeehive: <message>` to stderr, and in `run_daemon` before the manager is built, printing `usbeehived: <message>`. Both carry on. Add one sentence to the README fingerprints paragraph.

    Finding 2: rename `main` to `run() -> io::Result<()>`; the new `main` returns `ExitCode`. `Ok` and `ErrorKind::BrokenPipe` give SUCCESS silently, any other error prints `usbeehive: {e}` to stderr and gives FAILURE. `run_watch` stays inside `run`, so a closed pipe ends `--watch` the same way.

    Findings 3 and 4: for a given `--sysfs-root` use `Sysfs::try_with_root`; on error print `usbeehive: {e}` and exit with status 2, in the same style as the existing `--watch` message. This runs before the capture branch.

    Finding 5: set `use_list` to `cli.list`, or `cli.raw` without `cli.json`; `run_watch` already receives `use_list`. Add `conflicts_with = "tree"` to the `raw` argument and say in its help that it implies `--list` unless `--json` is given. Make the README usage comment for `usbeehive --raw` say it prints the flat list with raw attributes.

    Finding 6: keep the reference host-independent and correct the `run_capture` doc comment: the reference is rendered without the host's name databases, so it equals a replay that loads none. In the README `--capture-sysfs` paragraph add the comparison command from the review (`USBEEHIVE_USB_IDS=/nonexistent USBEEHIVE_CABLE_FINGERPRINTS=/nonexistent usbeehive --sysfs-root DIR --json`) and note that the stderr line about the missing fingerprints file is expected.

    Add CHANGELOG `[Unreleased]` entries. The exit statuses (2 for a bad root, 0 for a closed pipe) and the `--raw` change are user-visible, so name them. Commit.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --test cli_smoke --test capture && cargo test --lib fingerprints && cargo check --all-targets --all-features'</automated>
  </verify>
  <done>All behavior cases pass, the capture tests pass unedited, and the daemon builds with the check. By hand once: `usbeehive --watch` piped into a reader that exits at once ends with status 0 and no message.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Text views and JSON show the computed findings (findings 7 to 13)</name>
  <files>src/output.rs, tests/golden.rs, tests/golden, CHANGELOG.md</files>
  <behavior>
    - New golden scenario `root_hub_only` (one empty root hub `usb1`, the state of a VM): tree and list are exactly `No USB devices found.`.
    - New golden scenario `hub_over_budget`: a hub with `bmAttributes` 0xa0 at 480 Mbps and two bus-powered children declaring 500 mA and 300 mA. The list has a `Hub power:` finding with its detail; the JSON has `hubPower` with code `over_budget` and severity `notice`.
    - `net_hint` unit test: carrier up without a speed gives `Ethernet link up`; carrier false or unknown gives `no Ethernet link`; carrier up with a speed is unchanged.
    - Text value unit test: both `power_mode` tokens, `net.carrier` true and false, a linked id found in the entries, a `typec:portN` id not found, a `usb:` id not found (printed raw), and a hostile headline printed escaped.
  </behavior>
  <action>
    Commit each step below separately, with its regenerated goldens in the same commit, so every golden diff has one cause. Regenerate with `USBEEHIVE_UPDATE_GOLDEN=1` (that run fails on purpose), read every changed line in `git diff -- tests/golden`, then run again without the variable.

    Finding 13: merge the doc comment of `write_power_lines` into one: drop the repeated opening sentence and keep the labeling sentence as a second paragraph. No golden change.

    Finding 7: in `print_tree_colored`, filter root hubs without children right after `tree_roots` and drop the `continue` in the loop, so the empty message, the gap and the legend all follow the filtered list. Add the `root_hub_only` scenario. No existing golden may change.

    Finding 8: move the charging block of `print_text_iter` into `write_charging(w, dev)` and call it there and at the end of `print_typec_summary`, after the data-link line. Expected diff: one or two added lines in the tree golden of each scenario whose CLI JSON has a `charging` object (14 at b567aae), nothing else.

    Finding 11: in `net_hint` add the arm for carrier `Some(true)` without a speed and update the doc comment. No golden change.

    Finding 9: in `print_text_iter`, after the charging block, print `data_rate.summary` when the verdict is not `Unknown`: a yellow line with the warning glyph when `is_warning`, otherwise a neutral bullet, then the non-empty detail dimmed. Both go through `term`, since the detail can carry a hub's product string. Add a text-only skip predicate used by this loop alone: `usb_link_verdict` and `usb_link_degraded` always, and `usb_link_limited_by` only when `data_rate.detail` already contains its value (see the objective). Keep `usb_link_companion_missing`. Remove the label and color arms for the two always-skipped keys, which nothing reaches any more. Expected: list goldens only, and the hub name still present in every list golden that has it today.

    Finding 10: extend the verdict loop of `print_text_iter` so a `HubPower` verdict of severity `Notice` prints like the network one, with the prefix `Hub power:`; `within_budget` prints nothing. Factor the code, severity, summary and detail object out of `network_json` into a helper, and use it for a `hubPower` key in `device_json` whenever the entry has a `hub_power` verdict. Add the `hub_over_budget` scenario.

    Finding 12: give `write_property` the entry list and map values in one helper, in the text path only: `power_mode` `usb_power_delivery` to `USB Power Delivery` and `default` to `USB default power` (`1.5A` and `3.0A` already read as words); `net.carrier` to `yes` / `no`; `usb_device` and `display.via` to the headline of the entry with that id, else `USB-C Port N` for a `typec:portN` id, else the raw value. The result still goes through `term`. Pass the entries through `print_typec_summary` and `print_displays`. Add `usb_capable_speed_mbps` to the text-only skip predicate when `usb_capable_speed` is present. Leave the units in labels as they are. Expected: about 100 text goldens change on these lines only.

    No `*.json` golden that exists before this task may change. Add CHANGELOG entries, naming `hubPower` as an additive JSON key.
  </action>
  <verify>
    <automated>heavy cargo test --test golden && heavy cargo test --bin usbeehive && grep -c 'Charger connected but running on battery' tests/golden/on_battery_with_charger.tree.txt # [HEAD=0 EXPECT==1 @b567aae]</automated>
  </verify>
  <done>Goldens pass without the update variable. `git diff --name-only --diff-filter=M <commit before this task>..HEAD -- 'tests/golden/*.json'` prints nothing. Every text golden change is explained by one of the steps.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: PD partner and PDO labels, crate docs (findings 14 to 16)</name>
  <files>src/pd.rs, src/summary/typec.rs, src/dbus/v6/typec.rs, src/power.rs, src/output.rs, src/report.rs, src/lib.rs, README.md, Cargo.toml, CHANGELOG.md, .planning/specs/DBUS-V6-DESIGN-SPEC.md</files>
  <behavior>
    - Subtitle, Apple VID: UFP 3 gives `Apple — Power Sink Device`; UFP 4 with DFP 3 gives `Apple — Power Brick`; UFP 4 alone gives `Apple — Unknown`. The existing subtitle tests pass unedited.
    - `partner_ufp_type_token`: the existing assertions pass unedited (`PassiveCable` gives `psd`), plus `ActiveCable` gives `other`.
    - `decode_id_header` still yields `PassiveCable` for UFP 3.
    - `voltage_label`: Variable and Battery 5 to 20 V give `5.0-20.0V`; Fixed 9 V gives `9.0V`; equal minimum and maximum give one figure; the PPS test passes unedited.
    - List and report profile lines: a variable PDO shows range, current and power; a battery PDO shows range and power without `0.00A`.
  </behavior>
  <action>
    Finding 14: add `ProductType::Psd` (documented as the partner-side meaning of UFP type 3, never produced by `decode_id_header`) with the label `Power Sink Device`. Add one crate-internal helper in `src/pd.rs` that maps a decoded UFP type to its partner (SOP) meaning: `PassiveCable` to `Psd`, `ActiveCable` to `Other` (reserved on SOP), anything else unchanged. Use it in `partner_ufp_type_token`, where `Psd` gives `psd` and `Other` gives `other`, so no published token changes. Use it for the subtitle in `src/summary/typec.rs`, treating `Other` as undefined so the DFP type or `Unknown` follows. Move the explanation of the shared table from the token function's doc to the helper. In spec table 4.25 replace the `(new)` cell of the `psd` row with the subtitle wording the neighboring rows use.

    Finding 15: `voltage_label` prints a range whenever `max_voltage_mv` is greater than `voltage_mv`, whatever the type; update its doc and the two voltage field docs to include battery supplies. In the profile lines of `print_text_iter` and of `write_profiles` in `src/report.rs`, leave the current out when `current_ma` is 0. Do not touch `power_label`.

    Finding 16: replace the versioned dependency snippets in `src/lib.rs` (two) and README (three) with `cargo add usbeehive --no-default-features`, adding `--features sysfs` or `--features watch` for the other cases, in a shell-tagged fence so rustdoc does not compile it. Add `ethtool`, `dbus` and `drm` rows to the feature table in `src/lib.rs` and a `drm` row to the README one, worded after the AGENTS.md feature table. Use plain code spans for feature-gated items in `src/lib.rs`: an intra-doc link to the `dbus` module fails the default-feature rustdoc gate. If the `Cargo.toml` comment on `dbus` still names only Devices5, name Devices6 and the deprecated Devices5; otherwise leave it.

    Add CHANGELOG entries: `ProductType::Psd` as an addition, and the subtitle change as visible in the CLI, the report and the display prose of both D-Bus interfaces. Run `cargo fmt --all`. Commit code and docs separately.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --lib --all-features && cargo test --bin usbeehive --test golden --test typec_pd_scenarios && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps' && test "$(cat README.md src/lib.rs | grep -c 'usbeehive = { version')" -eq 0 # [HEAD=5 EXPECT==0 @b567aae]</automated>
  </verify>
  <done>All behavior cases pass, no golden changes in this task, rustdoc is clean, and no versioned snippet is left.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| USB device to terminal | Product strings and headlines are device-controlled and reach new text lines |
| User file to process | The fingerprints file path and content come from the environment |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261223-lil-01 | Tampering | New text lines in `src/output.rs` (data-rate detail, linked entry headline, hub power) | medium | mitigate | Every value passes `term`; unit test with a hostile headline; the `hostile_strings` golden covers the Type-C line |
| T-261223-lil-02 | Denial of service | `fingerprints::check` on a FIFO, device or huge file | low | mitigate | Metadata check before the open, read capped at `MAX_FINGERPRINT_BYTES` |
| T-261223-lil-03 | Tampering | Published D-Bus contract | medium | mitigate | No token, key or signature change; `tests/dbus_interface.rs` and the token assertions pass unedited |
</threat_model>

<verification>
Once, after Task 3:

- `heavy sh -c 'cargo fmt --all --check && cargo clippy --all-targets --all-features -- -D warnings'`
- `heavy cargo test --no-default-features --features dbus --test dbus_interface --test dbus_v6_interface`, with neither test file edited
- `heavy scripts/dbus-smoke.sh` (private bus), since `src/bin/usbeehived.rs` and `src/dbus/` changed
- `git status --short` lists only the files that were untracked before the plan started
</verification>

<success_criteria>
- All 16 findings are fixed; the SUMMARY lists the three departures from the reviewed fixes.
- CLI JSON and D-Bus stay compatible: `hubPower` is the only new JSON key, no D-Bus token changed.
- Every golden change sits in the commit that causes it.
</success_criteria>

<output>
Create `261223-lil-SUMMARY.md` in this plan's directory when done.
</output>
