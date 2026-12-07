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
│   ├── summary.rs                      # DeviceSummary              ← always
│   ├── usbclass.rs / vendor.rs         # lookup tables              ← always
│   ├── sysfs/                          ← #[cfg(feature = "sysfs")]
│   │   ├── mod.rs / reader.rs          # Sysfs handle + read helpers
│   │   ├── usb.rs / typec.rs / power.rs # impl Sysfs::*
│   │   ├── manager.rs                  # DeviceManager + Snapshot
│   │   ├── capture.rs                  # --capture-sysfs walker
│   │   └── error.rs                    # Error / Result
│   ├── watch.rs                        ← #[cfg(feature = "watch")]
│   ├── dbus.rs                         ← #[cfg(feature = "dbus")]
│   └── bin/usbeehived.rs               # D-Bus daemon  ← gated on `dbus`
├── tests/
│   ├── fixture_builder.rs              # programmatic sysfs-tree builder
│   ├── usb_enumeration.rs              # gated on `sysfs`
│   ├── typec_pd_scenarios.rs           # gated on `sysfs`
│   ├── cli_smoke.rs                    # gated on `cli`
│   ├── capture.rs                      # gated on `cli` (capture round trip)
│   ├── golden.rs + golden/             # gated on `cli` (byte-for-byte output)
│   └── dbus_interface.rs               # gated on `dbus`
├── examples/{decode_cable_vdo,cable_info,list_devices,snapshot_diff,print_changes,dbus_client}.rs
├── CHANGELOG.md / README.md / AGENTS.md
└── .github/workflows/{ci,release}.yml
```

## Features

| Feature | Default | Pulls in | Adds |
|---|---|---|---|
| (none) | always | `serde` | Pure types + decoders + diagnostics |
| `sysfs` | yes | `std::fs` | `/sys` enumeration, `Sysfs`, `DeviceManager` |
| `watch` | yes | `udev`, `libc` | libudev hotplug (`Watcher`, `run_loop`) — implies `sysfs` |
| `cli` | yes | `clap`, `serde_json` | `usbeehive` binary — implies `sysfs` |
| `dbus` | no | `zbus`, `serde_json` | `usbeehive::dbus` module + `usbeehived` daemon publishing `org.usbeehive.Devices5` — implies `watch` |

`watch` and `cli` both transitively enable `sysfs`; `dbus` enables `watch`
(and therefore `sysfs`). Pure-decoder consumers go
`default-features = false` and get a `serde`-only build.

## Code conventions

- Rust 2021 edition, MSRV 1.85 (driven by transitive `clap_lex` requiring
  edition 2024). Crate-level `#![warn(missing_docs)]`,
  `#![deny(unsafe_code)]` (the watch module re-allows unsafe locally to
  call `libc::poll` / `libc::signal`).
  `Cargo.toml` sets `resolver = "3"`, so lock updates prefer dependency
  versions whose `rust-version` fits 1.85. Check every `Cargo.lock` change
  with `cargo +1.85 build --locked --all-features`: the daemon's zbus /
  zvariant family is what drifts past the MSRV, and a default-feature build
  does not compile it.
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
```

### Golden output tests

`tests/golden.rs` renders every fixture scenario through the real
`usbeehive` binary (default tree, `--list`, `--json`) plus an in-process
model snapshot (`mgr.devices()`, the D-Bus `SnapshotJson` payload), and
compares each byte for byte with `tests/golden/{scenario}.{view}`
(`tree.txt`, `list.txt`, `json`, `model.json`; hostile-string scenarios also
pin `list-raw.txt` and `json-raw.json`).

Goldens are host-independent because the CLI runs with a cleared
environment and usbeehive reads no host database on a fixture root: vendor
names come from the compiled-in `vendor.rs` table, and the udev hwdb lookup
behind `product_db` fails on a non-`/sys` path (the `model.json` goldens pin
it empty). The harness also sets `USBEEHIVE_USB_IDS` to the pinned
`tests/golden/usb.ids`, which nothing reads yet: it is the pin for the
planned `usb.ids` reader (LINK-07). Normalization then makes the fixture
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
   `write_pd_port`).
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
Thunderbolt) into a replayable tree and writes `DIR/usbeehive-reference.json`
next to it. Serial numbers and Thunderbolt identifiers are stripped and
USB BOS Container IDs zeroed; `DIR` must be missing or empty. Replay with
`usbeehive --sysfs-root DIR`. The replay lacks `product_db` model names
(the udev hwdb only resolves real `/sys` paths), shows blank USB serials
and has no `usb_bos_container_id`. Review a capture for personal data
(device names, unusual strings) before committing any of it as a fixture.

## Key files

| File | Purpose |
|---|---|
| `src/pd.rs` | USB-PD VDO bit-field decoders |
| `src/bos.rs` | USB BOS descriptor decoder + `DataRateAssessment` (capability vs negotiated link speed) |
| `src/diagnostic.rs` | Charging-bottleneck classifier |
| `src/summary.rs` | Plain-English `DeviceSummary` |
| `src/sysfs/reader.rs` | `Sysfs` handle + `read_attr` / `read_int` / `read_hex` |
| `src/sysfs/manager.rs` | `DeviceManager` + `Snapshot` |
| `src/sysfs/capture.rs` | `Sysfs::capture_into` — whitelisted, serial-free copy of a sysfs tree (`--capture-sysfs`) |
| `src/watch.rs` | `Watcher` + `run_loop` |
| `src/dbus.rs` | `org.usbeehive.Devices5` interface + `DeviceEntry` / `PdoEntry` / `DiagnosticEntry` wire types |
| `src/bin/usbeehived.rs` | D-Bus daemon entrypoint (zbus + hot-plug thread) |
| `src/output.rs` | CLI text + JSON rendering |
| `src/main.rs` | CLI parser + dispatch |
| `tests/fixture_builder.rs` | Programmatic sysfs-tree builder |
| `tests/golden.rs` + `tests/golden/` | Byte-for-byte golden output tests and their committed views |

## Release

Published to crates.io (`usbeehive`) and tagged on GitHub. `version` in
`Cargo.toml` follows SemVer; tags are `vX.Y.Z`.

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
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps     # rustdoc gate (CI: docs)
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features  # rustdoc incl. src/dbus.rs (CI: docs)
cargo +1.85 build --locked --all-features          # MSRV incl. the daemon's zbus family (CI: msrv)
```

The two `cargo doc` lines were added after v0.12.0 shipped with a red `docs`
job: a public doc comment linked to a private const, which neither clippy nor
the test suite catches. CI's `docs` job now runs both rustdoc lines and the
`msrv` job builds `--locked --all-features` on 1.85, so the daemon is covered
there. CI's clippy still runs default features only: the all-features clippy
line above is the only lint of `src/dbus.rs` and `usbeehived`.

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
