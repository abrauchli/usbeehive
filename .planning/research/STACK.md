# Stack Research

**Domain:** Linux USB / USB-C / Thunderbolt diagnostics library + CLI + D-Bus daemon (Rust), milestone v0.13 "WhatCable sync"
**Researched:** 2026-12-07
**Confidence:** HIGH overall (most claims checked against kernel source, crates.io metadata, locally vendored crate source, and live runs on the dev box; exceptions are marked)

## Bottom line

**Add no new crates.** Every new input in WHATCABLE-SYNC can be read with what the crate already depends on:

- **sysfs** (power_supply, net, drm EDID, thunderbolt, typec displayport): std plus the existing `sysfs::reader`.
- **ethtool link modes**: hand-rolled generic netlink over `libc`. `LINKMODES_GET` works without root (verified).
- **Live display mode**: DRM KMS `GETCRTC`/`GETCONNECTOR`/`GETENCODER` ioctls over `libc`. They work without root or DRM master (verified).
- **usb.ids**: a hand-written parser of about 80 lines, plus the existing static table as fallback.
- **Devices6 wire format**: `zvariant`'s `SerializeDict`/`DeserializeDict`, already pulled in through `zbus`.

**One finding outside the feature list.** The `dbus` feature already breaks the declared MSRV 1.85. The lockfile pins `zbus 5.15.0`/`zvariant 5.11.0`, which declare `rust-version = 1.87`, and `cargo +1.85 build --locked --features dbus` fails today. CI misses this because its MSRV job builds default features only. Fix it in this milestone (see Version Compatibility).

## Recommended Stack

### Core Technologies (unchanged; versions verified 2026-12-07)

| Technology | Version | Purpose | Why |
|------------|---------|---------|-----|
| Rust | MSRV 1.85 (edition 2021) | Language | Keep 1.85. It is Debian 13's rustc, and `clap_lex 1.1.x` sets the floor anyway. Don't raise it for this milestone. |
| serde | 1.0.228 (locked) | `--json` types | Existing convention. New types (battery, net, display, TB link) derive `Serialize`. |
| serde_json | 1.x (1.0.157 latest, MSRV 1.71) | CLI / daemon JSON | No change. |
| clap | 4.6.x (MSRV 1.85) | CLI | No change. `--report` is just one more flag. |
| udev | 0.9.3 (`watch`) | Hotplug monitor | Add the `power_supply`, `drm` and `net` subsystems to `WatchConfig` (B1, B4, B11). No API change. |
| libc | 0.2.x (0.2.186 locked, 0.2.191 latest, MSRV 1.65) | Syscalls | Today it is only used by `watch`. It becomes the base for the netlink and KMS modules. It already exports `NETLINK_GENERIC`, `GENL_ID_CTRL`, `CTRL_CMD_GETFAMILY`, `CTRL_ATTR_FAMILY_{NAME,ID}`, `NLM_F_REQUEST`, `NLMSG_ERROR` and `NLA_F_NESTED` (checked in the vendored 0.2.186 source). The ethtool-specific numbers are not in libc, so copy them as consts. |
| zbus / zvariant | **5.x line. Resolve to 5.13.2 / 5.9.2 for MSRV 1.85** (see below) | Devices6 D-Bus interface | `SerializeDict`/`DeserializeDict` give typed structs that travel as `a{sv}`, the extensible shape the Devices6 decision asks for. **Do not move to zbus 6.x**: its MSRV is 1.89 and it changes the API. Don't combine a dependency major bump with the wire redesign. |

### Per-capability implementation choices

| Capability (spec) | Linux source | Implementation | New dep? | Gate | Confidence |
|---|---|---|---|---|---|
| Battery / AC state (B1) | `/sys/class/power_supply/*/{type,scope,status,capacity,charge_control_end_threshold,charge_control_start_threshold,charge_behaviour,charge_types,online,present,usb_type}` | `sysfs/battery.rs` through `reader`. Add one `read_bracketed(path) -> (Vec<String>, Option<String>)` helper to `reader.rs`, because `charge_behaviour`, `charge_types`, `usb_type` (and the DP `pin_assignment`) all use the `a [b] c` format. | none | `sysfs` | HIGH (kernel ABI doc) |
| TB/USB4 link (B3) | `/sys/bus/thunderbolt/devices/*/{generation,rx_speed,tx_speed,rx_lanes,tx_lanes,authorized}`, `domainN/security`, `usb4_portN/{link,connector}` | Extend `sysfs/thunderbolt.rs`. `rx_speed` is the literal `"%u.0 Gb/s"` per lane. Lanes can be **1, 2 or 3** (3 = asymmetric TB5/USB4 v2). Route depth comes from the hex route in the device name (`0-301` gives route 0x301, depth 2). Detect XDomain by `uevent` `DEVTYPE=thunderbolt_xdomain`. | none | `sysfs` | HIGH (kernel `switch.c` + ABI doc) |
| Net, sysfs part (B4 `usbLinkLimits`) | `/sys/class/net/*/{speed,duplex,carrier,operstate,statistics/*}`, the `device` link up to the USB interface, then the parent `speed` | `sysfs/net.rs` through `reader`. | none | `sysfs` | HIGH (verified on r8152 adapter) |
| Net, adapter maximum (B4 `belowAdapterMaximum`) | ethtool generic netlink `ETHTOOL_MSG_LINKMODES_GET` | Hand-rolled genetlink client (~250 lines, one module, `#[allow(unsafe_code)]` locally like `watch`). Request **verbose** bitsets, i.e. don't set `ETHTOOL_FLAG_COMPACT_BITSETS`, so each bit carries its name (`"2500baseT/Full"`). Speed is then the leading digits of the name, and no ~120-entry link-mode table needs maintaining as kernels add bits. | none (libc) | new `ethtool` feature | HIGH (unprivileged access verified live) |
| EDID parse (B11) | `/sys/class/drm/card*-*/edid` (binary, `0444`, `stat` size **0**, so read to EOF) | Port upstream Swift `EDIDBaseBlockParser`, `EDIDCTAParser`, `EDIDDisplayIDParser`, `EDIDTimingFormulas`, `EDIDEstablishedTimings`, `EDIDTimingTables.generated`, `EDIDBlockWalker`, `EDIDVTBParser` (~2,300 Swift lines) into pure `src/edid/` (always compiled, like `pd.rs`). Use the existing `reader::read_bytes`. Add the THIRD_PARTY_NOTICES entry for edid-decode (MIT). | none | pure core + `sysfs` reader | HIGH (no usable crate exists, see below) |
| Live display mode (B11) | DRM KMS ioctls on `/dev/dri/cardN`: `MODE_GETRESOURCES` → `GETCONNECTOR` (encoder_id) → `GETENCODER` (crtc_id) → `GETCRTC` (`mode_valid`, `drm_mode_modeinfo`) | Hand-rolled `#[repr(C)]` structs and `libc::ioctl` (~150 lines). Join with sysfs through `/sys/class/drm/cardN-XXX/connector_id`, which equals the KMS connector id (129 = 129 on the dev box). | none (libc) | new `drm` feature | HIGH (kernel flags + live run) |
| DP link rate / DSC (B11) | `/dev/drm_dp_aux*` (root `0600`, and only with `CONFIG_DRM_DP_AUX_CHARDEV`); amdgpu/i915 debugfs (root) | **Do not implement in v0.13.** Report `unknownMode` / link unknown. At most, try opening the node and treat `EACCES`/`ENOENT` as "unknown". | none | — | HIGH |
| DP lane count (B10) | `/sys/bus/typec/devices/port*-partner.N/displayport/{configuration,pin_assignment}` | `reader` + `read_bracketed`. C/E → 4 lanes, D → 2. | none | `sysfs` | HIGH |
| Vendor names (B7) | `usb.ids` | Hand-rolled parser, cached in a `OnceLock`. See the search order below. | none | `sysfs` (file I/O), pure lookup type in core | HIGH |
| Devices6 shape | — | `#[derive(SerializeDict, DeserializeDict, Type)] #[zvariant(signature = "a{sv}")]` on each section struct. `Option<T>` fields are skipped when `None`, and unknown keys are ignored when decoding unless `deny_unknown_fields` is set (checked in the `zvariant_derive 5.11` source). That gives additive evolution without Devices7. | none | `dbus` | HIGH |
| Terminal escaping (A6), `--report` URL (B15), golden tests (B16) | — | Hand-roll all three. Escaping C0/C1 and bidi controls is a `char` match, a percent-encoder is ~15 lines, and the spec already describes the golden-test harness (env-var regenerate that fails the run). | none | `cli` / tests | HIGH |

### ethtool netlink constants (copy as consts; verified against `/usr/include/linux/ethtool_netlink_generated.h`)

```rust
const ETHTOOL_GENL_NAME: &[u8] = b"ethtool\0"; // resolve the family id via GENL_ID_CTRL / CTRL_CMD_GETFAMILY
const ETHTOOL_GENL_VERSION: u8 = 1;
const ETHTOOL_MSG_LINKMODES_GET: u8 = 4;        // reply cmd is also 4 (ETHTOOL_MSG_LINKMODES_GET_REPLY)
const ETHTOOL_A_LINKMODES_HEADER: u16 = 1;      // nested
const ETHTOOL_A_LINKMODES_OURS: u16 = 3;        // bitset: MASK = supported, VALUE = advertised
const ETHTOOL_A_LINKMODES_PEER: u16 = 4;        // bitset: link partner advertised
const ETHTOOL_A_LINKMODES_SPEED: u16 = 5;       // u32 Mb/s
const ETHTOOL_A_LINKMODES_DUPLEX: u16 = 6;
const ETHTOOL_A_LINKMODES_LANES: u16 = 9;
const ETHTOOL_A_HEADER_DEV_NAME: u16 = 2;       // or DEV_INDEX = 1 (prefer index; names can race renames)
const ETHTOOL_A_BITSET_NOMASK: u16 = 1;
const ETHTOOL_A_BITSET_SIZE: u16 = 2;
const ETHTOOL_A_BITSET_BITS: u16 = 3;           // nested list of ETHTOOL_A_BITSET_BITS_BIT (1)
const ETHTOOL_A_BITSET_BIT_INDEX: u16 = 1;
const ETHTOOL_A_BITSET_BIT_NAME: u16 = 2;
const ETHTOOL_A_BITSET_BIT_VALUE: u16 = 3;      // flag: present = bit set in VALUE
```

In a verbose bitset without `NOMASK`, every listed bit is in the mask (supported), and `BIT_VALUE` marks advertised. Live check, as uid 1000 with `ethtool --debug`: `LINKMODES_GET` and `LINKINFO_GET` reply normally, while `WOL_GET` returns EPERM. That WOL error is the "netlink error: Operation not permitted" that unprivileged `ethtool` prints. Don't take it to mean the link-mode query needs root.

### DRM KMS structs (verified live: `GETCRTC` as uid 1000 returned `3440x1440@60`, `mode_valid=1`)

- `_IOWR('d', nr, size)`: `GETRESOURCES` nr `0xA0`, size 64; `GETCRTC` `0xA1`, 104; `GETENCODER` `0xA6`; `GETCONNECTOR` `0xA7`. Size the encoder and connector ioctls from `#[repr(C)]` structs with `size_of`; never hard-code them.
- Kernel `drm_ioctl.c`: all of `MODE_GETRESOURCES`/`GETCRTC`/`GETENCODER`/`GETCONNECTOR`/`OBJ_GETPROPERTIES`/`GETPROPBLOB` have flags `0`, so they need no master and no auth.
- `drm_mode_getconnector` calls `fill_modes` only `if (is_current_master)`. A non-master query therefore **does not reprobe** the connector: no flicker and no DDC traffic. Pass `count_modes = 0` and don't fetch the mode list. EDID comes from sysfs instead.
- Opening `/dev/dri/cardN` needs the seat ACL (systemd `uaccess`, which the desktop user has) or `video` group membership. Over SSH without either, it fails with `EACCES`; report that as `unknownMode`.

### usb.ids search order (B7)

1. `$USBEEHIVE_USB_IDS`. This explicit override is also what tests and golden output use.
2. For each dir in `$XDG_DATA_DIRS` (default `/usr/local/share/:/usr/share/` when unset or empty, per the XDG spec): `<dir>/hwdata/usb.ids`, then `<dir>/misc/usb.ids`.
3. Fixed fallbacks: `/usr/share/hwdata/usb.ids` (Fedora, Arch), `/usr/share/misc/usb.ids` (Debian/Ubuntu; this is the one on the dev box, version 2025.12.13, ~25.7k lines, UTF-8), `/var/lib/usbutils/usb.ids` (old Debian).
4. The static `vendor.rs` table.

Parse rules:

- Read bytes and decode with `String::from_utf8_lossy`. Old snapshots contained Latin-1.
- Vendor lines are `^[0-9a-f]{4}  name`; product lines are `^\t[0-9a-f]{4}  name`.
- **Stop at the first `C ` line.** The class, AT, HID, PHY and language tables follow it, and they can't be confused with vendors only if you stop there.
- Skip `.gz` files.
- Keep a `source` tag (`usb.ids` / `builtin`) so B14 source labels can say where a name came from.

**Tests must never read the host file.** Golden output (B16) would otherwise change whenever the distro updates hwdata. Inject the DB path, or `None` for builtin-only.

## Proposed Cargo layout

```toml
[package]
rust-version = "1.85"
resolver = "3"            # MSRV-aware resolution: locks zbus 5.13.2 / zvariant 5.9.2 (verified)

[dependencies]            # unchanged list, no additions
zbus = { version = "5.13", optional = true }   # floor at the last MSRV-1.85 release; keep default features (async-io + blocking-api)
libc = { version = "0.2", optional = true }

[features]
default = ["cli", "sysfs", "watch", "ethtool", "drm"]
sysfs   = []                                # + battery, net (sysfs part), drm EDID, TB link, DP lanes, usb.ids file
ethtool = ["dep:libc", "sysfs"]             # genetlink LINKMODES_GET (no root)
drm     = ["dep:libc", "sysfs"]             # KMS live mode (no root, needs seat ACL / video group)
watch   = ["dep:udev", "dep:libc", "sysfs"] # + power_supply, drm, net subsystems
cli     = ["dep:serde_json", "dep:clap", "sysfs"]
dbus    = ["dep:zbus", "dep:serde_json", "watch"]
```

Both new features are default-on because `libc` adds no system library. Unlike `watch`, they need no `-dev` package, so `--no-default-features --features cli,sysfs` users can still opt in. EDID and usb.ids *parsing* stay in the always-compiled core (pure `&[u8]`/`&str` in, typed data out), like `pd.rs` and `bos.rs`, so pure-decoder consumers can use them too.

Keep zbus's default features. `usbeehived` uses `zbus::blocking` and `zbus::block_on`, and the 5.13.2 defaults (`async-io`, `blocking-api`) cover both.

### Devices6 a{sv} pattern

```rust
use zbus::zvariant::{DeserializeDict, SerializeDict, Type};

#[derive(Debug, Clone, Default, SerializeDict, DeserializeDict, Type)]
#[zvariant(signature = "a{sv}")] // keys = Rust field names (already snake_case); no rename_all needed
pub struct BatteryV6 {
    pub status: Option<String>,          // "charging" | "discharging" | "not_charging" | "full"
    pub capacity: Option<u8>,
    pub end_threshold: Option<u8>,
    pub verdict: Option<String>,
}

#[derive(Debug, Clone, SerializeDict, DeserializeDict, Type)]
#[zvariant(signature = "a{sv}")]
pub struct DeviceV6 {
    pub id: String,                      // required keys: non-Option, decode fails if missing
    pub kind: String,
    pub battery: Option<BatteryV6>,      // nested a{sv} inside a variant
    pub link: Option<LinkVerdictV6>,
    // ... every later field is Option<_>, so it's additive and old clients ignore it
}
// ListDevices: () -> aa{sv};  DeviceChanged / DevicesChanged signals carry a{sv} / aa{sv}
```

Why this shape:

- GJS (usbee) unpacks `a{sv}` natively with `recursiveUnpack()`, with no positional indexes to keep in sync. That removes the `(uus)` → `(uuus)` breakage class.
- Keep integers as integers (`u`, `i`, `t`, `d`) rather than strings, so the consumer doesn't need to parse.
- Keep enum-like values as stable snake_case strings. Don't send numeric enums.
- Don't add a version key inside entries. The interface name carries the version, and `a{sv}` absorbs additions.

## Alternatives Considered

| Recommended | Alternative | When to use the alternative |
|---|---|---|
| Hand-rolled genetlink on libc | `neli` 0.7.5 (BSD-3, sync, typed genetlink) | Only if usbeehive later needs several netlink families (nl80211, rtnetlink stats). It pulls in `derive_builder`, `getset`, `neli-proc-macros`, `byteorder`, `bitflags` and `log`, a heavy proc-macro tree for one request/reply. |
| Hand-rolled genetlink on libc | `ethtool` 0.4.0 (rust-netlink) | Never here. It is async-only (tokio/async-std through `netlink-proto` and `futures`), and the CLI is synchronous. |
| Netlink `LINKMODES_GET` | Legacy `SIOCETHTOOL` + `ETHTOOL_GLINKSETTINGS` ioctl (also unprivileged, kernel ≥4.6) | Only if kernels <5.6 must be supported. The ioctl returns bare bit indices, so you'd maintain the `ethtool_link_mode_bit_indices` → speed table yourself. Netlink names the bits. |
| Hand-port EDID from upstream Swift | `libdisplay-info` 0.3.0 (FFI to the C libdisplay-info) | If parser correctness ever outweighs the build dependency. It needs the system `libdisplay-info` (C, ABI changes across 0.1/0.2/0.3) plus a `-sys` crate, which breaks the "no system lib except libudev" property. Its output is also more than the verdicts need. |
| Raw KMS ioctls on libc | `drm` 0.15.0 (Smithay, safe API, MSRV 1.70) | If KMS use grows (properties, blobs, plane state). It adds `rustix`, `drm-ffi`, `drm-fourcc`, `bytemuck`, `bitflags` for three read-only ioctls. |
| usb.ids file parser | `udev::Hwdb` (`udev` crate feature `hwdb`; queries `/usr/lib/udev/hwdb.bin` with `usb:vXXXXpYYYY*`, keys `ID_VENDOR_FROM_DATABASE`/`ID_MODEL_FROM_DATABASE`) | Possible extra source when `watch` is on, for systems without hwdata installed (hwdb.bin ships with systemd). Not primary: it ties names to libudev and is unavailable in `cli,sysfs`-only builds. |
| usb.ids file parser | `usb-ids` 1.2026.6 (compile-time `phf` snapshot) | Never. It bundles a dated snapshot (bigger binary, stale names, a version per data release), and the spec explicitly says to use the system file. |
| Hand-rolled golden tests | `insta` 1.49 (dev-dep, MSRV 1.66) | If snapshot review tooling (`cargo insta review`) becomes wanted. The spec already defines the env-var regenerate flow, and insta adds its own workflow and files. |
| Hand-rolled percent-encoding | `percent-encoding` 2.3.2 (no deps, MSRV 1.51) | Acceptable if the hand-rolled version grows beyond a query-string encoder. It is the only crate here that would be harmless to add. |
| zbus 5.x (MSRV-resolved) | zbus 6.6.0 | Next milestone at the earliest, together with an MSRV bump to ≥1.89. |

## What NOT to Use

| Avoid | Why | Use instead |
|---|---|---|
| `edid` 0.3.0 / `edid-rs` 0.1.0 | Last released 2019. Base block only: no CTA-861 extension, no DisplayID, no CVT/GTF formulas. `edid` sits on nom 4. | Port upstream's parsers (MIT, edid-decode-derived). |
| `/sys/class/drm/*/modes` as "current mode" | It is the probed mode **list**, sorted preferred-first, not the live mode (dev box: lists 3440x1440, 3840x2160, …). | KMS `GETCRTC` (feature `drm`), else `unknownMode`. |
| `/sys/class/power_supply/*/current_now` sign to infer charging | ACPI batteries report an unsigned rate on many laptops. The sign convention in the ABI doc is not universal. | `status` (+ `online` on the Mains/USB supply). |
| Supply-name globs (`BAT*`, `AC*`, `ADP*`) as the classifier | Names vary (`CMB0`, `ACAD`, `macsmc-battery`, `ucsi-source-psy-*`, `hidpp_battery_*`). | Classify by `type` (Battery/Mains/USB/UPS/Wireless) and skip `scope=Device`. Use names only for display. |
| `/dev/drm_dp_aux*`, `/sys/kernel/debug/dri/*` | Root-only, and the char device exists only with `CONFIG_DRM_DP_AUX_CHARDEV` (absent on the dev box). Requiring root breaks a project constraint. | Report the link rate / DSC as unknown. |
| zbus 6.x | MSRV 1.89, API changes. | zbus 5.x resolved to 5.13.2. |
| Positional D-Bus structs for Devices6 | The Devices1→5 history is the cost (`(uus)`→`(uuus)` breaks every consumer). | `a{sv}` via `SerializeDict`. |
| `std::fs::read_to_string` on `edid` | Binary data. Also, `stat` reports size 0, so any "pre-size from metadata" helper reads nothing. | `reader::read_bytes` (read to EOF). |

## Stack Patterns by Variant

**`--sysfs-root <fixture>` is set (tests, golden output, `--raw` replays):**
- Skip the netlink and KMS probes entirely; return `None`/unknown. Otherwise a fixture interface called `enx…` or a fixture connector `card0-DP-1` would query **the host's** real device of the same name or id.
- Implement the probes behind a small trait (`LinkModeSource`, `DisplayModeSource`) that tests can stub with canned replies.

**Daemon (`usbeehived`, long-running):**
- Open the netlink socket and `/dev/dri/cardN` per snapshot, then close them. Holding a DRM fd open keeps the GPU device busy for runtime PM, and holding netlink costs nothing worth saving.
- Parse usb.ids once (`OnceLock`), and only the vendor/product section.
- `power_supply` change uevents arrive on every capacity tick, so they need the debounce and the ~5 s "on battery" hold from B1.

**Pure-decoder consumers (`default-features = false`):**
- They get the EDID parsers, the usb.ids line parser (`&str` in), the TB speed/route decoders and the verdict logic, all with no I/O.

## Version Compatibility

| Package | Compatible with | Notes |
|---|---|---|
| zbus 5.15.0 / zvariant 5.11.0 (current lock) | Rust **≥1.87** | **Breaks the declared MSRV 1.85 today.** Verified: `cargo +1.85 build --locked --features dbus` fails. CI's `msrv` job runs `cargo build --locked` with default features, which exclude `dbus`, so it never notices. |
| zbus 5.13.2 / zvariant 5.9.2 / zbus_names 4.3.1 / zvariant_utils 3.3.0 | Rust 1.85 | Verified: `CARGO_RESOLVER_INCOMPATIBLE_RUST_VERSIONS=fallback cargo update` selects exactly these, and `cargo +1.85 build --features dbus` succeeds. Get there with `resolver = "3"` plus `cargo update`. Then extend the CI `msrv` job with `cargo build --locked --all-features`. |
| zbus 5.14–5.19, zvariant 5.10–5.15 | Rust 1.87 | Alternative: declare `rust-version = "1.87"` instead. **Decision for the roadmap (inferred recommendation: stay at 1.85 via resolver 3)**, because the default-feature CLI is what distro-rustc users build. |
| zbus 6.0–6.6 | Rust 1.89 | Out of scope this milestone. |
| clap 4.6.x / clap_lex 1.1.x | Rust 1.85 | This is what sets the 1.85 floor. |
| libc 0.2.x | Rust 1.65 | No constraint. |
| Kernel: ethtool netlink | Linux ≥5.6 | On older kernels the family lookup fails. Treat that as "adapter maximum unknown". |
| Kernel: TB `generation`/`rx_*`/`tx_*` | Linux ≥5.5; `usb4_portN/link` ≥5.14; 3-lane asymmetric values on recent kernels (TB5) | Missing attributes give `None`. |
| Kernel: power_supply `charge_behaviour` | Linux ≥5.17 (ABI date Nov 2021); `inhibit-charge-awake` and `charge_types` are newer (Dec 2024) | Missing attributes give `None`. Show the unknown value verbatim rather than dropping it. |
| Kernel: `/sys/class/drm/*/connector_id` | Present on the dev box (7.0). Introduction version not verified (MEDIUM) | If it is absent, join KMS to sysfs by matching the connector type and type-id name (`DP-1`). |

## Sources

- Kernel ABI `Documentation/ABI/testing/sysfs-class-power`: status, capacity, charge_control_*_threshold, charge_behaviour, charge_types, online, type, usb_type values and dates. HIGH.
- Kernel ABI `Documentation/ABI/testing/sysfs-bus-thunderbolt`: generation, rx/tx_speed, rx/tx_lanes, authorized, security, usb4_portX/link and connector. HIGH.
- `torvalds/linux` `drivers/thunderbolt/switch.c`: `speed_show` `"%u.0 Gb/s\n"`, lanes 1/2/3 for asymmetric widths. HIGH.
- `torvalds/linux` `drivers/gpu/drm/drm_ioctl.c`: flags `0` on the KMS GET ioctls. `drm_connector.c` `drm_mode_getconnector`: `fill_modes` only for the current master. HIGH.
- `/usr/include/linux/ethtool_netlink_generated.h` (dev box): enum values listed above. HIGH.
- Live runs on the dev box (kernel 7.0, uid 1000): `ethtool --debug` (LINKMODES_GET ok, WOL_GET EPERM); a KMS `GETCRTC` probe (3440x1440@60); `wc -c` on an EDID (256 bytes, stat size 0); `/sys/class/net/enx…/speed` = -1 with link down; `/usr/share/misc/usb.ids` 2025.12.13. HIGH.
- crates.io API (2026-12-07): versions, MSRVs and dependency lists of zbus, zvariant, neli, ethtool, netlink-*, drm, edid, edid-rs, libdisplay-info, usb-ids, insta, percent-encoding, libc, clap. HIGH.
- Vendored `zvariant_derive-5.11.0/src/dict.rs`: `Option` gets `skip_serializing_if = "Option::is_none"`, and `deny_unknown_fields` is opt-in. docs.rs `zvariant::SerializeDict` 5.11.0. HIGH.
- Scratch MSRV experiment (copy of the repo, Rust 1.85.1): the original lock fails with `--features dbus`; the fallback-resolved lock builds. HIGH.
- Upstream `darrylmorley/whatcable` `origin/main`: `THIRD_PARTY_NOTICES.md` (edid-decode MIT port provenance) and Display/Network/Power source sizes. HIGH.
- The GSD `classify-confidence` seam rates the `webfetch`/`websearch` providers LOW/MEDIUM by default. The HIGH ratings here rest on primary sources (kernel source/headers, crate source) cross-checked by local execution, per the verification protocol.

---
*Stack research for: Linux USB/USB-C/TB diagnostics, milestone v0.13 WhatCable sync*
*Researched: 2026-12-07*
