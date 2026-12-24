# Devices6 design spec: org.usbeehive.Devices6

> 2026-12-07. Phase 2 deliverable for WIRE-01 and WIRE-02. Phase 3 implements
> it as a skeleton (WIRE-04); Phases 4-9 extend it by adding keys, enum tokens
> and verdict codes. Companion consumer spec:
> `.planning/specs/DBUS-V6-CONSUMER-SPEC.md`.
> Convention: `(inferred)` marks a choice made while writing this spec that no
> D-XX decision in `02-CONTEXT.md` fixes. Everything else restates a locked
> decision, cited by ID.

> **User decisions, 2026-12-07** (these override any `(inferred)` mark on the
> same point):
> - **U-01:** the daemon owns the `hub_power` verdict family; usbee drops its
>   client-side over-budget calculation.
> - **U-02:** `cable_trust` stays capped below `warning` (trust flags are
>   claims about who made the cable; a cable that actually limits the user is
>   reported by `charging` / `data_link` with culprit `cable`). One exception,
>   proposed to the user with no objection raised: `epr_contradiction`
>   (EPR capable claimed with a 20 V maximum VBUS, trust flag
>   `epr_with_20v_max`) is a possible safety issue, since a source may enter
>   EPR on the strength of the e-marker, so it reaches `warning` and notifies.
> - **U-03:** Devices5 removal not before usbeehive 0.14.0 (as in section on
>   the transition plan).
> - **U-04:** Thunderbolt routers / XDomain peers (`tb:`) and external
>   monitors (`drm:`) are their own entries, as designed.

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

Status: complete. Sections 1-6 were written by plan 02-01, sections 7-13 by
plan 02-02, which also appended tables 4.41-4.47, the CHG-02 and CHG-05 rows
of table 4.8, and the Phase 1 keys `cable.decode_warning` and `cable.vpd` to
sections 5 and 6.2.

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
| `SchemaVersion` | property | `u` | Additive-revision counter for this interface. `1` at 0.13.0, `2` at 0.13.1 (`data_rate` fact `bandwidth_sensitive`); plus one for each additive revision (new key, section, enum token, verdict family or code, `Features` name) shipped in a released daemon. Never decreases. Lets a client ask "does this daemon know key X" without parsing `Version`. |
| `Generation` | property | `u` | Monotonic snapshot counter. `0` before the first enumeration completes; `1` after the initial enumeration at daemon start. Increments by one on every refresh that emits a `DevicesChanged` or `VerdictChanged` signal (any entry added, removed, changed in its fingerprinted state, or any verdict raised, updated or cleared); a refresh that changes only raw power magnitudes (the 500 ms jitter Devices5 already excludes from `DeviceChanged`) does not increment it (inferred). Not persisted: it restarts at `1` with the daemon, so a client also refetches on `NameOwnerChanged` of `org.usbeehive.Devices`. Wraps to `1` after `4294967295` (inferred; unreachable in practice). |
| `Features` | property | `as` | Section and capability names this daemon populates, so a client can tell "built without the `drm` feature" from "no monitor". Initial names at 0.13.0: the section names `identity`, `link`, `topology`, `power`, `typec`, `cable`, `trust`, `kernel`, `verdicts`, `sources`, plus `battery`, `network`, `display` when the build and host can populate them; capability names `thunderbolt`, `usb_ids`, `cable_fingerprints`, `ethtool`, `drm`; and one `verdict:<family>` name per verdict family the daemon can raise (`verdict:charging`, `verdict:data_rate`, ...). Unknown names are ignored. (Naming scheme inferred.) |
| `ListDevices` | method | `() -> a(ssssssa{sv})` | One entry per summary in the latest snapshot, in snapshot order. |
| `GetDevice` | method | `(s) -> (ssssssa{sv})` | The entry with that `id`. An unknown id returns the D-Bus error `org.usbeehive.Error.NoSuchDevice` (inferred), never an empty entry. |
| `Refresh` | method | `() -> u` | Force a re-enumeration; returns the `Generation` after it (inferred: `DeviceCount` already carries the count). |
| `SnapshotJson` | method | `() -> s` | The library's serialized model of every entry as JSON (snake_case keys such as `device_class`), not the object the CLI prints with `--json` (camelCase keys such as `deviceClass`). Diagnostic convenience; not part of this contract and may change with the library model. |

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

The live direction, else capability. A port whose kernel role
(`typec.power_role`) is `source` with something attached is `source`, whatever
the partner advertises: a dual-role partner (a phone, a power bank) publishes
source PDOs while this machine powers it. Devices5 `power.power_role` keeps
its value in that case (`Sink`, or `DualRole` without partner PDOs).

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
battery codes (CHG-02) and the hold-back hint (CHG-05), listed here and
defined in 7.2.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| `NoCharger` | `no_charger` | No charger detected, or no source PDOs |
| `ChargerLimit` | `charger_limit` | Charger offers less than expected |
| `CableLimit` | `cable_limit` | Cable e-marker rated below what the charger can deliver |
| `CableNoEMarker` | `cable_no_emarker` | Contract pinned at 3 A, selected PDO offers more, no e-marker visible |
| `DeviceLimit` | `device_limit` | Contract well below what the charger can deliver |
| `SinkLimit` | `sink_limit` | Contract healthy, sink requests much less (charge limit, thermal) |
| `Fine` | `fine` | Charging at the charger's maximum |
| (new, CHG-02) | `battery_full` | Battery full; the charger holds it there |
| (new, CHG-02) | `charge_limit_reached` | Capacity at or above the numeric end threshold and not charging |
| (new, F2) | `charge_paused` | Capacity below the numeric end threshold and at or above the start threshold (or the end threshold minus 5 points when no usable start threshold is known, hedged), not charging on a charger port. Discharging, only within the 5 points below the end threshold and not below a usable start threshold; further down it is `on_battery_with_charger` |
| (new, CHG-02) | `firmware_charge_limit` | A vendor or firmware limit without a numeric threshold (hedged) |
| (new, CHG-02) | `charging_on_hold` | `charge_behaviour` inhibits or reverses charging |
| (new, CHG-02) | `not_charging` | On AC, not charging, no limit or hold explains it (hedged) |
| (new, CHG-02) | `on_battery_with_charger` | A charger is connected but the system runs on battery (after the CHG-03 hold) |
| (new, CHG-05) | `charger_held_back` | The charger offers 3 A or less although its rating is higher, and no e-marker was read (hedged hint) |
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

**Labeled keys** (`usbeehive::sources::LABELED_KEYS`). A key is in
`sources` exactly when its section publishes it for that entry (D-02: a fact
is labeled only when present, and every present labeled fact is labeled);
every other key is never labeled. Rows marked *inferred* are Phase 9's
reading of D-02, not fixed by the requirement text.

| Keys | Source |
|---|---|
| `identity.vendor` | From `vendor_source`: iManufacturer `descriptor`; `usb.ids` or built-in table `database`; Thunderbolt `vendor_name` `kernel` (*inferred*). With no `vendor_source`, the name is the built-in VID table's: `database` |
| `identity.product_db` | `database` (udev hwdb) |
| `identity.driver` | `kernel` (*inferred*) |
| `link.speed_mbps` | `negotiated` |
| `link.usb_version`, `link.capable_speed_mbps`, `link.capable_gen`, `link.functional_floor_mbps`, `link.capable_rx_lanes`, `link.capable_tx_lanes` | `descriptor` (device descriptor, BOS) |
| `power.charger_max_mw`, `power.pdos` | `charger_claim` |
| `power.requested_mw`, `power.contract_mv`, `power.requested_ma` | `negotiated`; absent with their keys when the UCSI reading is distrusted (`contract_trusted` false: a charging battery proves it wrong, or an unconfirmed vSafe5V reading, 5 V while the charger offers 9 V or more to a battery-powered sink) or when the port has no PD contract (`typec.power_op_mode` `default`, `typec_1_5a` or `typec_3_0a`) (*inferred*) |
| `power.contract_mw`, `power.sourcing_mw` | `negotiated` (*inferred*) |
| `power.declared_max_ma` | `descriptor` |
| `cable.speed`, `cable.speed_mbps`, `cable.current`, `cable.max_current_ma`, `cable.max_power_mw`, `cable.max_vbus_mv`, `cable.epr_capable`, `cable.plug_type`, `cable.latency_max_ns`, `cable.vendor_id`, `cable.product_id` | `emarker_claim` |
| `cable.type` | `emarker_claim` when the e-marker decided (including the PD 3.x bit-3 promotion); `kernel` when the kernel's `type` decided or no classification exists |
| `cable.vendor`, `cable.fingerprint_name`, `cable.emarker_chip_vendor` | `database` |
| `network.speed_mbps`, `network.duplex`, `network.carrier` | `negotiated` |
| `network.rx_errors_count`, `network.tx_errors_count` | `measured` |
| `network.adapter_max_mbps` | `kernel` (driver-declared link modes) |
| `kernel.quirks`, `kernel.over_current_count`, `kernel.reenumeration_count` | `kernel` |
| `battery.capacity_pct` | `measured` |
| `battery.charge_end_threshold_pct`, `battery.charge_start_threshold_pct` | `kernel` (*inferred*: driver-published settings) |
| `display.pnp_id`, `display.edid_version`, `display.max_width_px`, `display.max_height_px`, `display.max_refresh_hz` | `descriptor` (EDID) |
| `display.live_width_px`, `display.live_height_px`, `display.live_refresh_hz` | `negotiated` |

Not labeled: `typec.*`, `topology.*`, `trust.*`, `verdicts`, `thunderbolt` link keys, `power.role`, `power.source`, `power.contract_trusted`, `network.ifname`, `network.operstate`, `display.connector`, `display.connector_type`, `display.live_mode_status`, `cable.emarker_read`, `cable.vpd`, `cable.vendor_source`, `identity.vendor_source` and the other `identity` keys.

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
| (subtitle `Power Sink Device`) | `psd` | Power sink device (UFP type 3) |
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
| (new) | `not_live` | Read from a replayed sysfs tree (`--sysfs-root`); the live mode is never read there, with or without the `drm` feature |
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

### 4.41 Verdict family (`verdicts[].family`, `VerdictChanged` `family`)

Per D-08. Families are added by later phases, never renamed.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (`charging_diag`, `CapabilityDegraded`) | `charging` | Charging bottleneck on a Type-C port (7.2) |
| (`usb_link_verdict`, `DataRateDegraded`) | `data_rate` | BOS capability against negotiated speed on one USB device (7.2) |
| (`cable.data_speed_limit`) | `data_link` | Host, cable, hub and device ceilings against the active rate on one port (7.2) |
| (`cable.trust.*`) | `cable_trust` | Graded cable trust (7.2) |
| (new) | `network` | USB network adapter throughput (7.2) |
| (new) | `display` | External monitor mode (7.2) |
| (new) | `fault` | Mid-session fault hints, raised only (7.2) |
| (client-side in usbee) | `hub_power` | Bus-powered hub budget against declared draw (7.2) |
| (none) | `unknown` | Unmappable |

### 4.42 Verdict severity (`verdicts[].severity`)

Per D-08. `warning` is the only severity that deserves a notification.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (`is_warning` false) | `info` | A finding with nothing to act on (at capability, fine, a battery at its limit) |
| (`is_warning` false) | `notice` | Something holds the connection below what it could do; worth showing, not worth interrupting for |
| (`is_warning` true) | `warning` | Actionable now; badge and notification are appropriate |
| (none) | `unknown` | Never published; clients render it as `info` |

### 4.43 Verdict culprit (`verdicts[].culprit`)

Per D-08. Which party the finding points at.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (new) | `none` | No party limits anything (at capability, fine, host-to-host) |
| (new) | `host` | This computer's port, controller or security policy |
| (new) | `cable` | The cable |
| (new) | `device` | The attached device, or for charging this computer's PD policy as the contract's sink |
| (new) | `hub` | A hub on the path (FIX-11) |
| (new) | `charger` | The charger (PD source) |
| (new) | `sink` | The sink's own request inside a healthy contract (charge limit, thermal) |
| (new) | `battery` | The system battery state or its charge policy (CHG-02) |
| (new) | `adapter` | A network or display adapter |
| (new) | `monitor` | The monitor |
| (none) | `unknown` | A limit exists but the daemon cannot tell which party causes it |

### 4.44 Verdict change (`VerdictChanged` `change`)

Per D-10.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (`CapabilityDegraded`, `DataRateDegraded`) | `raised` | A verdict of this family appeared on the entry |
| (new) | `updated` | The family's verdict changed `code` or `severity` |
| (`CapabilityRestored`, `DataRateRestored`) | `cleared` | The family's verdict disappeared from an entry that still exists |
| (none) | `unknown` | Unmappable |

### 4.45 Devices change kind (`DevicesChanged` `kind`)

Per D-10.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (`DeviceAdded`) | `added` | A group of entries appeared |
| (`DeviceRemoved`) | `removed` | A group of entries disappeared |
| (`DeviceChanged`) | `changed` | Entries present before and after changed their fingerprinted state |
| (new, LIVE-01) | `reconnected` | A removal and an addition at the same location with the same name inside one settle window |
| (none) | `unknown` | Unmappable |

### 4.46 Devices change reason (`DevicesChanged` `detail` key `reason`)

What triggered the refresh behind the event. Token names inferred.

| Devices5 wire string | Devices6 token | Meaning |
|---|---|---|
| (new) | `hotplug` | A udev add, remove or bind event |
| (new) | `state_change` | A udev change event or a timer refresh found a fingerprinted state change |
| (new) | `resume` | Re-enumeration around system suspend and resume (LIVE-02); `notable` is `false` |
| (new) | `refresh` | A client called `Refresh` |
| (none) | `unknown` | Unmappable |

### 4.47 Verdict codes of the other families (`verdicts[].code`)

Charging codes are table 4.8 and data_rate codes table 4.7. The remaining
families' codes, each defined with its severity, culprit and facts in 7.2:

| Family | Devices6 tokens |
|---|---|
| `data_link` | `cable_limit`, `host_limit`, `device_limit`, `hub_limit`, `degraded`, `unknown_cable`, `cable_contradicts_active`, `blocked_by_security`, `host_to_host`, `unknown` |
| `cable_trust` | `proven`, `clean`, `noted`, `warned`, `not_read`, `epr_contradiction`, `unknown` |
| `network` | `usb_link_limits`, `below_adapter_maximum`, `unknown` |
| `display` | `fine`, `below_monitor_maximum`, `adapter_limit`, `unknown_mode`, `unknown` |
| `fault` | `over_current`, `reenumerated`, `unknown` |
| `hub_power` | `within_budget`, `over_budget`, `unknown` |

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
| `link.speed_mbps` | `u` | Mbps, negotiated aggregate; Low Speed (1.5 Mbps) is published as `2` | 1 | Phase 3 (WIRE-04); Thunderbolt entries Phase 5 (LINK-01) | existing | `link_speed_mbps` | Unknown (Devices5 sent `0`) |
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
| `power.requested_mw` | `u` | mW, the sink's requested operating power (UCSI RDO, never measured) | 1 | Phase 3 (WIRE-04) | existing | `power.power_in_mw` | Not sinking (always with `power.role` `source`), or no operating point (Devices5 sent `0`), or the summary distrusts the UCSI reading (`contract_trusted` false), or no PD contract (`typec.power_op_mode` `default`, `typec_1_5a` or `typec_3_0a`) (*inferred*) |
| `power.sourcing_mw` | `u` | mW we source through the port | 1 | Phase 3 (WIRE-04) | existing | `power.power_out_mw` | Not sourcing, or UCSI does not report it (Devices5 sent `0`) |
| `power.contract_mw` | `u` | mW the active PDO allows | 1 | Phase 3 (WIRE-04) | existing | `power.contract_mw` | No active PDO inferred (Devices5 sent `0`), `power.role` `source`, or no PD contract (`typec.power_op_mode` `default`, `typec_1_5a` or `typec_3_0a`) |
| `power.role` | `s` | enum 4.5 | 1 | Phase 3 (WIRE-04) | existing | `power.power_role` | USB device, hub, Thunderbolt and display entries (Devices5 sent `Unknown`) |
| `power.source` | `s` | enum 4.14 | 1 | Phase 3 (WIRE-04) | existing | `power.source` | Config descriptor not read |
| `power.declared_max_ma` | `u` | mA, declared `bMaxPower`, never measured | 1 | Phase 3 (WIRE-04) | existing | `usb_max_power_ma` | `bMaxPower` is zero or unread |
| `power.contract_mv` | `u` | mV of the live contract (UCSI `voltage_now`) | 1 | Phase 3 (WIRE-04) | existing | `pd_contract` (voltage half) | UCSI supply offline or no `voltage_now`, or the summary distrusts the reading (`contract_trusted` false), or no PD contract (`typec.power_op_mode` `default`, `typec_1_5a` or `typec_3_0a`) (*inferred*) |
| `power.requested_ma` | `u` | mA, RDO operating current (UCSI `current_now`) | 1 | Phase 3 (WIRE-04) | existing | `pd_contract` (current half) | UCSI supply offline or no `current_now`, or the summary distrusts the reading (`contract_trusted` false), or no PD contract (`typec.power_op_mode` `default`, `typec_1_5a` or `typec_3_0a`) (*inferred*) |
| `power.contract_trusted` | `b` | true when the UCSI operating point is trusted, false when the summary distrusts it (a charging battery draws more than the reading allows, or an unconfirmed vSafe5V reading: 5 V on the first PDO while the charger offers 9 V or more to a battery-powered sink (*inferred*); then `contract_mv`, `requested_ma`, `requested_mw` are omitted) | 1 | Phase 9 (F1) | contract trust | new | No UCSI reading, or no PD contract (`typec.power_op_mode` `default`, `typec_1_5a` or `typec_3_0a`: nothing to grade) (*inferred*) |
| `power.charger_max_mw` | `u` | mW, highest source PDO the charger advertises | 1 | Phase 3 (WIRE-04) | existing | `charger_max` | No source PDOs, or `power.role` `source` (`power.pdos` stays: it states what the partner advertises) |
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
| `typec.pd_revision` | `s` | `"2.0"`, `"3.0"`, `"3.1"` | 1 | Phase 3 (WIRE-04) | existing | `pd_revision` | Attribute empty, or no USB PD in use (`power_op_mode` `default`, `typec_1_5a` or `typec_3_0a` and the partner shows no Discover Identity or PD node) |
| `typec.dp_active` | `b` | DisplayPort altmode active (FIX-08) | 1 | Phase 3 (WIRE-04); value Phase 1 (FIX-08) | existing | `transport.dp_altmode` | No partner |
| `typec.dp_advertised` | `b` | partner advertises DisplayPort | 1 | Phase 3 (WIRE-04); key Phase 1 (FIX-08) | existing | `transport.dp_advertised` | No partner |
| `typec.tb_active` | `b` | Thunderbolt altmode active (FIX-08) | 1 | Phase 3 (WIRE-04); value Phase 1 (FIX-08) | existing | `transport.tb` | No partner |
| `typec.tb_advertised` | `b` | partner advertises Thunderbolt | 1 | Phase 3 (WIRE-04); key Phase 1 (FIX-08) | existing | `transport.tb_advertised` | No partner |
| `typec.usb4_active` | `b` | USB4 link on this port | 1 | Phase 3 (WIRE-04) | existing | `transport.usb4` (system-wide there) | No partner, or a USB4 link exists, the kernel ties no router to a port (`usb4_port<N>/connector`) and several ports have a partner, or the kernel ties some ports but not the one with the USB4 dock and this port has no `connector` link of its own |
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
| `cable.vpd` | `b` | `true` when the SOP' identity is a VCONN-powered device, not a cable (FIX-07); then no `cable.speed`, `cable.current` or `cable.max_power_mw` | 1 | Phase 3 (WIRE-04); key Phase 1 (FIX-07) | existing | `cable.vpd` | No SOP' identity read |
| `cable.emarker_chip_vendor` | `s` | e-marker chip maker name (CPS, VIA, Injoinic, Hynetek, Cypress, ...) | 1 | Phase 5 (LINK-06) | e-marker silicon | new | VID is not a chip maker |
| `cable.fingerprint_name` | `s` | name from the user-fetched fingerprints file | 1 | Phase 5 (LINK-08) | vendor source | new | No fingerprints file, or no match |
| `cable.epr_capable` | `b` | Cable VDO bit 17 | 1 | Phase 5 (LINK-04) | cable trust | new | No cable VDO |
| `cable.plug_type` | `s` | enum 4.39 | 1 | Phase 5 (LINK-04) | cable trust | new | No cable VDO |
| `cable.latency_max_ns` | `u` | ns, upper bound of the encoded latency bucket | 1 | Phase 5 (LINK-04) | cable trust | new | No cable VDO, reserved encoding, or the open-ended top bucket |
| `trust.state` | `s` | enum 4.29 | 1 | Phase 5 (LINK-04, LINK-05) | cable trust | new | No cable attached |
| `trust.flags` | `aa{sv}` | flags: `code` `s` (enum 4.30), `severity` `s` (enum 4.31), `kind` `s` (enum 4.32) | 1 | Phase 3 (existing flags); Phase 5 (LINK-04) | cable trust | `cable.trust.zero_vid`, `cable.trust.vid_unknown`, `cable.trust.reserved_bits`, `cable.decode_warning` | No cable VDOs read (LINK-04: no flags then); an empty list means "read, nothing to flag" |
| `battery.name` | `s` | kernel supply name, e.g. `BAT0` | 1 | Phase 4 (CHG-01) | battery and charging | new | No system battery (`type=Battery`, not `scope=Device`) |
| `battery.status` | `s` | enum 4.26 | 1 | Phase 4 (CHG-01) | battery and charging | new | No system battery |
| `battery.capacity_pct` | `u` | percent | 1 | Phase 4 (CHG-01) | battery and charging | new | No `capacity` |
| `battery.charge_end_threshold_pct` | `u` | percent | 1 | Phase 4 (CHG-01) | battery and charging | new | No `charge_control_end_threshold` (vendor limits without a number stay hedged, CHG-02) |
| `battery.charge_start_threshold_pct` | `u` | percent, the level below which charging begins (kernel `charge_control_start_threshold`), published as read: 0 is thinkpad_acpi's firmware default (charging starts anywhere below the end threshold), and the `charging` verdict treats it as no start threshold | 1 | Phase 9 (F2) | battery and charging | new | No `charge_control_start_threshold`, or out of 0..=100 (not published by the driver) |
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
| `sources.identity.vendor` | `s` | enum 4.21, `descriptor`, `database` or `kernel` (Thunderbolt `vendor_name`) | 1 | Phase 9 (OUT-01) | source labels | new | `identity.vendor` absent |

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
  `detail`, `facts`, `since_generation`) and the `facts` keys are defined in
  section 7.1, not here.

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
`src/sysfs/manager.rs`) plus the four keys Phase 1 adds: `transport.dp_advertised`
and `transport.tb_advertised` (01-CONTEXT D-14), `cable.decode_warning` (plan
01-04, FIX-04) and `cable.vpd` (plan 01-05, FIX-07). That makes 54 keys; the
last two were added by plan 02-02 after reading the Phase 1 plans, which
`src/` did not reflect yet. Entries: `usb` = `UsbDevice` and `Hub`, `typec` =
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
| `cable.decode_warning` | typec | comma-joined labels, e.g. `"reserved speed value 5, reserved current value 3"` (Phase 1, FIX-04) | `trust.flags` | `aa{sv}` | Each label becomes a flag element of `kind` `decode` with `code` `reserved_speed` or `reserved_current` (table 4.30) |
| `cable.vpd` | typec | `"true"` flag (Phase 1, FIX-07): the SOP' identity is a VCONN-powered device, not a cable | `cable.vpd` | `b` | Flag string becomes `b`, known `false` published |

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

## 7. Verdict envelope

Per D-08 and MODEL-02: every verdict family has the same shape, so a client
renders, mutes and notifies on all of them with one code path, and a new
family (Phases 4-8) adds codes, never a new shape.

### 7.1 Verdict shape

The `verdicts` section holds an `aa{sv}`: one `a{sv}` verdict per family per
entry, at most one element per `family`. The list is ordered by table 4.41
(inferred, for stable output) and is omitted when the entry has no verdict
(2.2).

| Key | Type | Meaning | Absent when |
|---|---|---|---|
| `family` | `s` | Token from table 4.41 | Never |
| `code` | `s` | Token from the family's code table (4.7, 4.8, 4.47; defined in 7.2) | Never |
| `severity` | `s` | `info`, `notice` or `warning` (table 4.42) | Never |
| `culprit` | `s` | `none`, `host`, `cable`, `device`, `hub`, `charger`, `sink`, `battery`, `adapter`, `monitor` or `unknown` (table 4.43) | Never |
| `summary` | `s` | One line of advisory English prose | Never (may be empty only when the daemon has no text for a new code) |
| `detail` | `s` | Second line of advisory English prose | Nothing more to say |
| `facts` | `a{sv}` | The typed numbers and tokens behind the verdict (keys below) | Never (an empty dict when the code needs no fact) |
| `since_generation` | `u` | The `Generation` in which this `code` and `severity` began; a change of `summary`, `detail` or `facts` alone does not move it (inferred). Verdicts present at daemon start carry `1`. | Never |

Severity rule: `warning` is the only severity that deserves a notification.
`notice` deserves a visible but quiet treatment (a badge, a colored row),
`info` none. Devices5 `is_warning` true maps to `warning`; Devices5
`is_warning` false maps to `info` or `notice` per code (7.2). On the data side
only `data_rate` `degraded` (below the vendor's own functional floor) is a
`warning`, which keeps the false-positive rule of
`DBUS-BOS-CONSUMER-SPEC.md` section 6 for every data family (inferred).

`summary` and `detail` are advisory English. Clients may compose their own
text from `code` and `facts` and are expected to when they localize. Devices6
text states the finding and leaves remedies to the client (D-08): it says
"Linked at 480 Mbps behind a USB 2.0 hub", not "move it to a faster port".
Devices5 keeps its existing prose, including remedies, unchanged apart from
the Phase 1 bug-fix wording (FIX-10, FIX-11). Both fields may quote
device-supplied strings and are untrusted plain text (section 3, T-02-01).

`facts` follows section 3: typed numbers with unit suffixes, flags as `b`,
enum values as tokens from section 4, and absence means unknown (a fact the
daemon could not read is left out, never sent as `0`). Facts keys are flat
(no section prefix) and keep one meaning across every family that uses them
(inferred). They duplicate section keys on purpose, so a `VerdictChanged`
payload is self-contained. Defined facts keys:

| Facts key | Type | Meaning | Families |
|---|---|---|---|
| `charger_max_mw` | `u` | Highest source PDO the charger advertises, mW | `charging` |
| `cable_max_mw` | `u` | Cable e-marker power rating, mW (FIX-02 cap) | `charging` |
| `contract_mw` | `u` | Power the active PDO allows, mW | `charging` |
| `contract_ma` | `u` | Current the active PDO allows, mA | `charging` |
| `requested_mw` | `u` | The sink's requested operating power, mW (never measured, CHG-04) | `charging` |
| `requested_ma` | `u` | The sink's requested operating current, mA | `charging` |
| `battery_status` | `s` | Token from table 4.26 | `charging` |
| `capacity_pct` | `u` | Battery capacity, percent | `charging` |
| `charge_end_threshold_pct` | `u` | Numeric charge end threshold, percent | `charging` |
| `charge_start_threshold_pct` | `u` | Numeric charge start threshold, percent; only when it bounds the `charge_paused` band (above 0 and below the end threshold) | `charging` |
| `charge_type` | `s` | Token from table 4.28 | `charging` |
| `charge_behaviour` | `s` | Token from table 4.27 | `charging` |
| `charger_rated_mw` | `u` | The charger's rating from the CHG-05 rating table, mW | `charging` |
| `partner_vendor_id` | `u` | Charger ID Header VID | `charging` |
| `partner_product_id` | `u` | Charger Product VDO PID (FIX-06) | `charging` |
| `negotiated_mbps` | `u` | Negotiated USB link speed of this device, Mbps | `data_rate` |
| `capable_mbps` | `u` | BOS maximum, Mbps | `data_rate` |
| `functional_floor_mbps` | `u` | The vendor's declared floor for full function, Mbps | `data_rate` |
| `limiting_hub_id` | `s` | Entry `id` of the hub that limits the link (FIX-11) | `data_rate`, `data_link`, `network` |
| `companion_missing` | `b` | Only the USB 2 half of a SuperSpeed-capable path enumerated (FIX-11) | `data_rate`, `data_link` |
| `bandwidth_sensitive` | `b` | `false` when every interface of the device has class audio (0x01) or HID (0x03), so the rate below capability costs it no function; `true` when any other interface class is present (for example video, mass storage, CDC / network); absent when the interface classes cannot be determined. Only on `below_capability` and `degraded` | `data_rate` |
| `active_mbps` | `u` | Active aggregate rate on the port (USB `speed` as is; Thunderbolt lane speed times lanes, LINK-02) | `data_link` |
| `host_max_mbps` | `u` | Host ceiling, Mbps | `data_link` |
| `cable_max_mbps` | `u` | Cable ceiling, Mbps | `data_link`, `cable_trust` |
| `device_max_mbps` | `u` | Device ceiling (BOS maximum, 480 for a USB 2.0-only device, or Thunderbolt generation), Mbps | `data_link` |
| `hub_max_mbps` | `u` | Ceiling of the slowest hub on the path, Mbps | `data_link` |
| `lanes` | `u` | Lanes in use (Thunderbolt) | `data_link` |
| `notes_count` | `u` | Trust flags at severity `note` | `cable_trust` |
| `warnings_count` | `u` | Trust flags at severity `warning` | `cable_trust` |
| `proven_speed_mbps` | `u` | Rate the cable was seen carrying, Mbps (LINK-05) | `cable_trust` |
| `proven_power_mw` | `u` | Contract power the cable was seen carrying, mW (LINK-05) | `cable_trust` |
| `net_speed_mbps` | `u` | Ethernet link speed, Mbps | `network` |
| `usb_speed_mbps` | `u` | USB link speed of the adapter, Mbps | `network` |
| `adapter_max_mbps` | `u` | Adapter's best supported link mode, Mbps (NET-02) | `network` |
| `advertised_max_mbps` | `u` | Adapter's best advertised link mode, Mbps (NET-02) | `network` |
| `max_width_px`, `max_height_px` | `u` | Monitor top mode, pixels | `display` |
| `max_refresh_hz` | `d` | Monitor top mode refresh, Hz | `display` |
| `live_width_px`, `live_height_px` | `u` | Live mode, pixels | `display` |
| `live_refresh_hz` | `d` | Live mode refresh, Hz | `display` |
| `dp_lanes` | `u` | DisplayPort lanes on the Type-C port (LINK-09) | `display` |
| `over_current_count` | `u` | Over-current events since connect | `fault` |
| `reenumeration_count` | `u` | Re-enumerations while the Type-C partner stayed attached | `fault` |
| `budget_ma` | `u` | Current a bus-powered hub can offer, mA | `hub_power` |
| `committed_ma` | `u` | Sum of the children's declared `bMaxPower`, mA | `hub_power` |

A new facts key is an additive revision like any other key (section 3 rule
9); clients ignore facts keys they do not know.

### 7.2 Families and codes

Per D-09. The codes of `charging`, `data_rate`, `data_link` and `network`
carry over the existing vocabulary in lower_snake_case; Phases 4-8 add codes,
never new shapes. Severities, culprits and facts for codes D-08 and D-09 do
not pin are inferred. A code row whose Devices5 equivalent is "none" has no
Devices5 counterpart. In every family, Devices5 `is_warning` true maps to
severity `warning`.

`data_rate` and `data_link` answer different questions. `data_rate` is per
USB device: the device's own BOS capability against the speed it negotiated,
judged against the vendor's functional floor; it lives on `usb_device` and
`hub` entries and has no notion of a port or cable. `data_link` is per port:
the minimum of the host, cable, hub and device ceilings against the active
rate on that port (LINK-02), naming the party that limits it; it lives on the
entry directly attached to the port (the first USB device or hub below the
root hub, or the first Thunderbolt router), whose `link` section carries the
rate it judges, and the `typec_port` entry reaches it through
`topology.usb_device_id` (inferred). A device can be `data_rate`
`at_capability` while its port's `data_link` is `host_limit`.

#### `charging`

On `typec_port` entries. Replaces Devices5 `charging_diag`; present whenever
Devices5 `charging_diag.present` was true, plus the battery codes from Phase 4.

| Code | Severity | Culprit | Facts | Populated by | Devices5 equivalent |
|---|---|---|---|---|---|
| `no_charger` | `info` | `none` | none | Not produced at 2e0eb1d (`evaluate` returns no diagnostic without source PDOs); reserved by D-09 | `NoCharger` (never emitted) |
| `charger_limit` | `notice` | `charger` | `charger_max_mw` | Not produced at 2e0eb1d; reserved by D-09 for Phase 4 | `ChargerLimit` (never emitted) |
| `cable_limit` | `warning` | `cable` | `cable_max_mw`, `charger_max_mw` | Phase 3 (MODEL-02) | `CableLimit`, `is_warning` true |
| `cable_no_emarker` | `warning` | `cable` | `contract_ma`, `requested_ma` | Phase 3 (MODEL-02) | `CableNoEMarker`, `is_warning` true |
| `device_limit` | `notice` | `device` | `contract_mw`, `charger_max_mw` | Phase 3 (MODEL-02) | `DeviceLimit`, `is_warning` false |
| `sink_limit` | `info` | `sink` | `requested_mw`, `contract_mw` | Phase 3 (MODEL-02) | `SinkLimit`, `is_warning` false |
| `fine` | `info` | `none` | `contract_mw` | Phase 3 (MODEL-02) | `Fine`, `is_warning` false |
| `battery_full` | `info` | `battery` | `battery_status`, `capacity_pct` | Phase 4 (CHG-02) | none (Devices5 said `Fine`, `DeviceLimit` or `SinkLimit`) |
| `charge_limit_reached` | `info` | `battery` | `capacity_pct`, `charge_end_threshold_pct` | Phase 4 (CHG-02) | none (Devices5 said `DeviceLimit` or `SinkLimit` with the "often a battery charge limit" hedge) |
| `charge_paused` | `info` | `battery` | `capacity_pct`, `charge_start_threshold_pct` (when known and below the end threshold), `charge_end_threshold_pct` | Phase 9 (F2; hedged "charging usually resumes a few points lower" without a start threshold) | none (Devices5 unchanged) |
| `firmware_charge_limit` | `info` | `battery` | `charge_type`, `capacity_pct` | Phase 4 (CHG-02; hedged: "battery-saver limit set by firmware") | none |
| `charging_on_hold` | `notice` | `battery` | `charge_behaviour` | Phase 4 (CHG-02) | none |
| `not_charging` | `info` | `battery` | `battery_status`, `capacity_pct` | Phase 4 (CHG-02; hedged) | none |
| `on_battery_with_charger` | `warning` | `unknown` | `battery_status`, `charger_max_mw`, `requested_mw` | Phase 4 (CHG-02; daemon and `--watch` only after the 5 s hold of CHG-03) | none |
| `charger_held_back` | `notice` | `cable` | `charger_max_mw`, `charger_rated_mw`, `partner_vendor_id`, `partner_product_id` | Phase 4 (CHG-05; hedged "cable may be limiting charging") | none |

A `typec_port` entry carries one `charging` verdict. When a battery code and a
Devices5-era code both apply, the `warning`-severity code wins, else the
battery code replaces `device_limit`, `sink_limit` and `fine`, since it
explains them (inferred; Phase 4 pins the order in its fixtures). A battery
`status` of `unknown` produces no battery code (CHG-02).

#### `data_rate`

On `usb_device` and `hub` entries. Replaces Devices5 `usb_link_verdict` and
`usb_link_degraded`. Devices5 `Unknown` publishes no verdict.

| Code | Severity | Culprit | Facts | Populated by | Devices5 equivalent |
|---|---|---|---|---|---|
| `at_capability` | `info` | `none` | `negotiated_mbps`, `capable_mbps` | Phase 3 (MODEL-02) | `AtCapability`, `is_warning` false |
| `below_capability` | `info` | `hub` with `limiting_hub_id` when a hub on the path runs at 480 Mbps or less (FIX-11); `unknown` with `companion_missing` when only the USB 2 companion of a SuperSpeed path enumerated (FIX-11: the missing SuperSpeed link, cable or host port); else `unknown` | `negotiated_mbps`, `capable_mbps`, `functional_floor_mbps`, `limiting_hub_id`, `companion_missing`, `bandwidth_sensitive` | Phase 3 (MODEL-02, FIX-11) | `BelowCapability`, `is_warning` false |
| `degraded` | `warning` | as `below_capability` | `negotiated_mbps`, `capable_mbps`, `functional_floor_mbps`, `limiting_hub_id`, `companion_missing`, `bandwidth_sensitive` | Phase 3 (MODEL-02, FIX-11) | `Degraded`, `is_warning` true (and `usb_link_degraded`) |

#### `data_link`

Per port (placement above). The decision rules are LINK-02 (which ceilings,
USB `speed` as is, lanes multiplied only for Thunderbolt) and LINK-03 (drop
limits far below the achieved rate, tie-break device then host then cable,
multi-hop Thunderbolt compares against the end device, a ratio within
0.9..1.111 counts as the same tier). Phase 5 implements them; this table fixes
only the wire.

| Code | Severity | Culprit | Facts | Populated by | Devices5 equivalent |
|---|---|---|---|---|---|
| `cable_limit` | `notice` | `cable` | `active_mbps`, `cable_max_mbps`, `host_max_mbps`, `device_max_mbps` | Phase 5 (LINK-02, LINK-03) | `cable.data_speed_limit` property (no verdict) |
| `host_limit` | `info` | `host` | `active_mbps`, `host_max_mbps`, `device_max_mbps` | Phase 5 (LINK-02, LINK-03) | none |
| `device_limit` | `info` | `device` | `active_mbps`, `device_max_mbps`, `host_max_mbps` | Phase 5 (LINK-02, LINK-03) | none |
| `hub_limit` | `notice` | `hub` | `active_mbps`, `hub_max_mbps`, `limiting_hub_id` | Phase 5 (LINK-03; FIX-11 attribution) | none |
| `degraded` | `notice` | `unknown` | `active_mbps`, `host_max_mbps`, `cable_max_mbps`, `device_max_mbps`, `companion_missing` | Phase 5 (LINK-03) | none |
| `unknown_cable` | `info` | `unknown` | `active_mbps`, `host_max_mbps`, `device_max_mbps` | Phase 5 (LINK-03: no e-marker read, the cable ceiling is unknown) | none |
| `cable_contradicts_active` | `notice` | `cable` | `active_mbps`, `cable_max_mbps` (both numbers, LINK-03) | Phase 5 (LINK-03) | none |
| `blocked_by_security` | `notice` | `host` | none | Phase 5 (LINK-03: Thunderbolt `authorized` is false) | none |
| `host_to_host` | `info` | `none` | `active_mbps`, `lanes` | Phase 5 (LINK-03: XDomain peer, no culprit; on `thunderbolt_peer` entries) | none |

#### `cable_trust`

On `typec_port` entries with a cable. Summarizes `trust.state` and
`trust.flags`; the codes mirror table 4.29. Graded per LINK-04; there is no
red tier (LINK-05), so no code except `epr_contradiction` reaches `warning`
(U-02: trust flags are claims about who made the cable, not a fault that
limits the user now, and D-08 keeps notifications for those; an EPR claim
contradicted by a 20 V maximum is a possible safety issue and warns). The proven state appears only when the
`data_link` verdict or the PD contract showed the cable meeting its rating
(LINK-05), and its text says negotiated, never delivered (CHG-04).

| Code | Severity | Culprit | Facts | Populated by | Devices5 equivalent |
|---|---|---|---|---|---|
| `proven` | `info` | `none` | `proven_speed_mbps` or `proven_power_mw`, `cable_max_mbps` | Phase 5 (LINK-05) | none |
| `clean` | `info` | `none` | `notes_count`, `warnings_count` (both `0`) | Phase 5 (LINK-04) | no `cable.trust.*` key |
| `noted` | `info` | `cable` | `notes_count` | Phase 5 (LINK-04; e.g. zero VID with a clean VDO, FIX-10 wording) | none |
| `warned` | `notice` | `cable` | `notes_count`, `warnings_count` | Phase 3 (existing flags); Phase 5 (LINK-04 decode warnings) | any `cable.trust.*` key |
| `epr_contradiction` | `warning` | `cable` | `cable_max_vbus_mv` (20000) | Phase 5 (LINK-04: trust flag `epr_with_20v_max`; takes precedence over `warned`) | none |
| `not_read` | `info` | `unknown` | none | Phase 5 (LINK-04: no VDOs read, so no flags) | none |

A `proven` cable keeps `proven` over `warned` (D-15: the rate really ran) but
never hides its flags: the verdict always carries `notes_count` and
`warnings_count` next to the proof facts, and while any flag has severity
`warning` it reads `notice` with culprit `cable` instead of `info` / `none`
(still below `warning`, U-02). The `proven_power_mw` proof reads the PD
contract (the selected source PDO), not the sink's requested current, and
never lifts a warned cable.

#### `network`

On `usb_device` entries with a `network` section.

| Code | Severity | Culprit | Facts | Populated by | Devices5 equivalent |
|---|---|---|---|---|---|
| `usb_link_limits` | `notice` | the entry's `data_rate` culprit when it is `hub` (with `limiting_hub_id`), else `unknown` | `net_speed_mbps`, `usb_speed_mbps`, `adapter_max_mbps` | Phase 6 (NET-01, sysfs alone) | none |
| `below_adapter_maximum` | `notice` | `unknown` (the text names cable, switch and router together, NET-02) | `net_speed_mbps`, `advertised_max_mbps`, `adapter_max_mbps` | Phase 6 (NET-02, `ethtool` feature) | none |

No `network` verdict when the interface is down, wireless, or not on USB
(ROADMAP Phase 6 SC1).

#### `display`

On `display` entries. Outcomes from DISP-03. The cable is never the culprit
unless proven (DISP-03), so no code here names `cable`.

| Code | Severity | Culprit | Facts | Populated by | Devices5 equivalent |
|---|---|---|---|---|---|
| `fine` | `info` | `none` | `live_width_px`, `live_height_px`, `live_refresh_hz` | Phase 7 (DISP-03) | none |
| `below_monitor_maximum` | `notice` | `unknown` | `max_width_px`, `max_height_px`, `max_refresh_hz`, `live_width_px`, `live_height_px`, `live_refresh_hz`, `dp_lanes` | Phase 7 (DISP-03) | none |
| `adapter_limit` | `notice` | `adapter` when the Type-C partner declares itself an Alternate Mode Adapter (ID Header), else `unknown` (a USB-C monitor may choose pin D itself) | as `below_monitor_maximum` | Phase 7 (DISP-03: DisplayPort on 2 lanes on a port the kernel's `typec_connector` link joins, never a heuristic join; the top mode needs more than 2 HBR3 lanes carry) | none |
| `unknown_mode` | `info` | `unknown` | `max_width_px`, `max_height_px`, `max_refresh_hz` when the top mode is known; `live_width_px`, `live_height_px`, `live_refresh_hz` when the live mode was read | Phase 7 (DISP-03: no `drm` feature, no access, or `--sysfs-root`; or no EDID, or an EDID without a usable mode) | none |

#### `fault`

On `usb_device`, `hub` and `typec_port` entries. Fault hints from LIVE-02,
raised only: once raised a `fault` verdict stays until the connection ends,
and it is never `cleared` (8.1). Wording is hedged as in ROADMAP Phase 8 SC3
("the connection was re-established during this session"), never "dropped N
times", and nothing is raised around suspend and resume.

| Code | Severity | Culprit | Facts | Populated by | Devices5 equivalent |
|---|---|---|---|---|---|
| `over_current` | `warning` | `unknown` | `over_current_count` | Phase 8 (LIVE-02: hub-port `over_current_count` increase or an `OVER_CURRENT_*` uevent) | none |
| `reenumerated` | `notice` | `unknown` | `reenumeration_count` | Phase 8 (LIVE-02: new device number at the same location while the Type-C partner stays attached) | none |

When both apply, `over_current` wins and the transition is an `updated`.

#### `hub_power`

On `hub` entries whose `power.source` is `bus`. Inferred under D-08 and
flagged for the user there: it moves the over-budget comparison usbee's
`hasLinkIssue` derives client-side into the daemon. The draw is declared
(`bMaxPower`), never measured, so over budget is a `notice`, not a `warning`
(inferred).

| Code | Severity | Culprit | Facts | Populated by | Devices5 equivalent |
|---|---|---|---|---|---|
| `within_budget` | `info` | `none` | `budget_ma`, `committed_ma` | Phase 3 (MODEL-02) | none (usbee compared `hub.power_committed_ma` with `hub.power_budget_ma`) |
| `over_budget` | `notice` | `hub` | `budget_ma`, `committed_ma` | Phase 3 (MODEL-02) | none (same client-side comparison) |

## 8. Signals

Per D-10: two signals replace the three Devices5 entry signals and the two
Devices5 verdict pairs. Both are bounded (threat T-02-04): `DevicesChanged`
fires at most once per group per settle window, `VerdictChanged` only on a
`code` or `severity` transition, and neither replays state on start (D-11).

### 8.1 VerdictChanged

`VerdictChanged(s id, s family, s change, a{sv} verdict)`, signature
`sssa{sv}`.

| Arg | Type | Meaning |
|---|---|---|
| `id` | `s` | The entry `id`, for every family. Charging stops using the port number; the Type-C port number is the entry's `typec.port_number` fact (D-10). |
| `family` | `s` | Token from table 4.41 |
| `change` | `s` | `raised`, `updated` or `cleared` (table 4.44) |
| `verdict` | `a{sv}` | The verdict envelope (7.1) |

It fires for any `code` or `severity` transition of any family:

- `raised`: the entry carries a verdict of this family that it did not carry
  in the previous snapshot. A verdict on a newly added entry is `raised` too,
  in the same refresh, after the `DevicesChanged` that adds the entry, so a
  client sees a new device that arrives with a warning (Devices5
  `CapabilityDegraded` and `DataRateDegraded` also fired for arrivals) and
  keeps one notification path (inferred). This includes `info` verdicts;
  clients filter on `severity`.
- `updated`: the family's verdict was present before and after and its
  `code` or `severity` changed. A change of `summary`, `detail` or `facts`
  alone does not fire (power figures move on every 500 ms poll); a client that
  wants current facts calls `GetDevice`.
- `cleared`: the family's verdict disappeared from an entry that still
  exists. `verdict` holds the last verdict before it cleared, so a client can
  say what cleared without a store lookup (inferred, rather than an empty
  dict).

An entry that disappears takes its verdicts with it: its `DevicesChanged`
`removed` (or `reconnected`) event is the only signal, and no `cleared` fires
for it (inferred; Devices5 `DataRateRestored` does not fire for removed ids
either). `fault` verdicts are only raised (and `updated` when `over_current`
supersedes `reenumerated`); they disappear with the entry, or, on a
`typec_port` entry, when the partner detaches, without a `cleared` (D-10).

A client notifies on `raised` or `updated` whose `verdict` has severity
`warning`, keyed on (`id`, `family`) for muting (consumer spec, plan 02-04).

### 8.2 DevicesChanged

`DevicesChanged(u generation, s kind, s root_id, a(ss) members, a{sv} detail)`,
signature `ussa(ss)a{sv}`.

| Arg | Type | Meaning |
|---|---|---|
| `generation` | `u` | The `Generation` after the refresh that produced this event |
| `kind` | `s` | `added`, `removed`, `changed` or `reconnected` (table 4.45) |
| `root_id` | `s` | The group root: the entry the group folds under, the nearest changed ancestor (LIVE-01), e.g. the dock's hub. For `removed`, an id from the previous snapshot. |
| `members` | `a(ss)` | `(id, headline)` for every entry in the group, root first, then in snapshot order (inferred). For `removed` the headline comes from the previous snapshot, so a removal needs no lookup. |
| `detail` | `a{sv}` | Keys below; clients ignore keys they do not know |

`detail` keys:

| Key | Type | Meaning | Absent when |
|---|---|---|---|
| `notable` | `b` | Whether the event is worth surfacing to the user. `false` for a group whose root is hardwired (`topology.connect_type` `hardwired`), for suspend and resume re-enumeration (`reason` `resume`), and for every `changed` and every `reconnected` event (`src/dbus/emit.rs`): a `changed` event's user-visible part arrives as `VerdictChanged` (inferred for `changed`), and a `reconnected` event's is the absence of a removed/added pair. | Never |
| `previous_ids` | `as` | For `reconnected`: the id each member had before, parallel to `members` (same length, same order); equal to the member's id when the location kept its id, different when, for example, a Thunderbolt dock's own xHCI came back on a new bus number (inferred) | `kind` is not `reconnected` |
| `reason` | `s` | Token from table 4.46: `hotplug`, `state_change`, `resume`, `refresh` | Never |

One event per dock or group per settle window (LIVE-01: the debounce grows
from 500 ms to about 1.5 s). Entries that changed in one window fold under
their nearest changed ancestor; a removal and an addition at the same
location with the same name in one window pair into one `reconnected` event
instead of a `removed` and an `added`. Unrelated groups in the same window
produce separate events.

Known limitation (Phase 9): pairing keys exist only for USB and Type-C
entries. `tb:` and `drm:` ids already name their location, so a Thunderbolt
domain or DRM card that comes back renumbered (and an MST connector renamed
from `DP-5` to `DP-7`) reads as `removed` plus `added`. USB dock pairing is
unaffected, because `tb:` and `drm:` entries are never parents of USB
entries.

`changed` uses the Devices5 fingerprint idea (curated state that is static
for a connection or a transition worth a re-snapshot; raw power magnitudes
excluded, `DBUS-TRIM-CONSUMER-SPEC.md` section 5), applied to the Devices6
sections, but without verdict codes: a verdict-only change is a
`VerdictChanged`, not also a `changed` (inferred; Devices5's own fingerprint,
which includes `usb_link_verdict`, stays as it is).

No replay (D-11): the daemon never replays existing devices or verdicts on
start. The initial enumeration sets `Generation` to `1` and emits nothing (the
Devices5 daemon already skips signals on `RefreshReason::Initial`); the
baseline is `ListDevices`. A client holds the generation of the snapshot it
last fetched and calls `ListDevices` again whenever a `DevicesChanged`
carries a `generation` greater than that, then holds that `generation`. The
daemon applies a refresh to its snapshot before emitting, so a `ListDevices`
issued after the signal returns that generation or a newer one. An event
whose `generation` is not greater than the held one is already covered and
ignored. `Generation` is also readable as a property (2.3), and a daemon
restart (`NameOwnerChanged`) means refetch.

Emission order within one refresh (inferred): first `Generation` increments
(2.3: only on a refresh that emits at least one of the two signals), then all
`DevicesChanged` events (`removed`, then `reconnected`, then `added`, then
`changed`), then all `VerdictChanged` events in snapshot order. A client
therefore learns about an entry before any verdict on it, and an id-keyed
store frees removed ids before an addition reuses them. A refresh with only
verdict transitions increments `Generation` and emits only `VerdictChanged`;
each verdict's `since_generation` carries the new value.

Phase 3 skeleton, before Phase 8 adds grouping: one `DevicesChanged` per
changed id with `root_id` equal to that id and `members` holding that one
`(id, headline)` pair, kinds `added`, `removed` and `changed` only, same
signature. `detail` carries `notable` (from `topology.connect_type`) and
`reason` (`hotplug`, `state_change` or `refresh`). Phase 8 adds the settle
window, folding, `reconnected` with `previous_ids`, and `reason` `resume`.
Clients written against the skeleton keep working: a group is a list of
members either way.

### 8.3 Replaced Devices5 members

Every one of these members keeps working unchanged on Devices5, which is
served next to Devices6 (D-12, section 10). The table is what replaces each
on Devices6. MODEL-02 asks for one generic snapshot-diff channel: Phase 3
generalizes `SnapshotDiff` with one per-(`id`, `family`) verdict transition
list, from which both Devices6 `VerdictChanged` and the Devices5
`newly_degraded`, `resolved`, `newly_rate_degraded` and `rate_restored`
lists are derived (inferred).

| Devices5 member | Devices6 replacement | Mapping | SnapshotDiff source |
|---|---|---|---|
| `DeviceAdded` | `DevicesChanged` `kind` `added` | One Devices5 `(ss)` per id becomes one event per group; the same `(id, headline)` pair sits in `members` | `added` (headline from the current snapshot) |
| `DeviceRemoved` | `DevicesChanged` `kind` `removed` | One Devices5 `s` per id becomes one event per group; `members` adds the headline | `removed` (headline from the previous snapshot) |
| `DeviceChanged` | `DevicesChanged` `kind` `changed` | Same fingerprint idea minus verdict codes (8.2); grouped under the nearest changed ancestor | `changed` (`state_fingerprint`) |
| `CapabilityDegraded` | `VerdictChanged` `family` `charging`, `change` `raised` or `updated`, severity `warning` | Keyed on the `typec:` id instead of the port number; `verdict` carries `summary`, `detail` and the typed facts that the Devices5 `(iss)` lacked | `newly_degraded` (port numbers) |
| `CapabilityRestored` | `VerdictChanged` `family` `charging`, `change` `updated` (away from `warning`) or `cleared` | Keyed on the `typec:` id; the new verdict says what it is now | `resolved` (port numbers) |
| `DataRateDegraded` | `VerdictChanged` `family` `data_rate`, `change` `raised` or `updated`, severity `warning` | Same key (`id`); `summary` and `detail` move into `verdict` | `newly_rate_degraded` |
| `DataRateRestored` | `VerdictChanged` `family` `data_rate`, `change` `updated` or `cleared` | Same key (`id`) | `rate_restored` |
| `ListPorts` | none (method dropped, D-06) | `ListDevices` filtered on `category` `typec_port`, reading `typec.port_number` | none (method) |
| `Diagnose` | none (method dropped, D-06) | `GetDevice` on the `typec:` id, reading `verdicts.charging` | none (method) |

## 9. Semantic-change ledger

Per D-13 and WIRE-05: every key whose meaning or value domain changes in
0.13.0, with the old and new meaning, how each interface carries it, and the
one-line CHANGELOG text Phase 9 writes under the 0.13.0 heading. The Devices5
carriers were found by reading `src/` at 2e0eb1d and the Phase 1 plans
(01-04, 01-05, 01-06), not assumed. The first eleven rows are the bug fixes
(FIX-01 to FIX-11), which reach both interfaces; the rows after them are
Devices6-only renames, type, unit, sentinel and token changes from section 6,
which leave Devices5 unchanged.

Devices5 carriers named below: a positional `ListDevices` field, a
`properties` key, a signal payload, or a `SnapshotJson` field (JSON paths
relative to one serialized `DeviceSummary`).

| Change | Requirement | Old meaning | New meaning | Devices5 carries it | Devices6 carries it | CHANGELOG entry |
|---|---|---|---|---|---|---|
| Cable max-VBUS encodings | FIX-01 | Cable VDO bits 10..9 encodings 1 and 2 read as 30 V and 40 V; the PD 2.0 layout (directionality bits) read as a PD 3.x field, so a PD 2.0 cable could claim 50 V | Encodings 1 and 2 are deprecated and read as 20 V, only 3 is 50 V; the decoder follows the cable's PD revision, and with an unknown revision and bits 8..7 set max VBUS is unknown | `properties` `cable_max_power` (`"60W"` style, VBUS times current); `charging_diag` (a `CableLimit` can appear or vanish, and its `detail` names the watts); `CapabilityDegraded` and `CapabilityRestored` timing; `SnapshotJson` `cable.max_watts` and the new `cable.max_vbus_volts` (`null` when unknown) | `cable.max_vbus_mv` (absent when unknown), `cable.max_power_mw`, `verdicts.charging` | **Cable VDO max VBUS follows the PD revision.** Encodings 1 and 2 are deprecated and read as 20 V, only encoding 3 is 50 V, and a PD 2.0 cable no longer reads as 50 V; `cable_max_power` and the charging diagnostic change accordingly. |
| 240 W cap and EPR rule | FIX-02 | A 5 A, 50 V cable was rated 250 W | Delivery is capped at 48 V: 240 W only when the cable's EPR-capable bit is set, otherwise 100 W (inferred D-09 of Phase 1, awaiting the user) | `properties` `cable_max_power` (`"250W"` becomes `"240W"` or `"100W"`); `charging_diag` `CableLimit` and its `detail`; `CapabilityDegraded` payload; `SnapshotJson` `cable.max_watts` and the new `cable.epr_capable` | `cable.max_power_mw` (240000 or 100000), `cable.epr_capable`, `verdicts.charging` `cable_limit` facts `cable_max_mw` | **Cable power tops out at 240 W, and only for EPR-capable cables.** A 5 A cable without the EPR bit is rated 100 W (was 250 W for any 50 V, 5 A cable); a charger advertising more than 100 W on such a cable now gets a cable-limit diagnostic. |
| VBUS-through-cable and the reserved-bits mask | FIX-03 | VBUS-through-cable (bit 4) was read for every cable; the reserved-bits trust flag fired on bit 3 for active cables too and on PD 2.0 layouts | VBUS-through-cable is read only for active cables and the PD 2.0 layout; the reserved-bits mask follows the cable type (bit 3 is the SOP'' controller field on active cables) and applies only to PD 3.x | `properties` `cable.trust.reserved_bits` (present on fewer cables); `SnapshotJson` `cable.trust.reserved_bits_set`. VBUS-through-cable is on no Devices5 field. | `trust.flags` element `code` `reserved_bits` (feeds `trust.state` and `verdicts.cable_trust`) | **The reserved-bits cable flag no longer fires on active cables or PD 2.0 cables.** `cable.trust.reserved_bits` now means reserved PD 3.x bits on a passive cable. |
| Reserved speed and current values | FIX-04 | Cable speed encodings 5-7 read as USB 2.0, current encoding 3 as USB Default (0.9 A), silently | They read `Reserved`, raise a decode warning, contribute 0 W (power unknown) and never take part in a speed comparison | `properties` `cable_speed` (`"USB 2.0"` becomes the reserved label), `cable_max_current` (`"USB Default"` becomes the reserved label), `cable_max_power` (absent with a reserved current), `cable.data_speed_limit` (never names a reserved speed), new `cable.decode_warning`; `SnapshotJson` `cable.speed`, `cable.current_rating` (`Reserved` variants) and `cable.decode_warnings` | `cable.speed` and `cable.current` token `reserved`; `cable.speed_mbps`, `cable.max_current_ma` and `cable.max_power_mw` absent; `trust.flags` `reserved_speed`, `reserved_current` of `kind` `decode` | **Reserved cable speed and current values are shown as reserved, with a warning.** They used to read as USB 2.0 and USB Default; the new `cable.decode_warning` property names them. |
| DFP product types and USB4 speed labels | FIX-05 | ID Header DFP product type 2 read as Peripheral and 3 as undefined; USB4 cable labels read `USB4 Gen 3 (20/40 Gbps)` and `USB4 Gen 4 (40/80 Gbps)` | DFP type 2 is Host and 3 is Power Brick; a partner with an undefined UFP type is named by its DFP type; the labels read `USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)` and `USB4 Gen 4 (80 Gbps, Thunderbolt 5 class)` | Positional `subtitle` of `TypeCPort` entries (e.g. `Apple — Power Brick`, `Apple — USB Host`); `properties` `cable_speed` and `cable.data_speed_limit` (USB4 labels). `SnapshotJson` carries only the raw VDOs and enum names, which do not change. | `typec.partner_dfp_type` tokens `host`, `power_brick`; `cable.speed` tokens `usb4_gen3`, `usb4_gen4` (independent of labels); core `subtitle` | **USB-C hosts and power bricks are named correctly.** DFP product type 2 is a host and 3 a power brick (was mis-read as peripheral and unknown); USB4 cable speeds read "40 Gbps, Thunderbolt 4 class" and "80 Gbps, Thunderbolt 5 class". |
| Type-C product ID | FIX-06 | `TypeCIdentity.product_id` held bits 15:0 of the Product VDO, the bcdDevice | It holds bits 31:16, the USB product ID; bcdDevice stays in the raw VDO | Not in the positional `product_id`: `from_typec_port` leaves it `0` on every `TypeCPort` entry (2e0eb1d, unchanged by plan 01-05), and USB entries already carry `idProduct`. It reaches Devices5 only through `SnapshotJson` `typec_port.partner.identity.product_id` and `typec_port.cable.identity.product_id`. | `identity.product_id` on `typec_port` entries (partner PID, absent when unknown instead of `0`), `cable.product_id` | **Type-C partner and cable product IDs are the real PID.** `SnapshotJson` `identity.product_id` of Type-C partners and cables was the bcdDevice (Product VDO bits 15:0); it is now bits 31:16. |
| Active/passive cable classification | FIX-07 | The decoded VDO could downgrade a cable the kernel reports as active; any SOP' identity was decoded as a cable VDO | A kernel-active cable is never shown as passive; a passive-claiming PD 3.x VDO with bit 3 set counts as active; the cable VDO is decoded only when the ID Header says cable; a VCONN-powered device is decoded as one | `properties` `cable_type`, and through the cable kind `cable_max_power` and `cable.trust.reserved_bits`; new `cable.vpd` (no `cable_speed`, `cable_max_current` or `cable_max_power` for a VPD); `SnapshotJson` `cable.is_active`, `cable.is_passive`, new `cable.classification`, `cable.vpd` | `cable.type`, `cable.vpd`, and the cable keys that depend on the kind | **Active cables are never shown as passive.** The kernel's active flag wins, a VCONN-powered device on the cable path is shown as such (`cable.vpd`), and only a cable ID Header triggers a cable VDO decode. |
| Active-only transport flags | FIX-08 | `transport.dp_altmode` and `transport.tb` were `"true"` when the partner advertised the altmode, entered or not | They are `"true"` only when the altmode is active; the advertised fact moves to `transport.dp_advertised` and `transport.tb_advertised` (Phase 1 names, 01-CONTEXT D-14) | `properties` `transport.dp_altmode`, `transport.tb`, new `transport.dp_advertised`, `transport.tb_advertised`; `DeviceChanged` now fires when an altmode is entered or left (the fingerprint covers `transport.*`) | `typec.dp_active`, `typec.tb_active`, `typec.dp_advertised`, `typec.tb_advertised` (all `b`, known `false` published) | **`transport.dp_altmode` and `transport.tb` mean active, not advertised.** The advertised facts moved to the new `transport.dp_advertised` and `transport.tb_advertised` keys; `DeviceChanged` fires when DisplayPort or Thunderbolt mode is entered or left. |
| Text-output escaping | FIX-09 | The CLI printed device-supplied strings raw, including C0/C1 controls and bidi overrides | The CLI text output escapes them | No wire change: the daemon publishes strings raw on Devices5, and `SnapshotJson` and `--json` stay as they are; escaping is a terminal concern | No wire change (2.1: clients treat strings as untrusted plain text) | **The text output escapes control and bidi characters in device strings.** JSON and D-Bus values are unchanged. |
| Zero-VID wording | FIX-10 | The CLI labeled a zero e-marker VID "likely counterfeit" | A hedged note ("vendor ID is zero; the e-marker may be unprogrammed") | No wire change: the wording is the CLI label of `cable.trust.zero_vid` (`src/output.rs`); the Devices5 key and its `"true"` value are unchanged | `trust.flags` `zero_vid` at severity `note` when the VDO is otherwise clean (LINK-04), with hedged `verdicts.cable_trust` text | **A zero cable vendor ID is no longer called likely counterfeit.** The CLI shows a hedged note; the D-Bus flag is unchanged. |
| Hub-limited advice | FIX-11 | A device behind a hub at 480 Mbps or less was told to use a faster port or cable | The limit is attributed to the hub; when only the USB 2 companion of a dock enumerated, the advice points at the missing SuperSpeed link, cable or host port, not the hub | `DataRateDegraded` `detail` argument; `SnapshotJson` `data_rate.summary` and `data_rate.detail` (the `BelowCapability` text, which has no Devices5 property). `usb_link_verdict` and `usb_link_degraded` keep their values: the attribution changes, not the verdict (inferred). | `verdicts.data_rate` `culprit` `hub` with facts `limiting_hub_id`, or `unknown` with `companion_missing` | **Devices behind a slow hub are told the hub limits them.** The data-rate advice no longer says "use a faster port or cable" when a USB 2.0 hub is the bottleneck, and names the missing SuperSpeed link when only a dock's USB 2 half enumerated. |
| Entry shape | WIRE-01 (D-02) | Positional `DeviceEntry` `(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)` | `(ssssssa{sv})`: six core strings plus typed sections | unchanged on Devices5 | `ListDevices() -> a(ssssssa{sv})`, `GetDevice` | **New `org.usbeehive.Devices6` interface** with a frozen six-string core and extensible typed sections, served next to Devices5 on the same object path. |
| `category`, `status` tokens | WIRE-01 (D-05) | Rust `Debug` names (`UsbDevice`, `TypeCPort`, `Hub`; `Empty`, `Connected`, `Charging`, `Sourcing`) | lower_snake_case tokens (`usb_device`, `typec_port`, `hub`; `empty`, ...) plus new categories `thunderbolt_device`, `thunderbolt_peer`, `display` | unchanged on Devices5 | core `category`, `status` (tables 4.1, 4.2) | Devices6: every enum value is an explicit lower_snake_case token (`UsbDevice` is `usb_device`), never a Rust variant name. |
| `device_class` | WIRE-01 (D-05) | `Debug` name; `Unknown` on Type-C ports | Token (table 4.3); absent on Type-C ports | unchanged on Devices5 | `identity.device_class` | Devices6: `identity.device_class` is a token and is absent on Type-C ports instead of `Unknown`. |
| Empty-string sentinels | WIRE-01 (D-04) | `device_subclass`, `vendor`, `product`, `primary_driver`, `usb_version` sent `""` when unknown | The key is absent; `primary_driver` is renamed `identity.driver` | unchanged on Devices5 | `identity.device_subclass`, `identity.vendor`, `identity.product`, `identity.driver`, `link.usb_version` | Devices6: unknown text facts are absent, never `""`; `primary_driver` is `identity.driver`. |
| `vendor_id`, `product_id` | WIRE-01 (D-04) | `q`, `0` when unknown | `u`, absent when unknown | unchanged on Devices5 | `identity.vendor_id`, `identity.product_id` | Devices6: vendor and product IDs are `u` and absent when unknown, never `0`. |
| `port_number` | WIRE-01 (D-04) | `i`, `-1` on non-Type-C entries | `u`, absent when not a Type-C port | unchanged on Devices5 | `typec.port_number` | Devices6: the Type-C port number is `typec.port_number` (`u`), absent instead of `-1`. |
| `link_speed_mbps` | WIRE-01 (D-04) | `0` when unknown | absent when unknown | unchanged on Devices5 | `link.speed_mbps` | Devices6: `link.speed_mbps` is absent when unknown instead of `0`. |
| `power_in_mw` rename | WIRE-01 (D-13) | `power_in_mw`, the sink's requested operating power (UCSI RDO), `0` when not sinking; its name suggested a measured inflow | `power.requested_mw`, absent when not sinking | unchanged on Devices5 | `power.requested_mw` | Devices6: `power_in_mw` is `power.requested_mw`, named for what it is (the sink's request, never measured), and absent instead of `0`. |
| `power_out_mw` rename | WIRE-01 (D-13) | `power_out_mw`, `0` when not sourcing | `power.sourcing_mw`, absent when not sourcing or unreported | unchanged on Devices5 | `power.sourcing_mw` | Devices6: `power_out_mw` is `power.sourcing_mw`, absent instead of `0`. |
| `contract_mw` sentinel | WIRE-01 (D-04) | `0` when no active PDO | absent | unchanged on Devices5 | `power.contract_mw` | Devices6: `power.contract_mw` is absent when no active PDO is known. |
| `power_role` tokens | WIRE-01 (D-05) | `Source`, `Sink`, `DualRole`, `Unknown` on every entry | `source`, `sink`, `dual_role`; absent on non-Type-C entries | unchanged on Devices5 | `power.role` (table 4.5) | Devices6: `power.role` uses tokens (`DualRole` is `dual_role`) and exists only on Type-C ports. |
| Charging diagnostic | WIRE-01 (D-08) | `charging_diag (bsssb)`: `present`, `Debug` `bottleneck` (`CableNoEMarker`), prose with remedies, `is_warning` | `verdicts.charging` envelope: `code` token (`cable_no_emarker`), `severity`, `culprit`, typed `facts`, remedies left to the client | unchanged on Devices5 | `verdicts.charging` (7.2) | Devices6: the charging diagnostic is a `charging` verdict with a code, severity, culprit and typed facts; `is_warning` becomes severity `warning`. |
| PDO list | WIRE-01 (D-02, D-05) | `pdo_list a(usuuuub)` with `kind` labels (`PPS`), `max_voltage_mv` `0` for fixed supplies, `is_active`; `active_pdo_index i` (`-1` when none) | `power.pdos` `aa{sv}` with `kind` tokens (`pps`), `max_voltage_mv` absent for fixed supplies, `active`; `active_pdo_index` dropped | unchanged on Devices5 | `power.pdos` | Devices6: PDOs are an `aa{sv}` list with tokenized kinds and an `active` flag; `active_pdo_index` is gone. |
| Data-rate verdict | WIRE-01 (D-08, D-05) | `properties` `usb_link_verdict` `AtCapability`, `BelowCapability`, `Degraded`, plus the `usb_link_degraded` `"true"` flag | `verdicts.data_rate` with `code` `at_capability`, `below_capability`, `degraded` and severity `warning` for `degraded`; `usb_link_degraded` dropped | unchanged on Devices5 | `verdicts.data_rate` (7.2) | Devices6: the data-rate verdict is a `data_rate` verdict (`AtCapability` is `at_capability`); `usb_link_degraded` is replaced by severity `warning`. |
| Flag strings | WIRE-01 (D-04) | `usb_bos_suppressed`, `transport.dp_altmode`, `transport.tb`, `transport.usb4`, `transport.dp_advertised`, `transport.tb_advertised`, `cable.vpd` were `"true"` strings present only when true | `b` values, `false` published when known | unchanged on Devices5 | `link.bos_suppressed`, `typec.dp_active`, `typec.tb_active`, `typec.usb4_active`, `typec.dp_advertised`, `typec.tb_advertised`, `cable.vpd` | Devices6: flags are booleans and a known `false` is published, so false and unknown differ. |
| USB 2/3 transport flags | WIRE-01 | `transport.usb2`, `transport.usb3` flags derived from the speed | dropped | unchanged on Devices5 | derive from `link.speed_mbps` | Devices6: `transport.usb2` and `transport.usb3` are gone; read `link.speed_mbps`. |
| Stringified integers | WIRE-01 (D-04) | `usb_max_power_ma`, `usb_capable_rx_lanes`, `usb_capable_tx_lanes`, `usb_capable_speed_mbps`, `usb_functional_floor_mbps`, `hub.ports_total`, `hub.ports_used`, `hub.power_budget_ma`, `hub.power_committed_ma` were decimal strings | `u` values; `usb_max_power_ma` renamed `power.declared_max_ma` | unchanged on Devices5 | `power.declared_max_ma`, `link.capable_rx_lanes`, `link.capable_tx_lanes`, `link.capable_speed_mbps`, `link.functional_floor_mbps`, `topology.hub_ports_total`, `topology.hub_ports_used`, `topology.hub_power_budget_ma`, `topology.hub_power_committed_ma` | Devices6: numbers are numbers; `usb_max_power_ma` is `power.declared_max_ma` (declared, never measured). |
| Capability labels | WIRE-01 (D-05) | `usb_capable_speed` display label (`"SuperSpeed 5 Gbps"`); `usb_capable_gen` label (`"Gen 2x1"`) | `usb_capable_speed` dropped (clients format `link.capable_speed_mbps`); `link.capable_gen` token (`gen2x1`) | unchanged on Devices5 | `link.capable_gen` (table 4.22) | Devices6: the capability generation is a token (`Gen 2x1` is `gen2x1`) and the speed label is gone. |
| Comma-joined lists | WIRE-01 (D-04) | `drivers` (only with two or more drivers), `kernel.quirks` (uppercase names), `usb_altmode_svids` (hex), `usb_altmode_failure` were comma-joined strings | `identity.drivers` `as` (always when bound), `kernel.quirks` `as` of lowercase tokens, `typec.billboard_altmodes` `aa{sv}`, `typec.billboard_failures` `as` | unchanged on Devices5 | `identity.drivers`, `kernel.quirks` (table 4.24), `typec.billboard_altmodes`, `typec.billboard_failures` (table 4.20) | Devices6: lists are lists (`as` or `aa{sv}`), never comma-joined strings; quirk names are lowercase tokens. |
| Billboard state | WIRE-01 (D-05) | `usb_altmode_state` label (`NotAttempted`) | token (`not_attempted`) | unchanged on Devices5 | `typec.billboard_state` (table 4.19) | Devices6: the Billboard alt-mode state is a token. |
| Moved keys | WIRE-01 (D-03) | Flat keys `serial`, `mount`, `product_db`, `usb_bos_container_id`, `port.id`, `port.peer_id`, `power.source`, `usb_device`, `pd_revision`, `data_role` | Same values inside sections: `identity.serial`, `identity.mount`, `identity.product_db`, `identity.container_id`, `topology.port_id`, `topology.peer_port_id`, `power.source`, `topology.usb_device_id`, `typec.pd_revision`, `typec.data_role` | unchanged on Devices5 | the listed section keys | Devices6: every former flat property lives in a named section (`port.id` is `topology.port_id`). |
| Kernel-string tokens | WIRE-01 (D-05) | `port.peer_state` (`not attached`), `port.connect_type` (`not used`), `power_mode` (`1.5A`), `plug_orientation` | `topology.peer_port_state` (`not_attached`), `topology.connect_type` (`not_used`), `typec.power_op_mode` (`typec_1_5a`), `typec.orientation` | unchanged on Devices5 | tables 4.12, 4.13, 4.17, 4.18 | Devices6: kernel strings with spaces or leading digits become tokens (`not attached` is `not_attached`, `1.5A` is `typec_1_5a`). |
| PD contract prose | WIRE-01 (D-04) | `pd_contract` `"9.0V @ 2.00A"` | `power.contract_mv` and `power.requested_ma` | unchanged on Devices5 | `power.contract_mv`, `power.requested_ma` | Devices6: the PD contract is two numbers (mV, mA), not a prose string. |
| Cable speed and current labels | WIRE-01 (D-05) | `cable_speed` label (`"USB 3.2 Gen 2 (10 Gbps)"`), `cable_max_current` label (`"3A"`) | tokens `cable.speed` (`usb3_2_gen2`), `cable.current` (`three_amp`) plus `cable.speed_mbps`, `cable.max_current_ma` | unchanged on Devices5 | tables 4.10, 4.11 | Devices6: cable speed and current are tokens plus numbers (`3A` is `three_amp` and 3000 mA). |
| Watt strings | WIRE-01 (D-04) | `cable_max_power` and `charger_max` were strings like `"65W"` | `u` milliwatts | unchanged on Devices5 | `cable.max_power_mw`, `power.charger_max_mw` | Devices6: power ratings are milliwatts (`"65W"` is `65000`). |
| Cable type and vendor | WIRE-01 (D-05, LINK-06) | `cable_type`; `cable_vendor` also named e-marker chip makers | `cable.type` token; chip-maker VIDs move to `cable.emarker_chip_vendor` | unchanged on Devices5 | `cable.type`, `cable.vendor`, `cable.emarker_chip_vendor` | Devices6: an e-marker chip maker is `cable.emarker_chip_vendor`, not the cable vendor. |
| Cable trust flags | WIRE-01 (LINK-04) | `cable.trust.zero_vid`, `cable.trust.vid_unknown`, `cable.trust.reserved_bits`, `cable.decode_warning` were flat flags and prose | `trust.flags` elements with `code`, `severity` (`note` or `warning`) and `kind`, graded into `trust.state` | unchanged on Devices5 | `trust.flags`, `trust.state`, `verdicts.cable_trust` | Devices6: cable trust is a graded `trust` section with note and warning flags and a `cable_trust` verdict. |
| Dropped derived keys | WIRE-01 | `cable.data_speed_limit` (cable speed label), `cable.no_emarker` (`"true"`) | Replaced by `verdicts.data_link` `cable_limit` with both rates, and by `verdicts.charging` `cable_no_emarker` plus `cable.emarker_read` | unchanged on Devices5 | `verdicts.data_link`, `verdicts.charging`, `cable.emarker_read` | Devices6: `cable.data_speed_limit` and `cable.no_emarker` are replaced by verdicts. |
| Charging signals keyed on the id | WIRE-01 (D-10) | `CapabilityDegraded (iss)` and `CapabilityRestored i` carried the Type-C port number | `VerdictChanged` carries the entry `id` (`typec:port0`) for every family | unchanged on Devices5 | `VerdictChanged` `id` | Devices6: verdict signals are keyed on the entry id for every family, including charging. |
| Signal set | WIRE-01 (D-10, LIVE-01) | Seven signals: three per-device entry signals, two verdict pairs | `DevicesChanged` (grouped, with `reconnected`) and `VerdictChanged` | unchanged on Devices5 (per-device signals kept) | `DevicesChanged`, `VerdictChanged` (section 8) | **Devices6 signals: `DevicesChanged` and `VerdictChanged`.** One grouped event per dock per settle window, with `reconnected` pairing, and one verdict signal for every family. |
| Methods | WIRE-01 (D-06) | `ListPorts`, `Diagnose`; `Refresh` returned the entry count | `ListPorts` and `Diagnose` dropped; `Refresh` returns the `Generation`; new `GetDevice`, `SchemaVersion`, `Generation`, `Features` | unchanged on Devices5 | 2.3 | Devices6: `ListPorts` and `Diagnose` are gone, `Refresh` returns the generation, and `GetDevice`, `SchemaVersion`, `Generation` and `Features` are new. |
| Debounce | LIVE-01 | Hot-plug refresh debounce 500 ms | About 1.5 s settle window | Both interfaces: Devices5 signals arrive up to about 1 s later than before | `DevicesChanged` grouping window | **The daemon settles hot-plug events for about 1.5 s (was 500 ms)** before it refreshes, on both interfaces. |

## 10. Serving decision

Per D-12: `usbeehived` 0.13.0 serves `org.usbeehive.Devices5` and
`org.usbeehive.Devices6` side by side on the one object path
`/org/usbeehive/Devices` under the unchanged bus name `org.usbeehive.Devices`,
for at least one release (0.13.0). Both interfaces are fed from one
`DeviceManager` snapshot and one refresh, so they never disagree about what is
attached, and both carry the corrected values of section 9 (PID, 240 W, DFP
Host, active-only transport flags, hub-aware advice, and the rest). The
`Generation` counter belongs to the one snapshot; Devices5 does not expose it.

Devices5 signatures that stay byte-identical, copied from the `src/dbus.rs`
module docs:

| Member | Kind | Signature |
|---|---|---|
| `ListDevices` | method | `() -> a(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)` |
| `ListPorts` | method | `() -> ai` |
| `Diagnose` | method | `(i) -> (bsssb)` |
| `SnapshotJson` | method | `() -> s` |
| `Refresh` | method | `() -> u` (still the entry count on Devices5) |
| `Version` | property | `s` |
| `DeviceCount` | property | `u` |
| `DeviceAdded` | signal | `(ss)` |
| `DeviceRemoved` | signal | `s` |
| `DeviceChanged` | signal | `s` |
| `CapabilityDegraded` | signal | `(iss)` |
| `CapabilityRestored` | signal | `i` |
| `DataRateDegraded` | signal | `(sss)` |
| `DataRateRestored` | signal | `s` |

What Devices5 gets in 0.13.0:

- **Value changes only from the bug fixes.** The FIX rows of section 9 change
  values on Devices5; nothing else does.
- **No new keys beyond those.** Phase 3 projects the Devices5 `properties`
  bag through an allowlist of exactly the keys in section 6.2 (the 50 keys of
  2e0eb1d plus the four Phase 1 adds: `transport.dp_advertised`,
  `transport.tb_advertised`, `cable.decode_warning`, `cable.vpd`), so keys
  added by Phases 3-9 never reach Devices5 (mechanism inferred). The
  allowlist is a constant next to the Devices5 conversion, with a unit test
  that fails when a key outside it reaches `DeviceEntry`.
- **Per-device signals stay.** Devices5 keeps `DeviceAdded`,
  `DeviceRemoved` and `DeviceChanged` per id, and its two verdict pairs, while
  Devices6 groups (ROADMAP Phase 8 SC1). The Devices5 signals are derived from
  the same generic diff as Devices6 (8.3).
- **Timing shifts.** LIVE-01 lengthens the debounce from 500 ms to about
  1.5 s for the one refresh loop, so the signals of both interfaces arrive
  that much later after a hot-plug. This is the only Devices5 behavior change
  that is not a value fix; section 9 records it.

Test freeze point: `tests/dbus_interface.rs` and the `src/dbus.rs` unit tests
as they stand after Phase 1 merges. Phase 1 updates assertions only where a
bug-fix value really changes (01-CONTEXT; plan 01-04 leaves
`tests/dbus_interface.rs` untouched). From Phase 3 on these tests stay frozen
and pass unedited (ROADMAP Phase 3 SC4); Devices6 gets its own test file.

Deprecation: the Devices5 interface element carries the annotation
`org.freedesktop.DBus.Deprecated` set to `true` in introspection (section 11
shows it). Phase 3 confirms that zbus can emit an interface-level
annotation. If it cannot, Phase 3 records the alternative it uses, in this
order of preference (inferred): a hand-written introspection override for
the Devices5 element, else the deprecation stated in the `src/dbus.rs` module
docs, the README and the CHANGELOG only.

Removal: not before usbeehive 0.14.0, and only after usbee has shipped its
Devices6 release; the user decides the date. Removing Devices5 is the one-way
step D-12 names (it breaks installed usbee), so it needs the user's go-ahead
even then.

Clients during the transition:

- **Old usbee** keeps working against 0.13.0. It reads `Version` on Devices5,
  which succeeds, so its generation probe (which only triggers when `Version`
  is unreadable) never fires, and it keeps using Devices5 with the corrected
  values.
- **New usbee** switches to Devices6 outright, raises its minimum daemon to
  0.13.0, and needs no dual-interface code (consumer spec, plan 02-04).

## 11. Proposed introspection XML

Per D-01, D-06 and D-10. This is the full Devices6 node in the layout of
usbee's `dbus-iface.xml` (same DOCTYPE, two-space indentation, `arg` attribute
order `type`, `direction`, `name`). It is the single source for usbee's
Devices6 copy: usbee keeps its own subset copy, and the consumer spec (plan
02-04, section 9.4) derives it from this block.

```xml
<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
  <interface name="org.usbeehive.Devices6">
    <method name="ListDevices">
      <arg type="a(ssssssa{sv})" direction="out" name="entries"/>
    </method>
    <method name="GetDevice">
      <arg type="s" direction="in" name="id"/>
      <arg type="(ssssssa{sv})" direction="out" name="entry"/>
    </method>
    <method name="Refresh">
      <arg type="u" direction="out" name="generation"/>
    </method>
    <method name="SnapshotJson">
      <arg type="s" direction="out" name="json"/>
    </method>
    <property name="Version" type="s" access="read">
      <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="const"/>
    </property>
    <property name="DeviceCount" type="u" access="read">
      <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="false"/>
    </property>
    <property name="SchemaVersion" type="u" access="read">
      <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="const"/>
    </property>
    <property name="Generation" type="u" access="read">
      <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="false"/>
    </property>
    <property name="Features" type="as" access="read">
      <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="const"/>
    </property>
    <signal name="VerdictChanged">
      <arg type="s" name="id"/>
      <arg type="s" name="family"/>
      <arg type="s" name="change"/>
      <arg type="a{sv}" name="verdict"/>
    </signal>
    <signal name="DevicesChanged">
      <arg type="u" name="generation"/>
      <arg type="s" name="kind"/>
      <arg type="s" name="root_id"/>
      <arg type="a(ss)" name="members"/>
      <arg type="a{sv}" name="detail"/>
    </signal>
  </interface>
</node>
```

PropertiesChanged policy (inferred): the D-Bus default for a property without
an annotation is that it emits `org.freedesktop.DBus.Properties.PropertiesChanged`
on every change, which a client would then have to subscribe to. The
annotations state the real behavior instead. `Version`, `SchemaVersion` and
`Features` are `const`: they are fixed for the daemon's lifetime (a new value
means a new daemon, which a client sees as `NameOwnerChanged`). `Generation`
and `DeviceCount` are `false`: they change with every refresh that matters,
and `DevicesChanged` already carries the generation, after which a client
refetches and reads both; a second signal per refresh would only add traffic
(threat T-02-04). Devices5 declares no annotations and emits no
PropertiesChanged today; that stays.

`GetDevice` on an unknown id fails with `org.usbeehive.Error.NoSuchDevice`
(2.3); introspection XML has no element for errors, so the name lives here.

The Devices5 interface element as 0.13.0 introspects it, with every member
element left out of this excerpt because each one is unchanged (section 10
lists their signatures; usbee's existing `dbus-iface.xml` keeps them):

```xml
<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
  <interface name="org.usbeehive.Devices5">
    <annotation name="org.freedesktop.DBus.Deprecated" value="true"/>
    <!-- every Devices5 member is unchanged (section 10) -->
  </interface>
</node>
```

The annotation is the only introspection difference on Devices5 (D-12).
Whether zbus emits it is Phase 3 research (section 10 names the fallback).
usbee's existing Devices5 copy needs no edit: the annotation does not change
any signature it byte-compares.

## 12. Worked example

GVariant text as `gdbus call` and `gdbus monitor` print it (single-quoted
strings and keys, variants in angle brackets, `uint32` before unsigned values
inside variants), broken across lines and indented here for reading; the real
output is one line. Values come from the reference captures in
`DBUS-BOS-CONSUMER-SPEC.md` 7.1 and `DBUS-TRIM-CONSUMER-SPEC.md` 8.3 where
those pin them; the charger, its cable and the subtitles are illustrative
(the reference machine has no Type-C hardware).

### (a) Type-C port charging from a 100 W charger through a 3 A cable

```
$ gdbus call --session --dest org.usbeehive.Devices \
    --object-path /org/usbeehive/Devices \
    --method org.usbeehive.Devices6.GetDevice 'typec:port0'
(('typec:port0', 'typec_port', 'charging', 'USB-C Port 0',
  'Anker — Power Brick', 'plug',
  {'identity': <{'vendor': <'Anker'>,
                 'vendor_id': <uint32 10522>,
                 'product_id': <uint32 4097>,
                 'vendor_source': <'builtin_table'>}>,
   'power': <{'role': <'sink'>,
              'requested_mw': <uint32 60000>,
              'requested_ma': <uint32 3000>,
              'contract_mw': <uint32 100000>,
              'contract_mv': <uint32 20000>,
              'charger_max_mw': <uint32 100000>,
              'pdos': <[{'index': <uint32 1>, 'kind': <'fixed'>,
                         'voltage_mv': <uint32 5000>, 'current_ma': <uint32 3000>,
                         'power_mw': <uint32 15000>, 'active': <false>},
                        {'index': <uint32 2>, 'kind': <'fixed'>,
                         'voltage_mv': <uint32 9000>, 'current_ma': <uint32 3000>,
                         'power_mw': <uint32 27000>, 'active': <false>},
                        {'index': <uint32 3>, 'kind': <'fixed'>,
                         'voltage_mv': <uint32 15000>, 'current_ma': <uint32 3000>,
                         'power_mw': <uint32 45000>, 'active': <false>},
                        {'index': <uint32 4>, 'kind': <'fixed'>,
                         'voltage_mv': <uint32 20000>, 'current_ma': <uint32 5000>,
                         'power_mw': <uint32 100000>, 'active': <true>}]>}>,
   'typec': <{'port_number': <uint32 0>,
              'data_role': <'device'>,
              'power_role': <'sink'>,
              'port_type': <'dual_role'>,
              'power_op_mode': <'usb_power_delivery'>,
              'orientation': <'normal'>,
              'pd_revision': <'3.0'>,
              'dp_active': <false>, 'dp_advertised': <false>,
              'tb_active': <false>, 'tb_advertised': <false>,
              'usb4_active': <false>,
              'partner_dfp_type': <'power_brick'>}>,
   'cable': <{'speed': <'usb2_0'>,
              'speed_mbps': <uint32 480>,
              'current': <'three_amp'>,
              'max_current_ma': <uint32 3000>,
              'max_vbus_mv': <uint32 20000>,
              'max_power_mw': <uint32 60000>,
              'epr_capable': <false>,
              'type': <'passive'>,
              'vpd': <false>,
              'vendor': <'Anker'>,
              'vendor_id': <uint32 10522>,
              'product_id': <uint32 8195>,
              'vendor_source': <'builtin_table'>,
              'emarker_read': <true>}>,
   'trust': <{'state': <'clean'>, 'flags': <@aa{sv} []>}>,
   'sources': <{'cable.max_power_mw': <'emarker_claim'>,
                'power.charger_max_mw': <'charger_claim'>,
                'power.requested_mw': <'negotiated'>}>,
   'verdicts': <[{'family': <'charging'>,
                  'code': <'cable_limit'>,
                  'severity': <'warning'>,
                  'culprit': <'cable'>,
                  'summary': <'Cable is limiting charging speed'>,
                  'detail': <'Cable rated for 60 W, charger can deliver 100 W'>,
                  'facts': <{'cable_max_mw': <uint32 60000>,
                             'charger_max_mw': <uint32 100000>}>,
                  'since_generation': <uint32 16>}]>}),)
```

Annotations:

- The core is six strings; everything else is in sections. `identity`
  carries the charger's ID Header VID and its Product VDO PID (FIX-06), which
  Devices5 sent as `0`; `typec.partner_dfp_type` is `power_brick` (FIX-05) and
  `typec.partner_ufp_type` is absent because the charger's UFP type is
  undefined.
- `power.contract_mw` is what the active PDO allows (20 V at 5 A);
  `power.requested_mw` is what the sink asked for, held to 3 A by the cable.
  No figure is a measurement (CHG-04).
- The cable's 3 A rating at 20 V gives `cable.max_power_mw` 60000; the
  `charging` verdict names the cable with both numbers in `facts`, and its
  `detail` states the finding without a remedy (D-08). Devices5 shows the same
  diagnostic as `charging_diag` `(true, 'CableLimit', ..., true)`.
- `trust.flags` is an empty list: the VDOs were read and nothing was flagged
  (absent would mean not read). Phase 5 adds the `cable_trust` verdict
  (`clean`) and Phase 4 the `battery` section on a laptop; neither is shown.
- Flags known to be `false` are published (`dp_active`, `epr_capable`,
  `vpd`), per section 3 rule 5.
- `topology` is omitted: a charger enumerates no USB device, so
  `topology.usb_device_id` is absent and the section would be empty (2.2).

### (b) RTL8153 adapter behind the USB 2.0 hub

```
$ gdbus call --session --dest org.usbeehive.Devices \
    --object-path /org/usbeehive/Devices \
    --method org.usbeehive.Devices6.GetDevice 'usb:5-2.1.1'
(('usb:5-2.1.1', 'usb_device', 'connected', 'USB 10/100/1000 LAN',
  'Realtek · Network', 'network-wired',
  {'identity': <{'device_class': <'network_wired'>,
                 'vendor': <'Realtek'>,
                 'product': <'USB 10/100/1000 LAN'>,
                 'vendor_id': <uint32 3034>,
                 'product_id': <uint32 33107>,
                 'vendor_source': <'descriptor'>,
                 'driver': <'r8152'>,
                 'drivers': <['r8152']>,
                 'mount': <'removable'>,
                 'product_db': <'RTL8153 Gigabit Ethernet Adapter'>}>,
   'link': <{'speed_mbps': <uint32 480>,
             'usb_version': <'2.1'>,
             'capable_speed_mbps': <uint32 5000>,
             'functional_floor_mbps': <uint32 480>,
             'bos_suppressed': <false>}>,
   'topology': <{'parent_id': <'usb:5-2.1'>,
                 'hub_depth_raw': <uint32 2>,
                 'hub_depth_external': <uint32 2>,
                 'port_id': <'5-2.1-port1'>}>,
   'power': <{'source': <'bus'>,
              'declared_max_ma': <uint32 350>}>,
   'kernel': <{'quirks': <['no_lpm']>}>,
   'verdicts': <[{'family': <'data_rate'>,
                  'code': <'below_capability'>,
                  'severity': <'info'>,
                  'culprit': <'hub'>,
                  'summary': <'Linked at 480 Mbps behind a USB 2.0 hub'>,
                  'detail': <'The device advertises 5 Gbps'>,
                  'facts': <{'negotiated_mbps': <uint32 480>,
                             'capable_mbps': <uint32 5000>,
                             'functional_floor_mbps': <uint32 480>,
                             'limiting_hub_id': <'usb:5-2.1'>}>,
                  'since_generation': <uint32 1>}]>}),)
```

Annotations:

- Same device as `DBUS-BOS-CONSUMER-SPEC.md` 7.1 and
  `DBUS-TRIM-CONSUMER-SPEC.md` 8.3. Devices5 sends `usb_link_verdict`
  `BelowCapability` and the strings `"5000"`, `"480"`, `"350"` and `"NO_LPM"`;
  Devices6 sends numbers and tokens.
- `topology.parent_id` names the hub it hangs off, so no id-string parsing is
  needed; both hub depths are 2 (`usb:5-2.1` and `usb:5-2`, root hub
  excluded, and neither is built into this desktop). There is no
  `topology.peer_port_id`: the device sits on a hub-internal port.
- After FIX-11 the `data_rate` culprit is `hub`, with the hub's id in
  `facts`, instead of Devices5's "could go faster elsewhere" prose. This
  assumes `usb:5-2.1` is a USB 2.0 hub with no SuperSpeed twin; if Phase 3's
  fixture shows that the only limit is `usb:5-2`'s SuperSpeed half never
  training (its `topology.peer_port_state` is `not_attached`), the culprit is
  `unknown` with `companion_missing` `true` instead (7.2, FIX-11).
- Severity stays `info`: the vendor's floor is 480 Mbps, so nothing is wrong
  (the false-positive rule). Phase 6 adds a `network` section and possibly a
  `network` verdict (`usb_link_limits`) to this same entry.
- `since_generation` is `1`: the verdict was already there when the daemon
  started, and no signal announced it (D-11).

### (c) Signals

```
$ gdbus monitor --session --dest org.usbeehive.Devices
/org/usbeehive/Devices: org.usbeehive.Devices6.VerdictChanged
  ('typec:port0', 'charging', 'raised',
   {'family': <'charging'>,
    'code': <'cable_limit'>,
    'severity': <'warning'>,
    'culprit': <'cable'>,
    'summary': <'Cable is limiting charging speed'>,
    'detail': <'Cable rated for 60 W, charger can deliver 100 W'>,
    'facts': <{'cable_max_mw': <uint32 60000>,
               'charger_max_mw': <uint32 100000>}>,
    'since_generation': <uint32 16>})
/org/usbeehive/Devices: org.usbeehive.Devices6.DevicesChanged
  (uint32 17, 'reconnected', 'usb:5-2.1.1',
   [('usb:5-2.1.1', 'USB 10/100/1000 LAN')],
   {'notable': <false>,
    'previous_ids': <['usb:5-2.1.1']>,
    'reason': <'hotplug'>})
```

Annotations:

- `VerdictChanged` fired in generation 16 when the charger in (a) was plugged
  in: the `typec:port0` entry already existed (Type-C ports are always
  entries), so its `charging` verdict is `raised`, keyed on the id, not on
  port number 0. Devices5 fired `CapabilityDegraded (0, 'Cable is limiting
  charging speed', ...)` in the same refresh. A client notifies because the
  severity is `warning`.
- `DevicesChanged` in generation 17: the RTL8153 from (b) was unplugged and
  plugged back into the same hub port within the settle window, so Phase 8
  pairs the removal and the addition into one `reconnected` event instead of
  a `removed` and an `added`. `previous_ids` is parallel to `members`; here
  the id is the same because the location kept its name. A Thunderbolt dock
  whose own xHCI comes back on a new bus number is the case where they differ.
  Devices5 fired `DeviceRemoved('usb:5-2.1.1')` then
  `DeviceAdded('usb:5-2.1.1', 'USB 10/100/1000 LAN')`.
  `reconnected`, like `changed`, is never notable (8.2): the user-visible
  part is the absence of a removed/added pair.
- A client holding generation 16 sees 17, which is greater, and calls
  `ListDevices` (D-11). No `VerdictChanged` follows for the adapter: its
  `data_rate` verdict is unchanged across the reconnect (inferred: a
  `reconnected` entry is compared with its previous self, like a `changed`
  one).

## 13. Hand-off to later phases

What each later phase implements from this spec. Each phase adds keys, tokens
and codes only; a change to anything in sections 2, 3, 7.1 or 8 is a spec
change and goes back to this document first.

### Phase 3: model refactor and Devices6 skeleton

- Serve `org.usbeehive.Devices6` next to Devices5 on `/org/usbeehive/Devices`
  (section 10), with the core (2.1), `ListDevices`, `GetDevice`, `Refresh`
  returning the `Generation`, `SnapshotJson`, and the properties `Version`,
  `DeviceCount`, `SchemaVersion` (`1`), `Generation` and `Features` (2.3),
  matching the XML of section 11.
- The sections that carry today's facts: `identity`, `link`, `topology`,
  `power`, `typec`, `cable`, `trust` (existing flags as `trust.flags`),
  `kernel`, with every enum as an explicit `match` to the tokens of section 4.
- The verdict envelope (7.1) with the `charging`, `data_rate` and `hub_power`
  families (7.2), and the FIX-11 hub culprit.
- `topology.hub_depth_raw` and `topology.hub_depth_external` (MODEL-06),
  `topology.parent_id`, `topology.typec_port_id`.
- `VerdictChanged` (8.1) and `DevicesChanged` without grouping (8.2: one event
  per id, kinds `added`, `removed`, `changed`), from one generic diff that
  also feeds the unchanged Devices5 signals (8.3).
- The Devices5 `properties` allowlist (section 6.2 keys) and the
  `org.freedesktop.DBus.Deprecated` annotation on Devices5 (section 10).
- Research items: whether zbus can emit an interface-level annotation (else
  the fallback of section 10); the hub-depth derivation, in particular how to
  tell hubs built into the host from external ones (D-14); resolving
  `topology.via` for a Thunderbolt dock's own xHCI and for display joins.
- Keep `tests/dbus_interface.rs` and the `src/dbus.rs` unit tests frozen.

### Phase 4: battery-aware charging

- The `battery` section on `typec_port` entries (section 5 `battery.*` keys,
  tables 4.26-4.28).
- The battery charging codes `battery_full`, `charge_limit_reached`,
  `firmware_charge_limit`, `charging_on_hold`, `not_charging`,
  `on_battery_with_charger` (CHG-02, with the CHG-03 hold) and the hold-back
  hint `charger_held_back` (CHG-05), with the precedence rule of 7.2.
- `battery` and `verdict:charging` already in `Features`; add the battery
  facts keys of 7.1.

### Phase 5: Thunderbolt link, data-link verdict and cable trust

- `thunderbolt_device` and `thunderbolt_peer` entries with `tb:` ids, the
  Thunderbolt `link` keys (`link.rx_lanes`, `link.tx_lanes`,
  `link.rx_lane_speed_mbps`, `link.tx_lane_speed_mbps`, `link.tb_generation`,
  `link.tb_class`, `link.xdomain`), `topology.tb_route`, `topology.tb_depth`,
  and `topology.via` from Type-C ports to routers (LINK-01).
- The `data_link` family with all nine codes and its facts (LINK-02,
  LINK-03), plus `link.host_max_mbps`, `link.cable_max_mbps`,
  `link.authorized`.
- The `trust` section graded (`trust.state`, flags with severity and kind,
  decode warnings) and the `cable_trust` family, including `proven` after the
  data-link verdict exists (LINK-04, LINK-05); `cable.epr_capable`,
  `cable.plug_type`, `cable.latency_max_ns`.
- E-marker silicon (`cable.emarker_chip_vendor`, LINK-06), the vendor source
  (`identity.vendor_source`, `cable.vendor_source`, LINK-07), the XID
  (`identity.xid`) and the cable fingerprints (`cable.fingerprint_name`,
  LINK-08).

### Phase 6: network adapters

- The `network` section on USB NIC entries (NET-01) and
  `network.adapter_max_mbps` behind the `ethtool` feature (NET-02).
- The `network` family: `usb_link_limits`, `below_adapter_maximum`.

### Phase 7: display and DisplayPort lanes

- `typec.dp_lanes` and `typec.dp_pin_assignment` (LINK-09).
- `display` entries with `drm:` ids, the `display` section (DISP-01,
  DISP-02) and `topology.via` to the Type-C port for DP alt mode.
- The `display` family: `fine`, `below_monitor_maximum`, `adapter_limit`,
  `unknown_mode` (DISP-03).

### Phase 8: live events

- Grouping in `DevicesChanged`: fold under the nearest changed ancestor, one
  event per group per settle window, the debounce at about 1.5 s on both
  interfaces (LIVE-01, section 10).
- `reconnected` with `previous_ids`; `notable` and `reason` `resume` for
  suspend and resume (8.2).
- The `fault` family (`over_current`, `reenumerated`) and
  `kernel.over_current_count`, `kernel.reenumeration_count`, raised only and
  hedged (LIVE-02).
- Devices5 keeps its per-device signals (ROADMAP Phase 8 SC1).

### Phase 9: output polish and release

- The `sources` section populated for every labeled fact (OUT-01, table
  4.21).
- The CHANGELOG 0.13.0 section written from the CHANGELOG entry column of
  section 9, plus the Devices6 interface and both new signals (WIRE-05).
- The battery start threshold `battery.charge_start_threshold_pct` and the
  `charging` code `charge_paused` (F2, table 4.8 and 7.2).
- `SchemaVersion` is `1` at release; any key that slips to a 0.13.x point
  release takes the next value (section 3 rule 9).
