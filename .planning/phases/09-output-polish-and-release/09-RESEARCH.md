# Phase 9: Output polish and release - Research

**Researched:** 2026-12-07
**Domain:** Rust CLI/D-Bus output provenance, Markdown report + GitHub issue-form URL, battery thresholds, EDID top mode, golden-test hygiene, release gate
**Confidence:** HIGH (everything below was read in the code or reproduced by an experiment this session, except where tagged `[ASSUMED]` or `[CITED]`)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Source labels (OUT-01)
- **D-01:** One pure module `src/sources.rs` (always compiled) with `Source` enum (the seven tokens of spec 4.21, `Display` = token string) and one function `sources_for(&DeviceSummary) -> BTreeMap<&'static str, Source>` keyed by `section.key`. Text, CLI JSON and the Devices6 `sources` builder all call it, so the three outputs cannot drift. (inferred)
- **D-02:** Labeled set is the spec key-table rows (`cable.max_power_mw`=emarker_claim, `power.charger_max_mw`=charger_claim, `power.requested_mw`=negotiated, `battery.capacity_pct`=measured, `identity.vendor`=descriptor or database by `vendor_source`) plus the facts that follow the same rule: other `cable.*` decoded fields = emarker_claim; `power.pdos`, `power.contract_*` per trust (see D-12); `link.speed_mbps` negotiated; `link.capable_gen`/BOS = descriptor; `identity` names from usb.ids/hwdb/fingerprints = database; `kernel.*` = kernel; network `speed` = negotiated, error counters = measured; display EDID facts = descriptor, live mode = negotiated. A fact is labeled only when it is present. (inferred)
- **D-03:** Devices6 `sources` section: `a{sv}` of `section.key` -> `s` token, omitted when empty; `sources` already in `FEATURES`. Additive.
- **D-04:** Text: a dim trailing bracketed tag on the labeled bullet line, e.g. `Charger max: 65W ⟨dim⟩[charger claim]⟨/⟩`; token words with the underscore replaced by a space. Tags appear in `--list` and the tree; not in `--watch`-specific code (it reuses the renderers). All affected goldens regenerate with the reason "source tag". CLI JSON gets a top-level per-entry `sources` object with the same keys and tokens (additive). (inferred)

#### `--report` (OUT-02)
- **D-05:** New pure module `src/report.rs` (always compiled, unit-testable): `cable_report(&[DeviceSummary]) -> Report { markdown, issue_url }`; `main.rs` adds `--report` (conflicts with `--json --list --tree --watch --raw --capture-sysfs`), prints the Markdown then a final line with the URL, exits 0. It never opens a browser and never does network I/O. (inferred, upstream `CableReport.swift`)
- **D-06:** Content: usbeehive version, kernel from sysfs-free `uname`-less source is skipped (no new facts); per Type-C port with a partner or cable: the e-marker decode, trust state and flags, charger profiles, verdicts, with source tags. Device strings (names, vendor, product) go in fenced code blocks (fence longer than any backtick run in the string). Serials, container ids and anything with `serial` in its key are never included. With no Type-C port data the report says so and the URL still points at the template. (inferred)
- **D-07:** URL: `https://github.com/abrauchli/usbeehive/issues/new?template=cable-report.yml&title=...&body=...`, every value percent-encoded (RFC 3986 unreserved kept), total length capped at 7500 bytes (GitHub rejects ~8 KB); over the cap the body is cut at a line boundary with a final line `(report truncated; paste the full Markdown above)`. Repo URL comes from `env!("CARGO_PKG_REPOSITORY")`. (inferred)
- **D-08:** `.github/ISSUE_TEMPLATE/cable-report.yml` is a GitHub issue form with a required `report` textarea (body id matched by `body=`), cable make/model input, and the host/charger/device inputs; plus `config.yml` is NOT added. (inferred)

#### CHANGELOG and release (WIRE-05, OUT-03)
- **D-09:** CHANGELOG audit: walk `.planning/specs/DBUS-V6-DESIGN-SPEC.md` semantic ledger and every phase SUMMARY for wire/JSON-visible changes, signals (`DevicesChanged`, `VerdictChanged`, `reconnected`, `fault`), sections and keys; add what is missing, then retitle `## [Unreleased]` to `## [0.13.0] - <date>` and add a fresh empty `## [Unreleased]`. Update compare links if the file has them. (inferred)
- **D-10:** Release gate: Cargo.toml and Cargo.lock to 0.13.0 (lock updated by `cargo build`, not hand edit), README/AGENTS version mentions, `SchemaVersion`/`Version` tests that hard-code the version. Run the full AGENTS.md gate plus `scripts/dbus-smoke.sh`. Stop before push/tag/publish. (spec + user order)

#### F1 Devices6 power trust
- **D-11:** The CLI rule (phase 4: battery power above the UCSI contract means the UCSI voltage/current are distrusted) is read from `DeviceSummary`/`PowerSummary` in one place and reused by the Devices6 `power` builder. (inferred)
- **D-12:** When distrusted, `power.contract_mv`, `power.requested_ma` (and derived `requested_mw`) are omitted, and `sources`/`power` publish `power.contract_trusted = false` (additive bool, absent when trusted) so a client can tell "omitted as untrusted" from "not known". Charger-claim keys (`charger_max_mw`, `pdos`) stay. Golden: `lenovo_ucsi_65w_pps` model view. (inferred)

#### F2 Battery restart threshold
- **D-13:** `BatteryState` reads `charge_control_start_threshold` (reader, absent -> None) next to the end threshold. Devices6 `battery.charge_start_threshold_pct` (`y`, additive; design spec key table + CHANGELOG). (spec in task)
- **D-14:** Charging rule: "Charge limit reached" only when capacity >= end threshold. When capacity < end, capacity >= start threshold, AC online and not charging: a hold verdict reading that charging is paused until the battery falls below the start threshold ("Charging resumes below 75%"). Without a start threshold the old behavior applies to capacity >= end only. Goldens for both cases (78/80/75 and the at-limit case). (inferred)

#### F3 Watch subsystems
- **D-15:** `WATCH_SUBSYSTEMS` in `src/main.rs` gains `net`, `drm`, `thunderbolt`, mirroring `DAEMON_SUBSYSTEMS` including its feature gating; one shared constant if the daemon's can be reached from both without a feature clash. (inferred)

#### F4 Spec fix
- **D-16:** DBUS-V6-DESIGN-SPEC 12(c): the `reconnected` group example reads `notable` false. Also fix any other copy of it in the spec. (task)

#### F5 Apple Studio Display EDID
- **D-17:** Investigate `src/edid/` for DisplayID 1.x/2.x extension parsing (type 0x70 block, detailed timing type I-III, Tiled Display Topology 0x12 which Studio Display uses for 5120x2880). If a parsing gap, fix with a unit test and golden diff; if the fixture EDID genuinely lacks the mode, document in the fixture comment and CHANGELOG. (task)

#### F6 Golden trailing blank lines
- **D-18:** Find whether the blank line comes from the renderer (tree/list writes a trailing gap) or the harness. If renderer, end output with no stray blank line; regenerate all affected goldens in one commit with the reason. (task)

#### F7 Cable latency fixtures
- **D-19:** The 16 cable fixtures and 6 battery fixtures that read "Cable trust: warned" only because of reserved latency 0 get a realistic latency (passive 1 m cable: latency field value matching spec, e.g. `1` for <10 ns, 3 m `3`..., active per cable length). Exactly one golden pins the reserved-latency warning (the existing one) plus one additional pin as ordered. Each golden diff is explained in the commit body. (task)

#### F8 Grouping tb:/drm:
- **D-20:** Fix if small: give `tb:` and `drm:` ids a location key in `src/dbus/group.rs` pairing (tb: the router route/domain; drm: the connector name), with unit tests. If it is not small, record as a known limitation in spec and CHANGELOG. (task)

#### Testing
- **D-21:** Targeted test after each task; full suites once per plan; whole gate at the end. Goldens regenerate only with `USBEEHIVE_UPDATE_GOLDEN=1` for explainable diffs. Hardware UAT stays pending (UCSI laptop: F1/F2 values; real display for F5).

### Claude's Discretion
Helper names, exact report prose, tag wording within D-04, plan split.

### Deferred Ideas (OUT OF SCOPE)
- CHG-05 charger hold-back hint, 240 W/EPR rule, Devices5 removal (open user decisions).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| OUT-01 | Output tags each fact by source (e-marker claim, charger claim, measured, database) | "OUT-01 source labels" pattern: labeled-fact table with Devices6 key, source, presence guard and CLI text line; property-key → `section.key` map; `FEATURES` gap; `measured` golden-scan pitfall; golden blast radius |
| OUT-02 | `--report` prints a Markdown cable report and a pre-filled issue URL for usbeehive's own repo (code-fenced, percent-encoded, length-capped, serials stripped) plus an issue template | "`--report`" pattern: upstream `CableReport.swift` shape, GitHub prefills by form field `id` (not `body=`), no `render:` on the report textarea, no `labels=` query param, terminal escaping, report golden view |
| OUT-03 | Release gate from `AGENTS.md` passes, version 0.13.0, CHANGELOG moved from Unreleased | "Release gate" section: every file holding the version, Cargo.lock procedure, compare links, full gate command list, dbus-smoke |
| WIRE-05 | CHANGELOG documents every wire value change and new signal | "CHANGELOG audit" section: measured gap list (the Devices6-only ledger rows of spec section 9 are missing), stale `Added` section list, Phase 9 additions |
</phase_requirements>

## Project Constraints (from AGENTS.md and the user's CLAUDE.md)

The repo has no `CLAUDE.md`; per the user's global instructions `AGENTS.md` is the project instruction file. Directives that bind this phase:

- **Devices5 is frozen:** never add to `DEVICES5_PROPERTY_KEYS`, never edit `tests/dbus_interface.rs` or a Devices5 doc comment (they render into its pinned introspection XML). `DeviceSummary` serialization is the Devices5 `SnapshotJson` payload and the `model.json` golden, so OUT-01 must NOT add a serialized `DeviceSummary` field.
- **Golden rule:** "Any change to CLI text, CLI JSON or the model lands as a reviewed golden diff **in the same commit** as the code that causes it. A golden diff nobody can explain is a regression, not a refresh." Regenerate with `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden`, review `git diff -- tests/golden`, rerun without the variable.
- New golden scenario: one `#[test]` fn in `tests/golden.rs` with a doc comment naming the real-world case, plus its name in `SCENARIOS`.
- All sysfs reads go through `crate::sysfs::reader`; missing attributes give `None`, never panic.
- `#![warn(missing_docs)]`, `#![deny(unsafe_code)]`; rustdoc is gated with `-D warnings` (a public doc comment linking a private item fails the `docs` job: the v0.12.0 incident).
- Ported `src/edid/` files keep their WhatCable / edid-decode header; a new ported file gets a `THIRD_PARTY_NOTICES.md` line (the `every_edid_file_has_an_attribution_header` test enforces the header).
- Devices6 section: one file `src/dbus/v6/<section>.rs`, one line in `SECTION_BUILDERS`, one name in `FEATURES`; every enum through an explicit `match`; an empty fact publishes no key.
- MSRV 1.85; check every `Cargo.lock` change with `cargo +1.85 build --locked --all-features`.
- Run `scripts/dbus-smoke.sh` after any change to `src/dbus/` or `src/bin/usbeehived.rs`.
- Release gate (AGENTS.md "Pre-release gate") must pass before the version-bump commit; then the release steps stop before tag/publish/push (CONTEXT: "No push, tag, publish or release").
- User global: US spelling; conventional commits; path-scoped `git commit -- <paths>` (never `git add -A`); end with a clean `git status`; fix bugs found on the way; never size work in human-pace estimates; `yogi-charging*.json` stay untracked (STATE.md).

## Summary

Phase 9 is mostly plumbing over code that already exists, and every follow-up (F1-F8) was located and, where it is a bug, reproduced. Three facts matter most for planning. First, **the `sources` name is not in `FEATURES` yet** (CONTEXT D-03 assumes it is): `src/dbus/v6.rs:144-168` ends `"display", "verdicts", ... "thunderbolt"` with no `"sources"`, and two integration tests pin that exact list. Second, **the golden suite forbids the word "measured"** (`tests/golden.rs:414-428`, `goldens_never_claim_delivered_or_measured`), so the spec 4.21 token `measured` in CLI JSON `sources` or a text tag `[measured]` fails the suite unless that CHG-04 scan is narrowed in the same commit. Third, **several CONTEXT details conflict with the spec's own rules**: Devices6 forbids the `y` type (spec section 3 rule 1), so `battery.charge_start_threshold_pct` must be `u`; "absent when trusted" for `power.contract_trusted` breaks rule 5 (a known flag is published `true` or `false`); and GitHub prefills an issue form field by its `id`, so the URL needs `report=`, not `body=`.

The follow-ups split cleanly. F1 is a real bug: a probe over the `lenovo_ucsi_65w_pps` fixture shows Devices6 publishing `power.contract_mv = 5000`, `power.requested_ma = 3000` and `power.requested_mw = 15000` while the summary distrusts that reading (`contract_mw = 0`). F5 is **not a parsing gap**: decoding the Studio Display vector shows a DisplayID 1.2 Type I 5120x2880@60 record flagged *preferred* in block 3, plus a 2x1 tiled topology whose composite the parser also builds. The 3840x2160 comes from the Phase 7 D-05a rule ranking only the base block's preferred size. F6 comes from the renderer (`print_text_iter` writes a blank line after every entry; `print_tree` ends its Type-C/Thunderbolt block with one), not the harness. It affects 97 golden files. F8 cannot be "small": a location key that keeps the TB domain or DRM card equals the id itself, so it can never pair two distinct ids. Record it as a known limitation.

**Primary recommendation:** Land the work as sequential plans in the main checkout, ordered so each golden diff has one cause: (1) F6 trailing blank lines, F3, F4, F8 docs; (2) F7 latency fixtures; (3) F1 + F2 power and battery; (4) F5 EDID top mode; (5) OUT-01 sources (module, Devices6 builder, CLI JSON, text tags, golden-scan carve-out); (6) OUT-02 `--report` + issue form; (7) WIRE-05/OUT-03 CHANGELOG audit, docs, version bump and the full gate.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Source provenance of a fact (`sources_for`) | Library model (`src/sources.rs`, always compiled) | — | Pure function over `DeviceSummary`; all three outputs call it (D-01) |
| Devices6 `sources` section | D-Bus daemon (`src/dbus/v6/sources.rs`) | Library | Builder pattern of `SECTION_BUILDERS` |
| Text tags / CLI JSON `sources` | CLI binary (`src/output.rs`) | Library | Output.rs owns English display prose |
| `--report` Markdown + URL | Library (`src/report.rs`, pure) | CLI (`src/main.rs` flag + print) | Unit-testable without the binary; no I/O |
| Issue form | Repo config (`.github/ISSUE_TEMPLATE/cable-report.yml`) | GitHub | Static file |
| UCSI distrust reuse (F1) | Library model (`summary::distrusted_ucsi_reading`) | D-Bus `power` builder | One rule, read in one place (D-11) |
| Battery start threshold (F2) | sysfs reader → `battery` model → `diagnostic` rules | Devices6 `battery` + `verdicts` | Same path as the end threshold |
| Watch subsystems (F3) | Library `watch` module (shared const) | CLI + daemon | Both binaries already depend on `watch` |
| EDID top mode (F5) | Library `edid` (pure) | `display` verdict | Rule lives in `EdidInfo::top_mode` |
| Golden trailing blank (F6) | CLI renderer | Golden files | Source of the blank line |
| Reconnect pairing (F8) | D-Bus `group.rs` (pure) | Spec + CHANGELOG | Known limitation |
| Release | Repo files (Cargo.toml/lock, CHANGELOG, README, AGENTS) | CI | No push/tag/publish this phase |

## Standard Stack

### Core
No new dependency. Everything is built from what `Cargo.toml` already pulls in. [VERIFIED: Cargo.toml:37-49 read this session]

| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| serde / serde_json | 1 (already locked) | CLI JSON `sources` object, report data | Already the JSON layer |
| zbus | 5 (zbus 5.13.2 locked per STATE) | Devices6 `sources` `a{sv}` | Existing D-Bus stack |
| clap | 4 | `--report` flag with `conflicts_with_all` | Existing CLI parser |

### Supporting
| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| (none) | — | Percent-encoding | Hand-write a ~15-line RFC 3986 encoder in `report.rs` (justified under Don't Hand-Roll) |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| hand-written percent-encoder | `percent-encoding` / `url` crates | A new dependency (MSRV and lockfile churn, legitimacy gate) for one trivial, fully specified function; not worth it |
| post-pass filter in `build_entry` for `sources` | builder in `SECTION_BUILDERS` + consistency test | Post-pass guarantees "labeled only when present" on the wire only; CLI JSON could still drift. Use the builder plus a test that every `sources` key exists in its section, over every Devices6 fixture |

**Installation:** none.

## Package Legitimacy Audit

No external package is added by this phase. The legitimacy seam was not run because there is nothing to check.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| (none) | — | — | — | — | — | — |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Architecture Patterns

### System Architecture Diagram

```
/sys (or --sysfs-root) ──► sysfs readers (battery.rs + start threshold, typec, power, drm/EDID…)
                                │
                                ▼
                    DeviceManager::refresh ──► DeviceSummary[] (+ battery, trust, display, verdicts)
                                │                         │
               ┌────────────────┼─────────────────────────┼───────────────────────┐
               ▼                ▼                         ▼                       ▼
   sources::sources_for(s)   report::cable_report(&[s])   dbus::v6::entries      output.rs
   (pure, one source of      (Markdown + issue URL,       SECTION_BUILDERS:      print_text / print_tree /
    truth, section.key →      percent-encoded, capped,    identity…display,      print_json
    Source)                   serial-free)                 + sources (new)        (+ tags, + "sources" obj)
               │                │                         │                       │
               │                ▼                         ▼                       ▼
               │        stdout: Markdown, then URL     D-Bus Devices6         stdout text / JSON
               └──────────────► (all three consumers call sources_for; Devices5 never sees it)
```

### Recommended Project Structure (new and touched files)
```
src/
├── sources.rs            # NEW: Source enum + sources_for (always compiled)
├── report.rs             # NEW: cable_report, Report, percent-encode, fence helper (always compiled)
├── text.rs (optional)    # NEW if `term()` moves into the lib for report.rs reuse
├── lib.rs                # pub mod sources; pub mod report;
├── output.rs             # tags, JSON "sources", F6 blank-line fix
├── main.rs               # --report flag; WATCH_SUBSYSTEMS → shared const (F3)
├── watch.rs              # pub const HOTPLUG_SUBSYSTEMS (F3)
├── battery.rs            # charge_start_threshold_pct (F2)
├── sysfs/battery.rs      # read charge_control_start_threshold (F2)
├── sysfs/manager.rs      # battery_fingerprint gains the start threshold (F2)
├── diagnostic.rs         # hold-band rule (F2)
├── verdict.rs            # new charging code mapping + facts (F2)
├── edid/mod.rs, walker.rs# top_mode native set (F5)
├── dbus/v6.rs            # SECTION_BUILDERS + FEATURES "sources"
├── dbus/v6/sources.rs    # NEW builder
├── dbus/v6/power.rs      # F1 distrust + contract_trusted
├── dbus/v6/battery.rs    # charge_start_threshold_pct
├── dbus/group.rs         # F8 doc (known limitation) + pinning test
└── bin/usbeehived.rs     # DAEMON_SUBSYSTEMS = shared const (F3)
.github/ISSUE_TEMPLATE/cable-report.yml   # NEW
tests/golden.rs, tests/golden/*           # F6/F7/F2/F5/OUT-01/OUT-02 goldens
```

### Pattern 1: OUT-01 source labels, single-source design

**Facts verified this session:**
- `FEATURES` today (`src/dbus/v6.rs:144-168`, verbatim excerpt): `"identity", "link", "topology", "power", "typec", "cable", "trust", "network", "kernel", "battery", "display", "verdicts",` then `#[cfg(feature = "ethtool")] "ethtool",` then the `verdict:*` names and `"thunderbolt"`. **No `"sources"`.** [VERIFIED: src/dbus/v6.rs:144-168]
- `SECTION_BUILDERS` has 11 entries (`identity::identity` … `display::display`), and the unit test asserts `SECTION_BUILDERS.len(), 11`. [VERIFIED: src/dbus/v6.rs:117-129, 534-538]
- Tests that pin the exact `FEATURES` list and must be updated in the same commit: `src/dbus/v6.rs` `features_list_the_populated_sections_and_families`, `tests/dbus_v6_interface.rs:1331-1366` `features_lists_exactly_the_populated_sections_and_families`. `tests/battery_scenarios.rs:1613-1617` asserts `battery` follows `kernel` (unaffected if `sources` goes after `verdicts`). [VERIFIED: files read]
- Spec 4.21 tokens, verbatim: `emarker_claim`, `charger_claim`, `measured`, `negotiated`, `database`, `kernel`, `descriptor`, plus `unknown` "Unmappable". [VERIFIED: DBUS-V6-DESIGN-SPEC.md:579-592]
- Spec key table rows, verbatim: `sources.cable.max_power_mw` → `emarker_claim`; `sources.power.charger_max_mw` → `charger_claim`; `sources.power.requested_mw` → `negotiated`; `sources.battery.capacity_pct` → `measured`; `sources.identity.vendor` → `descriptor` or `database`. [VERIFIED: DBUS-V6-DESIGN-SPEC.md:1112-1117]
- `SectionMap` is a `BTreeMap<String, OwnedValue>` (`src/dbus/v6.rs:48`), so section order on the wire is alphabetical; `FEATURES` order is the only order to choose. Spec 2.3 lists `..., kernel, verdicts, sources`. Put `"sources"` right after `"verdicts"`.
- CLI JSON `serde_json::Map` is the sorted default map (no `preserve_order` feature in Cargo.toml), so a `sources` object prints with sorted keys. [VERIFIED: Cargo.toml:37-40]

**Design (prescriptive):**
1. `src/sources.rs`: `pub enum Source { EmarkerClaim, ChargerClaim, Measured, Negotiated, Database, Kernel, Descriptor }` with `wire_token()` (spec tokens) and `label()` for text. Mark it `#[non_exhaustive]`. `Display` returns the token (D-01).
2. `pub fn sources_for(s: &DeviceSummary) -> BTreeMap<&'static str, Source>`: for every labeled fact, insert the key **only under the same guard the Devices6 builder uses to publish that key**. Mirror each builder's `if`, for example `power.requested_mw` only when `power_role == Sink && power_in_mw > 0` and the UCSI reading is present and trusted (after F1).
3. Devices6: `src/dbus/v6/sources.rs` builder `sources(s, ctx)` → `Some(("sources", map))` of `put(map, key, source.wire_token())`; append to `SECTION_BUILDERS` (len 12, update the test) and `"sources"` to `FEATURES` after `"verdicts"`.
4. Drift guard (required): an integration test in `tests/dbus_v6_interface.rs` that, for every entry of every fixture iface the file already builds, asserts each `sources` key `sec.key` exists as key `key` in section `sec`. This is what makes "a fact is labeled only when present" hold for CLI JSON too, because JSON uses the same map.
5. CLI JSON: in `device_json`, `if !map.is_empty() { obj.insert("sources", ...) }`. Keys are Devices6 `section.key` (D-04 "same keys and tokens"), even where the CLI JSON shape differs (camelCase).
6. Text: tags go after the escaped value, outside `term()`: `{label}: {value} {DIM}[{label}]{RESET}`. Text lines come in two kinds:
   - **Property lines** (`write_property`): map the Devices5 property key to its Devices6 key, then look it up in `sources_for(dev)`. Recommended map (all keys verified in `output.rs:64-131` labels and the v6 builders):

| Devices5 property key (text label) | Devices6 key | Source |
|---|---|---|
| `cable_speed` (Cable speed) | `cable.speed` | emarker_claim |
| `cable_max_current` | `cable.current` | emarker_claim |
| `cable_max_power` | `cable.max_power_mw` | emarker_claim |
| `cable_type` | `cable.type` | emarker_claim, or kernel when `CableInfo.classification` says the kernel's active flag decided (FIX-07) |
| `cable_vendor` | `cable.vendor` | database (VID lookup) |
| `charger_max` | `power.charger_max_mw` | charger_claim |
| `pd_contract` | `power.contract_mv` | negotiated (absent when distrusted, F1) |
| `usb_max_power_ma` | `power.declared_max_ma` | descriptor |
| `usb_capable_speed`, `usb_capable_speed_mbps`, `usb_capable_gen`, `usb_capable_rx_lanes`, `usb_capable_tx_lanes`, `usb_functional_floor_mbps` | `link.capable_speed_mbps`, `link.capable_gen`, `link.capable_rx_lanes`, `link.capable_tx_lanes`, `link.functional_floor_mbps` | descriptor (BOS) |
| `product_db` | `identity.product_db` | database |
| `kernel.quirks` | `kernel.quirks` | kernel |
| `net.speed_mbps`, `net.duplex`, `net.carrier` | `network.speed_mbps`, `network.duplex`, `network.carrier` | negotiated |
| `net.rx_errors`, `net.tx_errors` | `network.rx_errors_count`, `network.tx_errors_count` | measured |
| `net.adapter_max_mbps` | `network.adapter_max_mbps` | kernel (driver-declared link modes) |
| `display.pnp_id`, `display.edid_version`, `display.top_mode` | `display.pnp_id`, `display.edid_version`, `display.max_width_px` | descriptor (EDID) |
| `display.live_mode` | `display.live_width_px` | negotiated |

   - **Typed lines**: the link tier line (`link.speed_mbps`, negotiated); `USB x.y` (`link.usb_version`, descriptor); `VID:PID … (usb.ids name)` (`identity.vendor`, database when the name is shown); `Driver:` (`identity.driver`, kernel; optional); "Charging in: up to NW" uses `power.requested_mw`'s source when present, else `charger_claim`. That fallback is `PowerSummary.power_in_mw` falling back to the active or maximum PDO estimate (`src/summary/typec.rs:519-521`), a charger figure; the text-only fallback reuses the `Source` enum without inventing a Devices6 key. The "Charger profiles:" header gets `power.pdos` (charger_claim).
   - Flag-style property lines, verdict lines, trust lines and the subtitle get no tag.
7. `write_property` gains an `Option<Source>` parameter; the `output.rs` unit tests that call it directly (`render_property_string`, `value_bearing_properties_keep_colon_format`, …) and `json_for_usb_summary_has_expected_keys` need updating.

**Golden blast radius:** every `.json` golden with any labeled fact changes (CLI JSON `sources`), almost every `.list.txt` changes (link speed, USB version, VID:PID lines), and `.tree.txt` changes only on Type-C/Thunderbolt summary lines (USB tree nodes print names only, `print_root`/`print_branch`). `.model.json` must not change. If it does, a serialized field leaked into `DeviceSummary`.

### Pattern 2: F1 — Devices6 `power` must honor the UCSI distrust

**Bug reproduced** (scratch probe, `DeviceManager` over `fixture_builder::lenovo_ucsi_65w_pps` → `dbus::v6::entries`):
```
power.charger_max_mw = OwnedValue(U32(65000))
power.contract_mv = OwnedValue(U32(5000))
power.requested_ma = OwnedValue(U32(3000))
power.requested_mw = OwnedValue(U32(15000))
power.role = OwnedValue(Str("sink"))
summary power_in_mw=65000 contract_mw=0
```
[VERIFIED: probe output this session]

Cause: `src/dbus/v6/power.rs:32-56` reads `psy.negotiated_power_mw()`, `voltage_now_uv` and `current_now_ua` straight from `port.power_supply` with no distrust check. The single rule already exists: `pub(crate) fn distrusted_ucsi_reading(s: &DeviceSummary) -> Option<(i32, u32)>` (`src/summary/typec.rs:642`, re-exported `pub(crate) use typec::distrusted_ucsi_reading;` at `src/summary/mod.rs:38`). `verdict.rs:545` already uses it (`.filter(|_| crate::summary::distrusted_ucsi_reading(s).is_none())`). [VERIFIED: files read]

Fix: in `power()`, `let trusted = crate::summary::distrusted_ucsi_reading(s).is_none();` gates `requested_mw`, `contract_mv` and `requested_ma`. Publish `contract_trusted` as `b`:
- **Spec rule 5 conflict:** D-12 says "absent when trusted". Spec section 3 rule 5 reads, verbatim: "**A flag whose value is known to be false is published as `false`.** … A flag is absent only when its value is not known." A flag that is absent when true makes "trusted" and "no reading" the same. Recommend publishing `contract_trusted` = `true` whenever an online UCSI supply reading exists (trusted), `false` when distrusted, absent without a reading. Mark this as an inferred deviation from D-12. [VERIFIED: DBUS-V6-DESIGN-SPEC.md rule 5]
- `sources_for`: `power.contract_trusted` is not a provenance fact. Leave it out of `sources` (D-12's "`sources`/`power` publish" is satisfied by the `power` key).
- **Test location:** D-12 names "`lenovo_ucsi_65w_pps` model view", but `model.json` is the frozen Devices5 `SnapshotJson` and cannot show a Devices6 key. Put the test in `tests/battery_scenarios.rs` `mod devices6` (dbus-gated, already has `port_entry(root)` and `uint`/`boolean` helpers at :1455-1490). Assert that the distrusted fixture lacks `requested_mw`, `contract_mv` and `requested_ma`, has `contract_trusted == false`, and keeps `charger_max_mw`/`pdos`; and that `lenovo_with_bat0(r, "Charging", "9000000")` gives `contract_trusted == true` with `requested_mw == 15000`.
- Optional, same rule: the CLI JSON `typec.powerSupply.negotiatedPowerMW` (`output.rs:1195-1197`) also prints the distrusted 15000 in `lenovo_ucsi_65w_pps.json`. Recommend adding `"contractTrusted": false` there and keeping the raw kernel readings, which is a reviewed golden diff. [VERIFIED: tests/golden/lenovo_ucsi_65w_pps.json read]
- Spec: add a key-table row `power.contract_trusted | b | ...` and a CHANGELOG line.

### Pattern 3: F2 — the start threshold and the hold band

**Facts:**
- Reader: `charge_end_threshold_pct: percent(dir, "charge_control_end_threshold"),` (`src/sysfs/battery.rs:65`); `percent()` keeps 0..=100. Add `charge_start_threshold_pct: percent(dir, "charge_control_start_threshold")`. [VERIFIED: src/sysfs/battery.rs:34-38, 65]
- Kernel ABI, verbatim: `charge_control_start_threshold` "Represents a battery percentage level, below which charging will begin." Valid values "0 - 100 (percent)". [CITED: kernel.org/doc/Documentation/ABI/testing/sysfs-class-power]
- Capture already copies every file of a selected supply except `PSY_STRIP` (`src/sysfs/capture.rs:512-530`), so no capture change is needed. [VERIFIED]
- Aggregation (`PowerSupplies::battery_state`, `src/battery.rs:345-388`) takes `.min()` of end thresholds; do the same for start.
- `BatteryState` derives `Serialize` and lands in `model.json` (the `battery` field), not in CLI JSON (`device_json` has no battery object). `charge_end_threshold_pct` serializes as `null` when absent (`battery_full.model.json:82` `"charge_end_threshold_pct": null`). Add the new field with `#[serde(skip_serializing_if = "Option::is_none")]` so existing battery `model.json` goldens do not grow a `null` line. Devices5 clears `battery`, so it stays frozen. [VERIFIED: model.json goldens read]
- Devices6 type: **spec section 3 rule 1, verbatim: "the small integer types (`y`, `n`, `q`) are not used."** D-13's `y` is therefore forbidden; use `u`, like the sibling `battery.charge_end_threshold_pct | u | percent` (spec :1078) and `put(&mut map, "charge_end_threshold_pct", u32::from(pct))` (`src/dbus/v6/battery.rs:29-31`). [VERIFIED]
- Add the start threshold to `battery_fingerprint` (`src/sysfs/manager.rs:530-545`, which formats `charge_end_threshold_pct`) so a user changing it fires a Devices6 `changed`.
- Current rule: `AT_LIMIT_TOLERANCE_PCT: u8 = 5` (`src/diagnostic.rs:75`); `at_limit` = `capacity >= end.saturating_sub(AT_LIMIT_TOLERANCE_PCT)` with `end < 100` (`:143-149`); `battery_explains` returns `ChargeLimitReached` for `Discharging | NotCharging if at_limit` (`:229-233`); `on_battery_with_charger` is suppressed by `at_limit` (`:193-198`). Existing unit tests pin the tolerance: `five_point_tolerance_below_the_threshold` (75/80 → ChargeLimitReached), `discharging_at_the_limit_is_charge_limit_reached` (79/80). [VERIFIED: src/diagnostic.rs:862-900]

**Recommended rule (D-14, made concrete):**
- `ChargeLimitReached` only when `capacity >= end` (end < 100).
- New hold band `[low, end)`, where `low = start` when a start threshold `< end` is known, else `end - AT_LIMIT_TOLERANCE_PCT`. Inside the band, with status `NotCharging` or `Discharging` on a charger port: a new verdict, recommended `Bottleneck::ChargePaused` → code `charge_paused`, severity `Info`, culprit `Battery`. Summary "Charging paused". Detail with a start threshold: "The battery is at 78%; charging resumes below 75% and stops at 80%". Without one, hedged: "The battery is at 78%, just under its 80% limit; charging usually resumes a few points lower". Facts: `capacity_pct`, `charge_start_threshold_pct` (when known), `charge_end_threshold_pct`.
- `on_battery_with_charger` is suppressed in the band too (replace `at_limit` with `at_or_near_limit`).
- **Why not D-14 literally without a start threshold:** dropping the tolerance band sends 75-79 % at an 80 % limit to `not_charging` ("no charge limit … explains it", false) or to the `on_battery_with_charger` warning. That regresses Phase 4 D-19, so keep the band and change only its wording (inferred, see Open Questions).
- Exhaustive matches that must gain the variant: `verdict.rs` `code()` (:367-382), `severity()` (:384-400), `culprit()` (:402-417), the facts `wanted` match (:563-580) and `battery_facts` (:631-648). `Bottleneck` is not `#[non_exhaustive]` (`src/diagnostic.rs:23-25`), which is acceptable in a 0.x minor bump. Devices5 `charging_diag` never yields battery codes (frozen `evaluate`).
- Spec: add `charge_paused` to table 4.8 and the 7.2 code table, and the `battery.charge_start_threshold_pct | u` key row.
- Goldens: keep `battery_charge_limit_reached` (80/80, unchanged code). Add a scenario `battery_charge_paused` (`capacity 78`, `charge_control_end_threshold 80`, `charge_control_start_threshold 75`, `Not charging`, AC online, same `ucsi_sink_limit` layout as `battery_charge_limit_reached` at `tests/golden.rs:630-650`).

### Pattern 4: F3 — one shared hot-plug subsystem list

- Daemon: `const DAEMON_SUBSYSTEMS: &[&str] = &["usb", "typec", "net", "power_supply", "drm", "thunderbolt"];` with **no feature gating** (`src/bin/usbeehived.rs:53`). CLI: `const WATCH_SUBSYSTEMS: &[&str] = &["usb", "typec", "power_supply"];` (`src/main.rs:148`, `#[cfg(feature = "watch")]`). [VERIFIED]
- Both binaries can reach `usbeehive::watch` (`dbus` implies `watch`; `run_watch` is `#[cfg(feature = "watch")]`). Add `pub const HOTPLUG_SUBSYSTEMS: &[&str]` (documented) in `src/watch.rs`, make `DAEMON_SUBSYSTEMS` and `WATCH_SUBSYSTEMS` aliases or replace them, and keep the daemon's test `daemon_watches_usb_typec_net_power_supply_drm_and_thunderbolt` (it asserts the six names). `WatchConfig::default()` stays `usb` + `typec` (Phase 3 decision). The CLI repaints only when the frame differs (`main.rs:186-198`), so extra `net`/`drm` uevents cause no flicker. Update the `WATCH_SUBSYSTEMS` doc and the AGENTS.md "New uevent subsystem" bullet.

### Pattern 5: F4 — spec 12(c) and 8.2

- The only copy is `DBUS-V6-DESIGN-SPEC.md:2085` `{'notable': <true>,`, which becomes `<false>`. Code: `src/dbus/emit.rs:257-260` "`changed` and `reconnected` are never notable" (`matches!(kind, "added" | "removed")`). [VERIFIED]
- Also fix spec 8.2's `notable` row (≈ :1597), which lists hardwired roots, `resume` and "every `changed` event" but not `reconnected`. Add `reconnected`. The consumer spec (:113, :116) already says `reconnected` never toasts.

### Pattern 6: F5 — Studio Display top mode

**Decoded proof** (scratch Python over `test_vectors::STUDIO_DISPLAY`, then a scratch crate calling `usbeehive::edid::parse`):
```
base desc 0 (3840, 2160, 529190000, 59.999)   ← base preferred (DTD 0)
CTA DTD (2560, 2880, 482400000, 60.0)          ← one tile
DisplayID block 2: data block 0x12 Tiled: tiles 2x1, tile size 2560x2880
DisplayID block 3: TypeI 5120x2880 pclk 936.00MHz refresh 60.000 options 84 preferred=1
--- library parse ---
base_checksum_ok=false
preferred 3840x2160 src DetailedTiming { block: 0, index: 0 }
mode 5120x2880 clk 936000000 60.00Hz src DisplayId { block: 3, timing_type: TypeI, index: 0, embedded_in_cta: false }
mode 5120x2880 clk 964800000 60.00Hz src TiledComposite { tiles: 2, from: None }
top 3840x2160 60.00Hz src DetailedTiming { block: 0, index: 0 }
```
[VERIFIED: probe output this session]

**Conclusion: no parsing gap.** The EDID declares 5120x2880@60 twice (a DisplayID Type I record with its preferred bit set, and the parser's own tiled composite). `EdidInfo::top_mode` (`src/edid/mod.rs:252-262`) ranks only candidates matching `self.preferred`'s width × height. `preferred` is the base DTD 0 (3840x2160), and a base DTD beats a flagged DisplayID record (`walker.rs:99-100`; test `a_base_dtd_beats_a_flagged_displayid_record`). The Phase 7 test `studio_display_top_under_upstream_and_d05a` pins the 3840x2160 under-report on purpose. Side fact: the upstream vector's base-block checksum is wrong (`base_checksum_ok=false`); the parser records it and ignores it.

**Recommended fix (rule change, not parser fix):** widen D-05a's native set to {base preferred W×H} ∪ {W×H of every DisplayID Type I/VII record flagged preferred}. Expose the flagged records: the walker currently keeps only the first (`displayid_preferred` in `walker.rs:54-78`) and drops it when a base DTD exists, so add an `EdidInfo` field such as `displayid_preferred: Vec<EdidMode>` or a `ModeSource`-level flag. The Studio top becomes 5120x2880@60: both the 936 MHz Type I and the 964.8 MHz composite qualify, and the chain's pixel-clock tiebreak picks the composite. The G34w VIC-97 case stays safe, since CTA VICs are never DisplayID-preferred. Update `studio_display_top_under_upstream_and_d05a`, add a dedicated unit test, add a CHANGELOG line under the D-05a entry (`CHANGELOG.md:501-504`), and add a golden scenario `display_studio_display_5k`. Copy the hex into `tests/fixture_builder.rs` next to `samsung_edid()`, since `test_vectors` is `pub(crate)` and `#[cfg(test)]` and integration tests cannot reach it.

**Tile pitfall (see Pitfall 4):** if Linux drives the panel as two 2560x2880 tiles (two connectors), each live mode reads below a 5120x2880 top, giving a false `below_monitor_maximum`. The same gap already exists for LG UltraFine tile EDIDs, whose composite is the top today.

### Pattern 7: F6 — trailing blank lines come from the renderer

- `print_text_iter` ends every entry with `writeln!(w)?;` (`src/output.rs:378`), so `--list` (and `--list --raw`) always ends in a blank line.
- `print_tree` writes `if printed_anything { writeln!(w)?; }` after the Type-C and Thunderbolt blocks (`:408-410`); when there are no USB roots it returns `print_displays(w, &displays, false)` with the comment "The Type-C block already ends in a blank line." (`:419-420`), so a tree with no USB tree ends blank.
- The harness adds nothing: `check()` compares `normalize(raw)` byte for byte; only `model_json` appends one `'\n'` after `to_string_pretty` (`tests/golden.rs:229-236`). [VERIFIED]
- Measured: `list.txt` 59/59, `list-raw.txt` 2/2 and `tree.txt` 36/59 end in `\n\n`; `json`, `model.json` and `json-raw.json` 0. **97 golden files change**, each by deleting exactly the final empty line. [VERIFIED: shell scan of tests/golden]
- Fix: in `print_text_iter`, write the separator *before* every entry but the first. In `print_tree`, emit the gap after the Type-C/TB block only when something follows (USB roots or displays), and pass `gap: true` to `print_displays` in the no-roots branch when the block printed. Verify with `git diff --stat -- tests/golden` (97 files, 97 deletions, 0 insertions). `--watch` frames are unaffected (whole-frame compare).

### Pattern 8: F7 — realistic cable latency in fixtures

- Encoding (`src/pd.rs:631-637`): `latency = ((vdo >> 13) & 0xF)`; reserved = `latency == 0 || if active { latency >= 11 } else { latency >= 9 }`. Buckets (`cable_latency_max_ns`, :691-698): `1..=7` → `n * 10` ns (≈1 m per 10 ns), 8 open-ended `None`, active 9 → 1000, 10 → 2000. A realistic passive 1 m cable is `1 << 13`. `tests/golden.rs:856-860` already defines `const LATENCY_1M: u32 = 1 << 13;` and `const PLUG_TYPE_C: u32 = 2 << 18;`. [VERIFIED]
- The 22 golden scenarios whose `.list.txt` carries `reserved latency value 0` [VERIFIED: grep]:
  - Latency is the only trust flag (19): `battery_charge_limit_reached`, `battery_firmware_long_life`, `battery_full`, `battery_on_hold`, `hid_battery_only`, `on_battery_with_charger` (the 6 battery ones, through the shared `ucsi_sink_limit` / `epr_charger_epr_cable_layout` helpers), and `cable_contradicts_active`, `epr_charger_epr_cable`, `epr_charger_spr_cable`, `gen2x2_over_gen2_cable`, `kernel_active_passive_vdo`, `passive_vdo_bit3`, `tb3_cable_20g_link`, `tb_dock_joined_port`, `usb_cable_limit_gen1_cable`, `usb_degraded_link`, `usb_device_limit`, `usb_host_limit_usb2_capability`, `usb_hub_limit`.
  - With other flags: `active_usb4_cable` (also "termination value 0 is invalid for this cable type"), `reserved_values_cable` (reserved speed 5, current 3, latency 0), `zero_vid_cable` (zero VID plus latency).
- **Keep latency 0 in `zero_vid_cable`:** its doc says the reserved latency is *why* the zero VID is a warning ("so nothing corroborates the cable and the zero VID is a warning (`zero_vid_clean_cable` is the well-formed case)", `tests/golden.rs:829-831`). Fixing it would make it a duplicate of `zero_vid_clean_cable`. Also keep it in `reserved_values_cable` (it pins every reserved encoding). That is "the existing one plus one additional pin". Fix the other 20 (passive → `| LATENCY_1M`). For `active_usb4_cable`, use latency 1 and, recommended, a valid active termination (`2 << 11`), noting it in the commit body. Expected diffs: the trust line goes from yellow "warned" to "clean" or "proven", the warning sub-line disappears, and `model.json` `latency_max_ns` goes from `null` to `10` where serialized.
- Stale comments after the change: `CHANGELOG.md:161-163` ("Cable goldens: a PD 3.x Cable VDO whose latency field is the reserved 0 now raises a `reserved_latency` decode warning, so such cables read 'warned'"), and `tests/dbus_v6_interface.rs:1035`/`:1290` comments that cite the goldens. Those Devices6 tests build their own fixtures (`write_epr_charger_epr_cable` :732, `write_cable_limit` :1702) and keep pinning `reserved_latency` independently; reword the comments only.

### Pattern 9: F8 — `tb:`/`drm:` reconnect pairing is a known limitation

- `location_key` returns `None` for anything that is neither Type-C nor USB (`src/dbus/group.rs:242-251`), and `pair_groups` skips any group with a `None` member key (`keys()` → `continue`, :314-337). [VERIFIED]
- After `ab8d593`, `tb:` entries hang under their parent router or Type-C port and `drm:` under their Type-C port (`entry_parents` links 4 and 5). USB entries are never parents of `tb:`/`drm:`, and Type-C ports are never removed or added, so **USB dock pairing is not affected**. Only all-`tb:` or all-`drm:` groups are unpaired.
- **Why the fix is not small:** the ids are already locations (`tb:<route>`, `drm:<card>-<connector>`, `src/summary/mod.rs:321-332`). A key that keeps the domain or card is the id, and an unchanged id is never in both `removed` and `added`, so it would never pair anything. Pairing renumbered ids needs a key without the domain or card *and* a liveness guard like `live_root_buses` (TB domain gone, DRM card gone) that `State` does not compute. MST connectors renumber their names (`DP-5` → `DP-7`), which no key fixes.
- Do: a module-doc paragraph in `group.rs`, a unit test pinning that a removed `[tb:0-1]` and an added `[tb:1-1]` group stay unpaired, a spec 8.2 note, and a CHANGELOG "Known limitations" line.

### Pattern 10: `--report` (OUT-02)

- Upstream shape (read this session, `~/projects/oss/whatcable/Sources/WhatCableCore/CableReport.swift` at `5a15e244`): Markdown sections "Cable e-marker fingerprint" (table: VID/PID hex, speed, current at volts (~W), type, has e-marker, XID or "none (XID = 0)"), "Raw VDOs" (index, role ID Header/Cert Stat/Product/Cable/Other, `0x%08X`), "Environment" (app version). Title `[Cable Report] <vendor>, <speed>`. URL query items `template=cable-report.yml`, `labels=cable-report`, `title=…`, and **`fingerprint=<markdown>`, the issue form textarea `id`**. Upstream's template has `id: fingerprint` with `render: markdown`. [VERIFIED: upstream source read]
- GitHub docs: form fields prefill by id: "If provided, the `id` is the canonical identifier for the field in URL query parameter prefills." [CITED: docs.github.com/en/communities/using-templates-to-encourage-useful-issues-and-pull-requests/syntax-for-githubs-form-schema]. An over-long URL returns `414 URI Too Long`, and "if you don't have the proper permissions" a query-parameter action returns `404`. [CITED: docs.github.com/en/issues/tracking-your-work-with-issues/using-issues/creating-an-issue]
- **Therefore:** URL = `{CARGO_PKG_REPOSITORY}/issues/new?template=cable-report.yml&title=<enc>&report=<enc>`. `Cargo.toml:8` `repository = "https://github.com/abrauchli/usbeehive"` [VERIFIED]. Use `report=` (the textarea `id`), not `body=` as D-08 words it. **Do not pass `labels=`**: let the template's `labels: ["cable-report"]` apply it, since a label query param from a reporter without triage rights risks a 404. The `cable-report` label must exist in the GitHub repo for the template label to attach; that is a manual step outside this phase (no push).
- **Do not set `render:` on the report textarea:** with `render`, "submitted text will be formatted into a codeblock" [CITED: form schema docs], so the report's own fenced device strings would close GitHub's outer fence early.
- Content (D-06): version (`env!("CARGO_PKG_VERSION")`), then per Type-C summary with `typec_port.partner` or `cable`: port headline; facts table (fixed vocabulary and numbers only, each with a Source column from `sources_for`); raw identity VDOs (`typec_port.cable.identity.vdos` / partner identity, spec order) in hex; trust state and flag sentences (`TrustReport::state_sentence`, `flags`); charger profiles (`power_delivery.source_capabilities` labels); verdict summaries (`dev.verdicts()`, the `fault` family is never set in the CLI). Strings (headline, subtitle, vendor/product, usb.ids names, fingerprint names, EDID monitor names) go into fenced blocks whose fence is one backtick longer than the longest backtick run (minimum 3). Table cells cannot hold fences, so put strings in a "Names" fenced block under each port. No Type-C data: one sentence ("No USB-C port with a partner or cable was found."), and the URL still points at the template.
- **Terminal safety:** `--report` prints to the terminal, so device strings must get the FIX-09 escaping too. `term()` is private to the binary (`src/output.rs:33-57`); move it into the library (for example `pub fn escape_controls(&str) -> Cow<str>` in a new `src/text.rs`) and call it from both `output.rs` and `report.rs`. This is a refactor and the goldens stay byte-identical. Escape before percent-encoding as well, so the issue body never carries raw controls.
- **Privacy:** never read `UsbDevice.serial`, `bos.container_id_string()`, Thunderbolt `unique_id`/`key` (not in `raw_attributes` per `tb_json` doc), or raw attribute maps. Unit test: a summary with `serial = "SERIAL-LEAK-123"` and a BOS container id, and assert neither string appears in `markdown` or `issue_url`.
- Percent-encoding: encode every byte of the UTF-8 value except `A-Z a-z 0-9 - . _ ~` as `%XX` (uppercase). Cap: build the URL; if `len() > 7500`, drop body lines from the end, append `(report truncated; paste the full Markdown above)`, re-encode, repeat. The 7500 margin is D-07's; GitHub's exact limit is undocumented [ASSUMED].
- CLI: `#[arg(long, conflicts_with_all = ["json", "list", "tree", "watch", "raw", "capture_sysfs"])] report: bool`; dispatch after `mgr.refresh()`; print `markdown`, a blank line, then one line like `Open this link to file the report (nothing is sent automatically): <url>`; exit 0.
- Golden: add a view `report.md` to `VIEWS` and render it for 3 scenarios through `run_cli(root, &["--report"])`: one e-marked cable (`epr_charger_epr_cable`), one with no Type-C data (`usb`), and one Type-C partner whose USB device has hostile strings (new or extended fixture). `normalize` already rewrites the version, and `0.13.0` survives percent-encoding unchanged (dots are unreserved), so the URL line normalizes too. `every_golden_file_belongs_to_a_scenario` (`tests/golden.rs:431-446`) requires the view name in `VIEWS`.
- Issue form `.github/ISSUE_TEMPLATE/cable-report.yml`: `name`, `description`, `title: "[Cable report] "`, `labels: ["cable-report"]`, a markdown note ("usbeehive sends nothing; you are submitting this yourself"), `textarea id: report` (required, no `render`), `input id: cable` (make/model, required), `input id: host`, `input id: charger`, `input id: device`, `textarea id: notes`. No `config.yml` (D-08). Ids: alphanumerics, `-`, `_` only [CITED: form schema docs].

### Anti-Patterns to Avoid
- **A `sources` field on `DeviceSummary`:** it serializes into `model.json` and Devices5 `SnapshotJson` (frozen). Compute on demand.
- **Tags inside `term()`:** the tag is formatter text; escape only the device value.
- **Inferring a fact's source from which output prints it:** "Charging in" is negotiated or charger-claimed depending on whether the UCSI request exists. Decide per fact in `sources_for`.
- **Prefilling with `body=`:** it does not fill a form textarea.
- **Hand-editing `Cargo.lock`:** use cargo (D-10, AGENTS.md).

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| UCSI distrust in Devices6 | A second "battery beats contract" check | `crate::summary::distrusted_ucsi_reading` | One rule, already used by `verdict.rs` (D-11) |
| Terminal escaping in the report | A new escaper | Move `output::term` into the lib and share it | FIX-09 ranges are ported from upstream and tested |
| Golden regeneration | Manual edits of `tests/golden/*` | `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden` | Normalization (root, version, SGR, controls) is in the harness |
| Lockfile version bump | Editing `Cargo.lock` | `cargo check` / `cargo build` after the `Cargo.toml` bump | Lock consistency; MSRV check after |
| EDID mode list | A new DisplayID decoder | Existing `src/edid/` (already finds 5120x2880) | F5 is a ranking rule, not a decode gap |

**Key insight:** percent-encoding is the one place a tiny hand-written function beats a dependency. RFC 3986 unreserved is a fixed 66-character set, and a crate would add MSRV and lockfile risk to a release phase.

## Common Pitfalls

### Pitfall 1: The CHG-04 golden scan rejects the `measured` token
**What goes wrong:** `goldens_never_claim_delivered_or_measured` (`tests/golden.rs:414-428`) lowercases every golden view, splits on non-alphanumerics and asserts no word equals `measured`. The `measured` token (`battery.capacity_pct`, network error counters) in CLI JSON `sources` or a `[measured]` text tag fails it.
**How to avoid:** in the OUT-01 commit, narrow the scan: before splitting, remove the exact `"measured"` JSON string values of `sources` objects and the `[measured]` tag. Add a positive assertion that a `measured` source only labels `battery.*` or `network.*_errors_count` keys, never `power.*`. That keeps the CHG-04 intent (UCSI figures are never "measured").
**Warning signs:** golden suite fails on `says 'measured'` right after regeneration.

### Pitfall 2: `sources` missing from `FEATURES`
**What goes wrong:** the integration tests assert "Every section an entry carries is listed" (`tests/dbus_v6_interface.rs:1357-1361`, :1586-1592). A `sources` section without the `FEATURES` name fails them, and the exact-list tests fail when it is added.
**How to avoid:** change `FEATURES`, both exact-list tests and `SECTION_BUILDERS.len()` in one commit.

### Pitfall 3: Spec type and flag rules vs CONTEXT wording
**What goes wrong:** following D-13 (`y`) or D-12 ("absent when trusted") literally violates spec section 3 rules 1 and 5.
**How to avoid:** `battery.charge_start_threshold_pct` is `u`; `power.contract_trusted` is published `true`/`false` whenever a UCSI reading exists. Record both as inferred deviations in the plan and the spec key table.

### Pitfall 4: Tiled displays and the F5 top-mode change
**What goes wrong:** a top of 5120x2880 against a live mode of one 2560x2880 tile reads `below_monitor_maximum` (a false notice).
**How to avoid:** at minimum, leave the composite-only rule as it is (LG case) and add only DisplayID-preferred sizes (Studio Display). Better: carry the tile picture size into `DisplayInfo` (derived from the `TiledComposite` mode and its tile count) and treat `live == tile` as at-top in `verdict.rs` `display()` (:850-910). Hardware UAT (real Studio Display or LG 5K on Linux) decides; mark it `[ASSUMED]`.
**Warning signs:** a 5K monitor on two connectors reports "the monitor reports up to 5120×2880".

### Pitfall 5: Golden churn with mixed causes
**What goes wrong:** F6 (97 files), F7 (22 scenarios), F2/F5 (new scenarios) and OUT-01 (nearly all text/json) all touch `tests/golden/`. A combined diff is unreviewable, which breaks the AGENTS.md "explainable diff" rule.
**How to avoid:** strictly sequential commits, F6 → F7 → F1/F2 → F5 → OUT-01 → OUT-02, each regenerating and reviewing only its own diff. F6's diff must be deletions only.

### Pitfall 6: `write_property` signature change ripples into unit tests
**What goes wrong:** `src/output.rs` tests call `write_property(&mut buf, key, value)` directly (`render_property_string` helper, :1369-1375). **How to avoid:** add the source as a trailing `Option<Source>` argument and pass `None` in those tests, plus one new test for a tagged line.

### Pitfall 7: rustdoc `-D warnings` on new public items
**What goes wrong:** a doc link from public `sources`/`report` docs to a private fn (for example `output::term`) fails the docs gate, the v0.12.0 incident.
**How to avoid:** run both `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` lines in each plan's verification.

### Pitfall 8: Release-day stale text
**What goes wrong:** README library snippet still pins `usbeehive = { version = "0.5", ... }` (`README.md:218-224`); the CHANGELOG `Added` entry for Devices6 lists only `identity` … `kernel` and `verdicts` (no `battery`, `network`, `display`, `sources`); and `src/dbus/mod.rs:102` says "added after 0.12.1".
**How to avoid:** update README to `"0.13"`. Update the CHANGELOG section list. **Leave `src/dbus/mod.rs:102` alone**: it is the Devices5 doc table and the CHANGELOG already dates it, so editing Devices5 docs risks the frozen-introspection rule. That line is a `//!` module doc, not an interface doc comment, so editing is allowed but not needed.

## Code Examples

### `sources_for` skeleton (keys and tokens verified above; guards must mirror the builders)
```rust
// src/sources.rs — guards abbreviated; each must equal its v6 builder's guard.
pub fn sources_for(s: &DeviceSummary) -> BTreeMap<&'static str, Source> {
    let mut m = BTreeMap::new();
    if let Some(c) = &s.cable {
        if c.max_watts > 0 { m.insert("cable.max_power_mw", Source::EmarkerClaim); }
        // cable.speed, cable.speed_mbps, cable.current, cable.max_current_ma,
        // cable.max_vbus_mv, cable.epr_capable, cable.latency_max_ns,
        // cable.plug_type → EmarkerClaim; cable.vendor, cable.fingerprint_name,
        // cable.emarker_chip_vendor → Database
    }
    if let Some(pd) = s.power_delivery.as_ref().filter(|p| !p.source_capabilities.is_empty()) {
        if pd.max_source_power_mw > 0 { m.insert("power.charger_max_mw", Source::ChargerClaim); }
        m.insert("power.pdos", Source::ChargerClaim);
    }
    // power.requested_mw / requested_ma / contract_mv → Negotiated, only when
    // the UCSI reading is present AND crate::summary::distrusted_ucsi_reading(s).is_none()
    // battery.capacity_pct → Measured; identity.vendor → by vendor_db.source
    m
}
```

### Shared subsystem constant (F3)
```rust
// src/watch.rs
/// udev subsystems both `usbeehived` and `usbeehive --watch` follow.
pub const HOTPLUG_SUBSYSTEMS: &[&str] = &["usb", "typec", "net", "power_supply", "drm", "thunderbolt"];
```

### RFC 3986 percent-encoding (report.rs)
```rust
fn pct(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
```

### Fence longer than any backtick run
```rust
fn fence_for(s: &str) -> String {
    let longest = s.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    "`".repeat(longest.max(2) + 1)
}
```

## Release gate and CHANGELOG audit (OUT-03, WIRE-05)

**Files holding the version** [VERIFIED: grep + reads]:
- `Cargo.toml:3` `version = "0.12.1"` → `"0.13.0"`.
- `Cargo.lock:899-900` `name = "usbeehive"` / `version = "0.12.1"`: refresh with `cargo check` (only the root entry changes). Then `cargo +1.85 build --locked --all-features`.
- No test hard-codes the crate version: `Version` returns `env!("CARGO_PKG_VERSION")` (`src/dbus/v6.rs:369-372`) and goldens normalize it to `<VERSION>`. Mentions of `"0.13.0"` are doc examples (`src/dbus/v6.rs:368`, `tests/dbus_v6_interface.rs:703` in the pinned XML), already correct. `SCHEMA_VERSION` stays `1` (`src/dbus/v6.rs:196`; spec rule 9: no increment for unreleased builds).
- `README.md:218-224` library snippets pin `"0.5"` (stale); update to `"0.13"`.
- `AGENTS.md`: no version string to bump; update the Layout and Key files tables for `sources.rs`, `report.rs`, `v6/sources.rs` and `.github/ISSUE_TEMPLATE/`.

**CHANGELOG structure** [VERIFIED: CHANGELOG.md read]: `## [Unreleased]` at :8 with subsections `### Wire and JSON-visible changes` (:10), `### Added` (:200), `### Changed` (:481), `### Deprecated` (:633), `### Fixed` (:640), `### Security` (:755), `### Internal` (:769); `## [0.12.1] - 2026-09-17` at :791. Compare links, verbatim: `[Unreleased]: https://github.com/abrauchli/usbeehive/compare/v0.12.1...HEAD` (:1644), `[0.12.1]: https://github.com/abrauchli/usbeehive/compare/v0.12.0...v0.12.1` (:1645). New links: `[Unreleased]: …/compare/v0.13.0...HEAD` and `[0.13.0]: …/compare/v0.12.1...v0.13.0`. Date: `date +%F` on the release commit day (CONTEXT: 2026-12-07 or the finish day).

**Measured gaps** (term counts over the Unreleased section):
- **Missing: the Devices6-only rows of spec section 9** (`DBUS-V6-DESIGN-SPEC.md` ledger rows "Entry shape" through "Debounce", about 20 rows). Zero hits for `ListPorts`, `Diagnose`, `sourcing_mw`, `contract_mv`, `dual_role`, `device_class`, `port_number`, `three_amp`, `max_power_mw`, `data_speed_limit`, `transport.usb2`, `gen2x1`, `billboard`, `not_attached`, `identity.serial`, `at_capability`, `cable_no_emarker`, `declared_max_ma`, `kernel.quirks`. The spec says each row's last column is "the one-line CHANGELOG text Phase 9 writes under the 0.13.0 heading". Add a subsection "Devices6 compared with Devices5" under "Wire and JSON-visible changes" with each row's CHANGELOG-entry text, verbatim.
- Present (FIX-01..FIX-11, signals): `DevicesChanged` 6, `VerdictChanged` 2, `reconnected` 2, `previous_ids` 2, `notable` 2, `fault` 5, `1.5 s` 2, `SchemaVersion` 1, `GetDevice` 1, `NoSuchDevice` 2.
- Smaller gaps: `display.live_mode_status`, `cable.emarker_read`, `hub_power` codes `within_budget`/`over_budget`, `topology.peer_port_id` (0 hits each).
- Stale: the `Added` Devices6 bullet lists sections `identity` … `kernel`, `verdicts` only.
- Phase 9 additions to write: `sources` section, CLI tags, CLI JSON `sources`, `Features` `sources`; `--report` and the issue form; `power.contract_trusted` and the F1 omission; `battery.charge_start_threshold_pct` and `charge_paused`; `--watch` subsystems; the Studio Display top mode; text output without the trailing blank line (a visible text change); F7 (Internal, and correct :161-163); F8 known limitation; the 12(c) spec fix (Internal or docs).

**Full gate** (AGENTS.md "Pre-release gate", verbatim commands):
```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo test --no-default-features
cargo test --no-default-features --features dbus
cargo test --features ethtool
cargo test --features drm
cargo clippy --all-targets --features drm -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
cargo +1.85 build --locked --all-features
scripts/dbus-smoke.sh
```
Then the release commit (`Release 0.13.0 — <summary>`); stop before `git tag`, `cargo publish` and `git push` (CONTEXT). `cargo publish --dry-run` after the commit is safe and recommended as a packaging check (no upload).

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| `?body=` prefill for templates | Issue forms prefill by field `id` query param | GitHub issue forms | Use `report=` |
| Base-DTD-only "native" picture (D-05a) | Base preferred ∪ DisplayID-preferred sizes (recommended) | This phase | Studio Display reads 5120x2880 |

**Deprecated/outdated:** the CHANGELOG line "Cable goldens: … latency field is the reserved 0 … read 'warned'" becomes false after F7.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | GitHub's URL limit is around 8 KB, so the 7500-byte cap is safe | Pattern 10 | 414 on long reports; the cap constant is easy to lower |
| A2 | A `labels=` query param from a non-collaborator can 404, so rely on the template's `labels` | Pattern 10 | The label might simply be dropped; no harm either way |
| A3 | Linux may drive Studio Display / LG 5K as two 2560x2880 tiles, giving a false `below_monitor_maximum` after F5 | Pitfall 4 | False notice on 5K monitors; needs hardware UAT |
| A4 | Keeping the 5-point band as `charge_paused` (hedged) when no start threshold exists matches the user's F2 intent | Pattern 3 | If the user wants the band gone, 75-79 % reads `not_charging` or the on-battery warning |
| A5 | `zero_vid_cable` and `reserved_values_cable` are "the existing one plus one additional pin" of D-19 | Pattern 8 | Planner may pick another pin; low risk |
| A6 | New code name `charge_paused` (spec 4.8 addition) | Pattern 3 | Naming only; additive under SchemaVersion 1 |

## Open Questions

1. **D-14 without a start threshold.** We know the literal text says "old behavior applies to capacity >= end only". Unclear: whether the 75-79 % band should lose its battery explanation. Recommendation: keep it as hedged `charge_paused` (A4) and mark it inferred.
2. **F5 tile guard.** We know the parser and rule (proven). Unclear: how Linux KMS drives a Studio Display (SST 5K vs two tiles). Recommendation: ship the DisplayID-preferred rule, add the tile-size guard if the planner can keep it small, and leave UAT pending.
3. **D-08 `body=` wording.** Recommendation: follow the GitHub docs (`report=`); note the deviation.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo / rustc stable | all | ✓ | 1.99.1 | — |
| Rust 1.85 toolchain | MSRV gate | ✓ | `1.85-x86_64-unknown-linux-gnu` | — |
| libudev (pkg-config) | default `watch` feature | ✓ | 259 | — |
| dbus-run-session, gdbus | `scripts/dbus-smoke.sh` | ✓ | /usr/bin | — |
| gh | not needed (no push/issue) | ✓ | 2.106.1 | — |
| Type-C/PD/TB hardware, Studio Display | F1/F2/F5 hardware UAT | ✗ | — | Fixtures only; UAT stays pending (D-21) |

Baseline: `cargo test --all-features` is green this session (lib 878 passed / 1 ignored; golden 63; dbus_v6_interface 44; battery_scenarios 60; live_events 16; others green), a rebuild-free run takes about 3.5 s. [VERIFIED: run output]

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust built-in test harness (`cargo test`); goldens via `tests/golden.rs` |
| Config file | none; features select suites |
| Quick run command | `cargo test --test golden` / `cargo test --lib <module>` |
| Full suite command | the AGENTS.md gate above |
| Golden regeneration | `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden` (fails on purpose), `git diff -- tests/golden`, rerun without the variable. Env var verified: `const UPDATE_ENV: &str = "USBEEHIVE_UPDATE_GOLDEN";` (`tests/golden.rs:69`) |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| OUT-01 | `sources_for` tokens and presence per fact | unit | `cargo test --lib sources::` | ❌ Wave 0 (new module) |
| OUT-01 | Devices6 `sources` section, `FEATURES` lists it, every key exists in its section | integration | `cargo test --no-default-features --features dbus --test dbus_v6_interface` | ✅ (extend) |
| OUT-01 | Text tags and CLI JSON `sources` pinned | golden | `cargo test --test golden` | ✅ (regenerate) |
| OUT-01 | `measured` only on battery/network keys | golden self-test | `cargo test --test golden goldens_never_claim` | ✅ (narrow) |
| OUT-02 | Markdown, fences, percent-encoding, cap, no serial | unit | `cargo test --lib report::` | ❌ Wave 0 |
| OUT-02 | `--report` CLI output and conflicts | golden + smoke | `cargo test --test golden` (view `report.md`), `cargo test --test cli_smoke` | ✅ (extend) |
| OUT-03 | Release gate | gate | full list above + `scripts/dbus-smoke.sh` | ✅ |
| WIRE-05 | CHANGELOG covers ledger rows | manual/grep | `grep -c` per ledger term over the 0.13.0 section (script in plan) | n/a |
| F1 | Distrusted reading omitted, `contract_trusted` | integration | `cargo test --features dbus --test battery_scenarios devices6` | ✅ (extend) |
| F2 | Start threshold read, `charge_paused`, at-limit | unit + golden | `cargo test --lib diagnostic::`, `cargo test --features dbus --test battery_scenarios`, golden `battery_charge_paused` | ✅/❌ new scenario |
| F3 | Shared subsystem list | unit | `cargo test --features dbus --bin usbeehived`, `cargo test --lib watch::` | ✅ |
| F5 | Studio top 5120x2880, G34w unchanged | unit + golden | `cargo test --lib edid::`, golden `display_studio_display_5k` | ✅/❌ new scenario |
| F6 | No trailing blank line | golden | `cargo test --test golden` + `git diff --stat -- tests/golden` (97 files, deletions only) | ✅ |
| F7 | Latency fixtures | golden | `cargo test --test golden` | ✅ |
| F8 | `tb:` groups stay unpaired | unit | `cargo test --features dbus --lib dbus::group` | ✅ (add test) |

### Sampling Rate
- **Per task commit:** the targeted command in the table.
- **Per plan:** `cargo test`, `cargo test --no-default-features --features dbus`, `cargo test --features drm`, both clippy lines.
- **Phase gate:** the full AGENTS.md gate plus `scripts/dbus-smoke.sh`, green before `/gsd:verify-work`.

### Wave 0 Gaps
- [ ] `src/sources.rs` tests module: token map, presence per section, F1 distrusted reading labels nothing negotiated.
- [ ] `src/report.rs` tests module: fence length, percent-encoding set, 7500 cap with the truncation line, serial and container-id exclusion, no-Type-C sentence.
- [ ] `tests/golden.rs`: `VIEWS` gains `report.md`; new scenarios `battery_charge_paused`, `display_studio_display_5k`; Studio EDID hex in `tests/fixture_builder.rs`.

## Security Domain

### Applicable ASVS Categories
| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | — |
| V3 Session Management | no | — |
| V4 Access Control | no | Session bus only (unchanged) |
| V5 Input Validation | yes | Device strings and EDID are untrusted: `term()`-style escaping for terminal text, fenced Markdown, RFC 3986 percent-encoding for the URL, existing no-panic EDID parser |
| V6 Cryptography | no | — |
| V8 Data Protection | yes | `--report` excludes serials, container ids, TB unique ids; it never sends anything |

### Known Threat Patterns
| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Terminal escape injection through device strings in `--report` | Tampering | Shared `escape_controls` (FIX-09 ranges) before printing and encoding |
| Markdown injection (closing a fence, forging table rows) | Tampering | Fence longer than the longest backtick run; strings never in table cells |
| URL parameter injection (`&`, `#`, `%`) | Tampering | Percent-encode everything outside the unreserved set |
| Serial / identifier leakage into a public issue | Information disclosure | Never read serial or container-id fields in `report.rs`; unit test |
| Accidental network I/O | Information disclosure | `report.rs` pure; CLI prints the URL only (D-05) |

## Sources

### Primary (HIGH confidence)
- Repository code read this session: `src/dbus/v6.rs`, `src/dbus/v6/{power,battery,identity}.rs`, `src/dbus/group.rs`, `src/dbus/emit.rs`, `src/output.rs`, `src/main.rs`, `src/bin/usbeehived.rs`, `src/summary/{mod,typec}.rs`, `src/verdict.rs`, `src/diagnostic.rs`, `src/battery.rs`, `src/sysfs/{battery,capture,manager}.rs`, `src/pd.rs`, `src/edid/{mod,test_vectors}.rs`, `tests/golden.rs`, `tests/battery_scenarios.rs`, `tests/dbus_v6_interface.rs`, `tests/fixture_builder.rs`, `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `README.md`, `AGENTS.md`, `.github/workflows/*`.
- Planning: `09-CONTEXT.md`, `REQUIREMENTS.md`, `STATE.md`, `DBUS-V6-DESIGN-SPEC.md` (2.2, 3, 4.8, 4.21, key table, 8.2, 9, 12(c), 13), `WHATCABLE-SYNC.md` items 14-15, `08-04-SUMMARY.md`.
- Experiments: Studio Display EDID decode (Python plus a library probe), Lenovo Devices6 power probe, golden trailing-blank scan, `cargo test --all-features` baseline.
- Upstream WhatCable `Sources/WhatCableCore/CableReport.swift` and `.github/ISSUE_TEMPLATE/cable-report.yml` (local checkout at `5a15e244`).

### Secondary (MEDIUM confidence)
- docs.github.com: creating an issue from a URL query (414/404 behavior), issue form schema (`id` is the prefill key; `render` makes a code block).
- kernel.org `Documentation/ABI/testing/sysfs-class-power` (`charge_control_start_threshold`).

### Tertiary (LOW confidence)
- GitHub's exact URL length limit (A1); Linux KMS tiling behavior of the Studio Display (A3).

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH (no new dependencies)
- Architecture: HIGH (every touched seam read; F1 and F5 reproduced)
- Pitfalls: HIGH for golden/test interactions (read the tests), MEDIUM for tiled-display behavior

**Research date:** 2026-12-07
**Valid until:** 2027-01-06 (stable codebase; the phase runs on master)
