---
phase: 05-thunderbolt-link-data-link-verdict-and-cable-trust
plan: 05
subsystem: names
status: complete
tags: [usb-ids, vendor-source, xid, fingerprints, devices6, cli, goldens, docs, release-gate]
requires: ["05-04"]
provides:
  - "src/usbids.rs: UsbIds, parse, load (8 MiB cap, regular files only), usb_ids_path (D-17 order), VendorSource, VendorName, NameDb"
  - "src/fingerprints.rs: Fingerprint, Fingerprints::lookup, parse/load (cli or dbus feature; 4 MiB, 128-char caps), fingerprints_path (D-19 order)"
  - "DeviceManager::{with_usb_ids, with_fingerprints, with_system_names, names}, build_summaries_with, BuildContext.names / vendor_name"
  - "DeviceSummary.vendor_db, CableInfo.{vendor_db, fingerprint_name} (all serde-skipped)"
  - "Devices6 identity.vendor_source, identity.xid, cable.vendor_source, cable.fingerprint_name; dbus::v6::runtime_features (usb_ids, cable_fingerprints)"
  - "CLI: usb.ids name after VID:PID (list view), 'Cable claimed XID 0x…', 'Cable fingerprint: …'"
  - "Goldens xid_claims and cable_fingerprint_match; synthetic tests/golden/cable-fingerprints.json"
  - "CHANGELOG [Unreleased] Phase 5 entry, README/AGENTS.md updates, spec 4.47 epr_contradiction"
affects: []
tech-stack:
  added: []
  patterns:
    - "Name databases are held by the DeviceManager (no process-global cache) and reach the builders through BuildContext.names"
    - "Environment-driven paths resolve through injected env/exists closures, so tests never call set_var"
key-files:
  created:
    - src/usbids.rs
    - src/fingerprints.rs
    - tests/golden/cable-fingerprints.json
    - tests/golden/xid_claims.{tree.txt,list.txt,json,model.json}
    - tests/golden/cable_fingerprint_match.{tree.txt,list.txt,json,model.json}
  modified:
    - src/lib.rs
    - src/summary/context.rs
    - src/summary/mod.rs
    - src/summary/usb.rs
    - src/summary/typec.rs
    - src/summary/thunderbolt.rs
    - src/cable.rs
    - src/trust.rs
    - src/sysfs/manager.rs
    - src/main.rs
    - src/bin/usbeehived.rs
    - src/output.rs
    - src/dbus/v6.rs
    - src/dbus/v6/identity.rs
    - src/dbus/v6/cable.rs
    - tests/golden.rs
    - tests/golden/usb.ids
    - tests/golden/{altmode_dp_active_tb_advertised,dfp_host_partner,power_brick_partner}.list.txt
    - tests/dbus_v6_interface.rs
    - AGENTS.md
    - README.md
    - CHANGELOG.md
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
decisions:
  - "An explicitly set $USBEEHIVE_USB_IDS is the only usb.ids candidate: a missing file gives no usb.ids, never a host fallback (keeps goldens host-independent)"
  - "XID claims are pinned in a new golden scenario (xid_claims) instead of editing dfp_host_partner / epr_charger_epr_cable, whose Devices5 model.json would change"
  - "CLI wording: 'Cable claimed XID 0x5678' and 'Cable fingerprint: NAME', matching the other 'Cable …' lines"
  - "Fingerprint rows accept numbers or \"0x\" hex strings; an xid of 0 constrains nothing; a row with an XID wins over one without"
  - "A relative XDG_DATA_HOME is ignored (XDG spec), falling back to $HOME/.local/share"
  - "usb.ids vendor names longer than 128 characters are skipped as malformed"
metrics:
  duration: "~35 min"
  completed: 2026-12-08
  tasks: 4
  files: 36
actuals:
  tokens: 26500
  tasks: 4
  commits: 4
plan_head_before: de269fa833901b4393a71196273eab9533868f04
plan_head_after: 9a4cbf9ce96a00a225474a24b95dbfcc3acc08d8
---

# Phase 5 Plan 05: usb.ids vendor names, XID claims, cable fingerprints and the release gate Summary

Vendor names now come from the system `usb.ids` in the D-17 search order, with the built-in table as fallback. The CLI list view and Devices6 show them, Devices6 says where each name came from (`vendor_source`), and Devices5 strings stay byte-identical. A partner's `cert_stat` XID is published as `identity.xid`, and a cable's XID shows in the CLI as a claim. An optional user-fetched fingerprints file names matching cables (`cable.fingerprint_name`) and never changes their trust grade. The CHANGELOG, README, AGENTS.md and spec 4.47 now describe Phase 5, and the release gate passes.

## Tasks

| Task | Name | Commit | Key files |
|------|------|--------|-----------|
| 1 (tracer) | System usb.ids -> NameDb -> summaries -> CLI name and Devices6 identity.vendor_source | 590848b | src/usbids.rs, src/sysfs/manager.rs, src/summary/*, src/dbus/v6/identity.rs, src/output.rs, tests/golden.rs, AGENTS.md |
| 2 | Cable vendor source, usb.ids-aware trust, XID claims, runtime Features usb_ids | 4f9d204 | src/cable.rs, src/summary/typec.rs, src/dbus/v6{,/cable,/identity}.rs, src/output.rs, tests/golden/xid_claims.* |
| 3 | Optional user-fetched cable fingerprints | e85df84 | src/fingerprints.rs, src/usbids.rs, src/sysfs/manager.rs, tests/golden/cable-fingerprints.json, tests/golden/cable_fingerprint_match.* |
| 4 | Docs and release gate | 9a4cbf9 | CHANGELOG.md, README.md, AGENTS.md, .planning/specs/DBUS-V6-DESIGN-SPEC.md |

Tracer feedback gate: the verify block is automated only and `human_verify_mode` is the default. After Task 1 I re-ran all four verify commands. They passed, and I went on to Tasks 2-4.

## What was built

- **usb.ids (D-17, D-24):**
  - `usbids::parse` reads vendor lines only. It skips tab-led device lines and comments, stops at the first `C ` class line, tolerates CRLF, and keeps the first name of a duplicate VID.
  - `load` checks the metadata before opening, so a FIFO is never opened. It accepts regular files of at most 8 MiB, bounds the read, and replaces invalid UTF-8.
  - `usb_ids_path` takes injected `env` and `exists` closures, so the search order is unit-tested without `set_var`.
  - `NameDb::vendor_name` returns the usb.ids name first (skipping placeholders such as "Unknown" and "... Vendor ID ..."), then the built-in table.
  - The manager holds the table; there is no process-global cache. `new()` and `with_sysfs()` read no name file. The CLI and `usbeehived` call `with_system_names()`.
- **Summaries:** `DeviceSummary.vendor_db` is set as follows:
  - USB: iManufacturer gives `descriptor`, else a NameDb lookup.
  - Type-C partner: a NameDb lookup on the ID Header VID.
  - Thunderbolt: the kernel `vendor_name` gives `kernel`.

  `vendor` and `subtitle` are untouched, so no `model.json` changed. `build_summaries` keeps its signature and delegates to `build_summaries_with` with an empty NameDb.
- **Devices6:**
  - `identity.vendor` comes from `vendor_db`, and `identity.vendor_source` follows spec 4.38 through an explicit match.
  - `identity.xid` is the partner's `vdos[1]` when it is non-zero.
  - `cable.vendor` and `cable.vendor_source` read `usb_ids` or `builtin_table`.
  - `cable.fingerprint_name` is the fingerprints match.
  - `Features` is now `runtime_features(names)`: the static `FEATURES` plus `usb_ids` and `cable_fingerprints` when the daemon loaded those files. The list stays constant for the daemon's lifetime, so `emits_changed_signal = "const"` still holds.
- **Trust (D-14):** `trust::grade` now receives the NameDb lookup, so a VID that only the system usb.ids knows is no longer `vid_unknown`.
- **Fingerprints (D-19, D-23):**
  - The file is a JSON list of `{vid, pid, xid?, name}`. Bad rows are skipped, and a document that is not a list gives an empty table.
  - Caps: 4 MiB per file and 128 characters per name. Files are opened through the same metadata-first reader as usb.ids.
  - A match sets only `CableInfo.fingerprint_name`. The trust state, flags and `vendor_source` are unchanged, as a Devices6 test asserts.
  - JSON parsing is gated on `cli`/`dbus`, and `cargo build --no-default-features` still compiles.
- **CLI:**
  - The list view prints "VID:PID 05ac:12a8 (Apple, Inc.)" only for a usb.ids name; a built-in name is already in the subtitle.
  - New lines "Cable claimed XID 0x5678" and "Cable fingerprint: NAME" in the cable trust block. Every name goes through `term()`.

## Golden diffs (reviewed)

- Task 1: `altmode_dp_active_tb_advertised`, `dfp_host_partner` and `power_brick_partner` `.list.txt` each gain " (Apple, Inc.)" on the partner's VID:PID line. No other view changed and no `model.json` changed. I also rewrote the pinned `tests/golden/usb.ids` header comment, which no longer says "no reader" (comment lines only).
- Task 2: new scenario `xid_claims`. No existing golden changed.
- Task 3: new scenario `cable_fingerprint_match`, which shows the fingerprint line next to an unchanged `vid_unknown` warning, plus the synthetic `cable-fingerprints.json` input (listed in `INPUT_FILES`). No existing golden changed.

## Tests

- `cargo test`: 544 passed, 0 failed
- `cargo test --no-default-features`: 331 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 602 passed, 0 failed
- Release gate, all green:
  - `cargo fmt --all --check`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo clippy --all-targets --all-features -- -D warnings`
  - both `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` lines (default and `--all-features`)
  - `scripts/dbus-smoke.sh` ("dbus-smoke: OK")
  - The MSRV line was not needed: Cargo.toml and Cargo.lock are unchanged.
- Guards, all exit 0:
  - `git diff --quiet f19f754 -- tests/dbus_interface.rs`
  - `git diff --quiet --diff-filter=M f19f754 -- 'tests/golden/*.model.json'`
  - `git diff --quiet f19f754 -- Cargo.toml Cargo.lock`
  - The version is still 0.12.1.
- New tests:
  - usbids.rs: 6 tests (parse, garbage, lossy UTF-8, non-regular and oversized files, path order, NameDb precedence)
  - fingerprints.rs: 4 tests (path order, lookup precedence, tolerant parse, load caps)
  - v6/identity.rs: `vendor_source_follows_the_name_source`
  - v6.rs: `features_add_usb_ids_only_when_loaded`
  - trust.rs: `a_vid_known_to_usb_ids_is_a_known_vendor`
  - dbus_v6_interface: `identity_xid_and_vendor_source`, `xid_zero_publishes_no_key_and_an_unknown_cable_vid_warns`, `fingerprint_match_names_the_cable_and_changes_no_trust`
  - 2 golden scenarios

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Conflict] XID goldens are a new scenario, not edits of existing ones**
- **Found during:** Task 2
- **Issue:** The plan asked for `cert_stat` VDOs in `dfp_host_partner` and `epr_charger_epr_cable`. Their identity VDOs are serialized into the Devices5 `model.json`, so the edit would break the plan's own verification `git diff --quiet --diff-filter=M f19f754 -- 'tests/golden/*.model.json'`.
- **Fix:** I added the new scenario `xid_claims` instead: an Apple host partner with XID 0x1234 behind a Realtek-VID EPR cable with XID 0x5678. As a result, the Task 2 acceptance grep `claimed XID` in `epr_charger_epr_cable.tree.txt` returns 0. The same line is pinned in `xid_claims.tree.txt` (count 1).
- **Commit:** 4f9d204

**2. [Rule 2 - Missing] Fingerprints Features test and Devices6 match test**
- **Issue:** The plan listed the Features and wire behavior but named no test for them.
- **Fix:** I added `fingerprint_match_names_the_cable_and_changes_no_trust` and extended `features_add_usb_ids_only_when_loaded`.
- **Commit:** e85df84

### Notes

- `NameDb::set_usb_ids` and `set_fingerprints` are public setters. The manager needs them, and keeping them `pub(crate)` left them dead in feature builds without `sysfs`. `NameDb::and_fingerprints`, `usb_ids()` and `fingerprints()` are small additive accessors.
- `BuildContext::vendor_name(vid)` is a helper next to the one new D-20 field. With no NameDb attached it falls back to the built-in table.
- The plan's "known vendor via usb.ids" example (0x0BDA) is also in the built-in table. The unit test uses VID 0x1234, which only a usb.ids row names.
- README: "reads three areas" became "reads these areas", and the sysfs table gained the Thunderbolt row. The Caveats now describe the graded trust report and usb.ids names.
- TDD tasks 2 and 3: I wrote the tests in the same edit as the code, so a separate RED commit was not kept.

## Inferred decisions

- An explicitly set `$USBEEHIVE_USB_IDS` that points nowhere yields no usb.ids, with no host fallback.
- usb.ids names over 128 characters are skipped.
- Fingerprint rows:
  - `vid`, `pid` and `xid` accept numbers or `"0x"` strings;
  - `xid: 0` matches any XID;
  - an XID-specific row wins over a generic one;
  - a relative `XDG_DATA_HOME` is ignored.
- CLI wording: "Cable claimed XID 0x…" and "Cable fingerprint: …". The CLI JSON carries neither, since D-22 makes the XID CLI text only.
- The cable vendor line in the CLI ("Cable vendor: Realtek") still comes from the Devices5 `cable_vendor` property, so usb.ids names reach the cable only on Devices6.

## Known Stubs

None.

## Threat Flags

None. The new file reads match T-05-20..T-05-25:
- the paths come from the documented env vars;
- only regular files are read, under size caps;
- parsing is tolerant;
- every CLI name goes through `term()`;
- a fingerprint match is not a trust signal.

## Pending human UAT

- Hardware: a real TB/USB4 chain:
  - route parsing and the `usb4_port<N>/connector` join to the right Type-C port;
  - "Thunderbolt route" under that port;
  - lane and class labels;
  - `blocked_by_security` on an unauthorized device.
- Hardware: e-marked cables on real ports:
  - data-link verdicts (cable, host, hub and device limits);
  - trust states (clean, noted, warned, not_read, proven by link or contract);
  - "e-marker chip by X" silicon names;
  - genuine cables do not raise `reserved_latency`.
- Hardware: daemon live signals on TB hot-plug: `DevicesChanged` and `VerdictChanged` for `tb:` entries, and Devices5 stays silent for them.
- Host: `usbeehive --list` on a machine with `/usr/share/misc/usb.ids` (or hwdata) shows usb.ids names after VID:PID, and Devices6 `Features` lists `usb_ids`.
- Host: a user fingerprints file in `~/.local/share/usbeehive/` names a matching cable, and `Features` lists `cable_fingerprints`.

## Self-Check: PASSED

- Files present: src/usbids.rs, src/fingerprints.rs, tests/golden/cable-fingerprints.json, tests/golden/xid_claims.* (4), tests/golden/cable_fingerprint_match.* (4).
- Commits 590848b, 4f9d204, e85df84 and 9a4cbf9 are ancestors of HEAD.
