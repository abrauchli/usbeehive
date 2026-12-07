# Pitfalls Research

**Domain:** Linux USB / USB-C / USB-PD diagnostics (sysfs decoder library, CLI, D-Bus daemon), milestone v0.13 "WhatCable sync"
**Researched:** 2026-12-07
**Confidence:** HIGH for kernel-ABI and VDO-layout pitfalls (checked against kernel source and ABI docs plus upstream's public cable DB); MEDIUM for platform-quirk and consumer-side pitfalls (web sources, cross-checked where noted); LOW where marked "inference".

Phase names below refer to the work packages in `.planning/specs/WHATCABLE-SYNC.md` (no ROADMAP exists yet):
**P-Fix** (spec A, decode and classification bugs), **P-Golden** (B16 golden harness), **P-Wire** (Devices6 interface design), **P-Battery** (B1), **P-Link** (A4, B2, B3), **P-Trust** (B5, B6, B7, B13), **P-Events** (B8, B9, B12), **P-Net** (B4), **P-Display** (B10, B11), **P-Output** (A6, A7, B14, B15).

## Critical Pitfalls

### Pitfall 1: Decoding a PD 2.0 e-marker with the PD 3.x Cable VDO layout

**What goes wrong:**
In PD Rev 2.0, one Cable VDO layout covers passive and active cables: bits 10..7 are SSTX1/SSTX2/SSRX1/SSRX2 *directionality* (1 = configurable), bit 4 is "VBUS through cable" and bit 3 is "SOP'' controller present", for passive cables too. PD 3.x reassigned bits 10..9 to Max VBUS Voltage and made bits 4..3 reserved on passive cables. A PD 2.0 cable with configurable directionality therefore decodes as **"50 V max VBUS"** and gets an EPR-class wattage. Upstream's public cable DB (`docs/cables.json`) already contains this case: "HP USB-C dock (built-in cable, ~2020 era)" `0x00402FB2` is listed as "3 A / 50 V (144 W)". Bits 10..7 are all 1, which is a PD 2.0 directionality pattern, not a 50 V rating. Spec items A1 ("bit 4 reserved for passive", "bit 3 on passive = active-layout contradiction") and B5 ("decode warnings") are only correct for PD 3.x cables. In the same DB, 14 of 146 passive cables set bit 4 and 3 set bit 3. Flagging them would put a trust warning on roughly 1 in 10 real cables.

**Why it happens:**
The spec and upstream both cite PD R3.2 Tables 6.42/6.43, so everyone codes against the current spec and forgets that PD 2.0 e-markers still ship. The VDO version field (bits 23..21) doesn't tell them apart: it is reserved (0) in PD 2.0 and also means "Version 1.0" (0) for PD 3.x passive cables.

**How to avoid:**
- Read `/sys/class/typec/<port>-cable/usb_power_delivery_revision` (through `sysfs::reader`) and make the decoder revision-aware: `decode_cable_vdo(vdo, kind, pd_rev: Option<PdRevision>)`.
- PD 2.0: decode speed (bits 2..0, PD 2.0 encoding), current (6..5), VBUS-through (4) and SOP'' (3). Max VBUS is 20 V (PD 2.0 has no EPR). Never raise reserved-bit or contradiction flags.
- Revision unknown (`0.0`, or the attribute is absent, which is common on UCSI): if bits 10..7 look like directionality bits (bits 8..7 non-zero on a passive cable, which are reserved in PD 3.x), report max VBUS as **unknown** and suppress the 50 V/EPR claim and reserved-bit flags. Prefer "unknown" over a confident 144 W or 240 W (Core Value).
- Add `0x00402FB2`, and a bit-4-only passive VDO such as `0x00082052`, as regression vectors. Expected result: no EPR, no trust warning.

**Warning signs:**
A cable without EPR bit 17 decodes as 50 V. A passive cable reports `reserved_bits` or "active-layout contradiction" while the kernel `cable/type` says passive and nothing else looks wrong. Max watts is not a multiple of 20 V or 48 V × the rated current.

**Phase to address:** P-Fix (decoder signature change), P-Trust (warning gating).

---

### Pitfall 2: `speed × rx_lanes` double-counts USB SuperSpeedPlus x2 links

**What goes wrong:**
Spec B2 defines the USB "active rate" as device `speed` × `rx_lanes`. The kernel's `speed_show` already gives the aggregate rate: SuperSpeedPlus Gen 2x2 prints `"20000"` and every other SSP rate (Gen 2x1, Gen 1x2) prints `"10000"`. `rx_lanes` prints `udev->rx_lanes` (2 for x2 links). The multiplication reports a Gen 2x2 device at 40 Gbps and a Gen 1x2 device at 20 Gbps. Every "below capability" or "cable limit" verdict on the 20 Gbps class is then inverted or bogus.

**Why it happens:**
Thunderbolt's `rx_speed` *is* per-lane ("device RX speed per lane"), so `speed × lanes` is correct there. Reusing one formula for both subsystems is the natural mistake.

**How to avoid:**
- USB active rate = `speed` (Mbps) as-is. Use `rx_lanes`/`tx_lanes` only to *label* Gen 1x2 vs Gen 2x1, which share `"10000"`. `bos.rs` already compares per-lane SSP sublink attributes for this.
- TB/USB4 active rate = per-lane `rx_speed` × `rx_lanes`, parsed from a string with a unit suffix such as `"20.0 Gb/s"`. Do not assume an integer, and do not assume rx == tx. USB4 v2 asymmetric links can run 3 lanes one way and 1 the other.
- Add a fixture for a Gen 2x2 device (`speed=20000`, `rx_lanes=2`) whose expected active rate is 20000.

**Warning signs:**
Active rates above 20000 Mbps for a plain USB device, or "capability met" on 20 Gbps devices on a 10 Gbps port.

**Phase to address:** P-Link (correct the spec text before planning).

---

### Pitfall 3: Moving the blame from cable to hub, still onto the wrong component

**What goes wrong:**
A4 fixes "move it to a faster port" for SuperSpeed devices behind a ≤480 Mbps ancestor hub by blaming the hub. But a USB 3 hub (or dock) is two hubs: a SuperSpeed hub and a USB 2.0 companion. When a dock is attached with a **USB 2.0-only Type-C cable**, or its upstream SS link fails, only the companion hub enumerates. Every device then appears behind a 480 Mbps hub, and the real limit is the cable or host port. "The hub limits it" is a confident wrong verdict.

**Why it happens:**
On Linux the two halves enumerate on different root buses (`usbN` for HS, `usbM` for SS). Looking only at the ancestor chain of one bus cannot see the missing twin.

**How to avoid:**
- Attribute to the hub only when the hub is genuinely USB 2.0. Its BOS has no SuperSpeed capability, or its SS twin (`peer` link / `port.peer_id` / BOS container ID) is enumerated and the device still chose HS.
- If the ancestor hub is USB 3-capable (BOS SS capability or a `peer` link exists) but its SS twin is not enumerated, the verdict is "the dock's SuperSpeed link is down (cable or host port)", worded with a hedge, never "the hub".
- No BOS and no peer: report unknown/degraded rather than name a culprit.

**Warning signs:**
Many devices behind one dock all get "hub-limited" at once, or the dock's own hub entry shows `speed=480` while its BOS advertises SuperSpeed.

**Phase to address:** P-Link (A4 and B2 share this rule; don't fix A4 in P-Fix with a naive ancestor check).

---

### Pitfall 4: Treating a cable e-marker speed as the data-link ceiling for Thunderbolt and active cables

**What goes wrong:**
B2's "cable limit" takes the e-marker USB Highest Speed. Thunderbolt 3 passive 20 Gbps cables and many active TB3 cables carry TB/USB4 speed in the **TBT3 Discover Mode VDO** of the cable plug altmode (`port*-plug0.N`, SVID 0x8087), while their USB speed field says USB 3.2 Gen 2 or even USB 2.0. Active Cable VDO2 also uses **inverted-polarity** flags (0 = supported) for USB4 and USB 3.2 support. A 40 Gbps TB link through such a cable would get "cable limits you to 10 Gbps".

**Why it happens:**
The USB-speed field looks authoritative and is the only cable speed usbeehive decodes today.

**How to avoid:**
- The cable ceiling is max(USB speed field, TBT3 cable-mode speed, Active VDO2 USB4 support) across what was actually read. If the measured active rate exceeds the claimed ceiling, emit `cableContradictsActive` (report both numbers). Never emit `cableLimit` in that case.
- Unit-test the VDO2 inverted bits against kernel `include/linux/usb/pd_vdo.h` macros, not against hand-written expectations.

**Warning signs:**
A TB/USB4 device linked at ≥20 Gbps per lane while a "cable limit" verdict names a lower number.

**Phase to address:** P-Link. Decoder pieces (VDO2, plug altmode read) in P-Fix or P-Trust.

---

### Pitfall 5: Battery verdicts that assume a numeric charge threshold and stable `status`

**What goes wrong:**
B1's "charge limit reached" rule (capacity ≥ `charge_control_end_threshold` and Not charging) does not fire on the user's own laptop class. Lenovo IdeaPad/Yoga conservation mode has no numeric threshold. On current kernels it is exposed as `BAT0/charge_types` = `Fast Standard [Long_Life]` through a power_supply extension, and older kernels used a platform attribute `ideapad_acpi/.../conservation_mode` with a firmware-chosen limit (about 60–80 %). The reference capture `yogi-charging.json` shows this situation: a 65 W charger with a 5 V × 3 A = 15 W contract, which a battery hold looks like. `status` is also unreliable:
- ThinkPads reported `Unknown` between the start and stop thresholds until a DMI quirk mapped it to `Not charging`.
- Some firmware reports `Discharging` while on AC above the start threshold.
- A 2026 heuristic (EC says Charging but `rate_now == 0`, report `Not charging`) regressed machines whose `rate_now` is always 0, and a v2 fix was posted in July 2026.

The same hardware state can therefore read differently on different kernels.

**Why it happens:**
The sysfs ABI documents values, not semantics. Charge-limit support is spread over vendor drivers (thinkpad_acpi, asus-wmi, dell, huawei, ideapad, macsmc), each with different attributes.

**How to avoid:**
- Treat battery inputs as a resolver with explicit evidence levels: numeric threshold → "charge limit reached (80 %)"; `charge_types [Long_Life]` / `charge_behaviour [inhibit-charge]` / `conservation_mode=1` → "battery-saver mode is on, limit set by firmware"; nothing → keep today's hedge.
- Parse bracketed enum attributes (`charge_behaviour` and `charge_types` both print `a [b] c`) with one shared helper in `sysfs::reader`.
- Accept `Unknown` as "not charging, reason unknown", never as a fault. Never treat `Discharging` alone as "running on battery" while AC or UCSI psy `online` = 1. Say "charger connected, battery not charging".
- Keep the ~5 s hold, and require two consistent reads before an "on battery" verdict.

**Warning signs:**
A verdict differs between two kernels for the same capture. "Running on battery" appears while `AC/online=1`.

**Phase to address:** P-Battery. Fixtures for ThinkPad (numeric), IdeaPad (`Long_Life`), legacy `conservation_mode`, `Unknown` status, and no-threshold.

---

### Pitfall 6: Selecting power supplies by name glob instead of `type` and `scope`

**What goes wrong:**
The spec's `/sys/class/power_supply/{BAT*,AC*,ADP*}` misses `ACAD`, `macsmc-battery`, `qcom-battmgr-bat`, `cros-usbpd-charger-*` and others. It also matches nothing useful on some ARM laptops. Reading every attribute of `scope=Device` supplies (HID mice, game pads, Bluetooth headsets) can trigger device I/O and wake radios.

**How to avoid:**
Enumerate all supplies and read only `type` and `scope` first. System batteries are `type=Battery` with `scope` ≠ `Device`. Mains is `type=Mains`. USB-C is `type=USB` (UCSI `ucsi-source-psy-*`, tcpm). Only then read the rest, and never `read_all_attrs` a Device-scope supply. Handle several system batteries (ThinkPad BAT0 + BAT1).

**Phase to address:** P-Battery.

---

### Pitfall 7: UCSI power-supply values are negotiated ceilings, not measurements

**What goes wrong:**
In `drivers/usb/typec/ucsi/psy.c`, `current_now` = RDO operating current × 1000 and `voltage_now` = the fixed voltage of the PDO the RDO points at. `current_max` = the largest current of *any* fixed PDO, not the contract. Nothing reads a sensor. Diagnostics that say "drawing 15 W", "proven delivering 100 W" (B5 green state) or "charger delivering less than rated" on UCSI data claim a measurement that does not exist. In `yogi-charging.json`, `currentMaxUA=3250000` is the charger's 20 V PDO, not the 5 V contract.

**How to avoid:**
Keep the existing "ceiling, never measured flow" rule (dbus.rs `power` docs) for every new consumer. The B5 "proven" state may say "negotiated N W contract", never "delivered". Tag these facts `source = negotiated` in B14. Don't use `voltage_now` when the active PDO is a PPS/AVS APDO; the fixed-voltage helper misreads it (inference from the code path, verify per kernel).

**Phase to address:** P-Battery, P-Trust (green state), P-Output (source labels).

---

### Pitfall 8: Changing the meaning of a wire or JSON field without changing its name

**What goes wrong:**
Several fixes in this milestone change *values* under unchanged keys:
- `product_id` changes from bcdDevice to the real PID.
- Max watts changes from 250 to 240.
- DFP 2 changes from Peripheral to Host.
- `transport.dp_altmode` / `transport.tb` change from "advertised" to "active".
- Reserved speed values stop collapsing to USB 2.0.
- Hub-limited devices lose the "slow port" advice.

usbee parses property keys and values directly: `link-verdict.js` reads `usb_link_verdict`, `usb_link_degraded`, `usb_capable_*`, `port.peer_state`, `product_db`. `popover.js` matches altmode SVIDs `ff01` and `8087`, and `property-policy.js` / `label-table.js` hard-code key lists. Any script consuming `usbeehive --json` sees silent semantic drift. This is Hyrum's law with a known consumer.

**Why it happens:**
Bug fixes feel non-breaking, and the D-Bus doc's rule ("adding keys is non-breaking; renaming/removing requires a bump") says nothing about meaning changes.

**How to avoid:**
- In P-Wire, write a **semantic change ledger**: every key whose meaning or value domain changes, with its old and new meaning. Each entry either gets a new name in Devices6 (e.g. `transport.dp_altmode_advertised` next to the active flag) or a CHANGELOG line plus a consumer-spec note.
- Keep the lost information reachable: expose `bcd_device` separately when `product_id` becomes the PID.
- Grep usbee for every key and value literal listed in the ledger, and list the hits in `DBUS-V6-CONSUMER-SPEC.md`.

**Warning signs:**
A P-Fix commit changes an assertion value in `tests/dbus_interface.rs` or a JSON fixture with no matching CHANGELOG entry.

**Phase to address:** P-Wire (ledger). Every phase appends to it.

---

### Pitfall 9: Devices6 cut over outright while the shell extension lags

**What goes wrong:**
usbee is installed manually, not through extensions.gnome.org. Upgrading the crate (`cargo install` plus a user-service restart) takes effect immediately. A GNOME Shell extension update needs a re-login on Wayland. During that window the old usbee finds no Devices5 and shows "daemon incompatible". usbee's Devices6 support ships from a different repo on its own schedule.

**How to avoid:**
Publish Devices5 and Devices6 on the same object for at least one release (zbus serves several `#[interface]`s at one path), both backed by one snapshot. Keep Devices5's signature byte-identical, apply the bug-fix values to both, and document that. Add a `tests/dbus_interface.rs` case that calls every Devices5 member against the new daemon and checks signatures with introspection. Plan Devices5 removal as a later, explicit decision.

**Warning signs:**
The Devices5 test suite gets edited to "match" the new daemon, or a signal is emitted on only one interface after a refactor.

**Phase to address:** P-Wire (decision), plus the phase that implements the wire.

---

### Pitfall 10: An a{sv} wire shape that is extensible but typeless

**What goes wrong:**
a{sv} fixes positional-tuple growth (`(uus)` → `(uuus)`) but brings new failure modes:
- GJS `deepUnpack()` leaves the values as `GLib.Variant`, so code needs `recursiveUnpack()`. That discards the type, so a key silently changing `u` → `i` or `s` → `as` breaks Python or busctl consumers but not GJS.
- Missing key vs empty value becomes ambiguous.
- Key typos aren't caught by any compiler.
- zvariant's `DeserializeDict` had a reported failure with a nested a{sv} inside a{sv} (z-galaxy/zbus#1819, 2026). The workaround is `OwnedValue`.

**How to avoid:**
- One Rust source of truth for keys: a const table of key name, D-Bus type and "since" version, used by the serializer and by a test that checks every emitted key/type against the table.
- Rules: once published, a key never changes type. Absence means unknown. No sentinel values (`0` = unknown is a current wart in `link_speed_mbps`/`contract_mw`).
- Keep a small typed fixed core (id, category, status, headline) as struct fields and put only the growing parts in a{sv}. Avoid dicts nested in variants. Use flat dotted keys (`battery.status`) or a{sa{sv}} sections with explicit signatures.
- In the consumer spec, tell usbee to use `recursiveUnpack()` and to tolerate unknown keys.

**Phase to address:** P-Wire.

---

### Pitfall 11: New data sources the daemon never hears about, or hears about far too often

**What goes wrong:**
- `watch.rs` subscribes only to `usb` and `typec`. Battery (B1), TB link (B3), net (B4), DRM (B11), and `usb_power_delivery` capability changes would go stale in `usbeehived` until an unrelated USB event happens.
- Adding `power_supply` naively causes the opposite problem. HID peripheral batteries and UCSI psy (on every renegotiation) emit change uevents often. `run_loop` is a pure trailing debounce (`dirty = now + debounce` on every event, with no maximum wait), so at 1.5 s a chatty source can **starve refreshes indefinitely**.
- Each refresh re-enumerates every USB device and BOS blob. If capacity is part of the `changed` fingerprint, consumers get `DeviceChanged` on every 1 % step.

**How to avoid:**
- Subscribe per feature (`power_supply`, `thunderbolt`, `net`, `drm`, `usb_power_delivery`). Filter uevents before marking dirty: drop `scope=Device` power supplies, and drop net events for wireless and virtual interfaces.
- Add a max-latency cap (e.g. flush at most 3 s after the first dirty event, independent of the trailing timer).
- Pass the triggering subsystems in `RefreshReason` so a battery-only event can skip USB re-enumeration.
- Fingerprint battery state coarsely (status, threshold state, AC online). Leave capacity out.

**Warning signs:**
`usbeehived` CPU wakeups while idle with a Bluetooth mouse connected. No refresh while a mouse is moving or a PPS charger is renegotiating.

**Phase to address:** P-Events (watch changes) before P-Battery wires its verdicts to the daemon. Each feature phase adds its subscription.

---

### Pitfall 12: Re-enumerations invisible to snapshot diffing, or spurious after suspend

**What goes wrong:**
B12 ("USB re-enumerations while the Type-C partner stays attached") and B8 ("reconnected") lean on `SnapshotDiff`, which keys on `usb:<bus_port>`. A remove plus add *within one debounce window* leaves the id in both snapshots, so the diff sees nothing. Lengthening the debounce from 500 ms to 1.5 s hides more of them. System suspend/resume, `reset_resume` quirks and runtime-PM resets also cause re-enumerations unrelated to any fault. `over_current_count` is cumulative since boot, and some xHCI controllers report spurious over-current on resume.

**How to avoid:**
- Detect re-enumeration by `devnum` change at the same `bus_port` (already read as `dev_num`), or by counting remove/add uevents in the watch layer. Don't rely on the snapshot diff.
- Baseline `over_current_count` when the partner attaches and report deltas only. The CLI one-shot has no baseline, so it shows nothing rather than lifetime counts.
- Suppress fault hints across sleep. Listen to logind `PrepareForSleep`, or ignore events within a few seconds of resume.
- Wording stays "the connection was re-established N times", never "dropped N times" (PROJECT constraint).

**Phase to address:** P-Events.

---

### Pitfall 13: Self-confirming tests on a box with no Type-C hardware

**What goes wrong:**
The existing bugs survived because test and code were written from the same misreading: `pd.rs:308` asserts the wrong DFP mapping, and fixture `0x12A8_0001` hides the PID bug. Fixtures built by `tests/fixture_builder.rs` encode what the author thinks the kernel writes (newline, `0x%08x` hex, bracket formats, which files exist). On the user's UCSI laptop the reference captures contain **no partner or cable identity at all**, even with a Pixel 7 attached. So e-marker, trust, charger-hold-back (B13) and DP-lane features can't be UAT'd on that hardware, and the JSON captures can't be replayed as fixtures.

**How to avoid:**
- Independent vectors: kernel `pd_vdo.h` macros, upstream `docs/cables.json` (157 real VDOs with expected decodes, MIT; review the decodes, since the HP entry shows they can be wrong), and upstream golden fixtures.
- Add a sysfs capture command early (e.g. `usbeehive --capture-sysfs <dir>`) that copies the relevant attribute files with serials stripped. One run on the laptop then yields a replayable fixture tree. Request captures from users through `--report`.
- Per feature, record a "UAT-able on" matrix (UCSI x86 / tcpm / cros_ec / TB host) so verification never claims hardware coverage it lacks.
- Fixture builder helpers should emit kernel-exact formats (bracketed enums, `"20.0 Gb/s"`, `0x%08x`), and missing attributes should be the default.

**Phase to address:** P-Fix (vectors, capture command), P-Golden.

---

### Pitfall 14: Golden tests that are flaky, or that freeze wrong wording

**What goes wrong:**
Byte-for-byte goldens break on non-deterministic inputs:
- The tempdir `--sysfs-root` path leaks into the output (`sysfs_path` fields).
- The crate version string.
- The system `usb.ids`. After B7 vendor names depend on which distro and hwdata version the CI runner has.
- TTY and color detection, `NO_COLOR`, and terminal width.
- `read_dir` order (sorted in `reader`, but direct `fs::read_dir` exists in `sysfs/usb.rs:40`).

Goldens also become a Goodhart target. Regenerating them is easy, so a wrong verdict gets committed as "expected".

**How to avoid:**
- Normalize the version and sysfs root. Inject the vendor DB: tests use a pinned mini `usb.ids` fixture or the static table, never the host file. Force no-color.
- Make the regenerate env var fail the run on purpose (as spec B16 says).
- Land the harness **before** the wording-changing phases, so every later verdict or wording change shows up as a reviewed diff. Each golden fixture carries a comment naming the real-world case it models.

**Phase to address:** P-Golden, ordered right after (or inside) P-Fix.

---

### Pitfall 15: Advertised vs active altmode, overcorrected

**What goes wrong:**
A5 makes `transport.dp_altmode` mean `active`. On UCSI, altmode control is optional. Firmware often enters DP itself and reports `active` wrongly: there are reports of `active=no` with DP not engaging, and of `active=yes` with no lanes routed (Panther Lake). The DP role-assignment fix of 2026 is still being backported. "Not active" can be firmware noise.

**How to avoid:**
Make it tri-state (active / advertised-only / unknown). When the DRM side shows a connected DP connector or the typec `displayport/hpd` is 1, don't contradict it. For DP lane count (B10), read `pin_assignment` only when `configuration` isn't `[USB]`: the bracket can mark a pending pin assignment before configuration.

**Phase to address:** P-Fix (A5 as tri-state), P-Display.

---

### Pitfall 16: Thunderbolt facts claimed beyond what sysfs proves

**What goes wrong:**
- `generation` reads 4 for every USB4 router, so it can't separate TB4 from USB4 40G or from USB4 v2/TB5. Use link speed for that (Gen 4 = 40 Gb/s per lane).
- XDomain (host-to-host) entries lack `generation`, and are dropped today.
- `authorized=0` is transient while boltd authorizes a new device, so an immediate `blockedBySecurity` verdict flashes on every dock plug.
- Domain `security` levels `dponly`, `usbonly` and `nopcie` block PCIe tunnels without any `authorized=0`.
- The spec's Skip list says tunnelled-device grouping is unneeded because "the Linux USB tree is already hierarchical". For TB3 docks with their own xHCI (on tunnelled PCIe) that is false: dock USB devices hang off a separate root hub with no USB ancestry to the TB port. That breaks B8 "one event per dock" and B9 hub depth for those docks (MEDIUM: depends on the dock design; USB4 docks with USB3 tunnelling land under the host xHCI).

**How to avoid:**
Label "USB4 40 Gbps (Thunderbolt 4 class)", never "Thunderbolt 4". Apply the settle hold before any security verdict. Read `domainN/security`. For grouping, accept that TB-dock xHCI devices form a separate tree and say so in the consumer spec, rather than inventing ancestry.

**Phase to address:** P-Link, P-Events.

---

## Moderate Pitfalls (summary)

| Pitfall | What goes wrong | Prevention | Phase |
|---|---|---|---|
| `usb_capability` bracket misread | `usb2 [usb3]` brackets the **default mode for the next Enter_USB**, not the port maximum (ABI, Nov 2024). Using the bracket as "host limit" under-reports USB4 ports | Host capability = highest listed mode; attribute absent on most kernels → fall back to the root hub `speed` | P-Link |
| 240 W regardless of EPR bit | 50 V / 5 A without bit 17 (EPR capable) cannot enter EPR, so the real ceiling is 100 W SPR. Upstream DB has 2 such cables | Show 240 W only with EPR bit 17 and 50 V; otherwise "100 W (not EPR-capable)". This deviates from upstream, so record it as a decision | P-Fix |
| Reserved values hidden again | Mapping reserved speed (5–7) or current (3) to `Option::None` loses the "visible + warn" requirement | Add `Reserved(u8)` variants; render "reserved value N" | P-Fix |
| Cable VDO decoded for a VPD | SOP' identity with product type 6 (VPD, e.g. Apple USB-C EarPods) decoded as a cable gives nonsense ratings (upstream #542) | Gate on the ID-header product type before any cable decode | P-Fix |
| XID shown as "certified" | `cert_stat` non-zero is a vendor claim. Many e-markers put junk there | Show "claims USB-IF XID N"; "certified" only after a lookup in a user-fetched list | P-Trust |
| usb.ids handling | Not strictly UTF-8 historically; ~700 KB parsed per call; distro paths vary (`/usr/share/hwdata`, `/usr/share/misc`, `XDG_DATA_DIRS`) | Parse lazily once (`OnceLock`), decode lossily, static table fallback, hwdb `ID_VENDOR_FROM_DATABASE` as an option | P-Trust |
| E-marker silicon VID named as brand | VIA (0x2109), CPS, Injoinic etc. are chip vendors; "Cable by VIA Labs" misleads | B6 table applies before any brand wording; zero VID with a clean VDO is a note (32 of 157 upstream DB cables have zero VID) | P-Trust |
| Net `speed` semantics | Down or not-running interfaces return EINVAL or `-1`; wireless has no meaningful `speed`; `device` of USB4/TB PCIe NICs is PCI, not USB | `speed <= 0` = unknown; skip `wireless`/`phy80211`; `usbLinkLimits` only for USB-parented NICs; compare against practical throughput (5 Gbps USB carries well under 5 GbE), hedged | P-Net |
| ethtool netlink dependency | A genetlink crate may raise MSRV or pull in heavy deps, breaking `default-features = false` | Separate optional feature; check MSRV 1.85 before adopting | P-Net |
| Live display mode | `/sys/class/drm/*/modes` is the list, not the active mode; DRM ioctls need FFI (`#![deny(unsafe_code)]`) or the `drm` crate; MST and TB-tunnelled DP show up as extra connectors | Report `unknownMode` without a safe unprivileged source; never infer the active mode from the first `modes` line | P-Display |
| EDID as untrusted input | Bad checksums, extension counts past the blob end, EDID overridden by docks/KVMs | Same no-panic, truncated-flag contract as `bos.rs`; fuzz the parsers; attribution and THIRD_PARTY_NOTICES for edid-decode formulas | P-Display |
| Library semver | New enum variants (`ProductType::PowerBrick`, `Reserved`) and struct fields break downstream exhaustive matches and struct literals | Mark public decode enums/structs `#[non_exhaustive]` in this 0.13 bump; add `cargo semver-checks` to the release gate | P-Fix |
| Identity appears late | Identity files read 0 until Discover Identity completes; `read_identity` returns `None`, and the daemon only refreshes if a change uevent arrives | Confirm the uevent on identity update for the target drivers; otherwise re-read identity on the hold timer after partner attach | P-Events |

## Minor Pitfalls

- **Raw `std::fs` outside `sysfs::reader`**: `sysfs/typec.rs` calls `std::fs::canonicalize` and `sysfs/usb.rs` calls `fs::read_dir` directly. Copying that style into new `battery.rs`, `net.rs` and `drm.rs` breaks the convention and the `--sysfs-root` fixtures. Add `reader::canonicalize` and route new code through it.
- **UCSI psy name**: `ucsi-source-psy-{USBC000:00}{n+1}` is ACPI-specific (`dev_name` + connector number). cros_ec and pmic_glink systems name supplies differently, so match via the typec port's `power_supply` link or the `type=USB` scan, not by name format.
- **Speed labels as wire values**: if "USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)" is a display string, keep a machine key (`usb4_gen3`) on the wire so wording tweaks don't break consumers.
- **D-Bus `Version` property**: consumers may gate features on it. Keep it the crate version, and advertise capabilities through the interface name and keys, not version parsing.

## Technical Debt Patterns

| Shortcut | Immediate Benefit | Long-term Cost | When Acceptable |
|---|---|---|---|
| Decode only the PD 3.x layout | Simpler decoder | False EPR/trust verdicts on PD 2.0 cables (Pitfall 1) | Never |
| Name-glob power supplies | One-line enumeration | Misses non-ACPI platforms, wakes HID devices | Never |
| Add each new verdict as another `properties` key on Devices5 | No bump needed | Key sprawl, the very thing Devices6 exists to fix | Only for keys designed in P-Wire |
| Skip Devices5 compatibility | Less daemon code | Broken shell session on upgrade | Only if usbee ships first and the user agrees |
| Host `usb.ids` in tests | Realistic names | Distro-dependent goldens | Never in goldens; fine in one opt-in smoke test |
| Hard-coded hold and debounce values | Fast to land | Can't tune per source (battery 5 s vs USB 1.5 s) | MVP, as named consts per source |

## Integration Gotchas

| Integration | Common Mistake | Correct Approach |
|---|---|---|
| Kernel typec ABI | Assume attributes exist (`usb_capability` 2024+, `displayport/hpd` 2022+, cable `type` absent when unknown) | Every new attribute optional; fixtures default to absent |
| power_supply ABI | Assume `charge_behaviour` is a plain value | Bracketed list (`[auto] inhibit-charge`) like `charge_types`; shared parser |
| Thunderbolt ABI | Integer-parse `rx_speed` | Per-lane string with `Gb/s` unit; rx/tx may differ |
| usbee (GJS) | Rely on `deepUnpack` for a{sv} | `recursiveUnpack()`; tolerate unknown keys; spec states the types |
| zbus 5 / zvariant | Nested a{sv} through `DeserializeDict` | Flat keys or `OwnedValue`; round-trip test per key |
| boltd | Treat `authorized=0` as final | Settle hold; read domain `security` |
| logind | Ignore sleep | Suppress fault hints around `PrepareForSleep` |

## Performance Traps

| Trap | Symptoms | Prevention | When It Breaks |
|---|---|---|---|
| Full re-enumeration on every power_supply uevent | Idle daemon wakeups; gnome-shell redraws | Uevent filtering, subsystem-aware refresh | With any Bluetooth/HID battery device |
| usb.ids parse per summary | CLI startup lag, daemon CPU on each refresh | Parse once, cache | Every run |
| `recursiveUnpack` of large ListDevices in gnome-shell | Main-loop stalls on dock plug | Keep the payload lean; grouped signals carry ids, not full entries | Docks with 20+ devices |
| Trailing debounce without a cap | Daemon never refreshes during a flapping device | Max-latency flush | Chatty sources (Pitfall 11) |

## Security Mistakes

| Mistake | Risk | Prevention |
|---|---|---|
| Escaping only `display_name()` | Terminal injection via usb.ids text, EDID monitor names, battery `model_name`, TB `device_name`, net names | Escape C0/C1 and bidi controls at the **text sink** in `output.rs` for every string, not per field |
| `--report` builds markdown and an issue URL from device strings | Markdown or link injection, `@mention` pings, an over-long URL (GitHub truncates around 8 KB) | Code-fence device strings, percent-encode, cap length and point to a gist/file for the rest |
| Reports leak serials | Device serial numbers and MACs are personal data | Strip `serial`, MACs and hostnames from `--report` and `--capture-sysfs` by default |
| Bundling the USB-IF list | Undocumented usb.org endpoints, licensing | Optional user-fetched file only (already in scope rules) |

## UX Pitfalls

| Pitfall | User Impact | Better Approach |
|---|---|---|
| Blaming the hub where the cable or uplink is at fault | Same wrong-blame problem as before, moved to a different component | Pitfall 3 rule; "unknown" when twin evidence is missing |
| "Charge limit reached" on a machine with a firmware-only limit | Misses the IdeaPad case or claims a fake percentage | Evidence-graded battery wording |
| "Proven" badge from one negotiated contract | Overstates quality; resets every connection (link-speed memory is out of scope) | "Seen negotiating N W / N Gbps on this connection" |
| Fault hints after resume | Users chase phantom cable faults | Sleep suppression; hedged "re-established" wording |
| Zero VID called counterfeit | Insults legitimate cheap cables (32 of 157 upstream DB entries have zero VID) | Note, not warning (A7, B5) |

## "Looks Done But Isn't" Checklist

- [ ] **Cable VDO fix:** passes PD 3.x vectors but not checked against a PD 2.0 vector (`0x00402FB2` must not decode 50 V).
- [ ] **Data-link verdict:** checked with Gen 1/Gen 2 devices, never with a Gen 2x2 (`speed=20000`, `rx_lanes=2`) fixture.
- [ ] **Battery verdicts:** ThinkPad numeric threshold works; IdeaPad `charge_types [Long_Life]` and legacy `conservation_mode` untested.
- [ ] **Daemon battery support:** verdicts are right in the CLI, but `power_supply` was never added to `WatcherConfig`, so the daemon is stale.
- [ ] **Devices6:** new interface tested; Devices5 compatibility tests edited instead of kept.
- [ ] **Consumer spec:** lists new keys but not the semantic-change ledger entries (DP active, PID, DFP Host, 240 W).
- [ ] **Golden tests:** pass locally, fail on a CI runner with a different `usb.ids`.
- [ ] **Terminal escaping:** applied to product/manufacturer but not to the new EDID, battery and TB strings.
- [ ] **Release gate:** `cargo test` passes, but `--features dbus` tests, all-features clippy and rustdoc both ways were not run (AGENTS.md gate).
- [ ] **Hardware UAT:** marked passed for e-marker features on a laptop whose UCSI exposes no cable identity.

## Recovery Strategies

| Pitfall | Recovery Cost | Recovery Steps |
|---|---|---|
| Wrong VDO layout shipped | MEDIUM | Patch release; CHANGELOG lists the affected VDO patterns; add vectors |
| Wire semantic drift found after release | HIGH | Can't un-ship the value under that key; add a correctly named key, deprecate the old one, wait for Devices7 to remove it |
| Devices5 dropped too early | LOW | Re-add the adapter interface in a patch release (keep the old impl in git history) |
| Flaky goldens | LOW | Inject the vendor DB and normalize paths; regenerate once with review |
| Fault-hint false positives | LOW | Lower to a note; add sleep suppression |

## Pitfall-to-Phase Mapping

| Pitfall | Prevention Phase | Verification |
|---|---|---|
| 1 PD 2.0 layout | P-Fix, P-Trust | `0x00402FB2` → 20 V, no EPR; bit-4-only passive → no trust flag |
| 2 SSP lane double-count | P-Link (fix spec text first) | Gen 2x2 fixture → 20000 Mbps |
| 3 Hub blame | P-Link | Dock fixture with only the USB2 companion → "SuperSpeed link down", not "hub" |
| 4 TB cable ceiling | P-Link | TB3 cable fixture at 20 Gb/s/lane → no `cableLimit` |
| 5–6 Battery semantics, selection | P-Battery | Fixture matrix (numeric, `Long_Life`, legacy, Unknown, HID scope) |
| 7 UCSI ceilings | P-Battery, P-Trust, P-Output | No "delivered"/"measured" wording on UCSI-sourced facts |
| 8 Semantic ledger | P-Wire (all phases append) | Ledger present in the consumer spec; usbee grep hits listed |
| 9 Side-by-side wire | P-Wire | Devices5 tests unchanged and passing against the new daemon |
| 10 a{sv} typing | P-Wire | Key/type table test |
| 11 Subscriptions and debounce | P-Events | Unit test: continuous events still flush within the cap |
| 12 Re-enumeration detection | P-Events | devnum-change fixture; resume suppression test |
| 13 Self-confirming tests | P-Fix (vectors, capture tool) | Vectors traceable to kernel macros or the upstream DB |
| 14 Golden flakiness | P-Golden | Goldens pass with `usb.ids` absent and with a different one |
| 15 Altmode tri-state | P-Fix, P-Display | Fixture: advertised, active unknown → no "not active" claim |
| 16 TB claims | P-Link, P-Events | No "Thunderbolt 4" string derived from `generation` |

**Ordering implications for the roadmap:**
1. P-Fix must take a PD-revision parameter and the `Reserved` variants. Doing those later means changing the decoder signature twice.
2. P-Golden belongs right after P-Fix, before any verdict or wording work.
3. P-Wire's semantic ledger needs P-Fix's value changes as input.
4. Watch-layer changes (subscriptions, max-latency cap, subsystem-aware refresh) are a prerequisite for daemon-side B1, B3, B4 and B11, and belong at the start of P-Events or as a small enabling step before P-Battery.
5. Spec B2's `speed × rx_lanes` and the Skip-list claim about tunnelled grouping should be corrected in the spec before planning those phases.

**Research flags:** P-Link (TB cable-mode VDO and Active VDO2 bit semantics need checking against the kernel's `pd_vdo.h`), P-Battery (vendor charge-limit attribute inventory), P-Display (no unprivileged live-mode source found) need deeper research. P-Golden and P-Output follow standard patterns.

## Sources

- Kernel `drivers/usb/core/sysfs.c` `speed_show` / `rx_lanes_show` (Gen 2x2 = "20000"; lanes separate). HIGH, primary source.
- Kernel `drivers/usb/typec/ucsi/psy.c` (current_now from RDO, current_max over fixed PDOs, name format). HIGH, primary source.
- Kernel `drivers/power/supply/power_supply_sysfs.c` and `Documentation/ABI/testing/sysfs-class-power` (bracketed `charge_behaviour`/`charge_types`, scope values, attribute visibility). HIGH.
- Kernel `Documentation/ABI/testing/sysfs-class-typec` (identity reads 0 until discovered; `usb_capability` bracket = next Enter_USB default; cable `type` may be absent). HIGH.
- Kernel `Documentation/ABI/testing/sysfs-driver-typec-displayport`, `sysfs-bus-thunderbolt` (per-lane `rx_speed`, `generation` = 4 for USB4, domain security levels). HIGH.
- PD 2.0 Cable VDO layout: [kernel pd_vdo.h](https://elixir.bootlin.com/linux/latest/source/include/linux/usb/pd_vdo.h), [Kyle Tso PD rev 2.0 VDO patch](https://lore.kernel.org/linux-devicetree/20210531095737.2258642-3-kyletso@google.com/), [Richtek RT1731 datasheet](https://www.unikeyic.com/media/datasheet/e9/c7/ca27/e9/49093f7aed7f2928ed3e164e53b91e7b.pdf). MEDIUM to HIGH.
- Upstream WhatCable `origin/main` `docs/cables.json` (157 real VDOs; counts computed locally) and `Sources/WhatCableCore/PD/USBPDVDO.swift`. HIGH for the data, decodes reviewed.
- ThinkPad "Not Charging" quirk: [lore](https://lore.kernel.org/lkml/20211222212014.66971-1-linux@weissschuh.net/); 2026 ACPI battery regression and fix: [regression report](https://ratatoskr.run/linux-acpi/2026/07/17214342), [v2 fix](https://ratatoskr.run/linux-acpi/2026/07/17289927). MEDIUM.
- IdeaPad `charge_types` / `Long_Life`: [TLP #908](https://github.com/linrunner/TLP/issues/908), [dux-shell #3278](https://github.com/duxlabs-dev/dux-shell/issues/3278), [LKML Rapid Charge series](https://lkml.org/lkml/2025/11/6/14). MEDIUM.
- UCSI altmode `active` unreliability: [SLIMBOOK EC analysis](https://gist.github.com/gnespolino/81abd597153fd19aa2a039f66b8359a3), [omarchy #11864](https://github.com/omacom/omarchy/issues/11864), [UCSI DP role inversion patch](https://ratatoskr.run/linux-usb/2026/06/17073183/t). MEDIUM.
- GJS a{sv} unpacking: [gjs.guide GVariant](https://gjs.guide/guides/glib/gvariant.html), [gjs.guide D-Bus](https://gjs.guide/guides/gio/dbus.html). MEDIUM to HIGH.
- zvariant dict derive and nested-dict issue: [docs.rs DeserializeDict](https://docs.rs/zvariant/latest/zvariant/derive.DeserializeDict.html), [zbus #1819](https://github.com/z-galaxy/zbus/issues/1819), [zbus FAQ](https://z-galaxy.github.io/zbus/faq.html). MEDIUM.
- Repo sources read: `src/pd.rs`, `src/cable.rs`, `src/sysfs/typec.rs`, `src/watch.rs` (`run_loop`), `src/sysfs/manager.rs` (`SnapshotDiff`), `src/dbus.rs` header, `yogi-charging*.json`; usbee `src/dbus-client.js`, `link-verdict.js`, `property-policy.js`, `label-table.js`, `popover.js`, `README.md`.

---
*Pitfalls research for: Linux USB-C/PD diagnostics, usbeehive v0.13 WhatCable sync*
*Researched: 2026-12-07*
