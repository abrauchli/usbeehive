---
phase: quick-261223-lin
plan: 01
type: execute
wave: 1
depends_on: ["261223-lil", "261223-lim"]
files_modified:
  - src/summary/mod.rs
  - src/summary/typec.rs
  - src/summary/usb.rs
  - src/summary/thunderbolt.rs
  - src/display.rs
  - src/usb.rs
  - src/topology.rs
  - src/thunderbolt.rs
  - src/sources.rs
  - src/verdict.rs
  - src/output.rs
  - src/main.rs
  - src/dbus/v6.rs
  - src/dbus/v6/power.rs
  - src/dbus/v6/typec.rs
  - src/dbus/v6/trust.rs
  - src/sysfs/manager.rs
  - src/sysfs/capture.rs
  - src/sysfs/thunderbolt.rs
  - tests/battery_scenarios.rs
  - tests/dbus_v6_interface.rs
  - tests/capture.rs
  - tests/golden.rs
  - tests/golden
  - README.md
  - AGENTS.md
  - CHANGELOG.md
  - .planning/specs/DBUS-V6-DESIGN-SPEC.md
autonomous: true
requirements: [QUICK-261223-lin]

must_haves:
  truths:
    - "A laptop port that powers a phone or power bank which also publishes source PDOs reads as sourcing everywhere but Devices5: Devices6 status `sourcing` and `power.role` `source` without `requested_mw`, `contract_mw` and `charger_max_mw`; the CLI prints no `Charging in` line and no charging verdict"
    - "When such a port swaps its power role, Devices6 reports the port as changed"
    - "A port in `power_operation_mode` `1.5A` with a linked PD node reports 7.5 W inbound, no contract, no active PDO and no `Charging at up to 65W`, with and without a battery"
    - "With a USB4 dock on one port and a charger on another, only the dock's port has `typec.usb4_active` true and a `USB4 link` line"
    - "MediaTek Wi-Fi dongles, Huawei and ZTE LTE sticks and Samsung printers are not Phone; an MTP-only Android phone still is"
    - "NCM and RNDIS Ethernet adapters are NetworkWired, a mouse with a macro keyboard interface is Mouse, and a class 0xEF device lists its functions instead of `Miscellaneous`"
    - "A capture holds neither a printer's `ieee1284_id` nor the hostname of a Thunderbolt peer, and the docs say that displays are not captured"
    - "Devices5 keeps its interface, and tests/dbus_interface.rs passes unedited"
  artifacts:
    - path: src/summary/mod.rs
      provides: "`is_sourcing`, `live_status`, `live_power`, `charging_verdict` and the `usb4_active` field on `DeviceSummary`"
      contains: "pub fn is_sourcing"
    - path: src/topology.rs
      provides: "`Topology::usb4_active`: the USB4 link of one Type-C port, `None` when it cannot be told"
      contains: "pub fn usb4_active"
    - path: src/usb.rs
      provides: "`UsbDevice::function_class_names`, shared by the subtitle, the headline and the tree"
      contains: "pub fn function_class_names"
    - path: src/sysfs/capture.rs
      provides: "whitelist for USB interface files, `device_name` strip for XDomain peers, class/drm note"
      contains: "class/drm"
    - path: tests/golden/dual_role_partner_sourcing.json
      provides: "golden of a laptop port that powers a dual-role partner"
      contains: "\"status\": \"Sourcing\""
  key_links:
    - from: src/dbus/v6/power.rs
      to: src/summary/mod.rs
      via: "the `power` section reads `live_power()` and `is_sourcing()`, never `s.power` directly"
      pattern: "live_power"
    - from: src/sources.rs
      to: src/summary/mod.rs
      via: "the source labels use the same two methods, so labels and keys stay in step"
      pattern: "live_power"
    - from: src/verdict.rs
      to: src/summary/mod.rs
      via: "the `charging` producer takes `charging_verdict()`, which has no Devices5 fallback on a sourcing port"
      pattern: "charging_verdict"
    - from: src/summary/typec.rs
      to: src/topology.rs
      via: "`usb4_active` is computed once at build time and stored on the summary"
      pattern: "usb4_active"
---

<objective>
Fix the 13 verified review findings in the Type-C summary, the USB classification and the sysfs capture, each at its root cause.

Purpose: usbeehive stops showing a port that powers a phone as one that charges the laptop, names devices for what they are, and does not leak a printer serial or another computer's hostname through a shared capture.
Output: the source fixes, a failing test first for the Major finding, one new golden scenario, and CHANGELOG `[Unreleased]` entries. No release, version bump, tag or push.

| # | Severity | Finding | Task |
|---|---|---|---|
| 1 | Major | `power.role` reads `sink` while the laptop powers a dual-role partner | 1 |
| 2 | Minor | `typec.usb4_active` is system-wide, so every port with a partner reports a USB4 link | 2 |
| 3 | Minor | Active PDO and `contract_mw` are inferred on a port that has no PD contract | 1 |
| 4 | Minor | The negotiated-speed trigger for `cable.data_speed_limit` can never change the result | 1 |
| 5 | Minor | Vendor-ID fallback classifies LTE modems, Wi-Fi dongles and printers as Phone | 2 |
| 6 | Minor | CDC-NCM and RNDIS Ethernet adapters are classified Unknown, Serial or Wireless | 2 |
| 7 | Minor | Gaming mice with a macro keyboard interface are classified as Keyboard | 2 |
| 8 | Minor | Composite devices (class 0xEF) get the subtitle `Miscellaneous` | 2 |
| 9 | Minor | `--capture-sysfs` copies a USB printer's IEEE 1284 ID with its serial number | 3 |
| 10 | Minor | `--capture-sysfs` keeps the hostname of a Thunderbolt host-to-host peer | 3 |
| 11 | Minor | Capture docs claim a complete replay but omit that displays are not captured | 3 |
| 12 | Nit | Four token tables repeat the `wire_token()` methods of `crate::trust` | 3 |
| 13 | Nit | A comment points at a D-Bus module file that no longer exists | 1 |

Skipped: none. No finding needs a D-Bus interface change, an owner's decision, hardware or a deploy. Findings 1, 2 and 3 change values and leave keys out; names, members, signatures, keys and tokens stay.

Where the plan goes beyond or departs from the reviewed fixes (checked against the code at b567aae):

- **Finding 1, change signal.** The Devices6 change fingerprint reads the stored status and role, which both stay `Charging` / `Sink` across a role swap. Without a fix there, Devices6 would publish the right role but never announce the swap.
- **Finding 1, `charging` fallback.** The verdict producer, the CLI text and the CLI JSON all fall back to `charging_diag` when `charging` is `None`, so clearing `charging` alone would bring the wrong text back. One accessor replaces the three fallbacks.
- **Finding 1, CLI JSON.** `status` and `power` of `--json` follow the corrected values as well. `--json` is not the frozen Devices5 payload; that one is serialized from the struct, which stays unchanged.
- **Finding 1, empty ports.** Kernels report `[source] sink` on an empty port, so the helper requires something attached. An empty port keeps status `empty` and no `power` section.
- **Finding 2, known false.** The review omits the key whenever several ports have partners and no router links a connector. Without any USB4 link on the system the answer is still a certain `false`, so publish it; omit the key only when a USB4 link exists and cannot be tied to a port.

Ownership across the batch:

- **USB4 marking:** 261223-lio reports the same defect. **This plan owns the fix** (`Topology::usb4_active`, Devices6, the CLI, the docs in `src/thunderbolt.rs`). The Devices5 property `transport.usb4`, pushed in `src/sysfs/manager.rs`, stays system-wide on purpose, because Devices5 is frozen; 261223-lio should not change it either.
- Low-Speed devices with speed 0 and the double check in `SnapshotDiff::is_empty` belong to 261223-lio. Moving golden fixtures into `tests/fixture_builder.rs` belongs to 261223-lip.
- `depends_on`: 261223-lil moves the charging lines of the text views into one function and shows them in the tree too, and 261223-lim adds the golden `one_port_own_pd_node`, whose role this plan changes.
</objective>

<context>
@.planning/STATE.md
@AGENTS.md

Line numbers are from b567aae and will have moved. Find code by name.

- `src/summary/typec.rs`: `from_typec_port_in` (PDO inference, `sink_power_mw`, `sinking`, `s.charging`), `ucsi_contract_trust`, `distrusted_ucsi_reading` (feeds the latch).
- `src/output.rs`: `write_power_lines`, `sinking_typec_level`, `hidden_property` (filters CLI text and JSON; hidden keys stay in `properties` for Devices5), `device_json`, `first_class_name`.
- `src/sysfs/manager.rs`: `state_fingerprint_with`, `devices6_fingerprint`.
- `src/topology.rs`: `router_for_typec`, `tb_routers_in`, `system_has_usb4_link`.
- `DeviceSummary` struct literals: `src/summary/{typec,usb,thunderbolt}.rs`, `src/display.rs`.

Constraints for every task:

- Check each finding against the current code first. If an earlier item already fixed it, skip it and give the reason in the summary.
- Devices5 is frozen: no edit to `tests/dbus_interface.rs`, `DEVICES5_PROPERTY_KEYS` or a Devices5 doc comment. Doc comments on interface members of `src/dbus/v6.rs` are part of the introspection XML: leave them alone too.
- Never start, stop, restart or reinstall the `usbeehived` user service.
- `heavy` is a local wrapper that queues builds until the machine has room; without it, run the command bare. Use a 10-minute timeout. An output filter may strip cargo lines: rely on the exit status.
- Golden changes go in the commit that causes them: regenerate with `USBEEHIVE_UPDATE_GOLDEN=1` (that run fails on purpose), read every changed line, run again without it.
- Path-scoped conventional commits (`git commit -- <paths>`), US spelling, one commit per finding or tight group. Untracked files in the repo root and `.planning/` stay untracked.
- The full release gate runs once after the whole batch, not here.
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Power direction and contract of a Type-C port (findings 1, 3, 4, 13)</name>
  <files>src/summary/mod.rs, src/summary/typec.rs, src/dbus/v6.rs, src/dbus/v6/power.rs, src/sources.rs, src/verdict.rs, src/output.rs, src/sysfs/manager.rs, tests/battery_scenarios.rs, tests/dbus_v6_interface.rs, tests/golden.rs, tests/golden, CHANGELOG.md, .planning/specs/DBUS-V6-DESIGN-SPEC.md</files>
  <behavior>
    Finding 1 (write first, see it fail):
    - Extend `source_role_port_on_battery_is_not_on_battery_with_charger` (role `[source] sink`, PD node 5 V x 1.5 A, battery discharging): `charging` is `None` and there is no `charging` verdict. The struct fields `status`, `power` and `charging_diag` keep today's values. The second half (role swapped to sink) still warns.
    - Devices6 entry of the same tree: status `sourcing`, `power.role` `source`, `power.pdos` present, no `requested_mw`, `contract_mw`, `charger_max_mw`, and no `sources` label for those three.
    - Golden `dual_role_partner_sourcing`: tree and list have no `Charging in`, no charger maximum and no charging verdict; JSON has status `Sourcing`, role `Source`, 0 mW in and 0 mW contract.
    - Empty port with role `[source] sink`: status `empty`, no `power` section (existing test, unedited).
    - Two refreshes of one manager with the role swapped between them: the port is in `state_changed` and not in `changed`.
    Finding 3:
    - The Lenovo 65 W charger fixture in mode `1.5A`, without a battery and with one: 7_500 mW in, `contract_mw` 0, no active PDO, `charging_diag` `None`, no charging text containing `65W`. Mode `default`: 0 mW in.
    - With the battery held at its limit, the verdict is still `charge_limit_reached`.
    - `distrusted_ucsi_reading` is `None` for that port (unit test).
    Finding 4: every `cable_data_speed_limit_*` and `cable_speed_limit_*` test passes unedited.
  </behavior>
  <action>
    Finding 1. On `DeviceSummary` in `src/summary/mod.rs` add four documented public methods:

    - `is_sourcing`: the Type-C port has something attached (`is_connected`) and its `current_power_role` is `source`, ignoring case. The kernel role decides, because a dual-role partner publishes source PDOs while this machine powers it.
    - `live_status`: `Status::Sourcing` when sourcing, else `status`.
    - `live_power`: a `PowerSummary` with role `Source`, inbound power 0 and contract 0 when sourcing (outbound power kept), else `power`.
    - `charging_verdict`: `None` when sourcing, else `charging` with `charging_diag` as the fallback.

    State in the docs that `status`, `power` and `charging_diag` keep the frozen Devices5 values. Do not change those fields. Then switch the readers:

    - `src/dbus/v6.rs` `build_entry`: status token from `live_status`.
    - `src/dbus/v6/power.rs` and the `power` function of `src/sources.rs`: every use of `s.power` through `live_power`, and `charger_max_mw` only when not sourcing. Keep `pdos`: it states what the partner advertises.
    - `src/verdict.rs` `charging`, and both charging fallbacks in `src/output.rs`: `charging_verdict`.
    - `src/output.rs`: `write_power_lines` and the JSON `power` object from `live_power`, JSON `status` and `sinking_typec_level` from `live_status`, and `hidden_property` also hides `charger_max` on a sourcing port.
    - `src/summary/typec.rs`: hand `evaluate_with_battery` no PD port unless the port sinks, so the base verdict stays silent; reuse the existing `sinking` value.
    - `src/sysfs/manager.rs` `state_fingerprint_with`: for the Devices6 fingerprint use `live_status` and the `live_power` role; the Devices5 one keeps the fields.

    Add the golden scenario `dual_role_partner_sourcing` with a doc comment naming the case, and its name in `SCENARIOS`. A port that powers a partner without PDOs now reads role `source` too, where it read `dual_role`: status already said `sourcing`. In existing goldens this changes only `powerRole` in `one_port_own_pd_node.json`. Update the spec text of table 4.5 (a live source role comes before the capability) and the omission column of `power.requested_mw`, `power.contract_mw` and `power.charger_max_mw`.

    Finding 3. In `from_typec_port_in`, when `typec_current` is `Some`:

    - Skip the active-PDO inference block, and do not take an active PDO or a contract from the capabilities.
    - Leave `sink_power_mw` at 0 in the PD block. The later Type-C current branch sets it from the level for a port that is not the source, when the UCSI supply is online or the PD block already set the status to charging; its zero check goes.
    - Skip `ChargingDiagnostic::evaluate`, and hand `evaluate_with_battery` no PD port, since both would quote the charger's maximum. The battery rules still run through `port_has_charger`.
    - Return `None` from `distrusted_ucsi_reading`, so a 5 V reading without a contract is never latched against a later real one.

    Keep `charger_max` and the PDO list: they are the charger's claims. This corrects Devices5 values on such a port as well (`power_in_mw`, `contract_mw`, `active_pdo_index`, `charging_diag`); say so in the CHANGELOG.

    Finding 4. In the cable data-speed check keep the one comparison that decides (partner speed known and above the cable speed). Delete the second trigger, the helper that maps a link speed to a cable speed tier and that helper's threshold test. Replace the two long comments with one short note: a slow link alone does not implicate the cable (the Pixel 7 case), and a reserved cable speed is filtered out.

    Finding 13. In the comment above the `usb_device` property, refer to `DeviceSummary::id` for the id convention instead of the removed file.

    Add CHANGELOG `[Unreleased]` entries under Fixed for findings 1 and 3.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --all-features --lib && cargo test --all-features --test battery_scenarios --test typec_pd_scenarios --test dbus_interface --test dbus_v6_interface --test golden' && test "$(grep -c negotiated_cable_speed src/summary/typec.rs)" -eq 0 # [HEAD=13 EXPECT==0 @b567aae]</automated>
  </verify>
  <done>All behavior cases pass, the Major test was seen failing first, tests/dbus_interface.rs is unedited, and the only changed existing golden is `one_port_own_pd_node.json` (`DualRole` to `Source`).</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Per-port USB4 and device classification (findings 2, 5, 6, 7, 8)</name>
  <files>src/topology.rs, src/thunderbolt.rs, src/summary/mod.rs, src/summary/typec.rs, src/summary/usb.rs, src/summary/thunderbolt.rs, src/display.rs, src/usb.rs, src/dbus/v6/typec.rs, src/output.rs, src/sysfs/manager.rs, tests/dbus_v6_interface.rs, CHANGELOG.md, .planning/specs/DBUS-V6-DESIGN-SPEC.md</files>
  <behavior>
    Finding 2, `Topology::usb4_active(port)`:
    - Host generation 4 with a connector link to `port0`, dock generation 4 behind it, partners on both ports: `Some(true)` for port0, `Some(false)` for port1.
    - Same with a generation 3 dock, or a generation 3 host: `Some(false)`.
    - No connector links, USB4 link present: `Some(true)` with exactly one partner, `None` with two.
    - No USB4 link on the system: `Some(false)`, whatever the number of partners. Port without a partner: `None`.
    - Devices6 on the first tree: `typec.usb4_active` true and false; the CLI list prints `USB4 link` once. `transport.usb4` stays in `properties` of both ports.
    - Plugging the dock into port0 puts port0 but not port1 into `state_changed`.
    Classification:
    - Not Phone: 0e8d:7612 with FF/FF/FF bound to `mt76x2u`; a 12d1 modem with FF/FF/00 bound to `option`; a 19d2 modem with FF/FF/FF and no driver; a 04e8 printer with 07/01/02 and an unbound FF/FF/FF (Printer).
    - Phone: 04e8 with one unbound FF/FF/00 interface. The Pixel, Cat S61, iPhone and Canon tests pass unedited.
    - NetworkWired: 02/0D bound to `cdc_ncm`; 02/0D without a driver; 02/02/FF and E0/01/03 bound to `rndis_host`; FF bound to `aqc111`. CDC ACM stays Serial, E0/01/01 stays Bluetooth.
    - Mouse: interface 0 = 03/01/02, interface 1 = 03/01/01. The reverse order stays Keyboard.
    - Class 0xEF with interfaces 0E, 0E, 01, 01, 03 and vendor 046d: subtitle `Logitech · Video, Audio, HID`; without iProduct the headline names the functions, not `Miscellaneous`. Class 0x09 still reads `Hub`.
  </behavior>
  <action>
    Finding 2. Add `Topology::usb4_active(&self, port) -> Option<bool>` with the rules above. With a connector link on any host router, true needs a router from `router_for_typec` that supports USB4 and a USB4 host in its domain (a generation 3 host cannot drive USB4). Store the result at build time in a new `DeviceSummary` field `usb4_active: Option<bool>`, `#[serde(skip)]` and documented like `tb_route`; every other builder sets `None`. `src/dbus/v6/typec.rs` publishes the key from the field and leaves it out for `None`; build the summary of its existing topology test with the context. In `src/output.rs`, `hidden_property` hides `transport.usb4` unless the field is `Some(true)`. In `src/sysfs/manager.rs` the Devices6 fingerprint leaves `transport.usb4` out and includes the field; leave the property itself and the Devices5 fingerprint as they are, and note there that the property is the frozen system-wide signal. Correct the doc of the system-wide USB4 check in `src/thunderbolt.rs` and `src/topology.rs`: the kernel can tie a router to a port through `usb4_port<N>/connector`, and this function is the fallback for kernels that do not. Update the omission column of the spec row `typec.usb4_active`.

    Finding 5. In the vendor-ID fallback of `is_phone`, PTP counts as before; a vendor interface counts only as Android MTP: class FF, subclass FF, protocol 00 and no driver bound, since MTP is handled in user space. Say that in the comment. The rule for PTP next to a vendor interface stays.

    Finding 6. Move the `ETHERNET_DRIVERS` check in `classify_usb` ahead of the interface scan, after the security-key and phone checks. Add `cdc_ncm` and `aqc111` to the list and map CDC subclass 0x0D to `NetworkWired`. Leave the serial driver check where it is.

    Finding 7. Replace the keyboard and mouse flags with the class of the first HID interface whose protocol is 01 or 02.

    Finding 8. Add `UsbDevice::function_class_names(&self) -> Vec<String>` in `src/usb.rs`: for device class 0x00, 0xEF or 0xFF the distinct interface class names in order, without `Composite` and hex fallbacks; otherwise the name of the device class. Use it for the type text in `from_usb_device_in` and, first entry only, in `first_class_name` of `src/output.rs`.

    CHANGELOG `[Unreleased]`, Fixed: the per-port USB4 fact, the classification changes, and the 0xEF subtitle. Say that device class, icon, subtitle and the headline of a device without iProduct change on both D-Bus interfaces, as with FIX-05. No existing golden may change in this task.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --all-features --lib && cargo test --all-features --test dbus_interface --test dbus_v6_interface --test usb_enumeration --test net_adapters --test golden' && test "$(grep -c system_has_usb4_link src/dbus/v6/typec.rs)" -eq 0 # [HEAD=1 EXPECT==0 @b567aae]</automated>
  </verify>
  <done>All behavior cases pass, `git diff --stat` for this task shows no file under tests/golden/, and tests/dbus_interface.rs passes unedited.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Capture privacy, capture docs and trust tokens (findings 9, 10, 11, 12)</name>
  <files>src/sysfs/capture.rs, src/sysfs/thunderbolt.rs, src/main.rs, src/dbus/v6/trust.rs, tests/capture.rs, README.md, AGENTS.md, CHANGELOG.md</files>
  <behavior>
    - New test in `tests/capture.rs`: a printer (interface 07/01/02 bound to `usblp`) with an `ieee1284_id` file holding `SN:PRN-SECRET-1`, and an XDomain peer whose `device_name` is `alices-laptop`. After a capture no file in the destination, `usbeehive-reference.json` included, contains either string, and no `ieee1284_id` exists.
    - Unit test in `src/sysfs/capture.rs`: the peer's `device_name` is gone and counted as stripped, a normal router keeps its `device_name`, and the replay lists the peer with the generic headline.
    - The interface directory in the capture holds only the four descriptor files, the `driver` link and hub port directories. The existing round-trip and whitelist tests pass unedited.
    - `trust.rs` token test: literal strings for all 5 states, 9 flag codes, 2 severities and 2 kinds.
  </behavior>
  <action>
    Finding 9. In `usb_interface`, copy only `bInterfaceNumber`, `bInterfaceClass`, `bInterfaceSubClass` and `bInterfaceProtocol`, listed in a constant whose doc says why it is a whitelist: class drivers add attributes there, such as the printer driver's `ieee1284_id`. Go through the same entry listing as `files`, so only regular files are copied and no symlink is followed. The `driver` link and the hub port directories stay as they are.

    Finding 10. Make `is_xdomain_peer` in `src/sysfs/thunderbolt.rs` `pub(super)`. In `Walker::thunderbolt`, for such an entry also strip `device_name`: Linux fills it with the other computer's hostname. The strip count and the reference JSON follow by themselves.

    Finding 11. State in the module docs and the `capture_into` docs of `src/sysfs/capture.rs` that `class/drm` is not copied either, next to the `class/net` exception: an EDID carries the monitor's serial number, so a replay has no display entries and no display verdict. The module docs also stop claiming a copy of everything the enumerators read. Add the hostname and the printer ID to its Privacy section and to the `stripped` doc where they apply. Say the same, shortly, in the README paragraph on `--capture-sysfs`, in the option's help text in `src/main.rs`, and in the capture paragraph of `AGENTS.md`.

    Finding 12. In `src/dbus/v6/trust.rs` call `wire_token()` on the state, code, severity and kind, delete the four local token functions and turn the comparison test into the literal assertions above. Adjust the module doc: the explicit matches live in `crate::trust`.

    CHANGELOG `[Unreleased]`, Fixed: findings 9 and 10, with the advice to check captures shared earlier for `ieee1284_id` and a peer's `device_name`. Run `cargo fmt --all`.
  </action>
  <verify>
    <automated>heavy sh -c 'cargo test --all-features --lib && cargo test --all-features --test capture --test dbus_v6_interface' && test "$(grep -c 'class/drm' src/sysfs/capture.rs)" -ge 1 # [HEAD=0 EXPECT>=1 @b567aae]</automated>
  </verify>
  <done>All behavior cases pass, and the capture docs, the README, the help text and AGENTS.md name the display and network exceptions.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Local sysfs to a shared capture | Attributes that identify a person or a unit can leave the machine in a public issue |
| Daemon to D-Bus clients | Live clients rely on the published Devices5 and Devices6 contracts |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261223-lin-01 | Information disclosure | `usb_interface` in `src/sysfs/capture.rs` | medium | mitigate | Whitelist of four descriptor files; test searches the whole capture for the printer serial |
| T-261223-lin-02 | Information disclosure | `Walker::thunderbolt`, XDomain peer | medium | mitigate | `device_name` stripped for peers; the same test searches for the hostname, reference JSON included |
| T-261223-lin-03 | Tampering | Published D-Bus contract | medium | mitigate | Values and omitted keys only; `tests/dbus_interface.rs` and the introspection test pass unedited |
</threat_model>

<verification>
Once, after Task 3:

- `heavy sh -c 'cargo fmt --all --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test --no-default-features'`
- `heavy sh -c 'RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features'`, since public methods and docs were added
- `heavy scripts/dbus-smoke.sh` (private bus), since `src/dbus/` changed
- `git diff --name-only <commit before Task 1>..HEAD -- tests/dbus_interface.rs` prints nothing
- `git status --short` lists only files that were untracked before the plan started
</verification>

<success_criteria>
- All 13 findings are fixed, or skipped in the SUMMARY because an earlier item already fixed them.
- Devices6, its `sources` labels, the CLI text, the CLI JSON and the charging verdict agree on the power direction of every port.
- No D-Bus name, member, signature, key or token changed.
</success_criteria>

<output>
Create `261223-lin-SUMMARY.md` in this plan's directory when done.
</output>
