---
phase: quick-261223-lip
plan: 01
type: execute
wave: 1
depends_on: ["261223-lik", "261223-lil", "261223-lim", "261223-lin", "261223-lio"]
files_modified:
  - tests/fixture_builder.rs
  - tests/golden.rs
  - tests/dbus_v6_interface.rs
  - tests/live_events.rs
  - tests/usb_enumeration.rs
  - tests/battery_scenarios.rs
autonomous: true
requirements: [QUICK-261223-lip]

must_haves:
  truths:
    - "The `usb_behind_hub` golden and the Devices6 adapter-behind-hub tests build their sysfs tree with the same function, so a correction to that tree reaches both"
    - "Each shared root hub, hub interface, LAN BOS blob and fixed PDO has one definition outside the frozen Devices5 test file"
    - "The Devices6 EPR charger tree with a UCSI supply and the battery-test EPR tree without one have different names"
    - "Every golden file and every test expectation is unchanged"
  artifacts:
    - path: tests/fixture_builder.rs
      provides: "`HUB_IFACE`, `BOS_LAN_SUPERSPEED`, `BOS_LAN_SS_FLOOR`, `root_hub`, `write_adapter_behind_usb2_hub` and `fixed_pdo`"
      contains: "pub fn write_adapter_behind_usb2_hub"
    - path: tests/dbus_v6_interface.rs
      provides: "the EPR charger tree with a UCSI supply under its own name"
      contains: "fn write_epr_charger_with_ucsi"
  key_links:
    - from: tests/golden.rs
      to: tests/fixture_builder.rs
      via: "the glob import resolves `write_adapter_behind_usb2_hub`; no local copy shadows it"
      pattern: "write_adapter_behind_usb2_hub\\(root\\.path\\(\\), BOS_LAN_SUPERSPEED, true\\)"
    - from: tests/dbus_v6_interface.rs
      to: tests/fixture_builder.rs
      via: "the same glob import; every call passes the BOS blob and the peered flag"
      pattern: "BOS_LAN_SUPERSPEED, true\\)"
---

<objective>
Fix the one verified review finding in the test fixtures: "Integration tests copy whole fixture trees that belong in fixture_builder.rs" (Minor).

Purpose: a fixture correction made in one copy today leaves the Devices6 test and the golden for the same case testing different trees.
Output: the shared pieces live once in `tests/fixture_builder.rs`, about 160 duplicated lines are gone, and no test expectation changes.

The copies were compared at b567aae. They are identical apart from doc comments, names and the two parameters noted below:

| Item | Copies today | After |
|---|---|---|
| `HUB_IFACE`, `root_hub` | golden, dbus_v6_interface, live_events | shared |
| `write_adapter_behind_usb2_hub` | golden (parameters `adapter_bos`, `root_port_peered`), dbus_v6_interface (fixed to the SuperSpeed blob, peered) | shared, in the golden form |
| `BOS_LAN_SUPERSPEED` | golden, dbus_v6_interface, usb_enumeration, dbus_interface | shared; dbus_interface keeps its copy |
| `BOS_LAN_SS_FLOOR` | golden, dbus_v6_interface | shared |
| `fixed_pdo` (named `fixed` in golden) | golden, dbus_v6_interface, battery_scenarios | shared |

Two of these go slightly past the review's list: `BOS_LAN_SS_FLOOR` and the `BOS_LAN_SUPERSPEED` copy in `tests/usb_enumeration.rs`. They are the same defect, and the shared adapter tree takes these blobs as its argument.

Kept on purpose:

- `tests/dbus_interface.rs` is frozen. Its private `BOS_LAN_SUPERSPEED` stays. A local item wins over the glob import, so the file still compiles unedited.
- The two EPR charger trees differ on purpose and stay separate. Only the one with the UCSI supply is renamed.
- The `fixed` closures in `lenovo_ucsi_65w_pps_charger` and in `tests/typec_pd_scenarios.rs` write a power of 0 mW, unlike the shared helper. They stay.

Skipped: none. The finding needs no owner decision, hardware, deploy or D-Bus change.

Ownership inside the batch: no sibling item reports this defect. This item runs last because every other item adds or edits tests in these files, and the new scenarios use the helpers that move here.
</objective>

<context>
@AGENTS.md
@tests/fixture_builder.rs

Constraints for both tasks:

- Line numbers will have moved, so find code by name. First list the definitions again with the count command from each task. If an earlier item added another copy, or changed one copy, compare the bodies before deleting. Another identical copy is removed too. If bodies differ, keep the corrected version, and say so in the summary.
- **A forgotten copy compiles without a warning.** Each test file imports the builder with `use fixture_builder::*`, and a local item silently shadows a glob import. The build cannot prove that the copies are gone; the count commands do.
- This is a move, not a behavior change. No golden file, assertion or expected value changes, and `USBEEHIVE_UPDATE_GOLDEN` is not used. If a golden test fails, the moved tree differs from the original: fix the tree.
- Never edit `tests/dbus_interface.rs`.
- `heavy` is a local wrapper that queues builds until the machine has room. Use a 10-minute timeout, or run it in the background when the machine is busy. Without the wrapper, run the command bare.
- Note the current commit and the number of passing tests per suite before starting. Both tasks compare against them.
- One conventional commit per task, path-scoped (`git commit -- <paths>`). Untracked files in the repo root and `.planning/` stay untracked. No CHANGELOG entry: nothing changes for a user.
</context>

<tasks>

<task type="auto">
  <name>Task 1: Share the USB hub and adapter fixtures</name>
  <files>tests/fixture_builder.rs, tests/golden.rs, tests/dbus_v6_interface.rs, tests/live_events.rs, tests/usb_enumeration.rs</files>
  <action>
Move `HUB_IFACE`, `root_hub`, `BOS_LAN_SUPERSPEED`, `BOS_LAN_SS_FLOOR` and `write_adapter_behind_usb2_hub` from `tests/golden.rs` into `tests/fixture_builder.rs` and make them `pub`. Put them after `link_port_peer`, next to the other USB helpers. Keep their bodies and the golden signature of the adapter tree (`r`, `adapter_bos`, `root_port_peered`).

Doc comments: keep the golden ones, with one exception. For `BOS_LAN_SUPERSPEED` use the fuller text from `tests/usb_enumeration.rs` (real capture, SuperSpeed advertised, full function already at High Speed), and add that the frozen `tests/dbus_interface.rs` keeps its own copy. Add one sentence to the module docs of the builder: fixtures that more than one test file needs live here, not as copies.

Delete the copies in `tests/golden.rs`, `tests/dbus_v6_interface.rs`, `tests/live_events.rs` and `tests/usb_enumeration.rs`. The scenario tests in `tests/golden.rs` and its other blobs, such as `BOS_HUB_SS_CONTAINER`, stay where they are.

In `tests/dbus_v6_interface.rs`, pass `BOS_LAN_SUPERSPEED, true` at every call of the adapter tree. Do not add a local wrapper with the old signature: under the same name it would shadow the shared function. Reword the section comment above the deleted code. It now introduces only `write_nic_behind_usb2_hub`, which builds on the same tree as the `usb_behind_hub` golden.

Commit as `test: share the USB hub and adapter fixtures`.
  </action>
  <verify>
    <automated>heavy cargo test --features dbus --test golden --test dbus_v6_interface --test live_events --test usb_enumeration --test dbus_interface && test "$(grep -hoE '^(pub )?(const (HUB_IFACE|BOS_LAN_SUPERSPEED|BOS_LAN_SS_FLOOR)|fn (root_hub|write_adapter_behind_usb2_hub))\b' tests/*.rs | wc -l)" -eq 5 # [HEAD=13 EXPECT==5 @b567aae]</automated>
  </verify>
  <acceptance_criteria>
    - `grep -cE '^pub (const (HUB_IFACE|BOS_LAN_SUPERSPEED|BOS_LAN_SS_FLOOR)|fn (root_hub|write_adapter_behind_usb2_hub))\b' tests/fixture_builder.rs` is 5 [HEAD=0 EXPECT==5 @b567aae]
    - Each suite passes with the same number of tests as before the task
    - `git diff --stat <starting commit>..HEAD -- tests/golden tests/dbus_interface.rs` prints nothing
  </acceptance_criteria>
  <done>The golden and the Devices6 tests build the adapter-behind-hub tree with one shared function, each moved item is defined once outside the frozen file, and all five suites pass with unchanged goldens.</done>
</task>

<task type="auto">
  <name>Task 2: Share the fixed PDO helper and rename the EPR tree with the UCSI supply</name>
  <files>tests/fixture_builder.rs, tests/golden.rs, tests/dbus_v6_interface.rs, tests/battery_scenarios.rs</files>
  <action>
Add `pub fn fixed_pdo(voltage_mv: u32, current_ma: u32) -> PdoFixture` to `tests/fixture_builder.rs`, directly after `PdoFixture`, with the body all three copies share. Its doc comment says that it is a fixed-supply PDO whose power is voltage times current. Delete the copies in `tests/dbus_v6_interface.rs` and `tests/battery_scenarios.rs`, and `fixed` in `tests/golden.rs`. Rename the golden callers to `fixed_pdo`, including those in scenarios that earlier items added. Leave the two `fixed` closures named in the objective alone.

In `tests/dbus_v6_interface.rs`, rename `write_epr_charger_epr_cable` to `write_epr_charger_with_ucsi` at its definition and at every use. In the fixture table of `every_labeled_fact_is_labeled_exactly_when_published`, change the label string to `epr_charger_with_ucsi` as well; it only names the temp directory and the failure message. In the function's doc comment, add that `tests/battery_scenarios.rs` has the same charger without a UCSI supply, where no PDO is active. The function of the old name in `tests/battery_scenarios.rs` keeps its name.

Format with `cargo fmt --all`. Commit as `test: share fixed_pdo and name the UCSI EPR fixture`.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --features dbus --test golden --test dbus_v6_interface --test battery_scenarios && cargo fmt --all --check && cargo clippy --all-targets --all-features -- -D warnings' && test "$(grep -hoE '^(pub )?fn (fixed_pdo|fixed)\b' tests/*.rs | wc -l)" -eq 1 # [HEAD=3 EXPECT==1 @b567aae]</automated>
  </verify>
  <acceptance_criteria>
    - `grep -c '^pub fn fixed_pdo' tests/fixture_builder.rs` is 1 [HEAD=0 EXPECT==1 @b567aae]
    - `grep -c 'write_epr_charger_with_ucsi' tests/dbus_v6_interface.rs` >= 6 [HEAD=0 EXPECT>=6 @b567aae]
    - `grep -c '^fn write_epr_charger_epr_cable' tests/battery_scenarios.rs` is still 1
    - Each suite passes with the same number of tests as before the task
    - `git diff --stat <starting commit>..HEAD -- tests/golden tests/dbus_interface.rs src` prints nothing
  </acceptance_criteria>
  <done>One `fixed_pdo` serves all three files, the two EPR trees have different names, formatting and clippy are clean, and all goldens are unchanged.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

None. The plan changes only test code that writes made-up attribute files into a temp directory. Nothing in it ships in the library, the CLI or the daemon.

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-lip-01 | Tampering | Test coverage lost in the move | low | mitigate | Test counts per suite and all golden files are compared with the starting commit |

No package is installed or updated by this plan.
</threat_model>

<verification>
- Both task commands pass. The full release gate runs once after all items of the batch, not here.
- `git diff --stat <starting commit>..HEAD` lists only the six files in `files_modified`, with more lines removed than added.
- `git status --short` shows only the untracked files that were there before.
</verification>

<success_criteria>
- The finding is fixed: the shared fixtures exist once, and the frozen Devices5 test file is untouched.
- No golden file, assertion or test count changed.
</success_criteria>

<output>
Create `.planning/quick/261223-lip-fix-the-1-verified-review-finding-in-tests-fixture-setup-rev/261223-lip-SUMMARY.md` when done
</output>
