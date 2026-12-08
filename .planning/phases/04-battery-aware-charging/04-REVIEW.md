---
phase: 04-battery-aware-charging
reviewed: 2026-12-08T01:58:21Z
depth: standard
files_reviewed: 21
files_reviewed_list:
  - src/battery.rs
  - src/sysfs/battery.rs
  - src/sysfs/power.rs
  - src/diagnostic.rs
  - src/verdict.rs
  - src/summary/typec.rs
  - src/summary/context.rs
  - src/summary/mod.rs
  - src/summary/usb.rs
  - src/sysfs/manager.rs
  - src/sysfs/capture.rs
  - src/dbus/v6/battery.rs
  - src/dbus/v6.rs
  - src/dbus/v5.rs
  - src/dbus/state.rs
  - src/bin/usbeehived.rs
  - src/main.rs
  - src/output.rs
  - tests/battery_scenarios.rs
  - tests/fixture_builder.rs
  - tests/typec_pd_scenarios.rs
findings:
  critical: 2
  warning: 4
  info: 5
  total: 11
  necessity: 0
status: issues_found
---

# Phase 4: Code Review Report

**Reviewed:** 2026-12-08T01:58:21Z
**Depth:** standard
**Files Reviewed:** 21 (plus spot-checks of goldens `battery_*`, `on_battery_with_charger`, `lenovo_ucsi_65w_pps`, `epr_charger_spr_cable`)
**Status:** issues_found

## Summary

Phase 4 adds the power-supply reader, the battery-aware `charging` verdict with its rule list, the 5 s on-battery hold, the Devices6 `battery` section, a PPS power rating fix and a battery-based distrust (with a latch) of the UCSI voltage.

Invariants that hold: `tests/dbus_interface.rs` and `DEVICES5_PROPERTY_KEYS` are untouched, and Devices5 `SnapshotJson` drops `battery` and `charging`. Every battery enum reaches the wire through a `wire_token` table with `unknown`. `scope=Device` supplies are skipped after only `scope` is read, in the reader and in the capture. `BatteryHold::observe` and the watch loop use `checked_add` / `saturating_duration_since`, so `Instant` cannot overflow. The reader returns `None` on malformed attributes. No new text says "delivered" or "measured".

I wrote a throwaway program in the scratchpad that links the crate and reuses `tests/fixture_builder.rs`. It confirmed four defects in this phase's logic:

- **The PPS fix (CR-01) raises false `CableLimit` warnings.** Rating a PPS APDO at its 21 V maximum makes a 60 W charger read 63 W. Every 3 A cable then gets "Cable is limiting charging speed", on Devices5, Devices6 and the CLI.
- **`on_battery_with_charger` fires when the laptop is the source (CR-02).** A laptop on battery that is charging a dual-role phone gets the warning.
- **The UCSI distrust (WR-01) wrongly distrusts correct readings.** It compares the whole system's battery charge power against one port's PDO. A barrel charger or a second charger therefore marks a correct reading as wrong, and the latch then keeps it that way.
- **The distrusted figure still reaches the wire (WR-02).** The Devices6 `charging` facts recompute `requested_mw` from the raw UCSI supply, so the value the latch distrusts is published anyway.

## Narrative Findings (AI reviewer)

## Critical Issues

### CR-01: PPS rated at its maximum voltage inflates `charger_max` and raises false `CableLimit` warnings (Devices5 included)

**File:** `src/sysfs/power.rs:107-118` (rating), `src/sysfs/power.rs:159-163` (`max_source_power_mw`), compared in `src/diagnostic.rs:350`
**Issue:** If an APDO has no `maximum_power`, it is now rated at `max_voltage_mv × current_ma`. The result is capped at the highest fixed PDO only when `pps_power_limited == 1`. That figure feeds `max_source_power_mw`, which `classify` compares with the cable's `max_watts`, and that wattage is computed at 20 V (`pd::cable_max_watts`, `src/pd.rs:445-449`). The two sides use different voltages: a 3 A cable carries 21 V × 3 A without trouble, but the comparison is 60 W against 63 W.

A scratch run reproduced it. Setup: a 60 W charger (fixed 5/9/15/20 V at 3 A, plus PPS 3.3-21 V × 3 A with no `pps_power_limited`) and a 3 A passive e-marked cable. Output:
- `charging_diag` (Devices5) = `CableLimit`, "Cable rated for 60W, but charger can deliver 63W", `is_warning: true`
- `charging` (CLI/Devices6) = `CableLimit`

Before this phase the same setup was `Fine`. The `pps_power_limited` bit is reserved (reads 0) on PD 3.0 chargers built before the bit was defined, so this hits real hardware. It also hits a 100 W charger with PPS 21 V × 5 A on a 5 A cable (105 W against 100 W). The phase had to patch exactly that case in `tests/typec_pd_scenarios.rs:134` by setting `pps_power_limited=1`. That masked the regression instead of fixing it.

Devices5 also gets a new `CapabilityDegraded` signal for these ports (`plan_v5`, `newly_degraded`).
**Fix:** Keep the per-PDO figure for the profile list, but rate the charger at the source's PDP. The PDP is the highest fixed PDO; APDOs count only when there is no fixed PDO:
```rust
// src/sysfs/power.rs, from_sysfs
let fixed_max = source_capabilities.iter()
    .filter(|p| p.r#type == PdoType::FixedSupply)
    .map(|p| p.power_mw).max();
let max_source_power_mw = fixed_max
    .or_else(|| source_capabilities.iter().map(|p| p.power_mw).max())
    .unwrap_or(0);
```
Alternatively, cap every computed APDO rating at `fixed_max_mw` whatever the flag says. Then remove the `pps_power_limited` workaround from `tests/typec_pd_scenarios.rs:134`, and add a regression test with the 60 W + unlimited 21 V/3 A PPS + 3 A cable case.

### CR-02: `on_battery_with_charger` (Warning) fires while the laptop is the power source

**File:** `src/summary/typec.rs:440-445`, `src/summary/typec.rs:503-515`, `src/summary/typec.rs:525`; gate in `src/diagnostic.rs:153-160`
**Issue:** `port_has_charger` is `s.status == Status::Charging`. The status becomes `Charging` whenever the partner's PD node has source capabilities (line 445), whatever the port's power role. The `source` branch at line 503 never undoes it, because `sink_power_mw` is already set to `max_source_power_mw`.

A dual-role partner (a phone, a tablet, a power bank) publishes source caps even while the laptop powers it. A laptop on battery charging a phone therefore gets "Charger connected but running on battery", with Warning severity on Devices6 and a yellow ⚠ in the CLI.

Scratch run: port `power_role "[source] sink"`, partner PD with one 5 V/1.5 A source PDO, `BAT0` Discharging at 61 %, AC offline. Result: `charging = OnBatteryWithCharger`, "The battery is discharging at 61% while the charger offers 7W", `is_warning: true`. The wrong `Charging` status was already there before this phase, but this phase turns it into a warning-severity verdict. No fixture tests a source-role port, because every battery fixture uses `source [sink]`.
**Fix:** Speak for the port only when it actually sinks:
```rust
// src/summary/typec.rs, ChargingInputs construction
let is_sink = !power_role_str.eq_ignore_ascii_case("source");
port_has_charger: s.status == Status::Charging && is_sink,
```
Also add a battery scenario with a source-role port and a DRP partner that publishes source caps. Fixing the underlying status bug (source caps make the status `Charging` even when we source) would be better still.

## Warnings

### WR-01: The UCSI distrust compares the whole system's charge power with one port's PDO; a second source marks a correct reading as wrong and the latch keeps it

**File:** `src/summary/typec.rs:377-391`; latch in `src/sysfs/manager.rs:503-509` and `src/summary/typec.rs:566-577`
**Issue:** `proven_wrong` is `battery.charge_power_mw > inferred_pdo.power_mw`. `charge_power_mw` is the sum over every charging battery, whatever supply feeds it. With a barrel or `Mains` adapter, or a second USB-C charger on another port, the battery can legitimately charge faster than this port's correct 5 V contract.

Scratch run: a UCSI port at a real 5 V × 3 A contract, `AC` (Mains) online, `BAT0` charging at 40 W. The 5 V PDO is cleared (`active_source_pdo_index = None`) and `pd_contract` is removed. The control run with `BAT0` at 10 W keeps `Some(1)` and `pd_contract = "5.0V @ 3.00A"`.

`distrusted_ucsi_reading` then latches `(port, 5000)` for as long as the voltage stays the same. So the correct contract stays unknown even after the barrel adapter is unplugged, until the port is replugged. The latch key also says nothing about the partner: a different charger plugged in at the same voltage inside one debounce window inherits the distrust.
**Fix:** Accept the battery as proof only when this port can be the battery's only feed: no other external supply online (no `Mains` and no other online UCSI/USB supply). `power_supplies()` would need to expose the online supplies, not just a single `ac_online` bool. Drop a latch entry once that precondition fails.

### WR-02: The Devices6 `charging` verdict publishes the distrusted UCSI figure as `requested_mw`

**File:** `src/verdict.rs:480-488`, `src/verdict.rs:522-525`
**Issue:** `charging()` recomputes `requested_mw` straight from `typec_port.power_supply.negotiated_power_mw()`. That skips the distrust that `from_typec_port_in` applies (`src/summary/typec.rs:416-422`). For `OnBatteryWithCharger`, the facts always include `requested_mw`.

Scratch run on the `lenovo_ucsi_65w_pps` fixture: refresh while charging at 29 W (this latches the distrust), then set `BAT0` to Discharging at 50 % and refresh again. The summary has no active PDO and `power_in_mw = 65000`, yet the verdict facts are `[battery_status=discharging, charger_max_mw=65000, requested_mw=15000]`. The 15 W is the 5 V × 3 A reading the summary itself rejected, published on Devices6.
**Fix:** Carry the summary's own judgment instead of re-deriving it. For example, store `requested_mw` and `requested_ma` on `PowerSummary`, or skip both facts when `crate::summary::distrusted_ucsi_reading(s).is_some()`:
```rust
let distrusted = s.power_delivery.as_ref().is_some_and(|_| crate::summary::distrusted_ucsi_reading(s).is_some());
let requested_mw = if distrusted { 0 } else { /* existing */ };
```
(`distrusted_ucsi_reading` is `pub(crate)` behind `sysfs`; give it a non-sysfs path or move the flag onto the summary.)

### WR-03: `at_limit` treats the kernel's default end threshold of 100 % as a limit, which hides `on_battery_with_charger`

**File:** `src/diagnostic.rs:136-141`, used at `src/diagnostic.rs:187` and `src/diagnostic.rs:222`
**Issue:** `capacity >= end - 5` with `end = 100` is true from 95 % up. Many drivers publish `charge_control_end_threshold = 100` when no limit is set (thinkpad_acpi, asus-wmi, huawei-wmi and others). Take a laptop at 97 % that is *Discharging* on a charger that cannot keep up with the load. Rule 2 returns `None` because of `at_limit`. Rule 3 then reports `charge_limit_reached` (Info): "The battery is at 97% with a charge limit of 100%; charging pauses at the limit". The real problem (Warning) is suppressed, and the explanation is wrong.
**Fix:** Treat a threshold of 100 as no limit, and use the tolerance only when charging is paused:
```rust
fn at_limit(b: &BatteryState) -> bool {
    match (b.capacity_pct, b.charge_end_threshold_pct) {
        (Some(c), Some(end)) if end < 100 => c >= end.saturating_sub(AT_LIMIT_TOLERANCE_PCT),
        _ => false,
    }
}
```

### WR-04: The docs say Devices5 never sees battery state, but the distrust makes Devices5 values and `DeviceChanged` depend on it

**File:** `src/sysfs/manager.rs:100-107`, `src/battery.rs:15-19`; behavior in `src/summary/typec.rs:385-398`, `src/sysfs/manager.rs:343-348`
**Issue:** The `SnapshotDiff::state_changed` docs say "A battery-only change is listed here but not in `changed` … Devices5 sees nothing (D-17)". `src/battery.rs` says "Devices5 never publishes this state". The distrust runs before `charging_diag` is computed, so the battery's charge power changes:
- the PDO `is_active` flags and `active_source_pdo_index`,
- the `pd_contract` property,
- `requested_mw`, and with it the Devices5 `charging_diag` text (for example DeviceLimit "Contract limited to 15W" becomes Fine "Charging at up to 65W"),
- `power_in_mw`.

`active_pdo` is part of the Devices5 fingerprint, so a battery-only change (charge power crossing the PDO's power) puts the port in `changed` and sends a Devices5 `DeviceChanged`. Plan 04-04 accepted Devices5 value changes as an inferred decision, but the code docs still claim the opposite. A Devices5 consumer cannot learn from them that its values now follow the battery.
**Fix:** Either correct the two doc comments (and the CHANGELOG "Wire and JSON-visible changes" entry) so they say Devices5's contract and `charging_diag` follow the distrust, or keep Devices5 on the undistrusted inference. For the second option, compute `charging_diag` and the Devices5 projection before the distrust pass, and apply the distrust only to `charging`, Devices6 and the CLI.

## Info

### IN-01: Saturating the i128 power product flips the sign of a negative overflow

**File:** `src/sysfs/battery.rs:80-81`
**Issue:** `i64::try_from(uw).unwrap_or(i64::MAX)` turns a hugely *negative* `current_now × voltage_now` (malformed sysfs, or a driver that signs the discharge direction combined with an absurd magnitude) into `i64::MAX`. That becomes `u32::MAX` mW of charge power, which then "proves" every UCSI reading wrong.
**Fix:** `i64::try_from(uw).unwrap_or(if uw < 0 { i64::MIN } else { i64::MAX })`, so `microwatts_to_mw` drops it.

### IN-02: `battery.name` puts a raw kernel string on the Devices6 wire

**File:** `src/dbus/v6/battery.rs:24`
**Issue:** The supply directory name is published as is. On `/sys` the kernel controls it, but a `--sysfs-root` replay (or a future reader path) can carry control or bidi characters. Every other battery key goes through a token table.
**Fix:** Publish it only when it matches `[A-Za-z0-9_.:-]{1,32}`, or leave the key out.

### IN-03: A hold started by a D-Bus `Refresh` call gets no loop timer

**File:** `src/bin/usbeehived.rs:162-166`, `src/dbus/state.rs:73-76`
**Issue:** `battery_wake` set by a `Refresh` method call is read only after the hot-plug loop's own next refresh. If the loop's last refresh returned `None` and no uevent follows, the held verdict appears late. The comment documents this; it is a latent delay, not a wrong answer.
**Fix:** Wake the loop (self-pipe) when a method-call refresh sets `battery_wake`, or let the loop read `state.battery_wake` before every poll.

### IN-04: The maximum-voltage rating also applies to `PdoType::Unknown`

**File:** `src/sysfs/power.rs:107`
**Issue:** `r#type != PdoType::FixedSupply` also covers `Unknown` (for example an AVS directory name the parser does not know), so an unknown PDO is rated at its maximum voltage. The doc comment (lines 43-50) names only PPS, variable and battery.
**Fix:** `matches!(r#type, PdoType::Pps | PdoType::VariableSupply | PdoType::Battery)`.

### IN-05: Every `power_supply` uevent, peripheral batteries included, triggers a full re-enumeration

**File:** `src/bin/usbeehived.rs:50`, `src/main.rs:148`
**Issue:** The watcher subscribes to the whole `power_supply` subsystem. HID and Bluetooth peripheral batteries (`scope=Device`, ignored by the reader) and chatty ACPI EC batteries each cause a full USB/Type-C/PD/Thunderbolt walk. The fingerprints keep signals quiet, so this is correct, but uevent-storm safety rests entirely on the debounce.
**Fix:** If it shows up in profiling, filter events by `POWER_SUPPLY_SCOPE=Device` in the uevent properties before scheduling a refresh.

---

_Reviewed: 2026-12-08T01:58:21Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
