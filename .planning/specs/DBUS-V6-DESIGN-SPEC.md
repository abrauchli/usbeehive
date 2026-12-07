# Devices6 design spec: org.usbeehive.Devices6

> 2026-12-07. Phase 2 deliverable for WIRE-01 and WIRE-02. Phase 3 implements
> it as a skeleton (WIRE-04); Phases 4-9 extend it by adding keys, enum tokens
> and verdict codes. Companion consumer spec:
> `.planning/specs/DBUS-V6-CONSUMER-SPEC.md`.
> Convention: `(inferred)` marks a choice made while writing this spec that no
> D-XX decision in `02-CONTEXT.md` fixes. Everything else restates a locked
> decision, cited by ID.

## 1. Scope and status

This spec governs the Devices6 wire contract: the interface that `usbeehived`
publishes on the session bus from usbeehive 0.13.0. Phase 3 builds it; Phases
4-9 extend it only by adding keys, sections, enum tokens and verdict codes,
never by reshaping anything defined here. A change that would reshape it is a
Devices7, and the shape below exists to make that unnecessary.

This phase changes no code. It is a paper design; `src/`, `tests/` and the
usbee repo are untouched.

Inputs it was written from:

- `.planning/phases/02-devices6-interface-design/02-CONTEXT.md` (D-01 to D-15)
- `.planning/specs/WHATCABLE-SYNC.md`, section "D-Bus interface revision (user
  direction, 2026-12-07)", and its feature list B1-B16
- `.planning/REQUIREMENTS.md` (WIRE, CHG, LINK, NET, DISP, LIVE, MODEL-06,
  OUT-01, FIX-08)
- `src/dbus.rs` (the Devices5 contract: module docs, `DeviceEntry`,
  `PowerEntry`, `PdoEntry`, `DiagnosticEntry`, the interface block)
- `src/summary.rs` (`Category`, `Status`, `DeviceClass`, `PowerRole`,
  `DeviceSummary::id`, `from_usb_device`, `from_typec_port`)
- `src/sysfs/typec.rs` and `src/typec.rs` (`port_name`, raw role attributes)
- `src/sysfs/manager.rs` (`transport.usb4`, `FINGERPRINTED_PROPERTY_KEYS`)
- `src/power.rs` (`PdoType::label`), `src/diagnostic.rs` (`Bottleneck`),
  `src/bos.rs` (`DataRateVerdict::label`, `AltModeState::label`,
  `failure_reasons`), `src/pd.rs` (`cable_speed_label`,
  `cable_current_label`, `ProductType`), `src/thunderbolt.rs`
- `.planning/specs/DBUS-BOS-CONSUMER-SPEC.md` section 3 and
  `.planning/specs/DBUS-TRIM-CONSUMER-SPEC.md` sections 3.1-3.6 (value formats
  and vocabularies of the existing keys)
- `.planning/phases/01-golden-harness-and-decode-fixes/01-CONTEXT.md` D-14
  (`transport.dp_advertised`, `transport.tb_advertised`)
- `CHANGELOG.md` entries 0.6.0, 0.7.0, 0.9.0 and 0.10.0 (the Devices1 to
  Devices5 bumps)

Decisions it implements:

| Decision | Where |
|---|---|
| D-01 interface name, bus name and path | 2 |
| D-02 typed core plus sections | 2.1 |
| D-03 section list | 2.2, 5 |
| D-04 typing and evolution rules | 3, 5 |
| D-05 explicit enum token tables | 4 |
| D-06 properties and methods | 2.3, 6.3 |
| D-07 rejected alternatives | 2.4 |
| D-08 verdict envelope | 2.2 (the `verdicts` section); shape in 7 (plan 02-02) |
| D-09 verdict codes | 4.7, 4.8; full code lists in 7 (plan 02-02) |
| D-10 signals | 6.3; defined in 8 (plan 02-02) |
| D-11 no replay, Generation | 2.3; 8 (plan 02-02) |
| D-12 serving side by side | 10 (plan 02-02) |
| D-13 semantic-change ledger | 6.1, 6.2 name the renames; ledger in 9 (plan 02-02) |
| D-14 topology and docks | 2.2, 5 (`topology` rows) |
| D-15 consumer spec | `DBUS-V6-CONSUMER-SPEC.md` (plans 02-03, 02-04) |

Status: sections 1-6 are written by plan 02-01; sections 7-13 by plan 02-02.

## 2. Wire shape

Per D-01: the bus name `org.usbeehive.Devices` and the object path
`/org/usbeehive/Devices` stay unchanged. The new interface is
`org.usbeehive.Devices6`, published on that same path next to
`org.usbeehive.Devices5` (serving rules: section 10).

Notation used everywhere below: `section.key` names key `key` inside section
`section`, for example `power.requested_mw` is key `requested_mw` in section
`power`. The first dot splits section from key; a key may not contain a dot
itself except inside the `sources` section, whose keys are `section.key`
strings (so `sources.cable.max_power_mw` is the key `cable.max_power_mw` in
section `sources`). `power.pdos[].kind` names member `kind` of each element
of the `aa{sv}` list `power.pdos`. `verdicts.charging` names the element of
the `verdicts` list whose `family` is `charging`.

### 2.1 Entry signature

Per D-02, one entry is `(ssssssa{sv})`:

| Pos | Field | Type | Meaning | Devices5 source |
|---|---|---|---|---|
| 1 | `id` | `s` | Stable identifier, unique within a snapshot. Forms below. | `id` (unchanged for USB and Type-C entries) |
| 2 | `category` | `s` | Entry kind, a token from table 4.1. | `category`, retokenized |
| 3 | `status` | `s` | Connection and power-flow state, a token from table 4.2. | `status`, retokenized |
| 4 | `headline` | `s` | Single-line display title, English prose. | `headline` |
| 5 | `subtitle` | `s` | Single-line display subtitle, English prose. May be empty. | `subtitle` |
| 6 | `icon` | `s` | freedesktop icon name. | `icon` |
| 7 | `sections` | `a{sv}` | Section name to a `v` holding that section's value (2.2). | every other Devices5 field (section 6) |

The core never gains a field.

Every former positional fact (device_class, device_subclass, vendor, product,
vendor and product ids, primary driver, port number, link speed, USB version,
power, the charging diagnostic, the PDO list and the active PDO index) and
every former `properties` key now lives in a section. Section 6 maps each one.

`headline` and `subtitle` are English display prose that may embed
device-supplied strings (iProduct, iManufacturer, PD identity vendor names,
EDID monitor names). They are untrusted plain text: clients must never
interpret them as markup (Pango, HTML) and must escape them where their
toolkit would otherwise parse markup (threat T-02-01). The daemon publishes
them raw; escaping C0/C1 controls and bidi overrides is a text-output concern
of the CLI only (FIX-09).

`id` forms, from `DeviceSummary::id`:

| Prefix | Form | Example | Entry kind |
|---|---|---|---|
| `usb:` | `usb:<bus_port>`, the kernel USB device name | `usb:5-2.1` | USB device or hub |
| `typec:` | `typec:<port_name>`, the kernel `/sys/class/typec/` port name, which `src/sysfs/typec.rs` only accepts as `port<digits>` | `typec:port0` | Type-C port |
| `tb:` | `tb:<router device name>` (inferred) | `tb:0-1`, `tb:0-301` | Thunderbolt/USB4 device router or XDomain peer |
| `drm:` | `drm:<connector name>` (inferred) | `drm:card1-DP-1` | External monitor |

Root hubs are not entries (Devices5 skips them in `build_summaries`, and
Devices6 keeps that); Thunderbolt host routers (route `<domain>-0`) are not
entries either (inferred), for the same reason: they are the host itself.

Entry kinds this milestone can add, decided here:

| Milestone input | Decision | `id` prefix | `category` token | Reason |
|---|---|---|---|---|
| Thunderbolt/USB4 device routers (LINK-01) | Own entry (inferred) | `tb:` | `thunderbolt_device` | A dock or enclosure router is a physical device in a chain (`0-1`, `0-301`); a chain of several routers behind one port cannot be one section on the Type-C port entry without a nested list, and each router has its own link facts, vendor and generation. The Type-C port and USB devices behind it point at it via `topology.via`. |
| Thunderbolt XDomain peers (LINK-01) | Own entry (inferred) | `tb:` | `thunderbolt_peer` | Another computer on the cable. LINK-01 says to keep XDomain entries; the data-link verdict for it is host-to-host (no culprit), which needs an entry to hang on. |
| External monitors (DISP-01) | Own entry (inferred) | `drm:` | `display` | A monitor exists independent of USB (HDMI, DP, USB-C alt mode alike), has its own identity (EDID vendor, name) and its own verdict family `display`. A DP-alt-mode monitor points at its Type-C port via `topology.via`. |
| USB network adapters (NET-01) | Section `network` on the existing USB entry (inferred) | `usb:` | unchanged (`usb_device`) | NET-01 joins `/sys/class/net` to the USB interface; the adapter is the USB device, so its link facts and the `network` verdict sit next to the USB link facts they are compared against. Non-USB NICs are out of scope. |
| System battery (CHG-01) | Section `battery` on every `typec_port` entry while a system battery exists (inferred) | `typec:` | unchanged (`typec_port`) | The battery only matters on the wire as input to the charging verdict, which lives on the Type-C port entry. A separate `battery` entry would carry no verdict of its own and force clients to join it back. The cost is a few duplicated keys on a laptop with two to four ports. |

All new category tokens are additive per D-04: a Devices6 client written
before Phase 5 maps an unknown `category` to `unknown` and still renders the
core fields.

### 2.2 Sections

Per D-03. `verdicts` holds `aa{sv}` (one verdict per family, envelope defined
in section 7 by plan 02-02). Every other section holds `a{sv}`; a list-valued
key inside one (the PDO list `power.pdos`, `typec.altmodes`, `trust.flags`)
is an `aa{sv}`. A section is omitted when it would be empty; an empty section
is never published.

| Section | Variant holds | Carried by (entry categories) | Purpose | First populated by (phase) |
|---|---|---|---|---|
| `identity` | `a{sv}` | all | What the thing is: class, subclass, vendor and product names and ids, where the vendor name came from, driver(s), serial, mount, hwdb model, XID, BOS container id | Phase 3 (existing facts); Phase 5 adds `vendor_source`, `xid` |
| `link` | `a{sv}` | `usb_device`, `hub`, `thunderbolt_device`, `thunderbolt_peer` | Negotiated link and declared capability: speed, USB version, BOS capability, lanes, host and cable ceilings, Thunderbolt per-lane speed and generation class | Phase 3 (existing); Phase 5 (LINK-01, LINK-02) |
| `topology` | `a{sv}` | all except `display` without a Type-C join | Where it sits: parent hub, the port or router a separate tree hangs off, hub depth, physical port and companion port, hub occupancy and power budget, cross references between USB, Type-C, Thunderbolt and display entries | Phase 3 (MODEL-01, MODEL-06, D-14) |
| `power` | `a{sv}` | `typec_port`, `usb_device`, `hub` | Requested, sourcing and contract power, the PD operating point, the role, bus or self power, the declared draw, the charger's advertised maximum and the PDO list | Phase 3 |
| `typec` | `a{sv}` | `typec_port`; `usb_device` and `hub` for Billboard keys only | Port number, data and power roles, operation mode, orientation, PD and Type-C revisions, active and advertised transport flags, partner altmodes, partner product types, DisplayPort lane count, Billboard alt-mode state | Phase 3; Phase 1 values (FIX-05, FIX-08); Phase 7 (LINK-09) |
| `cable` | `a{sv}` | `typec_port` | The e-marked cable: speed, current, power, type, vendor, ids, max VBUS, EPR, plug type, latency, e-marker chip vendor, fingerprint name | Phase 3; Phase 5 (LINK-04, LINK-06, LINK-08) |
| `trust` | `a{sv}` | `typec_port` | Graded cable trust: the overall trust state and the note or warning flags behind it | Phase 3 (existing flags); Phase 5 (LINK-04, LINK-05) |
| `battery` | `a{sv}` | `typec_port` | System battery and AC state that feed the charging verdict (see 2.1 for why it rides on the port) | Phase 4 (CHG-01) |
| `network` | `a{sv}` | `usb_device` | The netdev of a USB network adapter: name, speed, duplex, carrier, operstate, error counters, adapter maximum | Phase 6 (NET-01, NET-02) |
| `display` | `a{sv}` | `display` | Connector, EDID facts, the monitor's top mode and the live mode | Phase 7 (DISP-01..03) |
| `kernel` | `a{sv}` | `usb_device`, `hub` | Kernel-side state: applied USB quirks, port over-current counter, re-enumeration count | Phase 3; Phase 8 (LIVE-02) |
| `verdicts` | `aa{sv}` | any entry with at least one verdict | One verdict per family: `charging`, `data_rate`, `data_link`, `cable_trust`, `network`, `display`, `fault`, `hub_power` (D-08) | Phase 3 (`charging`, `data_rate`, `hub_power`); Phases 4-8 add families |
| `sources` | `a{sv}` | any entry | Maps a `section.key` string to a source token (table 4.21) for the facts whose provenance matters (OUT-01): e-marker claim, charger claim, measured, negotiated, database, kernel, descriptor | Phase 9 (OUT-01) |

### 2.3 Methods and properties

Per D-06:

| Member | Kind | Signature | Semantics |
|---|---|---|---|
| `Version` | property | `s` | Crate version string, e.g. `"0.13.0"`. Unchanged from Devices5. |
| `DeviceCount` | property | `u` | Number of entries in the latest snapshot. Unchanged from Devices5. |
| `SchemaVersion` | property | `u` | Additive-revision counter for this interface. `1` at 0.13.0; plus one for each additive revision (new key, section, enum token, verdict family or code, `Features` name) shipped in a released daemon. Never decreases. Lets a client ask "does this daemon know key X" without parsing `Version`. |
| `Generation` | property | `u` | Monotonic snapshot counter. `0` before the first enumeration completes; `1` after the initial enumeration at daemon start. Increments by one on every refresh that emits a `DevicesChanged` or `VerdictChanged` signal (any entry added, removed, changed in its fingerprinted state, or any verdict raised, updated or cleared); a refresh that changes only raw power magnitudes (the 500 ms jitter Devices5 already excludes from `DeviceChanged`) does not increment it (inferred). Not persisted: it restarts at `1` with the daemon, so a client also refetches on `NameOwnerChanged` of `org.usbeehive.Devices`. Wraps to `1` after `4294967295` (inferred; unreachable in practice). |
| `Features` | property | `as` | Section and capability names this daemon populates, so a client can tell "built without the `drm` feature" from "no monitor". Initial names at 0.13.0: the section names `identity`, `link`, `topology`, `power`, `typec`, `cable`, `trust`, `kernel`, `verdicts`, `sources`, plus `battery`, `network`, `display` when the build and host can populate them; capability names `thunderbolt`, `usb_ids`, `cable_fingerprints`, `ethtool`, `drm`; and one `verdict:<family>` name per verdict family the daemon can raise (`verdict:charging`, `verdict:data_rate`, ...). Unknown names are ignored. (Naming scheme inferred.) |
| `ListDevices` | method | `() -> a(ssssssa{sv})` | One entry per summary in the latest snapshot, in snapshot order. |
| `GetDevice` | method | `(s) -> (ssssssa{sv})` | The entry with that `id`. An unknown id returns the D-Bus error `org.usbeehive.Error.NoSuchDevice` (inferred), never an empty entry. |
| `Refresh` | method | `() -> u` | Force a re-enumeration; returns the `Generation` after it (inferred: `DeviceCount` already carries the count). |
| `SnapshotJson` | method | `() -> s` | Full structured snapshot as JSON, mirroring CLI `--json`. Diagnostic convenience; not part of this contract and may change with the JSON output. |

Signals `VerdictChanged` and `DevicesChanged` are fixed by D-10 and defined in
section 8 by plan 02-02.

The Devices5 methods `ListPorts` and `Diagnose` have no Devices6 counterpart.
usbee declares both in its `dbus-iface.xml` and calls neither; `ListPorts` is
`ListDevices` filtered on `category == "typec_port"` with
`typec.port_number`, and the `verdicts` section subsumes `Diagnose`
(`verdicts.charging` on the Type-C port entry).

### 2.4 Alternatives rejected

Per D-07:

1. **A pure `a{sv}` entry** (no typed core). Rejected: a typed core keeps
   `gdbus introspect` and `busctl` output readable (the six strings a human
   looks for first are visible without unpacking a dictionary), and it gives
   every unpacker one fixed prefix to destructure before it touches variants.
   The core is small enough that it never needs to grow.
2. **Continued positional growth** (more tuple fields, more nested tuples).
   Rejected: it caused every interface bump so far. 0.6.0 bumped Devices1 to
   Devices2 to restructure prose bullets into fields plus `properties`; 0.7.0
   bumped Devices2 to Devices3 to add the PDO list and the active PDO index;
   0.9.0 bumped Devices3 to Devices4 for two `properties` key renames; 0.10.0
   bumped Devices4 to Devices5 to grow the `power` tuple from `(uus)` to
   `(uuus)`. Each bump broke positional unpackers for one field.

## 3. Typing and evolution rules

Per D-04:

A published key never changes type.

A missing key means unknown.

Rules:

1. **Allowed value signatures** are `s`, `b`, `u`, `i`, `d`, `as`, `a{sv}`,
   `aa{sv}` only. 64-bit integers (`t`, `x`), byte arrays (`ay`) and the small
   integer types (`y`, `n`, `q`) are not used. Reason: GJS, the main client,
   unpacks 64-bit values into JS numbers that lose precision above 2^53, and
   unpacks `ay` into `GLib.Bytes` rather than a string or array; the small
   types buy nothing on a session bus. Consequently `identity.vendor_id` and
   `identity.product_id` become `u` (Devices5 sent `q`). Counters that could
   exceed `u` (byte counters) are not published.
2. **Units live in key suffixes**: `_mbps` (megabits per second), `_mw`
   (milliwatts), `_ma` (milliamps), `_mv` (millivolts), `_pct` (percent,
   0-100), `_ns` (nanoseconds), `_px` (pixels), `_hz` (hertz, as `d`),
   `_count` (a plain count) (inferred: the last four are new). A key without a
   unit suffix is a token, a name, an id, a version string, a flag or a list.
3. **Numbers are numbers and flags are booleans.** Never the string `"true"`,
   never a stringified integer (`"65W"`, `"5000"`), never a comma-joined list
   (lists are `as` or `aa{sv}`).
4. **Absence means unknown** (or not applicable to this entry) and is never
   encoded as zero, `-1` or an empty string. A real zero is published as `0`
   only when zero is a measured or declared answer (`topology.hub_ports_used`
   of an empty hub is `0`).
5. **A flag whose value is known to be false is published as `false`.**
   Devices5 flag keys appeared only when true, which made "false" and
   "unknown" indistinguishable. A flag is absent only when its value is not
   known.
6. **A published key never changes meaning either.** A new meaning gets a new
   key (the way FIX-08 moves the advertised transport fact to
   `typec.dp_advertised` instead of redefining `typec.dp_active`).
7. **Clients ignore unknown keys and unknown sections.** Adding a key or a
   section is never a breaking change.
8. **Enum values are additive.** Tokens come from the tables in section 4;
   new tokens may appear at any `SchemaVersion`; every client maps an unknown
   token to `unknown` and falls back to neutral rendering. Removing or
   renaming a token requires a new interface.
9. **`SchemaVersion` increments** once per released daemon that adds any key,
   section, enum token, verdict family, verdict code or `Features` name. It
   does not increment for value fixes inside an existing meaning, and never
   for unreleased builds.

Security notes:

- Device-supplied strings anywhere in an entry (`headline`, `subtitle`,
  `identity.vendor`, `identity.product`, `identity.serial`,
  `identity.product_db`, `cable.vendor`, `display` names, verdict `summary`
  and `detail` that quote them) are untrusted plain text. Clients never
  interpret them as markup (T-02-01).
- `identity.serial` stays published exactly as Devices5 `serial` was: the
  USB `iSerial` descriptor, on the per-user session bus, and nothing more
  sensitive is added (no EDID serial, no MAC address) (T-02-02, inferred for
  the two exclusions).
- List lengths come from kernel-bounded counts: PDOs (at most 7 per PD
  source capabilities, 11 with EPR), quirk bits (32), partner altmodes,
  Billboard altmodes (bounded by the descriptor's one-byte count), trust flags
  (a fixed vocabulary). No list grows from unbounded device input (T-02-03).

## 4. Enum token tables

Per D-05: tokens come from the explicit tables below, never from Rust `Debug`
names or label functions, so renaming a Rust variant cannot change the wire.
Phase 3 implements each table as an explicit `match` to a `&'static str`.
Every token is lower_snake_case. Every table ends in an `unknown` row: the
daemon publishes `unknown` when it has a value it cannot map, and clients map
any token they do not know to `unknown` (rule 8).

Where a Devices5 string came from the kernel verbatim, the Devices6 token is
that string lowercased with spaces, dots and dashes replaced by `_`.

### 4.1 Category (`category`)

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `UsbDevice` | `usb_device` | Plain USB peripheral |
| `TypeCPort` | `typec_port` | USB Type-C port, with or without a partner (token matches the `typec:` id prefix and section name, inferred) |
| `Hub` | `hub` | USB hub |
| (new) | `thunderbolt_device` | Thunderbolt/USB4 device router (dock, enclosure), LINK-01 |
| (new) | `thunderbolt_peer` | Thunderbolt/USB4 XDomain peer (another host), LINK-01 |
| (new) | `display` | External monitor on a DRM connector, DISP-01 |
| (none) | `unknown` | Unmappable |

### 4.2 Status (`status`)

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `Empty` | `empty` | Type-C port with nothing attached |
| `Connected` | `connected` | Attached, no PD power flowing (or not PD-capable) |
| `Charging` | `charging` | We are sinking PD power from this port |
| `Sourcing` | `sourcing` | We are sourcing PD power through this port |
| (none) | `unknown` | Unmappable |

### 4.3 Device class (`identity.device_class`)

All 19 `DeviceClass` variants. Type-C port entries carry no device class
(Devices5 sent `Unknown`; Devices6 omits the key).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `Keyboard` | `keyboard` | HID keyboard |
| `Mouse` | `mouse` | HID mouse |
| `InputTablet` | `input_tablet` | Tablet, digitizer, pen |
| `Gamepad` | `gamepad` | Gamepad, joystick, controller |
| `Storage` | `storage` | Mass storage |
| `Display` | `display` | Video-class device with display naming |
| `Audio` | `audio` | Audio class |
| `Camera` | `camera` | Video class, camera |
| `VideoCapture` | `video_capture` | Video class, capture card |
| `Printer` | `printer` | Printer class |
| `Phone` | `phone` | iPhone or Android handset |
| `Hub` | `hub` | Hub class |
| `NetworkWired` | `network_wired` | CDC Ethernet or vendor NIC |
| `NetworkWireless` | `network_wireless` | Wireless class, not Bluetooth |
| `SecurityKey` | `security_key` | FIDO, U2F or smartcard token |
| `SmartcardReader` | `smartcard_reader` | CCID reader |
| `Bluetooth` | `bluetooth` | Bluetooth radio |
| `Serial` | `serial` | CDC ACM or USB-UART |
| `Unknown` | `unknown` | Classification could not narrow the device |

### 4.4 Device subclass (`identity.device_subclass`)

Advisory hint. Devices5 already sent lowercase tokens or an empty string;
Devices6 keeps the tokens and omits the key instead of sending `""`.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `scsi` | `scsi` | Storage, SCSI transparent |
| `sff8070i` | `sff8070i` | Storage, SFF-8070i |
| `ufi` | `ufi` | Storage, floppy UFI |
| `atapi` | `atapi` | Storage, ATAPI |
| `microphone` | `microphone` | Audio, microphone |
| `headset` | `headset` | Audio, headset or headphones |
| `dac` | `dac` | Audio, DAC or interface |
| `capture` | `capture` | Video capture card |
| `webcam` | `webcam` | Camera |
| `""` | key absent | No hint |
| (none) | `unknown` | Unmappable |

### 4.5 Power role (`power.role`)

The computed direction of the current contract, else capability (Devices5
`power.power_role`).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `Source` | `source` | We are sourcing through this port |
| `Sink` | `sink` | We are sinking through this port |
| `DualRole` | `dual_role` | Dual-role capable, no active contract |
| `Unknown` | `unknown` | No PD information |

### 4.6 PDO kind (`power.pdos[].kind`)

From `PdoType::label`.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `Fixed` | `fixed` | Fixed supply |
| `Battery` | `battery` | Battery supply |
| `Variable` | `variable` | Variable supply |
| `PPS` | `pps` | Programmable power supply (augmented) |
| `Unknown` | `unknown` | Unrecognized PDO type |

### 4.7 Data-rate verdict (`verdicts.data_rate` code)

From `DataRateVerdict::label` (Devices5 `usb_link_verdict`). Devices5 omitted
the key for `Unknown`; Devices6 omits the verdict (D-08 envelope, section 7).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `AtCapability` | `at_capability` | Negotiated at or above the BOS capability |
| `BelowCapability` | `below_capability` | Below capability, at or above the vendor's functional floor |
| `Degraded` | `degraded` | Below the vendor's own functional floor (warning) |
| `Unknown` | `unknown` | Not assessable (no verdict published) |

### 4.8 Charging bottleneck (`verdicts.charging` code)

From `Bottleneck` (Devices5 `charging_diag.bottleneck`). Phase 4 adds the
battery codes (CHG-02, CHG-05) in section 7.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `NoCharger` | `no_charger` | No charger detected, or no source PDOs |
| `ChargerLimit` | `charger_limit` | Charger offers less than expected |
| `CableLimit` | `cable_limit` | Cable e-marker rated below what the charger can deliver |
| `CableNoEMarker` | `cable_no_emarker` | Contract pinned at 3 A, selected PDO offers more, no e-marker visible |
| `DeviceLimit` | `device_limit` | Contract well below what the charger can deliver |
| `SinkLimit` | `sink_limit` | Contract healthy, sink requests much less (charge limit, thermal) |
| `Fine` | `fine` | Charging at the charger's maximum |
| (none) | `unknown` | Unmappable |

### 4.9 Cable type (`cable.type`)

Devices5 `cable_type`.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `active` | `active` | Active cable (re-driver or re-timer) |
| `passive` | `passive` | Passive cable |
| (none) | `unknown` | Unmappable |

### 4.10 Cable speed (`cable.speed`)

From `cable_speed_label` (Devices5 `cable_speed` and `cable.data_speed_limit`
values). FIX-05 changes the USB4 labels; the tokens do not depend on labels.
`reserved` exists for FIX-04 whether or not Phase 1 has landed it.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `USB 2.0` | `usb2_0` | USB 2.0 only, 480 Mbps |
| `USB 3.2 Gen 1 (5 Gbps)` | `usb3_2_gen1` | 5 Gbps single lane |
| `USB 3.2 Gen 2 (10 Gbps)` | `usb3_2_gen2` | 10 Gbps single lane |
| `USB4 Gen 3 (20/40 Gbps)` (FIX-05: `USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)`) | `usb4_gen3` | 20 Gbps per lane, 40 Gbps over two |
| `USB4 Gen 4 (40/80 Gbps)` (FIX-05: `USB4 Gen 4 (80 Gbps, Thunderbolt 5 class)`) | `usb4_gen4` | 40 Gbps per lane, 80 Gbps over two |
| (FIX-04 `Reserved`) | `reserved` | Encodings 5-7: reserved, the cable claims something the spec does not define |
| (none) | `unknown` | Unmappable |

### 4.11 Cable current (`cable.current`)

From `cable_current_label` (Devices5 `cable_max_current`).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `USB Default` | `usb_default` | USB default current only (0.9 A guaranteed) |
| `3A` | `three_amp` | 3 A rating (leading digit avoided, inferred) |
| `5A` | `five_amp` | 5 A rating |
| (FIX-04 `Reserved`) | `reserved` | Encoding 3: reserved |
| (none) | `unknown` | Unmappable |

### 4.12 Connect type (`topology.connect_type`)

Kernel `connect_type` (Devices5 `port.connect_type`). Devices5 dropped the
kernel's own `unknown`; Devices6 omits the key in that case too.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `hotplug` | `hotplug` | User-accessible receptacle |
| `hardwired` | `hardwired` | Soldered or internal connection |
| `not used` | `not_used` | Port not wired to anything |
| (kernel `unknown`, dropped) | key absent | Kernel does not know |
| (none) | `unknown` | Unmappable |

### 4.13 Companion port state (`topology.peer_port_state`)

Kernel USB port `state` (Devices5 `port.peer_state`, vocabulary from
`DBUS-TRIM-CONSUMER-SPEC.md` 3.5). Strings with spaces become snake_case.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `not attached` | `not_attached` | Nothing on that half of the connector |
| `attached` | `attached` | Attached, not yet powered |
| `powered` | `powered` | Powered, not yet reset |
| `reconnecting` | `reconnecting` | Reconnecting |
| `unauthenticated` | `unauthenticated` | Wireless USB, unauthenticated |
| `default` | `default` | Reset, default address |
| `addressed` | `addressed` | Address assigned |
| `configured` | `configured` | Enumerated and configured |
| `suspended` | `suspended` | Configured, suspended |
| (other kernel string) | `unknown` | Unmappable |

### 4.14 Power source (`power.source`)

Config descriptor `bmAttributes` bit 6 (Devices5 `power.source`).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `bus` | `bus` | Draws from the bus |
| `self` | `self` | Has its own supply |
| (none) | `unknown` | Unmappable |

### 4.15 Data role (`typec.data_role`)

Bracketed value of the kernel `data_role` (Devices5 `data_role`).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `host` | `host` | We are the USB host (DFP) on this port |
| `device` | `device` | We are the USB device (UFP) on this port |
| (other) | `unknown` | Unmappable |

### 4.16 Raw port power role (`typec.power_role`) and port type (`typec.port_type`)

Bracketed kernel `power_role` and `port_type`. Devices5 published neither
directly (they fed `power_role` in the `power` tuple); Devices6 exposes the
kernel facts next to the computed `power.role` (inferred).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (kernel `source`) | `source` | Port currently source, or source-only port type |
| (kernel `sink`) | `sink` | Port currently sink, or sink-only port type |
| (kernel `dual`, `drp`; port type only) | `dual_role` | Dual-role port type |
| (other) | `unknown` | Unmappable |

### 4.17 Power operation mode (`typec.power_op_mode`)

Kernel `power_operation_mode` (Devices5 `power_mode`).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `default` | `default` | USB default current |
| `1.5A` | `typec_1_5a` | Type-C current 1.5 A (leading digit avoided, inferred) |
| `3.0A` | `typec_3_0a` | Type-C current 3.0 A |
| `usb_power_delivery` | `usb_power_delivery` | A PD contract is in place |
| (other) | `unknown` | Unmappable |

### 4.18 Plug orientation (`typec.orientation`)

Kernel `orientation` (Devices5 `plug_orientation`; Devices5 dropped the
kernel's `unknown`, Devices6 omits the key in that case too).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `normal` | `normal` | CC1 orientation |
| `reverse` | `reverse` | CC2 orientation |
| (kernel `unknown`, dropped) | key absent | Kernel does not know |
| (other) | `unknown` | Unmappable |

### 4.19 Billboard alt-mode state (`typec.billboard_state`, `typec.billboard_altmodes[].state`)

From `AltModeState::label` (Devices5 `usb_altmode_state`).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `Successful` | `successful` | Alternate mode configured |
| `Unsuccessful` | `unsuccessful` | Attempted, failed |
| `NotAttempted` | `not_attempted` | Never attempted |
| `UnspecifiedError` | `unspecified_error` | Unspecified error |
| (none) | `unknown` | Unmappable |

### 4.20 Billboard failure reason (`typec.billboard_failures`)

From `failure_reasons` (Devices5 `usb_altmode_failure`, comma-joined; Devices6
`as`).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `no_usb_pd` | `no_usb_pd` | No USB PD communication |
| `no_battery` | `no_battery` | Not enough battery power to enter the mode |
| (none) | `unknown` | Unmappable |

### 4.21 Source (`sources` values)

Per OUT-01. Values of the `sources` section.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (new) | `emarker_claim` | What the cable's e-marker claims (Cable VDO) |
| (new) | `charger_claim` | What the charger advertises (source PDOs) |
| (new) | `measured` | A reading the kernel derives from hardware measurement (e.g. battery `capacity`) |
| (new) | `negotiated` | The outcome of PD negotiation or link training (UCSI operating point, link `speed`) |
| (new) | `database` | A lookup: `usb.ids`, the built-in vendor table, hwdb, the cable fingerprints file |
| (new) | `kernel` | A kernel state or attribute that is neither measured nor negotiated (`authorized`, quirks, port state) |
| (new) | `descriptor` | The device's own USB descriptors or BOS |
| (none) | `unknown` | Unmappable |

### 4.22 USB capability generation (`link.capable_gen`)

From the SuperSpeedPlus sublink rollup (Devices5 `usb_capable_gen`).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `Gen 1x1` | `gen1x1` | 5 Gbps, one lane |
| `Gen 1x2` | `gen1x2` | 5 Gbps per lane, two lanes |
| `Gen 2x1` | `gen2x1` | 10 Gbps, one lane |
| `Gen 2x2` | `gen2x2` | 10 Gbps per lane, two lanes |
| `Gen 3x1` | `gen3x1` | 20 Gbps, one lane |
| `Gen 3x2` | `gen3x2` | 20 Gbps per lane, two lanes |
| (other) | `unknown` | Unmappable |

### 4.23 Mount (`identity.mount`)

Kernel `removable` (Devices5 `mount`).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `removable` | `removable` | Device on a user-accessible port |
| `fixed` | `fixed` | Device on a built-in port |
| (other) | `unknown` | Unmappable |

### 4.24 Kernel quirk (`kernel.quirks`)

`USB_QUIRK_*` names, prefix stripped (Devices5 `kernel.quirks`, comma-joined
uppercase, vocabulary from `DBUS-TRIM-CONSUMER-SPEC.md` 3.6). Devices6 sends
an `as` of lowercase tokens, ascending by bit.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `STRING_FETCH_255` | `string_fetch_255` | String descriptors must be fetched with 255 length |
| `RESET_RESUME` | `reset_resume` | Reset instead of resume |
| `NO_SET_INTF` | `no_set_intf` | Set Interface not supported |
| `CONFIG_INTF_STRINGS` | `config_intf_strings` | Configuration and interface strings crash the device |
| `RESET` | `reset` | Cannot be reset (morphing device) |
| `HONOR_BNUMINTERFACES` | `honor_bnuminterfaces` | Honor bNumInterfaces |
| `DELAY_INIT` | `delay_init` | Needs a delay after descriptor read |
| `LINEAR_UFRAME_INTR_BINTERVAL` | `linear_uframe_intr_binterval` | Linear microframe interrupt interval |
| `DEVICE_QUALIFIER` | `device_qualifier` | Device qualifier not supported |
| `IGNORE_REMOTE_WAKEUP` | `ignore_remote_wakeup` | Remote wakeup is broken |
| `NO_LPM` | `no_lpm` | Link power management disabled |
| `LINEAR_FRAME_INTR_BINTERVAL` | `linear_frame_intr_binterval` | Linear frame interrupt interval |
| `DISCONNECT_SUSPEND` | `disconnect_suspend` | Disconnect on suspend |
| `DELAY_CTRL_MSG` | `delay_ctrl_msg` | Delay between control messages |
| `HUB_SLOW_RESET` | `hub_slow_reset` | Hub needs a slow reset |
| `ENDPOINT_IGNORE` | `endpoint_ignore` | Some endpoints are ignored |
| `SHORT_SET_ADDRESS_REQ_TIMEOUT` | `short_set_address_req_timeout` | Short Set Address timeout |
| `NO_BOS` | `no_bos` | Kernel never reads the BOS |
| `FORCE_ONE_CONFIG` | `force_one_config` | Force a single configuration |
| `bit<N>` | `bit_<N>` | A bit this build does not know, e.g. `bit_19` |
| (none) | `unknown` | Unmappable |

### 4.25 Partner product type (`typec.partner_ufp_type`, `typec.partner_dfp_type`)

From the partner ID Header VDO (`ProductType`; Devices5 only used it inside
`subtitle`). FIX-05 maps DFP type 2 to Host and 3 to Power Brick.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (subtitle `USB Hub`) | `hub` | PDUSB hub (UFP or DFP) |
| (subtitle `USB Peripheral`) | `peripheral` | PDUSB peripheral (UFP) |
| (FIX-05) | `host` | PDUSB host (DFP type 2) |
| (FIX-05) | `power_brick` | Power brick (DFP type 3) |
| (new) | `psd` | Power sink device (UFP type 3) |
| (subtitle `Alternate Mode Adapter`) | `ama` | Alternate mode adapter |
| (subtitle `VCONN-Powered Device`) | `vpd` | VCONN-powered device |
| (subtitle `Other`) | `other` | Reserved or vendor-specific value |
| (subtitle `Unknown`) | key absent | Field undefined |
| (none) | `unknown` | Unmappable |
