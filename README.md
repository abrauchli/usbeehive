# usbeehive 🐝

> **What can this USB cable actually do?**

A command-line tool, and a Rust library, that tell you in plain English
what each USB device plugged into your Linux machine can actually do.

**usbeehive is a Linux port of [WhatCable](https://github.com/darrylmorley/whatcable),
a macOS menu-bar app by [Darryl Morley](https://github.com/darrylmorley).**
This port covers all USB devices, not just USB-C, while preserving the
rich USB-C Power Delivery diagnostics from the original.

The Rust rewrite is forked from
[Zetaphor/whatcable-linux](https://github.com/Zetaphor/whatcable-linux)
(originally C++ / CMake).

> **Renamed from `whatcable`.** This project was previously published on
> crates.io as [`whatcable`](https://crates.io/crates/whatcable) — at the
> original author's request, it has been renamed to `usbeehive` as of
> 0.5.0. The old crate is retired (its final release is a redirect to
> here). Use `cargo install usbeehive` going forward.

## What it shows

### All USB devices
- **Identity**: vendor, product name, serial number
- **Speed**: negotiated link speed (1.5 Mbps to 20 Gbps)
- **USB version**: 1.1, 2.0, 3.0, 3.1, 3.2
- **Power draw**: how much power the device is consuming
- **Device type**: HID, Audio, Mass Storage, Hub, etc.
- **Driver**: which kernel driver is handling the device
- **Topology**: hub hierarchy showing what's plugged into what
- **USB Ethernet adapters**: link speed, duplex, carrier, interface state and error counters next to the USB device, with a `usb_link_limits` finding when the USB link is slower than the Ethernet link

### USB-C ports (additional detail)
- **Port roles**: data role (host/device), power role (source/sink)
- **Cable e-marker info**: cable speed capability, current rating (3A/5A), active vs passive, cable vendor
- **Charger PDO list**: every voltage / current profile the charger advertises, with the active profile highlighted
- **Charging diagnostics**: identifies bottlenecks — cable limiting speed, charger undersized, etc.
- **Battery-aware charging**: reads the laptop battery, so a small draw is explained (charge limit reached, battery full, charging on hold, running on battery with a charger connected) instead of blamed on the charger
- **Negotiated operating point** (UCSI): `voltage_now × current_now`, the sink's request rather than a metered flow, exposed as `negotiatedPowerMW` in JSON output and via `TypeCPowerSupply::negotiated_power_mw()` in the library.
- **Partner identity**: decoded from PD Discover Identity VDOs, including
  the USB-IF XID the partner or cable claims ("claimed XID": a claim, never
  verified)
- **DisplayPort lanes**: with DisplayPort alt mode entered, the pin
  assignment and its lane count (4 for pin C/E, 2 for pin D, which keeps
  USB 3 alongside)
- **Data link**: one line per port naming the active rate and what limits
  it (host, cable, hub, device, a degraded link, a cable that contradicts
  the active rate, a Thunderbolt link blocked by security or a host-to-host
  link)
- **Cable trust report**: a graded state (proven, clean, noted, warned,
  e-marker not read) with one line per note or warning, PD 3.x conformance
  checks of the Cable VDO, and "e-marker chip by X" when the VID is the
  e-marker silicon maker's rather than the cable brand's. "Proven" needs
  evidence: a link at the cable's rated speed or a negotiated contract at
  its rated power

### Displays
- **Monitor**: every connected external monitor (DP, HDMI, DVI, VGA) with
  its EDID name, manufacturer code and EDID version, and the connector it
  hangs off
- **Top mode**: the monitor's best native mode, parsed from its EDID
  (base block, CTA-861, DisplayID)
- **Live mode**: the mode the graphics stack drives right now, read over KMS
  when built with `--features drm` (no root needed)
- **USB-C**: for a DisplayPort alt-mode monitor, the Type-C port it is
  connected through and the DisplayPort lanes on that port
- **Display verdict**: whether the monitor runs at its top mode; it never
  blames the cable, since the link rate cannot be read without root

### Thunderbolt / USB4 links
- **Routers and XDomain peers**: each non-host Thunderbolt/USB4 router and
  each host-to-host peer is its own entry, with route, depth, lanes, lane
  speed and a "class" label (for example "USB4 40 Gbps (Thunderbolt 4
  class)")
- **Port join**: a router attached through a Type-C port shows under that
  port ("Thunderbolt route"), and the port's data link covers the
  Thunderbolt link

### Vendor names and cable fingerprints

Vendor names come from the device's own iManufacturer string, then the
system `usb.ids`, then a small built-in table. usbeehive looks for
`usb.ids` in this order and uses the first file that exists:

1. `$USBEEHIVE_USB_IDS` (when set, the only path tried)
2. each absolute `$XDG_DATA_DIRS` entry plus `usb/usb.ids` (default
   `/usr/local/share/:/usr/share/`)
3. `/usr/share/hwdata/usb.ids`
4. `/usr/share/misc/usb.ids`

The list view shows a `usb.ids` name after the VID:PID; Devices6 publishes
the name with `identity.vendor_source` / `cable.vendor_source`
(`descriptor`, `usb_ids`, `builtin_table`, `kernel`). Devices5 strings
never change.

**Cable fingerprints (optional).** usbeehive bundles no cable database and
no USB-IF data. If you have a list of known cables, save it as
`$USBEEHIVE_CABLE_FINGERPRINTS`, else
`$XDG_DATA_HOME/usbeehive/cable-fingerprints.json`, else
`~/.local/share/usbeehive/cable-fingerprints.json`. The file is a JSON list:

```json
[
  { "vid": 4660, "pid": 22136, "name": "Example Cable" },
  { "vid": "0x1234", "pid": "0x5679", "xid": 4096, "name": "Example Cable 2" }
]
```

`vid` and `pid` are the e-marker's ID Header VID and Product VDO PID,
`xid` (optional) its `cert_stat` XID, as numbers or `"0x"` hex strings;
`name` is at most 128 characters. Rows that do not fit are skipped and a
file over 4 MiB is ignored. `usbeehive` and `usbeehived` say so in one line
on stderr when the file cannot be used, or when
`$USBEEHIVE_CABLE_FINGERPRINTS` names a file that does not exist. A
matching cable shows "Cable matches fingerprint: NAME (by the e-marker's
own claims)" and Devices6 `cable.fingerprint_name`. A match is never a
trust signal: the VID, PID and XID are the cable's own claims.

## Install

### Requirements

Rust 1.89 or later ([rustup](https://rustup.rs)), a C compiler, `pkg-config`
and the `libudev` development headers:

```bash
# Ubuntu / Debian
sudo apt install gcc pkg-config libudev-dev

# Fedora
sudo dnf install gcc pkgconf-pkg-config systemd-devel

# Arch / Manjaro
sudo pacman -S --needed gcc pkgconf systemd-libs
```

The default `watch` feature (hotplug support for `--watch`) and the D-Bus
daemon need `libudev`. To build without it, at the cost of `--watch`:

```bash
cargo install usbeehive --no-default-features --features cli,sysfs
```

### From crates.io

```bash
cargo install usbeehive
```

To run the [usbee](https://github.com/abrauchli/usbee) GNOME Shell
extension, install with the D-Bus daemon enabled:

```bash
cargo install usbeehive --features dbus
```

`--features dbus` builds the `usbeehived` daemon as well; it needs the same
[packages](#requirements).

### Build from source

Install the [required packages](#requirements) first.

```bash
cargo build --release                                  # default (with --watch)
cargo build --release --no-default-features --features cli,sysfs    # no libudev
cargo build --release --features drm                   # also read monitors' live mode (KMS)
sudo install -Dm755 target/release/usbeehive /usr/local/bin/usbeehive
```

### Tests

```bash
cargo test                                # full suite (requires libudev-dev)
cargo test --no-default-features          # pure-decoder subset, no libudev
cargo test --no-default-features --features dbus   # D-Bus daemon and interface
cargo test --features drm                 # KMS live-mode read
scripts/dbus-smoke.sh                     # live daemon on a private bus (needs dbus-run-session, gdbus)
```

Golden tests (`tests/golden.rs`) pin the CLI text, JSON and model output
byte for byte; after an intended output change, regenerate them with
`USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden` and review
`git diff -- tests/golden`.

## CLI usage

```bash
usbeehive                                  # topology tree of every USB device and Type-C port (default)
usbeehive --list                           # flat list with full per-device details
usbeehive --json                           # structured JSON output
usbeehive --watch                          # stream updates as devices come and go
usbeehive --raw                            # flat list with raw sysfs attributes (add --json for JSON)
usbeehive --color never                    # plain text even on a terminal (auto, always, never)
usbeehive --capture-sysfs ~/usbeehive-capture  # replayable sysfs tree + reference JSON, serials stripped
usbeehive --sysfs-root ~/usbeehive-capture # replay a capture (or any fixture tree)
usbeehive --report                         # Markdown cable report plus a pre-filled GitHub issue link; sends nothing
usbeehive --version
usbeehive --help
```

Text output is colored only on a terminal (`--color auto`, the default):
piped or redirected output carries no ANSI escapes. A non-empty `NO_COLOR`
turns auto color off; a non-empty `CLICOLOR_FORCE` other than `0` forces
color into a pipe and wins over `NO_COLOR`. `--color always` and
`--color never` override both. `--json` and `--report` never carry color.
`--watch` clears the screen before each frame only on a terminal or with
`--color always`; piped frames are separated by a `---` line instead.

`--capture-sysfs DIR` copies only the attributes usbeehive reads and writes
`DIR/usbeehive-reference.json` beside them; `DIR` must be missing or empty.
Serial numbers (a printer's IEEE 1284 ID too), Thunderbolt identifiers and
the hostname of a computer on a Thunderbolt cable are left out and USB BOS
Container IDs (a UUID unique to each device) are zeroed, so the replay
shows none of them. Displays (an EDID carries a serial number) and network
interfaces (a name can embed a MAC address) are not captured, so a replay
has neither. Review a capture before sharing it.
The reference is rendered without the host's name databases, so compare it
with a replay that loads none:

```bash
USBEEHIVE_USB_IDS=/nonexistent USBEEHIVE_CABLE_FINGERPRINTS=/nonexistent \
  usbeehive --sysfs-root DIR --json | diff DIR/usbeehive-reference.json -
```

The line this prints on stderr about the missing fingerprints file is
expected.

`--report` prints a Markdown report for each USB-C port with a partner or
cable: the cable's e-marker facts with their sources, the raw identity
VDOs in hex, the cable trust result, the charger profiles and the
verdicts. Serial numbers, Container IDs and Thunderbolt ids are never
included, and device strings are escaped and placed in code fences. The
last line is a link that only opens a pre-filled GitHub issue form; review
and edit it, then submit it yourself.

## Library usage

Everything beyond the data types and decoders is behind a Cargo feature, so
consumers pull in only what they need.

| Feature | Default | Adds |
|---|---|---|
| (none) | always | Data types, USB-PD VDO decoders, diagnostics, summaries — IO-free. |
| `sysfs` | yes | `Sysfs` handle + `DeviceManager` — Linux `/sys` enumeration with injectable root. |
| `watch` | yes | libudev hotplug monitor: `watch::Watcher` + `watch::run_loop`. |
| `cli` | yes | The `usbeehive` binary (clap + JSON / text rendering). |
| `ethtool` | no | Reads each USB Ethernet adapter's supported link modes over generic netlink, without root, adding `adapter_max_mbps` and the `below_adapter_maximum` finding (implies `sysfs`; skipped under `--sysfs-root`). |
| `dbus` | no | `usbeehive::dbus` interface module + the `usbeehived` daemon binary publishing `org.usbeehive.Devices6` and the deprecated `org.usbeehive.Devices5` on the session bus (implies `watch`). |
| `drm` | no | Reads the live display mode over KMS on `/dev/dri/cardN` for the display verdict: read-only ioctls, no root (implies `sysfs`). |

Library-only consumers can drop the binary deps:

```bash
# Pure decoders, no IO, no libudev:
cargo add usbeehive --no-default-features

# With /sys enumeration:
cargo add usbeehive --no-default-features --features sysfs

# With hotplug too:
cargo add usbeehive --no-default-features --features watch
```

### Decode a Cable VDO

```rust
use usbeehive::pd::{decode_cable_vdo, CableCurrent, CableKind, CableSpeed, PdRevision};

// Passive Gen 2, 5 A, 50 V, EPR-capable (bit 17), from a PD 3.1 e-marker.
let raw = 2 | (2 << 5) | (3 << 9) | (1 << 17);
let v = decode_cable_vdo(raw, CableKind::Passive, PdRevision::parse("3.1"));
assert_eq!(v.speed, CableSpeed::Usb32Gen2);
assert_eq!(v.current_rating, CableCurrent::FiveAmp);
assert_eq!(v.max_vbus_volts, Some(50));
// 48 V x 5 A. Without bit 17 the same cable is rated 100 W: it cannot enter
// EPR, and delivery tops out at 48 V even with it.
assert_eq!(v.max_watts, 240);
```

### Enumerate the system's USB tree

```rust,no_run
use usbeehive::DeviceManager;

let mut mgr = DeviceManager::new();
mgr.refresh();
for s in mgr.devices() {
    println!("{}: {}", s.headline, s.subtitle);
}
```

### Run a debounced render loop on hotplug events

```rust,no_run
use std::time::Duration;
use usbeehive::{watch::run_loop, DeviceManager};

let mut mgr = DeviceManager::new();
run_loop(Duration::from_millis(500), |_reason| {
    mgr.refresh();
    println!("snapshot has {} devices", mgr.devices().len());
    Ok(())
}).unwrap();
```

See [`examples/`](examples) for more.

## D-Bus daemon (optional)

Build with the `dbus` feature to get a long-running daemon, `usbeehived`,
that publishes the live snapshot on the session bus. Useful for desktop
applets (KDE / GNOME / tray apps) that want to react to cable plugs and
charging-bottleneck changes without each one re-implementing sysfs
enumeration. The [usbee](https://github.com/abrauchli/usbee) GNOME Shell
extension is one such client.

```bash
cargo build --release --no-default-features --features dbus
./target/release/usbeehived                                # foreground
```

Building it needs the packages listed under [Requirements](#requirements).

To start the daemon at login:

```bash
usbeehived --install-service
systemctl --user enable --now usbeehived.service
```

`--install-service` writes a systemd user unit pointing at the current
binary. Once enabled, it starts with the user manager and again at every
graphical login (a desktop logout stops it). usbee's "Start and enable at
login" does the same enable over D-Bus.

After an upgrade, run `usbeehived --install-service` again, then
`systemctl --user reenable usbeehived.service` and
`systemctl --user restart usbeehived.service`: a daemon that is already
running keeps the old version until it is restarted.

The daemon owns the bus name `org.usbeehive.Devices` and serves two
interfaces on the one object path `/org/usbeehive/Devices`:
`org.usbeehive.Devices6` for new clients and `org.usbeehive.Devices5`,
deprecated and frozen, for existing ones. [`src/dbus/`](src/dbus) holds
both (module docs in [`src/dbus/mod.rs`](src/dbus/mod.rs)).

### Devices6

Each entry is a typed core plus named sections,
`(ssssssa{sv})` = `(id, category, status, headline, subtitle, icon,
sections)`. Sections are dictionaries keyed by section name: `identity`,
`link`, `topology` (including hub depth), `power` (including the PDO list),
`typec`, `cable`, `trust`, `network`, `kernel`, `battery` (Type-C entries, while a
system battery exists), `display` (monitor entries), `verdicts` and
`sources`; `Features` also names the capability `ethtool` in builds with
the `ethtool` feature (then `network.adapter_max_mbps` can appear). Enum
values are lower_snake_case tokens (`unknown` when the daemon cannot map a value),
an absent key means unknown, and a flag known to be false is sent as
`false`. Every verdict (`data_rate`, `charging`, `data_link`,
`cable_trust`, `hub_power`, `network` with `usb_link_limits` and
`below_adapter_maximum`, `display`, `fault`) uses one
envelope: `family`, `code`, `severity`, `culprit`, `summary`, `detail`,
`facts`, `since_generation`. The `charging` family knows the battery:
`battery_full`, `charge_limit_reached`, `charge_paused`,
`firmware_charge_limit`, `charging_on_hold`, `not_charging` and
`on_battery_with_charger`; the daemon (like `usbeehive --watch`) reports
`on_battery_with_charger` only after it has lasted 5 s. A
`below_capability` or `degraded` `data_rate` verdict carries
`bandwidth_sensitive`: `false` when every interface of the device is
audio or HID (the slower link costs it nothing), `true` when another
interface class is present, absent when the classes are unknown. The `sources`
section says, per published fact, where its value came from
(`emarker_claim`, `charger_claim`, `negotiated`, `measured`, `database`,
…); the CLI shows the same as a short tag after the value, for example
`[charger claim]`. Clients ignore keys, sections and tokens they do not
know.

External monitors are `display` entries (`drm:card1-HDMI-A-1`) with a
`display` section and a `display` verdict; Devices5 never shows them.
`Features` lists `drm` when the daemon was built to read live modes.

| Member | Kind | Notes |
|---|---|---|
| `ListDevices` | method `() → a(ssssssa{sv})` | One entry per summary, in snapshot order. |
| `GetDevice` | method `(s) → (ssssssa{sv})` | The entry with that id; fails with `org.usbeehive.Error.NoSuchDevice`. |
| `Refresh` | method `() → u` | Force a re-enumeration; returns the new `Generation`. |
| `SnapshotJson` | method `() → s` | The library's serialized model of every entry, with snake_case keys such as `device_class`; not the object `usbeehive --json` prints, whose keys are camelCase (`deviceClass`). Diagnostic, not part of the contract. |
| `Version` | property `s` | Crate version. |
| `DeviceCount` | property `u` | Number of entries. |
| `SchemaVersion` | property `u` | Additive revision of the interface (2 since 0.13.1, which added the `bandwidth_sensitive` fact). |
| `Generation` | property `u` | `0` before the first enumeration, `1` after it, then one more per refresh that sends a Devices6 signal. |
| `Features` | property `as` | Sections, verdict families and entry kinds this daemon populates (`identity`, …, `verdict:data_rate`, `verdict:fault`, `thunderbolt`), plus `usb_ids` / `cable_fingerprints` when it loaded those files. |
| `DevicesChanged` | signal `(ussa(ss)a{sv})` | `(generation, kind, root_id, members, detail)`; `kind` is `added`, `removed`, `changed` or `reconnected`; `detail` holds `notable`, `reason` (`hotplug`, `state_change`, `refresh`, `resume`) and, for `reconnected` only, `previous_ids`. |
| `VerdictChanged` | signal `(sssa{sv})` | `(id, family, change, verdict)`; `change` is `raised`, `updated` or `cleared`. |

Live events are grouped per dock and per settle window: the daemon waits
about 1.5 s after the last uevent, then sends one `DevicesChanged` per
group, rooted at its topmost changed entry, with a USB 3 dock's two bus
trees and its Type-C port folded together. A replug inside the window is
one `reconnected` event whose `previous_ids` name each member's id before
(they differ when the dock came back on new bus numbers). After a suspend
every event reads `reason` `resume` and nothing is `notable`. The `fault`
verdicts (`over_current`, a hub port reported an over-current condition;
`reenumerated`, the device enumerated again while its Type-C partner stayed
attached) are hedged hints, raised only and never `cleared`, counted in
`kernel.over_current_count` and `kernel.reenumeration_count`; the one-shot
CLI never shows them.

```sh
gdbus call --session --dest org.usbeehive.Devices \
    --object-path /org/usbeehive/Devices \
    --method org.usbeehive.Devices6.ListDevices
```

The full contract is
[`.planning/specs/DBUS-V6-DESIGN-SPEC.md`](.planning/specs/DBUS-V6-DESIGN-SPEC.md).
`scripts/dbus-smoke.sh` builds the daemon, runs it on a private bus under
`dbus-run-session` and checks both interfaces with `gdbus`; it needs no
root and never touches your session bus.

### Devices5 (deprecated)

Each `ListDevices` entry is a 21-field tuple:
`(id, category, device_class, device_subclass, status, headline, subtitle, icon, vendor, product, vendor_id, product_id, primary_driver, properties, port_number, link_speed_mbps, usb_version, power, charging_diag, pdo_list, active_pdo_index)`. See the [`src/dbus/mod.rs`](src/dbus/mod.rs) module docs for per-field semantics.

| Member | Kind | Notes |
|---|---|---|
| `ListDevices` | method `() → a(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)` | One structured entry per summary. Properties are `(machine_key, value)` pairs; `pdo_list` is the structured source-PDO advertisement. |
| `ListPorts` | method `() → ai` | Type-C `port_number`s currently exposed. |
| `Diagnose` | method `(i) → (bsssb)` | Charging diagnostic for a port — same shape as the per-entry `charging_diag`. `present == false` when none available. |
| `SnapshotJson` | method `() → s` | The library's serialized model of the Devices5 entries (snake_case keys such as `device_class`), not the object `usbeehive --json` prints. |
| `Refresh` | method `() → u` | Force a re-enumeration; returns the new device count. |
| `Version` / `DeviceCount` | properties | Crate version + summary count. |
| `DeviceAdded` / `DeviceRemoved` | signals | Fire when a device or port appears / disappears. |
| `CapabilityDegraded` / `CapabilityRestored` | signals | Fire when a port's charging diagnostic newly raises (or clears) `is_warning` — e.g. a too-thin cable plugged into a beefy charger. |

Quick poke from the shell:

```sh
gdbus call --session --dest org.usbeehive.Devices \
    --object-path /org/usbeehive/Devices \
    --method org.usbeehive.Devices5.ListDevices
```

A minimal Rust client lives in [`examples/dbus_client.rs`](examples/dbus_client.rs).

### Devices5 migration

`org.usbeehive.Devices5` is **deprecated** in favor of
`org.usbeehive.Devices6`. It stays served and frozen: same introspection,
same 54 property keys, same values, until a removal release is announced
in the CHANGELOG. New facts (hub depth, the `Limited by` hub attribution,
…) reach Devices6, the CLI and `--json` only. zbus cannot emit the D-Bus
`Deprecated` annotation, so the deprecation is documented here and in the
CHANGELOG only.

`Devices4` was retired in favor of `Devices5`, continuing the honest-units
theme: USB-PD wattages on the wire are *negotiated ceilings*, never
measured flow — UCSI reports the contract's operating point, and a sink
that is e.g. battery-charge-limited may request far less than its
contract allows. The break:

- The per-entry `power` tuple grows a field: `(uus)` → `(uuus)`, now
  `(power_in_mw, power_out_mw, contract_mw, power_role)`. `power_in_mw`
  remains the sink's *requested* operating power ("up to N W"); the new
  `contract_mw` is what the active PDO contract *allows* (`0` = no
  contract inferred). `contract_mw > power_in_mw` means the sink is
  limiting its own draw, not the cable or charger.
- New `bottleneck` variant `SinkLimit` (always `is_warning == false`):
  contract healthy, sink requesting < 80% of it — typically a battery
  charge limit or thermal policy. Falls under the existing
  unknown-variant rule for older clients.

Update the interface name and any positional unpacking of the `power`
tuple (`power_role` moves from index 2 to 3); every method/signal is
otherwise unchanged. Adding new
enum variants (`device_class`, `status`, `power_role`, `bottleneck`) is
non-breaking; clients MUST treat any unrecognized string as `Unknown` /
fall back to category-based behavior. Machine-keyed flag properties
(`cable.trust.*`, `transport.*`) are pushed only when their flag fires —
absence is the "off" state. `transport.dp_altmode` / `transport.tb` fire
only for an *entered* altmode; a partner that offers DisplayPort or
Thunderbolt 3 without entering it raises `transport.dp_advertised` /
`transport.tb_advertised` instead, so "supports DP" is the OR of the two.
The CHANGELOG has the full break-by-break migration table.

## How it works

usbeehive reads these areas of the Linux sysfs filesystem. No root access
required for basic info:

| sysfs path | Provides |
|---|---|
| `/sys/bus/usb/devices/` | All USB devices: vendor, product, speed, power, class, interfaces, topology |
| `/sys/class/typec/` | USB-C port state: connection, roles, cable e-marker, partner identity |
| `/sys/class/usb_power_delivery/` | PD negotiation: PDO list from charger, active profile, PPS ranges |
| `/sys/class/power_supply/ucsi-source-psy-*` | Negotiated operating point (`voltage_now × current_now`, the sink's request, not a metered flow) |
| `/sys/class/net/` | USB Ethernet adapters: speed, duplex, carrier, operstate, error counters |
| `/sys/class/power_supply/` | System batteries and AC supplies, chosen by `type` and `scope`: status, capacity, charge limit, charge behaviour and type, online |
| `/sys/bus/thunderbolt/devices/` | Thunderbolt / USB4 routers and XDomain peers: lanes, lane speed, authorization |

Hotplug uses `libudev` to detect connect/disconnect events in real time.

With the `ethtool` feature, usbeehive also asks the kernel's `ethtool`
generic-netlink family for each USB Ethernet adapter's link modes (the
unprivileged `ETHTOOL_MSG_LINKMODES_GET` query), on the live system only.

Cable speed and power decoding follow the USB Power Delivery spec, ported
from the original WhatCable's Swift implementation; the Cable VDO layout
(PD 2.0 or PD 3.x) is chosen from the cable's PD revision.

Text output (tree, list, `--raw`) prints control and bidi characters in
device-supplied strings as `\u{HEX}`, so a hostile USB descriptor cannot
change terminal state or forge output lines; JSON output carries the
strings as they are, with standard JSON escaping only.

## Caveats

- **USB-C / PD data availability varies by hardware.** The Type-C connector
  class and USB PD sysfs interfaces depend on the kernel driver
  (UCSI, TCPM, platform-specific). Some systems expose full PD negotiation
  data; others expose only basic port info or nothing at all.
- **Cable e-marker info only appears for cables that carry one.** Same as
  the original — most USB-C cables under 60W are unmarked.
- **The e-marker is a claim.** The cable trust report flags what it can
  check (blank or unknown VIDs, reserved values, PD 3.x conformance, an EPR
  claim with a 20 V maximum), and "proven" needs a link or contract that
  meets the rating, but a counterfeit or mis-flashed cable can still lie
  consistently.
- **Vendor names depend on `usb.ids`.** Without a system `usb.ids`, only
  the built-in table's common vendors are recognized; others show the hex
  VID.
- **Network facts can lag.** The kernel sends no uevent when an Ethernet
  link's carrier or speed changes, so `usbeehived` re-reads every 5 s
  while a USB network adapter is present. CLI `--watch` follows the same
  uevents as the daemon (USB, Type-C, network, power supply, display and
  Thunderbolt) but has no such timer, so its network facts can be as old
  as the last event. Container `net` uevents (Docker bridges, veths) may trigger
  daemon refreshes that change nothing. `--capture-sysfs` does not copy
  `/sys/class/net` (interface names can embed a MAC address), so a
  replayed capture shows no network facts.

## Credits

Original macOS app: [WhatCable](https://github.com/darrylmorley/whatcable)
by [Darryl Morley](https://github.com/darrylmorley) — and thanks to Darryl
for suggesting the new name when the Rust port outgrew its borrowed one.
The USB Power Delivery decoding logic, charging diagnostics, vendor
database, and plain-English summary approach are derived from the original
macOS app.

Upstream Linux/KDE C++ port: [Zetaphor/whatcable-linux](https://github.com/Zetaphor/whatcable-linux).

The EDID parsers in `src/edid/` are ported from WhatCable's Swift port of
[edid-decode](https://git.linuxtv.org/v4l-utils.git/) (v4l-utils, MIT). See
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for the notices and the
VESA DMT / CTA-861 timing tables.

## License

[MIT](LICENSE)
