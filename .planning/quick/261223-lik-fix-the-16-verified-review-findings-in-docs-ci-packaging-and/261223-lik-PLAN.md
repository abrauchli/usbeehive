---
phase: quick-261223-lik
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - .github/workflows/ci.yml
  - .github/workflows/release.yml
  - .planning/specs/DBUS-V6-DESIGN-SPEC.md
  - AGENTS.md
  - CHANGELOG.md
  - Cargo.toml
  - README.md
  - examples/cable_info.rs
  - examples/dbus_client.rs
  - examples/snapshot_diff.rs
  - scripts/gate.sh
  - src/battery.rs
  - src/datalink.rs
  - src/dbus/v6.rs
  - src/diagnostic.rs
  - src/fault.rs
  - src/summary/typec.rs
  - src/trust.rs
  - tests/dbus_v6_interface.rs
  - tests/golden.rs
  - tests/golden/hostile_strings.json
  - tests/golden/hostile_strings.json-raw.json
  - tests/golden/hostile_strings.list-raw.txt
  - tests/golden/hostile_strings.list.txt
  - tests/golden/hostile_strings.tree.txt
  - tests/golden/usb2_phone_over_usb2_cable.json
  - tests/golden/usb2_phone_over_usb2_cable.list.txt
  - tests/golden/usb2_phone_over_usb2_cable.model.json
  - tests/golden/usb2_phone_over_usb2_cable.tree.txt
autonomous: true
requirements: [QUICK-261223-lik]

must_haves:
  truths:
    - "A USB 2.0-only device (bcdUSB 2.00, no BOS) at 480 Mbps behind an e-marked USB 2.0 cable on a 10 Gbps port gets `data_link` code `device_limit` (severity info, culprit device), not `cable_limit`; its cable is still graded proven at 480 Mbps"
    - "The 480 Mbps device ceiling is never assumed for a link at 12 Mbps, for a device with the NO_BOS quirk, for a truncated BOS, or for bcdUSB 2.01 and later or unreadable without a BOS"
    - "A passive USB4 Gen 3 (40 Gbps) cable on a link with 40 Gb/s lanes is not reported as contradicting its e-marker, with or without a TBT3 mode VDO; an active Gen 3 cable still is"
    - "With two batteries, the aggregated charge behaviour comes from a battery whose status is the aggregated status, when one of them publishes it"
    - "Re-enumeration counts survive the partner's `usb_name` going empty and flipping to the companion half; a partner detach, a partner uevent note or an unrelated new `usb_name` still resets them"
    - "CI tests and lints the code behind `dbus`, `ethtool` and `drm`, and `scripts/gate.sh` runs the same feature sets as CI in one command"
    - "The published crate holds only sources, tests, examples, the systemd unit, README, CHANGELOG and license files; an untracked file in the repository root can never be packed"
    - "The release build job runs with a read-only token, and the action that gets the write token is pinned by commit SHA"
    - "The README names the system packages before its first `cargo install`, and describes `SnapshotJson` and `--watch` as they behave"
    - "No D-Bus name, member, signature, key or token changes; the Devices5 introspection XML and `tests/dbus_interface.rs` are byte-identical"
  artifacts:
    - path: src/datalink.rs
      provides: "`device_ceiling_mbps` (USB 2.0-only rule) used by `assess_port`; the passive Gen 3 rule in `assess_router`; unit tests for both"
      contains: "fn device_ceiling_mbps"
    - path: tests/golden/usb2_phone_over_usb2_cable.json
      provides: "Golden of the USB 2.0-only phone on a USB 2.0 charging cable"
      contains: "device_limit"
    - path: src/battery.rs
      provides: "`battery_state` picks the charge behaviour of the battery that sets the status"
    - path: src/fault.rs
      provides: "`observe_sessions` resets a session only for a non-empty `usb_name` outside `session.tops`"
    - path: scripts/gate.sh
      provides: "The pre-release gate as one executable script"
      contains: "cargo +1.89 build --locked --all-features"
    - path: Cargo.toml
      provides: "An `include` allowlist instead of the exclude list; a `dbus` feature comment naming Devices6"
      contains: "include = ["
    - path: .github/workflows/release.yml
      provides: "Read-only workflow token, write token on the release job only, SHA-pinned release action"
      contains: "3bb12739c298aeb8a4eeaf626c5b8d85266b0e65"
  key_links:
    - from: src/datalink.rs
      to: src/usb.rs
      via: "`device_ceiling_mbps` reads `UsbDevice::speed`, `version`, `bos` and `bos_suppressed_by_quirk`"
      pattern: "bos_suppressed_by_quirk"
    - from: src/trust.rs
      to: src/datalink.rs
      via: "`proven_speed` accepts `DataLinkCode::DeviceLimit`, so a cable at its rated speed stays proven when the verdict names the device"
      pattern: "DataLinkCode::DeviceLimit"
    - from: AGENTS.md
      to: scripts/gate.sh
      via: "The Release section points at the script instead of listing commands"
      pattern: "scripts/gate.sh"
    - from: src/dbus/v6.rs
      to: tests/dbus_v6_interface.rs
      via: "The `snapshot_json` doc comment is part of the pinned Devices6 introspection XML; both change in one commit"
      pattern: "Diagnostic"
---

<objective>
Fix 16 verified review findings: five correctness findings in the data-link, battery and fault code (one Major), and eleven in CI, packaging, the release workflow, AGENTS.md, README, the D-Bus docs and the examples.

Purpose: usbeehive must not blame a good cable, must not lose fault evidence while a dock misbehaves, and must not ship internal files or untested daemon code.
Output: fixed `datalink`, `battery` and `fault` modules with tests, one new golden scenario, `scripts/gate.sh`, matching CI, a crate allowlist, a least-privilege release workflow, and corrected docs.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@AGENTS.md
@.planning/STATE.md

Line numbers are from commit b567aae. Every finding was checked against that commit and still applies, so none is skipped.

## Findings and where they are fixed

| # | Severity | Finding | Task |
|---|---|---|---|
| 1 | Major | USB 2.0-only devices get a yellow `cable_limit` verdict that blames the cable (`src/datalink.rs:416`) | 1 |
| 2 | Minor | A passive 40 Gbps cable on an 80 Gbps link is reported as contradicting its e-marker (`src/datalink.rs:551`) | 1 |
| 3 | Minor | Aggregating two batteries can pair one battery's Discharging status with the other's charge behaviour (`src/battery.rs:391`) | 1 |
| 4 | Minor | Re-enumeration counts are lost when the partner's `usb_name` goes empty or flips to its other half (`src/fault.rs:511`) | 1 |
| 5 | Minor | CI never runs the D-Bus and ethtool tests, only compiles that code (`ci.yml:18`) | 2 |
| 6 | Minor | The pre-release gate is 12 hand-run commands with overlapping builds (`AGENTS.md:344`) | 2 |
| 7 | Minor | The published crate is 60% internal planning files, and untracked captures would be packed with it (`Cargo.toml:14`) | 2 |
| 8 | Minor | The release build job has a repo write token while it runs unpinned actions and third-party build scripts (`release.yml:9`) | 2 |
| 9 | Minor | AGENTS.md describes nearly every source file twice, and two lines are stale (`AGENTS.md:17`) | 2 |
| 10 | Nit | AGENTS.md says every verdict producer lives in its family's module, but six of eight are in `verdict.rs` (`AGENTS.md:266`) | 2 |
| 11 | Minor | The first install command fails on a stock distro: its libudev and pkg-config requirement is not stated there (`README.md:121`) | 3 |
| 12 | Minor | `SnapshotJson` is documented as the same shape as the CLI JSON, but it is not (`README.md:364`) | 3 |
| 13 | Nit | README says `--watch` reacts only to USB and Type-C events (`README.md:511`) | 3 |
| 14 | Nit | The `dbus` feature comment names only the deprecated interface (`Cargo.toml:59`) | 3 |
| 15 | Nit | The documented `cable_info` command decodes no cable fields (`examples/cable_info.rs:6`) | 3 |
| 16 | Nit | `snapshot_diff` promises changed devices but only compares port names (`examples/snapshot_diff.rs:1`) | 3 |

## Ownership against the sibling items

- The `Cargo.toml` comment of the `dbus` feature (finding 14) is fixed here. 261223-lil lists the same comment and only does the dependency snippets and the `lib.rs` / README feature tables.
- Low-Speed devices reading speed 0, one USB4 dock marking every port, the SuperSpeed half of a joined USB 3 dock and the double check in `SnapshotDiff::is_empty` belong to 261223-lio; the per-port USB4 fact in the Devices6 `typec` section belongs to 261223-lin. Do not touch them here.
- D-Bus `Refresh` ignoring queued partner notes and the missing SAFETY comments in `watch.rs` belong to 261223-lim. This plan changes only `observe_sessions` in `src/fault.rs`.
- This item runs first, so it depends on no sibling.

## Limits

- Devices5 is frozen: never edit `src/dbus/v5.rs` or `tests/dbus_interface.rs`. The Devices5 `SnapshotJson` doc comment stays as inaccurate as it is, since it is part of the pinned XML; the README describes it correctly instead.
- Do not restart, reinstall or stop a running `usbeehived`. No version bump, tag, push or release.
- Leave untracked files in the repository root and under `.planning/` untracked and undeleted.
- `heavy` is an optional job-queue wrapper on the development machine: run builds and tests as `heavy <command>` with a 10-minute timeout, and drop the prefix where it does not exist. On a busy machine the queue alone can take longer than that; run the command in the background then instead of starting it again. If a shell hook filters cargo's output, judge by exit status, not by a grep for "test result".
- US spelling, conventional commits, path-scoped commits (`git commit -- <paths>`), one commit per concern as each task names them.
- The full gate runs once after all items of the batch, not in this plan. `scripts/gate.sh` from task 2 is the command for it.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Stop blaming the wrong part in data-link, battery and fault verdicts</name>
  <files>src/datalink.rs, src/trust.rs, src/battery.rs, src/fault.rs, tests/golden.rs, tests/golden/usb2_phone_over_usb2_cable.{json,list.txt,model.json,tree.txt}, tests/golden/hostile_strings.{json,json-raw.json,list-raw.txt,list.txt,tree.txt}, .planning/specs/DBUS-V6-DESIGN-SPEC.md, CHANGELOG.md</files>
  <read_first>
    - `src/datalink.rs` 55-90 (`Ceilings`, `LinkPath`), 203-313 (`effective_cable_mbps`, `classify`), 359-450 (`host_ceiling_mbps`, `assess_port`), 452-575 (`assess_router`), 1576-1717 (test helpers `emarked`, `tb_on_port`, `root`, `tb_router`)
    - `src/usb.rs` 330-362 (`bos_suppressed_by_quirk`), `src/bos.rs` 580-673 (`BosDescriptors`)
    - `src/trust.rs` 383-405 (`proven_speed`) and its test at 868-908
    - `src/battery.rs` 347-400 and 596-607
    - `src/fault.rs` 40-60 (module docs), 284-331 (`Session`, `twins`), 485-527, 1079-1300 (test helpers `port0`, `at`, `at_port`, `obs`)
    - `tests/golden.rs` 85-172 (`SCENARIOS`), 2290-2340 (`xhci_root_hubs`, `usb_device_limit`)
  </read_first>
  <behavior>
    Data link, USB 2.0-only device (joined partner `1-1`, root hubs at 480 and 10000, passive e-marker USB 2.0 at 5 A unless noted):
    - 480 Mbps, version " 2.00", no BOS: `DeviceLimit`, `ceilings.device == Some(480)`. Today: `CableLimit`.
    - 480 Mbps, version " 2.10" with an untruncated BOS that holds only a USB 2.0 Extension: `DeviceLimit`, device 480. The same BOS with `truncated` set: device `None`.
    - 480 Mbps without a BOS and version " 2.01", " 2.10" or "", or version " 2.00" with `USB_QUIRK_NO_BOS`: device `None`, code unchanged (`CableLimit`).
    - 12 Mbps, version " 2.00", no BOS, no cable: `UnknownCable`, device `None`, never `Degraded`. The same with the USB 2.0 cable.
    - A BOS with a SuperSpeed capability keeps its own maximum (the existing tests stay green unchanged).
    Trust:
    - Link `DeviceLimit` with active 480 and cable 480: `Proven`, `proven_speed_mbps == Some(480)`. `DeviceLimit` with active 5000 and cable 10000: not proven.
    Data link, Thunderbolt (host 0-0 and router 0-1 both generation 4, lanes 2 x 40 Gb/s, router joined to `port0`):
    - Passive USB4 Gen 3 e-marker, without and with the TBT3 mode VDO `3 << 16`: `Fine`, `path.cable_may_exceed_emarker`, `ceilings.cable == Some(40_000)`. Today both are `CableContradictsActive`.
    - Active USB4 Gen 3 e-marker, without and with that VDO: `CableContradictsActive`.
    Battery:
    - BAT0 Not charging and `auto`, BAT1 Discharging and `force-discharge`: status Discharging, behaviour `ForceDischarge`. Today: `Auto`.
    - BAT0 Full and `inhibit-charge`, BAT1 Discharging without a behaviour: `InhibitCharge` (the fallback). `first_known_behaviour_and_type_win` stays green.
    Fault:
    - One counted re-enumeration, then `usb_name` "" with no devices, then the same name again: the port and device counts stay 1 throughout.
    - One counted re-enumeration under `1-1` (twin `2-1` seen), then `usb_name` `2-1` with only that half present, then `1-1` again: counts stay 1.
    - Then `usb_name` `3-1`, not in the session's tops: counts read 0.
    Golden `usb2_phone_over_usb2_cable`: a USB 2.0 phone through a USB 2.0, 5 A (100 W) e-marked cable on a 10 Gbps controller. `device_limit` in the JSON, no yellow data-link line in the text views, and the cable trust line still reads "proven, negotiated 480 Mbps" as it does today (it would drop to "clean" without the trust change).
  </behavior>
  <action>
    Write each group of tests first and see it fail on the current code, then fix, then commit tests, code and goldens together, so every commit is green (this repository's rule: a golden diff lands in the commit that causes it). Record the failing assertion of each group in the summary.

    Finding 1, `src/datalink.rs`: move the device ceiling out of `assess_port` into a private `device_ceiling_mbps(dev: &UsbDevice) -> Option<u32>` beside `host_ceiling_mbps`. It returns the BOS maximum when that is above 0, as now. Otherwise it returns `USB2_MBPS` only when all of these hold: `dev.speed` equals `USB2_MBPS`; `dev.bos_suppressed_by_quirk()` is false; and either the BOS is present, not `truncated` and has neither a SuperSpeed nor a SuperSpeedPlus capability, or there is no BOS and `dev.version` is below 2.01. Parse the version by trimming it and splitting at the dot into two BCD parts; an empty or unparsable version is unknown and gives `None`. Do not go through `f32`. Say in the doc comment why the rule needs a 480 Mbps link: a full-speed headset also reports bcdUSB 2.00, and a 480 ceiling on its 12 Mbps link would make rule 6 of `classify` call it degraded; and why it needs the version: a SuperSpeed-capable device on a high-speed link reports 2.10, also on kernels that publish no BOS. `classify` itself stays as it is: its tie rule already names the device before the cable. Update the `device` line in the `assess_port` docs, the doc of `Ceilings::device`, and the `device_max_mbps` row of the facts table in the Devices6 spec (line 1384) to add "480 for a USB 2.0-only device". This adds no key, code or token, so `SchemaVersion` stays.

    Same finding, `src/trust.rs`: `proven_speed` proves a cable only for `Fine` and `CableLimit`, so the corrected verdict would silently take the proof away from a USB 2.0 cable that does run at its rating. Accept `DeviceLimit` as well; the tier check below it stays and keeps a cable that is faster than the link unproven. Update the doc comment.

    Same finding, golden: add the scenario to `tests/golden.rs` next to `usb_device_limit` with a doc comment that names the real case, and to `SCENARIOS`. Build it with `xhci_root_hubs`, `cable_port`, `write_typec_partner`, `link_partner_usb`, a `UsbDeviceFixture` at 480 Mbps with version " 2.00", `link_device_port`, and `cable` with USB 2.0 speed, 5 A and `LATENCY_1M`. Generate with `USBEEHIVE_UPDATE_GOLDEN=1`, limited to the new scenario and `hostile_strings`, and review the diff. `hostile_strings` is the only existing scenario that changes: its USB 2.0 device now has a known ceiling, so the JSON views gain `deviceMaxMbps` 480 and the text views read "at the full rate of the host and device". Its `model.json` (the Devices5 payload) must not change.

    Finding 2, `assess_router`: `cable_may_exceed_emarker` becomes true on a live link in either of two cases: the existing one (no TBT3 figure and an e-marker that reads exactly USB 3.2 Gen 2), or a passive cable (`CableInfo::is_passive`) that reads `Usb4Gen3` while the router's own `rx_lane_speed_mbps` is 40000. The second case must not look at the TBT3 figure, since a Thunderbolt 4 cable often carries a TBT3 mode VDO that reads 40 Gbps too. Call `CableInfo::from_typec_cable` once. Correct the comments that call this pairing a contradiction: the one above the flag, the `assess_router` docs, `LinkPath::cable_may_exceed_emarker`, `effective_cable_mbps`, `DataLinkVerdict::cable_compared` and the `proven_speed` docs in `src/trust.rs`. State the reason once: USB4 version 2 and Thunderbolt 5 run 80 Gbps over existing passive 40 Gbps cables. An active Gen 3 cable has electronics rated for its lane speed, so the contradiction stays for it.

    Finding 3, `PowerSupplies::battery_state`: take the first known behaviour among the batteries whose status equals the aggregated status, then the first known one overall. Leave `charge_type` as it is. Update the doc comment.

    Finding 4, `observe_sessions`: reset the session only when the new `usb_name` is non-empty, the old one is non-empty and the new one is not in `session.tops`. Assign `session.usb_name` only from a non-empty name. Keep the resets for a port without a partner and for a partner note exactly as they are. Add to the "Re-enumeration rules" in the module docs that an empty `usb_name` or a flip to the companion half continues the connection.

    CHANGELOG, `[Unreleased]`, `### Fixed`: one entry per finding, in the user's words. The first one says that Devices6 now sends `device_limit` where it sent `cable_limit` or `unknown_cable` for USB 2.0-only devices, with unchanged tokens.

    Commits: `fix(datalink): name a USB 2.0-only device, not its cable, as the limit`; `fix(datalink): accept passive 40 Gbps cables on 80 Gbps links`; `fix(battery): take the charge behaviour from the battery that sets the status`; `fix(fault): keep re-enumeration counts while the partner stays attached`.
  </action>
  <verify>
    <automated>heavy cargo test --all-features --lib -- datalink:: trust:: battery:: fault:: diagnostic::</automated>
    <automated>heavy cargo test --all-features --test golden --test battery_scenarios --test live_events --test dbus_v6_interface --test dbus_interface</automated>
    <automated>grep -c '"code": "device_limit"' tests/golden/usb2_phone_over_usb2_cable.json # [HEAD=error:2 EXPECT>=1 @b567aae]</automated>
    <automated>grep -c 'deviceMaxMbps' tests/golden/hostile_strings.json # [HEAD=0 EXPECT==1 @b567aae]</automated>
    <automated>git diff --exit-code b567aae -- tests/golden/hostile_strings.model.json tests/dbus_interface.rs src/dbus/v5.rs</automated>
  </verify>
  <done>Every case in the behavior block has a test that failed before its fix (the unchanged-behavior cases are guards and may pass before) and passes now. Only `hostile_strings` and the new scenario differ under `tests/golden/`, and the Devices5 payloads are unchanged. Four commits, each green, with their CHANGELOG entries.</done>
</task>

<task type="auto">
  <name>Task 2: One gate script, matching CI, a crate allowlist, a least-privilege release job and a single file map</name>
  <files>scripts/gate.sh, .github/workflows/ci.yml, .github/workflows/release.yml, Cargo.toml, AGENTS.md, src/summary/typec.rs, src/diagnostic.rs, CHANGELOG.md</files>
  <read_first>
    - `AGENTS.md` in full, `Cargo.toml` 1-20, both workflow files in full
    - `scripts/dbus-smoke.sh` 1-40 (the style of the existing script)
    - `tests/golden.rs` 1-58 (the docs AGENTS.md will point to)
    - `src/summary/typec.rs` 1-20, 425-530 and 714-760; `src/diagnostic.rs` 1-16 and 200-345
  </read_first>
  <action>
    Finding 6, `scripts/gate.sh` (new, mode 755, tracked as executable): bash with `set -euo pipefail`, changes to the repository root from its own location like `scripts/dbus-smoke.sh`, prints each command before it runs, stops at the first failure and ends with `gate: OK`. It runs, in this order: rustfmt check on all; clippy on all targets with warnings denied, once with default and once with all features; the tests with default features, with `--no-default-features` and with `--all-features`; `cargo check --locked --no-default-features --features dbus` (the documented daemon build without the CLI); rustdoc without dependencies with `RUSTDOCFLAGS="-D warnings"`, once with default and once with all features; `cargo +1.89 build --locked --all-features`. A header comment says what it is for, that CI runs the same feature sets in parallel jobs, that a change to one needs the same change in the other, and why the format and rustdoc lines matter: `cargo publish` checks neither, and two releases shipped with a red CI because of that. No machine-specific wrapper in the script.

    Finding 5, `ci.yml`: in the test matrix replace the drm-only entry with `--all-features`; keep the empty entry (it still tests the build without drm) and `--no-default-features`. In the lint job replace the drm-only clippy step with one named "Clippy (all features)" that runs `cargo clippy --all-targets --all-features -- -D warnings`, and add a step "Check (daemon without the CLI)" with the `cargo check` line of the gate. The D-Bus tests open no bus connection, so the job needs no session bus. Leave `msrv` and `docs` as they are.

    Finding 8, `release.yml`: set the workflow-level permissions to `contents: read` and give only the `release` job a `permissions` block with `contents: write`. Set `persist-credentials: false` on both checkouts; the release action uses the job token, not git credentials. Pin the softprops release action to commit `3bb12739c298aeb8a4eeaf626c5b8d85266b0e65` with a trailing comment `v2.6.2`; that is the commit its moving v2 tag points to today, so nothing changes in behavior. Leave `dtolnay/rust-toolchain@stable`: after this change it only sees a read-only token, and pinning it by SHA is optional.

    Finding 7, `Cargo.toml`: replace the `exclude` list with `include = ["/src", "/tests", "/examples", "/systemd", "/README.md", "/CHANGELOG.md", "/LICENSE", "/THIRD_PARTY_NOTICES.md"]` and a comment that this is an allowlist so nothing untracked or internal can be packed, and that `systemd/` is there because a `usbeehived` test includes the unit. Then add the pattern `/*.json` to the local, uncommitted `.git/info/exclude`, so the owner's untracked root-level captures, which hold device serials, are not added to a commit by accident. No tracked file matches it. Do not move, open or delete those captures.

    Findings 9 and 10, `AGENTS.md` (26540 bytes now, aim for about 18 KB, 20000 at most):
    - Merge the Key files section into the Layout tree and delete it. Layout stays the only map: one line per file or directory with its feature gate and purpose. Take over from the deleted rows only the identifiers that help an agent find something (`SECTION_BUILDERS`, `FEATURES`, `DEVICES5_PROPERTY_KEYS`, `HOTPLUG_SUBSYSTEMS`, `PRODUCERS`, `CHARGING_RULES`, `BuildContext`, `INPUT_FILES` and the like). Add `scripts/gate.sh`.
    - Move design rules out of the deleted rows, never drop them. The UCSI trust rules of the `src/summary/` row go into the module docs of `src/summary/typec.rs` as a section headed "# Trusting the UCSI contract": how the active PDO is inferred from the UCSI voltage, the two reasons to distrust that reading, how long the distrust lasts, that a port without USB PD has no contract, and that `ucsi_contract_trust` is the one publish gate while `distrusted_ucsi_reading` only feeds the latch. The on-battery rule of the `src/diagnostic.rs` row goes into that file's module docs as one or two sentences next to the ordered rule list. Public module docs must not link to private items (the rustdoc gate denies it), so name those in plain backticks. For every other fact in a deleted row, look for it in the module's own docs and add it there when it is missing.
    - Golden section: keep the three update commands, the same-commit rule with its "nobody can explain" sentence, the line on hostile-string scenarios and a pointer to the docs at the top of `tests/golden.rs`. Move a fact that is only in AGENTS.md into those docs.
    - Delete the smoke-test bullet that replays a fixture folder which does not exist; the next bullet already captures a tree and replays it.
    - Verdict family bullet: state the real layout. `data_link` and `cable_trust` have their producer in their own module (`datalink::producer`, `trust::producer`); the other six are private functions in `src/verdict.rs`; a new family with more than a few lines goes into its own module. Do not move the existing producers.
    - Release section: replace the command block and the two paragraphs of CI remarks with "run `scripts/gate.sh` and pass it before committing the version bump", what it covers in one sentence, the hint to run `cargo fmt --all` on a format diff, and that CI runs the same feature sets. Keep the dependency-update paragraph and the numbered release steps.

    CHANGELOG, `[Unreleased]`, `### Changed`: the published crate no longer carries planning files, CI files or AGENTS.md. The CI and AGENTS.md changes need no entry.

    Commits: `build: add scripts/gate.sh and run every feature in CI`; `ci(release): give only the release job a write token and pin its action`; `build: pack the crate from an allowlist`; `docs(agents): merge the two file maps and correct stale lines` (with the two module docs).
  </action>
  <verify>
    <automated>test -x scripts/gate.sh && bash -n scripts/gate.sh && test "$(git ls-files --format='%(objectmode)' scripts/gate.sh)" = 100755</automated>
    <automated>heavy cargo clippy --all-targets --all-features -- -D warnings && heavy cargo check --locked --no-default-features --features dbus</automated>
    <automated>python3 -c "import yaml; w=yaml.safe_load(open('.github/workflows/release.yml')); j=w['jobs']; assert w['permissions']=={'contents':'read'} and 'permissions' not in j['build'] and j['release']['permissions']=={'contents':'write'}; c=[s for x in j.values() for s in x['steps'] if s.get('uses','').startswith('actions/checkout')]; assert len(c)==2 and all(s['with']['persist-credentials'] is False for s in c); m=yaml.safe_load(open('.github/workflows/ci.yml'))['jobs']['test']['strategy']['matrix']['features']; assert m==['','--no-default-features','--all-features'], m"</automated>
    <automated>cargo package --list --allow-dirty > target/package-list.txt && grep -q '^systemd/usbeehived.service$' target/package-list.txt && grep -q '^src/lib.rs$' target/package-list.txt && ! grep -vE '^(src|tests|examples|systemd)/|^(README|CHANGELOG|THIRD_PARTY_NOTICES)\.md$|^LICENSE$|^Cargo\.(toml|lock|toml\.orig)$|^\.cargo_vcs_info\.json$' target/package-list.txt</automated>
    <automated>test "$(wc -c < AGENTS.md)" -le 20000</automated>
    <automated>grep -c '^## Key files' AGENTS.md # [HEAD=1 EXPECT==0 @b567aae]</automated>
    <automated>grep -c 'fixture-root' AGENTS.md # [HEAD=1 EXPECT==0 @b567aae]</automated>
    <automated>grep -c '^//! # Trusting the UCSI contract' src/summary/typec.rs # [HEAD=0 EXPECT==1 @b567aae]</automated>
    <automated>old=$(git show b567aae:AGENTS.md) && missing=$(sed -n '/^## Key files/,/^## Release/p' <<<"$old" | grep -oE '[a-z0-9_-]+\.(rs|sh)' | sort -u | while read -r f; do grep -qF "$f" AGENTS.md || echo "$f"; done); test -z "$missing" || { echo "no longer mapped: $missing"; exit 1; }</automated>
  </verify>
  <done>`scripts/gate.sh` is executable and holds the whole gate; CI covers the same feature sets; the packed file list matches the allowlist; only the release job can write; AGENTS.md has one file map, at most 20000 bytes, with every mapped file still mapped and every design rule readable in its module's docs. `git status --short` no longer lists the root-level captures and they still exist.</done>
</task>

<task type="auto">
  <name>Task 3: Correct the README, the Devices6 SnapshotJson docs, the dbus feature comment and three examples</name>
  <files>README.md, .github/workflows/release.yml, src/dbus/v6.rs, tests/dbus_v6_interface.rs, .planning/specs/DBUS-V6-DESIGN-SPEC.md, Cargo.toml, examples/cable_info.rs, examples/dbus_client.rs, examples/snapshot_diff.rs</files>
  <read_first>
    - `README.md` 119-175, 289-317, 359-372, 403-413, 494-517
    - `src/dbus/v6.rs` 362-372, `tests/dbus_v6_interface.rs` 650-662, the `SnapshotJson` row (line 198) of the Devices6 spec
    - `src/watch.rs` 340-349 (`HOTPLUG_SUBSYSTEMS`)
    - The header comments of the three examples, `Cargo.toml` 56-61
  </read_first>
  <action>
    Finding 11, README "Install": add a "Requirements" subsection before "From crates.io" with Rust 1.89 or later and one package command per distribution, each with a C compiler, pkg-config and the libudev headers: Ubuntu / Debian `gcc pkg-config libudev-dev`, Fedora `gcc pkgconf-pkg-config systemd-devel`, Arch / Manjaro `gcc pkgconf systemd-libs` (with `--needed`). Say that the default `watch` feature and the daemon need libudev, and that `cargo install usbeehive --no-default-features --features cli,sysfs` builds without it, at the cost of `--watch`. Reduce the package notes under `--features dbus`, under "Build from source" and in the "D-Bus daemon" section to a pointer to that subsection, so the package names appear in one place only. In the release notes body of `release.yml`, add one line under the Cargo command that it needs the packages from the README's Requirements section, with a link.

    Finding 12: `SnapshotJson` sends the library's serialized model (`serde_json` of `DeviceManager::devices()`, snake_case keys such as `device_class`), while the CLI builds a different object (camelCase keys such as `deviceClass`). Correct the README rows of both interfaces, the `snapshot_json` doc comment in `src/dbus/v6.rs`, and the spec row. That doc comment is rendered into the Devices6 introspection XML, so change the pinned text in `tests/dbus_v6_interface.rs` in the same commit; keep the second sentence, that it is a diagnostic convenience and not part of the contract. Write the comment without a double hyphen, which XML forbids inside a comment: say "the CLI's JSON output". Only the comment changes, no member, signature or payload. Leave the Devices5 doc comment alone.

    Finding 13, README "Caveats": the CLI's `--watch` follows the same uevents as the daemon (USB, Type-C, network, power supply, display and Thunderbolt) but has no 5 s timer for Ethernet carrier and speed, so only its network facts can be as old as the last event.

    Finding 14, `Cargo.toml`: the comment of the `dbus` feature names `org.usbeehive.Devices6` and the deprecated `org.usbeehive.Devices5`. In `examples/dbus_client.rs` add one header line that the example shows the deprecated Devices5 interface and new clients use Devices6. Do not port the example.

    Finding 15, `examples/cable_info.rs`: use the passive-cable ID Header `0x180005AC` in the documented command (product type 3 in bits 29..27; the current value has none, so the decoder returns early).

    Finding 16, `examples/snapshot_diff.rs`: the header promises appeared and disappeared bus ports only. Do not extend the example.

    Commits: `docs(readme): state the build requirements before the first install`; `docs(dbus): describe the SnapshotJson payload as it is` (README rows, `v6.rs`, the pinned test and the spec); `docs: correct the --watch caveat, the dbus feature comment and three examples`.
  </action>
  <verify>
    <automated>heavy cargo test --all-features --test dbus_v6_interface --test dbus_interface</automated>
    <automated>out=$(heavy cargo run -q --example cable_info -- 0x180005AC 0x000005AC 0 0x00000642) && grep -E 'Speed *: Some' <<<"$out"</automated>
    <automated>heavy cargo check --all-features --examples</automated>
    <automated>awk '/^## Install/{s=1} s&&/apt install/&&!a{a=NR} s&&/cargo install/&&!c{c=NR} END{exit !(a&&a<c)}' README.md</automated>
    <automated>grep -c 'apt install' README.md # [HEAD=3 EXPECT==1 @b567aae]</automated>
    <automated>grep -c 'same shape as .usbeehive --json' README.md # [HEAD=2 EXPECT==0 @b567aae]</automated>
    <automated>grep -c 're-renders only on' README.md # [HEAD=1 EXPECT==0 @b567aae]</automated>
    <automated>grep -c '0x180005AC' examples/cable_info.rs # [HEAD=0 EXPECT==1 @b567aae]</automated>
    <automated>grep -c 'Devices6' Cargo.toml # [HEAD=0 EXPECT>=1 @b567aae]</automated>
    <automated>grep -c 'Devices6' examples/dbus_client.rs # [HEAD=0 EXPECT>=1 @b567aae]</automated>
    <automated>git diff --exit-code b567aae -- tests/dbus_interface.rs src/dbus/v5.rs</automated>
  </verify>
  <done>A new user meets the package list before the first `cargo install`; the README, the spec and the Devices6 introspection text describe the `SnapshotJson` payload as sent; the documented `cable_info` command prints a speed, a current and a wattage; the Devices6 interface test passes with only its `SnapshotJson` comment changed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| release tag to GitHub Actions | Third-party actions, build scripts and proc macros run with the job's token |
| repository checkout to crates.io | Everything the package list holds becomes public for good |
| device descriptors to verdicts | `version` and the BOS come from the device and are untrusted |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-lik-01 | Elevation of privilege | `release.yml` build job | high | mitigate | Workflow token `contents: read`; `contents: write` on the release job only; `persist-credentials: false` on both checkouts |
| T-lik-02 | Tampering | release action on a moving tag | high | mitigate | Pin by commit SHA 3bb12739c298aeb8a4eeaf626c5b8d85266b0e65 (v2.6.2) |
| T-lik-03 | Information disclosure | `cargo publish` packing captures with device serials | high | mitigate | `include` allowlist, checked against the packed list; root-level JSON files ignored locally |
| T-lik-04 | Tampering | `dtolnay/rust-toolchain@stable` in the build job | low | accept | It runs with a read-only token after T-lik-01; the maintainer can pin it later |
| T-lik-05 | Denial of service | `device_ceiling_mbps` parsing a hostile `version` | low | mitigate | Checked parsing that returns `None`; no indexing, no panic |

No package is added or updated, so the package legitimacy gate does not apply.
</threat_model>

<verification>
- Each task's automated checks pass.
- `RUSTDOCFLAGS="-D warnings" heavy cargo doc --no-deps --all-features` passes (the doc comments in `datalink.rs`, `diagnostic.rs`, `v6.rs` and others changed).
- `cargo fmt --all --check` passes.
- `git diff --stat b567aae -- tests/golden` lists only the five `hostile_strings` views and the four new files.
- `git status --short` shows nothing this plan created or changed.
- After the last item of the batch, `scripts/gate.sh` is the full release-gate run. It is not run in this plan.
</verification>

<success_criteria>
- All 16 findings are fixed at their cause; none is skipped or reduced.
- The Major finding has unit tests and a golden that failed first.
- The Devices5 and Devices6 interfaces keep every name, member, signature, key and token.
</success_criteria>

<output>
Create `261223-lik-SUMMARY.md` in this plan's directory when done.
</output>
