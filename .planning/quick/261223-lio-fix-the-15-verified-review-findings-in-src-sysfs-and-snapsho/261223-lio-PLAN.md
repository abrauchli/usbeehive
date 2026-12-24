---
phase: quick-261223-lio
plan: 01
type: execute
wave: 1
depends_on: ["261223-lin"]
files_modified:
  - src/sysfs/reader.rs
  - src/sysfs/usb.rs
  - src/sysfs/typec.rs
  - src/sysfs/power.rs
  - src/sysfs/thunderbolt.rs
  - src/sysfs/net.rs
  - src/sysfs/capture.rs
  - src/sysfs/manager.rs
  - src/usb.rs
  - src/bos.rs
  - src/datalink.rs
  - src/output.rs
  - src/typec.rs
  - src/topology.rs
  - src/fault.rs
  - src/power.rs
  - tests/usb_enumeration.rs
  - tests/typec_pd_scenarios.rs
  - tests/dbus_v6_interface.rs
  - tests/golden.rs
  - tests/golden/usb_low_speed_keyboard.tree.txt
  - tests/golden/usb_low_speed_keyboard.list.txt
  - tests/golden/usb_low_speed_keyboard.json
  - tests/golden/usb_low_speed_keyboard.model.json
  - tests/golden/typec_dock_both_halves.tree.txt
  - tests/golden/typec_dock_both_halves.list.txt
  - tests/golden/typec_dock_both_halves.json
  - tests/golden/typec_dock_both_halves.model.json
  - .planning/specs/DBUS-V6-DESIGN-SPEC.md
  - CHANGELOG.md
autonomous: true
requirements: [QUICK-261223-lio]

must_haves:
  truths:
    - "A Type-C port with a USB 3 dock is judged by the dock's SuperSpeed link: no `degraded` or `unknown_cable` verdict while that link runs at full rate, and `degraded` still appears when only the USB 2 half came up"
    - "Exactly one USB entry of a dock carries the port's data-link verdict and the `typec_port_id` join, and it is the entry the port names as its USB device"
    - "A 1.5 Mbps keyboard or mouse reports speed 2 and `Low Speed 1.5 Mbps`, carries `transport.usb2`, and no text calls its link 2 Mbps or blames a cable for it"
    - "Each Type-C port shows the voltage of its own UCSI supply on a machine with a second Type-C controller, never its neighbor's"
    - "A replayed capture whose attribute links to a device node or an oversized file reads as a missing attribute; usbeehive neither hangs nor grows without limit"
    - "Sink PDOs with kernel attribute names carry their current and power"
    - "The introspection XML, member names, signatures, keys and tokens of Devices5 and Devices6 are unchanged, and `SnapshotJson` gains no field"
  artifacts:
    - path: src/sysfs/reader.rs
      provides: "one capped regular-file read behind `read_attr` and `read_bytes`, `named_subdirs`, `parse_int` and `parse_hex`"
      contains: "fn named_subdirs"
    - path: src/typec.rs
      provides: "`TypeCPartner::usb_names`, not serialized"
      contains: "usb_names"
    - path: src/topology.rs
      provides: "`usb_for_typec` returns the fastest enumerated partner device, and `typec_port_for_usb` matches it"
      contains: "usb_names"
    - path: src/sysfs/typec.rs
      provides: "UCSI supply looked up by the port's rank within its controller; `altmode_dirs`"
      contains: "fn altmode_dirs"
    - path: tests/golden/typec_dock_both_halves.json
      provides: "Golden of a dock with both USB halves up on a Type-C port"
    - path: tests/golden/usb_low_speed_keyboard.list.txt
      provides: "Golden of a Low-Speed keyboard"
      contains: "Low Speed 1.5 Mbps"
  key_links:
    - from: src/sysfs/typec.rs
      to: src/topology.rs
      via: "`usb_names` lists every bus-port child of the partner, `usb_for_typec` picks the fastest enumerated one"
      pattern: "usb_names"
    - from: src/topology.rs
      to: src/datalink.rs
      via: "`assess_port` judges the device `usb_for_typec` returns; `typec_port_for_usb` matches the same device"
      pattern: "usb_for_typec"
    - from: src/dbus/v6/topology.rs
      to: src/topology.rs
      via: "`usb_device_id` and `typec_port_id` come from the same two accessors, unedited"
      pattern: "typec_port_for_usb"
---

<objective>
Fix 14 of the 15 verified review findings in the sysfs readers, the Type-C joins and the snapshot diff, each at its root cause. The remaining one, USB4 marking, is fixed by 261223-lin.

Purpose: the port verdict judges the link that is really in use, slow keyboards and mice show their speed, and facts about one port stop leaking to its neighbor.
Output: the source fixes, tests for both Major findings seen failing first, two new golden scenarios and CHANGELOG entries.

Findings and where they are fixed:

| # | Severity | Finding | Task |
|---|---|---|---|
| 1 | Major | A USB 3 dock on a Type-C port is joined by its USB 2 half, so the port's data-link verdict judges the wrong link | 2 |
| 2 | Major | Low-speed USB devices always report speed 0 / "Unknown speed" | 1 |
| 3 | Minor | One USB4 dock marks every occupied Type-C port as USB4 | 261223-lin |
| 4 | Minor | `verdict_updated` docs say a culprit change is listed, the code says it is not | 3 |
| 5 | Minor | Sink PDOs read as 0 A / 0 W on real kernels | 3 |
| 6 | Minor | The UCSI supply is looked up by global port number, so a port can show its neighbor's voltage | 2 |
| 7 | Minor | Every Low-Speed device reads as unknown speed (same defect as 2, one fix) | 1 |
| 8 | Minor | Each USB device's attributes are read twice on every run and refresh | 1 |
| 9 | Nit | `SnapshotDiff::is_empty` tests `state_changed` twice | 3 |
| 10 | Nit | `SnapshotDiff::is_empty` checks `state_changed` twice (same defect as 9, one fix) | 3 |
| 11 | Nit | `Snapshot::diff` builds five id-keyed structures where one would do | 3 |
| 12 | Nit | Replaying a crafted capture reads through links without a size or file-type limit | 1 |
| 13 | Nit | Two implementations of the bus-port name check | 2 |
| 14 | Nit | `read_tbt3_mode_vdo` repeats the altmode directory scan of `read_altmodes` | 2 |
| 15 | Nit | The `enumerate_in` functions repeat a sort and an existence check that `reader::subdirs` already does | 1 |

Skipped: finding 3, because 261223-lin reports the same defect and owns the fix. Its plan adds the per-port check to `Topology`, uses it for Devices6, the Devices6 change fingerprint and the CLI, and corrects the docs in `src/thunderbolt.rs`. It leaves the `transport.usb4` property that `manager.rs` pushes system-wide, because Devices5 is frozen; the fix suggested here would have changed that value too. Do not touch it.

No other finding needs a D-Bus interface change, an owner's decision, hardware or a deploy. Findings 1 and 2 change published values, within the documented meaning of their keys.

Where the plan goes beyond or departs from the reviewed fix (checked against the code at b567aae):

- **Finding 2, prose and verdict.** Once the speed is known, two paths become reachable that were not before. `bos::rate_str(2)` would print "2 Mbps", and a Low-Speed keyboard directly on a Type-C port would get `unknown_cable`, which hints at the cable. A Low-Speed device cannot link faster, so its own rate is its ceiling (`device_limit`, severity info), and the prose says 1.5 Mbps.
- **Finding 12, oversized text.** The review reads text attributes through a 64 KiB `take`, which would return a cut-off value. The shared helper returns `None` for anything longer, as `read_bytes` already does. A sysfs text attribute is at most one page, so no real attribute is affected.
- **Finding 6, controller name.** The review calls non-ACPI controllers (pmic_glink, I2C) a separate extension. The fix has to group ports by controller anyway, and the parent device's name is that key by construction: the kernel's UCSI core registers the port under `ucsi->dev` and names the supply `ucsi-source-psy-<dev_name><connector>`. So it is included. No such machine is at hand, so it is covered by a fixture only; say so in the summary.
- **Finding 6, fallback.** The fallback to `port_number + 1` is skipped when that number is another port's rank on the same controller. Otherwise the fallback itself would return a neighbor's supply.

Ownership inside the batch:

- **USB4 marking is owned by 261223-lin** (finding 3, see above). `depends_on` names that item because both edit `src/topology.rs`, `src/sysfs/manager.rs` and `src/sysfs/capture.rs`, and because the check in the verification section needs its result.
- **Low-Speed speed 0 is owned here** (findings 2 and 7), and so is `SnapshotDiff::is_empty` (findings 9 and 10). No sibling reports either.
- 261223-lik owns the session reset in `fault.rs` when `usb_name` flips. Here `usb_name` keeps its value and only the visibility of one function in that file changes.
- 261223-lim owns the PD pairing in `Topology::pd_for_typec`. 261223-lin owns the other findings in `src/sysfs/capture.rs`. 261223-lip moves golden fixture helpers into `tests/fixture_builder.rs`.
</objective>

<context>
@AGENTS.md
@src/sysfs/reader.rs
@src/sysfs/usb.rs
@src/sysfs/typec.rs
@src/topology.rs

Items of the batch run one after another, so line numbers will have moved: find code by name. Check each finding against the current code first. If an earlier item already fixed it, skip it and give the reason in the summary.

Facts from the code and the kernel source:

- The kernel links both the USB 2 and the USB 3 device of a connector into the partner directory (`typec_partner_link_device` for `usb2_dev` and `usb3_dev`).
- `fault.rs` treats a changed `usb_name` as a new connection. `dbus/group.rs` finds the twin through `port_peer_id`. Neither needs a change for finding 1.
- `TypeCCable::tbt3_mode_vdo` is the precedent for a field left out of `SnapshotJson`: `#[serde(skip)]` plus a sentence in its doc comment.
- In the frozen `tests/dbus_interface.rs` and in the Lenovo fixtures only `port1` sits under `USBC000:00`, with supply suffix 2. Those depend on the fallback in finding 6.
- No golden at b567aae contains a Low-Speed device, and none has a partner with two USB links. Every existing golden must stay byte-identical.
- `tests/golden.rs` has `SCENARIOS`, `render_scenario`, `cable_port`, `cable`, `root_hub`, `HUB_IFACE`, `BOS_GEN2X1` and `xhci_root_hubs` (peered root ports `usb1-port1` and `usb2-port1`, the second one `not attached`). 261223-lip may have moved some of them.

Constraints for every task:

- Devices5 is frozen: do not edit `tests/dbus_interface.rs`, `DEVICES5_PROPERTY_KEYS`, or a doc comment on an interface member in `src/dbus/v5.rs` or `src/dbus/v6.rs`. No D-Bus name, signature, key or token changes.
- All sysfs reads stay in `crate::sysfs::reader`.
- Never start, stop, restart or reinstall the `usbeehived` user service.
- No version bump, tag, release or push. No change to `Cargo.toml` or `Cargo.lock`.
- `heavy` in the commands below is a local wrapper that queues builds until the machine has room. Use a 10-minute timeout. Without the wrapper, run the command bare.
- Path-scoped conventional commits (`git commit -- <paths>`), US spelling. Untracked files already in the repo root and `.planning/` stay untracked.
- CHANGELOG entries go under `## [Unreleased]`, in the style of the entries already there: bold lead sentence, then what changed for the user.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Read each USB attribute once, safely, and report Low Speed (findings 2, 7, 8, 12, 15)</name>
  <files>src/sysfs/reader.rs, src/sysfs/usb.rs, src/sysfs/typec.rs, src/sysfs/power.rs, src/sysfs/thunderbolt.rs, src/usb.rs, src/bos.rs, src/datalink.rs, src/output.rs, tests/usb_enumeration.rs, tests/golden.rs, tests/golden/usb_low_speed_keyboard.*, .planning/specs/DBUS-V6-DESIGN-SPEC.md, CHANGELOG.md</files>
  <behavior>
    - A fixture device whose `speed` file holds `1.5`: `UsbDevice::speed` is 2, `speed_label` gives `Low Speed 1.5 Mbps`, the summary's `link_speed_mbps` is 2 and it carries `transport.usb2`
    - Speed text: `480` gives 480, `10000` gives 10000; an empty file, `garbage`, `-1` and a missing file give 0
    - `rate_str(2)` gives `1.5 Mbps`; the values already pinned stay
    - `assess_port` for a Low-Speed device directly on a Type-C port, with a 480 Mbps root hub and no cable: code `DeviceLimit`; a 12 Mbps device in the same place keeps the code it has today
    - `read_attr` and `read_bytes` on a symlink to `/dev/zero` and on a directory give `None`
    - A file of exactly 64 KiB is read by both; one byte more gives `None` from both
    - `named_subdirs` lists only directories, sorted by name, each with its name; a missing directory gives an empty list
  </behavior>
  <action>
Findings 2 and 7, test first. In `tests/usb_enumeration.rs` add `low_speed_device_reports_its_speed`: a `UsbDeviceFixture` keyboard whose `speed` attribute is then overwritten with `1.5` through `write_attr`. Run it, see it fail, and keep the failure text for the summary. Then add a small private `parse_speed` to `src/sysfs/usb.rs` that maps the text `1.5` to `SPEED_LOW_MBPS` and leaves every other value to the existing integer rule. Make `SPEED_LOW_MBPS` in `src/bos.rs` `pub(crate)` so that one constant holds the value.

Use the same constant for the two follow-ups named in the objective: one arm in `bos::rate_str`, and in `datalink::assess_port` a device ceiling equal to the link rate when the link is Low Speed and the BOS gives none. Say in the comment why: the device's hardware fixes it at that rate. 261223-lik adds a 480 Mbps ceiling at the same place; keep both rules.

Correct the texts that describe the old behavior: the `LinkSpeed` doc and the `UsbDevice::speed` doc in `src/usb.rs` (Low Speed is stored as 2, because the field holds whole Mbps; 0 means not reported), the comment on `SPEED_LOW_MBPS`, and the comment in `speed_color` in `src/output.rs`. In the `link.speed_mbps` row of the design spec add that Low Speed (1.5 Mbps) is published as `2`.

Add the golden scenario `usb_low_speed_keyboard` (a USB 2 root hub and the keyboard on it) to `tests/golden.rs` with a doc comment and its `SCENARIOS` entry. Generate it with `USBEEHIVE_UPDATE_GOLDEN=1` and read all four files.

Finding 12: in `src/sysfs/reader.rs` add one private helper for `read_attr` and `read_bytes`. It returns `None` unless `fs::metadata` says the path is a regular file, checked before the open so that a FIFO cannot block. It then reads through `take` with a limit of `MAX_BINARY_ATTR_BYTES` plus one byte, and returns `None` when more than the limit came back. Drop the length check on the metadata: many sysfs files report 0 or 4096 whatever they hold. `read_attr` keeps its trimming and its `None` for empty or non-UTF-8 content. Rename the constant if its name no longer fits, and update the doc comments. Write this fix before its test: the unfixed code reads `/dev/zero` until memory runs out.

Finding 8: split the parsing rules out of `read_int` and `read_hex` into `pub(crate)` functions `parse_int` and `parse_hex` that take text, and build the two readers on them. In `from_sysfs` in `src/sysfs/usb.rs`, call `read_all_attrs` once, right after the check that skips interface names. Take every text, integer and hex attribute of the device directory from that map with the rules used today, and move the map into `raw_attributes` at the end. Keep the separate reads for `bos_descriptors`, the port view, the interfaces, `ports_used` and the udev name.

Finding 15: add `named_subdirs` to the reader, built on `subdirs`, returning path and name pairs. Use it in the `enumerate_in` functions of `usb.rs`, `typec.rs`, `power.rs` and `thunderbolt.rs`, and drop their sorts and existence checks. `thunderbolt.rs` keeps its filter for names with a dash.

CHANGELOG, under `### Fixed`: Low-Speed devices report their speed. Name what changes for clients: `speed` in the CLI JSON, `link_speed_mbps` on Devices5 and `link.speed_mbps` on Devices6 go from 0 or absent to 2, and `transport.usb2` appears. A second entry covers replayed captures that link out of the tree. The single read and the shared listing need no entry.

Commit per finding: `fix(sysfs): ...` for the speed with its golden, then the capped read, then `perf(sysfs): ...`, then `refactor(sysfs): ...`.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --lib --test usb_enumeration --test golden --test capture --test typec_pd_scenarios && cargo check --all-targets --all-features'</automated>
  </verify>
  <acceptance_criteria>
    - The summary quotes `low_speed_device_reports_its_speed` failing before the fix
    - `grep -c '"1.5"' src/sysfs/usb.rs` >= 1 [HEAD=0 EXPECT>=1 @b567aae]
    - `cat src/usb.rs src/output.rs | grep -c 'fails int parse'` is 0 [HEAD=2 EXPECT==0 @b567aae]
    - `grep -cE 'reader::read_(attr|int|hex)\(path\.join' src/sysfs/usb.rs` is 0 [HEAD=21 EXPECT==0 @b567aae]
    - `cat src/sysfs/typec.rs src/sysfs/power.rs src/sysfs/thunderbolt.rs src/sysfs/usb.rs | grep -c 'entries.sort_by'` is 0 [HEAD=4 EXPECT==0 @b567aae]
    - `grep -c 'take(' src/sysfs/reader.rs` >= 1 [HEAD=0 EXPECT>=1 @b567aae]
    - `git status --short tests/golden` lists only the four new files before the commit
  </acceptance_criteria>
  <done>Low-Speed devices show their speed in every view, no text calls it 2 Mbps, and no existing golden changed. By hand once, where `strace` is installed: `strace -f -e trace=openat target/debug/usbeehive --json` opens each device's `idVendor` once instead of twice.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Join each Type-C port to its own USB device and supply (findings 1, 6, 13, 14)</name>
  <files>src/typec.rs, src/topology.rs, src/fault.rs, src/sysfs/typec.rs, src/sysfs/capture.rs, src/sysfs/net.rs, tests/typec_pd_scenarios.rs, tests/dbus_v6_interface.rs, tests/golden.rs, tests/golden/typec_dock_both_halves.*, CHANGELOG.md</files>
  <behavior>
    USB join, a dock with the hubs `1-1` (480) and `2-1` (10000), both with a 10 Gbps BOS, on peered root ports behind a Gen 2 e-marked cable:
    - Both linked in the partner and enumerated: the port's data link has code `Fine` and active rate 10000, its `usb_device` property is `usb:2-1`, `2-1` carries the data link and `1-1` does not
    - Only `1-1` linked, or both linked but only `1-1` enumerated: the port's code is `Degraded` and `1-1` carries it
    - Two enumerated devices of equal speed: the lower bus wins, then the lower port, compared as numbers (`2-10` after `2-9`, bus 10 after bus 9)
    - `usb_name` is still the first name in sort order, and a partner with only `usb_name` set joins as before
    - Devices6 with both halves up: `topology.usb_device_id` of `typec:port0` is `usb:2-1`, `usb:2-1` has `topology.typec_port_id` `typec:port0`, and `usb:1-1` has none
    UCSI supply:
    - `port0` under another controller, `port1` and `port2` under `USBC000:00` with supplies 001 (5 V) and 002 (20 V): `port1` reads 5 V, `port2` reads 20 V, `port0` has none
    - The same ports with only supply 002: `port1` has none
    - Only `port1` under `USBC000:00` with supply 002: `port1` reads it through the fallback
    - A controller named `pmic_glink.ucsi.0` with one port and the supply `ucsi-source-psy-pmic_glink.ucsi.01`: the port reads it
    - Ranks follow the port number, not the name (`port10` after `port9`)
  </behavior>
  <action>
Finding 1, tests first. In `tests/typec_pd_scenarios.rs` add `dock_port_is_judged_by_its_superspeed_half` and `dock_without_its_superspeed_half_stays_degraded`, sharing one tree builder. The peered root ports matter: without them the host ceiling reads 480 Mbps and the second case gives `HostLimit`. The first test must be seen failing. The second one passes today and guards the fix.

Fix: add `usb_names: Vec<String>` to `TypeCPartner`, every bus-port child of the partner directory in sort order, with `#[serde(skip)]` and a doc sentence on why it is not serialized. In `src/sysfs/typec.rs` turn the function that picks the first child into one that returns all names, and set `usb_name` to the first. State in the `usb_name` doc that it is a stable name for the connection, not the fastest link, and point to `Topology::usb_for_typec`.

In `src/topology.rs`, `usb_for_typec` looks at `usb_name` and `usb_names` together and returns the enumerated device with the highest speed, ties broken by numeric bus and port path. `typec_port_for_usb` returns the port whose `usb_for_typec` is that device, so the two directions can never disagree. Update both doc comments. Pin the two Devices6 keys in `tests/dbus_v6_interface.rs`; `src/dbus/v6/topology.rs` needs no edit. Do not change `fault.rs` or `dbus/group.rs` for this finding.

Add the golden scenario `typec_dock_both_halves` (both halves up) to `tests/golden.rs`. Reuse the peered root hubs there and set the state of `usb2-port1` to `configured`. Check in the generated JSON that only `2-1` carries the port's data link.

Finding 6: in `src/sysfs/typec.rs`, resolve every `port<N>` directory first and note its controller: the name of the parent device in the canonical path, that is the directory above the port, or the one above that when it is the class directory `typec`. A port's rank is its position by port number among the ports with the same controller, starting at 1. Look for the supply `ucsi-source-psy-<controller><rank>`. If it does not exist and `port_number + 1` is larger than the number of ports on that controller, try that number. Otherwise the port has no supply. Resolve each port's path once per enumeration. Keep the public function `ucsi_controller` and its tests: it is exported from the crate. Put the tests next to it, with real directories under `devices/platform/<controller>/typec/` and class links to them.

Finding 13: make `is_bus_port` in `src/fault.rs` `pub(crate)`, delete the copy in `src/sysfs/typec.rs`, and point its callers in `typec.rs`, `capture.rs` and `net.rs` to the shared one. Move the three tests of the deleted copy into the tests of `fault.rs`, assertions unchanged.

Finding 14: extract `altmode_dirs(owner)` in `src/sysfs/typec.rs`. It returns the `<owner>.<index>` directories in index order. Use it in `read_altmodes` and `read_tbt3_mode_vdo`. The existing altmode tests must pass unedited.

CHANGELOG, under `### Fixed`: one entry for the dock join, naming the values that move from the USB 2 to the SuperSpeed half (`usb_device` on Devices5, `topology.usb_device_id` and `topology.typec_port_id` on Devices6), and the new library field `TypeCPartner::usb_names`; one for the UCSI supply.

Commit per finding: two `fix(typec): ...`, then two `refactor(sysfs): ...`.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --lib --test typec_pd_scenarios --test golden --test capture --test net_adapters && cargo test --no-default-features --features dbus --lib --test dbus_v6_interface --test dbus_interface --test live_events --test battery_scenarios'</automated>
  </verify>
  <acceptance_criteria>
    - The summary quotes `dock_port_is_judged_by_its_superspeed_half` failing before the fix
    - `cat src/sysfs/*.rs | grep -c 'is_bus_port_name'` is 0 [HEAD=19 EXPECT==0 @b567aae]
    - `grep -c 'fn altmode_dirs' src/sysfs/typec.rs` is 1 [HEAD=0 EXPECT==1 @b567aae]
    - `grep -c 'usb_names' src/topology.rs` >= 1 [HEAD=0 EXPECT>=1 @b567aae]
    - `tests/dbus_interface.rs` passes unmodified, and no golden that existed before this task changed
  </acceptance_criteria>
  <done>A port, its USB device and its supply all describe the same connector; each name rule exists once.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Read sink PDOs, and simplify the snapshot diff (findings 4, 5, 9, 10, 11)</name>
  <files>src/sysfs/power.rs, src/power.rs, src/sysfs/manager.rs, CHANGELOG.md</files>
  <behavior>
    A `sink-capabilities` directory with kernel attribute names and no `type` files:
    - `1:fixed_supply`, voltage 5000mV, operational_current 3000mA: 3000 mA and 15000 mW
    - `2:variable_supply`, 5000mV to 20000mV, operational_current 2000mA: 2000 mA and 40000 mW, the existing rule for range PDOs
    - `3:battery`, 5000mV to 20000mV, operational_power 45000mW: 45000 mW and 0 mA
    - A PDO that has both `maximum_current` and `operational_current` keeps `maximum_current`
    All existing tests of `Snapshot::diff` pass unedited, order of the output lists included.
  </behavior>
  <action>
Finding 5, test first: use the `PdDir` test helper in `src/sysfs/power.rs`. In `parse_pdos`, read the current from `maximum_current`, then `current`, then `operational_current`, and the explicit power from `maximum_power`, then `operational_power`. Update the doc of `parse_pdos` and the docs of `current_ma` and `power_mw` in `src/power.rs`: for a sink PDO these are the operational values the sink asks for.

Finding 4: in the doc of `SnapshotDiff::verdict_updated`, name only code and severity as the triggers, and add the culprit to the list of changes that are not listed on their own. The code and the test `culprit_only_change_fires_nothing` stay.

Findings 9 and 10: delete the second `state_changed` check in `SnapshotDiff::is_empty`.

Finding 11: in `Snapshot::diff`, build the map from id to previous summary first. Take `added`, both state fingerprints, the data-rate warning, the verdicts and the USB address from it, and drop the other four structures keyed by id, together with the redundant scan of `added`. Keep the current-id set for `removed` and the map keyed by port number. Keep the order in which each output list is filled.

CHANGELOG, under `### Fixed`: sink PDOs carry current and power (library users only). The other findings need no entry.

Commit as `fix(power): ...`, then `docs: ...` and `refactor(sysfs): ...`.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --lib --test typec_pd_scenarios --test golden && cargo test --no-default-features --features dbus --lib --test live_events --test dbus_v6_interface && cargo fmt --all --check && cargo clippy --all-targets --all-features -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features'</automated>
  </verify>
  <acceptance_criteria>
    - `grep -c 'operational_current' src/sysfs/power.rs` >= 2 [HEAD=0 EXPECT>=2 @b567aae]
    - `grep -c 'severity or culprit' src/sysfs/manager.rs` is 0 [HEAD=1 EXPECT==0 @b567aae]
    - `grep -c 'self.state_changed.is_empty()' src/sysfs/manager.rs` is 2 [HEAD=3 EXPECT==2 @b567aae]
    - `grep -c 'prev_fingerprints\|prev_rate_warn\|prev_addr\|prev_ids' src/sysfs/manager.rs` is 0 [HEAD=8 EXPECT==0 @b567aae]
  </acceptance_criteria>
  <done>Sink PDOs from a real kernel carry their figures, the docs match what the diff does, and the diff uses one map from id to previous summary.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Shared capture -> `--sysfs-root` | A tree made by someone else is read with the user's rights; its links can point anywhere |
| USB device -> sysfs attributes | Descriptor strings and names come from the device maker |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-lio-01 | Denial of Service | `read_attr`, `read_bytes` | medium | mitigate | Only regular files, checked before the open; reads end at 64 KiB |
| T-lio-02 | Information Disclosure | An attribute in a crafted capture that links to a private text file | low | accept | The user chooses the tree and reviews the output before sharing it; a containment check per attribute is not worth its cost. USB device attributes are now read from the directory listing, which skips links |
| T-lio-03 | Tampering | File swapped between the metadata check and the open | low | accept | Needs write access to the tree during the run; the size limit still holds |
| T-lio-04 | Denial of Service | Bus-port names with very large numbers in the tie-break | low | mitigate | Checked parsing with a fallback value, no panic |

No package is installed or updated by this plan.
</threat_model>

<verification>
- The three task commands pass. The full release gate runs once after all items of the batch, not here.
- `git diff b567aae -- tests/dbus_interface.rs` shows no change made by this item.
- The only golden files this item changes are the eight new ones.
- Finding 3: `grep -c 'fn usb4_active' src/topology.rs` prints 1 once 261223-lin has landed. If it prints 0, report finding 3 as open in the summary instead of fixing it here.
- The running user service was not touched.
- `git status --short` shows only the untracked files that were there before.
</verification>

<success_criteria>
- All 14 findings owned here are fixed, or skipped with a reason in the summary because an earlier item had already fixed them. The summary says that 261223-lin fixed finding 3.
- Both Major findings have a test that was seen failing on the unfixed code.
- The Devices5 and Devices6 introspection is unchanged, and `SnapshotJson` has no new field.
- The CHANGELOG names every published value that changes.
</success_criteria>

<output>
Create `.planning/quick/261223-lio-fix-the-15-verified-review-findings-in-src-sysfs-and-snapsho/261223-lio-SUMMARY.md` when done
</output>
