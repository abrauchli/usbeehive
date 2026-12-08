# Phase 4: Battery-aware charging - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** unattended (no user questions; decisions come from the design spec, REQUIREMENTS.md and the Phase 3 file-touch map; `(inferred)` marks choices the artifacts do not fix)

<domain>
## Phase Boundary

Charging verdicts know the system battery state. A laptop at its charge limit, on hold or full is no longer reported as a charger, cable or sink problem. Delivers CHG-01..05: the power-supply reader, the battery-aware `charging` codes, the 5 s on-battery hold plus `power_supply` watch subscription, wording that never says UCSI figures are "delivered", and the charger hold-back hint with a VID/PID rating table. Out of scope: Phase 5-8 families, any new verdict family (Phase 4 extends `charging`), version bump and release.
</domain>

<decisions>
## Implementation Decisions

### Power-supply reader (CHG-01)
- **D-01:** New `src/battery.rs` (pure model: `BatteryState`, `BatteryStatus`, `ChargeBehaviour`, `ChargeType`, `PowerSupplies`) and `src/sysfs/battery.rs` (reader). Selection is by `type` (`Battery`, `Mains`, `USB`, `USB_C`...) and `scope`, never by name glob. `scope=Device` supplies (HID mouse/keyboard batteries) are skipped before any other attribute is read.
- **D-02:** Attributes: `status`, `capacity`, `charge_control_end_threshold`, `charge_behaviour` and `charge_types` (bracketed, via `reader::read_bracketed`; fall back to `charge_type`), `online` for AC/Mains/USB supplies. Missing or unparsable attributes are `None`, never errors.
- **D-03:** Several system batteries (two-battery ThinkPad BAT0+BAT1): *(inferred)* aggregate into one `BatteryState` for the verdict: capacity = mean of known capacities, status precedence Discharging > Charging > Not charging > Full > Unknown, threshold = the lowest known end threshold. The Devices6 `battery.name` is the first battery by name. `macsmc-battery` (Apple) and `ACAD` are handled by `type` like any other.
- **D-04:** `ucsi-source-psy-*` supplies (type `USB`, already read by `sysfs/typec.rs`) are not system batteries and not "AC" for `battery.ac_online` purposes beyond what `type=Mains`/USB-C online says (spec 5: any Mains or USB-C supply online).
- **D-05:** Fixtures are tmpdir sysfs trees built with `tests/fixture_builder.rs`: one per CHG-02 case, plus HID `scope=Device` mouse, `ACAD`, `macsmc-battery`, two-battery ThinkPad, no battery.

### Verdict codes and precedence (CHG-02)
- **D-06:** Extend the existing `charging` producer in `src/verdict.rs` and `Bottleneck`/classifier in `src/diagnostic.rs`; no new `Family`. New codes and severities exactly as spec 7.2: `battery_full` (info), `charge_limit_reached` (info, capacity >= numeric end threshold and status `Not charging`), `firmware_charge_limit` (info, hedged "battery-saver limit set by firmware", `charge_types` selected `Long_Life`/`Long Life` with no numeric threshold), `charging_on_hold` (notice, `inhibit-charge`/`inhibit-charge-awake`/`force-discharge`), `not_charging` (info, hedged, on AC with no explanation), `on_battery_with_charger` (warning, culprit `unknown`), `charger_held_back` (notice, culprit `cable`).
- **D-07:** Precedence (spec 7.2, pinned by fixtures): a `warning`-severity code wins (`cable_limit`, `cable_no_emarker`, `on_battery_with_charger`); else a battery code replaces `device_limit`, `sink_limit` and `fine`. Status `Unknown` produces no battery code and is never a fault. No battery present keeps the previous verdict unchanged.
- **D-08:** The old "often a battery charge limit" hedge text in `diagnostic.rs` (`DeviceLimit` and `SinkLimit` details) is removed; without a battery explanation those details state the figures only and say the device sets the draw. The Devices5 wire strings and `tests/dbus_interface.rs` stay untouched: Devices5 `charging_diag` only gets its detail text reworded where the hedge sat, and any change to a Devices5-visible string is checked against that test staying green *(inferred: if the test pins the hedge text, keep the Devices5 text and drop the hedge from Devices6 and the CLI only)*.
- **D-09:** The battery state reaches summary building through a new `BuildContext` field (`battery: Option<&BatteryState>`, `with_battery` setter), filled in `build_summaries`. `DeviceSummary` gains `battery: Option<BatteryState>` on `typec_port` summaries only. `ChargingDiagnostic::evaluate` gains a battery-aware sibling rather than changing its signature (the existing unit tests keep compiling).
- **D-10:** Devices6: section `battery` on every `typec_port` entry while a system battery exists, keys `battery.name/status/capacity_pct/charge_end_threshold_pct/charge_behaviour/charge_type/ac_online` per spec 5 and tables 4.26-4.28 (unmapped value -> `unknown`, absent fact -> no key, per the Phase 3 rule). New facts keys per spec 7.1. `battery` is already in `Features`; add nothing new except the section builder line.

### Hold filter and watch (CHG-03)
- **D-11:** `on_battery_with_charger` only appears after the condition (AC/USB-C online or a source contract present while status is `Discharging`) has held for 5 s. The hold lives in a small pure type (`BatteryHold`, in `src/battery.rs`) fed with `Instant`s, so it is unit-testable without sleeping. One-shot `usbeehive` never holds (`hold` disabled, answers at once). The daemon and `--watch` own a `BatteryHold` and request a timer wake at the hold deadline via the Phase 3 `Timer` wake.
- **D-12:** `power_supply` is added to `DAEMON_SUBSYSTEMS` and to the `--watch` subscription list. The change fingerprint excludes `capacity` (a capacity tick alone emits no change signal); status, threshold, behaviour, types and online are fingerprinted. Capacity still appears in output rendered for a real change.

### Wording (CHG-04)
- **D-13:** No user-visible string, doc comment on the wire contract, or fixture golden says UCSI power figures are "delivered" or "measured". Use "negotiated", "requested", "offered". A test greps verdict and CLI text for the two words. Existing "delivered" wording found in `src/` output paths is fixed here.

### Charger hold-back hint (CHG-05)
- **D-14:** New data module `src/charger_ratings.rs` with `pub const CHARGER_RATINGS: &[ChargerRating { vid, pid, rated_mw, name }]` and `lookup(vid, pid)`. Built from public sources for Apple USB-C chargers first (Apple VID 0x05AC; the 29/30/61/67/70/96/140 W adapters, from their published ratings and PD Product VDO PIDs documented in public PD dumps, WhatCable's own table and Apple support specs). Each entry carries a source comment; the table is small, documented in the module docs and in AGENTS.md. Only entries with a trustworthy PID mapping ship; others are dropped. Rated >= 65 W only is what the hint uses.
- **D-15:** The hint fires when: partner VID/PID is in the table with `rated_mw` >= 65 W, every source PDO offers <= 3 A, and the cable had no e-marker read (`cable` absent or no VDO read). Verdict `charger_held_back`, severity `notice`, culprit `cable`, hedged text "cable may be limiting charging" (ends in a hedge, no remedy words). Precedence: below `cable_limit` and battery codes `battery_full`/`charge_limit_reached` (a full battery explains small draw) *(inferred)*; above `device_limit`/`sink_limit`/`fine`. If no trustworthy VID/PID data can be found, stop and report (instruction from the orchestrator).


### Coordinator decisions after research (2026-12-07, supersede earlier D-08, D-09, D-14, D-15 where they differ)
- **D-16:** CHG-05 is left out of the Phase 4 plans: pending user decision (no trustworthy VID/PID rating data; Apple chargers report VID 0 in PD identity). The `charging` verdict code is structured so a `charger_held_back` rule slots in later as one more rule in the ordered rule list, with no reshaping. No `charger_ratings.rs`, no `charger_held_back` code, no hold-back facts keys in this phase. REQUIREMENTS.md and STATE.md mark CHG-05 as pending user decision.
- **D-17:** Devices5 stays byte-identical: no new Devices5 keys, no change to `charging_diag` strings, `DeviceChanged` behavior or fingerprints. Battery state therefore lives in a new typed `DeviceSummary` field (`battery`, `charging_verdict` style, `skip_serializing_if = "Option::is_none"`) and feeds only the Devices6 `charging` verdict, the Devices6 `battery` section, the CLI text and the Devices6 change fingerprint. *(inferred: where a hedge sentence or "charger can deliver" sits in a string Devices5 publishes, Devices5 keeps its text so it stays byte-identical; the reworded text, "charger offers" and no "often a battery charge limit" hedge, applies to CLI output, Devices6 and the new battery-aware verdict path.)*
- **D-18:** Reword "charger can deliver" to "charger offers" in CLI and Devices6 text (goldens regenerated and reviewed).
- **D-19:** Keep the two inferred battery rules from research: a 5-point tolerance below the end threshold counts as "at the limit", and Discharging at the limit while on AC counts as "limit reached".
- **D-20:** `battery` is added to `FEATURES` (research found it was missing) and the three exact-list tests are updated.

### Claude's Discretion
- Module-internal names and the exact detail wording (subject to remedy-free rule from `verdict.rs` tests).
- Whether the hold is stored in `DeviceManager` or the callers (daemon, watch) *(inferred: callers own it, manager stays stateless)*.

</decisions>

<canonical_refs>
## Canonical References

- `.planning/ROADMAP.md` Phase 4 - goal and five success criteria
- `.planning/REQUIREMENTS.md` CHG-01..05
- `.planning/specs/DBUS-V6-DESIGN-SPEC.md` section 2.1 (battery section placement), 4.8, 4.26-4.28, 5 (`battery.*` keys), 7.1 (facts keys), 7.2 `charging` table and precedence rule, phase 4 block of the implementation hand-off; the "User decisions" block at the top
- `.planning/specs/DBUS-V6-CONSUMER-SPEC.md` - consumer view of `charging` / `battery`
- `.planning/phases/03-model-refactor-and-devices6-skeleton/03-10-SUMMARY.md` - file-touch map for Phases 4-8 and the unmapped-value rule
- `AGENTS.md` - layout, "Adding a Devices6 section or verdict family" recipe, pre-release gate commands
- `src/diagnostic.rs`, `src/verdict.rs` (`charging` producer), `src/summary/context.rs`, `src/summary/typec.rs`, `src/sysfs/manager.rs` (`build_summaries`), `src/sysfs/reader.rs` (`read_bracketed`), `src/sysfs/typec.rs` (UCSI psy read), `src/dbus/v6.rs`, `src/dbus/v6/power.rs`, `src/dbus/v6/verdicts.rs`, `src/bin/usbeehived.rs` (`DAEMON_SUBSYSTEMS`), `src/watch.rs`, `src/output.rs`
- `tests/dbus_interface.rs` - frozen Devices5 contract, must stay unedited and green
</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `reader::read_bracketed` / `parse_bracketed`: ready for `charge_behaviour` and `charge_types` (added in Phase 3 for this phase).
- `Sysfs::power_supply_dir()`; UCSI supply reader in `sysfs/typec.rs`.
- `verdict::PRODUCERS`, `Culprit::Battery` (exists), `FactValue`, `known_uint`.
- `sysfs/capture.rs` already filters HID `-battery` entries and strips serial numbers.

### Established Patterns
- Token fns: absent -> no key, unmapped -> `unknown`.
- Pure model plus reader split; tmpdir sysfs fixtures; goldens regenerated only deliberately with `USBEEHIVE_UPDATE_GOLDEN=1`.
- `BuildContext` is `#[non_exhaustive]`, `Copy`; add a borrowed field.

### Integration Points
- `build_summaries` in `sysfs/manager.rs` (read supplies, pass via context), `Snapshot` fingerprint in the same file, `DAEMON_SUBSYSTEMS`, `watch` default subsystems, `v6.rs` `SECTION_BUILDERS`.
</code_context>

<specifics>
## Specific Ideas

User-supplied captures `yogi-charging*.json` (untracked, never committed) show a real UCSI laptop; use only as reference for realistic values.
</specifics>

<deferred>
## Deferred Ideas

- Per-battery Devices6 entries (the spec rides one `battery` section on the port).
- Third-party charger brands in the rating table beyond what public data supports (later release).
- Hardware UAT on the user's UCSI laptop (battery verdicts): pending human UAT.
</deferred>

---

*Phase: 4-Battery-aware charging*
*Context gathered: 2026-12-07*
