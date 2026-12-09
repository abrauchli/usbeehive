# usbeehive — Agent Guidelines

## Project overview

usbeehive is a Linux port of [WhatCable](https://github.com/darrylmorley/whatcable)
(macOS) by Darryl Morley — a CLI tool, and a Rust library, that show USB
device and USB-C cable information by reading Linux sysfs.

This repository is a Rust rewrite of the original C++ / CMake
implementation, organised as a single Cargo crate with feature-gated
layers.

> Previously published on crates.io as `whatcable`; renamed to
> `usbeehive` at the original author's request. See CHANGELOG entry
> for 0.5.0.

## Layout

```
usbeehive/
├── Cargo.toml                          # one package
├── src/
│   ├── lib.rs                          # public re-exports + module roots
│   ├── main.rs                         # CLI entry (gated on `cli` feature)
│   ├── output.rs                       # CLI text / JSON rendering
│   ├── bos.rs                          # USB BOS descriptor decoder ← always
│   ├── pd.rs                           # USB-PD VDO decoders        ← always
│   ├── usb.rs                          # UsbDevice / UsbInterface   ← always
│   ├── typec.rs                        # TypeCPort / Cable / …      ← always
│   ├── power.rs                        # PowerDataObject / Port     ← always
│   ├── cable.rs                        # CableInfo                  ← always
│   ├── diagnostic.rs                   # ChargingDiagnostic         ← always
│   ├── battery.rs                      # BatteryState, BatteryHold  ← always
│   ├── thunderbolt.rs                  # Thunderbolt / USB4 types   ← always
│   ├── topology.rs                     # Topology: hub chains, hub depth, joins ← always
│   ├── verdict.rs                      # verdict envelope, Family, PRODUCERS ← always
│   ├── net.rs                          # NetAdapter, pick_for_usb, refresh timer ← always
│   ├── net/ethtool.rs                  # pure genetlink LINKMODES codec ← always
│   ├── display.rs                      # DisplayInfo, DrmConnector, LiveMode ← always
│   ├── edid/                           # pure EDID parsers ported from WhatCable ← always
│   │                                   #   (edid-decode lineage, attribution headers)
│   ├── datalink.rs                     # per-port data-link verdict  ← always
│   ├── trust.rs                        # graded cable trust report  ← always
│   ├── emarker_silicon.rs              # e-marker chip-maker VIDs   ← always
│   ├── fault.rs                        # FaultTracker, FaultHint, over-current notes ← always
│   ├── sources.rs                      # fact sources (Source, LABELED_KEYS) ← always
│   ├── report.rs                       # --report Markdown + issue URL ← always
│   ├── text.rs                         # escaping of device strings ← always
│   ├── summary/                        # DeviceSummary              ← always
│   │   ├── mod.rs                      # DeviceSummary, DeviceClass, PowerRole
│   │   ├── usb.rs / typec.rs           # from_usb_device_in / from_typec_port_in
│   │   ├── thunderbolt.rs              # from_thunderbolt_router_in (tb: entries)
│   │   └── context.rs                  # BuildContext (non_exhaustive)
│   ├── usbclass.rs / vendor.rs         # lookup tables              ← always
│   ├── usbids.rs                       # system usb.ids reader, NameDb ← always
│   ├── fingerprints.rs                 # user cable fingerprints file ← always (parse: cli/dbus)
│   ├── sysfs/                          ← #[cfg(feature = "sysfs")]
│   │   ├── mod.rs / reader.rs          # Sysfs handle + read helpers
│   │   ├── usb.rs / typec.rs / power.rs / thunderbolt.rs # impl Sysfs::*
│   │   ├── net.rs                      # Sysfs::usb_net_adapters (class/net)
│   │   ├── ethtool.rs                  # rustix netlink probe ← #[cfg(feature = "ethtool")]
│   │   ├── battery.rs                  # Sysfs::power_supplies (system battery, AC)
│   │   ├── drm.rs                      # Sysfs::drm_connectors (class/drm)
│   │   ├── kms.rs                      # live mode over KMS ioctls ← #[cfg(feature = "drm")]
│   │   ├── manager.rs                  # DeviceManager + Snapshot + SnapshotDiff
│   │   ├── capture.rs                  # --capture-sysfs walker
│   │   └── error.rs                    # Error / Result
│   ├── watch.rs                        ← #[cfg(feature = "watch")]
│   ├── resume.rs                       # suspend detection (BOOTTIME vs MONOTONIC) ← #[cfg(feature = "watch")]
│   ├── dbus/                           ← #[cfg(feature = "dbus")]
│   │   ├── mod.rs                      # module docs, BUS_NAME, OBJECT_PATH
│   │   ├── state.rs                    # State shared by both interfaces
│   │   ├── v5.rs                       # org.usbeehive.Devices5 (deprecated, frozen)
│   │   ├── v6.rs                       # org.usbeehive.Devices6, SECTION_BUILDERS, FEATURES
│   │   ├── v6/                         # one file per Devices6 section (network.rs, battery.rs, sources.rs, …)
│   │   ├── emit.rs                     # pure signal planning + send
│   │   └── group.rs                    # pure event grouping and reconnected pairing
│   └── bin/usbeehived.rs               # D-Bus daemon  ← gated on `dbus`
├── tests/
│   ├── fixture_builder.rs              # programmatic sysfs-tree builder
│   ├── usb_enumeration.rs              # gated on `sysfs`
│   ├── typec_pd_scenarios.rs           # gated on `sysfs`
│   ├── net_adapters.rs                 # gated on `sysfs` (USB Ethernet join)
│   ├── battery_scenarios.rs            # gated on `sysfs` (+ `dbus` modules)
│   ├── cli_smoke.rs                    # gated on `cli`
│   ├── capture.rs                      # gated on `cli` (capture round trip)
│   ├── golden.rs + golden/             # gated on `cli` (byte-for-byte output)
│   ├── dbus_interface.rs               # gated on `dbus` (Devices5; frozen, never edit)
│   ├── dbus_v6_interface.rs            # gated on `dbus` (Devices6)
│   └── live_events.rs                  # gated on `dbus` (LIVE-01/02 grouping, reconnected, fault, resume)
├── scripts/dbus-smoke.sh               # live daemon on a private bus (dbus-run-session + gdbus)
├── examples/{decode_cable_vdo,cable_info,list_devices,snapshot_diff,print_changes,dbus_client}.rs
├── CHANGELOG.md / README.md / AGENTS.md / THIRD_PARTY_NOTICES.md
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
cargo test                                         # full suite, requires libudev-dev
cargo test --no-default-features                   # decoders only, no libudev
cargo test --no-default-features --features dbus   # daemon + D-Bus interface paths
cargo test --features drm                          # KMS live-mode code (layouts, refresh math)
```

### Golden output tests

`tests/golden.rs` renders every fixture scenario through the real
`usbeehive` binary (default tree, `--list`, `--json`) plus an in-process
model snapshot (`mgr.devices()` without display entries, the Devices5
`SnapshotJson` payload; `cargo test --features dbus --test golden` checks
it against the real Devices5 filter), and
compares each byte for byte with `tests/golden/{scenario}.{view}`
(`tree.txt`, `list.txt`, `json`, `model.json`; hostile-string scenarios also
pin `list-raw.txt` and `json-raw.json`).

Goldens are host-independent because no view reads a host database. The
CLI runs with `--color always` (its stdout is a pipe, where auto renders
plain, so the flag is what lets the formatter's codes reach the
normalizer; the `piped` test pins the plain output: no ESC byte, the
committed golden minus its tags), a cleared environment and
`USBEEHIVE_USB_IDS` set to the pinned `tests/golden/usb.ids`, so its `usb.ids` reader (`src/usbids.rs`)
finds that file and never the host's; the in-process model snapshot gets the
same file through `DeviceManager::with_usb_ids` (the library default,
`DeviceManager::with_sysfs`, reads no name file at all). Names missing from
the pinned file come from the compiled-in `vendor.rs` table, and the udev
hwdb lookup behind `product_db` fails on a non-`/sys` path (the `model.json`
goldens pin it empty). `model.json` is the Devices5 `SnapshotJson` payload:
Devices5 entries only (Thunderbolt `tb:` and display `drm:` entries are
filtered out) and
Devices5 strings only, so `usb.ids` names never reach it. The cable
fingerprints reader is pinned the same way: the CLI gets
`USBEEHIVE_CABLE_FINGERPRINTS` set to the synthetic
`tests/golden/cable-fingerprints.json` (invented values, no USB-IF data)
and the model snapshot gets it through `DeviceManager::with_fingerprints`;
both pinned inputs are listed in `INPUT_FILES`. Normalization then makes the fixture
root `<ROOT>` and the crate version `<VERSION>`; the formatter's own color
codes become readable tags (`⟨yellow⟩`, `⟨/⟩`); any other control or bidi
character from a device becomes a visible `⟦U+XXXX⟧` marker.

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
(never your session bus) and checks with `gdbus` that both interfaces are
served, `Generation` reaches 1, both `ListDevices` answer and `GetDevice`
on an unknown id fails with `org.usbeehive.Error.NoSuchDevice`. It reads
the host's real `/sys`, so it asserts shapes, not device counts. Run it
after any change to `src/dbus/` or `src/bin/usbeehived.rs`.

Manual smoke tests:

- `./target/debug/usbeehive`
- `./target/debug/usbeehive --json`
- `./target/debug/usbeehive --watch`     (requires `watch` feature)
- `./target/debug/usbeehive --sysfs-root tests/fixture-root`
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
next to it. Serial numbers and Thunderbolt identifiers are stripped and
USB BOS Container IDs zeroed; `DIR` must be missing or empty. Replay with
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
  `src/verdict.rs`; the producer fn lives in the family's own module
  (`datalink::producer`, `trust::producer`) and is listed in `PRODUCERS`,
  plus `verdict:<family>` in `FEATURES`. Devices6 needs no other edit.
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

## Key files

| File | Purpose |
|---|---|
| `src/pd.rs` | USB-PD VDO bit-field decoders |
| `src/bos.rs` | USB BOS descriptor decoder + `DataRateAssessment` (capability vs negotiated link speed) |
| `src/diagnostic.rs` | Charging-bottleneck classifier, battery-aware `CHARGING_RULES`; a battery discharging while the port's UCSI supply is online and every `Mains` supply reads offline (`BuildContext::mains_online` -> `ChargingInputs::mains_offline`) gets the on-battery warning ahead of limit and paused |
| `src/battery.rs` | System battery model (`BatteryState`, `PowerSupplies`) and the 5 s on-battery `BatteryHold` |
| `src/sysfs/battery.rs` | `Sysfs::power_supplies`: batteries and AC supplies by `type` and `scope` |
| `src/summary/` | Plain-English `DeviceSummary`: `usb.rs` / `typec.rs` builders, `context.rs` `BuildContext`; `typec.rs` infers the active PDO from the UCSI voltage unless a charging battery that only this port can feed proves that reading wrong, or the reading sits on vSafe5V while the charger offers 9 V or more to a battery sink (either kept distrusted while it reads the same and no other feed appears); a port without USB PD (`power_operation_mode` default, 1.5A, 3.0A) has no contract; `ucsi_contract_trust` is the one publish gate (Devices6 power, sources, verdict facts), `distrusted_ucsi_reading` only feeds the latch |
| `src/topology.rs` | `Topology`: USB hub chains, `hub_depth`, `parent_id`, Type-C / PD / USB joins, Thunderbolt routes |
| `src/verdict.rs` | Generic verdict envelope (`Family`, `Severity`, `Culprit`, `VerdictRef`) and the `PRODUCERS` table |
| `src/net.rs` + `src/net/ethtool.rs` | `NetAdapter` model, adapter pick, daemon refresh interval; pure genetlink link-mode codec |
| `src/sysfs/net.rs` + `src/sysfs/ethtool.rs` | `Sysfs::usb_net_adapters` (`/sys/class/net` join to USB); the `ethtool` socket probe, run only when `Sysfs::is_live` |
| `src/datalink.rs` | Per-port data-link verdict: host, cable, hub and device ceilings against the active rate (USB and Thunderbolt) |
| `src/trust.rs` | Graded cable trust (`TrustReport`, `grade`): state, note / warning flags, proven by link or contract, `cable_trust` producer |
| `src/emarker_silicon.rs` | E-marker chip makers' factory VIDs ("e-marker chip by X") |
| `src/usbids.rs` | System `usb.ids` search order, parser and capped loader; `NameDb`, `VendorSource` |
| `src/fingerprints.rs` | Optional user-fetched cable fingerprints file: path order, tolerant JSON parse, lookup |
| `src/summary/thunderbolt.rs` | `tb:<route>` entries for Thunderbolt / USB4 routers and XDomain peers |
| `src/fault.rs` | `FaultTracker`: per-location over-current counts, `OVER_CURRENT_*` and Type-C partner uevent notes (`FaultNote`), re-enumerations under a Type-C partner, `FaultHint` |
| `src/sources.rs` | Fact sources: `Source` (spec 4.21 tokens and CLI tags), `LABELED_KEYS`, `sources_for` (one summary's labeled facts) |
| `src/report.rs` | `usbeehive --report`: `cable_report` builds a `Report` (Markdown plus a pre-filled issue URL capped at `MAX_URL_LEN`) |
| `src/text.rs` | `escape_controls`: C0/C1 controls and bidi marks in device strings as `\u{HEX}`, for the CLI text views and the cable report |
| `src/resume.rs` | `ResumeDetector` + `sample`: suspend from the CLOCK_BOOTTIME / CLOCK_MONOTONIC gap (`SUSPEND_GAP`, `RESUME_SETTLE`) |
| `src/sysfs/reader.rs` | `Sysfs` handle + `read_attr` / `read_int` / `read_hex` / `read_bracketed` / `resolve_link` |
| `src/sysfs/manager.rs` | `DeviceManager` (`refresh`, `refresh_with_hold`) + `Snapshot` + `SnapshotDiff` fingerprints |
| `src/sysfs/capture.rs` | `Sysfs::capture_into` — whitelisted, serial-free copy of a sysfs tree (`--capture-sysfs`) |
| `src/watch.rs` | `Watcher` + `run_loop` / `run_loop_with` (`WatchConfig`, `Debounce`) |
| `src/dbus/mod.rs` | D-Bus module docs (both interfaces), `BUS_NAME`, `OBJECT_PATH` |
| `src/dbus/v5.rs` | `org.usbeehive.Devices5` (deprecated, frozen) + `DeviceEntry` / `PdoEntry` / `DiagnosticEntry` wire types, `DEVICES5_PROPERTY_KEYS` |
| `src/dbus/v6.rs` + `src/dbus/v6/` | `org.usbeehive.Devices6`: `Entry`, `SECTION_BUILDERS`, `FEATURES`, one file per section (`v6/battery.rs`: the `battery` section; `v6/sources.rs`: the `sources` section) |
| `src/dbus/emit.rs` | Pure signal planning (`plan_v5`, `plan_v6`) and `send` |
| `src/dbus/group.rs` | Pure grouping under the topmost changed ancestor, `reconnected` pairing by location key |
| `src/dbus/state.rs` | `State` shared by both interfaces (`Generation`, verdict `since`, `resumed`; enables fault tracking, samples the suspend clocks on every refresh) |
| `src/bin/usbeehived.rs` | D-Bus daemon entrypoint (zbus + hot-plug thread) |
| `src/output.rs` | CLI text + JSON rendering; color gating (`ColorChoice`, `color_enabled`: terminal, `NO_COLOR`, `CLICOLOR_FORCE`, `--color`), plain output = colored render minus `FORMATTER_SGR` |
| `src/main.rs` | CLI parser + dispatch |
| `tests/fixture_builder.rs` | Programmatic sysfs-tree builder |
| `tests/golden.rs` + `tests/golden/` | Byte-for-byte golden output tests and their committed views |
| `tests/dbus_v6_interface.rs` | Devices6 entries, sections, verdicts and signal plans on fixtures |
| `tests/battery_scenarios.rs` | Power-supply reader, battery verdicts, the on-battery hold, capacity-free fingerprints |
| `tests/live_events.rs` | LIVE-01/02 scenarios: dock grouping, `reconnected`, `resume`, fault hints over real `State` refreshes |
| `scripts/dbus-smoke.sh` | Live-bus smoke test of both interfaces |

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

**Pre-release gate — ALWAYS run and pass these before committing the version
bump.** The CI `lint` job runs the first two and will fail the push otherwise
(`cargo publish` itself does *not* check formatting, so a release can ship
green while master CI goes red — exactly what happened with v0.11.0):

```bash
cargo fmt --all --check                            # rustfmt gate (CI: lint)
cargo clippy --all-targets -- -D warnings          # clippy gate (CI: lint, default features)
cargo clippy --all-targets --all-features -- -D warnings  # also lint the dbus/daemon code (CI's default-feature clippy skips it)
cargo test                                         # full suite (includes the golden tests)
cargo test --no-default-features                   # pure-decoder build
cargo test --no-default-features --features dbus   # daemon + DeviceChanged signal paths
cargo test --features ethtool                      # link-mode probe + goldens unchanged with it
cargo test --features drm                          # KMS live-mode code (CI: test matrix)
cargo clippy --all-targets --features drm -- -D warnings  # lint the drm code with its tests (CI: lint)
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps     # rustdoc gate (CI: docs)
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features  # rustdoc incl. src/dbus/ (CI: docs)
cargo +1.89 build --locked --all-features          # MSRV incl. the daemon's zbus family (CI: msrv)
```

The two `cargo doc` lines were added after v0.12.0 shipped with a red `docs`
job: a public doc comment linked to a private const, which neither clippy nor
the test suite catches. CI's `docs` job now runs both rustdoc lines and the
`msrv` job builds `--locked --all-features` on 1.89, so the daemon is covered
there. CI's clippy still runs default features only: the all-features clippy
line above is the only lint of `src/dbus/` and `usbeehived`.

If `cargo fmt --all --check` reports a diff, run `cargo fmt --all` and
re-stage before committing.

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
