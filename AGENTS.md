# usbeehive — Agent Guidelines

## Project overview

usbeehive is a Linux port of [WhatCable](https://github.com/darrylmorley/whatcable)
(macOS) by Darryl Morley — a CLI tool, and a Rust library, that show USB
device and USB-C cable information by reading Linux sysfs.

This repository is a Rust rewrite of the original C++ / CMake
implementation, organized as a single Cargo crate with feature-gated
layers.

> Previously published on crates.io as `whatcable`; renamed to
> `usbeehive` at the original author's request. See CHANGELOG entry
> for 0.5.0.

## Layout

The only file map: one line per file. The rules a module follows are in its
own `//!` docs; read those before changing it. "Always" means built in every
feature configuration.

```
usbeehive/
├── Cargo.toml                  # one package; `include` is the allowlist of published files
├── src/
│   ├── lib.rs                  # public re-exports + module roots
│   ├── main.rs                 # CLI parser + dispatch                     ← `cli`
│   ├── output.rs               # CLI text / JSON rendering, `ColorChoice`, `FORMATTER_SGR` ← `cli`
│   │                           # always:
│   ├── bos.rs                  # USB BOS decoder, `DataRateAssessment` (capability vs link speed)
│   ├── pd.rs                   # USB-PD VDO bit-field decoders
│   ├── usb.rs / typec.rs       # UsbDevice, UsbInterface / TypeCPort, TypeCCable, …
│   ├── power.rs / cable.rs     # PowerDataObject, PowerDeliveryPort / CableInfo
│   ├── diagnostic.rs           # charging-bottleneck classifier, `CHARGING_RULES`
│   ├── battery.rs              # `BatteryState`, `PowerSupplies`, the 5 s on-battery `BatteryHold`
│   ├── thunderbolt.rs          # Thunderbolt / USB4 types
│   ├── topology.rs             # `Topology`: hub chains, `hub_depth`, Type-C / PD / USB joins, routes
│   ├── verdict.rs              # verdict envelope (`Family`, `Severity`, `Culprit`), `PRODUCERS`
│   ├── datalink.rs             # per-port data-link verdict: ceilings against the active rate
│   ├── trust.rs                # graded cable trust (`TrustReport`, `grade`)
│   ├── fault.rs                # `FaultTracker`: over-current and re-enumeration counts, `FaultHint`
│   ├── net.rs                  # `NetAdapter`, adapter pick, daemon refresh interval
│   ├── net/ethtool.rs          # pure genetlink link-mode codec
│   ├── display.rs              # DisplayInfo, DrmConnector, LiveMode
│   ├── edid/                   # pure EDID parsers ported from WhatCable (edid-decode lineage)
│   ├── sources.rs              # fact sources: `Source`, `LABELED_KEYS`, `sources_for`
│   ├── report.rs               # `--report`: Markdown + issue URL capped at `MAX_URL_LEN`
│   ├── text.rs                 # `escape_controls` for device strings
│   ├── emarker_silicon.rs      # e-marker chip makers' factory VIDs
│   ├── usbclass.rs / vendor.rs # compiled-in lookup tables
│   ├── usbids.rs               # system `usb.ids` reader: `NameDb`, `VendorSource`
│   ├── fingerprints.rs         # user cable fingerprints file (parsing: `cli` / `dbus`)
│   ├── summary/                # plain-data `DeviceSummary`
│   │   ├── mod.rs              # DeviceSummary, DeviceClass, PowerRole, `is_devices5_id`
│   │   ├── usb.rs / typec.rs   # builders; `ucsi_contract_trust` is in typec.rs
│   │   ├── thunderbolt.rs      # `tb:<route>` entries for routers and XDomain peers
│   │   └── context.rs          # `BuildContext` (non_exhaustive)
│   ├── sysfs/                                                              ← `sysfs`
│   │   ├── mod.rs / error.rs   # module roots / Error, Result
│   │   ├── reader.rs           # `Sysfs` handle, `read_attr` / `read_int` / … / `resolve_link`
│   │   ├── usb.rs / typec.rs / power.rs / thunderbolt.rs # one enumerator each
│   │   ├── battery.rs          # `Sysfs::power_supplies`, by `type` and `scope`
│   │   ├── net.rs              # `Sysfs::usb_net_adapters` (class/net join to USB)
│   │   ├── ethtool.rs          # netlink link-mode probe, live /sys only   ← `ethtool`
│   │   ├── drm.rs              # `Sysfs::drm_connectors` (class/drm)
│   │   ├── kms.rs              # live mode over KMS ioctls                 ← `drm`
│   │   ├── manager.rs          # `DeviceManager`, `Snapshot`, `SnapshotDiff`
│   │   └── capture.rs          # `Sysfs::capture_into` (`--capture-sysfs`)
│   ├── watch.rs                # `Watcher`, `run_loop`, `HOTPLUG_SUBSYSTEMS` ← `watch`
│   ├── resume.rs               # `ResumeDetector`: suspend from two clocks  ← `watch`
│   ├── dbus/                                                               ← `dbus`
│   │   ├── mod.rs              # module docs of both interfaces, `BUS_NAME`, `OBJECT_PATH`
│   │   ├── state.rs            # `State` shared by both interfaces (`Generation`, `since`)
│   │   ├── v5.rs               # Devices5 (deprecated, frozen), `DEVICES5_PROPERTY_KEYS`
│   │   ├── v6.rs               # Devices6: `Entry`, `SECTION_BUILDERS`, `FEATURES`
│   │   ├── v6/                 # one file per Devices6 section (`v6/battery.rs`, `v6/sources.rs`, …)
│   │   ├── emit.rs             # pure signal planning (`plan_v5`, `plan_v6`) + `send`
│   │   └── group.rs            # pure event grouping, `reconnected` pairing
│   └── bin/usbeehived.rs       # D-Bus daemon: zbus + hot-plug thread      ← `dbus`
├── tests/
│   ├── fixture_builder.rs      # programmatic sysfs-tree builder
│   ├── usb_enumeration.rs / typec_pd_scenarios.rs / net_adapters.rs        ← `sysfs`
│   ├── battery_scenarios.rs    # supplies, battery verdicts, hold ← `sysfs` (+ `dbus` modules)
│   ├── cli_smoke.rs / capture.rs # CLI runs / capture round trip           ← `cli`
│   ├── golden.rs + golden/     # byte-for-byte output, `INPUT_FILES`       ← `cli`
│   ├── dbus_interface.rs       # Devices5; frozen, never edit              ← `dbus`
│   ├── dbus_v6_interface.rs    # Devices6 entries, sections, signal plans  ← `dbus`
│   └── live_events.rs          # grouping, reconnected, fault, resume over `State` ← `dbus`
├── scripts/gate.sh             # the pre-release gate, same feature sets as CI
├── scripts/dbus-smoke.sh       # live daemon on a private bus (dbus-run-session + gdbus)
├── systemd/usbeehived.service  # reference user unit; a `usbeehived` test pins it
├── examples/{decode_cable_vdo,cable_info,list_devices,snapshot_diff,print_changes,dbus_client}.rs
├── .planning/specs/DBUS-V6-DESIGN-SPEC.md # the Devices6 wire contract
├── .github/workflows/{ci,release}.yml
└── .github/ISSUE_TEMPLATE/cable-report.yml # issue form for --report output
```

## Features

| Feature | Default | Pulls in | Adds |
|---|---|---|---|
| (none) | always | `serde` | Pure types + decoders + diagnostics |
| `sysfs` | yes | `std::fs` | `/sys` enumeration, `Sysfs`, `DeviceManager` |
| `watch` | yes | `udev`, `libc` | libudev hotplug (`Watcher`, `run_loop`) — implies `sysfs` |
| `cli` | yes | `clap`, `serde_json` | `usbeehive` binary — implies `sysfs` |
| `ethtool` | no | `rustix` (`net`) | Each USB Ethernet adapter's link modes over generic netlink, no root (`adapter_max_mbps`, `below_adapter_maximum`); live `/sys` only — implies `sysfs` |
| `dbus` | no | `zbus`, `serde_json` | `usbeehive::dbus` module + `usbeehived` daemon publishing `org.usbeehive.Devices6` and the deprecated, frozen `org.usbeehive.Devices5` on one path — implies `watch` |
| `drm` | no | `libc` | KMS live-mode read on `/dev/dri/cardN` for the display verdict (read-only ioctls, no root, drops DRM master at once; with no display server on the card it reads `unknown` and backs off a minute, since its close runs the kernel's last-close console restore) — implies `sysfs` |

`watch` and `cli` both transitively enable `sysfs`; `dbus` enables `watch`
(and therefore `sysfs`). Pure-decoder consumers go
`default-features = false` and get a `serde`-only build.

## Code conventions

- Rust 2021 edition, MSRV 1.89 (driven by zbus 6, which the `dbus`
  feature needs). Crate-level `#![warn(missing_docs)]`,
  `#![deny(unsafe_code)]` (re-allowed locally only in `watch`, for
  `libc::poll` / `libc::signal`, in `resume::sample`, for
  `libc::clock_gettime`, and in `sysfs::kms`, for the DRM ioctls; every
  `unsafe` block carries a SAFETY comment).
  `Cargo.toml` sets `resolver = "3"`, so lock updates prefer dependency
  versions whose `rust-version` fits 1.89. Check every `Cargo.lock` change
  with `cargo +1.89 build --locked --all-features`: the daemon's zbus
  family is what drifts past the MSRV, and a default-feature build does not
  compile it.
- zbus 6 has no blocking API. Sync code drives it with `zbus::block_on`;
  zruntime's helper thread serves a connection while no thread is inside
  `block_on`, which is what lets `usbeehived`'s main thread park on its quit
  channel. D-Bus wire types are `zbus::{Variant, OwnedVariant, Array, Dict,
  Type}`; the deprecated `zbus::zvariant` aliases go away in zbus 7.
- All sysfs reads go through `crate::sysfs::reader` — never read `/sys/`
  directly with raw `std::fs` from outside that module.
- Handle missing sysfs paths gracefully — return `None` / empty
  collections, never panic. Many systems lack `/sys/class/typec/` or
  `/sys/class/usb_power_delivery/`.
- Identity VDOs are pushed in **USB-PD spec order** (`id_header`,
  `cert_stat`, `product`, `product_type_vdo1..3`), not alphabetical filename
  order. Decoders rely on this — `vdos[0]` is the ID Header,
  `vdos[3]` is the Cable VDO.
- Source files derived from the original Swift code keep the attribution
  header noting the WhatCable / Zetaphor port lineage where applicable.
  Ported `src/edid/` files keep their WhatCable / edid-decode header; a new
  ported file also gets a line in `THIRD_PARTY_NOTICES.md`.
- Prefer `Option<T>` and `Result<T, E>` over sentinel values; prefer
  iterator chains over manual loops where the chain is clearer.
- Use `serde` derive for any type that may end up in `--json` output.

## Build

```bash
cargo build --release                                          # default (cli + sysfs + watch)
cargo build --release --no-default-features --features cli,sysfs    # no libudev
cargo build --release --no-default-features                    # library, pure decoders only
```

## Testing

```bash
cargo test                        # default features, requires libudev-dev
cargo test --no-default-features  # decoders only, no libudev
cargo test --all-features         # adds the daemon, D-Bus, ethtool and KMS code
```

### Golden output tests

`tests/golden.rs` renders every fixture scenario through the real
`usbeehive` binary and the in-process model and compares each view byte for
byte with `tests/golden/`. Hostile-string scenarios also pin the `--raw`
views. The docs at the top of `tests/golden.rs` explain the views, the pinned
inputs that keep goldens host-independent, and the normalization.

To regenerate after an intended output change:

```bash
USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden   # rewrites the goldens, then fails on purpose
git diff -- tests/golden                             # review every changed line
cargo test --test golden                             # must pass without the variable
```

Any change to CLI text, CLI JSON or the model lands as a reviewed golden
diff **in the same commit** as the code that causes it. A golden diff
nobody can explain is a regression, not a refresh.

Live D-Bus smoke test (local only, not in CI): `scripts/dbus-smoke.sh`
builds `usbeehived`, starts it on a private bus under `dbus-run-session`
(never your session bus) and checks with `gdbus` that `Generation` is at
least 1 as soon as the bus name appears, both interfaces are served, both
`ListDevices` answer, `GetDevice` on an unknown id fails with
`org.usbeehive.Error.NoSuchDevice` and a second daemon is refused. It reads
the host's real `/sys`, so it asserts shapes, not device counts. Run it
after any change to `src/dbus/` or `src/bin/usbeehived.rs`.

Manual smoke tests:

- `./target/debug/usbeehive`
- `./target/debug/usbeehive --json`
- `./target/debug/usbeehive --watch`     (requires `watch` feature)
- `./target/debug/usbeehive --capture-sysfs /tmp/usbeehive-capture`, then
  `./target/debug/usbeehive --sysfs-root /tmp/usbeehive-capture`

## Adding a new sysfs scenario

1. Build the desired tree with `tests/fixture_builder.rs` helpers
   (`UsbDeviceFixture`, `write_typec_port`, `write_typec_cable`,
   `write_pd_port`, `write_usb_netdev`).
2. Construct a `DeviceManager::with_sysfs(Sysfs::with_root(path))`.
3. Assert against `mgr.snapshot()` — `usb_devices`, `typec_ports`,
   `pd_ports`, or the rendered `summaries`.
4. If the scenario changes or pins visible output, add a golden scenario:
   one `#[test]` fn in `tests/golden.rs` with a doc comment naming the
   real-world case it models, add its name to `SCENARIOS`, then generate
   and review its files with `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test
   golden`.

**From a real machine:** `usbeehive --capture-sysfs DIR` copies the sysfs
attributes usbeehive reads (USB devices, Type-C, USB PD, UCSI power supply,
system batteries and AC supplies, Thunderbolt; never a `scope=Device`
supply such as a Bluetooth mouse battery) into a replayable tree and writes `DIR/usbeehive-reference.json`
next to it. It leaves out `class/net` (a name can embed a MAC address) and
`class/drm` (an EDID carries a serial number), so a replay has no network
facts, no display entries and no verdict of either. Serial numbers,
Thunderbolt identifiers and a Thunderbolt peer's hostname are stripped, a
USB interface is copied by whitelist (a printer's `ieee1284_id` holds its
serial) and USB BOS Container IDs are zeroed; `DIR` must be missing or empty. Replay with
`usbeehive --sysfs-root DIR`. The replay lacks `product_db` model names
(the udev hwdb only resolves real `/sys` paths), shows blank USB serials
and has no `usb_bos_container_id`. Review a capture for personal data
(device names, unusual strings) before committing any of it as a fixture.

## Adding a Devices6 section or verdict family

The Phase 3 seams make each feature phase mostly additive (D-03, D-23):

- **Section:** one `src/dbus/v6/<section>.rs` with a builder
  `fn(&DeviceSummary, &BuildContext) -> Option<(&'static str, SectionMap)>`,
  plus one line in `SECTION_BUILDERS` and one name in `FEATURES` (both in
  `src/dbus/v6.rs`). Every enum goes through an explicit `match` to its
  spec section 4 token: an empty or absent fact publishes no key, any other
  unmapped value publishes `unknown`, never the raw string.
- **Verdict family:** its `Family` variant already exists in
  `src/verdict.rs`; its producer fn is listed in `PRODUCERS`, plus
  `verdict:<family>` in `FEATURES`. Devices6 needs no other edit.
  `data_link` and `cable_trust` have their producer in their own module
  (`datalink::producer`, `trust::producer`); the other six are private
  functions in `src/verdict.rs`. A new family with more than a few lines
  goes into its own module.
- **New entry kind:** Devices5 membership goes through
  `summary::is_devices5_id` (the single filter every Devices5 list, count,
  JSON snapshot and signal plan uses); an entry kind added after Devices5
  froze (like `tb:` and `drm:`) must return `false` there.
- **Runtime feature:** a capability that depends on what the daemon loaded
  (`usb_ids`, `cable_fingerprints`) is appended by `runtime_features` in
  `src/dbus/v6.rs`; `FEATURES` stays static.
- **Cross-device fact:** one field on `BuildContext`
  (`src/summary/context.rs`, `#[non_exhaustive]`), filled in
  `sysfs/manager.rs`, read in `from_usb_device_in` / `from_typec_port_in`;
  whole-snapshot indexes go into `topology.rs`.
- **New uevent subsystem:** one entry in `HOTPLUG_SUBSYSTEMS`
  (`src/watch.rs`), which both `usbeehived` and `--watch` follow.
- **Devices5 is frozen:** never add to `DEVICES5_PROPERTY_KEYS`, and never
  edit `tests/dbus_interface.rs` or a Devices5 doc comment (they render
  into its pinned introspection XML).

## Release

Published to crates.io (`usbeehive`) and tagged on GitHub. `version` in
`Cargo.toml` follows SemVer; tags are `vX.Y.Z`.

**Dependencies first.** Before the gate, run `cargo update --dry-run --verbose`
and remind the maintainer what it would update and which packages stay behind
(the MSRV-aware resolver holds back versions whose `rust-version` exceeds 1.89;
raising the MSRV is the maintainer's call). Update
on approval, then run the gate below against the new `Cargo.lock`. A yanked
package in the lock (`cargo publish --dry-run` warns about it) is always
updated.

**Pre-release gate: run `scripts/gate.sh` and pass it before committing the
version bump.** It checks formatting, clippy, tests and rustdoc over every
feature set, the daemon build without the CLI, and the MSRV build. CI runs
the same feature sets in parallel jobs, so change both together. On a format
diff, run `cargo fmt --all` and re-stage.

Then:

1. Bump `version` in `Cargo.toml`; refresh `Cargo.lock` (`cargo check`).
2. Move the `## [Unreleased]` CHANGELOG section to `## [X.Y.Z] - YYYY-MM-DD`
   and update the reference links at the bottom.
3. Commit `Release X.Y.Z — <summary>`.
4. Annotated tag: `git tag -a vX.Y.Z`.
5. `cargo publish` — run `cargo publish --dry-run` first; publishing is
   irreversible (you can only yank, never replace a version).
6. `git push origin master && git push origin vX.Y.Z` (the tag triggers
   `.github/workflows/release.yml`).
