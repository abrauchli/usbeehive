# Phase 4: Battery-aware charging - Research

**Researched:** 2026-12-07
**Domain:** Linux `power_supply` sysfs ABI, the usbeehive charging classifier, Devices6 `battery` section and `charging` verdict codes, watch/daemon hold timing
**Confidence:** HIGH for the codebase seams and the kernel ABI; LOW (blocking) for the CHG-05 rating table

## Summary

Phase 4 is additive work on seams Phase 3 left for it. A new pure model (`src/battery.rs`) and reader (`src/sysfs/battery.rs`) read `/sys/class/power_supply` by `type` and `scope`. The aggregated battery state reaches `from_typec_port_in` through a new `BuildContext` field. A battery-aware sibling of `ChargingDiagnostic::evaluate` produces the seven new `charging` codes, and the existing `charging` producer in `verdict.rs` publishes them. The kernel ABI is clear and verified against `power_supply_sysfs.c`. Spelling details that matter: `charge_types` prints `Long_Life` with an underscore and brackets, `charge_type` prints `Long Life` with a space and no brackets, and status is `Not charging` with a space. `scope` is often absent (treat as System), and it is the only reliable way to drop HID and `apple_mfi_fastcharge` peripheral supplies.

One structural finding the CONTEXT does not spell out: Devices5 publishes `charging_diag.bottleneck` as `format!("{:?}", d.bottleneck)`, and `SnapshotDiff::newly_degraded` (Devices5 `CapabilityDegraded`) keys on `charging_diag.is_warning`. If the battery-aware result were written into `charging_diag`, Devices5 would publish new bottleneck strings and fire `CapabilityDegraded` for `on_battery_with_charger`. That breaks the D-08 freeze. **Keep `charging_diag` as the battery-unaware Devices5 diagnostic** (only its hedge text reworded) and store the battery-aware diagnostic in a separate typed field. Devices6, the CLI text and the CLI JSON read that field.

**CHG-05 is blocked.** No trustworthy public VID/PID-to-rated-watts mapping exists for Apple USB-C chargers. WhatCable rates Apple chargers from the charger's **name** ("96W USB-C Power Adapter", read over Apple's proprietary UVDM channel and macOS AdapterDetails), never from a VID/PID table. Its source says "Nothing reliable rates a non-Apple charger." The only public Apple charger identifier found is UVDM model `0x7002` for one 96 W adapter, from a single user report. In that same report the standard PD Discover Identity read VID 0 / PID 0. Linux does not read Apple UVDM, so this value cannot be matched against `identity/product` on Linux. Per D-15 ("If no trustworthy VID/PID data can be found, stop and report"), the table must not ship invented rows. See the Open Questions for the options.

**Primary recommendation:** Build CHG-01..04 as designed, plus the CHG-05 classifier logic with an injectable rating table. Ship `CHARGER_RATINGS` empty, and escalate CHG-05's data question to the user before planning commits to success criterion 5.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Power-supply reader (CHG-01)
- **D-01:** New `src/battery.rs` (pure model: `BatteryState`, `BatteryStatus`, `ChargeBehaviour`, `ChargeType`, `PowerSupplies`) and `src/sysfs/battery.rs` (reader). Selection is by `type` (`Battery`, `Mains`, `USB`, `USB_C`...) and `scope`, never by name glob. `scope=Device` supplies (HID mouse/keyboard batteries) are skipped before any other attribute is read.
- **D-02:** Attributes: `status`, `capacity`, `charge_control_end_threshold`, `charge_behaviour` and `charge_types` (bracketed, via `reader::read_bracketed`; fall back to `charge_type`), `online` for AC/Mains/USB supplies. Missing or unparsable attributes are `None`, never errors.
- **D-03:** Several system batteries (two-battery ThinkPad BAT0+BAT1): *(inferred)* aggregate into one `BatteryState` for the verdict: capacity = mean of known capacities, status precedence Discharging > Charging > Not charging > Full > Unknown, threshold = the lowest known end threshold. The Devices6 `battery.name` is the first battery by name. `macsmc-battery` (Apple) and `ACAD` are handled by `type` like any other.
- **D-04:** `ucsi-source-psy-*` supplies (type `USB`, already read by `sysfs/typec.rs`) are not system batteries and not "AC" for `battery.ac_online` purposes beyond what `type=Mains`/USB-C online says (spec 5: any Mains or USB-C supply online).
- **D-05:** Fixtures are tmpdir sysfs trees built with `tests/fixture_builder.rs`: one per CHG-02 case, plus HID `scope=Device` mouse, `ACAD`, `macsmc-battery`, two-battery ThinkPad, no battery.

#### Verdict codes and precedence (CHG-02)
- **D-06:** Extend the existing `charging` producer in `src/verdict.rs` and `Bottleneck`/classifier in `src/diagnostic.rs`; no new `Family`. New codes and severities exactly as spec 7.2: `battery_full` (info), `charge_limit_reached` (info, capacity >= numeric end threshold and status `Not charging`), `firmware_charge_limit` (info, hedged "battery-saver limit set by firmware", `charge_types` selected `Long_Life`/`Long Life` with no numeric threshold), `charging_on_hold` (notice, `inhibit-charge`/`inhibit-charge-awake`/`force-discharge`), `not_charging` (info, hedged, on AC with no explanation), `on_battery_with_charger` (warning, culprit `unknown`), `charger_held_back` (notice, culprit `cable`).
- **D-07:** Precedence (spec 7.2, pinned by fixtures): a `warning`-severity code wins (`cable_limit`, `cable_no_emarker`, `on_battery_with_charger`); else a battery code replaces `device_limit`, `sink_limit` and `fine`. Status `Unknown` produces no battery code and is never a fault. No battery present keeps the previous verdict unchanged.
- **D-08:** The old "often a battery charge limit" hedge text in `diagnostic.rs` (`DeviceLimit` and `SinkLimit` details) is removed; without a battery explanation those details state the figures only and say the device sets the draw. The Devices5 wire strings and `tests/dbus_interface.rs` stay untouched: Devices5 `charging_diag` only gets its detail text reworded where the hedge sat, and any change to a Devices5-visible string is checked against that test staying green *(inferred: if the test pins the hedge text, keep the Devices5 text and drop the hedge from Devices6 and the CLI only)*.
- **D-09:** The battery state reaches summary building through a new `BuildContext` field (`battery: Option<&BatteryState>`, `with_battery` setter), filled in `build_summaries`. `DeviceSummary` gains `battery: Option<BatteryState>` on `typec_port` summaries only. `ChargingDiagnostic::evaluate` gains a battery-aware sibling rather than changing its signature (the existing unit tests keep compiling).
- **D-10:** Devices6: section `battery` on every `typec_port` entry while a system battery exists, keys `battery.name/status/capacity_pct/charge_end_threshold_pct/charge_behaviour/charge_type/ac_online` per spec 5 and tables 4.26-4.28 (unmapped value -> `unknown`, absent fact -> no key, per the Phase 3 rule). New facts keys per spec 7.1. `battery` is already in `Features`; add nothing new except the section builder line.

#### Hold filter and watch (CHG-03)
- **D-11:** `on_battery_with_charger` only appears after the condition (AC/USB-C online or a source contract present while status is `Discharging`) has held for 5 s. The hold lives in a small pure type (`BatteryHold`, in `src/battery.rs`) fed with `Instant`s, so it is unit-testable without sleeping. One-shot `usbeehive` never holds (`hold` disabled, answers at once). The daemon and `--watch` own a `BatteryHold` and request a timer wake at the hold deadline via the Phase 3 `Timer` wake.
- **D-12:** `power_supply` is added to `DAEMON_SUBSYSTEMS` and to the `--watch` subscription list. The change fingerprint excludes `capacity` (a capacity tick alone emits no change signal); status, threshold, behaviour, types and online are fingerprinted. Capacity still appears in output rendered for a real change.

#### Wording (CHG-04)
- **D-13:** No user-visible string, doc comment on the wire contract, or fixture golden says UCSI power figures are "delivered" or "measured". Use "negotiated", "requested", "offered". A test greps verdict and CLI text for the two words. Existing "delivered" wording found in `src/` output paths is fixed here.

#### Charger hold-back hint (CHG-05)
- **D-14:** New data module `src/charger_ratings.rs` with `pub const CHARGER_RATINGS: &[ChargerRating { vid, pid, rated_mw, name }]` and `lookup(vid, pid)`. Built from public sources for Apple USB-C chargers first (Apple VID 0x05AC; the 29/30/61/67/70/96/140 W adapters, from their published ratings and PD Product VDO PIDs documented in public PD dumps, WhatCable's own table and Apple support specs). Each entry carries a source comment; the table is small, documented in the module docs and in AGENTS.md. Only entries with a trustworthy PID mapping ship; others are dropped. Rated >= 65 W only is what the hint uses.
- **D-15:** The hint fires when: partner VID/PID is in the table with `rated_mw` >= 65 W, every source PDO offers <= 3 A, and the cable had no e-marker read (`cable` absent or no VDO read). Verdict `charger_held_back`, severity `notice`, culprit `cable`, hedged text "cable may be limiting charging" (ends in a hedge, no remedy words). Precedence: below `cable_limit` and battery codes `battery_full`/`charge_limit_reached` (a full battery explains small draw) *(inferred)*; above `device_limit`/`sink_limit`/`fine`. If no trustworthy VID/PID data can be found, stop and report (instruction from the orchestrator).

### Claude's Discretion
- Module-internal names and the exact detail wording (subject to remedy-free rule from `verdict.rs` tests).
- Whether the hold is stored in `DeviceManager` or the callers (daemon, watch) *(inferred: callers own it, manager stays stateless)*.

### Deferred Ideas (OUT OF SCOPE)
- Per-battery Devices6 entries (the spec rides one `battery` section on the port).
- Third-party charger brands in the rating table beyond what public data supports (later release).
- Hardware UAT on the user's UCSI laptop (battery verdicts): pending human UAT.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| CHG-01 | `sysfs/battery.rs` reads `/sys/class/power_supply` batteries and AC supplies by `type`/`scope` (never name globs, ignore `scope=Device`): status, capacity, `charge_control_end_threshold`, `charge_behaviour`, `charge_types`, `online` | Kernel ABI inventory (exact spellings, verified in `power_supply_sysfs.c`); supply-selection rules; vendor attribute matrix; reader pattern on `reader::read_bracketed`; capture extension |
| CHG-02 | Charging verdicts: battery full / not charging; charge limit reached; charger connected but running on battery; charging on hold; hedged vendor limits; `Unknown` never a fault; old hedge replaced | Classifier algorithm and precedence ladder; Devices5 isolation (separate typed field); hedge locations (only `diagnostic.rs:128,139`, test `:334`); goldens do not pin the hedge |
| CHG-03 | 5 s hold only in daemon and `--watch`; one-shot never waits; `power_supply` subscription; capacity-free fingerprint | `BatteryHold` design (port of WhatCable `ChargerHeldOffHold.step`); `refresh_and_send`'s generic `R` carries the wake; `run_loop_with` already supports timer wakes; fingerprint split v5/v6 |
| CHG-04 | Wording never claims UCSI figures are "delivered" | Full occurrence audit; only the user-visible "measured" is the `hub_power` detail; "charger can deliver" is a PDO claim (decision noted) |
| CHG-05 | Charger hold-back hint with a VID/PID rating table | Classifier gates from WhatCable `ChargerCableHint` (65 W floor, 5 W margin, every offer known and at most 3 A). **Rating data: none trustworthy, BLOCKED** |
</phase_requirements>

## Project Constraints (from AGENTS.md)

The repo keeps project instructions in `AGENTS.md`. There is no project `CLAUDE.md`.

- Rust 2021, MSRV 1.85; `#![warn(missing_docs)]`, `#![deny(unsafe_code)]`. Every new public item needs a doc comment, or the `cargo doc -D warnings` gate fails.
- **All sysfs reads go through `crate::sysfs::reader`.** Never use raw `std::fs` on `/sys` outside it.
- Missing sysfs paths return `None` or empty and never panic.
- Use `serde` derive for any type that may end up in `--json`.
- Pure types stay outside `sysfs` (feature-gated layers): `src/battery.rs` and `src/charger_ratings.rs` must compile under `--no-default-features`.
- Any change to CLI text, CLI JSON or the model lands as a **reviewed golden diff in the same commit**. Regenerate with `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden`.
- New golden scenario: one `#[test]` fn in `tests/golden.rs` with a doc comment naming the real-world case, plus its name in `SCENARIOS`.
- **Devices5 is frozen:** never add to `DEVICES5_PROPERTY_KEYS`, never edit `tests/dbus_interface.rs` or a Devices5 member doc comment (they render into its pinned introspection XML).
- Devices6 recipe: a section is one `src/dbus/v6/<section>.rs` builder plus one `SECTION_BUILDERS` line plus one `FEATURES` name. Each enum goes through an explicit `match` to its spec token; an absent fact publishes no key and an unmapped value publishes `unknown`.
- A new uevent subsystem is one entry in `DAEMON_SUBSYSTEMS`.
- Run `scripts/dbus-smoke.sh` after any change to `src/dbus/` or `src/bin/usbeehived.rs`.
- Pre-release gate (nine commands, see Validation Architecture) must pass; this phase does not bump the version.
- Global user rules: US spelling in prose. The kernel identifiers `charge_behaviour` and `ChargeBehaviour` keep the kernel's spelling (spec 4.27 says so). Commits are path-scoped. Never size work in human time.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Read `/sys/class/power_supply` (type, scope, status, thresholds) | `sysfs` reader (`src/sysfs/battery.rs`) | `sysfs::reader` helpers | AGENTS rule: all sysfs reads via `reader`; feature `sysfs` |
| Battery model, aggregation, token enums, `BatteryHold` | Pure core (`src/battery.rs`) | — | Must build with `--no-default-features`; clock-injected for tests |
| Charger rating table + lookup | Pure core (`src/charger_ratings.rs`) | — | Data only, no I/O |
| Battery-aware classification | Pure core (`src/diagnostic.rs`) | `src/summary/typec.rs` (call site) | Existing classifier home (D-06, D-09) |
| Verdict envelope, facts | `src/verdict.rs` `charging` producer | — | One producer per family; no new `Family` |
| Hold state across refreshes | Callers: `dbus::State` (daemon) and `main.rs` `run_watch` | `DeviceManager::refresh_with_hold` (stateless API) | D-11 + discretion: manager stays stateless |
| Wake scheduling | `watch::run_loop_with` (`Timer` reason) | `emit::refresh_and_send` return value `R` | Phase 3 seam exists |
| Change fingerprint | `src/sysfs/manager.rs` `state_fingerprint_with` | — | Diff lives there |
| Wire: `battery` section | `src/dbus/v6/battery.rs` | `src/dbus/v6.rs` registry | Recipe |
| CLI text and JSON | `src/output.rs` | — | CLI owns English display prose |
| Capture of battery supplies | `src/sysfs/capture.rs` | — | "Capture copies what usbeehive reads" (AGENTS) |

## Standard Stack

No new dependencies. Everything is `std` plus crates already in the tree.

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| `std::time::Instant` / `Duration` | std | `BatteryHold` clock injection | Same pattern as `watch::Debounce` [VERIFIED: src/watch.rs:222-232] |
| `serde` (derive) | already a dependency | Serialize `BatteryState` into `--json` and the model | AGENTS convention |
| `udev` (via `watch`) | already a dependency | `power_supply` subscription through `MonitorBuilder::match_subsystem` | Existing `Watcher::with_config` loop [VERIFIED: src/watch.rs:124-128] |
| `zbus` | already a dependency | Devices6 `battery` section values (`u`, `s`, `b`) | Existing |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| Reading `/sys/class/power_supply` | UPower D-Bus (`org.freedesktop.UPower`) | Rejected: adds a runtime service dependency, does not expose `charge_types` or `charge_behaviour`, and breaks fixture replay (`--sysfs-root`) |
| A VID/PID rating table | Name-based rating (WhatCable) | Linux has no charger name: the kernel never reads Apple UVDM [ASSUMED]. Not available |

**Installation:** none.

## Package Legitimacy Audit

No external packages are installed by this phase. `Cargo.toml` and `Cargo.lock` must stay unchanged. Check with `git diff --exit-code Cargo.toml Cargo.lock` and `cargo +1.85 build --locked --all-features`.

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| (none) | — | — | — | — | — | — |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Kernel `power_supply` ABI inventory (research focus 2)

Sources: `Documentation/ABI/testing/sysfs-class-power` [CITED: raw.githubusercontent.com/torvalds/linux/master/Documentation/ABI/testing/sysfs-class-power] and `drivers/power/supply/power_supply_sysfs.c` [CITED: raw.githubusercontent.com/torvalds/linux/master/drivers/power/supply/power_supply_sysfs.c]. Both were fetched this session.

| Attribute | Exact values (as printed) | Format | Where specified |
|---|---|---|---|
| `type` | `Unknown`, `Battery`, `UPS`, `Mains`, `USB`, `USB_DCP`, `USB_CDP`, `USB_ACA`, `USB_C`, `USB_PD`, `USB_PD_DRP`, `BrickID`, `Wireless` | plain | `POWER_SUPPLY_TYPE_TEXT` in `power_supply_sysfs.c`. The ABI doc lists only "Battery", "UPS", "Mains", "USB", "Wireless"; the legacy `USB_*` and `BrickID` strings remain in the source table |
| `scope` | `Unknown`, `System`, `Device` | plain | `POWER_SUPPLY_SCOPE_TEXT`. **No entry in the ABI doc.** Only drivers that set it publish it; absent means System [ASSUMED: ACPI batteries do not publish `scope`] |
| `status` | `Unknown`, `Charging`, `Discharging`, `Not charging`, `Full` | plain, note the **space** in `Not charging` | ABI doc (May 2007) + `POWER_SUPPLY_STATUS_TEXT` |
| `capacity` | 0..100 | integer percent | ABI doc |
| `charge_control_start_threshold` | 0..100 | integer percent | ABI doc (April 2019) |
| `charge_control_end_threshold` | 0..100 | integer percent; the driver rounds to supported values; reading shows the applied one | ABI doc (April 2019). The doc says hardware with a single fixed limit should use `charge_types` "Long Life" instead |
| `charge_type` | `Unknown`, `N/A`, `Trickle`, `Fast`, `Standard`, `Adaptive`, `Custom`, `Long Life`, `Bypass` | **plain, with a space** (`Long Life`) | ABI doc (July 2009) + `POWER_SUPPLY_CHARGE_TYPE_TEXT` |
| `charge_types` | same set | **bracketed, spaces escaped to `_`**: `Fast Standard [Long_Life]` | ABI doc (December 2024); `power_supply_charge_types_show` → `power_supply_show_enum_with_available` + `power_supply_escape_spaces` (`strreplace(buf, ' ', '_')`). The active value is wrapped as `"[%s] "` |
| `charge_behaviour` | `auto`, `inhibit-charge`, `inhibit-charge-awake`, `force-discharge` | bracketed: `[auto] inhibit-charge force-discharge` | ABI doc (November 2021) + `POWER_SUPPLY_CHARGE_BEHAVIOUR_TEXT`, same `show_enum_with_available` helper |
| `online` | `0` offline, `1` online fixed, `2` online programmable | integer; treat `!= 0` as online | ABI doc (USB section) |
| `usb_type` | `Unknown`, `SDP`, `DCP`, `CDP`, `ACA`, `C`, `PD`, `PD_DRP`, `PD_PPS`, `BrickID`, ... | bracketed | ABI doc; not needed this phase |

Consequences for the reader:
1. `charge_types` goes through `reader::read_bracketed` and yields `selected = "Long_Life"`. The `charge_type` fallback goes through `reader::read_attr` and yields `"Long Life"` (one token with a space). `parse_bracketed` splits on whitespace and would return `None` for it. The token map must accept both `Long_Life` and `Long Life` and map both to `long_life`.
2. Map `N/A` to "no key" (spec 4.28) and `Unknown` to `unknown`. Spec tables 4.26 and 4.28 list kernel `Unknown` as a row mapping to the token `unknown`, so it **publishes `unknown`**. That differs from the Phase 3 rule "kernel-`unknown` input → no key" used for other tables; the spec table wins (03-10 made spec section 4 authoritative).
3. `charge_behaviour`: `read_bracketed`. Postel fallback: if it returns `None` but `read_attr` gives a single token with no brackets, treat that token as the selection (older or out-of-tree drivers) [ASSUMED: such drivers exist].
4. `status`: read with `read_attr` and match exactly: `"Charging"`, `"Discharging"`, `"Not charging"`, `"Full"`, `"Unknown"`. Anything else is `BatteryStatus::Unknown` and publishes `unknown`.

### Vendor charge-limit attribute matrix (which attribute carries the limit)

Selection never needs this list: the reader keys on attribute presence. It is here so fixtures model real machines. The driver attributions below are training knowledge unless marked otherwise.

| Platform / driver | Supply names | Limit attributes | Notes |
|---|---|---|---|
| ACPI battery + ThinkPad `thinkpad_acpi` | `BAT0`, `BAT1`; AC `AC` | `charge_control_start_threshold`, `charge_control_end_threshold`, `charge_behaviour` (`auto inhibit-charge force-discharge`) | Two batteries on some models; at the limit `status` reads `Not charging` [ASSUMED] |
| Lenovo IdeaPad / Yoga / ThinkBook `ideapad-laptop` | `BAT0` or `BAT1` (battery extension `ideapad_laptop`) | `charge_types` `Standard [Long_Life]`, or `Fast Standard Long_Life` on GBMD v2 | **No numeric threshold**: conservation mode stops at 60-80 % depending on model [CITED: lkml.org/lkml/2025/11/6/14, lkml.org/lkml/2025/11/10/793]. This is the likely case on the user's Yoga ("yogi") → `firmware_charge_limit` |
| ASUS `asus-wmi` | `BAT0`, `BAT1`, `BATT`, `BATC` | `charge_control_end_threshold` | [ASSUMED] |
| Dell `dell-laptop` | `BAT0` | `charge_types` (Trickle/Fast/Standard/Adaptive/Custom) + start/end thresholds when Custom | [ASSUMED] |
| Framework / Chromebooks `cros_charge-control` | `BAT0` / `BAT1` | `charge_behaviour`, start/end thresholds | [ASSUMED] |
| LG `lg-laptop`, Toshiba `toshiba_acpi`, Samsung `samsung-galaxybook` | `BAT0`/`BAT1`/`CMB0` | `charge_control_end_threshold` (often 80 or 100 only) | [ASSUMED] |
| Huawei `huawei-wmi`, MSI `msi-ec`, System76 `system76_acpi` | `BAT0`/`BAT1` | start/end thresholds | [ASSUMED] |
| Apple Silicon `macsmc-power` | `macsmc-battery` (type Battery), `macsmc-ac` (type Mains) | `charge_behaviour`, start/end thresholds (writable only with SMC `CHWA`/`CHLS` keys) | Patch series v1-v7 (Jan-Feb 2026); the search results do not show whether it is merged [CITED: spinics.net/lists/kernel/msg5992557.html, lkml.iu.edu/2602.2/01554.html] |
| AC adapters | `AC`, `ACAD`, `ADP0`, `ADP1`, `AC0` | type `Mains`, `online` | Names vary, so select by type only |
| UCSI | `ucsi-source-psy-USBC000:00N` | type `USB` [ASSUMED], `online` = partner sourcing to us | Already read by `sysfs/typec.rs` by name; counts toward `ac_online` (USB-C supply) |
| Peripherals | `hid-<MAC>-battery`, `hidpp_battery_N`, `wacom_battery_N`, `ps-controller-battery-<MAC>`, `apple_mfi_fastcharge` | `scope=Device` | Must be skipped **for every type**: `apple_mfi_fastcharge` is a type `USB` with scope Device [ASSUMED], and without the scope check it would make `ac_online` true |

### Supply selection rules (research focus 3)

Apply these per entry in `class/power_supply`, in this order:
1. Read `scope` first. `Device` → skip. Read nothing else, not even `type`. Absent, `System` or `Unknown` → continue.
2. Read `type`:
   - `Battery` → a system battery. Read `status`, `capacity`, `charge_control_end_threshold`, `charge_behaviour`, `charge_types` (fallback `charge_type`), and optionally `charge_control_start_threshold` (see Pitfall 4).
   - `Mains`, `USB`, `USB_C`, `USB_PD`, `USB_PD_DRP`, `USB_DCP`, `USB_CDP`, `USB_ACA`, `BrickID`, `Wireless` → an external supply. Read `online` only.
   - `UPS`, `Unknown`, anything else → ignore.
3. `ac_online`: `Some(true)` if any external supply has `online != 0`, `Some(false)` if external supplies exist and none is online, `None` if no external supply is published (spec 5: "No AC supply published" → key absent).
4. Aggregate the batteries (D-03): sort by name, `name` = the first, status by the precedence Discharging > Charging > Not charging > Full > Unknown, capacity = mean of known values (rounded), end threshold = min of known values, behaviour = the "strongest" known value (force-discharge > inhibit-charge > inhibit-charge-awake > auto) *(inferred; D-03 does not fix it)*, charge type = first known.
5. No battery → `None`. Every battery code stays off and the old verdict is kept (D-07).

`Sysfs::power_supply_dir()` already exists: `self.root.join("class/power_supply")` [VERIFIED: src/sysfs/reader.rs:81-83]. `reader::subdirs` follows symlinks (`e.path().is_dir()`), so real `/sys/class/power_supply/*` links and plain fixture directories both enumerate.

## Architecture Patterns

### System Architecture Diagram

```
udev uevent (usb | typec | power_supply)          one-shot CLI / capture replay
          │                                                   │
          ▼                                                   ▼
 watch::run_loop_with ──Hotplug/Timer──► caller owns BatteryHold   DeviceManager::refresh()
 (Debounce, timer wake)                       │                    (hold disabled = immediate)
          ▲                                   ▼                              │
          │                   DeviceManager::refresh_with_hold(&mut hold, now)│
          │                                   │                              │
          │        ┌──────────────────────────┴──────────────────────────────┘
          │        ▼
          │   Sysfs reads: usb, typec (+ucsi psy), pd, thunderbolt, power_supply ──► PowerSupplies
          │        │                                                                 │ aggregate
          │        ▼                                                                 ▼
          │   Topology::build ──► on-battery condition? (Discharging && charger on any port || ac_online)
          │        │                         │
          │        │                 BatteryHold::observe(cond, now) ─► held: bool, wake: Option<Instant>
          │        ▼                         │
          │   BuildContext { topology, battery: Option<&BatteryState>, on_battery_held }
          │        │
          │        ▼
          │   from_typec_port_in:  charging_diag = evaluate(...)          (Devices5, battery-unaware)
          │                        charging      = evaluate_with_battery(...) (battery codes + CHG-05 hint)
          │                        battery       = ctx.battery.cloned()
          │        │
          │        ▼
          │   Snapshot { ..., battery } ──diff──► changed (v5 fp, no battery) / state_changed (v6 fp, battery minus capacity)
          │        │                              verdict_raised/updated/cleared (from verdicts(): charging producer reads `charging`)
          │        ▼
          └── wake ◄── State / run_watch return hold deadline
                   │
                   ├─► Devices5: DiagnosticEntry::from(charging_diag)  (unchanged)
                   ├─► Devices6: battery section (s.battery) + verdicts.charging (battery-aware)
                   └─► CLI text/JSON: battery-aware `charging` + battery line/object
```

### Recommended Project Structure (new and touched files)

```
src/
├── battery.rs                 # NEW pure: BatteryStatus, ChargeBehaviour, ChargeType, BatteryState,
│                              #   PowerSupplies (+aggregate), BatteryHold; token fns for 4.26-4.28
├── charger_ratings.rs         # NEW pure: ChargerRating, CHARGER_RATINGS (empty, see CHG-05), lookup()
├── diagnostic.rs              # Bottleneck +7 variants; evaluate_with_battery(); hedge text removed
├── verdict.rs                 # charging producer: reads the battery-aware field, new codes/sev/culprit/facts
├── summary/context.rs         # BuildContext + battery, on_battery_held, with_battery()
├── summary/mod.rs             # DeviceSummary + battery, + battery-aware charging field (skip_serializing_if none)
├── summary/typec.rs           # one call: fill battery + battery-aware diagnostic
├── sysfs/battery.rs           # NEW reader: impl Sysfs { fn power_supplies(&self) -> PowerSupplies }
├── sysfs/manager.rs           # Snapshot.battery; refresh_with_hold; build_summaries_with; v6 fingerprint
├── sysfs/capture.rs           # copy non-Device supplies (batteries, AC) besides ucsi psy
├── dbus/state.rs              # State owns BatteryHold + last wake
├── dbus/v6.rs                 # SECTION_BUILDERS + battery::battery; FEATURES + "battery"
├── dbus/v6/battery.rs         # NEW section builder
├── bin/usbeehived.rs          # DAEMON_SUBSYSTEMS + "power_supply"; callback returns wake
├── watch.rs                   # WatcherConfig default + "power_supply" (or explicit list in main.rs)
├── main.rs                    # run_watch → run_loop_with, owns BatteryHold, renders on real change
└── output.rs                  # battery-aware charging lines + battery line; JSON battery object
tests/
├── fixture_builder.rs         # write_power_supply(root, name, &[(attr, value)])
├── battery_scenarios.rs       # NEW (sysfs): one test per CHG-02 case + HID/ACAD/macsmc/2-battery/no battery
├── golden.rs + golden/        # new battery scenarios; epr_charger_spr_cable diff only if "deliver" reworded
└── dbus_v6_interface.rs       # battery section keys, new codes, FEATURES exact list + "battery"
```

### Pattern 1: Keep Devices5 on the battery-unaware diagnostic

**What:** two typed fields on `DeviceSummary`: the existing `charging_diag`, which is Devices5's source and stays the output of `ChargingDiagnostic::evaluate`, and a new battery-aware diagnostic that `verdict.rs::charging`, `output.rs` and the CLI JSON read.

**Why:** the Devices5 paths that would otherwise change:

```rust
// src/dbus/v5.rs:111-119 [VERIFIED: src/dbus/v5.rs:111-119]
impl From<Option<&ChargingDiagnostic>> for DiagnosticEntry {
    fn from(diag: Option<&ChargingDiagnostic>) -> Self {
        match diag {
            Some(d) => DiagnosticEntry {
                present: true,
                bottleneck: format!("{:?}", d.bottleneck),
```
```rust
// src/sysfs/manager.rs:174 [VERIFIED: src/sysfs/manager.rs:174]
let now_warn = s.charging_diag.as_ref().is_some_and(|d| d.is_warning);
```

If `on_battery_with_charger` (a warning) lived in `charging_diag`, Devices5 would emit `CapabilityDegraded` and a new `bottleneck` string `"OnBatteryWithCharger"`. The `charging_diag` doc comment on Devices5 (`src/dbus/v5.rs:99-101`) lists the bottleneck strings and is a Devices5 member doc, so it must not change either.

**Field naming:** at the planner's discretion. Suggestion: `charging: Option<ChargingDiagnostic>` (battery-aware), with `charging_diag` documented as "battery-unaware, Devices5 source". Mark both new `DeviceSummary` fields `#[serde(default, skip_serializing_if = "Option::is_none")]`. All 21 existing `model.json` goldens then stay byte-identical, which proves no regression. `data_rate` uses `#[serde(default)]` and publishes `null`; the skip is deliberate to avoid churn.

`DeviceSummary` is built by struct literal in `src/summary/typec.rs:68-94` and `src/summary/usb.rs`. Both literals get the new fields. No struct literal exists in `tests/` or `examples/` (grep found literal construction only inside `src/`).

### Pattern 2: Battery-aware classification ladder

Implement `ChargingDiagnostic::evaluate_with_battery(base: Option<ChargingDiagnostic>, inputs: &BatteryInputs) -> Option<ChargingDiagnostic>`. Keep `evaluate` unchanged apart from the hedge text, per D-09.

`port_has_charger` = `base.is_some()`, or the port's UCSI supply is `online` with a non-zero request while we sink. That covers UCSI laptops with no `usb_power_delivery` link (the yogi capture still had PD caps, but `summary/typec.rs:362-375` documents laptops without them).

```
if battery is None                → hint_or(base)                     (D-07: no battery keeps old verdict; CHG-05 still applies)
if !port_has_charger              → base                              (no battery codes on empty/sourcing ports)
battery_code =
  status Unknown / None           → none                              (D-07)
  behaviour inhibit-charge | inhibit-charge-awake | force-discharge → charging_on_hold   (checked BEFORE Discharging:
                                                                       force-discharge reads Discharging on AC)
  status Discharging:
      at_limit(capacity, end, start) && ac_online==Some(true) → charge_limit_reached  (Pitfall 5, inferred)
      on_battery_held             → on_battery_with_charger           (warning)
      else                        → none (hold pending: keep base)
  status Full                     → battery_full
  status Not charging:
      end threshold known && at_limit → charge_limit_reached
      charge_type == LongLife && end threshold None → firmware_charge_limit
      else                        → not_charging (hedged)
  status Charging                 → none
precedence (highest first):
  1 base cable_limit | cable_no_emarker            (warning, names a culprit and explains the rest; inferred tie-break)
  2 on_battery_with_charger                        (warning)
  3 battery_full | charge_limit_reached | firmware_charge_limit | charging_on_hold   (explain small draw)
  4 charger_held_back (CHG-05 hint)
  5 not_charging
  6 base device_limit | sink_limit | fine
```

D-15 fixes only "below `cable_limit` and `battery_full`/`charge_limit_reached`; above `device_limit`/`sink_limit`/`fine`". The placement of `firmware_charge_limit` and `charging_on_hold` above the hint, and of `not_charging` below it, is *(inferred)*: a limit or hold explains small draw as much as Full does, and `not_charging` is the unexplained case. Pin each row with a fixture.

Severity, culprit and facts come from spec 7.2, quoted verbatim [VERIFIED: .planning/specs/DBUS-V6-DESIGN-SPEC.md:1405-1411]:
```
| `battery_full` | `info` | `battery` | `battery_status`, `capacity_pct` |
| `charge_limit_reached` | `info` | `battery` | `capacity_pct`, `charge_end_threshold_pct` |
| `firmware_charge_limit` | `info` | `battery` | `charge_type`, `capacity_pct` |
| `charging_on_hold` | `notice` | `battery` | `charge_behaviour` |
| `not_charging` | `info` | `battery` | `battery_status`, `capacity_pct` |
| `on_battery_with_charger` | `warning` | `unknown` | `battery_status`, `charger_max_mw`, `requested_mw` |
| `charger_held_back` | `notice` | `cable` | `charger_max_mw`, `charger_rated_mw`, `partner_vendor_id`, `partner_product_id` |
```
The existing mapping to extend [VERIFIED: src/verdict.rs:357-365]:
```rust
match self.bottleneck {
    Bottleneck::NoCharger | Bottleneck::ChargerLimit => None,
    Bottleneck::CableLimit => Some("cable_limit"),
    Bottleneck::CableNoEMarker => Some("cable_no_emarker"),
    Bottleneck::DeviceLimit => Some("device_limit"),
    Bottleneck::SinkLimit => Some("sink_limit"),
    Bottleneck::Fine => Some("fine"),
}
```
`known_uint` drops a `0` fact, which is correct for capacity: a real `0 %` is rare and acceptable to omit. Token facts (`battery_status`, `charge_type`, `charge_behaviour`) are `FactValue::Str` (tokens from 4.26-4.28). The test helper `uint_facts` in `verdict.rs` panics on non-`UInt` facts ("charging facts are unsigned"), so battery-code tests need their own helper.

`is_warning` on the new diagnostic is `true` only for `OnBatteryWithCharger` (plus the existing cable codes).

### Pattern 3: `BatteryHold` (port of WhatCable `ChargerHeldOffHold.step`)

WhatCable's rule [CITED: ~/projects/oss/whatcable origin/main Sources/WhatCableCore/Power/ChargerHeldOffHold.swift, MIT]: hold 5 s, "the state only ever waits on the way IN", a false candidate ends the run at once, and one-shot reads "never wait".

```rust
// src/battery.rs (pure, std only)
pub const ON_BATTERY_HOLD: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default)]
pub struct BatteryHold { hold: Duration, since: Option<Instant> }

impl BatteryHold {
    pub fn new(hold: Duration) -> Self { BatteryHold { hold, since: None } }
    /// Feed this refresh's condition. Returns (held, wake): `held` publishes the
    /// verdict; `wake` is the instant to refresh again while pending.
    pub fn observe(&mut self, condition: bool, now: Instant) -> (bool, Option<Instant>) {
        if !condition { self.since = None; return (false, None); }
        let start = *self.since.get_or_insert(now);
        match start.checked_add(self.hold) {
            Some(due) if now < due => (false, Some(due)),
            _ => (true, None),
        }
    }
}
```
- One-shot `DeviceManager::refresh()` is `held = condition` (no `BatteryHold`), so goldens and `--capture-sysfs` answer at once.
- `DeviceManager::refresh_with_hold(&mut self, hold: &mut BatteryHold, now: Instant) -> Option<Instant>` returns the wake. The manager stays stateless (discretion).
- Daemon: `State` gains `battery_hold: BatteryHold` and `battery_wake: Option<Instant>`. `State::refresh` calls `refresh_with_hold(&mut self.battery_hold, Instant::now())`. In `usbeehived.rs` the `refresh_and_send` closure returns `(signals, state.battery_wake)` instead of `(signals, ())`. That works because the signature is generic in `R` [VERIFIED: src/dbus/emit.rs:482-486]: `pub async fn refresh_and_send<R>(state: &std::sync::Mutex<State>, emitter: &SignalEmitter<'_>, plan: impl FnOnce(&mut State) -> (Vec<Signal>, R)) -> R`. The callback returns `Ok(wake)`. `RefreshReason::Timer` already maps to `emit::Origin::Timer` (`usbeehived.rs:164-167`).
- CLI `--watch`: `run_watch` switches from `run_loop` (which discards wakes) to `run_loop_with` and owns a `BatteryHold`.
- Condition (system-wide, computed before building summaries): `battery.status == Discharging && (ac_online == Some(true) || any Type-C port has a charger)`. "Has a charger" = a paired PD port with non-empty `source_capabilities` via `Topology::pd_for_typec`, or `port.power_supply.online`. Exclude `charge_behaviour == force-discharge` from the condition, since that is an on-hold case.

### Pattern 4: Capacity-free fingerprint, Devices6 only

The current curated keys [VERIFIED: src/sysfs/manager.rs:311-317]:
```rust
const FINGERPRINTED_PROPERTY_KEYS: [&str; 5] = [
    "data_role",
    "usb_link_verdict",
    "port.peer_state",
    "power.source",
    "kernel.quirks",
];
```
Append a battery component to the **Devices6** state fingerprint (`state_fingerprint_with(s, false)`): `status|end_threshold|charge_behaviour|charge_type|ac_online` from `s.battery`, never `capacity`.

Recommendation *(inferred)*: leave the Devices5 fingerprint (`changed`, which drives Devices5 `DeviceChanged`) without battery state. Otherwise every battery status flip would wake Devices5 clients with no visible change in the entry, since Devices5 carries no battery. That breaks the documented invariant "`state_changed` is always a subset of `changed`" (`manager.rs:92-97`). Update that doc and compute the two lists independently. The alternative (battery in both) is simpler but changes frozen Devices5 signal behavior.

Verdict transitions need no change: `VerdictKey::is_transition_from` compares code and severity only [VERIFIED: src/verdict.rs:238-240], so a capacity change in `facts`, `summary` or `detail` is never a transition.

### Pattern 5: Devices6 `battery` section

`src/dbus/v6/battery.rs`: `fn battery(s, _ctx) -> Option<("battery", SectionMap)>`. It reads `s.battery` (set only on `typec_port` summaries) and leaves `BuildContext` unused, like the other builders. `entries()` in `src/dbus/v6.rs:205-227` rebuilds the context from the topology only, so reading from the summary avoids touching it. Keys and absence rules come from spec 5 [VERIFIED: .planning/specs/DBUS-V6-DESIGN-SPEC.md:1074-1080]: `battery.name` `s`, `battery.status` `s` (enum 4.26), `battery.capacity_pct` `u`, `battery.charge_end_threshold_pct` `u`, `battery.charge_behaviour` `s` (enum 4.27), `battery.charge_type` `s` (enum 4.28), `battery.ac_online` `b` ("No AC supply published" → absent).

Tokens are verbatim from spec 4.26-4.28 [VERIFIED: .planning/specs/DBUS-V6-DESIGN-SPEC.md:666-706]:
- 4.26: `charging`, `discharging`, `not_charging`, `full`, `unknown` (kernel `Unknown`, other)
- 4.27: `auto`, `inhibit_charge`, `inhibit_charge_awake`, `force_discharge`, `unknown` (other)
- 4.28: `trickle`, `fast`, `standard`, `adaptive`, `custom`, `long_life`, `bypass`, `unknown` (kernel `Unknown`, other); kernel `N/A` omits the key

**D-10 is factually off:** `battery` is **not** in `FEATURES` today [VERIFIED: src/dbus/v6.rs:130-143]:
```rust
pub const FEATURES: &[&str] = &[
    "identity", "link", "topology", "power", "typec", "cable", "trust", "kernel",
    "verdicts", "verdict:charging", "verdict:data_rate", "verdict:hub_power",
];
```
Add `"battery"`. It is the build's capability: a daemon with the battery reader can populate it, and spec 2.3 says Features distinguishes "built without" from "no battery". Update both exact-list tests: `src/dbus/v6.rs` (around lines 437-450) and `tests/dbus_v6_interface.rs` (around lines 1091-1106). `SECTION_BUILDERS.len()` is asserted to be `8` (`src/dbus/v6.rs:453`) and becomes `9`. `SCHEMA_VERSION` stays `1`: rule 9 counts only released daemons and 0.13.0 is unreleased.

### Anti-Patterns to Avoid
- **Selecting supplies by name** (`BAT*`, `AC*`): forbidden by CHG-01. Names vary (`CMB0`, `BATT`, `macsmc-battery`, `ACAD`, `ADP1`).
- **Reading `charge_type` through `read_bracketed`:** it is unbracketed and contains a space; `parse_bracketed` returns `None`.
- **Writing battery codes into `charging_diag`:** leaks into Devices5 (Pattern 1).
- **Raising `on_battery_with_charger` when `force-discharge` is set:** it is `charging_on_hold`.
- **Holding in one-shot mode:** goldens and `--capture-sysfs` reference JSON must answer at once.
- **Copying `hid-<MAC>-battery` in capture:** the MAC is personal data. Filter by `scope` before creating any link (`capture.rs:312` filters by name prefix today).

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Bracketed attribute parsing | A new parser | `reader::parse_bracketed` / `read_bracketed` [VERIFIED: src/sysfs/reader.rs:166-195] | Already rejects two selections, `[]`, nesting; never panics |
| Timer wakes / debounce | A sleep thread | `watch::run_loop_with` + `Debounce::set_timer` (callback return value) | Phase 3 seam; `Timer` refreshes are planned with `Origin::Timer` |
| Diff / transitions | Battery-specific signal logic | Generic `verdict_raised/updated/cleared` + Devices6 fingerprint | Spec 8.1; a new code needs no diff edit |
| Hold timing | Ad hoc `Instant` math in three callers | One pure `BatteryHold` | Testable without sleeping (D-11) |
| Serial stripping in capture | New strip logic | `PSY_STRIP` + `strip_uevent_serial` [VERIFIED: src/sysfs/capture.rs:76,81] (`&["serial_number"]`, `b"POWER_SUPPLY_SERIAL_NUMBER="`) | Batteries carry `serial_number` too |

## Runtime State Inventory

Not a rename or migration phase; included because a daemon and watch behavior change.

| Category | Items Found | Action Required |
|----------|-------------|-----------------|
| Stored data | None: the daemon persists nothing (`Generation` restarts at 1) | none |
| Live service config | A user-installed `usbeehived.service` user unit runs the old binary until restarted | none in code; the release notes mention restarting the unit |
| OS-registered state | udev subscriptions are per process; `power_supply` is added at start | none |
| Secrets/env vars | None | none |
| Build artifacts | None | none |

## Common Pitfalls

### Pitfall 1: `scope` usually absent
**What goes wrong:** treating a missing `scope` as "not System" drops every ACPI battery.
**How to avoid:** only the exact value `Device` excludes. Absent, `System` or `Unknown` keep the supply.
**Warning signs:** an empty battery section in a fixture that has `BAT0` without a `scope` file.

### Pitfall 2: `Long_Life` vs `Long Life`
**What goes wrong:** `firmware_charge_limit` never fires on IdeaPads (`charge_types` → `Long_Life`), or the `charge_type` fallback fails to parse.
**How to avoid:** the token function normalizes `_` and spaces before matching. Add two fixtures: one with `charge_types` `Fast Standard [Long_Life]`, one with only `charge_type` `Long Life`.

### Pitfall 3: `force-discharge` looks like "on battery"
**What goes wrong:** status `Discharging` on AC raises a warning.
**How to avoid:** the behaviour check precedes the status check, and the hold condition excludes it.

### Pitfall 4: Threshold hysteresis
**What goes wrong:** a ThinkPad set to start 75 / end 80 sits at 78 % `Not charging` after self-discharge. A strict `capacity >= end` check yields hedged `not_charging` instead of `charge_limit_reached`.
**How to avoid** *(inferred, beyond the spec's wording)*: `at_limit = capacity >= end.saturating_sub(5)`. WhatCable uses the same rule: limit = end threshold − 5, valid only when the threshold is at least 10 [CITED: whatcable BatteryChargeState.swift `isAtChargeLimit`]. As an alternative, also read `charge_control_start_threshold` and accept `capacity >= start`. Pick one and pin it with a fixture. The spec says "at or above end threshold", so record this as an inferred refinement.

### Pitfall 5: Discharging at the limit while on AC
**What goes wrong:** some ECs report `Discharging` while on AC once the end threshold is reached, letting the battery drift down to the start threshold [ASSUMED]. The result is a false `on_battery_with_charger` warning after the hold.
**How to avoid** *(inferred)*: if `ac_online == Some(true)` and a numeric end threshold exists and `at_limit`, classify as `charge_limit_reached`.

### Pitfall 6: Devices5 leakage
See Pattern 1. Test: a fixture with `on_battery_with_charger` must still give Devices5 `charging_diag.bottleneck` equal to the old value, and must not put a `CapabilityDegraded` in `plan_v5`.

### Pitfall 7: CHG-05 inputs rarely exist on Linux
**What goes wrong:** the hint is untestable on hardware. UCSI laptops often expose no partner identity: the user's capture shows `"vendorId": "0x0000"` on the charger port (`yogi-charging.json`, untracked reference). TCPM sends Discover Identity mainly as DFP, and a charging laptop is UFP [ASSUMED].
**How to avoid:** keep the hint pure and fixture-tested. Do not promise it in hardware UAT.

### Pitfall 8: Hold started by a D-Bus `Refresh`
**What goes wrong:** a `Refresh` method call runs `State::refresh` outside the loop, so its wake never reaches `Debounce`, and the verdict appears only at the next uevent or loop refresh.
**How to avoid:** acceptable. AC plug and unplug always emit a `power_supply` uevent, so the loop starts the hold itself. Optionally, the loop callback returns `state.battery_wake` read fresh on every call. Document it.

### Pitfall 9: `--watch` repainting on capacity ticks
**What goes wrong:** with `power_supply` subscribed, `run_watch` clears and repaints on every battery uevent (it renders unconditionally today, `main.rs:153-172`).
**How to avoid:** keep the previous snapshot; render on `Initial`, or when `mgr.snapshot().diff(&prev)` is non-empty (verdict transitions included). D-12: "a capacity tick alone emits no change", and capacity shows only in renders a real change caused.

### Pitfall 10: Remedy words and the CHG-04 word test
The existing guard [VERIFIED: src/verdict.rs:553]: `const REMEDY_WORDS: [&str; 5] = ["move ", "try ", "use a", "replace", "plug "];`. New text must avoid these. The current `hub_power` detail contains "measured": `"The figures are declared maxima (bMaxPower), not a measured draw"` [VERIFIED: src/verdict.rs:514]. Reword it in the same change (Devices6-only text), or the strict word test fails.

## Code Examples

### Reader skeleton (`src/sysfs/battery.rs`)
```rust
// All reads via reader (AGENTS). Names below are suggestions.
use super::reader::{self, Sysfs};
use crate::battery::{PowerSupplies, SupplyBattery};

impl Sysfs {
    /// System batteries and external supplies under `class/power_supply`,
    /// chosen by `type` and `scope`. `scope=Device` entries are skipped before
    /// any other attribute is read.
    pub fn power_supplies(&self) -> PowerSupplies {
        let mut out = PowerSupplies::default();
        for dir in reader::subdirs(self.power_supply_dir()) {
            if reader::read_attr(dir.join("scope")).as_deref() == Some("Device") {
                continue;
            }
            let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match reader::read_attr(dir.join("type")).as_deref() {
                Some("Battery") => out.batteries.push(SupplyBattery {
                    name,
                    status: reader::read_attr(dir.join("status")).as_deref().map(BatteryStatus::from_kernel),
                    capacity_pct: reader::read_int(dir.join("capacity")).and_then(|v| u8::try_from(v).ok()).filter(|v| *v <= 100),
                    end_threshold_pct: /* same, charge_control_end_threshold */,
                    charge_behaviour: /* read_bracketed(...).map(|b| b.selected) or single-token fallback */,
                    charge_type: reader::read_bracketed(dir.join("charge_types")).map(|b| b.selected)
                        .or_else(|| reader::read_attr(dir.join("charge_type")))
                        .as_deref().and_then(ChargeType::from_kernel), // None for "N/A"
                }),
                Some("Mains" | "USB" | "USB_C" | "USB_PD" | "USB_PD_DRP" | "USB_DCP"
                     | "USB_CDP" | "USB_ACA" | "BrickID" | "Wireless") => {
                    out.external_online.push(reader::read_int(dir.join("online")).is_some_and(|v| v != 0));
                }
                _ => {}
            }
        }
        out
    }
}
```
The type strings and status strings above are verbatim from `POWER_SUPPLY_TYPE_TEXT` and `POWER_SUPPLY_STATUS_TEXT` [CITED: power_supply_sysfs.c, fetched this session].

### Fixture helper (`tests/fixture_builder.rs`)
```rust
/// Write `<root>/class/power_supply/<name>/<attr>` files (plain dirs are
/// enough: `reader::subdirs` follows symlinks either way).
pub fn write_power_supply(root: &Path, name: &str, fields: &[(&str, &str)]) -> PathBuf {
    let dir = root.join("class/power_supply").join(name);
    fs::create_dir_all(&dir).unwrap();
    for (k, v) in fields { write_attr(&dir, k, v); }
    dir
}
```
Fixture matrix (D-05): `BAT0 Full 100`, `BAT0 Not charging 80` + `charge_control_end_threshold 80`, `BAT0 Not charging 78` + `end 80` (hysteresis), IdeaPad `charge_types "Fast Standard [Long_Life]"`, `charge_type "Long Life"` only, `charge_behaviour "auto [inhibit-charge] force-discharge"`, `force-discharge` + `Discharging` + AC online, `Discharging` + charger port (one-shot → `on_battery_with_charger`), `Unknown` status, `Charging`, HID `hid-aa:bb:..-battery` with `scope Device` + `type Battery` + `status Discharging` as the only battery (→ no battery section), `ACAD` Mains online, `macsmc-battery` + `macsmc-ac`, two-battery `BAT0` Charging + `BAT1` Not charging, no `power_supply` dir at all. Each runs on top of `cable_port` + `epr_charger` or a UCSI port from `tests/golden.rs`.

### Hedge removal (D-08): the only two user-visible sites
[VERIFIED: src/diagnostic.rs:127-128 and 138-139]:
```rust
"Negotiated {active_w}W of the {charger_max_w}W the charger offers — \
 often the device's own policy (battery charge limit or thermal)"
...
"Contract allows {active_w}W; the device requests up to {requested_w}W — \
 often a battery charge limit or thermal policy"
```
The unit test `device_limit_detail_carries_benign_hint` asserts the hedge (`diagnostic.rs:327-335`) and must be rewritten. **No golden pins either string:** no golden has `DeviceLimit` or `SinkLimit`. The goldens contain only `"bottleneck": "CableLimit"` (1) and `"Fine"` (2). `tests/dbus_interface.rs` asserts only `"CableLimit"` and that the detail contains `"60W"` and `"100W"` (lines 101, 164-167). Rewording is therefore safe for Devices5 tests. The D-08 fallback (keep the Devices5 text) is unnecessary. The docs mention the hedge as history in `README.md:303-304`, `CHANGELOG.md:603-604` and `src/dbus/mod.rs:185-186` (module docs, not a zbus member doc); leave them as history.

## CHG-04 wording audit (research focus 5)

Every occurrence of "deliver" or "measur" outside the "Power Delivery" name:

| Location | Text | User-visible? | Action |
|---|---|---|---|
| `src/diagnostic.rs:97` (CableLimit detail; Devices5, CLI, Devices6) | "Cable rated for {cable_max_w}W, but charger can deliver {charger_max_w}W" | yes | Not a UCSI figure (charger PDO). Recommend rewording to "…; the charger offers {charger_max_w}W" for vocabulary consistency (D-13 "offered"). Golden diff in `epr_charger_spr_cable.{list.txt,json,model.json}`; `tests/dbus_interface.rs` stays green (asserts `"60W"`/`"100W"` only). Planner decides; if kept, the word test must match `delivered` only |
| `tests/golden/epr_charger_spr_cable.list.txt:15`, `.json:13`, `.model.json:68` | "…but charger can deliver 140W" | yes (golden) | follows the row above |
| `src/verdict.rs:514` (`hub_power` over-budget detail, Devices6) | "…not a measured draw" | yes | reword (negated, but trips a strict grep) |
| `src/sysfs/manager.rs:732`, `src/dbus/v5.rs:553` (test vectors) | "…charger can deliver 100W" | no (tests) | update with the row above if reworded |
| `src/diagnostic.rs:19,25,54`, `src/dbus/v6/power.rs:5`, `src/dbus/mod.rs:76,155,172`, `src/dbus/v5.rs:28`, `src/typec.rs:120`, `src/summary/mod.rs:142`, `src/summary/typec.rs:363`, `src/summary/usb.rs:554`, `src/usb.rs:272`, `src/output.rs:99,361`, `src/power.rs:96,128`, `src/bos.rs:70` | doc comments, all negations ("not a measurement", "never measured") or unrelated | no (rustdoc; `v5.rs:28` is a Devices5 doc, frozen) | none; they already say "not measured" |
| `README.md:292`, `CHANGELOG.md:171,175,385,387,500,587,608,694,705` | prose, negations or history | docs | none (history); update README's sysfs table (line 330) for `power_supply` |
| `.planning/specs/DBUS-V6-DESIGN-SPEC.md` 4.21 `measured` source token | wire token for Phase 9 `sources` (battery capacity **is** measured) | future | not text, out of scope |

Test design: one integration test renders every golden scenario's `tree`, `list` and `json` view plus every `verdicts()` summary and detail from all fixtures, and asserts no case-insensitive whole-word `delivered` or `measured`. A unit test does the same over `ChargingDiagnostic` vectors.

## CHG-05 charger rating table (research focus 1): BLOCKED

**Verdict: no trustworthy public VID/PID → rated-watts rows exist for Apple USB-C chargers. Recommend zero rows.**

| Candidate | Value found | Source | Confidence | Usable? |
|---|---|---|---|---|
| Apple 96 W USB-C (A2166) | UVDM model `0x7002`, "96W USB-C Power Adapter"; same report shows the standard PD identity `"vendorID": 0, "productID": 0` | darrylmorley/whatcable issue #672, one user report (gh, read this session) | LOW | **No.** UVDM model ≠ Discover Identity Product VDO PID; Linux `identity/product` would not carry it [ASSUMED: kernel does not read Apple UVDM] |
| WhatCable test fixture `productID: 0x7002` | used in `ChargerCableHintTests.uvdm()` for every rating case | WhatCable `Tests/WhatCableCoreTests/ChargerCableHintTests.swift` | n/a | **No.** A test helper value, not a mapping |
| ChromiumOS EC `USB_PID1_APPLE 0x1012`, `USB_PID2_APPLE 0x1013` (VID `0x05ac`) | allow-list for an "Apple charge-through accessory" that does not set externally-powered | chromium.googlesource.com ec `include/usb_pd.h`; usage in `usb_pe_drp_sm.c` `pd_charge_from_device` (fetched) | HIGH for what they are | **No.** Not chargers, no rating |
| `usb.ids` Apple (`05ac`) | no USB-C power adapter entries (only `1392 Apple Watch charger`) | `/usr/share/misc/usb.ids` on this host | HIGH | **No.** Apple USB-C bricks do not enumerate on USB |
| The Apple Wiki "USB Product IDs" | could not be fetched (403 / bot check) | theapplewiki.com | — | not observed (no observation, not a declared absence) |
| WhatCable's own table | **does not exist**: `ChargerCableHint.ratedWatts(appleChargerName:)` parses the `<N>W USB-C Power Adapter` name; doc: "Nothing reliable rates a non-Apple charger" | WhatCable `Sources/WhatCableCore/Power/ChargerCableHint.swift` (MIT, read this session) | HIGH | — |
| 29/30/61/67/70/140 W adapters | no PD PID in any source searched (ChargerLAB 140 W teardown, USB Charging Blog 140 W trace, lygte-info 61 W review) | web searches this session | — | **No rows** |

**Classifier logic worth keeping (port from WhatCable, MIT):** gates as in `ChargerCableHint.evaluate` [CITED: whatcable ChargerCableHint.swift]:
- `rated >= 65 W` (`minimumRatedW = 65`; a 3 A cable carries 60 W at 20 V).
- `rated*1000 - top_offer_mw > 5_000` (`marginW = 5`: Apple chargers sit 1-4 W under their name).
- Every offer has a known current `> 0` and `<= 3000 mA` (`threeAmpCeilingMA`; 0 mA is unknown, not "3 A or less").
- No e-marker rating read. In usbeehive terms, `s.cable.as_ref().and_then(|c| c.current_rating).is_none()`, the same test `CableNoEMarker` uses (`diagnostic.rs:101`).
- PD source only (non-empty `source_capabilities`).

Facts per spec 7.1: `charger_max_mw`, `charger_rated_mw`, `partner_vendor_id` (`s.vendor_id`), `partner_product_id` (`s.product_id`, Product VDO bits 31:16 per FIX-06).

Real reference offers: Apple 96 W behind a 3 A cable offers `20V 3A, 15V 3A, 9V 3A, 5V 3A`; with a 5 A cable it offers `20V 4.7A` (issue #672). Apple 140 W SPR offers `5V 3A, 9V 3A, 15V 3A, 20V 4.7A` [CITED: usbchargingblog.wordpress.com 2022/04/22 140W part 1].

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| `charge_type` (single value) | `charge_types` (bracketed list, `_` for spaces) | ABI doc dated December 2024 | Read `charge_types` first, fall back |
| IdeaPad `conservation_mode` platform attribute | `charge_types` `Long_Life` via a power-supply extension; `Fast` added Nov 2025 | 2025 | `firmware_charge_limit` covers IdeaPad/Yoga |
| `power_supply` `USB_C`/`USB_PD` types | `USB` type + `usb_type` | ABI doc lists only `USB`; source keeps legacy strings | Accept all as external supplies |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | ACPI batteries publish no `scope` attribute | ABI inventory / Pitfall 1 | Low: absent and `System` are treated alike |
| A2 | `apple_mfi_fastcharge` is type `USB` with scope Device | Vendor matrix | Low: the scope check is generic |
| A3 | `ucsi-source-psy-*` is type `USB` and `online` only while we sink | Selection rules | Medium: affects `ac_online`; fixtures pin the intended behavior |
| A4 | Some ECs report `Discharging` on AC at the end threshold | Pitfall 5 | Medium: without the refinement a false warning; with it a possible missed warning when a weak charger meets a full-ish battery |
| A5 | The Linux kernel never reads Apple UVDM; TCPM does Discover Identity mainly as DFP | CHG-05 / Pitfall 7 | Low for design; confirms the table cannot be sourced from UVDM data |
| A6 | Vendor driver attribute matrix rows marked [ASSUMED] | Vendor matrix | Low: the reader keys on attribute presence, not driver |
| A7 | Older or out-of-tree drivers print `charge_behaviour` without brackets | ABI consequences 3 | Low: the fallback is harmless |
| A8 | The precedence of `firmware_charge_limit`, `charging_on_hold` and `not_charging` relative to `charger_held_back`, and cable codes winning over `on_battery_with_charger` | Pattern 2 | Low: pinned by fixtures; easy to reorder |
| A9 | The −5 point threshold tolerance | Pitfall 4 | Low: info-level wording only |

## Open Questions (RESOLVED)

> Resolved by CONTEXT D-16 (CHG-05 left out, pending user decision), D-18 (reword to "offers"), D-17 (battery state in Devices6 fingerprint only) and D-19 (keep both inferred battery rules).

1. **CHG-05 rating table has no trustworthy rows (BLOCKING per D-15).**
   - Known: the hint logic is well defined; the WhatCable gates port cleanly.
   - Unclear: any Apple charger's PD Product VDO PID as Linux would read it.
   - Options for the user: (a) ship the classifier with an **empty** `CHARGER_RATINGS`. Tests inject a table (`evaluate_hint(table: &[ChargerRating], …)`), so success criterion 5 is met by a fixture with a test-only row; the hint stays inert in releases until real data exists. (b) Defer CHG-05 to v0.13.x, as REQUIREMENTS already allows. (c) The user captures his own Apple charger on a Linux machine whose UCSI or TCPM fills `port*-partner/identity/{id_header,product}` (`usbeehive --capture-sysfs`); a first-party capture is a trustworthy row.
   - Recommendation: (a) + (c). Escalate before planning CHG-05 tasks; it is a scope decision.
2. **`charger can deliver` rewording:** CHG-04 does not strictly require it (not a UCSI figure). Rewording costs one reviewed golden diff and a Devices5 detail-string change outside the hedge, which D-08 does not cover. Recommendation: reword to "offers" for vocabulary consistency; otherwise make the word test `delivered`-only.
3. **Battery fingerprint on Devices5:** Pattern 4 recommends Devices6 only (frozen Devices5 behavior). Confirm.
4. **Threshold hysteresis (Pitfall 4) and Discharging-at-limit (Pitfall 5):** both are inferred refinements beyond the spec wording. Confirm or drop.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo / rustc stable | build, tests | ✓ | 1.99.1 | — |
| rustup toolchain 1.85 | MSRV gate | ✓ | 1.85 installed | — |
| libudev | `watch`/`dbus` features | ✓ | 259 | `--no-default-features` builds |
| dbus-run-session, gdbus | `scripts/dbus-smoke.sh` | ✓ | /usr/bin | — |
| Real battery / UCSI hardware | hardware UAT | ✗ on the dev box (`/sys/class/power_supply` empty) | — | fixtures; human UAT on the user's laptop (deferred) |

**Missing dependencies with no fallback:** none for automated work.

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | Rust built-in `cargo test` (unit `#[cfg(test)]` + `tests/*.rs` integration), golden harness `tests/golden.rs` |
| Config file | none (Cargo) |
| Quick run command | `cargo test --lib battery diagnostic verdict` / `cargo test --test battery_scenarios` |
| Full suite command | `cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus` |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| CHG-01 | type/scope selection, HID skipped, ACAD, macsmc, two batteries, no battery, `Long_Life`/`Long Life`, N/A | unit (`battery.rs` tokens/aggregate) + integration (fixtures) | `cargo test --lib battery` ; `cargo test --test battery_scenarios` | ❌ Wave 0 |
| CHG-01 | capture copies BAT/AC, not `hid-*`, strips `serial_number` | unit (`capture.rs`) + `tests/capture.rs` round trip | `cargo test --lib capture` ; `cargo test --test capture` | ✅ (extend `power_supply_copies_only_ucsi_source_supplies`) |
| CHG-02 | each code + precedence row; Unknown no fault; no battery keeps verdict; hedge gone | unit (`diagnostic.rs`, `verdict.rs`) + golden scenarios | `cargo test --lib diagnostic verdict` ; `cargo test --test golden` | ✅ files, new cases |
| CHG-02 | Devices5 unchanged for battery fixtures (bottleneck, no CapabilityDegraded) | integration (`dbus_v6_interface.rs` or a new dbus test, **not** `dbus_interface.rs`) | `cargo test --no-default-features --features dbus` | ✅ file |
| CHG-03 | `BatteryHold` timing (pending, held at 5 s, reset on false) | unit, `Instant` injected | `cargo test --lib battery::` | ❌ Wave 0 |
| CHG-03 | one-shot answers at once; `refresh_with_hold` returns wake; capacity-only diff empty; status change → `state_changed` | integration on `DeviceManager` | `cargo test --test battery_scenarios` | ❌ Wave 0 |
| CHG-03 | `power_supply` in `DAEMON_SUBSYSTEMS` and the watch default | unit (`watch.rs` tests line ~623 updated) | `cargo test --lib watch` | ✅ |
| CHG-03 | Devices6 battery section keys, FEATURES list | integration | `cargo test --no-default-features --features dbus --test dbus_v6_interface` | ✅ |
| CHG-04 | no `delivered`/`measured` in verdict/CLI text | integration over all golden scenarios + unit vectors | `cargo test --test golden` (new test fn) | ❌ Wave 0 |
| CHG-05 | hint gates (65 W, margin, every offer ≤3 A known, no e-marker, precedence) with an injected table | unit | `cargo test --lib charger_ratings diagnostic` | ❌ Wave 0 |
| all | live bus shapes | manual-local | `scripts/dbus-smoke.sh` | ✅ |
| all | hardware verdicts on a real UCSI laptop | manual (human UAT, deferred) | — | — |

### Sampling Rate
- **Per task commit:** the targeted `cargo test --lib <module>` / `--test <file>` above.
- **Per plan:** `cargo test`, `cargo test --no-default-features`, `cargo test --no-default-features --features dbus`, `cargo test --test golden` (no update var).
- **Phase gate:** the nine-command pre-release gate from AGENTS.md (`cargo fmt --all --check`; `cargo clippy --all-targets -- -D warnings`; `cargo clippy --all-targets --all-features -- -D warnings`; the three `cargo test` lines; both `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`; `cargo +1.85 build --locked --all-features`) plus `scripts/dbus-smoke.sh`.

### Wave 0 Gaps
- [ ] `tests/fixture_builder.rs`: `write_power_supply` helper
- [ ] `tests/battery_scenarios.rs` (gated on `sysfs`): CHG-01/02/03 fixture matrix
- [ ] Golden scenarios (each a reviewed diff): at least `battery_charge_limit_reached`, `battery_firmware_long_life`, `battery_on_hold`, `battery_full`, `on_battery_with_charger`, `hid_battery_only`, plus one CHG-05 hint golden only if a row exists
- [ ] CHG-04 word-scan test
- [ ] `src/battery.rs` unit tests incl. `BatteryHold`

## Security Domain

`security_enforcement` is absent from `.planning/config.json`, so it is treated as enabled.

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | — (session bus, unchanged) |
| V3 Session Management | no | — |
| V4 Access Control | no | read-only sysfs, no writes to `charge_*` |
| V5 Input Validation | yes | Kernel strings mapped through explicit `match` to fixed tokens (never echoed raw on the wire); integers parsed with range checks (`0..=100`); `read_attr` trims, missing → `None` |
| V6 Cryptography | no | — |
| V8 Data Protection | yes | `scope=Device` supplies (names carry Bluetooth MACs) never read or captured; `serial_number` stripped in capture (`PSY_STRIP`); `battery.name` is a kernel supply name of a system battery only |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Peripheral MAC leaking via `hid-<MAC>-battery` names in capture or `battery.name` | Information disclosure | Scope check before any read or link; HID test fixture asserts absence |
| uevent storm from `power_supply` (capacity notifications) | DoS (CPU) | Existing 500 ms debounce + 5 s max latency; capacity excluded from the fingerprint so no signal storm |
| Unbounded/odd kernel strings in `status`/`charge_types` | Tampering | Token tables with an `unknown` fallback; never publish the raw string (spec section 4) |
| Writes to charge-control attributes | Elevation | Out of scope: read only, the reader never opens for write |

## Sources

### Primary (HIGH confidence)
- Linux `Documentation/ABI/testing/sysfs-class-power` (raw GitHub, fetched): status, capacity, thresholds, charge_type(s), charge_behaviour, online, usb_type entries
- Linux `drivers/power/supply/power_supply_sysfs.c` (raw GitHub, fetched): TYPE/STATUS/CHARGE_TYPE/SCOPE/CHARGE_BEHAVIOUR text arrays, bracket and `_` escaping
- Codebase files read this session: `src/diagnostic.rs`, `src/verdict.rs`, `src/summary/{mod,context,typec}.rs`, `src/sysfs/{manager,reader,typec,capture}.rs`, `src/watch.rs`, `src/bin/usbeehived.rs`, `src/main.rs`, `src/output.rs`, `src/dbus/{state,v5,v6,emit}.rs`, `src/dbus/v6/power.rs`, `tests/fixture_builder.rs`, `tests/golden.rs`
- `.planning/specs/DBUS-V6-DESIGN-SPEC.md` sections 2, 3, 4.8, 4.26-4.28, 5, 7.1, 7.2, 13
- WhatCable (MIT) `origin/main` local checkout: `ChargerCableHint.swift`, `ChargerHeldOffHold.swift`, `BatteryChargeState.swift`, `ChargerCableHintTests.swift`, `AppleAccessoryIdentity.swift`
- ChromiumOS EC `include/usb_pd.h` (googlesource, fetched); `pd_charge_from_device` via [gh code search](https://github.com/jackrosenthal/ec-zephyr-build)

### Secondary (MEDIUM confidence)
- [WhatCable issue #672](https://github.com/darrylmorley/whatcable/issues/672): Apple 96 W UVDM model 0x7002, PD identity 0/0, offers before and after the cable swap
- [LKML ideapad-laptop charge_types Fast v2](https://lkml.org/lkml/2025/11/6/14), [applied notice](https://lkml.org/lkml/2025/11/10/793), [v1 drop](https://lkml.org/lkml/2025/11/5/443)
- [macsmc-power patch v2](https://www.spinics.net/lists/kernel/msg5992557.html), [v7 resend](https://lkml.iu.edu/2602.2/01554.html)
- [USB Charging Blog: Apple 140W PD 3.1 part 1](https://usbchargingblog.wordpress.com/2022/04/22/apple-140w-usb-c-pd-3-1-epr-power-adapter-part-1-how-it-charges-a-16-inch-macbook-pro-2021/)

### Tertiary (LOW confidence)
- [ChargerLAB Apple 140W teardown](https://www.chargerlab.com/teardown-of-brand-new-apple-140w-usb-c-gan-charger), [lygte-info Apple 61W](https://lygte-info.dk/review/USBpower%20Apple%2061W%20USB-C%20Power%20Adapter%20UK.html), [The Apple Wiki USB Product IDs](https://theapplewiki.com/wiki/USB_Product_IDs) (not retrievable)

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH (no new dependencies)
- Kernel ABI: HIGH (source and ABI doc fetched); vendor matrix MEDIUM/LOW (attribute presence drives the code, not the matrix)
- Architecture and seams: HIGH (every seam read in source this session)
- Pitfalls: MEDIUM (A4, A9 inferred)
- CHG-05 data: LOW / blocked (no trustworthy rows)

**Research date:** 2026-12-07
**Valid until:** 2027-01-06 (kernel ABI is stable; recheck the macsmc merge status and any new public Apple PD identity data)
