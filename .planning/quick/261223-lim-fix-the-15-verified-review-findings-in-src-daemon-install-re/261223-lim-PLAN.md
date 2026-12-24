---
phase: quick-261223-lim
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src/topology.rs
  - src/power.rs
  - src/output.rs
  - src/report.rs
  - src/usb.rs
  - src/vendor.rs
  - src/typec.rs
  - src/thunderbolt.rs
  - src/watch.rs
  - src/bin/usbeehived.rs
  - src/dbus/state.rs
  - src/dbus/emit.rs
  - src/dbus/mod.rs
  - src/dbus/v6.rs
  - systemd/usbeehived.service
  - scripts/dbus-smoke.sh
  - tests/typec_pd_scenarios.rs
  - tests/live_events.rs
  - tests/golden.rs
  - tests/golden/one_port_own_pd_node.tree.txt
  - tests/golden/one_port_own_pd_node.list.txt
  - tests/golden/one_port_own_pd_node.json
  - tests/golden/one_port_own_pd_node.model.json
  - README.md
  - AGENTS.md
  - CHANGELOG.md
autonomous: true
requirements: [QUICK-261223-lim]

must_haves:
  truths:
    - "A laptop with one USB-C port whose kernel publishes only the port's own PD node shows no charger: a USB stick without PD reads as a connected device, and the empty port lists no charger profiles"
    - "When `org.usbeehive.Devices` appears on the bus, `Generation` is already 1 and both `ListDevices` return the full snapshot; a device plugged between that snapshot and the opening of the udev monitor is still signaled"
    - "A second `usbeehived` exits with an error that names the owner conflict, and the first one keeps serving"
    - "`usbeehived` exits non-zero when its hot-plug thread fails or panics, and 0 only after SIGINT or SIGTERM"
    - "`--install-service` writes an `ExecStart=` that systemd reads as the one intended binary, or refuses the path before writing anything; re-running it prints steps that replace the running daemon"
    - "The cable report, the CLI and the PDO list print the same watts for the same milliwatts, and none of them turns a non-zero request into 0W"
    - "The introspection XML, member names, signatures, keys and tokens of Devices5 and Devices6 are unchanged"
  artifacts:
    - path: src/topology.rs
      provides: "`pd_for_typec` with two pairing rules (partner link, `parent_port_number`)"
    - path: src/power.rs
      provides: "public `watts_label`, used by the CLI, the report and `PowerDataObject::power_label`"
      contains: "pub fn watts_label"
    - path: src/bin/usbeehived.rs
      provides: "primed state before the bus name, exclusive name request, failing exit status, quoted `ExecStart=`, install and upgrade steps"
      contains: "allow_name_replacements(false)"
    - path: src/dbus/state.rs
      provides: "`State::set_fault_notes`: the receiver every refresh drains first"
      contains: "pub fn set_fault_notes"
    - path: tests/golden/one_port_own_pd_node.list.txt
      provides: "golden of the one-port laptop with its own PD node"
    - path: scripts/dbus-smoke.sh
      provides: "checks for `Generation` at name-appeared and for the second instance"
  key_links:
    - from: src/bin/usbeehived.rs
      to: src/dbus/state.rs
      via: "`State::refresh` runs once before `connection::Builder`, and `set_fault_notes` hands over the watcher's receiver"
      pattern: "set_fault_notes"
    - from: src/report.rs
      to: src/power.rs
      via: "both power rows format through `watts_label`"
      pattern: "watts_label"
    - from: src/output.rs
      to: src/power.rs
      via: "the CLI power lines import `watts_label` instead of defining it"
      pattern: "watts_label"
---

<objective>
Fix the 15 verified review findings in the daemon, the service installer, the cable report and the D-Bus docs, each at its root cause.

Purpose: clients get a full device list the moment the daemon appears, a laptop's own PD node no longer shows up as a charger, and the daemon fails visibly instead of silently.
Output: the source fixes, tests for the two Major findings seen failing first, one new golden scenario, two new smoke checks, and CHANGELOG entries.

Findings and where they are fixed:

| # | Severity | Finding | Task |
|---|---|---|---|
| 1 | Major | Single-port fallback pairs a port with its own PD node and presents it as the charger | 1 |
| 2 | Major | The daemon takes its bus name before the first enumeration | 2 |
| 3 | Minor | The cable report truncates watts and disagrees with the CLI | 1 |
| 4 | Minor | A second usbeehived silently takes the bus name | 2 |
| 5 | Minor | Daemon exits 0 when the hot-plug thread fails or panics | 2 |
| 6 | Minor | --install-service writes an unquoted, unescaped ExecStart | 3 |
| 7 | Minor | Re-running --install-service prints steps that leave the old daemon running | 3 |
| 8 | Nit | UsbDevice::power_label prints milliamps as watts | 1 |
| 9 | Nit | 0x2D01 and 0x1022 are not vendor IDs of Google and AMD | 1 |
| 10 | Nit | Module docs describe the old multi-crate layout | 3 |
| 11 | Nit | watch.rs unsafe blocks have no SAFETY comments | 3 |
| 12 | Nit | Module docs promise a logging switch that does not exist | 3 |
| 13 | Nit | D-Bus Refresh ignores queued partner notes | 2 |
| 14 | Nit | Daemon log prints device strings without escaping | 2 |
| 15 | Nit | Section lists in the D-Bus docs are stale | 3 |

Skipped: none. No finding needs a D-Bus interface change, an owner's decision, hardware or a deploy.

One fix differs from the review's suggestion (finding 6). The review asked to escape `"` and `\` with a backslash. Checked with `systemd-analyze --user verify` on systemd 259: an executable path that contains `"`, `'` or `\` is rejected even when correctly escaped ("Executable path contains special characters"), so the unit would never start. Such a path is refused with a clear message instead. Double quotes plus `%%` work, and a single `$` must stay single, as the review says.

Ownership inside the batch: no sibling item reports any of these 15 defects. Nearby work that stays with its owner: 261223-lil changes `PowerDataObject::voltage_label` and other parts of `src/output.rs`; 261223-lin changes how contracts and power roles are inferred; 261223-lik restructures `AGENTS.md`; 261223-lip moves golden fixtures into `tests/fixture_builder.rs`. Items run one after another, so find code by name: line numbers will have moved.
</objective>

<context>
@AGENTS.md
@src/bin/usbeehived.rs
@src/dbus/state.rs
@src/topology.rs
@src/report.rs
@scripts/dbus-smoke.sh

Constraints for every task:

- Check each finding against the current code first. If an earlier item already fixed it, skip it and give the reason in the summary.
- Devices5 is frozen: do not edit `tests/dbus_interface.rs`, `DEVICES5_PROPERTY_KEYS`, or a doc comment on an interface member of `src/dbus/v5.rs` or `src/dbus/v6.rs` (those comments are part of the introspection XML). The `charger_max` property and the Devices5 diagnostic texts keep their current wording.
- Never start, stop, restart or reinstall the `usbeehived` user service, and never run `usbeehived` on the real session bus. `scripts/dbus-smoke.sh` uses a private bus and is the only way to run it here.
- No version bump, tag, release or push. No change to `Cargo.toml` or `Cargo.lock`.
- `heavy` in the commands below is a local wrapper that queues builds until the machine has room. Use a 10-minute timeout. Without the wrapper, run the command bare.
- Path-scoped conventional commits (`git commit -- <paths>`), at least one per task. Untracked files already in the repo root and `.planning/` stay untracked.
- CHANGELOG entries go under `## [Unreleased]`, in the style of the entry already there: bold lead sentence, then what changed for the user.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Pair PD nodes only by link, and print exact power figures (findings 1, 3, 8, 9)</name>
  <files>src/topology.rs, src/power.rs, src/output.rs, src/report.rs, src/usb.rs, src/vendor.rs, tests/typec_pd_scenarios.rs, tests/golden.rs, tests/golden/one_port_own_pd_node.*, CHANGELOG.md</files>
  <behavior>
    - One Type-C port in the `source` role, PD node `pd0` (5 V 3 A) without a parent attribute and without a partner link, USB stick partner without PD: the summary has no `power_delivery`, its status is not `Charging`, its power role is not `Sink`, and it has no `charger_max` property
    - The same tree with nothing plugged in: no `power_delivery`, subtitle `Nothing connected`
    - `watts_label`: 500 -> `0.5W`, 2_500 -> `2.5W`, 7_500 -> `7.5W`, 15_000 -> `15W`, 65_000 -> `65W`
    - `PowerDataObject::power_label` with 7_500 mW -> `7.5W`; 60_000 mW stays `60W`
    - The report of a sink port that requests 5 V at 0.5 A has `Requested power | 2.5W`; a 7_500 mW charger has `Charger maximum | 7.5W`
    - `UsbDevice::power_label` with 1500 mA -> `1.5 A`; 100 mA stays `100 mA`
    - `vendor::lookup(0x2D01)` and `lookup(0x1022)` return the hex fallback; 0x18D1 stays Google and 0x0438 stays AMD
  </behavior>
  <action>
Finding 1, test first. In `tests/typec_pd_scenarios.rs` add `a_ports_own_pd_node_is_not_its_partners_charger` covering the first two behavior lines. Build the port with `write_typec_port` (data_role `[host] device`, power_role `[source] sink`, port_type `dual`), the node with `write_pd_port(root, "pd0", -1, ...)`, the partner with `write_typec_partner` and no identity, and join the stick with `link_partner_usb` plus a `UsbDeviceFixture`. Do not call `link_partner_pd`: that link is what marks a partner's node. Run the test and see it fail, then fix.

Fix: in `Topology::pd_for_typec` delete the third `or_else` (one PD node plus one port). Rewrite the doc comment to the two remaining rules, and say why there is no fallback: UCSI kernels also register a node for the port's own capabilities, and the kernel always links a partner's node. In the unit test `pd_for_typec_keeps_the_pairing_precedence`, the third case now expects `None`.

Add the golden scenario `one_port_own_pd_node` (USB stick plugged in) to `tests/golden.rs`: a `#[test]` with a doc comment naming the real-world case, and its name in `SCENARIOS`. Reuse the existing `root_hub` and `fixed` helpers. Generate it with `USBEEHIVE_UPDATE_GOLDEN=1`, then read every changed golden line. No existing golden may change because of the pairing fix.

Finding 3: move `watts_label` and its unit test from `src/output.rs` to `src/power.rs` as a documented `pub fn`, because the binary and the library both need it. Import it in `src/output.rs`. Use it in `PowerDataObject::power_label` and for the `Charger maximum` and `Requested power` rows in `src/report.rs`. `negotiated_power_mw` returns an `i64`, so convert with `u32::try_from` and saturate. Leave the `Cable max power` row alone: that value is already whole watts. Extend the report unit tests with the requested-power and 7_500 mW cases. `sources_for` publishes `power.requested_mw` only for a sink whose reading is trusted, so give the test summary `PowerRole::Sink`, a non-zero `power_in_mw`, an online `TypeCPowerSupply` and a `power_operation_mode` of `usb_power_delivery`. Any existing golden line that changes here must be a watts value going from rounded to one decimal.

Finding 8: `UsbDevice::power_label` prints amps with the unit `A`. Fix its doc comment and the pinned test value.

Finding 9: drop the two wrong IDs from the table in `src/vendor.rs`. 0x2D01 is an Android accessory product ID under vendor 0x18D1, and usb.ids lists 0x1022 as Shinko Shoji (AMD's PCI ID is the same number). Replace the wrong assertion in `known_vendors` with the last behavior line.

CHANGELOG: under `### Fixed`, one entry for the false charger, one for the watts in the report and the PDO list, one for `UsbDevice::power_label` and the two vendor IDs. Name the new `power::watts_label` in the watts entry.

Commit the pairing fix with its tests and golden first (`fix(topology): ...`), then the figures (`fix(power): ...`).
  </action>
  <verify>
    <automated>heavy cargo test --lib --bins --test typec_pd_scenarios --test golden</automated>
  </verify>
  <acceptance_criteria>
    - The new integration test was seen failing before the `pd_for_typec` change; the summary quotes the failure
    - `grep -c "pub fn watts_label" src/power.rs` >= 1 [HEAD=0 EXPECT>=1 @b567aae]
    - `grep -c "fn watts_label(" src/output.rs` is 0 [HEAD=1 EXPECT==0 @b567aae]
    - `grep -c "watts_label" src/report.rs` >= 2 [HEAD=0 EXPECT>=2 @b567aae]
    - `git diff --stat b567aae..HEAD -- tests/dbus_interface.rs` prints nothing after the commits
  </acceptance_criteria>
  <done>A PD node reaches a port only through the partner's link or `parent_port_number`; report, CLI and PDO list share one watts rule; amps are labeled as amps; the two wrong vendor IDs are gone; every golden change is explained in the commit.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Make daemon startup, name ownership, exit status and Refresh correct (findings 2, 4, 5, 13, 14)</name>
  <files>src/bin/usbeehived.rs, src/dbus/state.rs, src/dbus/emit.rs, src/dbus/mod.rs, src/watch.rs, tests/live_events.rs, scripts/dbus-smoke.sh, AGENTS.md, CHANGELOG.md</files>
  <behavior>
    - The state the daemon serves has `generation == 1` and holds the fixture's devices before any connection exists
    - A device added to the tree after that first refresh is announced by the loop's first pass: its plan contains `DeviceAdded` and a `DevicesChanged` of kind `added`
    - The loop's first pass over an unchanged tree plans no signal
    - The worker result maps to: clean end -> `Ok`; loop or interface error -> `Err` with that text; closed channel (panic) -> `Err` that says the hot-plug thread panicked
    - `zbus::Error::NameTaken` maps to a message that contains the bus name and `systemctl --user stop usbeehived`; other errors keep their own text
    - Partner notes waiting in the channel are applied by a refresh that nobody preceded with `note_faults`: a dock replugged inside one window raises no `fault`
    - Smoke: the first `Generation` read after the name appears is at least 1; a second daemon on the same bus exits non-zero by itself and the first still answers
  </behavior>
  <action>
Smoke checks first, so that both are seen failing on the unfixed daemon. In `scripts/dbus-smoke.sh` replace the polling of steps 1 and 3: after starting the daemon, run `gdbus wait --session` with a 10 s timeout for the name, then read the Devices6 `Generation` property as the very first call, once, and fail when it is below 1. Introspect after that. Add a step that runs the same binary a second time under `timeout 5`, capturing stderr. It must exit with a status other than 0 and 124, and its output must contain "already owns". Then read `Generation` once more to prove that the first daemon still owns the name. Update the header comment of the script and the smoke-test paragraph in `AGENTS.md` (only that sentence). On the unfixed daemon the second-instance check always fails; the `Generation` check is a race that failed in about half of the measured starts, so run the unfixed script up to 5 times until it fails once.

Finding 2: add two small functions in `src/bin/usbeehived.rs`. `primed_state` takes the `DeviceManager`, builds the `State` and refreshes it once. `run_daemon` calls it before it builds the connection, so the name appears only with `Generation` 1. `refresh_and_plan` takes `&mut State` and the `Origin`, and holds what the loop closure does today: refresh, compute the wake, plan Devices5 then Devices6 signals. Delete the special case that returned no signals for the loop's initial pass. That pass now diffs against the primed snapshot, so it reports only what changed before the udev monitor opened, and spec 8.2 still holds because the priming refresh emits nothing. Say so in the comment and in the module docs. Do not reorder without removing the special case: a device plugged in that gap would be lost. Keep the `generation == 0` guards in the two `Refresh` methods for library users who serve an unprimed `State`. For the unit tests, reuse the fixture builder by declaring it at the top level of the file as a `#[cfg(test)]` module with `#[path = "../../tests/fixture_builder.rs"]` (inside `mod tests` the relative path would resolve through a directory that does not exist).

Finding 4: on the connection builder set `allow_name_replacements(false)` and `replace_existing_names(false)`; zbus keeps its do-not-queue default. Map `NameTaken` in a small function to "another usbeehived already owns org.usbeehive.Devices (stop it with: systemctl --user stop usbeehived)". Known and accepted: while a hand-started daemon runs, the service fails and retries every 2 s until that one stops.

Finding 5: the quit channel carries `Result<(), String>`. The worker sends the interface error or the loop error as text, and `Ok(())` when `run_loop_with` returns cleanly, which only a signal causes. A testable function maps the `recv` result as in the behavior list, and `run_daemon` returns its error. `main` already prints errors, so drop the duplicate log lines in the worker. Print "shutting down" only on the clean path. Do not change the unit's `Restart=` settings.

Finding 13: give `State` a private optional `std::sync::mpsc::Receiver<FaultNote>` and a documented setter `set_fault_notes`, leaving `State::new` as it is. Drain it at the start of `refresh_resumed`, so the hot-plug loop, its timer and both `Refresh` methods all apply pending notes first. The daemon hands its receiver over right after priming; drop the `note_faults` call from the loop. Keep `note_faults` public, since tests and library users call it. Update the docs that describe the old path: the fault-hint bullet in `src/dbus/mod.rs`, the channel comment in the daemon, and the comment on `forward_notes` in `src/watch.rs` (any refresher now drains the channel; a blocking send could still stall the loop). Add the test to `tests/live_events.rs` next to `dock_replugged_inside_one_window_raises_no_fault`, with the same tree but the notes sent through a channel.

Finding 14: in `send` in `src/dbus/emit.rs`, wrap the headline and the two verdict summaries in `crate::text::escape_controls`, in the log lines only. The signal arguments stay raw.

CHANGELOG: under `### Fixed`, entries for the empty list at startup, the second instance, the exit status, and one for the `Refresh` notes and the escaped log.

Commit as `fix(daemon): ...`; splitting it into one commit per finding is fine.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --no-default-features --features dbus --lib --bin usbeehived --test live_events --test dbus_v6_interface --test dbus_interface && scripts/dbus-smoke.sh'</automated>
  </verify>
  <acceptance_criteria>
    - The summary quotes the unfixed daemon failing the `Generation` check and the second-instance check
    - `grep -c "allow_name_replacements(false)" src/bin/usbeehived.rs` is 1 [HEAD=0 EXPECT==1 @b567aae]
    - `grep -c "RefreshReason::Initial" src/bin/usbeehived.rs` is 0 [HEAD=1 EXPECT==0 @b567aae]
    - `grep -c "escape_controls(" src/dbus/emit.rs` >= 3 [HEAD=0 EXPECT>=3 @b567aae]
    - `grep -c "set_fault_notes" src/bin/usbeehived.rs` >= 1 [HEAD=0 EXPECT>=1 @b567aae]
    - `tests/dbus_interface.rs` passes unmodified, so the Devices5 introspection is unchanged
  </acceptance_criteria>
  <done>The bus name appears together with a complete snapshot and nothing plugged during startup is lost; the name is exclusive; failures end the process with a non-zero status; every refresher applies pending notes; the log cannot carry terminal escapes from a device.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Write a safe unit file, print the right upgrade steps, and correct the docs (findings 6, 7, 10, 11, 12, 15)</name>
  <files>src/bin/usbeehived.rs, systemd/usbeehived.service, README.md, CHANGELOG.md, src/watch.rs, src/usb.rs, src/typec.rs, src/thunderbolt.rs, src/dbus/mod.rs, src/dbus/v6.rs</files>
  <behavior>
    - `/opt/usbeehived/usbeehived` renders as `ExecStart="/opt/usbeehived/usbeehived"`
    - `/home/u/My Apps/usbeehived` renders as one quoted path
    - `/opt/100%h/usbeehived` renders with `%%h`; a `$` in the path stays single
    - A path with a newline or other control character, `"`, `'`, `\` or invalid UTF-8 is an error that names the path, and no file is written
    - The steps after a first install contain `enable --now`; the steps after an update contain `reenable` and `restart` and no `enable --now`
  </behavior>
  <action>
Finding 6: `render_unit` returns a `Result`. A helper builds the `ExecStart=` value: double quotes around the path, `%` doubled, `$` left alone (systemd does no variable substitution in the executable path, and a doubled one names another file). It refuses the characters in the behavior list, because systemd rejects an executable path that holds quotes or a backslash even when escaped, and a control character can end the line. The message tells the user to move the binary to another directory. `install_service` renders before it creates a directory or writes a file. Update `render_unit_substitutes_exec_start`, which pins the unquoted form, and add tests for the behavior lines. `render_unit_matches_reference_unit` skips `ExecStart=` and must keep passing.

Finding 7: put the printed steps in a function of `existed`. After an update, print `systemctl --user reenable usbeehived.service` and `systemctl --user restart usbeehived.service`, then the same status and journal lines. After a first install, the output stays as it is. Add the restart to the upgrade note in the header of `systemd/usbeehived.service`, to the login-start entry already under `[Unreleased]` in the CHANGELOG, and add one sentence on upgrading below the install commands in the README.

Finding 10: in the module docs of `src/watch.rs`, `src/usb.rs`, `src/typec.rs` and `src/thunderbolt.rs`, replace the name of the former sysfs crate with the `sysfs` module (feature `sysfs`), as plain code text. An intra-doc link would break `cargo doc` without the feature. In `src/watch.rs` also say "module" where it calls itself a crate.

Finding 11: give each of the six unsafe blocks in `src/watch.rs` (the two polls, the write in `on_signal`, `pipe2`, the two `signal` calls, the read that drains the pipe) one SAFETY comment that states why that call is sound: valid pointers and lengths, descriptor ownership, and for `on_signal` that `write` is async-signal-safe and only atomics are touched. Follow the style in `src/resume.rs`.

Finding 12: in the module docs of `src/bin/usbeehived.rs`, replace the line about the logging variable with: connect and disconnect events are always logged to stderr.

Finding 15: in the table in `src/dbus/mod.rs`, add `display` and `sources` to the section builders, in the order of `SECTION_BUILDERS`. In `src/dbus/v6.rs`, cut the phase history from the doc comment of the `FEATURES` constant and keep what the list means. It is a constant, not an interface member, so the introspection does not change.

CHANGELOG: one `### Fixed` entry for `--install-service` (quoting, refused paths, upgrade steps). The doc fixes need none.

Commit the installer as `fix(install): ...` and the comments as `docs: ...`.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --no-default-features --features dbus --lib --bin usbeehived && cargo fmt --all --check && cargo clippy --all-targets --all-features -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features'</automated>
  </verify>
  <acceptance_criteria>
    - `cat src/watch.rs src/usb.rs src/typec.rs src/thunderbolt.rs | grep -c "usbeehive-sysfs"` is 0 [HEAD=4 EXPECT==0 @b567aae]
    - `grep -c "SAFETY:" src/watch.rs` >= 6 [HEAD=0 EXPECT>=6 @b567aae]
    - `grep -c "RUST_LOG" src/bin/usbeehived.rs` is 0 [HEAD=1 EXPECT==0 @b567aae]
    - `grep -c "later phases\|Phases 4" src/dbus/v6.rs` is 0 [HEAD=1 EXPECT==0 @b567aae]
    - `grep -c "systemctl --user restart usbeehived" systemd/usbeehived.service` >= 1 [HEAD=0 EXPECT>=1 @b567aae]
    - `grep -c "systemctl --user restart usbeehived" README.md` >= 1 [HEAD=0 EXPECT>=1 @b567aae]
    - `systemd-analyze --user verify systemd/usbeehived.service` prints no line that names usbeehived, except a missing binary at the example path
  </acceptance_criteria>
  <done>A binary path with spaces or percent signs installs a working unit, an unusable path is refused before anything is written, the upgrade steps replace the running daemon, and the docs and comments match the code.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| USB device -> daemon log | Descriptor strings are written by the device maker and reach a terminal or the journal |
| Binary path -> systemd unit | A file path becomes a command line that systemd parses |
| Session bus -> daemon | Any process of the same user can request the bus name or call `Refresh` |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-lim-01 | Tampering | `emit::send` log lines | medium | mitigate | `escape_controls` on the headline and both summaries; wire values stay raw for clients |
| T-lim-02 | Elevation of Privilege | `ExecStart=` in `render_unit` | medium | mitigate | Quote the path, double `%`, refuse quotes, backslashes, control characters and invalid UTF-8 before writing |
| T-lim-03 | Denial of Service | Bus name `org.usbeehive.Devices` | medium | mitigate | Request the name without replacement in either direction; the losing process exits with an error |
| T-lim-04 | Spoofing | A same-user process that takes the name first | low | accept | The session bus has no boundary between processes of one user |
| T-lim-05 | Denial of Service | Fault note channel | low | accept | Bounded to `MAX_PENDING_NOTES`; the watcher drops notes instead of blocking |

No package is installed or updated by this plan.
</threat_model>

<verification>
- The three task commands pass. The full release gate runs once after all items of the batch, not here.
- `git diff b567aae -- tests/dbus_interface.rs` shows no change made by this item.
- The running user service was not touched.
- `git status --short` shows only the untracked files that were there before.
</verification>

<success_criteria>
- All 15 findings are fixed, or skipped with a reason in the summary because an earlier item had already fixed them.
- Both Major findings have a test that was seen failing on the unfixed code.
- Every changed golden line is explained: the new scenario, and watts that gained a decimal.
- The Devices5 and Devices6 introspection is unchanged.
</success_criteria>

<output>
Create `.planning/quick/261223-lim-fix-the-15-verified-review-findings-in-src-daemon-install-re/261223-lim-SUMMARY.md` when done
</output>
