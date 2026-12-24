# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.15.0] - 2026-12-24

### Fixed

- **A phone or power bank the laptop charges no longer reads as a charger.**
  Such a partner publishes source profiles of its own, so its port showed
  "Charging in: up to 7.5W" and a charging verdict while the power flowed
  out. The kernel's power role now decides. Devices6 publishes status
  `sourcing` and `power.role` `source` without `requested_mw`,
  `contract_mw` and `charger_max_mw`, announces a role swap in
  `DevicesChanged`, and sends no charging verdict; the CLI and `--json`
  follow. `--list` and `--report` head the profiles of such a partner
  "Partner's source profiles" instead of "Charger profiles". A port that
  powers a partner without profiles reads role `source` too, where it read
  `dual_role`. Devices5 keeps its values. The library has
  `DeviceSummary::is_sourcing`, `live_status`, `live_power` and
  `charging_verdict`.
- **A USB PD charger without a contract no longer reads as 65 W.** While a
  port still runs on the Type-C current level (`power_operation_mode`
  `default`, `1.5A` or `3.0A`), its 5 V supply was taken for a contract, or
  the charger's maximum for the charging power. It now reports that level,
  7.5 W at 1.5 A, with no contract, no active profile and no "Charging at up
  to 65W". This corrects Devices5 too: `power_in_mw`, `contract_mw`, the
  active profile index and `charging_diag`, and on a port that powers its
  partner the status and role.
- **Only the port with the USB4 dock reports a USB4 link.** Every port with a
  partner did once any USB4 link was up, a charger's too. Devices6
  `typec.usb4_active` and the CLI's "USB4 link" line now follow the kernel's
  link between a router and its port. Where several ports are in use and the
  kernel publishes no such link, or none for the dock's own port, the key is
  left out. `--json`, like Devices5, keeps the system-wide `transport.usb4`
  on every port with a partner. The library has `Topology::usb4_active` and
  `DeviceSummary::usb4_active`.
- **More USB devices are classified for what they are.** MediaTek Wi-Fi
  dongles, Huawei and ZTE LTE sticks and Samsung printers no longer read as
  phones; NCM and RNDIS Ethernet adapters, and Aquantia ones, read as wired
  network; a gaming mouse with a macro keyboard interface reads as a mouse.
  The device class and icon change on both D-Bus interfaces.
- **Webcams and other composite devices list their functions** instead of
  `Miscellaneous`: a device of class 0xEF now reads `Logitech · Video, Audio,
  HID`. The subtitle, and the headline of a device without a product string,
  change on both D-Bus interfaces. The library has
  `UsbDevice::function_class_names`.
- **`--capture-sysfs` no longer copies a printer's serial number or another
  computer's name.** The IEEE 1284 ID of a USB printer usually holds its
  serial number, and the name of a computer connected by a Thunderbolt cable
  is its hostname; both were in the capture. If you shared a capture, look in
  it for `ieee1284_id` files and for the `device_name` of a Thunderbolt peer
  (a directory with a `maxhopid` file). The docs now also say that displays
  are not captured.
- **usbeehived starts again at every graphical login.** The user unit was
  only wanted by `default.target`. A GNOME logout stops the daemon (it
  exits cleanly, so `Restart=on-failure` leaves it down), and the systemd
  user manager, with `default.target`, outlives the logout, so the next
  login started nothing and usbee's "Start and enable at login" looked
  broken. The unit that `usbeehived --install-service` writes, and the
  reference `systemd/usbeehived.service`, are now also wanted by and
  ordered after `graphical-session.target`; `default.target` stays for
  headless and CLI use, and the daemon is not stopped with the session.
  Existing installs must re-run `usbeehived --install-service` and then
  `systemctl --user reenable usbeehived` (or press usbee's "Start and
  enable at login" again) so the new `graphical-session.target.wants`
  symlink is created, and `systemctl --user restart usbeehived` so the new
  version replaces the running one.
- **A USB 2.0 phone or headset no longer gets its cable blamed.** A USB
  2.0-only device at 480 Mbps behind a USB 2.0 charging cable on a faster
  port drew the yellow "the cable's e-marker caps it at 480 Mbps", although
  a faster cable would change nothing. The data link now names the device
  as the limit, without a warning. Devices6 sends `device_limit` where it
  sent `cable_limit` or `unknown_cable` for such devices, with
  `device_max_mbps` 480; the tokens are unchanged. The cable still counts as
  proven at its rated speed.
- **Passive 40 Gbps cables on 80 Gbps links are fine.** Thunderbolt 5 and
  USB4 version 2 run 80 Gbps over existing passive 40 Gbps cables, but the
  cable was reported as contradicting its e-marker. An active 40 Gbps cable
  on such a link still is.
- **Two-battery laptops name the right charging state.** The charge
  behavior now comes from the battery that sets the shown status, so a
  battery set to `force-discharge` reads as charging on hold instead of
  "Charger connected but running on battery".
- **A misbehaving dock keeps its fault hint.** The re-enumeration count was
  lost when the dock's linked USB device dropped for longer than one refresh
  or the kernel linked its other half (USB 2 or SuperSpeed) instead. It now
  lasts as long as the dock stays attached.
- **A bad cable fingerprints file is reported.** `usbeehive` and
  `usbeehived` print one line on stderr when the file cannot be read, is
  over 4 MiB or is not a JSON list, and when
  `$USBEEHIVE_CABLE_FINGERPRINTS` names a file that does not exist. They
  still carry on without the names, with an unchanged exit status.
- **Closed pipes and output errors read as such.** `usbeehive | head -1`
  ends quietly with exit status 0 (`--watch` too), and any other output
  error, such as a full disk, prints `usbeehive: <error>` with status 1
  instead of Rust debug text.
- **A mistyped `--sysfs-root` is an error.** A path that is not a directory
  prints `usbeehive: sysfs root <path> is not a directory` and exits with
  status 2, also with `--capture-sysfs`. It used to look like a machine
  without USB devices.
- **`usbeehive --raw` shows the raw attributes.** It did nothing in the
  default tree view. It now implies `--list` unless `--json` is given, and
  `--raw --tree` is refused.
- **The tree says when nothing is plugged in.** With only empty root hubs
  (a virtual machine, a server) it printed a bare speed legend; it now
  prints `No USB devices found.` like `--list`.
- **The default view shows the charging verdict** under each USB-C port,
  such as "Charger connected but running on battery". Only `--list` and the
  JSON had it.
- **USB tethering no longer reads "no Ethernet link".** An adapter whose link
  is up but whose driver reports no speed shows "Ethernet link up" in the
  tree.
- **`--list` explains a slow USB link in words.** It printed the verdict as
  `Link vs capability: Degraded`; it now prints the sentence and the advice
  the JSON carries, such as "Linked at 480 Mbps — below the 5 Gbps this
  device needs".
- **`--list` reports an overloaded bus-powered hub.** When its devices
  declare more current than the hub can offer, a "Hub power" line says so.
  Only Devices6 had this finding.
- **The text views print words instead of machine tokens**: `USB Power
  Delivery` for `usb_power_delivery`, `yes` / `no` for the Ethernet carrier,
  and the name of a linked device or port instead of its id. The capable
  speed is no longer listed twice. The JSON keeps the tokens.
- **A power sink device is no longer called a "Passive Cable".** A USB-C
  partner with UFP product type 3 now reads "Power Sink Device" in the CLI,
  the report and the subtitle that both D-Bus interfaces publish as display
  text. The Devices6 `partner_ufp_type` tokens are unchanged.
- **Variable and battery charger profiles show their voltage range**, such as
  `5.0-20.0V`, instead of only the minimum, and a battery profile no longer
  shows `0.00A`.
- **A laptop's own USB-C port is no longer shown as a charger.** With one port
  and one USB Power Delivery node, usbeehive took that node for the
  partner's even when the kernel did not link it. Some kernels publish only
  the port's own capabilities there, so a USB stick read as a charger
  ("Charging in: up to 15W") and an empty port listed charger profiles. A
  node now needs the kernel's partner link or a parent port number.
- **Watts read the same everywhere.** The cable report cut `2.5W` to `2W`
  and `0.5W` to `0W`, and the charger profiles rounded `7.5W` to `8W`. Both
  now print whole watts bare and any other figure with one decimal, like the
  rest of the CLI, through the new `power::watts_label`. The charging and
  cable trust verdicts, in the CLI and Devices6, and the CLI's "Charger max"
  line cut `7.5W` to `7W` and now follow. The Devices5 strings and the
  `charger_max` property in `--json` keep whole watts.
- `UsbDevice::power_label` labels amps as `A`; it printed 1500 mA as
  `1.5 W`.
- USB vendor IDs 0x2D01 and 0x1022 are no longer named Google and AMD. The
  first is an Android accessory product ID, the second AMD's PCI vendor ID.
- **usbeehived has the device list ready when it appears on the bus.** It
  took its bus name before the first enumeration, so a client that listed on
  name-appeared, as usbee does, could get no devices until the next hotplug.
  `Generation` is now 1 from the start. A device plugged in while the daemon
  starts is still signaled.
- **A second usbeehived no longer takes the name from the running one.** It
  exits with an error that says how to stop the other. Before, stopping the
  second one left no daemon on the bus. While a hand-started daemon runs,
  the user service now fails and retries until that one stops.
- **usbeehived exits with status 1 when its hot-plug thread fails or
  panics**, so the unit's `Restart=on-failure` restarts it. It used to exit
  with 0, as after a clean stop.
- **A D-Bus `Refresh` right after replugging a dock raises no false fault.**
  Only the hot-plug loop applied the waiting Type-C partner events; now
  every refresh does. `dbus::State::set_fault_notes` is new for this.
- **`usbeehived --install-service` handles any binary path.** A path with a
  space or a percent sign gave a unit that could not start; it is now quoted
  and escaped. A path systemd cannot run at all (quotes, backslashes,
  control characters) is refused before anything is written. After an update,
  the printed steps restart the daemon; they used to leave the old version
  running.
- The daemon's log escapes control characters in device names and verdict
  texts, as the CLI does.
- **Low-Speed keyboards and mice show their speed.** The kernel reports it as
  `1.5`, which was read as no speed at all, so every such device said
  "Unknown speed". It now reads `Low Speed 1.5 Mbps`. For clients, `speed`
  and `linkSpeedMbps` in the CLI JSON and `link_speed_mbps` on Devices5 go
  from 0 to 2, `link.speed_mbps` on Devices6 from absent to 2 (these fields
  hold whole Mbps), and `transport.usb2` appears. Such a device on a USB-C
  port is named as its own limit (`device_limit`); no cable is blamed.
- **A crafted capture can no longer hang `--sysfs-root`.** An attribute of the
  tree that linked to `/dev/zero` was read until memory ran out, and one that
  linked to a named pipe blocked. Only regular files of up to 64 KiB count as
  attributes now; anything else reads as missing.
- **A USB 3 dock on a USB-C port is judged by its SuperSpeed link.** The kernel
  links both halves of a dock to the port, and usbeehive took the USB 2 one,
  so a working dock read "Data link 480 Mbps", slower than every known part
  supports, or had its cable blamed. The port now joins the fastest half that
  came up; one that came up only at USB 2 speed is still reported. For
  clients, `usb_device` on Devices5 and `topology.usb_device_id` on Devices6
  name the SuperSpeed half, and `topology.typec_port_id` and the data-link
  verdict move to its entry. The library has `TypeCPartner::usb_names`.
- **Each USB-C port shows the voltage of its own supply.** The kernel numbers
  the UCSI supplies within their controller but the ports across all of them,
  so on a machine with a second Type-C controller a port could show its
  neighbor's voltage. A port now takes the supply of its rank within its
  controller. Controllers without an ACPI name (`pmic_glink`, I2C) are matched
  too, which no machine at hand could confirm.
- **Sink power profiles carry their current and power.** The kernel names them
  `operational_current` and `operational_power`, which were not read, so what
  a partner asks for as a sink read 0 A and 0 W. This changes
  `PowerDeliveryPort::sink_capabilities` in the library and in both
  interfaces' `SnapshotJson`; the CLI does not show sink profiles.

### Added

- `fingerprints::check`: why the cable fingerprints file in use gives no
  names, as one line (`cli` or `dbus` feature).
- `usbeehive --json`: a `hubPower` object (`code`, `severity`, `summary`,
  `detail`) on a bus-powered hub with devices attached. No existing key
  changes.
- `pd::ProductType::Psd`: the power sink device, as a partner's product type.

### Changed

- The published crate holds only the sources, tests, examples, the systemd
  unit, the README, the changelog and the license files. Planning files, CI
  files and `AGENTS.md` are no longer packed, which cuts more than half of
  the download.

## [0.14.0] - 2026-12-09

### Changed

- **zbus 6 (breaking for the `dbus` feature).** The `dbus` module and
  `usbeehived` move from zbus 5.13 to 6.6. The interface types implement
  zbus 6's traits and the wire types derive zbus 6's `Type`, so a library
  user of the `dbus` feature needs zbus 6 too. zbus 6 dropped its blocking
  API: the daemon and the `dbus_client` example drive the async one through
  `zbus::block_on`. The D-Bus interfaces themselves are unchanged.
- **MSRV is Rust 1.89** (was 1.85), the minimum zbus 6 needs.
- Dependencies refreshed (`serde` 1.0.230, `uuid` 1.29.3); zbus 6 drops
  `zvariant`, `zbus_names`, `async-io` and their runtime crates from the
  tree in favor of its built-in `zruntime`.

## [0.13.1] - 2026-12-09

### Added

- **`bandwidth_sensitive` fact on Devices6 `data_rate` verdicts.** Verdicts
  with code `below_capability` or `degraded` carry the optional fact
  `bandwidth_sensitive` (`b`): `false` when every interface of the device
  is audio (0x01) or HID (0x03), so the slower link costs it no function,
  `true` when any other interface class is present, and absent when the
  interface classes cannot be determined. The fact is additive: codes,
  severities and culprits are unchanged, and older clients ignore it.
- `UsbDevice::bandwidth_sensitive()`: the same rule as a library method,
  computed from the interfaces already read from sysfs.

### Changed

- Devices6 `SchemaVersion` is `2` (was `1`): the `bandwidth_sensitive`
  fact is the interface's first additive revision.

## [0.13.0] - 2026-12-08

### Wire and JSON-visible changes

What a Devices5, Devices6, `--json` or SnapshotJson consumer sees change.
`org.usbeehive.Devices5` keeps its name and introspection; the new
`org.usbeehive.Devices6` is served next to it. Every item is detailed below.

- `cable_max_power` / `maxWatts` / `max_watts`: delivery capped at 48 V,
  240W only with the e-marker's EPR bit, else 100W; PD 2.0 cables no longer
  read 150W (FIX-01, FIX-02). An SPR cable on an EPR charger now raises the
  `CableLimit` diagnostic (FIX-02).
- `cable.trust.reserved_bits` fires only on PD 3.x passive bits 8..7;
  active USB4 and PD 2.0 cables lose the false flag (FIX-03).
- `cable_speed` / `cable_current` read `Reserved` for reserved encodings;
  new value-bearing key `cable.decode_warning` (FIX-04).
- `cable_speed` USB4 labels name the Thunderbolt class; `subtitle` names
  `USB Host` / `Power Brick` partners (FIX-05).
- Type-C `product_id` (Devices5, CLI JSON `productId`, model identities) is
  the PD Product VDO PID, no longer bcdDevice or 0 (FIX-06).
- Kernel-active cables stay active; VPDs no longer show cable ratings; new
  flag key `cable.vpd` (FIX-07).
- `transport.dp_altmode` / `transport.tb` fire only for an entered altmode;
  new flag keys `transport.dp_advertised` / `transport.tb_advertised`;
  `TypeCPartner.altmodes` is populated on real hardware (FIX-08).
- Text output escapes control and bidi characters; JSON unchanged (FIX-09).
- The `cable.trust.zero_vid` CLI line is a hedged note; key and value
  unchanged (FIX-10).
- New SnapshotJson fields: `TypeCCable.pd_revision`; `CableInfo`
  `max_vbus_volts`, `epr_capable`, `vdo_layout`, `decode_warnings`,
  `classification`, `vpd`; reserved speeds/currents serialize as
  `{"Reserved": n}` (FIX-01, FIX-04, FIX-07).
- `org.usbeehive.Devices6` is served on `/org/usbeehive/Devices` next to
  Devices5, same bus name and path (WIRE-04).
- New CLI / JSON properties `topology.hub_depth_raw` and
  `topology.hub_depth_external` (list labels "Hubs above", "External hubs
  above") on USB devices and hubs (MODEL-06).
- New CLI / JSON properties `usb_link_limited_by` ("Limited by") and
  `usb_link_companion_missing` (yellow flag) on a SuperSpeed device stuck at
  480 Mbps behind a USB 2.0 hub, or behind a hub whose SuperSpeed half did
  not come up (FIX-11).
- `dataRate` (`DataRateAssessment`) gains `culprit`, `limiting_hub_id`,
  `limiting_hub_mbps` and `companion_missing` in `--json` and SnapshotJson
  (FIX-11).
- The `Degraded` data-rate `detail` (Devices5 `usb_link_detail`, CLI, JSON)
  names the limiting hub, or the missing SuperSpeed link of the hub above,
  instead of suggesting another port or cable; `BelowCapability` text is
  unchanged (FIX-11).
- Devices5 entries pass through an explicit allowlist of the 54 property
  keys Devices5 already sent, so new model properties (hub depth, `Limited
  by`, …) never reach Devices5. No Devices5 value changes today (MODEL-04).
- Devices5 `Refresh` still returns the entry count and emits no Devices5
  signal, but now sends the Devices6 `DevicesChanged` / `VerdictChanged`
  signals for the transitions it consumed; Devices6 `Refresh` sends both
  interfaces' signals (WIRE-04).
- Devices6 gains a `network` section on a USB Ethernet adapter's entry
  (`ifname`, `speed_mbps`, `duplex`, `carrier`, `operstate`,
  `rx_errors_count`, `tx_errors_count`, `adapter_max_mbps`) and
  `verdicts.network` with the codes `usb_link_limits` (NET-01) and
  `below_adapter_maximum` (NET-02).
- `Features` gains `network` and `verdict:network`, and `ethtool` in builds
  with the `ethtool` feature (NET-01, NET-02).
- A USB Ethernet adapter's entry gains `network` data in SnapshotJson (both
  interfaces) and `--json`, and `net.*` CLI properties (NET-01).
- Devices6 `DevicesChanged` `changed` now also fires when an adapter's
  Ethernet carrier or speed changes or its interface is renamed; Devices5
  is unchanged (NET-01).
- A PPS source PDO without `maximum_power` reports its power from its
  maximum voltage, capped when power limited (`power_mw` / `powerMW` and
  the PDO line can change; `charger_max` stays the highest fixed PDO, and
  is the highest PDO only without a fixed one); on a UCSI port whose charging
  battery takes more power than the PDO the live voltage points at, no PDO
  is active, `contract_mw` is 0, `pd_contract` is absent and the charging
  verdict no longer claims that contract (CHG-02).
- Devices6 `typec_port` entries carry a `battery` section while a system
  battery exists: `battery.name`, `battery.status`, `battery.capacity_pct`,
  `battery.charge_end_threshold_pct`, `battery.charge_behaviour`,
  `battery.charge_type` and `battery.ac_online` (absent fact, no key;
  unmapped kernel value, `unknown`). `Features` gains `battery` (CHG-01).
- The Devices6 `charging` verdict family gains `battery_full`,
  `charge_limit_reached`, `firmware_charge_limit`, `charging_on_hold`,
  `not_charging` and `on_battery_with_charger`, with the facts
  `battery_status`, `capacity_pct`, `charge_end_threshold_pct`,
  `charge_behaviour`, `charge_type`, `charger_max_mw` and `requested_mw`.
  The battery codes speak only for a port that sinks, never for one that
  powers a dual-role partner (a phone that also publishes source
  capabilities). In `usbeehived` and `--watch`, `on_battery_with_charger`
  appears only after the condition has held for 5 s; one-shot `usbeehive`
  reports it at once (CHG-02, CHG-03).
- New `--json` and model (CLI SnapshotJson) fields on Type-C summaries:
  `battery` (the system battery, with `charge_power_mw` while it charges)
  and `charging` (the battery-aware charging diagnostic), each omitted when
  absent. Devices5 `SnapshotJson` clears both and stays byte-identical
  (CHG-01, CHG-02).
- CLI and Devices6 charging text say the charger "offers" its power and
  drop the "often a battery charge limit or thermal policy" hedge; the
  battery codes explain a small draw instead. The `hub_power` detail says
  it sums the children's declared maxima (bMaxPower), not their draw. No
  verdict, CLI line or golden says UCSI figures are delivered or measured
  (CHG-04).
- A Devices6 `DevicesChanged` kind `changed` fires for a battery status,
  end threshold, charge behaviour, charge type or AC online change on a
  Type-C entry; a capacity tick or a charge-power reading alone fires
  nothing. Devices5 strings, keys, battery-free values and signals are
  unchanged by the battery's status, capacity, limits and settings
  (CHG-03). Its charge power is the exception, on affected UCSI hardware
  only: a charging battery that proves the port's UCSI voltage wrong
  changes the Devices5 `active_pdo_index`, `pd_contract`, `charging_diag`
  (for example "Contract limited to 15W" becomes "Charging at up to 65W")
  and `power_in_mw`, and a charge power crossing the inferred PDO's power
  sends a Devices5 `DeviceChanged`.
- Connected external monitors are entries with `drm:` ids
  (`drm:card1-HDMI-A-1`) and category `display` in `--list`, the tree (a
  "Displays" block after the USB tree), `--json` (a `display` object with
  connector, EDID facts, top mode, `tileSize` on a tiled monitor, live mode
  status and a `verdict`) and
  Devices6. Devices5 never lists, counts, serializes or signals them
  (DISP-02).
- Devices6 gains the `display` section, `topology.via` on a monitor joined
  to its Type-C port, `typec.dp_lanes` / `typec.dp_pin_assignment`, the
  `display` verdict family, the `not_live` live-mode status (table 4.35) and
  the `Features` names `display`, `verdict:display` and, when built with
  it, `drm` (DISP-01..03, LINK-09).
- New CLI / JSON properties `transport.dp_lanes` and
  `transport.dp_pin_assignment` on a Type-C port with an entered
  DisplayPort altmode; Devices5's frozen key allowlist leaves them out.
  Like every `transport.*` key they join the Devices5 change fingerprint,
  so a pin change fires Devices5 `DeviceChanged` on the port (LINK-09).
- Devices6 `thunderbolt_device` / `thunderbolt_peer` entries (`tb:<route>`)
  for every non-host Thunderbolt / USB4 router and XDomain peer, with
  `link.rx_lanes`, `tx_lanes`, `rx_lane_speed_mbps`, `tx_lane_speed_mbps`,
  `tb_generation`, `tb_class`, `xdomain`, `authorized` and
  `topology.tb_route`, `tb_depth`, `parent_id`. Devices5 is unchanged: every
  Devices5 list, count, `SnapshotJson` and signal filters `tb:` entries out
  (LINK-01).
- Devices6 `topology.via` (`tb:<route>`) on a Type-C port joined to a
  Thunderbolt router, and `link.host_max_mbps` / `link.cable_max_mbps` on the
  entry a port's data link is published on (LINK-02, LINK-03).
- New Devices6 verdict families `data_link` and `cable_trust`. `Features`
  gains `thunderbolt`, `verdict:data_link`,
  `verdict:cable_trust`, and `usb_ids` / `cable_fingerprints` when the
  daemon loaded those files (LINK-02..LINK-08).
- Devices6 `trust.state` is graded (`proven`, `clean`, `noted`, `warned`,
  `not_read`) and `trust.flags` carry `code`, `severity` (`note` /
  `warning`) and `kind` (`trust` / `decode`), including the PD 3.x
  conformance codes and the warning-level `epr_contradiction` (LINK-04,
  LINK-05).
- New Devices6 cable keys `epr_capable`, `plug_type`, `latency_max_ns`,
  `emarker_chip_vendor` (replaces `vendor` for an e-marker chip maker's VID),
  `vendor_source` and `fingerprint_name`; new identity keys
  `identity.vendor_source` and `identity.xid`. `identity.vendor` /
  `cable.vendor` now prefer the system `usb.ids` name over the built-in
  table (LINK-04, LINK-06..LINK-08).
- CLI `--json`: `tb:` entries with a `thunderbolt` object; a `dataLink`
  object on the Type-C port (or on a `tb:` entry no port shows);
  `typec.thunderboltRoute`; a `trust` object (`state`, `code`, `flags`,
  `provenSpeedMbps`, `provenPowerMW`, `cableMaxMbps`) and
  `cable.emarkerChipVendor`. When a port has a trust report, its
  `properties` array drops `cable.trust.*`, `cable.decode_warning` (and
  `cable_vendor` for a chip maker's VID), like the text views. Devices5 and
  SnapshotJson keep those keys.
- A PD 3.x Cable VDO whose latency field is the reserved 0 raises a
  `reserved_latency` decode warning, so such a cable reads "warned"
  (LINK-04). The synthetic cable goldens now use a realistic 1 m latency;
  `zero_vid_cable` and `reserved_values_cable` are the two goldens that pin
  the reserved value.
- Devices6 `DevicesChanged` is one event per group: entries that changed in
  one refresh fold under their topmost changed ancestor, and a USB 3 dock's
  two bus trees (SuperSpeed hub and USB 2 companion) and the Type-C port it
  is plugged into are one group. A replug inside the settle window is one
  `kind` `reconnected` event whose `detail.previous_ids` lists each member's
  id before (parallel to `members`; different ids when the dock came back on
  new bus numbers). Inside the suspend and resume window every event carries
  `reason` `resume` and `notable` false (LIVE-01). Thunderbolt entries
  group under their parent router or the Type-C port they are attached
  through, and a monitor under the Type-C port it is joined to; a USB
  Ethernet adapter behind a dock is a USB entry and groups with the dock.
- New verdict family `fault` (LIVE-02): `over_current` (`warning`, fact
  `over_current_count`) and `reenumerated` (`notice`, fact
  `reenumeration_count`), culprit `unknown`, hedged fixed wording. A `fault`
  verdict is only raised, never `cleared`: it goes with the entry, or with
  the partner on a Type-C port. New kernel keys `kernel.over_current_count`
  (USB entries whose hub port has a readable counter) and
  `kernel.reenumeration_count` (Type-C ports with a partner, counting
  re-enumeration events: a dock whose devices renumber together is one);
  `Features` lists `verdict:fault`. Fault hints appear only in the daemon;
  the one-shot CLI and `--json` never show them.
- `usbeehived` waits about 1.5 s (was 500 ms) after the last uevent before it
  refreshes, so after a hot-plug its signals arrive about a second later. The
  5 s cap on a steady burst is unchanged; the library `WatchConfig` default
  stays 500 ms.
- New JSON field `usb_device.over_current_count` (the hub port's lifetime
  `over_current_count`) in SnapshotJson and the model JSON, absent without a
  readable port counter. Devices5 is unchanged: no new key, no new signal.
- New Devices6 key `power.contract_trusted` (`b`): `true` when the UCSI
  operating point is trusted, `false` when the summary distrusts it (then
  `requested_mw`, `contract_mv` and `requested_ma` are omitted), absent
  without a UCSI reading. The summary distrusts a reading that a charging
  battery proves wrong, and an unconfirmed vSafe5V reading (5 V while the
  charger offers 9 V or more to a battery-powered sink). A port without USB
  PD (`typec.power_op_mode` `default`, `typec_1_5a` or `typec_3_0a`) has no
  contract: it publishes neither the three keys nor `contract_trusted`.
- A port without USB PD (`power_operation_mode` `default`, `1.5A` or
  `3.0A`) whose partner shows no Discover Identity or PD node no longer
  carries the port's PD revision: no `pd_revision` property in the CLI
  JSON `properties` and no Devices6 `typec.pd_revision`. Devices5 and
  SnapshotJson keep it.
- New Devices6 key `battery.charge_start_threshold_pct` (`u`, the kernel's
  `charge_control_start_threshold`: the level below which charging begins),
  absent when the driver does not publish it; the CLI model's `battery`
  gains the same field, omitted when unknown. A change to it fires the
  Devices6 `changed` signal; Devices5 is unchanged.
- New Devices6 `charging` code `charge_paused` (`info`, culprit `battery`,
  facts `capacity_pct`, `charge_start_threshold_pct` when known,
  `charge_end_threshold_pct`). `charge_limit_reached` now needs the
  capacity at or above the end threshold: between the start and end
  thresholds, or within 5 points below the end threshold when no start
  threshold is known (hedged), the code is `charge_paused` and the CLI
  reads "Charging paused". A battery that discharges on a charger port
  counts as paused only within those 5 points (and not below the start
  threshold); further down it stays `on_battery_with_charger`.
- New Devices6 section `sources` (`a{sv}`, `section.key` to a spec 4.21
  token: `emarker_claim`, `charger_claim`, `measured`, `negotiated`,
  `database`, `kernel`, `descriptor`) on every entry with a labeled fact,
  and `Features` lists `sources` right after `verdicts`. A distrusted UCSI
  reading carries no label (OUT-01).
- `--json` entries gain a `sources` object with the same keys and tokens,
  absent when the entry has no labeled fact; SnapshotJson and Devices5 are
  unchanged (OUT-01).
- CLI text (`--list`, the tree, `--watch`) ends each labeled fact's line
  with a dim source tag, for example `[charger claim]` or
  `[emarker claim]`; flag lines, verdicts and trust lines carry none
  (OUT-01).

#### Devices6 compared with Devices5

These are the Devices6-only rows of the design spec's semantic-change
ledger (section 9); Devices5 keeps the old meaning unless a line says
otherwise. Contract: `.planning/specs/DBUS-V6-DESIGN-SPEC.md`.

- **New `org.usbeehive.Devices6` interface** with a frozen six-string core
  and extensible typed sections, served next to Devices5 on the same object
  path.
- Devices6: every enum value is an explicit lower_snake_case token
  (`UsbDevice` is `usb_device`), never a Rust variant name.
- Devices6: `identity.device_class` is a token and is absent on Type-C ports
  instead of `Unknown`.
- Devices6: unknown text facts are absent, never `""`; `primary_driver` is
  `identity.driver`.
- Devices6: vendor and product IDs are `u` and absent when unknown, never
  `0`.
- Devices6: the Type-C port number is `typec.port_number` (`u`), absent
  instead of `-1`.
- Devices6: `link.speed_mbps` is absent when unknown instead of `0`.
- Devices6: `power_in_mw` is `power.requested_mw`, named for what it is (the
  sink's request, never measured), and absent instead of `0`.
- Devices6: `power_out_mw` is `power.sourcing_mw`, absent instead of `0`.
- Devices6: `power.contract_mw` is absent when no active PDO is known.
- Devices6: `power.role` uses tokens (`DualRole` is `dual_role`) and exists
  only on Type-C ports.
- Devices6: the charging diagnostic is a `charging` verdict with a code,
  severity, culprit and typed facts; `is_warning` becomes severity
  `warning`.
- Devices6: PDOs are an `aa{sv}` list with tokenized kinds and an `active`
  flag; `active_pdo_index` is gone.
- Devices6: the data-rate verdict is a `data_rate` verdict (`AtCapability`
  is `at_capability`); `usb_link_degraded` is replaced by severity
  `warning`.
- Devices6: flags are booleans and a known `false` is published, so false
  and unknown differ.
- Devices6: `transport.usb2` and `transport.usb3` are gone; read
  `link.speed_mbps`.
- Devices6: numbers are numbers; `usb_max_power_ma` is
  `power.declared_max_ma` (declared, never measured).
- Devices6: the capability generation is a token (`Gen 2x1` is `gen2x1`) and
  the speed label is gone.
- Devices6: lists are lists (`as` or `aa{sv}`), never comma-joined strings;
  quirk names are lowercase tokens.
- Devices6: the Billboard alt-mode state is a token.
- Devices6: every former flat property lives in a named section (`port.id`
  is `topology.port_id`).
- Devices6: kernel strings with spaces or leading digits become tokens
  (`not attached` is `not_attached`, `1.5A` is `typec_1_5a`).
- Devices6: the PD contract is two numbers (mV, mA), not a prose string.
- Devices6: cable speed and current are tokens plus numbers (`3A` is
  `three_amp` and 3000 mA).
- Devices6: power ratings are milliwatts (`"65W"` is `65000`).
- Devices6: an e-marker chip maker is `cable.emarker_chip_vendor`, not the
  cable vendor.
- Devices6: cable trust is a graded `trust` section with note and warning
  flags and a `cable_trust` verdict.
- Devices6: `cable.data_speed_limit` and `cable.no_emarker` are replaced by
  verdicts.
- Devices6: verdict signals are keyed on the entry id for every family,
  including charging.
- **Devices6 signals: `DevicesChanged` and `VerdictChanged`.** One grouped
  event per dock per settle window, with `reconnected` pairing, and one
  verdict signal for every family.
- Devices6: `ListPorts` and `Diagnose` are gone, `Refresh` returns the
  generation, and `GetDevice`, `SchemaVersion`, `Generation` and `Features`
  are new.
- **The daemon settles hot-plug events for about 1.5 s (was 500 ms)** before
  it refreshes, on both interfaces.

Devices6 keys the ledger names only by their Devices5 source (spec
section 4 tables):

- `link.capable_speed_mbps` (`u`, the BOS maximum in Mbps, absent without a
  speed-bearing BOS capability), `link.capable_gen` (`s`, table 4.22 token
  such as `gen2x1`, absent without a SuperSpeedPlus capability),
  `link.capable_rx_lanes` and `link.capable_tx_lanes` (`u`, absent when not
  declared) and `link.functional_floor_mbps` (`u`, the vendor's
  `bFunctionalitySupport`, absent when undeclared or self-contradictory).
  Devices5 sends the same facts as the strings `usb_capable_*` and
  `usb_functional_floor_mbps`.
- `typec.dp_active`, `typec.tb_active` and `typec.usb4_active` (`b`: the
  DisplayPort or Thunderbolt altmode, or a USB4 link, is active on this
  port) and `typec.dp_advertised`, `typec.tb_advertised` (`b`: the partner
  advertises it); all absent without a partner. Devices5: the
  `transport.*` flags.
- `typec.partner_ufp_type` and `typec.partner_dfp_type` (`s`, table 4.25:
  `hub`, `peripheral`, `host`, `power_brick`, `psd`, `ama`, `vpd`,
  `other`), from the partner's ID Header; absent without one or when the
  field is undefined. Devices5 only folds them into `subtitle`.
- `cable.speed` and `cable.current` (`s`, tables 4.10 and 4.11, `reserved`
  for a reserved encoding) and `cable.max_power_mw` (`u`, mW: 240000 only
  for an EPR-capable cable, absent when the current or VBUS is unknown),
  all absent without a cable VDO. `cable.max_vbus_mv` (`u`, mV as decoded
  after FIX-01), absent when the encoding is unknown for the cable's PD
  revision; `cable.max_current_ma` (`u`, 900, 3000 or 5000) and
  `cable.speed_mbps` (`u`) are absent when the value is reserved.
- `cable.emarker_read` (`b`): `true` when the cable's identity VDOs were
  read. It is never published `false`, because UCSI may hide cable nodes
  ("not visible" is not "missing"); the key is absent instead.
- `topology.peer_port_id` (`s`, the companion hub-port name such as
  `usb6-port2`, Devices5 `port.peer_id`), absent on a hub-internal port
  without a companion.
- `verdicts.hub_power` codes `within_budget` (`info`, culprit `none`) and
  `over_budget` (`notice`, culprit `hub`), facts `budget_ma` and
  `committed_ma`, on `hub` entries whose `power.source` is `bus`. The draw
  is the children's declared `bMaxPower`, never measured, so over budget is
  a notice. Devices5 has no equivalent: clients compared
  `hub.power_committed_ma` with `hub.power_budget_ma` themselves.
- The `display` section on `drm:` entries: `display.connector` (`s`, e.g.
  `DP-1`) and `display.connector_type` (`s`, table 4.36), always present;
  `display.pnp_id` (`s`, the EDID three-letter manufacturer code) and
  `display.edid_version` (`s`, `"1.3"`, `"1.4"`), absent when the EDID is
  unreadable; `display.max_width_px`, `display.max_height_px` (`u`) and
  `display.max_refresh_hz` (`d`), the monitor's top mode, absent when no
  mode parses; `display.live_width_px`, `display.live_height_px` (`u`) and
  `display.live_refresh_hz` (`d`), present only when
  `display.live_mode_status` is `read`; `display.live_mode_status` (`s`,
  table 4.35: `read`, `feature_disabled`, `not_permitted`, `not_driven`,
  `not_live`, `unknown`), always present.

### Added

- **`org.usbeehive.Devices6` D-Bus interface (WIRE-04).** Served by
  `usbeehived` beside Devices5 on the same path. Entries are a typed core
  `(ssssssa{sv})` (id, category, status, headline, subtitle, icon) plus
  named sections: `identity`, `link`, `topology`, `power`, `typec`,
  `cable`, `trust`, `network`, `kernel`, `battery`, `display`, `verdicts`
  and `sources` (the `Features` order; `Features` also names the
  capability `ethtool` in builds with the `ethtool` feature).
  Every enum is a lower_snake_case token from an explicit table (an
  unmapped value is `unknown`), absent keys mean unknown, and flags known to be false are
  published as `false`. Methods `ListDevices`, `GetDevice` (error
  `org.usbeehive.Error.NoSuchDevice`), `Refresh` (returns the new
  `Generation`) and `SnapshotJson`; properties `Version`, `DeviceCount`,
  `SchemaVersion` (1), `Generation` and `Features`; signals
  `DevicesChanged (ussa(ss)a{sv})` and `VerdictChanged`. Verdicts
  (`data_rate`, `charging`, `data_link`, `cable_trust`, `network`,
  `display`, `fault`, `hub_power`) travel in one generic envelope
  with `family`, `code`, `severity`, `culprit`, `summary`, `detail`,
  `facts` and `since_generation`. Contract: `.planning/specs/DBUS-V6-DESIGN-SPEC.md`.

- **Hub depth (MODEL-06).** Every USB device and hub knows how many hubs
  sit above it (`topology.hub_depth_raw`) and how many of those are
  external (`topology.hub_depth_external`), from `topology::Topology`.

- **Hub attribution for data-rate verdicts (FIX-11).** A SuperSpeed device
  that negotiated 480 Mbps or less is blamed on the first USB 2.0 hub on
  its path (`culprit` `hub`, `limiting_hub_id`), unless the root port above
  it is USB 2-only, or flagged
  `companion_missing` when the hub above enumerated only its USB 2 half.
  Library: `bos::attribute`, `bos::hub_label`.

- **Library API for the model seams (MODEL-01..MODEL-05).**
  - `topology::Topology` (USB hub chains, root hub, `hub_depth` /
    `HubDepth`, `parent_id`, Type-C / PD / USB joins,
    `system_has_usb4_link`, Thunderbolt `tb_parent_route` / `tb_depth`).
  - `summary::BuildContext` (`#[non_exhaustive]`, `with_topology`) and
    `DeviceSummary::from_usb_device_in` / `from_typec_port_in`, the
    context-aware builders the manager uses.
  - The `verdict` module: `Family`, `Severity`, `Culprit`, `FactValue`,
    `VerdictRef`, `VerdictKey`, `VerdictChange`, the `Verdict` trait,
    `data_rate_v6_detail` and `DeviceSummary::verdicts`.
  - `sysfs::reader::read_bracketed`, `parse_bracketed`, `BracketedAttr`
    and `resolve_link`.
  - `watch::run_loop_with`, `WatchConfig`, `Debounce` and
    `RefreshReason::Timer`: a watch loop with configurable subsystems and
    callback-requested timer wakes.
  - `SnapshotDiff` fields `verdict_raised`, `verdict_updated`,
    `verdict_cleared` and `state_changed`, and
    `SnapshotDiff::has_generation_events`.
  - `dbus::Devices6Iface`, `dbus::emit` (pure signal planning) and
    `dbus::DEVICES5_PROPERTY_KEYS`.

- **System battery and AC supplies (CHG-01).** `Sysfs::power_supplies`
  reads `/sys/class/power_supply`, choosing supplies by `type` and `scope`,
  never by name: a `scope=Device` supply (a Bluetooth mouse's
  `hid-<MAC>-battery`) is skipped. Several batteries aggregate into one
  `battery::BatteryState` (status, capacity, end threshold, charge
  behaviour and type, AC online, charge power) on every Type-C summary.
  Library: the `battery` module, `BuildContext::with_battery`,
  `DeviceSummary::battery`.

- **Battery-aware charging verdict (CHG-02).** `ChargingInputs` and
  `ChargingDiagnostic::evaluate_with_battery` run an ordered rule list
  (`CHARGING_RULES`) over the base classification, so a laptop at its
  charge limit, full, held by `charge_behaviour` or discharging on a
  charger says so. A charge end threshold of 100 % is no limit (many
  drivers publish 100 when none is set). `DeviceSummary::charging` carries
  the result for the CLI and Devices6; `charging_diag` stays the Devices5
  value.

- **The 5 s on-battery hold (CHG-03).** `battery::BatteryHold` and
  `ON_BATTERY_HOLD`, and `DeviceManager::refresh_with_hold`, which holds
  `on_battery_with_charger` back until it has lasted 5 s and returns the
  instant to look again. `usbeehived` and `usbeehive --watch` wake
  themselves at that instant; `DeviceManager::refresh` never holds.

- **`power_supply` uevents.** `usbeehived` and `usbeehive --watch` (both
  through `usbeehive::watch::HOTPLUG_SUBSYSTEMS`) also follow
  `power_supply`, so a battery or AC change is picked up without a USB
  event. The library
  `WatchConfig::default` stays `usb` and `typec`.

- **`scripts/dbus-smoke.sh`.** Builds `usbeehived`, runs it on a private
  bus under `dbus-run-session` and checks both interfaces, `Generation`
  and the `NoSuchDevice` error name with `gdbus`.

- **`--capture-sysfs <DIR>` records a machine as a replayable fixture.**
  It copies the sysfs attributes usbeehive reads (USB devices and
  interfaces, Type-C ports, partners, cables, identities and altmodes, USB
  PD capabilities, the UCSI source power supplies, Thunderbolt) into
  `DIR`, recreating the class and bus links, and writes
  `DIR/usbeehive-reference.json`, the `--json` output rendered from the
  capture, plus the system batteries and AC supplies. `scope=Device`
  supplies (the `hid-<MAC>-battery` of Bluetooth peripherals) are left
  out. USB `serial`, power-supply
  serial numbers and the Thunderbolt `unique_id`, `key` and `boot_acl` are
  stripped, and the USB BOS Container ID (a per-unit UUID) is zeroed, so
  the replay lacks `usb_bos_container_id`. Replay with `usbeehive --sysfs-root DIR`. `DIR` must be missing
  or empty; the flag is rejected together with `--watch`, `--json`,
  `--list`, `--tree` and `--raw`. Library: `Sysfs::capture_into` in
  `usbeehive::sysfs::capture`.

- **`cable.vpd` property.** An additive flag on Devices5 (the interface
  stays `org.usbeehive.Devices5`), rendered as "VCONN-powered device on the
  cable path (not a cable)". It fires when the SOP' identity is a
  VCONN-Powered Device.

- **Cable classification and VPD decode in the model.** `CableInfo` gains
  `classification` (`cable::CableClassification`: `Emarker`, `Kernel` or
  `LayoutContradiction`, the source of the active / passive verdict) and
  `vpd` (`pd::VpdVdo`, the decoded VPD VDO). New library API:
  `pd::VpdVdo`, `pd::decode_vpd_vdo`, `ProductType::Host`,
  `ProductType::PowerBrick`.

- **`transport.dp_advertised` and `transport.tb_advertised` properties.**
  Additive flags on Devices5, rendered as "DisplayPort altmode advertised
  (not entered)" and "Thunderbolt 3 altmode advertised (not entered)". They
  fire when the partner offers the DisplayPort (`0xFF01`) or Thunderbolt 3
  (`0x8087`) altmode but none of its entries is active. One SVID never
  carries both its active and its advertised key.

- **USB Ethernet adapters (NET-01).** `Sysfs::usb_net_adapters` reads
  `/sys/class/net` interfaces whose device is a USB interface and joins
  them to their USB device (`DeviceSummary.network`, `net::NetAdapter`):
  link speed, duplex, carrier, operstate and error counters. The `network`
  verdict `usb_link_limits` (notice) fires when the USB link is slower than
  the Ethernet link, naming a limiting USB 2.0 hub when there is one. The
  CLI shows the facts in `--list` and `--json` and an interface hint in the
  tree.

- **`ethtool` feature (NET-02).** Off by default, not implied by `dbus`;
  pulls in the optional `rustix` (`net`). It reads each USB adapter's
  supported and advertised link modes over generic netlink
  (`ETHTOOL_MSG_LINKMODES_GET`, no root), fills `adapter_max_mbps` and
  raises `below_adapter_maximum` (notice) when the link is below the
  advertised maximum and USB is not the limit. It runs on the live `/sys`
  only, never under `--sysfs-root` or on a capture. Library:
  `net::ethtool` (pure codec), `Sysfs::is_live`.

- **`usbeehived` follows Ethernet links (NET-01, NET-02).** It watches
  `net` uevents and re-reads every 5 s while a USB network adapter is
  present, since the kernel sends no uevent on carrier or speed changes.

- **External monitors (DISP-01, DISP-02).** Each connected external DRM
  connector (DP, HDMI, DVI, VGA, USB; never eDP, LVDS or DSI panels) is a
  `display` entry with the EDID monitor name, PnP id, EDID version and top
  mode. A DisplayPort alt-mode monitor joins its Type-C port through the
  kernel's `typec_connector` link, else when exactly one DP connector and
  one entered DP port exist. Library: `display` (`DisplayInfo`,
  `DrmConnector`, `LiveMode`, `summaries`), `Sysfs::drm_connectors`,
  `Category::Display`, `DeviceSummary.display`, `Snapshot.displays`.

- **EDID parsers (DISP-01).** `usbeehive::edid` parses the base block, CTA-861
  and DisplayID 1.x/2.0 extensions, ported from WhatCable's Swift port of
  edid-decode; `EdidInfo::top_mode` picks the monitor's best mode. The raw
  bytes, and with them the serial number, never leave the reader. See
  `THIRD_PARTY_NOTICES.md`.

- **`display` verdict family (DISP-03).** `fine` when the live mode reaches
  the top mode, `below_monitor_maximum` when it does not, `adapter_limit`
  when the port runs DisplayPort on 2 lanes (pin D) and the top mode needs
  more than 2 HBR3 lanes carry, `unknown_mode` when the live mode was not
  read. `adapter_limit` needs the kernel's `typec_connector` link (a guessed
  join gives `below_monitor_maximum`), and its culprit is `adapter` only
  when the partner declares itself an Alternate Mode Adapter, else
  `unknown` (a USB-C monitor may pick pin D itself). No display verdict
  names the cable.

- **`drm` feature (off by default).** Reads the live mode with read-only
  KMS ioctls on `/dev/dri/cardN`: no root, DRM master dropped at once,
  never a forced connector probe. Refusal reads `not_permitted`; a monitor
  no pipe drives reads `not_driven`; replayed trees (`--sysfs-root`) read
  `not_live` with or without the feature. When no display server holds the
  card (a text console, a headless box) the read stays `unknown` and the
  card is left alone for a minute: closing it there runs the kernel's
  last-close console restore, so that happens at most once a minute per
  card.

- **DisplayPort lane count (LINK-09).** `TypeCAltMode::dp_lanes` reads 4
  for pin C/E and 2 for pin D on an entered, configured DP altmode.

- **`THIRD_PARTY_NOTICES.md`** with the edid-decode (MIT) and WhatCable
  lineage of `src/edid/`.

- **Thunderbolt / USB4 links (LINK-01).** Every non-host router and
  XDomain peer is its own entry (CLI tree, list and JSON; Devices6) with
  lanes, lane speed, aggregate rate, route, depth and a class label ("USB4
  40 Gbps (Thunderbolt 4 class)" for a USB4 router, "Thunderbolt 3 (40
  Gbps) class" for a Thunderbolt 3 one; never a bare "Thunderbolt 4/5"). A router
  attached through a Type-C port joins that port (`usb4_port<N>/connector`,
  "Thunderbolt route" line). The router's `key` file is never read and
  `--capture-sysfs` keeps the `usb4_port<N>` connector links. The daemon now
  watches the `thunderbolt` uevent subsystem.

- **Per-port data-link verdict (LINK-02, LINK-03).** One "Data link" line
  per port names the active rate and what limits it: `cable_limit`,
  `host_limit`, `device_limit`, `hub_limit`, `degraded`, `unknown_cable`,
  `cable_contradicts_active`, `blocked_by_security` or `host_to_host`, from
  the host's root hub and companion, the cable's e-marker (including the
  TBT3 cable-mode VDO), the hubs on the path, the device's BOS or the
  Thunderbolt generation. Library: `datalink` (`assess_port`,
  `assess_router`, `classify`, `DataLinkVerdict`, `DataLinkCode`).

- **Graded cable trust report (LINK-04..LINK-06).** A "Cable trust" line per
  port with a cable (proven, clean, noted, warned, e-marker not read) and
  one line per note or warning: blank or unknown VID, reserved bits, PD 3.x
  conformance (invalid VDO version or termination, reserved latency, EPR
  with a 20 V maximum). "Proven" needs a link at the cable's rated speed or
  a PD contract (the selected source PDO, not the sink's requested current,
  so it does not follow the load) at its rated power. An e-marker chip maker's
  factory VID (CPS, VIA, Injoinic, Hynetek, Cypress) reads "e-marker chip by
  X" and is no unknown-vendor warning. Library: `trust` (`grade`,
  `TrustReport`, `TrustState`, `TrustFlag`, `FlagCode`), `emarker_silicon`,
  `pd::{cable_conformance_warnings, cable_plug, cable_latency_max_ns,
  tbt3_cable_speed_mbps, active_cable_two_lanes}`, `CablePlug` and the
  `CableDecodeWarning` variants `InvalidVdoVersion`, `InvalidTermination`,
  `EprWith20vMax`, `ReservedLatency`.

- **Vendor names from the system `usb.ids` (LINK-07).** Searched at
  `$USBEEHIVE_USB_IDS`, each absolute `$XDG_DATA_DIRS` entry plus `usb/usb.ids`,
  `/usr/share/hwdata/usb.ids`, then `/usr/share/misc/usb.ids`, with the
  built-in table as fallback; a usb.ids-known VID counts as a known cable
  vendor. The list view shows the name after the VID:PID ("VID:PID
  05ac:12a8 (Apple, Inc.)"). The partner's and the cable's `cert_stat` XID
  show as claims ("Cable claimed XID 0x5678" in the CLI; Devices6
  `identity.xid` for the partner). Library: `usbids` (`parse`, `load`,
  `usb_ids_path`, `NameDb`, `VendorName`, `VendorSource`),
  `DeviceManager::{with_usb_ids, with_system_names, names}`,
  `build_summaries_with`, `BuildContext::names` and
  `BuildContext::vendor_name`. `DeviceManager::new` / `with_sysfs` still
  read no name file; the CLI and the daemon call `with_system_names`.

- **Optional user-fetched cable fingerprints (LINK-08).** A JSON list of
  `{vid, pid, xid?, name}` at `$USBEEHIVE_CABLE_FINGERPRINTS`, else
  `$XDG_DATA_HOME/usbeehive/cable-fingerprints.json`, else
  `~/.local/share/usbeehive/cable-fingerprints.json`, names a matching cable
  ("Cable matches fingerprint: NAME (by the e-marker's own claims)", Devices6
  `cable.fingerprint_name`). Bad rows
  are skipped, files over 4 MiB ignored, and a match never changes the
  trust grade. Nothing from USB-IF is bundled. Library: `fingerprints`,
  `DeviceManager::with_fingerprints` (with the `cli` or `dbus` feature).

- **More library API.** `thunderbolt::{parse_tb_lane_speed_mbps, tb_class,
  TbClass, tb_generation_ceiling_mbps}`, `ThunderboltRouter` link fields
  (`rx/tx_lane_speed_mbps`, `rx/tx_lanes`, `authorized`, `key_present`,
  `xdomain`, `usb4_ports`), `Topology::{companion_root_hub,
  router_for_typec, typec_port_for_router, tb_routers_in}`,
  `summary::is_devices5_id`, `sysfs::reader::read_all_attrs_except` and
  `dbus::v6::runtime_features`.

- **Live events (LIVE-01).** Devices6 `DevicesChanged` reports a dock
  hot-plug as one grouped `added` or `removed` event rooted at the dock's
  topmost changed entry, a quick replug as one `reconnected` event with
  `previous_ids` (also when the dock returns on new bus numbers: a removed
  and an added group that match by location, headline and SuperSpeed-ness
  pair up), and everything that changes around a suspend and resume as
  `reason` `resume`, not notable. The daemon settles a burst for about
  1.5 s, and suspend is recognized from the gap between CLOCK_BOOTTIME and
  CLOCK_MONOTONIC (more than 3 s; the resume window lasts 10 s).

- **Fault hints (LIVE-02).** The daemon tracks hub-port over-current
  counters and `OVER_CURRENT_*` uevents, and re-enumerations of the same
  device while its Type-C partner stays attached, and publishes them as the
  hedged `fault` verdict and the two kernel counts. Nothing is counted
  inside the resume window, counts present before the daemon first saw a
  port are a baseline, not a fault, and the one-shot CLI never shows a hint.
  An over-current count ends with its connection: a device gone from its
  port for more than 10 s, or a different device there, starts afresh, and
  an over-current reported on a port where no device was seen is dropped.
  A re-enumeration counts only for a device seen at the previous refresh,
  never for a device unplugged and plugged back later, and a Type-C partner
  `add` or `remove` uevent starts a new connection, so a dock replugged
  inside one settle window raises nothing.

- **Library API for live events and fault hints.** Modules `fault`
  (`FaultHint`, `FaultTracker`, `FaultNote`, `OverCurrentNote`,
  `PartnerNote`, `VANISH_ALLOWANCE`, `port_name_to_bus_port`,
  `MAX_PENDING_NOTES`) and `resume` (`watch` feature: `ResumeDetector`,
  `sample`, `SUSPEND_GAP`, `RESUME_SETTLE`);
  `DeviceManager::enable_fault_tracking`, `note_fault` and
  `refresh_with_resume`; `Watcher::drain_notes` and
  `WatchConfig::fault_notes`; `dbus::State::note_faults` and `refresh_at`;
  `Family::is_raised_only`.

- **Battery charge start threshold.** usbeehive reads
  `charge_control_start_threshold` next to the end threshold
  (`BatteryState::charge_start_threshold_pct`, several batteries give the
  lowest) and publishes it as Devices6 `battery.charge_start_threshold_pct`.
  The `charging` verdict gains `charge_paused` (`Bottleneck::ChargePaused`)
  for a battery waiting for its start threshold (F2).

- **Source labels (OUT-01).** `usbeehive::sources::sources_for` decides
  where each labeled fact came from (`Source`, `LABELED_KEYS`); Devices6
  publishes it as the `sources` section, `--json` as a per-entry `sources`
  object and the CLI text as a dim trailing tag, so a cable's or charger's
  claim reads apart from a negotiated or measured figure.

- **Cable reports (OUT-02).** `usbeehive --report` prints a Markdown report
  of every USB-C port with a partner or cable (the e-marker facts with
  their sources, the raw identity VDOs in hex, cable trust, charger
  profiles, verdicts) and a link that opens a pre-filled GitHub issue for
  it. It sends nothing and opens no browser; serial numbers, Container IDs
  and Thunderbolt ids are never included, and device strings are escaped
  inside code fences. The link carries the report in the form field
  `report=` (not `body=`), percent-encoded and capped at 7500 bytes (a
  longer report is cut at a line boundary and says so). Library:
  `usbeehive::report` (`cable_report`, `Report`, `MAX_URL_LEN`) and
  `usbeehive::text::escape_controls`, the CLI's FIX-09 escaper.
- **Cable report issue form.** `.github/ISSUE_TEMPLATE/cable-report.yml`:
  a required `report` textarea (no `render:`, which would wrap the report
  in a code block and break its own fences), the cable make and model
  (required) and optional host, charger, device and notes fields.
- **`--color <auto|always|never>`.** The CLI text views (tree, `--list`,
  `--watch`) color only when stdout is a terminal by default. A non-empty
  `NO_COLOR` turns auto color off, a non-empty `CLICOLOR_FORCE` other than
  `0` turns it on in a pipe and wins over `NO_COLOR`, and the flag
  overrides both. `--json` and `--report` never carry color.

### Changed

- **"Charge limit reached" needs the capacity at or above the end
  threshold.** Between the start and end thresholds, or within 5 points
  below the end threshold when the battery publishes no start threshold,
  the charging verdict reads "Charging paused" (`charge_paused`): for
  example "The battery is at 78%; charging resumes below 75% and stops at
  80%". Inside that band a discharging battery on a charger is still not
  reported as running on battery (F2).

- **CLI text shows a dim source tag after each labeled fact**, for
  example `Charger max: 65W [charger claim]` or `Cable max power: 240W
  [emarker claim]` (OUT-01).

- **CLI text output no longer ends with an empty line.** `--list`,
  `--list --raw` and the default tree stop after their last line; scripts
  that counted lines see one fewer. Blank lines between entries and blocks
  are unchanged.

- **`usbeehive --watch` follows the daemon's uevent subsystems.** It also
  follows `net`, `drm` and `thunderbolt`, the daemon's list
  (`usbeehive::watch::HOTPLUG_SUBSYSTEMS`), so adapter, monitor and
  Thunderbolt hot-plugs repaint. A frame that renders the same paints
  nothing.

- **`TypeCAltMode` gains public fields (breaking, for 0.13).**
  `dp_pin_assignment`, `dp_configuration` and `dp_hpd`; a struct literal
  outside the crate must add them (or use `..Default::default()`).

- **Display entries change three public types (breaking, for 0.13).**
  `Category` is an exhaustive enum and gains `Display`, so an exhaustive
  `match` on it outside the crate needs a new arm. `DeviceSummary` gains the
  public field `display` and `Snapshot` gains `displays`; a struct literal
  of either outside the crate must add them (`Snapshot` also takes
  `..Default::default()`).

- **The daemon watches the `drm` subsystem**, so monitor hotplug refreshes
  the snapshot. The live mode updates on hotplug and `Refresh` only: a
  resolution change alone sends no uevent.

- **`libc` floor is 0.2.172** (for `libc::_IOWR`, used by the `drm`
  feature).

- **The top mode is the native picture's best mode.** Among modes with the
  preferred mode's width and height (when any exist), rather than the
  largest scaler-accepted format, so an ultrawide does not report a 4K TV
  mode (D-05a).

- **The native picture includes every DisplayID-preferred size.** A
  DisplayID Type I / VII record flagged preferred counts as native next to
  the base block's preferred size, so an Apple Studio Display reports a top
  mode of 5120×2880 at 60 Hz (was 3840×2160); CTA VICs never widen the set.
  A tiled monitor whose live mode equals one declared tile reads `fine`
  ("Running one tile of the monitor's tiled picture"), since Linux may drive
  it one tile per connector, but only while as many connectors run a tile
  of the same monitor model as the top mode spans tiles; one tile with the
  other dark reads `below_monitor_maximum`. The CLI JSON `display` object
  carries the tile as `tileSize`. Real-hardware behavior (a Studio Display or LG 5K on
  Linux: one 5K stream or two tiles) is not yet checked (F5, D-26).

- **`transport.dp_altmode` and `transport.tb` mean "entered".** They now
  fire only when the kernel reports that altmode `active`; an offered but
  inactive mode raises the new `*_advertised` key instead. Devices5
  consumers that want "the partner supports DisplayPort / Thunderbolt 3"
  must OR the active key with its `*_advertised` key.

- **A zero cable vendor ID is no longer called likely counterfeit.** The CLI
  line for `cable.trust.zero_vid` reads "Cable note: vendor ID is zero; the
  e-marker may be unprogrammed" in the normal style instead of the yellow
  "Cable trust: zero VID (likely counterfeit)". A zero VID usually means an
  unprogrammed or generic e-marker. The machine key `cable.trust.zero_vid`
  and its value are unchanged; the other trust flags stay yellow warnings.

- **Cable max power caps delivery at 48 V and shows 240W only for
  EPR-capable cables.** `cable_max_power` / "Cable max power" (and the JSON
  `maxWatts` / model `max_watts`) was the e-marker's max VBUS times its
  current rating, so every 50 V 5 A cable claimed 250W. USB-PD never
  delivers more than 48 V (EPR fixed supply), and a cable without the
  EPR-capable bit (Cable VDO bit 17) cannot leave the 20 V SPR range. A
  50 V 5 A cable now reads 240W with the EPR bit and 100W without it. Against
  an EPR charger the 100W cable now raises the `CableLimit` diagnostic
  ("Cable rated for 100W, but charger can deliver 140W"). The 100W rule
  deviates from upstream WhatCable (240W regardless of the EPR bit); it is an
  inferred decision awaiting confirmation and lives only in
  `pd::cable_max_watts` and `pd::MAX_PD_DELIVERY_VOLTS`.

- **Reserved cable speed and current values read `Reserved`.** A Cable VDO
  speed of 5-7 (3-7 under PD 2.0) used to read `USB 2.0`, and current
  encoding 3 read `USB Default`. Both now read `Reserved`; a reserved current
  contributes 0 W (no `cable_max_power` line), and a reserved speed never
  takes part in the cable-vs-device data-speed check. A new additive
  value-bearing property `cable.decode_warning` names the values (e.g.
  `reserved speed value 5, reserved current value 3`) and renders as a
  yellow "Cable e-marker warning:" line. The D-Bus interface stays
  `org.usbeehive.Devices5`.

- **New model / SnapshotJson fields.** `TypeCCable.pd_revision` (the
  cable's raw `usb_power_delivery_revision`), and on `CableInfo`:
  `max_vbus_volts` (`null` when unknown), `epr_capable`, `vdo_layout`
  (`Pd2` / `Pd3`) and `decode_warnings`. `CableSpeed` / `CableCurrent`
  serialize a reserved value as `{"Reserved": n}`.

- **Library API (breaking, for 0.13).** `pd::decode_cable_vdo(vdo, kind,
  rev)` and `pd::cable_vdo_reserved_bits_set(vdo, kind, rev)` take a
  `CableKind` and an `Option<PdRevision>` instead of `is_active`;
  `CableVdo.max_vbus_volts` is `Option<u32>` and `CableVdo` gains
  `max_vbus_deprecated`, `epr_capable`, `layout`, `reserved_bits_set`,
  `layout_contradiction` and `warnings()`. New: `PdRevision`, `CableKind`,
  `CableVdoLayout`, `CableDecodeWarning`, `cable_vdo_layout`,
  `cable_max_watts`, `cable_decode_warning_label`, `MAX_PD_DELIVERY_VOLTS`,
  and `CableSpeed::Reserved` / `CableCurrent::Reserved`. `ProductType`,
  `CableSpeed`, `CableCurrent`, `CableVdo` and the new decode enums are
  `#[non_exhaustive]`.

- **Partner subtitle names hosts and chargers.** When a partner's ID Header
  leaves the UFP product type undefined, the Type-C summary `subtitle`
  (Devices5 `subtitle`, model `subtitle`) now falls back to the DFP product
  type: a charger reads `Apple — Power Brick` and a host `Apple — USB Host`
  instead of `Apple — Unknown`. A defined UFP type still wins. This is an
  inferred UX decision.

- **USB4 cable speed labels name the Thunderbolt class.** The `cable_speed`
  values read `USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)` and `USB4 Gen 4
  (80 Gbps, Thunderbolt 5 class)` instead of `USB4 Gen 3 (20/40 Gbps)` and
  `USB4 Gen 4 (40/80 Gbps)`, matching upstream WhatCable.

- **`RefreshReason` is `#[non_exhaustive]` (breaking, for 0.13).** It
  gained `Timer`; a `match` outside the crate needs a wildcard arm.

- **New public `SnapshotDiff` fields (breaking, for 0.13).** Code that
  builds a `SnapshotDiff` with a struct literal outside the crate must add
  `verdict_raised`, `verdict_updated`, `verdict_cleared` and
  `state_changed` (or use `..Default::default()`).

- **`dbus::State::headline_for` is removed (breaking, for 0.13).** The
  daemon no longer calls it: `emit::plan_v5` looks headlines up itself.
  Use `state.manager.devices()` and `DeviceSummary::id` / `headline`.

- **The watch loop caps debounce latency at 5 s.** A steady stream of
  uevents used to postpone the refresh indefinitely; `run_loop` now
  refreshes at most 5 s after the first event of a burst (the debounce
  passed in is unchanged).

- **`summary` and `dbus` are directory modules.** `src/summary/` (`usb`,
  `typec`, `context`) and `src/dbus/` (`state`, `v5`, `v6` with one file
  per section, `emit`); every public path is unchanged.

- **`Bottleneck` gains six battery variants (breaking, for 0.13).**
  `BatteryFull`, `ChargeLimitReached`, `FirmwareChargeLimit`,
  `ChargingOnHold`, `NotCharging` and `OnBatteryWithCharger`; an exhaustive
  `match` outside the crate needs the new arms. `BuildContext` gains
  `battery`, `on_battery_pending`, `ucsi_distrusted` and `online_feeds`,
  and `dbus::State` gains `battery_hold` and `battery_wake`.

- **`SnapshotDiff::state_changed` is judged on its own.** It used to be a
  subset of `changed`. Its fingerprint now also covers the battery facts
  (never capacity or charge power), so it can list an id that `changed`
  does not; `SnapshotDiff::is_empty` counts it.

- **`usbeehive --watch` repaints only when something changed.** It renders
  every refresh but paints only the first one, a hold-deadline wake, or a
  render that differs from what is on screen, so a battery capacity tick
  no longer redraws the terminal.

- **New public fields on non-`#[non_exhaustive]` structs (breaking for
  struct literals, for 0.13).** `DeviceSummary` gains `tb_router`,
  `data_link`, `tb_route`, `trust` and `vendor_db`; `CableInfo` gains
  `conformance_warnings`, `vdo_plug`, `latency_max_ns`,
  `emarker_chip_vendor`, `vendor_db` and `fingerprint_name`; `TypeCPort`
  gains `usb_capability` and `TypeCCable` gains `tbt3_mode_vdo`. All are
  `#[serde(skip)]`, so SnapshotJson and Devices5 are unchanged. Use
  `..Default::default()` where the type has a `Default`.

- **The CLI cable lines are graded.** The legacy "Cable trust" / "Cable
  note" / "Cable e-marker warning" lines of a port with a trust report are
  replaced by the "Cable trust" line and its flag lines (Devices5 keeps the
  `cable.trust.*` and `cable.decode_warning` keys).

- **New public fields for live events and fault hints (breaking, for
  0.13).** `UsbDevice::over_current_count`, `DeviceSummary::fault`,
  `SnapshotDiff::reenumerated`, `WatchConfig::over_current` and
  `dbus::State::resumed`. Struct literals outside the crate must add them,
  or use `..Default::default()` where the type has one (`UsbDevice`,
  `SnapshotDiff`, `WatchConfig`); `State` is built with `State::new` only.
  `SnapshotDiff::has_generation_events` no longer counts a `cleared` change
  of a raised-only family (`fault`).

### Deprecated

- **`org.usbeehive.Devices5`.** Use `org.usbeehive.Devices6`. Devices5
  stays served and frozen (same introspection, same values) until a
  removal release is announced. The deprecation is documented only: zbus
  cannot emit the `org.freedesktop.DBus.Deprecated` interface annotation.

### Fixed

- **PPS charger profiles no longer read as a few watts.** A PPS (or
  variable) APDO that publishes no `maximum_power` was rated from its
  minimum voltage, so a 3.3-21 V × 3.25 A profile read 11W. It is now rated
  from its maximum voltage (68W); when the APDO's `pps_power_limited` is
  set, the figure is capped at the charger's highest fixed PDO (65W on a
  65 W charger). An explicit `maximum_power` is used unchanged. The
  charger itself (`charger_max`, and the figure a cable is compared with)
  is still rated at its highest fixed PDO, so an APDO whose 21 V figure
  tops it (63W on a 60 W charger that leaves `pps_power_limited` at 0)
  never makes a 3 A cable read as the bottleneck.

- **No false 15 W contract on a charging laptop.** Some UCSI firmware
  reports 5 V on the charger port while a PD contract at a higher voltage
  is in place, so usbeehive marked the 5 V PDO active and reported
  "Contract limited to 15W". When the system battery is charging with more
  power (`power_now`, or `current_now` × `voltage_now`) than the PDO the
  UCSI voltage points at, that reading is impossible: no PDO is marked
  active, the contract is unknown, the UCSI `pd_contract` and its operating
  power are dropped (the Devices6 `charging` verdict publishes no
  `requested_mw` / `requested_ma` from it either), and the charging verdict
  falls back to the charger's highest offer. A battery charging within the inferred PDO, or one that is
  discharging or full, keeps the inference as before, unless the reading
  is an unconfirmed vSafe5V contract (see "No stale 5 V contract at a
  charge limit" below). In `usbeehived`,
  `--watch` and any `DeviceManager` refreshed repeatedly, a distrusted
  reading stays distrusted while the port reads the same voltage, so a
  battery tapering through that PDO's power near full does not flip the
  contract, and the change signals, back and forth. The battery counts as
  proof only while the port can be its only feed: no other external supply
  besides `Mains` is online (`PowerSupplies::online_feeds`; an ACPI AC
  adapter reads online for a USB-C charger too) and the battery takes no
  more than the charger offers at all. A second USB-C charger, or a barrel
  adapter charging faster than the USB-C charger could, keeps the UCSI
  reading, and drops a distrust latched before.

- **No stale 5 V contract at a charge limit.** UCSI firmware can keep
  reporting the initial vSafe5V contract (5 V × 3 A) after the sink moved
  to a higher PDO: a Lenovo held at its 80 % limit on a 65 W PPS charger
  read "PD contract: 5.0V @ 3.00A [negotiated]", since no charging battery
  contradicted it. A UCSI reading on the vSafe5V PDO (object position 1)
  is now unconfirmed while the charger offers 9 V or more (a fixed PDO, or
  a PPS / variable PDO topping out there) and the local side is a
  battery-powered sink, under the same sole-feed condition as the battery
  proof. The CLI then shows the charger's claim ("Charging in: up to 65W
  [charger claim]") with no PD contract line and no active profile marker;
  Devices6 publishes `power.contract_trusted` false and omits
  `contract_mv`, `requested_ma` and `requested_mw`; Devices5 drops
  `pd_contract` and the active PDO, as with the battery proof. The verdict
  stays "Charge limit reached". A 5 V-only charger, a PPS APDO topping out
  below 9 V, a sink without a battery, or a second online feed keeps the
  reading. The distrust is latched like a battery-proven one.

- **No PD contract without USB PD.** A port whose `power_operation_mode`
  is `default`, `1.5A` or `3.0A` runs on Type-C current, not a PD
  contract, yet its UCSI supply's 5 V × 0.1 A placeholder read as "PD
  contract: 5.0V @ 0.10A [negotiated]" and "Charging in: up to 0W". Such a
  port now publishes no contract: no `pd_contract`, no request figures in
  the CLI JSON or the `charging` verdict facts, and in Devices6 neither
  the contract keys nor `power.contract_trusted` (the level is
  `typec.power_op_mode`). The CLI reads "Charging in: USB default power",
  "up to 7.5W" or "up to 15W", tagged as the charger's claim. Power
  figures that are not whole watts print with one decimal everywhere, so
  no figure reads "0W".

- **No PD revision without USB PD.** The same port still showed "PD
  revision: 2.0", the port's own PD support, although no PD runs on the
  link. A port on Type-C current (`power_operation_mode` `default`, `1.5A`
  or `3.0A`) whose partner shows no PD identity (no Discover Identity with
  a non-zero ID Header, no linked PD node) no longer shows its PD revision
  in the CLI tree and list, the CLI JSON `properties` or Devices6
  `typec.pd_revision` (`TypeCPort::uses_usb_pd`). PD ports, and ports
  whose mode is empty or unknown, keep it; Devices5 and SnapshotJson are
  unchanged.

- **On battery behind a weak charger.** A battery discharging while the
  port's UCSI supply is online and the ACPI AC adapter (every published
  `Mains` supply) reads offline now gets "Charger connected but running on
  battery" (warning) ahead of "Charge limit reached" and "Charging
  paused": the firmware does not count that charger as AC power, so the
  limit does not explain the discharge. Discharging at the limit while on
  AC, or with no `Mains` supply published, keeps "Charge limit reached"
  (D-19); a charge behaviour that holds charge and the on-battery hold keep
  their precedence.

- **PD 2.0 cables no longer read as 50 V with a reserved-bits trust flag.**
  PD 2.0 Cable VDOs use bits 10..7 for SuperSpeed directionality, which the
  PD 3.x decoder read as a 50 V max VBUS plus reserved bits 8..7. The decoder
  now picks the layout from the cable's PD revision, and without one treats a
  passive cable setting bits 8..7 as PD 2.0. The vector `0x00402FB2`
  (passive, 3 A) now reads 60W instead of 150W, with no trust flag; with no
  revision its max VBUS is unknown.

- **Deprecated max-VBUS encodings read as 20 V.** Encodings 1 (30 V) and 2
  (40 V) are deprecated in PD 3.x and now decode as 20 V; only encoding 3
  is 50 V.

- **VBUS-through-cable is read only where it exists.** Bit 4 is reserved on
  PD 3.x passive cables; it is now read only for active cables and the PD
  2.0 layout.

- **The reserved-bits trust flag fires only on PD 3.x passive bits 8..7.**
  Bit 3 is the SOP'' controller field on active and PD 2.0 cables and no
  longer raises `cable.trust.reserved_bits`; active USB4 cables lose the
  false flag. On a PD 3.x passive cable, bit 3 is now decoded as a
  classification contradiction instead of a trust signal.

- **DFP product types decode per the USB-PD table.** The ID Header's DFP
  product type field (bits 25..23) was read with the wrong table: 2 decoded
  as `Peripheral` and 3 not at all. It now decodes 1 as `Hub`, 2 as the new
  `ProductType::Host` and 3 as the new `ProductType::PowerBrick` (labels
  `USB Host`, `Power Brick`), as the kernel's `pd_vdo.h` defines them.

- **Type-C product ID is the PID, not bcdDevice.** `TypeCIdentity.product_id`
  (and the SnapshotJson `product_id` of Type-C partner and cable identities)
  took the Product VDO's low half, which is bcdDevice. It now takes bits
  31:16, the USB Product ID, as the kernel's `PD_PRODUCT_PID` does; bcdDevice
  stays readable as `vdos[2] & 0xFFFF`.

- **Type-C port entries carry the partner's PID.** A Type-C summary took the
  partner's VID from its ID Header but left `product_id` at 0, so the CLI
  read `VID:PID 05ac:0000` and Devices5 / JSON `product_id` stayed 0. It now
  carries the partner identity's `product_id` alongside the VID.

- **Kernel-active cables are never shown as passive.** An e-marker claiming
  a passive cable used to override the kernel's `type` of `active`. The
  kernel now wins in that direction (classification `Kernel`); e-marker data
  only upgrades a cable to active.

- **A passive-claiming PD 3.x Cable VDO with bit 3 set counts as active.**
  Bit 3 is defined only for active cables under PD 3.x, so the cable is
  classified active (`LayoutContradiction`). Under PD 2.0 bit 3 is "SOP''
  controller present" for passive cables too, so it stays passive there (a
  Linux deviation from upstream WhatCable, which has no PD revision input).
  A promoted cable keeps its passive-layout decode and raises no
  reserved-bits trust flag.

- **The Cable VDO is decoded only when the ID Header says cable.** A
  partner on SOP' whose ID Header names a hub, peripheral, AMA or nothing no
  longer gets cable speed, current or power from its 4th VDO.

- **VPDs decode as VPDs.** A VCONN-Powered Device's 4th VDO used to be read
  as a Cable VDO, which invented a cable speed (`Reserved`), a current, a
  `Cable max power` and a reserved-bits trust flag. It is now decoded as a
  VPD VDO; the speed, current, power, decode-warning and trust lines are
  gone, and the `cable.vpd` line says what the device is.

- **Partner altmodes are read where the kernel puts them.** Alternate modes
  are child devices of the partner, `port{N}-partner/port{N}-partner.{M}/`
  (Documentation/driver-api/usb/typec.rst). The 0.7.0 entry described
  `port{N}-partner.{M}/` siblings in `/sys/class/typec/`, a layout no kernel
  produces, so `TypeCPartner.altmodes` stayed empty and `transport.dp_altmode`
  / `transport.tb` never fired on real hardware. Entries are now read from
  the partner directory, in index order.

- **The MSRV build with all features works again.** `cargo +1.85 build
  --locked --all-features` failed because the lock had drifted to a zbus
  family that needs a newer compiler. `Cargo.toml` now sets
  `resolver = "3"` (MSRV-aware resolution against `rust-version = "1.85"`)
  and the lock resolves zbus / zbus_macros 5.13.2, zbus_names 4.3.1,
  zvariant / zvariant_derive 5.9.2 and zvariant_utils 3.3.0 (adding
  winnow 0.7.15 beside 1.0.3). CI's `msrv` job now builds
  `--locked --all-features` on 1.85 and its `docs` job runs rustdoc with
  all features, so the daemon and `src/dbus/` are covered.

- **Devices6 `power` no longer publishes a UCSI contract the summary
  distrusts.** `requested_mw`, `contract_mv` and `requested_ma` came
  straight from the UCSI reading even when a charging battery proved it
  wrong (for example a Lenovo 65 W PPS charger whose 5 V reading a battery
  charging at 29 W disproves). They are now left out in that case, the rule
  the `charging` verdict already applied; `charger_max_mw` and `pdos` stay.

- **Piped text output carries no ANSI escapes.** The tree and `--list`
  views wrote their color codes into pipes and files too, and `--watch`
  wrote a screen clear before every frame wherever stdout went. Piped or
  redirected text is now plain (the colored output minus its codes), and
  `--watch` clears the screen only on a terminal or with `--color always`,
  separating piped frames with a `---` line; JSON watch frames are
  unchanged.

### Security

- **Text output escapes control and bidi characters in device strings.**
  A USB device chooses its own product, manufacturer and serial strings, and
  0.12.1 printed them raw: an ESC or 8-bit CSI could change terminal state,
  a CR/LF could forge an output row and a bidi override could reverse the
  text around it. The list, tree and `--raw` views now print C0 and C1
  controls (`U+0000`-`U+001F`, `U+007F`-`U+009F`) and the bidi marks and
  overrides (`U+061C`, `U+200E`-`U+200F`, `U+202A`-`U+202E`,
  `U+2066`-`U+2069`) in every device-supplied string as `\u{HEX}` text, the
  ranges upstream WhatCable's `TerminalFieldEncoder` uses. Beyond upstream,
  the line and paragraph separators (`U+2028`-`U+2029`) and the invisible
  `U+200B`, `U+2060`-`U+2064` and `U+FEFF` are escaped too, in the text
  views and the `--report` output, since they can split or hide text. JSON
  output (`--json`, `--json --raw`, the D-Bus snapshot) is unchanged by design:
  serde already escapes C0, and JSON consumers render the strings themselves.

### Known limitations

- **Devices6 never pairs a Thunderbolt (`tb:`) or display (`drm:`) group as
  `reconnected`.** A renumbered Thunderbolt domain, DRM card or MST
  connector (`DP-5` back as `DP-7`) reads as `removed` plus `added`. USB
  dock pairing is unaffected.

### Internal

- Golden output tests (`tests/golden.rs`, `tests/golden/`) pin the default
  tree, `--list`, `--json` and the in-process model snapshot byte for byte
  for 16 fixture scenarios, each modeling a real-world case. The 0.12.1
  output was committed first, so every fix above landed as a reviewed golden
  diff. Regenerate with `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden`.
- `fixture_builder` gains `write_cable_pd_revision` and
  `write_partner_altmode`; `tests/capture.rs` round-trips a fixture through
  `--capture-sysfs`.
- `examples/decode_cable_vdo.rs` takes an optional PD revision; the stale
  `-p usbeehive-core` run lines in the examples are fixed.

- `tests/battery_scenarios.rs` and `write_power_supply` in
  `tests/fixture_builder.rs` cover the power-supply reader, the battery
  verdicts, the 5 s hold, the capacity-free fingerprint and the Lenovo
  UCSI findings; seven battery goldens (`battery_full`,
  `battery_charge_limit_reached`, `battery_firmware_long_life`,
  `battery_on_hold`, `on_battery_with_charger`, `hid_battery_only`,
  `lenovo_ucsi_65w_pps`) and a scan of every golden view for "delivered"
  and "measured".
- Design spec 12(c): the `reconnected` example now reads `notable` false,
  and 8.2 lists `reconnected` with `changed` as never notable, matching
  `src/dbus/emit.rs`.
- Golden fixtures: every synthetic PD 3.x Cable VDO sets latency 1 (about
  1 m) except `zero_vid_cable` and `reserved_values_cable`, so 20 cable and
  battery goldens no longer read "warned" for a reserved latency no real
  cable carries (15 now read clean, four stay proven without the flag,
  `active_usb4_cable` stays warned for its termination).

## [0.12.1] - 2026-09-17

### Fixed

- **`cable.no_emarker` no longer fires against a live 5A contract.** The
  summary property checked only whether the charger advertised more than 3A
  somewhere in its capabilities and whether a cable e-marker current rating
  was visible — never the negotiated operating current.

  On UCSI systems whose PPM does not answer GET_CABLE_PROPERTY the kernel
  registers no `portN-cable` node at all, so the e-marker rating is
  permanently absent and no cable, however good, could satisfy the condition
  away. The hint therefore fired on every big charger, including ports
  running a 20V/5A 100W contract that is itself only legal over a 5A
  e-marked cable — the property contradicted the very payload it shipped
  alongside.

  The property now additionally requires the RDO operating current to sit at
  the spec's 3A default, using the same bounds `ChargingDiagnostic` has
  always applied, so the property and the `CableNoEMarker` bottleneck agree.
  An unknown request (no power-supply node) is no longer treated as evidence
  of a non-e-marked cable.

  This narrows an existing key's firing condition; it is not an interface
  change. The key name is unchanged and the D-Bus interface stays
  `org.usbeehive.Devices5`.

- **`cable.no_emarker` now keys on the active PDO, not the charger's best
  advertisement.** The property still measured the charger side by the
  maximum current offered anywhere in the source capabilities, while
  `ChargingDiagnostic` measured it by the current the *negotiated* PDO
  offers.

  A charger advertising 5V/3A, 9V/3A and 20V/5A, with the device holding the
  9V/3A contract and drawing 3.0A, therefore still tripped the hint while the
  diagnostic correctly stayed silent. The 20V/5A PDO was merely advertised,
  never selected, and says nothing about the cable: the device was drawing
  exactly what its own 3A contract offers, over a PDO a plain 3A cable
  carries perfectly well. This is the PDO layout from the originating bug
  report.

  The property is now condition-identical to the `CableNoEMarker` diagnostic
  on both axes — charger-side current and requested current. One user-visible
  narrowing follows from that identity: a port where the kernel marks no PDO
  active no longer raises the hint at all, matching the diagnostic's
  long-standing behaviour.

  This narrows an existing key's firing condition; it is not an interface
  change. The key name is unchanged and the D-Bus interface stays
  `org.usbeehive.Devices5`.

## [0.12.0] - 2026-09-05

### Added

- **USB BOS (Binary Object Store) decoding — capability vs negotiated data
  rate.** New always-compiled `usbeehive::bos` module parses
  `/sys/bus/usb/devices/*/bos_descriptors`, the blob that says what a device
  is *capable* of, as opposed to `speed` / `rx_lanes` / `tx_lanes` which say
  only what the link *negotiated*.

  Decodes USB 2.0 Extension (`0x02`), SuperSpeed (`0x03`), Container ID
  (`0x04`), SuperSpeedPlus (`0x0A`) and Billboard (`0x0D`). Unknown
  capability types are preserved verbatim rather than dropped. Parsing is
  hostile-input safe: it never panics and never loops on a zero `bLength`,
  and reports partial results via a `truncated` flag.

  The SuperSpeedPlus sublink speed attribute array is fully decoded because
  it is the only honest way to distinguish **Gen 1x2** from **Gen 2x1** —
  both aggregate to 10 Gbps and both report `speed == 10000`.

- **`DeviceSummary.data_rate`** — a `DataRateAssessment` comparing the
  negotiated link speed with the BOS-advertised maximum. Deliberately a
  separate vocabulary from the power-side `Bottleneck` /
  `ChargingDiagnostic`: those are keyed on Type-C port numbers, while a
  data-rate shortfall lands on a plain USB device behind a hub that has no
  port number at all.

  The warning is **conservative by design**. A device is flagged `Degraded`
  only when the negotiated speed falls below the vendor's own
  `bFunctionalitySupport` floor. A device that advertises SuperSpeed but
  declares full functionality at High Speed, and is linked at High Speed, is
  `BelowCapability` — informational, never a warning. Without this rule the
  feature would fire on a large fraction of ordinary, working hardware.

- **New `DataRateDegraded(id, summary, detail)` and `DataRateRestored(id)`
  D-Bus signals**, keyed on the summary `id` string. Both are **additive** —
  the interface stays `org.usbeehive.Devices5`, same as the 0.10.x
  `DeviceChanged` precedent. A verdict change also flips the curated state
  fingerprint, so `DeviceChanged` continues to fire for the same id and
  snapshot-driven consumers stay correct without subscribing.

- **New additive `properties` keys** on `UsbDevice` / `Hub` entries, all
  optional: `usb_capable_speed_mbps`, `usb_capable_speed`,
  `usb_capable_gen`, `usb_capable_rx_lanes`, `usb_capable_tx_lanes`,
  `usb_functional_floor_mbps`, `usb_link_verdict`, `usb_bos_container_id`,
  `usb_altmode_svids`, `usb_altmode_state`, `usb_altmode_failure`, plus the
  flag keys `usb_link_degraded` and `usb_bos_suppressed`. Adding keys to the
  `a(ss)` bag is documented as non-breaking; no tuple shape changed.

- **`UsbDevice.quirks`** — the kernel's per-device quirk bitmask. Bit 17
  (`USB_QUIRK_NO_BOS`) means the kernel deliberately never reads the
  device's BOS, so a missing `bos_descriptors` does **not** imply "USB 2.0
  only". `UsbDevice::bos_suppressed_by_quirk()` distinguishes the two
  causes, and the `usb_bos_suppressed` property key surfaces it to clients
  so they never render "no BOS" as a capability shortfall.

- **Billboard capability decoding** — alternate-mode SVIDs, the
  2-bits-per-mode `bmConfigured` state array, and `bAdditionalFailureInfo`.
  A USB-C monitor that failed to enter DisplayPort alt mode is exactly the
  actionable verdict this project exists to give. Surfaced as facts only —
  no warning flag and no signal — because a Billboard device that never
  attempted a mode is often simply not on a Type-C port.

- `SnapshotJson` gains `data_rate` per entry plus `usb_device.bos` and
  `usb_device.quirks`; `--json` gains `dataRate` and `usb.bos`. All additive
  and serde-default, following the `TypeCPartner.usb_name` precedent.

  A D-Bus consumer spec for client authors lives at
  `.planning/specs/DBUS-BOS-CONSUMER-SPEC.md`.

- **Physical connector model — `port` → `peer` → companion `state`.** Every
  non-root device carries a `port` symlink to the hub-port object it hangs
  off; every root-hub port carries a `peer` symlink to the port on the
  *other* speed half of the same physical receptacle. New additive
  `UsbDevice` fields `port_id`, `port_peer_id`, `port_peer_state` and
  `port_connect_type` expose them.

  `port_peer_state` is the answer to *why* a device linked below its
  capability. The BOS work can say "this hub advertises SuperSpeed but
  negotiated 480 Mbps"; a companion port reading `not attached` says
  "because the SuperSpeed lanes of that connector never trained" — a USB
  2.0-only cable, or a USB-A 2.0 receptacle. The two specs are designed to
  be read together.

- **Hub occupancy and bus-power budget.** `UsbDevice.max_child` and
  `ports_used` (from the downstream port objects' `state`) give "4-port hub,
  2 in use". `UsbDevice.bm_attributes` — the config descriptor's
  `bmAttributes` — finally makes the long-read `bMaxPower` interpretable:
  `self_powered()` tells a device that *draws* 500 mA from one that merely
  declares it while running off its own supply, and
  `hub_power_budget_ma()` / `hub_power_committed_ma()` compare a bus-powered
  hub's ceiling against what its children have declared. Every figure is a
  **declared** maximum, never a measured draw.

- **`UsbDevice::quirk_names()`** renders the already-read `quirks` bitmask as
  `USB_QUIRK_*` names (prefix stripped, ascending by bit), from a snapshot of
  the Linux 7.0 `include/linux/usb/quirks.h`. Bits a build does not know
  render as `bit<N>` rather than disappearing, so a newer kernel still
  reports. "The kernel knows this device is buggy and is working around it"
  is diagnostic gold — `RESET_RESUME` explains devices that re-enumerate
  after every sleep, `NO_LPM` explains one that never power-saves.

- **`UsbDevice.product_db`** — the udev hardware-database model name
  (`ID_MODEL_FROM_DATABASE`, hwdb's rendering of the USB-IF `usb.ids` list),
  read through the `udev` dependency the `watch` feature already carries. A
  device that publishes no `iProduct` string was previously headlined
  `8087:0029`; hwdb names it `AX200 Bluetooth`. The database name also
  frequently encodes capability the vendor's own string hides — `RTS5411
  Hub` (a USB 3.0 part) for a device whose `iProduct` says `4-Port USB 2.0
  Hub`. Advisory and secondary: it never overrides `product`, and is omitted
  when it adds nothing over it.

- **New additive `properties` keys** on `UsbDevice` / `Hub` entries, all
  optional: `port.id`, `port.peer_id`, `port.peer_state`,
  `port.connect_type`, `hub.ports_total`, `hub.ports_used`, `power.source`,
  `hub.power_budget_ma`, `hub.power_committed_ma`, `kernel.quirks`,
  `product_db`. The interface stays `org.usbeehive.Devices5` — no tuple
  shape, method signature, enum or field position changed, and **no new
  signal** was added.

  `port.peer_state` joins the `DeviceChanged` state fingerprint (together
  with the static `power.source` and `kernel.quirks`): a companion port
  training late is exactly the transition consumers want to re-snapshot on.
  `hub.ports_used` and `hub.power_committed_ma` are deliberately **excluded**
  — they move only on plug/unplug, which already fires `DeviceAdded` /
  `DeviceRemoved`. Nothing added can make `DeviceChanged` chatter on an idle
  machine.

- `SnapshotJson` gains eight `usb_device` fields — `port_id`,
  `port_peer_id`, `port_peer_state`, `port_connect_type`, `max_child`,
  `ports_used`, `bm_attributes`, `product_db` — all additive and
  serde-default, following the `usb_device.bos` precedent. `ports_used` is
  `null`, never `0`, when no port object was readable.

  A D-Bus consumer spec for client authors lives at
  `.planning/specs/DBUS-TRIM-CONSUMER-SPEC.md`. It is a deliberately trimmed
  subset of the wider survey in `.planning/specs/FURTHER-WINS.md` /
  `.planning/specs/DBUS-FURTHER-SPEC.md`; runtime-PM state (`pm.*`),
  functional-child identity (`function.*`), interface strings, multi-TT
  detection and an over-current signal are specified there but **not** shipped
  — that document's status table says which is which.

## [0.11.0] - 2026-06-16

### Added

- **New `DeviceChanged(id: String)` D-Bus signal on `org.usbeehive.Devices5`.**
  Emitted when a device or Type-C port that remains present in the snapshot
  transitions to a different user-visible state: connection status (e.g.
  `Charging` → `Connected` after AC unplug), power/data role, transport flags
  (`transport.usb2`, `transport.usb3`, `transport.usb4`, `transport.dp_altmode`,
  `transport.tb`), link speed, USB version, active PDO index, or primary driver.

  The change is detected via a **curated state fingerprint** that deliberately
  excludes raw power magnitudes (`power_in_mw`, `power_out_mw`, `contract_mw`)
  and raw-magnitude properties (`pd_contract`, `charger_max`,
  `usb_max_power_ma`). This means the daemon's ~500 ms poll jitter does not
  generate spurious wakeups for consumers watching the signal.

  This is an **additive change** — the signal is new but the interface name
  stays `org.usbeehive.Devices5` with no wire-format bump. Existing consumers
  that do not subscribe to `DeviceChanged` are unaffected; unknown signals are
  silently ignored by D-Bus clients. `MIN_USBEEHIVE_VERSION` is not changed.

  **Motivation:** pure-snapshot D-Bus consumers (e.g. the
  [usbee](https://github.com/abrauchli/usbee) GNOME Quick Settings indicator)
  had no way to know when a present port changed state — plugging in a charger
  and then unplugging it left the tile stuck on "Charging NW" until the next
  manual re-open. Subscribing to `DeviceChanged` and calling `ListDevices`
  again fixes the stale tile without polling.

## [0.10.0] - 2026-06-10

### Changed (breaking — D-Bus interface)

**D-Bus interface bumped `org.usbeehive.Devices4` → `org.usbeehive.Devices5`,
hard cut, no alias.** Continues the 0.9.0 honest-units theme, this time for
the headline wattage itself. The kernel's UCSI driver derives `voltage_now`
and `current_now` from the negotiated PD contract (selected PDO voltage ×
RDO *operating current*) — they are never measured flow. A sink that is
e.g. battery-charge-limited at 80% may hold a healthy 65W contract while
requesting only 15W; presenting that 15W as "charging at 15W" reads as a
bad cable. The wire now separates the two numbers:

- **`power` tuple grows a field: `(uus)` → `(uuus)`** —
  `(power_in_mw, power_out_mw, contract_mw, power_role)`. `power_in_mw`
  keeps its position and fallback chain but is now documented as the
  sink's *requested* operating power (render as "up to N W"); the new
  `contract_mw` is what the active PDO contract *allows* (`0` = no
  contract inferred). `contract_mw > power_in_mw` ⟹ the sink is limiting
  its own draw. Positional unpackers must shift `power_role` from index 2
  to index 3. `ListDevices` becomes
  `a(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)`.
- **New `bottleneck` variant `SinkLimit`** (always `is_warning == false`,
  so it never raises `CapabilityDegraded`): the contract is healthy but
  the sink requests < 80% of it — typically a battery charge limit or
  thermal policy. Distinguishes benign sink policy from the
  cable/negotiation bottlenecks the app exists to catch. Covered by the
  existing unknown-variant fallback rule for older clients.
- `DeviceLimit` / `Fine` diagnostic prose reworded to stop claiming
  measured flow: "Contract limited to NW" / "Charging at up to NW".

The CLI follows suit: `Charging in: 15W` → `Charging in: up to 15W (65W
contract)` when the contract allows more than the request, and `--json`
gains `power.contractMW`. The [usbee](https://github.com/abrauchli/usbee)
GNOME extension consumes the new wire as of its matching release and
requires `usbeehived` ≥ 0.10.0.

### Added

- **Type-C port ↔ USB device correlation via partner USB child node.**
  `TypeCPartner` now carries `usb_name` — the basename of the kernel's
  bus-port child directory under the partner sysfs dir (e.g. `"2-2"`),
  the canonical port↔USB-device linkage. `build_summaries` uses it to
  look up the correlated `UsbDevice` and passes it to `from_typec_port`.
  Chargers enumerate no USB device so the lookup is a silent no-op there.
  A new additive `usb_device` properties key carries `usb:<bus_port>` (the
  stable-id cross-reference form) so UIs can link the two entries. No wire
  change — additive key, `TypeCPartner.usb_name` is serde default-empty.
- **USB product string subtitle fallback.** Partners with no PD Discover
  Identity now show the USB product string as the subtitle (e.g. "Pixel 7")
  instead of "Device connected". Precedence: identity VDO label >
  USB product/manufacturer > "Device connected".
- **Negotiated-speed refinement of `cable.data_speed_limit`.** A new
  `negotiated_cable_speed` helper maps the correlated USB device's link
  speed to a `CableSpeed` tier. The existing VDO-based trigger is
  complemented by a confidence check (trigger b): when the partner
  advertises more than the cable is rated for AND the link did not exceed
  the cable's rating, the cable is observed evidence of the limit.
  Negotiated speed alone is not a trigger — without the partner's
  advertised capability there is no evidence the cable is implicated
  (guards the Pixel-7 no-identity case from false positives).

- **PD capabilities pair with ports via the partner's `usb_power_delivery`
  symlink.** Real kernels publish no `parent_port*` attribute on
  `/sys/class/usb_power_delivery/pdN` nodes — the partner directory's
  `usb_power_delivery` symlink (falling back to the `pdN` child directory)
  is the canonical linkage, and it now takes precedence in pairing. On
  multi-port machines the charger's full PDO list, `charger_max`, and the
  inferred active PDO finally surface on the right port. Includes a bugfix:
  `PowerDeliveryPort`'s derived `Default` left `parent_port_number` at `0`,
  spuriously pairing every unlinked PD node with Type-C port 0; it now
  defaults to `-1` ("not linked") as documented, and the sysfs reader
  parses the attribute when present.
- **No-e-marker 3A heuristic.** New `bottleneck` variant `CableNoEMarker`
  (`is_warning == true`, covered by the unknown-variant fallback rule):
  the sink's RDO current is pinned at 3A while the selected PDO offers
  more and no cable e-marker is visible — the signature of a non-e-marked
  cable, which the spec caps at 3A. Alongside it, a soft `properties` key
  `cable.no_emarker = "true"` fires whenever a charger advertises >3A but
  no e-marker rating is visible (phrased "not visible", never "missing" —
  some UCSI firmwares don't populate cable nodes at all). The CLI renders
  it as "No cable e-marker visible (3A limit may apply)". `DeviceLimit`
  detail now carries the same benign hint as `SinkLimit` ("often the
  device's own policy…") so a low contract doesn't read as a cable
  accusation.
- **Cable data-speed cross-check.** When a Hub/Peripheral partner's UFP
  VDO1 advertises a higher USB speed than the e-marked cable is rated
  for, a new `properties` key `cable.data_speed_limit` carries the
  cable's speed label (e.g. `"USB 2.0"`). The CLI renders it yellow as
  "Cable limits data to USB 2.0" — a slow cable on a fast device is the
  app's headline use case. New decoder `pd::decode_ufp_vdo_highest_speed`;
  `CableSpeed` now derives `Ord` (variants are locked in ascending speed
  order).

### Fixed

- **PDO values now parse on real kernels.** The kernel's typec pd class
  formats PDO attributes with unit suffixes (`5000mV`, `3000mA`, `45000mW`)
  and places a runtime-PM `power` directory inside `*-capabilities/`. The
  reader expected bare integers (the test-fixture convention), so on live
  hardware every PDO decoded as 0V/0A/0W plus one junk all-zero entry.
  Suffixes are now tolerated, the `power` directory is skipped, and the
  fixtures write kernel-style suffixed values. Likewise, real kernels
  publish no `type` attribute and no parseable index where the reader
  looked for them — both are encoded in the entry's directory name
  (`5:programmable_supply`), which now drives the fallback, so PPS
  profiles render their voltage range and `pdo_list[].index` is the
  spec's 1-based position instead of a constant 0.

### Internal

- `ChargingDiagnostic::evaluate` takes a third `requested_mw` argument
  (the RDO operating power; pass `0` when unavailable) and a fourth
  `requested_ma` (the RDO operating current in mA; `0` = unknown).
- `TypeCPowerSupply::negotiated_power_mw` and `PowerSummary` docs
  rewritten to state the negotiated-ceiling (not measurement) semantics;
  the misleading "live wattage is the ground truth" comment is gone.

## [0.9.0] - 2026-06-08

### Changed (breaking — D-Bus interface)

**D-Bus interface bumped `org.usbeehive.Devices3` → `org.usbeehive.Devices4`,
hard cut, no alias.** `BUS_NAME` (`org.usbeehive.Devices`), `OBJECT_PATH`
(`/org/usbeehive/Devices`), the 21-field per-entry signature, and every
method/signal are all unchanged. The break is confined to two `properties`
machine-key renames. Both keys were being read as live measurements when
each is in fact a *declared maximum*, so the names now say so:

- `usb_power_ma` → `usb_max_power_ma` — the USB `bMaxPower` descriptor draw
  ceiling (raw mA, 5 V assumed), not the instantaneous draw.
- `cable_current` → `cable_max_current` — the cable e-marker current
  *rating*, now parallel to its honest sibling `cable_max_power`.

The CLI text renderer relabels them to **"Max bus power (mA)"** and
**"Cable max current"** to match. The [usbee](https://github.com/abrauchli/usbee)
GNOME extension consumes the new keys as of its matching release and
requires `usbeehived` ≥ 0.9.0. A client that still queries the old key
strings simply stops finding those two rows — no value or signature change.

### Added

- **Pretty CLI labels for `transport.*` / `cable.trust.*` flag properties.**
  The boolean machine-key flags introduced by the 0.7.0 / 0.8.0 wire bumps
  (USB 2.0/3.x/4 link, DisplayPort / Thunderbolt 3 altmode, cable-trust
  zero-VID / unknown-VID / reserved-bits-set warnings) were falling through
  to their raw `key: true` form in the text renderer. A new
  `property_flag_label` plus a central `write_property` renderer now emit
  English labels, drop the trailing `: true` on flag keys, and color the
  `cable.trust.*` authenticity warnings YELLOW. Value-bearing and unknown
  keys keep their existing `Label: value` / raw passthrough, so daemon-side
  additions still render without a CLI change.

### Fixed

- **Live UCSI wattage is now reported even without a linked PD port.** On
  laptops where the kernel exposes no source-capabilities directory and the
  `pdN` nodes carry no `parent_port`, a real contract (e.g. a phone sourcing
  5V @ 3A) was dropped because the live reading was only consulted under
  `if let Some(pd_port)`. The port came out `power_in_mw=0`, got filtered
  out by usbee, and rendered "Powering 0.0 W". The live wattage is now read
  straight off `port.power_supply` and attributed by `power_role`,
  independent of PD-node linkage.
- **Friendlier headline when the iProduct descriptor is empty.** Built-in
  chips with no iProduct string (e.g. Intel's `8087:0029` Bluetooth radio)
  were headlined as the bare `VID:PID`. `DeviceSummary.headline` now falls
  back through `"<vendor> <class>"` → `"<class>"` → `"<vendor>"` →
  `"<vid>:<pid>"`. The topology tree view still uses the stable `vid:pid`
  identifier deliberately.

### Internal

- D-Bus integration tests for `transport.usb4` and active-PDO inference.
- Documented the `--features dbus` install path for the usbee GNOME extension.
- CI: force JavaScript actions onto Node.js 24; `cargo fmt` format-check fix.

## [0.8.0] - 2026-05-26

### Added

- **USB4 detection — `transport.usb4` machine-keyed property.** USB4 is
  not an altmode; it's negotiated at the USB-PD enter-mode layer and only
  surfaces through the `thunderbolt` subsystem. New
  `/sys/bus/thunderbolt/devices/` reader detects USB4-capable links and
  emits `transport.usb4=true` on Type-C ports with a partner when the
  system has both a USB4-capable host adapter (`generation >= 4`) and an
  attached USB4-capable router. TBT3-only docks under a USB4 host
  correctly stay silent.
- New `thunderbolt::ThunderboltRouter` plain-data type (`route`, `domain`,
  `is_host`, `generation`, vendor/device IDs and names, `unique_id`).
- New `Sysfs::thunderbolt_routers()` enumerator and
  `Sysfs::thunderbolt_dir()` helper.
- `Snapshot.thunderbolt_routers` field; `DeviceManager` exposes
  `thunderbolt_routers()` accessor.
- **Active PDO inference from live UCSI voltage.** `PowerDeliveryPort`
  gains `infer_active_source_pdo(live_mv)` which marks the source PDO
  matching the contracted voltage (fixed/battery within 500 mV
  tolerance; PPS/Variable by range). `summary::from_typec_port` invokes
  it when a UCSI psy is online and reports `voltage_now`, so the wire's
  `active_pdo_index` now resolves against real hardware instead of
  always returning `-1`.

### Changed (breaking — library API)

- `sysfs::manager::build_summaries` signature extended with a fourth
  `&[ThunderboltRouter]` argument carrying the Thunderbolt / USB4 router
  list. Pass `&[]` if you don't have the data.

D-Bus interface name is unchanged (`org.usbeehive.Devices3`). The two
new keys (`transport.usb4`, populated `active_pdo_index`) are additive
on the existing wire — clients that ignore unknown property keys are
unaffected.

## [0.7.0] - 2026-05-26

### Changed (breaking — D-Bus interface)

**D-Bus interface bumped `org.usbeehive.Devices2` → `org.usbeehive.Devices3`,
hard cut, no alias.** `BUS_NAME` (`org.usbeehive.Devices`) and
`OBJECT_PATH` (`/org/usbeehive/Devices`) unchanged. The wire gains a
structured PDO list and an active-PDO index. Three families of new
machine-keyed properties are added on top: cable trust signals,
active-transport flags. The GNOME extension port hadn't shipped against
0.6.0 yet, so this is a coordinated break-and-bump rather than a
deprecate-and-shim cycle.

#### Wire changes

- `ListDevices` element gains two trailing fields. Full per-entry signature
  becomes
  `a(ssssssssssqqsa(ss)ius(uus)(bsssb)a(usuuuub)i)`:
  - `pdo_list: a(usuuuub)` — `(index, kind, voltage_mv, max_voltage_mv,
    current_ma, power_mw, is_active)` per source PDO. Empty when the
    entry has no companion `PowerDeliveryPort`.
  - `active_pdo_index: i` — index into `pdo_list`, or `-1`.
- New `PdoEntry` wire type mirrors `crate::power::PowerDataObject`.
  `kind` is the label string (`"Fixed"` / `"Battery"` / `"Variable"` /
  `"PPS"` / `"Unknown"`).
- The legacy `charger_max` machine-key property is retained for back-compat;
  the structured `pdo_list` is the source of truth for UI rendering of
  charger PDO advertising.

#### New machine-keyed properties (a(ss) bag)

Pushed only when their flag fires — absence is the "off" state. Adding new
keys is non-breaking; the migration table is exhaustive for what 0.7.0
adds.

- `cable.trust.zero_vid=true` — cable ID Header VDO reports `vendor_id == 0`.
- `cable.trust.vid_unknown=true` — non-zero VID not in the bundled USB-IF
  vendor DB.
- `cable.trust.reserved_bits=true` — Cable VDO sets bits that USB-PD R3.x
  defines as reserved (bit 3 always; bits 7-8 for passive cables only).
- `transport.usb2=true` — UsbDevice with negotiated speed 1..=480 Mbps.
- `transport.usb3=true` — UsbDevice with negotiated speed ≥ 5000 Mbps.
- `transport.dp_altmode=true` — Type-C partner advertises SVID `0xFF01`
  (VESA DisplayPort).
- `transport.tb=true` — Type-C partner advertises SVID `0x8087`
  (Intel Thunderbolt 3).

#### Library type changes

- `cable::CableInfo` gains `trust: CableTrust { zero_vid, vid_unknown,
  reserved_bits_set }`. Populated once in `from_typec_cable`.
- `typec::TypeCPartner` gains `altmodes: Vec<TypeCAltMode>` populated from
  `port{N}-partner.{M}/` sibling altmode directories.
- `pd::cable_vdo_reserved_bits_set(vdo, is_active)` — new helper.
- `summary::is_phone()` signature changes to take an `&[UsbInterface]`
  slice — the new heuristic stack inspects interface descriptors.

### Fixed

- **Android phone misclassification (Cat S61 + others).** `is_phone()`
  previously only matched Apple+iphone or `product.contains("android")`,
  so any handset whose iProduct is the model name fell through to the
  inner CDC-ACM branch and got `DeviceClass::Serial` — surfaced as a
  terminal icon in the GNOME extension. New signal stack:
  1. ADB function signature `0xFF/0x42/0x01` (bullet-proof).
  2. PTP `0x06/0x01/0x01` paired with any vendor-class (`0xFF`) interface.
  3. `PHONE_VIDS` allowlist (Google, Samsung, Bullitt, Sony, OnePlus,
     Xiaomi, Huawei, ZTE, HTC, LG, MediaTek, Meizu, Oppo, Qualcomm)
     paired with PTP or vendor-class.
  Pure PTP-only DSLRs (Canon, Nikon) stay classified as Camera/Unknown.

## [0.6.0] - 2026-05-13

### Changed (breaking — D-Bus interface + lib API + CLI JSON output)

**D-Bus interface bumped `org.usbeehive.Devices1` → `org.usbeehive.Devices2`,
hard cut, no alias.** `BUS_NAME` (`org.usbeehive.Devices`) and
`OBJECT_PATH` (`/org/usbeehive/Devices`) unchanged. The interface
restructures the per-entry payload from prose `bullets` (the strings
displayed in `usbeehive`'s terminal output) into structured top-level
fields plus a `properties: a(ss)` bag of `(machine_key, value)` pairs.
The lib type [`DeviceSummary`] and the CLI's `--json` output mirror
the same structural shape — three surfaces, one source of truth.

The English display vocabulary for terminal rendering moves from
`src/summary.rs` (data layer) to `src/output.rs` (CLI renderer).
Clients consuming the wire / JSON receive machine keys only; they own
their translation table.

#### Wire / lib type changes

- `DeviceSummary.bullets: Vec<String>` is **gone**. Replaced by
  `DeviceSummary.properties: Vec<(String, String)>` with machine keys.
- New top-level fields on `DeviceSummary` and `DeviceEntry`:
  `device_class`, `device_subclass`, `link_speed_mbps`, `usb_version`,
  `power`, `vendor`, `product`, `vendor_id`, `product_id`,
  `primary_driver`.
- New `Status::Sourcing` variant — fires when the host is sourcing PD
  power out through a Type-C port (e.g. charging a phone).
- New `DeviceClass` enum: `Keyboard | Mouse | InputTablet | Gamepad |
  Storage | Display | Audio | Camera | VideoCapture | Printer | Phone
  | Hub | NetworkWired | NetworkWireless | SecurityKey |
  SmartcardReader | Bluetooth | Serial | Unknown`. `device_class` is
  `Unknown` for `Category::TypeCPort` (Type-C ports don't get a class).
- New `PowerSummary` / `PowerRole` types. `power_role` reflects the
  current contract direction (`Source` / `Sink`) when one exists,
  falling back to `DualRole` for dual-role-capable ports with no
  active contract, or `Unknown` for non-PD entries.
- `Diagnose(port)` return type is now `(present: b, bottleneck: s,
  summary: s, detail: s, is_warning: b)` — the leading `present` bool
  unambiguously distinguishes "no diagnostic computed" from
  "`bottleneck: Fine`".

#### Regex → structured field migration

For clients (USBee, dbus-monitor scripts) currently parsing prose
bullets:

| Today's regex / heuristic                            | Replaced by                          |
|---|---|
| `WATT_RE` (`/(\d+(?:\.\d+)?)\s*W\b/`)                | `power.power_in_mw` / `power_out_mw` |
| `DIRECTION_RE` (`/\b(sink\|source)\b/`)              | `power.power_role`                   |
| `USB_VERSION_RE` (`/\bUSB\s+\d…/`)                   | `usb_version`                        |
| `SPEED_RE` (`/(\d+(?:\.\d+)?)\s*(Gb\|Mb\|Kb)\/s/`)   | `link_speed_mbps`                    |
| substring scan `limited to` / `swap` / `degraded`    | `charging_diag.is_warning`           |
| per-bullet label-classifier regex                    | `properties[i].0` (machine key)      |
| headline substring → icon                            | `device_class` enum + `icon` string  |

#### Bullet text → property key migration

| Old bullet prose                       | New property key (`a(ss)` first column) |
|---|---|
| `Serial: ABC123`                       | `serial`                                |
| `Removable` / `Built-in`               | `mount` (value `removable` / `fixed`)   |
| `Drivers: usbhid, btusb`               | `drivers` (only when 2+ drivers); single driver moves to top-level `primary_driver` |
| `VID:PID 05ac:12a8`                    | top-level `vendor_id`, `product_id` (uint16) |
| `Data: host`                           | `data_role`                             |
| `Power mode: …`                        | `power_mode`                            |
| `PD revision: 3.0`                     | `pd_revision`                           |
| `Plug orientation: normal`             | `plug_orientation`                      |
| `Negotiated power: 20.0V @ 5.00A — 100W` | `pd_contract` (voltage/current); watts via `power.power_in_mw` |
| `Cable speed: USB 3.2 Gen 2`           | `cable_speed`                           |
| `Cable current: 5A`                    | `cable_current`                         |
| `Cable max power: 100W`                | `cable_max_power`                       |
| `Active cable` / `Passive cable`       | `cable_type` (value `active` / `passive`) |
| `Cable vendor: Realtek`                | `cable_vendor`                          |
| `Charger max: 100W`                    | `charger_max`                           |
| `Power: 500 mA` (USB bus-powered draw) | `usb_power_ma` (raw mA, voltage assumed 5 V) |

#### Enum extensibility convention

Adding a new variant to `DeviceClass` / `Status` / `PowerRole` /
`Bottleneck` (or any future enum on the wire) is a **non-breaking
change**. Clients MUST treat any unrecognized string as `Unknown` and
fall back to category-based behaviour. Removing or renaming variants
requires an interface bump.

Property keys follow the same rule — adding new keys is additive
(non-breaking); renaming or removing requires an interface bump.

#### `device_class` classification fidelity (day-one)

| Class               | Signal                                                          |
|---|---|
| `Keyboard` / `Mouse` | HID interface (class `0x03`) protocol `0x01` / `0x02`           |
| `Storage`           | Mass Storage interface (class `0x08`)                            |
| `Audio` / `Camera` / `VideoCapture` / `Printer` / `SmartcardReader` | matching interface base class |
| `Bluetooth`         | Wireless (`0xE0`) subclass `0x01` protocol `0x01`                |
| `NetworkWired` / `Serial` | CDC subclass (`0x06`/`0x02`) **or** known driver name allowlist |
| `Phone`             | Apple iPhone (VID + product); Android product string             |
| `SecurityKey`       | Yubico/Nitrokey VID, or product match (`yubikey`, `fido`, …)    |
| `Hub`               | `device_class == 0x09`                                          |
| `Gamepad` / `InputTablet` | HID + product-string heuristic                            |
| `Unknown`           | fallthrough — additive granularity later via new variants        |

#### USBee migration

The USBee GNOME extension will land its Devices2 port in lockstep
with this release. Replace the `Devices1` proxy interface name with
`Devices2` and drop every regex listed above in favor of the
structured fields. Property labels go through USBee's `_()` gettext —
the daemon-emitted machine keys are the binding layer, not the
display strings.

## [0.5.1] - 2026-05-09

Lint-only patch release. No behavior, API, or D-Bus interface changes.

### Fixed

- `cargo fmt --all`: re-flow long expression and chained iterator blocks
  that the original D-Bus daemon work landed unformatted.
- Replace 7× `&[x.clone()]` test-fixture argument patterns in
  `src/sysfs/manager.rs` with `std::slice::from_ref(&x)` to satisfy
  `clippy::cloned_ref_to_slice_refs` under `-D warnings`.
- Refactor `tests/dbus_interface.rs` so the crate-level `//!` doc
  comment is unconditional and only the dbus-dependent code is gated
  on `#[cfg(feature = "dbus")]`. Previously the entire file was
  cfg-gated, which stripped the doc comment when the feature was off
  and tripped `missing_docs` under CI's `cargo clippy --all-targets
  -- -D warnings` invocation.

## [0.5.0] - 2026-05-09

**Project renamed: `whatcable` → `usbeehive`.** At the request of the
original WhatCable author Darryl Morley, this Rust port no longer ships
under the `whatcable` name. The project, crate, CLI binary, daemon, and
D-Bus interface have all been renamed; thanks to Darryl for suggesting
the new name.

### Changed

- **Crate name:** `whatcable` → `usbeehive` (install with
  `cargo install usbeehive`). The previous `whatcable` crate is retired
  on crates.io with a redirect README; older versions are yanked.
- **CLI binary:** `whatcable` → `usbeehive`.
- **Daemon binary:** `whatcabled` → `usbeehived`.
- **D-Bus bus name / object path / interface:**
  `org.whatcable.Devices` → `org.usbeehive.Devices`,
  `/org/whatcable/Devices` → `/org/usbeehive/Devices`,
  `org.whatcable.Devices1` → `org.usbeehive.Devices1`. Existing D-Bus
  clients must update their proxy bindings.
- **Repository home:** [`abrauchli/whatcable`](https://github.com/abrauchli/whatcable)
  → [`abrauchli/usbeehive`](https://github.com/abrauchli/usbeehive). Full
  history was preserved in the move; the old repo is archived and points
  here.

### Added (carried over from unreleased)

- **Optional D-Bus interface (`dbus` feature).** New `usbeehive::dbus`
  module exposing `org.usbeehive.Devices1` (object path
  `/org/usbeehive/Devices`) with `ListDevices`, `ListPorts`, `Diagnose`,
  `SnapshotJson`, `Refresh` methods, `Version` / `DeviceCount`
  properties, and `DeviceAdded` / `DeviceRemoved` /
  `CapabilityDegraded` / `CapabilityRestored` signals. Disabled by
  default — pulls in `zbus` only when requested.
- **`usbeehived` daemon binary** (built with `--features dbus`). Runs
  the libudev hot-plug loop in a background thread and emits D-Bus
  signals as the snapshot changes. Suppresses signals on the initial
  baseline refresh so already-plugged devices don't re-fire as fresh
  events.
- **`Snapshot::diff(&Snapshot) -> SnapshotDiff`** — added/removed
  device ids plus newly-degraded / resolved Type-C port numbers. Backs
  the daemon's signal classification but is independently useful to
  library consumers.
- **`DeviceSummary::id() -> String`** — stable
  `"typec:<port_name>"` / `"usb:<bus_port>"` identifier, used as the
  diff key.
- `examples/dbus_client.rs` — minimal `zbus` client that lists devices
  and queries port 0's diagnostic.

### Migration from `whatcable` 0.4.0

```toml
# Cargo.toml — change the dependency name and version:
- whatcable = "0.4"
+ usbeehive = "0.5"
```

```rust
// Code — global rename:
- use whatcable::{DeviceManager, pd::*};
+ use usbeehive::{DeviceManager, pd::*};
```

```sh
# D-Bus clients — update bus name and interface:
- gdbus call --session --dest org.whatcable.Devices …
+ gdbus call --session --dest org.usbeehive.Devices …
```

The library API is otherwise identical to `whatcable` 0.4.0 plus the
D-Bus additions listed above; no breaking type / function changes
beyond the rename.

## [0.4.0] - 2026-05-08

Topology + link-speed surface: the USB tree view is now the default CLI
output, and the helpers that drive it are public on the library.

### Added

- **Tree topology view as the new default CLI output.** Renders the USB
  bus with `├─ └─` branches; each device is colored by its upstream link
  speed (gray → magenta, Low Speed through USB4) so bottlenecks are
  visible at a glance without per-line speed labels. Includes a legend
  at the bottom and italic styling for hubs. Empty root hubs are hidden;
  orphan devices (no enumerated parent, e.g. fixture-only) are still
  rendered as top-level roots.
- `--list` flag — restores the previous flat per-device view.
- `--tree` flag — explicit form of the new default.
- **`UsbDevice::parent_bus_port() -> Option<String>`** — sysfs
  identifier of the parent device, `None` for kernel root hubs.
- **`usb::tree_roots(&[UsbDevice]) -> Vec<&UsbDevice>`** — devices with
  no parent in the slice (root hubs + orphans), the entry points for a
  topology walk over `UsbDevice::children`.
- **`LinkSpeed` enum + `link_speed_tier(u32) -> LinkSpeed` +
  `UsbDevice::link_speed_tier()`** — a stable, switchable tier instead
  of raw Mbps thresholds. Adds a 40 Gbps USB4 tier the previous
  bucketing collapsed into "USB4 20 Gbps".

### Changed

- `speed_label(u32)` is now `link_speed_tier(speed).label()`. Existing
  labels (and their tests) are preserved verbatim.
- `src/sysfs/usb.rs::build_topology` and `src/output.rs` (tree renderer)
  drop their private parent-resolution / root-collection helpers in
  favor of the public API.

## [0.3.1] - 2026-05-02

Metadata-only patch release.

### Changed

- `repository` and `homepage` in `Cargo.toml` now point to
  `github.com/abrauchli/whatcable` (the active fork at the time;
  later renamed to `abrauchli/usbeehive`) instead of the upstream
  Zetaphor repo.
- MSRV correctly declared as `1.85` (was `1.74` in 0.3.0; the actual
  build hasn't worked on 1.74 since `clap_lex 1.1` adopted edition
  2024). Users running stable Rust are unaffected.

## [0.3.0] - 2026-05-02

Major rewrite: the crate gains a real library API behind feature flags,
a fixture-driven test suite, and several long-standing Type-C parsing
bugs are fixed. Same install path (`cargo install whatcable`), same
binary name (`whatcable`).

### Added

- **Feature-gated library API.** Three layers, each toggled by a Cargo feature:
  - **(default-off `cli`)** — the `whatcable` binary (clap + JSON / text rendering).
  - **(default-on `sysfs`)** — Linux `/sys` enumeration: `Sysfs` handle with
    injectable root, `DeviceManager`, `Snapshot`, `Error`, `Result`.
  - **(default-on `watch`)** — libudev hotplug: `watch::Watcher`,
    `watch::run_loop`, debounced render loop with `SIGINT` / `SIGTERM` handling.
  - Pure-decoder library use: `default-features = false`. Only `serde` is pulled.
- **`Sysfs::with_root(path)`** — injectable sysfs root for fixture-based testing
  and offline analysis. `Sysfs::try_with_root(path)` validates the path is a
  directory, returning `Error::InvalidRoot` otherwise.
- **`DeviceManager::with_sysfs(sysfs)`** + `Snapshot` struct — exposes the
  structured `usb_devices`, `typec_ports`, `pd_ports`, and `summaries`
  together so callers don't have to reach through accessor methods.
- **`TypeCPowerSupply::negotiated_power_mw()`** — `i128`-safe live wattage
  helper, computed from `voltage_now × current_now`. Used by both the
  human-readable bullet and the JSON `negotiatedPowerMW` field.
- **`--sysfs-root <PATH>`** CLI flag, useful for running the binary against
  captured fixture trees (and used by the new end-to-end smoke tests).
- Five runnable `examples/` — `decode_cable_vdo`, `cable_info`,
  `list_devices`, `snapshot_diff`, `print_changes`.
- 98 tests, up from ~30. Includes end-to-end CLI smoke tests that build a
  sysfs tree on disk and exercise the binary, plus integration tests
  covering charging diagnostics, PPS PDO parsing, deep USB topology, and
  cable-bottleneck detection.
- New CI workflow (`.github/workflows/ci.yml`): test matrix
  (default + `--no-default-features`), `cargo fmt --check`, `cargo clippy
  --all-targets -D warnings`, MSRV (1.85) build, rustdoc with `-D warnings`.
- Crate-level doc comments on every public item; runnable doctest in `lib.rs`.
- This `CHANGELOG.md`.

### Changed

- Library reorganisation. The previous flat `whatcable::*` re-exports remain
  the recommended entry point (`whatcable::DeviceManager`, `whatcable::pd::…`),
  but internal modules moved: sysfs IO is now under `whatcable::sysfs::*`.
- `ProductType` and `PdoType` use `#[derive(Default)]` + `#[default]` rather
  than hand-written `impl Default`.
- Workspace-wide rustfmt; clippy clean under `-D warnings`.

### Fixed

These four bugs existed in 0.2.1 but were only surfaced by the new
fixture-driven integration tests:

- **Type-C `read_identity` pushed VDOs in alphabetical filename order**
  (`cert_stat`, `id_header`, `product`, …) instead of USB-PD spec order
  (`id_header` first). Decoders treat `vdos[0]` as the ID Header and
  `vdos[3]` as the Cable VDO, so this silently mis-decoded every real
  cable / partner read from sysfs. Now walks a fixed `SPEC_ORDER` list,
  padding missing slots with `0` for stable indexing.
- **Type-C port enumeration accepted sibling entries** like
  `port0-partner` / `port0-cable` / `port0-plug0` as if they were ports,
  because the filter only checked `name.starts_with("port")` without
  requiring the trail to be numeric. Fix: reject any sibling whose
  trailing characters aren't all ASCII digits.
- **PPS PDO parsing used `voltage_mv = 0`** unless `maximum_voltage` was
  also missing. PPS / variable-supply PDOs publish `minimum_voltage` +
  `maximum_voltage` instead of a single `voltage` file; the parser now
  falls back to `minimum_voltage` whenever `voltage` itself is absent.
- **Deep USB topology dropped intermediate nodes**: `build_topology`
  cloned children from a pre-snapshot, so a `5-2.1.1` device ended up in
  the flat list, but its parent `5-2.1` was attached to `5-2.children`
  with empty `.children`. Fix: process devices deepest-first.

### Migration from 0.2.1

For most users — `cargo install whatcable` works exactly as before;
binary behavior is unchanged.

For library consumers:

- The previous `UsbDevice::enumerate()` / `TypeCPort::enumerate()` /
  `PowerDeliveryPort::enumerate()` (which read `/sys` directly) are gone.
  Use `whatcable::Sysfs::linux().usb_devices()` etc., or
  `DeviceManager::new()` for the bundled aggregate.
- `whatcable::manager::DeviceManager` moved to `whatcable::DeviceManager`
  (re-exported from the new `whatcable::sysfs::manager`).
- Want to drop the libudev / clap dependency tree? Set
  `default-features = false` and pick exactly the layer you need.

## [0.2.1] - 2025

- Switch CI to `ubuntu-latest` with apt.
- Cast signal handler through `*const ()` for clippy fn-to-int lint.
- Re-enable `watch` feature by default.

[Unreleased]: https://github.com/abrauchli/usbeehive/compare/v0.15.0...HEAD
[0.15.0]: https://github.com/abrauchli/usbeehive/compare/v0.14.0...v0.15.0
[0.14.0]: https://github.com/abrauchli/usbeehive/compare/v0.13.1...v0.14.0
[0.13.1]: https://github.com/abrauchli/usbeehive/compare/v0.13.0...v0.13.1
[0.13.0]: https://github.com/abrauchli/usbeehive/compare/v0.12.1...v0.13.0
[0.12.1]: https://github.com/abrauchli/usbeehive/compare/v0.12.0...v0.12.1
[0.12.0]: https://github.com/abrauchli/usbeehive/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/abrauchli/usbeehive/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/abrauchli/usbeehive/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/abrauchli/usbeehive/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/abrauchli/usbeehive/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/abrauchli/usbeehive/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/abrauchli/usbeehive/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/abrauchli/usbeehive/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/abrauchli/usbeehive/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/abrauchli/usbeehive/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/abrauchli/usbeehive/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/abrauchli/usbeehive/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/abrauchli/usbeehive/releases/tag/v0.2.1
