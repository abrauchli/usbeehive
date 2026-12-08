# Phase 9: Output polish and release - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** `--auto` (unattended). Decisions restate WHATCABLE-SYNC items 14 and 15, DBUS-V6-DESIGN-SPEC (sections 2.2 `sources`, 4.21, key table rows `sources.*`) or are marked `(inferred)`. Phases 1-8 are merged on master; this phase runs last and runs sequentially in the main checkout.

<domain>
## Phase Boundary

OUT-01: every labeled fact in text, `--json` and Devices6 carries its source (`emarker_claim`, `charger_claim`, `measured`, `negotiated`, `database`, `kernel`, `descriptor`); goldens pin it.
OUT-02: `usbeehive --report` prints a Markdown cable report plus a pre-filled issue URL for `abrauchli/usbeehive`, posts nothing; `.github/ISSUE_TEMPLATE/cable-report.yml`.
OUT-03 + WIRE-05: CHANGELOG lists every semantic-ledger entry, Devices6 and every new signal; Cargo.toml 0.13.0; Unreleased moved to 0.13.0 (dated 2026-12-07 or the finish day); AGENTS.md pre-release gate green. No push, tag, publish or release.

Follow-ups folded in (from hardware UAT and earlier merges): F1 Devices6 power section must not publish the distrusted UCSI contract; F2 battery "Charge limit reached" must respect the restart threshold, new `battery.charge_start_threshold_pct`; F3 `--watch` subsystems align with the daemon; F4 spec 12(c) `reconnected` example fix; F5 Apple Studio Display top mode 5120x2880; F6 golden `.txt` trailing blank lines; F7 realistic cable latency in synthetic fixtures; F8 `tb:`/`drm:` groups never pair as `reconnected`.

Out of scope: CHG-05 charger hold-back hint, the 240 W/EPR rule, Devices5 removal. Devices5 stays byte-identical (`tests/dbus_interface.rs` unedited).
</domain>

<decisions>
## Implementation Decisions

### Source labels (OUT-01)
- **D-01:** One pure module `src/sources.rs` (always compiled) with `Source` enum (the seven tokens of spec 4.21, `Display` = token string) and one function `sources_for(&DeviceSummary) -> BTreeMap<&'static str, Source>` keyed by `section.key`. Text, CLI JSON and the Devices6 `sources` builder all call it, so the three outputs cannot drift. (inferred)
- **D-02:** Labeled set is the spec key-table rows (`cable.max_power_mw`=emarker_claim, `power.charger_max_mw`=charger_claim, `power.requested_mw`=negotiated, `battery.capacity_pct`=measured, `identity.vendor`=descriptor or database by `vendor_source`) plus the facts that follow the same rule: other `cable.*` decoded fields = emarker_claim; `power.pdos`, `power.contract_*` per trust (see D-12); `link.speed_mbps` negotiated; `link.capable_gen`/BOS = descriptor; `identity` names from usb.ids/hwdb/fingerprints = database; `kernel.*` = kernel; network `speed` = negotiated, error counters = measured; display EDID facts = descriptor, live mode = negotiated. A fact is labeled only when it is present. (inferred)
- **D-03:** Devices6 `sources` section: `a{sv}` of `section.key` -> `s` token, omitted when empty; `sources` already in `FEATURES`. Additive.
- **D-04:** Text: a dim trailing bracketed tag on the labeled bullet line, e.g. `Charger max: 65W ⟨dim⟩[charger claim]⟨/⟩`; token words with the underscore replaced by a space. Tags appear in `--list` and the tree; not in `--watch`-specific code (it reuses the renderers). All affected goldens regenerate with the reason "source tag". CLI JSON gets a top-level per-entry `sources` object with the same keys and tokens (additive). (inferred)

### `--report` (OUT-02)
- **D-05:** New pure module `src/report.rs` (always compiled, unit-testable): `cable_report(&[DeviceSummary]) -> Report { markdown, issue_url }`; `main.rs` adds `--report` (conflicts with `--json --list --tree --watch --raw --capture-sysfs`), prints the Markdown then a final line with the URL, exits 0. It never opens a browser and never does network I/O. (inferred, upstream `CableReport.swift`)
- **D-06:** Content: usbeehive version, kernel from sysfs-free `uname`-less source is skipped (no new facts); per Type-C port with a partner or cable: the e-marker decode, trust state and flags, charger profiles, verdicts, with source tags. Device strings (names, vendor, product) go in fenced code blocks (fence longer than any backtick run in the string). Serials, container ids and anything with `serial` in its key are never included. With no Type-C port data the report says so and the URL still points at the template. (inferred)
- **D-07:** URL: `https://github.com/abrauchli/usbeehive/issues/new?template=cable-report.yml&title=...&body=...`, every value percent-encoded (RFC 3986 unreserved kept), total length capped at 7500 bytes (GitHub rejects ~8 KB); over the cap the body is cut at a line boundary with a final line `(report truncated; paste the full Markdown above)`. Repo URL comes from `env!("CARGO_PKG_REPOSITORY")`. (inferred)
- **D-08:** `.github/ISSUE_TEMPLATE/cable-report.yml` is a GitHub issue form with a required `report` textarea (body id matched by `body=`), cable make/model input, and the host/charger/device inputs; plus `config.yml` is NOT added. (inferred)

### CHANGELOG and release (WIRE-05, OUT-03)
- **D-09:** CHANGELOG audit: walk `.planning/specs/DBUS-V6-DESIGN-SPEC.md` semantic ledger and every phase SUMMARY for wire/JSON-visible changes, signals (`DevicesChanged`, `VerdictChanged`, `reconnected`, `fault`), sections and keys; add what is missing, then retitle `## [Unreleased]` to `## [0.13.0] - <date>` and add a fresh empty `## [Unreleased]`. Update compare links if the file has them. (inferred)
- **D-10:** Release gate: Cargo.toml and Cargo.lock to 0.13.0 (lock updated by `cargo build`, not hand edit), README/AGENTS version mentions, `SchemaVersion`/`Version` tests that hard-code the version. Run the full AGENTS.md gate plus `scripts/dbus-smoke.sh`. Stop before push/tag/publish. (spec + user order)

### F1 Devices6 power trust
- **D-11:** The CLI rule (phase 4: battery power above the UCSI contract means the UCSI voltage/current are distrusted) is read from `DeviceSummary`/`PowerSummary` in one place and reused by the Devices6 `power` builder. (inferred)
- **D-12:** When distrusted, `power.contract_mv`, `power.requested_ma` (and derived `requested_mw`) are omitted, and `sources`/`power` publish `power.contract_trusted = false` (additive bool, absent when trusted) so a client can tell "omitted as untrusted" from "not known". Charger-claim keys (`charger_max_mw`, `pdos`) stay. Golden: `lenovo_ucsi_65w_pps` model view. (inferred)

### F2 Battery restart threshold
- **D-13:** `BatteryState` reads `charge_control_start_threshold` (reader, absent -> None) next to the end threshold. Devices6 `battery.charge_start_threshold_pct` (`y`, additive; design spec key table + CHANGELOG). (spec in task)
- **D-14:** Charging rule: "Charge limit reached" only when capacity >= end threshold. When capacity < end, capacity >= start threshold, AC online and not charging: a hold verdict reading that charging is paused until the battery falls below the start threshold ("Charging resumes below 75%"). Without a start threshold the old behavior applies to capacity >= end only. Goldens for both cases (78/80/75 and the at-limit case). (inferred)

### F3 Watch subsystems
- **D-15:** `WATCH_SUBSYSTEMS` in `src/main.rs` gains `net`, `drm`, `thunderbolt`, mirroring `DAEMON_SUBSYSTEMS` including its feature gating; one shared constant if the daemon's can be reached from both without a feature clash. (inferred)

### F4 Spec fix
- **D-16:** DBUS-V6-DESIGN-SPEC 12(c): the `reconnected` group example reads `notable` false. Also fix any other copy of it in the spec. (task)

### F5 Apple Studio Display EDID
- **D-17:** Investigate `src/edid/` for DisplayID 1.x/2.x extension parsing (type 0x70 block, detailed timing type I-III, Tiled Display Topology 0x12 which Studio Display uses for 5120x2880). If a parsing gap, fix with a unit test and golden diff; if the fixture EDID genuinely lacks the mode, document in the fixture comment and CHANGELOG. (task)

### F6 Golden trailing blank lines
- **D-18:** Find whether the blank line comes from the renderer (tree/list writes a trailing gap) or the harness. If renderer, end output with no stray blank line; regenerate all affected goldens in one commit with the reason. (task)

### F7 Cable latency fixtures
- **D-19:** The 16 cable fixtures and 6 battery fixtures that read "Cable trust: warned" only because of reserved latency 0 get a realistic latency (passive 1 m cable: latency field value matching spec, e.g. `1` for <10 ns, 3 m `3`..., active per cable length). Exactly one golden pins the reserved-latency warning (the existing one) plus one additional pin as ordered. Each golden diff is explained in the commit body. (task)

### F8 Grouping tb:/drm:
- **D-20:** Fix if small: give `tb:` and `drm:` ids a location key in `src/dbus/group.rs` pairing (tb: the router route/domain; drm: the connector name), with unit tests. If it is not small, record as a known limitation in spec and CHANGELOG. (task)

### Testing
- **D-21:** Targeted test after each task; full suites once per plan; whole gate at the end. Goldens regenerate only with `USBEEHIVE_UPDATE_GOLDEN=1` for explainable diffs. Hardware UAT stays pending (UCSI laptop: F1/F2 values; real display for F5).

### Claude's Discretion
Helper names, exact report prose, tag wording within D-04, plan split.
</decisions>

<canonical_refs>
## Canonical References

- `.planning/ROADMAP.md` Phase 9; `.planning/REQUIREMENTS.md` OUT-01..03, WIRE-05
- `.planning/specs/WHATCABLE-SYNC.md` items 14, 15
- `.planning/specs/DBUS-V6-DESIGN-SPEC.md` 2.2, 4.21, key table `sources.*`, 12(c)
- `AGENTS.md` pre-release gate; `CHANGELOG.md`
- `src/output.rs`, `src/main.rs`, `src/dbus/v6.rs`, `src/dbus/v6/{power,battery}.rs`, `src/battery.rs`, `src/verdict.rs`, `src/dbus/group.rs`, `src/edid/`, `tests/golden.rs`, `tests/golden/`
</canonical_refs>

<code_context>
## Existing Code Insights
- Goldens: `tests/golden.rs` renders fixtures to `.tree.txt`, `.list.txt`, `.json`, `.model.json`; regenerate with `USBEEHIVE_UPDATE_GOLDEN=1`.
- Devices6 sections come from `SECTION_BUILDERS` in `src/dbus/v6.rs`, one file per section.
- `sources` is already named in the spec and `FEATURES` but has no builder yet.
</code_context>

<specifics>
Run sequentially in the main checkout; GSD guard workaround per the run brief.
</specifics>

<deferred>
## Deferred Ideas
- CHG-05 charger hold-back hint, 240 W/EPR rule, Devices5 removal (open user decisions).
</deferred>
