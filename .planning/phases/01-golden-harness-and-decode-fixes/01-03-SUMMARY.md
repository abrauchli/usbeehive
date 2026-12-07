---
phase: 01-golden-harness-and-decode-fixes
plan: 03
subsystem: sysfs
tags: [rust, sysfs, capture, fixtures, privacy, cli]
status: complete

requires: []
provides:
  - "Sysfs::capture_into(dest) -> io::Result<CaptureReport> (module usbeehive::sysfs::capture)"
  - "reader::read_link, reader::canonicalize, reader::entries (+ DirEntryInfo, EntryKind)"
  - "CLI flag --capture-sysfs <DIR>, writing DIR/usbeehive-reference.json"
  - "tests/capture.rs integration target (cli feature)"
affects: [01-07, 03, 04, 05, 06, 07, 08, 09]

actuals:
  tokens: 14000
  tasks: 2
  commits: 5
plan_head_before: 6336acb6f848d7f6ebafcf302e54d066fd10e5c8
plan_head_after: ffb534b999e209c87ffb6a035a9725006c2894cd

tech-stack:
  added: []
  patterns:
    - "Capture mirrors canonical /sys/devices paths and recreates class/bus entries as links with the original text"
    - "Absolute in-root link targets: canonicalize the target's parent, keep the basename, write a relative link"
    - "Destination files created with create_new (never overwrite or follow)"

key-files:
  created:
    - src/sysfs/capture.rs
    - tests/capture.rs
  modified:
    - src/sysfs/reader.rs
    - src/sysfs/mod.rs
    - src/sysfs/typec.rs
    - src/main.rs

key-decisions:
  - "Round trip is byte-identical only when no USB serial exists; with one, live and replay JSON differ exactly in usb.serial (blank) and the dropped serial property, by design of the stripping (D-07 vs privacy)"
  - "Thunderbolt `key` (secure-connect key, readable as root) and `boot_acl` (lists unique_ids) are stripped along with unique_id"
  - "A destination inside the source root is refused (InvalidInput); relative links that would resolve above the capture root are skipped"
  - "--capture-sysfs also conflicts with --raw (the reference JSON is rendered without raw attributes)"

requirements-completed: [HARN-04]

duration: 7min
completed: 2026-12-07
---

# Phase 1 Plan 03: sysfs capture command Summary

**`usbeehive --capture-sysfs DIR` copies a whitelisted, serial-free mirror of the sysfs trees usbeehive reads and writes `DIR/usbeehive-reference.json` rendered from that capture; a fixture round trip replays byte-identically and a live dev-box capture of `/sys` replays identically apart from the stripped USB serials.**

## Accomplishments

- `src/sysfs/reader.rs`: `read_link` (raw link text), `canonicalize`, `entries` (no-follow listing, sorted, `DirEntryInfo { path, name, kind }`, `EntryKind { File, Dir, Symlink }`), with unit tests.
- `src/sysfs/capture.rs`: `Sysfs::capture_into` plus `CaptureReport { files, links, skipped, stripped }`. Per-kind whitelist exactly as RESEARCH "Capture design": USB device files minus `serial`, `port` link, interfaces with `driver` and hub ports with `peer`; Type-C files, `identity/`, `{entry}.{digits}` altmodes, `usb_power_delivery` and bus-port children; recursive `pdN` trees (depth bound 6); power supply minus `serial_number` and `POWER_SUPPLY_SERIAL_NUMBER=` lines; Thunderbolt minus `unique_id`, `key`, `boot_acl`. Every read goes through `reader` (the acceptance grep for direct `fs::` reads reports 0, tests included).
- `src/main.rs`: `--capture-sysfs <DIR>` handled before the `Sysfs` handle moves into `DeviceManager`; reference JSON rendered from `Sysfs::with_root(DIR)`; exit 2 on any failure.
- `tests/capture.rs`: one fixture with every whitelist kind (root hubs with peer-linked ports, hub port object, storage device with driver, UCSI port with partner identity/altmode/USB/PD links and cable, PD node, UCSI psy with serial, TB router with unique_id). Five tests: byte-identical round trip plus non-vacuous key checks (`voltageNowUV`, `port.peer_state`, `hub.ports_used`, PDO 65000), round trip with a USB serial (identical after redaction, serial absent from replay), no serial files/lines/values anywhere in the capture, second capture exits 2 and changes nothing, clap conflicts.

## For plan 01-07 (docs)

Help text (`usbeehive --help`):

```
      --capture-sysfs <DIR>
          Copy the sysfs attributes usbeehive reads into DIR (serial numbers stripped) and write DIR/usbeehive-reference.json; replay with --sysfs-root DIR. Uses --sysfs-root as the source when given. DIR must be missing or empty
```

Conflicts with `--watch`, `--json`, `--list`, `--tree`, `--raw`. Stdout stays empty. Stderr on success, one line:

```
Captured {files} files and {links} links into {DIR} ({stripped} identifiers stripped, {skipped} entries skipped). Replay: usbeehive --sysfs-root {DIR} --json
```

Stderr on failure, then exit 2: `usbeehive: cannot capture into {DIR}: {error}` (e.g. `... is not empty`) or `usbeehive: cannot write the reference JSON into {DIR}: {error}`.

Doc notes: the replay JSON lacks `product_db` model names (udev hwdb only resolves real `/sys` paths), so compare against a live run of a `--no-default-features --features cli,sysfs` build. USB `serial` values are blank in the replay. The BOS Container ID stays in `bos_descriptors` (RESEARCH A11).

## Task Commits

1. **Task 1: reader helpers and the whitelist capture walker** - `31c50d5` (feat)
2. **Task 2: --capture-sysfs CLI flag, reference JSON and fixture round-trip test** - `ffb534b` (feat)

The measured `commits: 5` (ledger 6336acb..ffb534b) includes `859607c`, `2baedcd` and `77c7bad` (`docs(02-04)`), concurrent phase-2 commits from the other agent; this plan made 2 code commits.

## Verification

- `cargo test --lib sysfs::capture::` 9 passed; `cargo test --lib sysfs::reader::` 14 passed; `cargo test --test capture` 5 passed.
- Full suites once: `cargo test` 311 passed (10 targets), `--no-default-features` 178 passed, `--no-default-features --features dbus` 294 passed. 0 failed.
- `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo clippy --all-targets --all-features -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`: clean.
- Live smoke on the dev box (`--no-default-features --features cli,sysfs`): `Captured 1045 files and 85 links ... (9 identifiers stripped, 0 entries skipped)`. Replay output equals `usbeehive-reference.json` byte for byte. Live vs replay `--json`: the only diff lines are USB serials; with `serial` blanked and `["serial", …]` pairs dropped (jq), identical. `find C -name serial -o -name serial_number -o -name unique_id` empty. No MAC-like strings in the capture.
- `git diff --quiet c565741 -- tests/dbus_interface.rs`: unchanged. No file under `tests/golden/` modified.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Plan's byte-identical round trip contradicts serial stripping**
- **Found during:** Task 2
- **Issue:** `--json` renders `usb.serial` and a `serial` property, so a capture that strips `serial` can never be byte-identical to a source that has one (the fixture device with a serial, and every live root hub). The plan's live-smoke `diff` would fail on any real machine.
- **Fix:** Two fixture tests instead of one: byte-identical round trip on a fixture without a USB serial; with a serial, live and replay JSON are equal after redacting exactly the serial fields, and the replay carries none. The live smoke compares with the same jq redaction after showing the raw diff is serial lines only.
- **Files modified:** tests/capture.rs
- **Commit:** ffb534b

**2. [Rule 2 - Missing critical] Further write and privacy hardening**
- **Found during:** Task 1
- **Issue:** The whitelist left the Thunderbolt `key` (the secure-connect key, readable when run as root) and `boot_acl` (lists other devices' `unique_id`s); relative links could resolve above the capture root on replay; a destination inside the source root was not refused.
- **Fix:** Strip `key` and `boot_acl`; lexically resolve relative link text and skip escapes; refuse a destination inside the source root (`InvalidInput`); create files with `create_new`.
- **Files modified:** src/sysfs/capture.rs
- **Commit:** 31c50d5

**3. [Rule 3 - Blocking] Shared bus-port matcher**
- `typec::is_bus_port_name` became `pub(super)` so the walker uses the same matcher as `partner_usb_name` (a one-word change in `src/sysfs/typec.rs`, outside the plan's file list). Commit 31c50d5.

**4. `--raw` added to the flag's conflict list** (the reference JSON never includes raw attributes, so accepting `--raw` would mislead). Commit ffb534b.

Tests were written alongside the implementation rather than in a separate RED commit (tdd="true" on the tasks, `workflow.tdd_mode` false).

## Issues Encountered

None.

## Pending human UAT (not blocking)

On the UCSI laptop: `usbeehive --capture-sysfs DIR` then `usbeehive --sysfs-root DIR --json`; confirm Type-C/PD nodes replay.

## Self-Check: PASSED
