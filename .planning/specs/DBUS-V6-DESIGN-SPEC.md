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
| `kernel` | `a{sv}` | `usb_device`, `hub`; `typec_port` for the re-enumeration count | Kernel-side state: applied USB quirks, port over-current counter, re-enumeration count | Phase 3; Phase 8 (LIVE-02) |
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

### 4.26 Battery status (`battery.status`)

Kernel `power_supply` `status` of the system battery (CHG-01). New in
Devices6. Per CHG-02 an `unknown` status is never a fault.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (kernel `Charging`) | `charging` | Battery is charging |
| (kernel `Discharging`) | `discharging` | Running on battery |
| (kernel `Not charging`) | `not_charging` | On AC, battery not charging (limit, hold, inhibit) |
| (kernel `Full`) | `full` | Battery full |
| (kernel `Unknown`, other) | `unknown` | Kernel does not know, or unmappable |

### 4.27 Charge behaviour (`battery.charge_behaviour`)

Bracketed kernel `charge_behaviour` (CHG-01). US spelling in prose; the key
keeps the kernel's attribute name.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (kernel `auto`) | `auto` | Normal charging |
| (kernel `inhibit-charge`) | `inhibit_charge` | Charging inhibited |
| (kernel `inhibit-charge-awake`) | `inhibit_charge_awake` | Charging inhibited while the system is awake |
| (kernel `force-discharge`) | `force_discharge` | Discharging even on AC |
| (other) | `unknown` | Unmappable |

### 4.28 Charge type (`battery.charge_type`)

Bracketed kernel `charge_types` (or `charge_type`) (CHG-01). Kernel `N/A`
omits the key.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (kernel `Trickle`) | `trickle` | Trickle charge |
| (kernel `Fast`) | `fast` | Fast charge |
| (kernel `Standard`) | `standard` | Standard charge |
| (kernel `Adaptive`) | `adaptive` | Firmware-managed adaptive charge |
| (kernel `Custom`) | `custom` | Custom thresholds (see `battery.charge_end_threshold_pct`) |
| (kernel `Long Life`) | `long_life` | Long-life (capped) charge |
| (kernel `Bypass`) | `bypass` | Battery bypassed, system runs from AC |
| (kernel `Unknown`, other) | `unknown` | Unmappable |

### 4.29 Trust state (`trust.state`)

Overall cable trust grade (LINK-04, LINK-05). There is no red tier (LINK-05,
FUT-03). Token names inferred.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (new) | `proven` | The cable was seen delivering its rated speed or power (data-link verdict plus PD contract) |
| (new) | `clean` | VDOs read, no flags, not yet proven |
| (new) | `noted` | Only note-severity flags |
| (Devices5 any `cable.trust.*` key) | `warned` | At least one warning-severity flag |
| (new) | `not_read` | Cable present, no identity VDOs read, so no flags are possible |
| (none) | `unknown` | Unmappable |

### 4.30 Trust flag code (`trust.flags[].code`)

Devices5 published three flag keys; LINK-04 adds decode warnings and FIX-04
the reserved encodings.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `cable.trust.zero_vid` | `zero_vid` | E-marker VID is zero (note with a clean VDO, per LINK-04; never "likely counterfeit", FIX-10) |
| `cable.trust.vid_unknown` | `vid_unknown` | E-marker VID not in any vendor database ("known vendor" wording) |
| `cable.trust.reserved_bits` | `reserved_bits` | Reserved bits set for this cable type and PD revision (FIX-03) |
| (new) | `invalid_vdo_version` | Cable VDO version field invalid |
| (new) | `invalid_termination` | VCONN or termination field invalid for the cable type |
| (new) | `epr_with_20v_max` | EPR capable claimed with a 20 V maximum VBUS |
| (new) | `reserved_latency` | Latency field uses a reserved encoding |
| (new) | `reserved_speed` | Speed field uses a reserved encoding (FIX-04) |
| (new) | `reserved_current` | Current field uses a reserved encoding (FIX-04) |
| (none) | `unknown` | Unmappable |

### 4.31 Flag severity (`trust.flags[].severity`)

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (new) | `note` | Worth showing, not a problem on its own |
| (Devices5 every `cable.trust.*` key) | `warning` | Worth a warning badge |
| (none) | `unknown` | Unmappable |

### 4.32 Flag kind (`trust.flags[].kind`)

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (Devices5 `cable.trust.*`) | `trust` | A trust signal about who made the cable |
| (new) | `decode` | A decode warning: the VDO contradicts the spec |
| (none) | `unknown` | Unmappable |

### 4.33 Duplex (`network.duplex`)

Kernel `/sys/class/net/<if>/duplex` (NET-01). Kernel `unknown` omits the key.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (kernel `full`) | `full` | Full duplex |
| (kernel `half`) | `half` | Half duplex |
| (other) | `unknown` | Unmappable |

### 4.34 Operstate (`network.operstate`)

Kernel `operstate` (RFC 2863 names, NET-01). Kernel `unknown` omits the key.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (kernel `up`) | `up` | Operational |
| (kernel `down`) | `down` | Down |
| (kernel `dormant`) | `dormant` | Waiting for an external event |
| (kernel `lowerlayerdown`) | `lower_layer_down` | A lower layer is down |
| (kernel `notpresent`) | `not_present` | Hardware missing |
| (kernel `testing`) | `testing` | Test mode |
| (other) | `unknown` | Unmappable |

### 4.35 Display live mode outcome (`display.live_mode_status`)

Whether the daemon could read the live mode (DISP-03). Token names inferred.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (new) | `read` | Live mode read from KMS; `display.live_*` keys present |
| (new) | `feature_disabled` | Built without the `drm` feature |
| (new) | `not_permitted` | KMS read refused (no access to the card node) |
| (new) | `not_driven` | Connector connected but no CRTC drives it |
| (none) | `unknown` | Unmappable |

### 4.36 Display connector type (`display.connector_type`)

From the DRM connector name prefix (DISP-02).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (kernel `DP`) | `displayport` | DisplayPort, including DP alt mode over USB-C |
| (kernel `eDP`) | `edp` | Embedded DisplayPort (internal panel) |
| (kernel `HDMI-A`) | `hdmi_a` | HDMI type A |
| (kernel `HDMI-B`) | `hdmi_b` | HDMI type B |
| (kernel `DVI-D`) | `dvi_d` | DVI digital |
| (kernel `DVI-I`) | `dvi_i` | DVI integrated |
| (kernel `VGA`) | `vga` | VGA |
| (kernel `USB`) | `usb` | USB display connector |
| (other) | `unknown` | Unmappable |

### 4.37 Thunderbolt generation class (`link.tb_class`)

From the decoded per-lane speed and router generation (LINK-01). Labeled
"class", never "Thunderbolt 4" or "Thunderbolt 5" (LINK-01, FIX-05). Token
names inferred.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (new) | `legacy` | Router generation 1 or 2 (original Thunderbolt, TBT2) |
| (new) | `gen2_class` | 10 Gbps per lane (USB4 Gen 2, 20 Gbps over two lanes) |
| (new) | `gen3_class` | 20 Gbps per lane (TBT3 and USB4 Gen 3, 40 Gbps over two lanes, Thunderbolt 4 class) |
| (new) | `gen4_class` | 40 Gbps per lane (USB4 Gen 4, 80 Gbps over two lanes, Thunderbolt 5 class) |
| (none) | `unknown` | Speed unreadable or unmappable |

### 4.38 Vendor source (`identity.vendor_source`, `cable.vendor_source`)

Where the vendor name came from (LINK-07).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (new) | `descriptor` | The device's own iManufacturer string |
| (new) | `usb_ids` | The system `usb.ids` (`$USBEEHIVE_USB_IDS`, `XDG_DATA_DIRS`, `/usr/share/hwdata`, `/usr/share/misc`) |
| (new) | `builtin_table` | usbeehive's built-in vendor table (fallback) |
| (new) | `pnp_ids` | The PNP ID database, for EDID manufacturer codes (inferred) |
| (new) | `kernel` | A kernel-supplied name (Thunderbolt `vendor_name`) |
| (none) | `unknown` | Unmappable |

### 4.39 Cable plug type (`cable.plug_type`)

Cable VDO bits 19..18 (LINK-04).

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (new, `10b`) | `type_c` | USB Type-C plug on the far end |
| (new, `11b`) | `captive` | Captive cable |
| (new, `00b`, `01b`) | `reserved` | Reserved in PD 3.x (Type-A and Type-B in older revisions) |
| (none) | `unknown` | Unmappable |

### 4.40 DisplayPort pin assignment (`typec.dp_pin_assignment`)

Bracketed `displayport/pin_assignment` (LINK-09). C and E carry 4 lanes, D
carries 2.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (kernel `A`) | `a` | Pin assignment A (deprecated) |
| (kernel `B`) | `b` | Pin assignment B (deprecated) |
| (kernel `C`) | `c` | Pin assignment C, 4 lanes |
| (kernel `D`) | `d` | Pin assignment D, 2 lanes plus USB 3 |
| (kernel `E`) | `e` | Pin assignment E, 4 lanes |
| (kernel `F`) | `f` | Pin assignment F (deprecated) |
| (other) | `unknown` | Unmappable |

## 5. Key/type/since table

Per D-03, D-04 and D-14. One row per key, grouped by section in the order of
2.2. Since is the `SchemaVersion` that first carries the key: `1` for every
key shipping in 0.13.0 (all Phases 3-9 ship in 0.13.0; a key whose phase
slips to a 0.13.x point release takes the next `SchemaVersion`, as CHG-05
allows). Populated by names the phase that first fills the key and its
requirement. Milestone field is the WHATCABLE-SYNC wire change the key
carries, or `existing` for a fact Devices5 already published. Devices5
source names the Devices5 key or positional field, or `new`. Types obey
section 3; enum columns point at the table in section 4.

| Key | Type | Unit or enum | Since | Populated by | Milestone field | Devices5 source | Absent when |
|---|---|---|---|---|---|---|---|
| `identity.device_class` | `s` | enum 4.3 | 1 | Phase 3 (WIRE-04) | existing | `device_class` | Type-C port, Thunderbolt and display entries (not classified) |
| `identity.device_subclass` | `s` | enum 4.4 | 1 | Phase 3 (WIRE-04) | existing | `device_subclass` | No subclass hint |
| `identity.vendor` | `s` | name, untrusted text | 1 | Phase 3 (WIRE-04); source order from Phase 5 (LINK-07) | existing | `vendor` | No iManufacturer and no database match |
| `identity.product` | `s` | name, untrusted text | 1 | Phase 3 (WIRE-04) | existing | `product` | No iProduct (USB), no `device_name` (Thunderbolt), no EDID name (display) |
| `identity.vendor_id` | `u` | USB VID, PD ID Header VID, Thunderbolt `vendor` | 1 | Phase 3 (WIRE-04) | existing | `vendor_id` (`q`) | Type-C port without partner identity; display entries |
| `identity.product_id` | `u` | USB PID, PD Product VDO PID (FIX-06), Thunderbolt `device`, EDID product code | 1 | Phase 3 (WIRE-04); value Phase 1 (FIX-06) | existing | `product_id` (`q`) | Not published by the source (Devices5 sent `0`) |
| `identity.vendor_source` | `s` | enum 4.38 | 1 | Phase 5 (LINK-07) | vendor source | new | `identity.vendor` absent |
| `identity.driver` | `s` | kernel driver name | 1 | Phase 3 (WIRE-04) | existing | `primary_driver` | First interface unbound; non-USB entries |
| `identity.drivers` | `as` | kernel driver names, distinct, interface order | 1 | Phase 3 (WIRE-04) | existing | `drivers` | No interface bound (Devices5 sent the key only for two or more drivers; Devices6 always lists all, inferred) |
| `identity.serial` | `s` | USB iSerial, untrusted text (T-02-02) | 1 | Phase 3 (WIRE-04) | existing | `serial` | No iSerial; never published for Type-C, Thunderbolt or display entries |
| `identity.mount` | `s` | enum 4.23 | 1 | Phase 3 (WIRE-04) | existing | `mount` | Kernel `removable` is `unknown` |
| `identity.product_db` | `s` | hwdb model name | 1 | Phase 3 (WIRE-04) | existing | `product_db` | No hwdb entry, or it adds nothing over iProduct |
| `identity.xid` | `u` | USB-IF XID from `identity/cert_stat` | 1 | Phase 5 (LINK-07) | XID | new | No PD identity, or XID is zero |
| `identity.container_id` | `s` | UUID, lowercase hyphenated | 1 | Phase 3 (WIRE-04) | existing | `usb_bos_container_id` | No Container ID capability, or all zero |
| `link.speed_mbps` | `u` | Mbps, negotiated aggregate | 1 | Phase 3 (WIRE-04); Thunderbolt entries Phase 5 (LINK-01) | existing | `link_speed_mbps` | Unknown (Devices5 sent `0`) |
| `link.usb_version` | `s` | `"2.0"`, `"3.2"`, `"4.0"` | 1 | Phase 3 (WIRE-04) | existing | `usb_version` | Unknown (Devices5 sent `""`) |
| `link.capable_speed_mbps` | `u` | Mbps, BOS maximum | 1 | Phase 3 (WIRE-04) | existing | `usb_capable_speed_mbps` | No speed-bearing BOS capability |
| `link.capable_gen` | `s` | enum 4.22 | 1 | Phase 3 (WIRE-04) | existing | `usb_capable_gen` | No SuperSpeedPlus capability |
| `link.capable_rx_lanes` | `u` | lanes | 1 | Phase 3 (WIRE-04) | existing | `usb_capable_rx_lanes` | Not declared |
| `link.capable_tx_lanes` | `u` | lanes | 1 | Phase 3 (WIRE-04) | existing | `usb_capable_tx_lanes` | Not declared |
| `link.functional_floor_mbps` | `u` | Mbps, vendor's `bFunctionalitySupport` | 1 | Phase 3 (WIRE-04) | existing | `usb_functional_floor_mbps` | Undeclared or self-contradictory |
| `link.bos_suppressed` | `b` | `true` when the kernel never reads the BOS (`no_bos` quirk) | 1 | Phase 3 (WIRE-04) | existing | `usb_bos_suppressed` | Non-USB entries (USB entries always carry it, `false` when not suppressed) |
| `link.rx_lanes` | `u` | lanes in use | 1 | Phase 5 (LINK-01) | Thunderbolt link | new | Kernel publishes no `rx_lanes` |
| `link.tx_lanes` | `u` | lanes in use | 1 | Phase 5 (LINK-01) | Thunderbolt link | new | Kernel publishes no `tx_lanes` |
| `link.rx_lane_speed_mbps` | `u` | Mbps per lane | 1 | Phase 5 (LINK-01) | Thunderbolt link | new | Not a Thunderbolt entry, or `rx_speed` unreadable |
| `link.tx_lane_speed_mbps` | `u` | Mbps per lane | 1 | Phase 5 (LINK-01) | Thunderbolt link | new | Not a Thunderbolt entry, or `tx_speed` unreadable |
| `link.tb_generation` | `u` | router `generation` (1-4) | 1 | Phase 5 (LINK-01) | Thunderbolt link | new | Not a Thunderbolt entry, or unreadable (kernel `0`) |
| `link.tb_class` | `s` | enum 4.37 | 1 | Phase 5 (LINK-01) | Thunderbolt link | new | Not a Thunderbolt entry |
| `link.xdomain` | `b` | `true` on `thunderbolt_peer`, `false` on `thunderbolt_device` | 1 | Phase 5 (LINK-01) | Thunderbolt link | new | Not a Thunderbolt entry |
| `link.host_max_mbps` | `u` | Mbps, host ceiling (root hub `speed`, `usb_capability`) | 1 | Phase 5 (LINK-02) | data link | new | Host ceiling unreadable |
| `link.cable_max_mbps` | `u` | Mbps, cable ceiling on this device's path (e-marker, TBT3 cable VDO) | 1 | Phase 5 (LINK-02) | data link | new | No e-marked cable on the path, or no Type-C join |
| `link.authorized` | `b` | kernel `authorized` | 1 | Phase 5 (LINK-02) | data link | new | No `authorized` attribute |
| `topology.parent_id` | `s` | entry `id` of the parent hub or router | 1 | Phase 3 (MODEL-01, D-14) | hub depth | new | Parent is a root hub or host router (top of a tree; root hubs and host routers are not entries) |
| `topology.via` | `s` | entry `id` (`typec:` or `tb:`) a separate tree or a display hangs off | 1 | Phase 3 (MODEL-01, D-14) | hub depth | new | Not the top of a separate xHCI tree (e.g. a Thunderbolt dock's own xHCI) and not a joined display or router, or the join is not resolvable |
| `topology.hub_depth_raw` | `u` | count of hub ancestors excluding the root hub (MODEL-06) | 1 | Phase 3 (MODEL-06, D-14) | hub depth | new | Not a USB entry |
| `topology.hub_depth_external` | `u` | count of hub ancestors excluding hubs built into the host (MODEL-06) | 1 | Phase 3 (MODEL-06, D-14) | hub depth | new | Not a USB entry, or built-in hubs cannot be told apart (derivation is Phase 3 research) |
| `topology.port_id` | `s` | hub-port object name, e.g. `usb5-port2` | 1 | Phase 3 (WIRE-04) | existing | `port.id` | No `port` link |
| `topology.peer_port_id` | `s` | companion hub-port name, e.g. `usb6-port2` | 1 | Phase 3 (WIRE-04) | existing | `port.peer_id` | Hub-internal port (no companion) |
| `topology.peer_port_state` | `s` | enum 4.13 | 1 | Phase 3 (WIRE-04) | existing | `port.peer_state` | No companion port |
| `topology.connect_type` | `s` | enum 4.12 | 1 | Phase 3 (WIRE-04) | existing | `port.connect_type` | Kernel says `unknown` |
| `topology.hub_ports_total` | `u` | ports (`maxchild`) | 1 | Phase 3 (WIRE-04) | existing | `hub.ports_total` | Not a hub |
| `topology.hub_ports_used` | `u` | ports configured or suspended; `0` is a real answer | 1 | Phase 3 (WIRE-04) | existing | `hub.ports_used` | Not a hub, or no port object readable |
| `topology.hub_power_budget_ma` | `u` | mA a bus-powered hub can offer | 1 | Phase 3 (WIRE-04) | existing | `hub.power_budget_ma` | Not a hub, or self-powered |
| `topology.hub_power_committed_ma` | `u` | mA, sum of children's declared `bMaxPower` | 1 | Phase 3 (WIRE-04) | existing | `hub.power_committed_ma` | Not a hub |
| `topology.usb_device_id` | `s` | entry `id` (`usb:`) correlated to this Type-C port | 1 | Phase 3 (WIRE-04) | existing | `usb_device` | Partner enumerated no USB device (e.g. a charger) |
| `topology.typec_port_id` | `s` | entry `id` (`typec:`) this USB device is correlated to | 1 | Phase 3 (MODEL-01) | existing | `usb_device` (reverse direction, new) | No Type-C join |
| `topology.tb_route` | `s` | Thunderbolt route string, e.g. `0-301` | 1 | Phase 5 (LINK-01) | Thunderbolt link | new | Not a Thunderbolt entry |
| `topology.tb_depth` | `u` | routers between host and this router, from the route string | 1 | Phase 5 (LINK-01) | Thunderbolt link | new | Not a Thunderbolt entry |
| `power.requested_mw` | `u` | mW, the sink's requested operating power (UCSI RDO, never measured) | 1 | Phase 3 (WIRE-04) | existing | `power.power_in_mw` | Not sinking, or no operating point (Devices5 sent `0`) |
| `power.sourcing_mw` | `u` | mW we source through the port | 1 | Phase 3 (WIRE-04) | existing | `power.power_out_mw` | Not sourcing, or UCSI does not report it (Devices5 sent `0`) |
| `power.contract_mw` | `u` | mW the active PDO allows | 1 | Phase 3 (WIRE-04) | existing | `power.contract_mw` | No active PDO inferred (Devices5 sent `0`) |
| `power.role` | `s` | enum 4.5 | 1 | Phase 3 (WIRE-04) | existing | `power.power_role` | USB device, hub, Thunderbolt and display entries (Devices5 sent `Unknown`) |
| `power.source` | `s` | enum 4.14 | 1 | Phase 3 (WIRE-04) | existing | `power.source` | Config descriptor not read |
| `power.declared_max_ma` | `u` | mA, declared `bMaxPower`, never measured | 1 | Phase 3 (WIRE-04) | existing | `usb_max_power_ma` | `bMaxPower` is zero or unread |
| `power.contract_mv` | `u` | mV of the live contract (UCSI `voltage_now`) | 1 | Phase 3 (WIRE-04) | existing | `pd_contract` (voltage half) | UCSI supply offline or no `voltage_now` |
| `power.requested_ma` | `u` | mA, RDO operating current (UCSI `current_now`) | 1 | Phase 3 (WIRE-04) | existing | `pd_contract` (current half) | UCSI supply offline or no `current_now` |
| `power.charger_max_mw` | `u` | mW, highest source PDO the charger advertises | 1 | Phase 3 (WIRE-04) | existing | `charger_max` | No source PDOs |
| `power.pdos` | `aa{sv}` | list of PDOs, kernel order | 1 | Phase 3 (WIRE-04) | existing | `pdo_list` | No companion PD port, or no source capabilities |
| `power.pdos[].index` | `u` | kernel 1-based PDO index | 1 | Phase 3 (WIRE-04) | existing | `pdo_list[].index` | Never (always present in an element) |
| `power.pdos[].kind` | `s` | enum 4.6 | 1 | Phase 3 (WIRE-04) | existing | `pdo_list[].kind` | Never |
| `power.pdos[].voltage_mv` | `u` | mV (minimum for PPS and variable) | 1 | Phase 3 (WIRE-04) | existing | `pdo_list[].voltage_mv` | Never |
| `power.pdos[].max_voltage_mv` | `u` | mV | 1 | Phase 3 (WIRE-04) | existing | `pdo_list[].max_voltage_mv` | Fixed supply (Devices5 sent `0`) |
| `power.pdos[].current_ma` | `u` | mA | 1 | Phase 3 (WIRE-04) | existing | `pdo_list[].current_ma` | Never |
| `power.pdos[].power_mw` | `u` | mW | 1 | Phase 3 (WIRE-04) | existing | `pdo_list[].power_mw` | Never |
| `power.pdos[].active` | `b` | the negotiated PDO | 1 | Phase 3 (WIRE-04) | existing | `pdo_list[].is_active` | Never (`false` when not active) |
| `typec.port_number` | `u` | port index from `port<N>` | 1 | Phase 3 (WIRE-04) | existing | `port_number` | Not a Type-C port, or unparseable (Devices5 sent `-1`) |
| `typec.data_role` | `s` | enum 4.15 | 1 | Phase 3 (WIRE-04) | existing | `data_role` | No `data_role` attribute |
| `typec.power_role` | `s` | enum 4.16 | 1 | Phase 3 (WIRE-04) | existing | `power.power_role` input (not published raw) | No `power_role` attribute |
| `typec.port_type` | `s` | enum 4.16 | 1 | Phase 3 (WIRE-04) | existing | `power.power_role` input (not published raw) | No `port_type` attribute |
| `typec.power_op_mode` | `s` | enum 4.17 | 1 | Phase 3 (WIRE-04) | existing | `power_mode` | No `power_operation_mode` attribute |
| `typec.orientation` | `s` | enum 4.18 | 1 | Phase 3 (WIRE-04) | existing | `plug_orientation` | Kernel says `unknown`, or nothing attached |
| `typec.pd_revision` | `s` | `"2.0"`, `"3.0"`, `"3.1"` | 1 | Phase 3 (WIRE-04) | existing | `pd_revision` | Attribute empty |
| `typec.dp_active` | `b` | DisplayPort altmode active (FIX-08) | 1 | Phase 3 (WIRE-04); value Phase 1 (FIX-08) | existing | `transport.dp_altmode` | No partner |
| `typec.dp_advertised` | `b` | partner advertises DisplayPort | 1 | Phase 3 (WIRE-04); key Phase 1 (FIX-08) | existing | `transport.dp_advertised` | No partner |
| `typec.tb_active` | `b` | Thunderbolt altmode active (FIX-08) | 1 | Phase 3 (WIRE-04); value Phase 1 (FIX-08) | existing | `transport.tb` | No partner |
| `typec.tb_advertised` | `b` | partner advertises Thunderbolt | 1 | Phase 3 (WIRE-04); key Phase 1 (FIX-08) | existing | `transport.tb_advertised` | No partner |
| `typec.usb4_active` | `b` | USB4 link on this port | 1 | Phase 3 (WIRE-04) | existing | `transport.usb4` | No partner |
| `typec.altmodes` | `aa{sv}` | partner altmodes: `svid` `u`, `mode` `u`, `active` `b` | 1 | Phase 3 (WIRE-04, FIX-08) | existing | `transport.*` inputs (not published raw) | No partner, or it advertises none |
| `typec.partner_ufp_type` | `s` | enum 4.25 | 1 | Phase 3 (WIRE-04) | existing | `subtitle` (product-type prose) | No partner ID Header, or field undefined |
| `typec.partner_dfp_type` | `s` | enum 4.25 (FIX-05: `host`, `power_brick`) | 1 | Phase 3 (WIRE-04); value Phase 1 (FIX-05) | existing | `subtitle` (product-type prose) | No partner ID Header, or field undefined |
| `typec.dp_lanes` | `u` | DisplayPort lanes, 2 or 4 (LINK-09) | 1 | Phase 7 (LINK-09) | DP lanes | new | No DisplayPort altmode active, or pin assignment unreadable |
| `typec.dp_pin_assignment` | `s` | enum 4.40 | 1 | Phase 7 (LINK-09) | DP lanes | new | No DisplayPort altmode active |
| `typec.billboard_altmodes` | `aa{sv}` | Billboard altmodes: `svid` `u`, `mode` `u`, `state` `s` (enum 4.19) | 1 | Phase 3 (WIRE-04) | existing | `usb_altmode_svids` | No Billboard capability (USB device and hub entries only) |
| `typec.billboard_state` | `s` | enum 4.19 | 1 | Phase 3 (WIRE-04) | existing | `usb_altmode_state` | No Billboard capability |
| `typec.billboard_failures` | `as` | enum 4.20 | 1 | Phase 3 (WIRE-04) | existing | `usb_altmode_failure` | No Billboard capability (empty list when it reports no failure) |
| `cable.speed` | `s` | enum 4.10 | 1 | Phase 3 (WIRE-04) | existing | `cable_speed` | No cable VDO |
| `cable.speed_mbps` | `u` | Mbps, headline aggregate (480, 5000, 10000, 40000, 80000) | 1 | Phase 3 (WIRE-04) | existing | `cable_speed` (derived) | No cable VDO, or speed reserved |
| `cable.current` | `s` | enum 4.11 | 1 | Phase 3 (WIRE-04) | existing | `cable_max_current` | No cable VDO |
| `cable.max_current_ma` | `u` | mA (900, 3000, 5000) | 1 | Phase 3 (WIRE-04) | existing | `cable_max_current` (derived) | No cable VDO, or current reserved |
| `cable.max_power_mw` | `u` | mW, capped at 240 W only when EPR capable (FIX-02) | 1 | Phase 3 (WIRE-04); value Phase 1 (FIX-02) | existing | `cable_max_power` | No cable VDO, or current or VBUS unknown |
| `cable.max_vbus_mv` | `u` | mV (FIX-01) | 1 | Phase 3 (WIRE-04); value Phase 1 (FIX-01) | existing | `cable_max_power` input (not published raw) | Encoding unknown for the PD revision |
| `cable.type` | `s` | enum 4.9 | 1 | Phase 3 (WIRE-04); value Phase 1 (FIX-07) | existing | `cable_type` | Neither active nor passive determinable |
| `cable.vendor` | `s` | name, untrusted text | 1 | Phase 3 (WIRE-04) | existing | `cable_vendor` | VID zero, unknown, or an e-marker chip maker (then `cable.emarker_chip_vendor`) |
| `cable.vendor_id` | `u` | e-marker ID Header VID | 1 | Phase 3 (WIRE-04) | existing | `cable.trust.*` input (not published raw) | No cable identity |
| `cable.product_id` | `u` | Product VDO PID, bits 31:16 (FIX-06) | 1 | Phase 3 (WIRE-04); value Phase 1 (FIX-06) | existing | new | No cable identity |
| `cable.vendor_source` | `s` | enum 4.38 | 1 | Phase 5 (LINK-07) | vendor source | new | `cable.vendor` absent |
| `cable.emarker_read` | `b` | `true` when the cable's identity VDOs were read | 1 | Phase 3 (WIRE-04) | existing | `cable.no_emarker` input | Not read: "not visible" is not "missing" (UCSI may hide cable nodes), so `false` is never known and the key is absent instead (rule 5) |
| `cable.emarker_chip_vendor` | `s` | e-marker chip maker name (CPS, VIA, Injoinic, Hynetek, Cypress, ...) | 1 | Phase 5 (LINK-06) | e-marker silicon | new | VID is not a chip maker |
| `cable.fingerprint_name` | `s` | name from the user-fetched fingerprints file | 1 | Phase 5 (LINK-08) | vendor source | new | No fingerprints file, or no match |
| `cable.epr_capable` | `b` | Cable VDO bit 17 | 1 | Phase 5 (LINK-04) | cable trust | new | No cable VDO |
| `cable.plug_type` | `s` | enum 4.39 | 1 | Phase 5 (LINK-04) | cable trust | new | No cable VDO |
| `cable.latency_max_ns` | `u` | ns, upper bound of the encoded latency bucket | 1 | Phase 5 (LINK-04) | cable trust | new | No cable VDO, reserved encoding, or the open-ended top bucket |
| `trust.state` | `s` | enum 4.29 | 1 | Phase 5 (LINK-04, LINK-05) | cable trust | new | No cable attached |
| `trust.flags` | `aa{sv}` | flags: `code` `s` (enum 4.30), `severity` `s` (enum 4.31), `kind` `s` (enum 4.32) | 1 | Phase 3 (existing flags); Phase 5 (LINK-04) | cable trust | `cable.trust.zero_vid`, `cable.trust.vid_unknown`, `cable.trust.reserved_bits` | No cable VDOs read (LINK-04: no flags then); an empty list means "read, nothing to flag" |
| `battery.name` | `s` | kernel supply name, e.g. `BAT0` | 1 | Phase 4 (CHG-01) | battery and charging | new | No system battery (`type=Battery`, not `scope=Device`) |
| `battery.status` | `s` | enum 4.26 | 1 | Phase 4 (CHG-01) | battery and charging | new | No system battery |
| `battery.capacity_pct` | `u` | percent | 1 | Phase 4 (CHG-01) | battery and charging | new | No `capacity` |
| `battery.charge_end_threshold_pct` | `u` | percent | 1 | Phase 4 (CHG-01) | battery and charging | new | No `charge_control_end_threshold` (vendor limits without a number stay hedged, CHG-02) |
| `battery.charge_behaviour` | `s` | enum 4.27 | 1 | Phase 4 (CHG-01) | battery and charging | new | No `charge_behaviour` |
| `battery.charge_type` | `s` | enum 4.28 | 1 | Phase 4 (CHG-01) | battery and charging | new | No `charge_types` or `charge_type`, or `N/A` |
| `battery.ac_online` | `b` | any `type=Mains` supply (or USB-C supply) online | 1 | Phase 4 (CHG-01) | battery and charging | new | No AC supply published |
| `network.ifname` | `s` | kernel interface name | 1 | Phase 6 (NET-01) | network | new | No netdev bound to this USB device |
| `network.speed_mbps` | `u` | Mbps, kernel `speed` | 1 | Phase 6 (NET-01) | network | new | No carrier, or kernel reports `-1` |
| `network.duplex` | `s` | enum 4.33 | 1 | Phase 6 (NET-01) | network | new | Kernel `unknown` |
| `network.carrier` | `b` | kernel `carrier` | 1 | Phase 6 (NET-01) | network | new | Interface down (kernel refuses the read) |
| `network.operstate` | `s` | enum 4.34 | 1 | Phase 6 (NET-01) | network | new | Kernel `unknown` |
| `network.rx_errors_count` | `u` | count, saturating at 4294967295 | 1 | Phase 6 (NET-01) | network | new | No statistics |
| `network.tx_errors_count` | `u` | count, saturating at 4294967295 | 1 | Phase 6 (NET-01) | network | new | No statistics |
| `network.adapter_max_mbps` | `u` | Mbps, adapter's best supported link mode (ethtool `LINKMODES_GET`) | 1 | Phase 6 (NET-02) | network | new | Built without `ethtool`, under `--sysfs-root`, or the query failed |
| `display.connector` | `s` | DRM connector name, e.g. `DP-1` | 1 | Phase 7 (DISP-02) | display | new | Never on a `display` entry |
| `display.connector_type` | `s` | enum 4.36 | 1 | Phase 7 (DISP-02) | display | new | Never on a `display` entry |
| `display.pnp_id` | `s` | EDID 3-letter manufacturer code | 1 | Phase 7 (DISP-01) | display | new | EDID unreadable or malformed |
| `display.edid_version` | `s` | `"1.3"`, `"1.4"` | 1 | Phase 7 (DISP-01) | display | new | EDID unreadable |
| `display.max_width_px` | `u` | px of the monitor's top mode | 1 | Phase 7 (DISP-01) | display | new | No mode parseable from EDID |
| `display.max_height_px` | `u` | px of the monitor's top mode | 1 | Phase 7 (DISP-01) | display | new | No mode parseable from EDID |
| `display.max_refresh_hz` | `d` | Hz of the monitor's top mode | 1 | Phase 7 (DISP-01) | display | new | No mode parseable from EDID |
| `display.live_width_px` | `u` | px of the live mode | 1 | Phase 7 (DISP-03) | display | new | `display.live_mode_status` is not `read` |
| `display.live_height_px` | `u` | px of the live mode | 1 | Phase 7 (DISP-03) | display | new | `display.live_mode_status` is not `read` |
| `display.live_refresh_hz` | `d` | Hz of the live mode | 1 | Phase 7 (DISP-03) | display | new | `display.live_mode_status` is not `read` |
| `display.live_mode_status` | `s` | enum 4.35 | 1 | Phase 7 (DISP-03) | display | new | Never on a `display` entry |
| `kernel.quirks` | `as` | enum 4.24, ascending by bit | 1 | Phase 3 (WIRE-04) | existing | `kernel.quirks` | Not a USB entry (USB entries with no quirk carry an empty list, inferred) |
| `kernel.over_current_count` | `u` | count, hub port `over_current_count` since connect | 1 | Phase 8 (LIVE-02) | fault hints | new | No hub port object |
| `kernel.reenumeration_count` | `u` | count of USB re-enumerations while the Type-C partner stayed attached, this connection | 1 | Phase 8 (LIVE-02) | fault hints | new | Not a Type-C port, or no partner |
| `verdicts.charging` | `a{sv}` | verdict envelope (section 7); codes 4.8 plus the CHG-02 battery codes and the CHG-05 hold-back hint | 1 | Phase 3 (WIRE-04, MODEL-02); battery codes Phase 4 (CHG-02, CHG-05) | battery and charging | `charging_diag` | Devices5 `present == false`: no PD source and no battery verdict |
| `verdicts.data_rate` | `a{sv}` | verdict envelope; codes 4.7 | 1 | Phase 3 (WIRE-04, MODEL-02) | existing | `usb_link_verdict`, `usb_link_degraded` | Verdict `unknown` (no BOS speed, or unknown link speed) |
| `verdicts.data_link` | `a{sv}` | verdict envelope; codes from D-09 (section 7) | 1 | Phase 5 (LINK-02, LINK-03) | data link | `cable.data_speed_limit` | No comparable ceiling known |
| `verdicts.cable_trust` | `a{sv}` | verdict envelope; summarizes `trust.state` and `trust.flags` | 1 | Phase 5 (LINK-04, LINK-05) | cable trust | `cable.trust.*` | No cable, or nothing worth a verdict |
| `verdicts.network` | `a{sv}` | verdict envelope; codes `usb_link_limits`, `below_adapter_maximum` (D-09) | 1 | Phase 6 (NET-01, NET-02) | network | new | No netdev, or no carrier |
| `verdicts.display` | `a{sv}` | verdict envelope; codes from DISP-03 (section 7) | 1 | Phase 7 (DISP-03) | display | new | Not a `display` entry |
| `verdicts.fault` | `a{sv}` | verdict envelope; raised only, clears with the connection (D-10) | 1 | Phase 8 (LIVE-02) | fault hints | new | No fault seen this connection |
| `verdicts.hub_power` | `a{sv}` | verdict envelope; budget versus committed (D-08) | 1 | Phase 3 (MODEL-02) | existing | `hub.power_budget_ma`, `hub.power_committed_ma` (comparison was client-side) | Not a bus-powered hub |
| `sources.<section.key>` | `s` | enum 4.21, one value per labeled fact | 1 | Phase 9 (OUT-01) | source labels | new | Provenance not tracked for that fact |
| `sources.cable.max_power_mw` | `s` | enum 4.21, `emarker_claim` | 1 | Phase 9 (OUT-01) | source labels | new | `cable.max_power_mw` absent |
| `sources.power.charger_max_mw` | `s` | enum 4.21, `charger_claim` | 1 | Phase 9 (OUT-01) | source labels | new | `power.charger_max_mw` absent |
| `sources.power.requested_mw` | `s` | enum 4.21, `negotiated` | 1 | Phase 9 (OUT-01) | source labels | new | `power.requested_mw` absent |
| `sources.battery.capacity_pct` | `s` | enum 4.21, `measured` | 1 | Phase 9 (OUT-01) | source labels | new | `battery.capacity_pct` absent |
| `sources.identity.vendor` | `s` | enum 4.21, `descriptor` or `database` | 1 | Phase 9 (OUT-01) | source labels | new | `identity.vendor` absent |

Notes:

- Hub depth (MODEL-06, D-14): a Thunderbolt dock with its own xHCI is a
  separate USB tree. Its root hub is not an entry, so the dock's top-level
  USB entries have no `topology.parent_id` and carry `topology.via` naming the
  `tb:` router (or the `typec:` port when no router is visible) (inferred
  from D-14's "its root hub has no parent_id and carries via", adapted to root
  hubs not being entries). `topology.hub_depth_raw` and
  `topology.hub_depth_external` restart at that root. Exact derivation is
  Phase 3 research.
- The `verdicts.<family>` rows describe one element of the `verdicts` list;
  the envelope keys (`family`, `code`, `severity`, `culprit`, `summary`,
  `detail`, `facts`, `since_generation`) are defined in section 7 by plan
  02-02, not here.

## 6. Devices5 to Devices6 mapping

Every Devices5 field, `properties` key and interface member, with its Devices6
location or the reason it is dropped. Renames listed here feed the
semantic-change ledger (D-13, section 9).

### 6.1 Positional fields

Devices5 `DeviceEntry` is `(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)`.

| Devices5 field | Parent | Devices5 type | Devices6 location | Change |
|---|---|---|---|---|
| `id` | `DeviceEntry` | `s` | core `id` | Unchanged for `usb:` and `typec:` entries |
| `category` | `DeviceEntry` | `s` | core `category` | Debug string becomes token 4.1 (`UsbDevice` to `usb_device`) |
| `device_class` | `DeviceEntry` | `s` | `identity.device_class` | Token 4.3; absent on Type-C ports (Devices5 sent `Unknown`) |
| `device_subclass` | `DeviceEntry` | `s` | `identity.device_subclass` | Empty string becomes an absent key |
| `status` | `DeviceEntry` | `s` | core `status` | Debug string becomes token 4.2 |
| `headline` | `DeviceEntry` | `s` | core `headline` | Unchanged |
| `subtitle` | `DeviceEntry` | `s` | core `subtitle` | Unchanged |
| `icon` | `DeviceEntry` | `s` | core `icon` | Unchanged |
| `vendor` | `DeviceEntry` | `s` | `identity.vendor` | Empty string becomes an absent key; `identity.vendor_source` says where it came from |
| `product` | `DeviceEntry` | `s` | `identity.product` | Empty string becomes an absent key |
| `vendor_id` | `DeviceEntry` | `q` | `identity.vendor_id` | `q` to `u`; the zero sentinel becomes an absent key |
| `product_id` | `DeviceEntry` | `q` | `identity.product_id` | `q` to `u`; the zero sentinel becomes an absent key; value from the Product VDO, not bcdDevice (FIX-06) |
| `primary_driver` | `DeviceEntry` | `s` | `identity.driver` | Renamed; empty string becomes an absent key |
| `properties` | `DeviceEntry` | `a(ss)` | split across sections | Every key mapped in 6.2; string values become typed values |
| `port_number` | `DeviceEntry` | `i` | `typec.port_number` | `i` to `u`; the minus-one sentinel becomes an absent key |
| `link_speed_mbps` | `DeviceEntry` | `u` | `link.speed_mbps` | The zero sentinel becomes an absent key |
| `usb_version` | `DeviceEntry` | `s` | `link.usb_version` | Empty string becomes an absent key |
| `power` | `DeviceEntry` | `(uuus)` | `power` section | The positional tuple becomes named keys; no more tuple growth |
| `power_in_mw` | `PowerEntry` | `u` | `power.requested_mw` | Renamed to say what it is (the sink's request, D-13); the zero sentinel becomes an absent key |
| `power_out_mw` | `PowerEntry` | `u` | `power.sourcing_mw` | Renamed; the zero sentinel becomes an absent key |
| `contract_mw` | `PowerEntry` | `u` | `power.contract_mw` | The zero sentinel becomes an absent key |
| `power_role` | `PowerEntry` | `s` | `power.role` | Debug string becomes token 4.5 (`DualRole` to `dual_role`); absent on non-Type-C entries |
| `charging_diag` | `DeviceEntry` | `(bsssb)` | `verdicts.charging` | Becomes the `charging` family in `verdicts`; plan 02-02 defines the envelope (section 7) |
| `present` | `DiagnosticEntry` | `b` | presence of `verdicts.charging` | `present == false` means no verdict: the element is absent |
| `bottleneck` | `DiagnosticEntry` | `s` | `verdicts.charging` `code` | Debug string becomes token 4.8 (`CableNoEMarker` to `cable_no_emarker`) |
| `summary` | `DiagnosticEntry` | `s` | `verdicts.charging` `summary` | Unchanged meaning; advisory English |
| `detail` | `DiagnosticEntry` | `s` | `verdicts.charging` `detail` | Advisory English; the daemon stops embedding remedies (D-08) |
| `is_warning` | `DiagnosticEntry` | `b` | `verdicts.charging` `severity` | `true` means severity `warning`; `false` maps to `info` or `notice` per code (section 7) |
| `pdo_list` | `DeviceEntry` | `a(usuuuub)` | `power.pdos` | Positional struct becomes an `aa{sv}`; empty list becomes an absent key |
| `index` | `PdoEntry` | `u` | `power.pdos[].index` | Unchanged |
| `kind` | `PdoEntry` | `s` | `power.pdos[].kind` | Label becomes token 4.6 (`PPS` to `pps`) |
| `voltage_mv` | `PdoEntry` | `u` | `power.pdos[].voltage_mv` | Unchanged |
| `max_voltage_mv` | `PdoEntry` | `u` | `power.pdos[].max_voltage_mv` | The zero sentinel (fixed supplies) becomes an absent key |
| `current_ma` | `PdoEntry` | `u` | `power.pdos[].current_ma` | Unchanged |
| `power_mw` | `PdoEntry` | `u` | `power.pdos[].power_mw` | Unchanged |
| `is_active` | `PdoEntry` | `b` | `power.pdos[].active` | Renamed |
| `active_pdo_index` | `DeviceEntry` | `i` | dropped | Derivable from the one element with `active == true`; the minus-one sentinel goes with it |

### 6.2 Property keys

All 50 keys emitted at 2e0eb1d (30 from `DeviceSummary::from_usb_device`, 19
from `DeviceSummary::from_typec_port`, `transport.usb4` from
`src/sysfs/manager.rs`) plus Phase 1's `transport.dp_advertised` and
`transport.tb_advertised` (01-CONTEXT D-14). `src/` showed no further Devices5
key when this was written. Entries: `usb` = `UsbDevice` and `Hub`, `typec` =
`TypeCPort`.

| Devices5 key | Entries | Devices5 value | Devices6 key | Devices6 type | Change |
|---|---|---|---|---|---|
| `serial` | usb | iSerial string | `identity.serial` | `s` | Moved; unchanged value (T-02-02) |
| `mount` | usb | `removable` \| `fixed` | `identity.mount` | `s` | Moved; token 4.23 |
| `drivers` | usb | comma-joined, e.g. `"usbhid, hid-generic"`, only with two or more drivers | `identity.drivers` | `as` | Comma-joined string becomes a list; always present when any interface is bound |
| `usb_max_power_ma` | usb | decimal string, e.g. `"500"` | `power.declared_max_ma` | `u` | Stringified integer becomes `u`; renamed to say it is a declared maximum |
| `transport.usb2` | usb | `"true"` flag, speed 1-480 Mbps | dropped | | Derivable from `link.speed_mbps` (1-480) |
| `transport.usb3` | usb | `"true"` flag, speed 5000 Mbps or more | dropped | | Derivable from `link.speed_mbps` (5000 or more) |
| `usb_bos_container_id` | usb | UUID string | `identity.container_id` | `s` | Moved to `identity` (it names the physical device across its functions, inferred) |
| `usb_capable_rx_lanes` | usb | decimal string | `link.capable_rx_lanes` | `u` | Stringified integer becomes `u` |
| `usb_capable_tx_lanes` | usb | decimal string | `link.capable_tx_lanes` | `u` | Stringified integer becomes `u` |
| `usb_altmode_svids` | usb | comma-joined 4-digit hex, e.g. `"ff01,8087"` | `typec.billboard_altmodes` | `aa{sv}` | Comma-joined hex becomes a list of `svid` `u`, `mode` `u`, `state` `s` |
| `usb_altmode_state` | usb | `Successful` \| `Unsuccessful` \| `NotAttempted` \| `UnspecifiedError` | `typec.billboard_state` | `s` | Label becomes token 4.19 |
| `usb_altmode_failure` | usb | comma-joined `no_usb_pd`, `no_battery` | `typec.billboard_failures` | `as` | Comma-joined string becomes a list; tokens 4.20 |
| `usb_bos_suppressed` | usb | `"true"` flag | `link.bos_suppressed` | `b` | Flag string becomes `b`; known `false` is published |
| `usb_capable_speed_mbps` | usb | decimal string | `link.capable_speed_mbps` | `u` | Stringified integer becomes `u` |
| `usb_capable_speed` | usb | label, e.g. `"SuperSpeed 5 Gbps"` | dropped | | Display label derivable from `link.capable_speed_mbps`; clients format it |
| `usb_capable_gen` | usb | `"Gen 2x1"` ... | `link.capable_gen` | `s` | Label becomes token 4.22 |
| `usb_functional_floor_mbps` | usb | decimal string | `link.functional_floor_mbps` | `u` | Stringified integer becomes `u` |
| `usb_link_verdict` | usb | `AtCapability` \| `BelowCapability` \| `Degraded` | `verdicts.data_rate` | `a{sv}` | Becomes the `data_rate` verdict; `code` is token 4.7 |
| `usb_link_degraded` | usb | `"true"` flag when `Degraded` | dropped | | Duplicated the verdict; replaced by `verdicts.data_rate` severity `warning` |
| `port.id` | usb | e.g. `"usb5-port2"` | `topology.port_id` | `s` | Moved to `topology` |
| `port.peer_id` | usb | e.g. `"usb6-port2"` | `topology.peer_port_id` | `s` | Moved to `topology` |
| `port.peer_state` | usb | kernel state, may contain spaces | `topology.peer_port_state` | `s` | Kernel string becomes token 4.13 (`not attached` to `not_attached`) |
| `port.connect_type` | usb | `hotplug` \| `hardwired` \| `not used` | `topology.connect_type` | `s` | Token 4.12 (`not used` to `not_used`) |
| `hub.ports_total` | usb (hubs) | decimal string | `topology.hub_ports_total` | `u` | Stringified integer becomes `u` |
| `hub.ports_used` | usb (hubs) | decimal string, `"0"` real | `topology.hub_ports_used` | `u` | Stringified integer becomes `u` |
| `power.source` | usb | `bus` \| `self` | `power.source` | `s` | Same key name, now inside the `power` section; token 4.14 |
| `hub.power_budget_ma` | usb (hubs) | decimal string | `topology.hub_power_budget_ma` | `u` | Stringified integer becomes `u`; feeds `verdicts.hub_power` |
| `hub.power_committed_ma` | usb (hubs) | decimal string | `topology.hub_power_committed_ma` | `u` | Stringified integer becomes `u`; feeds `verdicts.hub_power` |
| `kernel.quirks` | usb | comma-joined uppercase names | `kernel.quirks` | `as` | Comma-joined string becomes a list of tokens 4.24 |
| `product_db` | usb | hwdb model name | `identity.product_db` | `s` | Moved to `identity` |
| `data_role` | typec | `host` \| `device` | `typec.data_role` | `s` | Token 4.15 |
| `power_mode` | typec | kernel `power_operation_mode` | `typec.power_op_mode` | `s` | Renamed; token 4.17 (`1.5A` to `typec_1_5a`) |
| `usb_device` | typec | `usb:<bus_port>` | `topology.usb_device_id` | `s` | Moved; the reverse link `topology.typec_port_id` is new |
| `pd_contract` | typec | `"9.0V @ 2.00A"` | `power.contract_mv`, `power.requested_ma` | `u` | A prose string carrying two numbers becomes two typed keys |
| `pd_revision` | typec | e.g. `"3.0"` | `typec.pd_revision` | `s` | Moved |
| `plug_orientation` | typec | `normal` \| `reverse` | `typec.orientation` | `s` | Renamed; token 4.18 |
| `transport.dp_altmode` | typec | `"true"` flag | `typec.dp_active` | `b` | Flag string becomes `b`, known `false` published; active only (FIX-08) |
| `transport.tb` | typec | `"true"` flag | `typec.tb_active` | `b` | Flag string becomes `b`; active only (FIX-08) |
| `transport.usb4` | typec | `"true"` flag (from the manager) | `typec.usb4_active` | `b` | Flag string becomes `b`, known `false` published |
| `cable_speed` | typec | label, e.g. `"USB 3.2 Gen 2 (10 Gbps)"` | `cable.speed` | `s` | Label becomes token 4.10; the number moves to `cable.speed_mbps` (`u`) |
| `cable_max_current` | typec | `"3A"` \| `"5A"` \| `"USB Default"` | `cable.current` | `s` | Label becomes token 4.11; the number moves to `cable.max_current_ma` (`u`) |
| `cable_max_power` | typec | `"60W"`, `"100W"`, `"240W"` | `cable.max_power_mw` | `u` | `"65W"`-style string becomes milliwatts `u`; 240 W only when EPR capable (FIX-02) |
| `cable_type` | typec | `active` \| `passive` | `cable.type` | `s` | Token 4.9 |
| `cable_vendor` | typec | vendor name | `cable.vendor` | `s` | Moved; chip-maker VIDs move to `cable.emarker_chip_vendor` (LINK-06) |
| `cable.trust.zero_vid` | typec | `"true"` flag | `trust.flags` | `aa{sv}` | Becomes a flag element with `code` `zero_vid` and a graded severity (note with a clean VDO, LINK-04) |
| `cable.trust.vid_unknown` | typec | `"true"` flag | `trust.flags` | `aa{sv}` | Becomes a flag element with `code` `vid_unknown` |
| `cable.trust.reserved_bits` | typec | `"true"` flag | `trust.flags` | `aa{sv}` | Becomes a flag element with `code` `reserved_bits` |
| `cable.data_speed_limit` | typec | cable speed label | dropped | | Replaced by `verdicts.data_link` code `cable_limit` with both rates in `facts` (LINK-02) |
| `charger_max` | typec | `"65W"` | `power.charger_max_mw` | `u` | `"65W"`-style string becomes milliwatts `u` |
| `cable.no_emarker` | typec | `"true"` flag | dropped | | Duplicated `verdicts.charging` code `cable_no_emarker` (same conditions by construction in `src/summary.rs`); `cable.emarker_read` carries the fact itself |
| `transport.dp_advertised` | typec | `"true"` flag (Phase 1) | `typec.dp_advertised` | `b` | Flag string becomes `b`, known `false` published |
| `transport.tb_advertised` | typec | `"true"` flag (Phase 1) | `typec.tb_advertised` | `b` | Flag string becomes `b`, known `false` published |

### 6.3 Methods, properties and signals

Signal names `VerdictChanged` and `DevicesChanged` are fixed by D-10; plan
02-02 defines them in section 8.

| Devices5 member | Kind | Devices5 signature | Devices6 replacement | Notes |
|---|---|---|---|---|
| `ListDevices` | method | `() -> a(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)` | `ListDevices() -> a(ssssssa{sv})` | New entry shape (2.1) |
| `ListPorts` | method | `() -> ai` | none | Dropped (D-06): usbee never calls it; filter `ListDevices` on `category == "typec_port"` and read `typec.port_number` |
| `Diagnose` | method | `(i) -> (bsssb)` | none | Dropped (D-06): subsumed by `verdicts.charging` on the Type-C port entry; `GetDevice("typec:port0")` fetches one entry |
| `SnapshotJson` | method | `() -> s` | `SnapshotJson() -> s` | Unchanged; not part of the wire contract |
| `Refresh` | method | `() -> u` | `Refresh() -> u` | Returns the new `Generation` instead of the entry count (inferred); `DeviceCount` carries the count |
| `Version` | property | `s` | `Version` `s` | Unchanged |
| `DeviceCount` | property | `u` | `DeviceCount` `u` | Unchanged |
| `DeviceAdded` | signal | `(ss)` | `DevicesChanged` with `kind` `added` | One event per dock or group per settle window; `members` carries `(id, headline)` pairs |
| `DeviceRemoved` | signal | `s` | `DevicesChanged` with `kind` `removed` | `members` carries the headline, so clients need no pre-removal lookup |
| `DeviceChanged` | signal | `s` | `DevicesChanged` with `kind` `changed` | Same fingerprint idea; `reconnected` is new (LIVE-01) |
| `CapabilityDegraded` | signal | `(iss)` | `VerdictChanged` with `family` `charging`, `change` `raised` or `updated` to severity `warning` | Keyed on the string `id`, not the port number (D-10) |
| `CapabilityRestored` | signal | `i` | `VerdictChanged` with `family` `charging`, `change` `cleared` or `updated` away from `warning` | Keyed on the string `id` |
| `DataRateDegraded` | signal | `(sss)` | `VerdictChanged` with `family` `data_rate`, severity `warning` | Same key (`id`) as before |
| `DataRateRestored` | signal | `s` | `VerdictChanged` with `family` `data_rate`, `change` `cleared` or `updated` | Same key (`id`) as before |

New members with no Devices5 counterpart: `GetDevice`, `SchemaVersion`,
`Generation`, `Features` (2.3).
