---
phase: 06-network-adapters
plan: 01
subsystem: sysfs, model, verdicts, cli
tags: [rust, sysfs, class-net, usb-ethernet, verdict, golden]

requires:
  - phase: 03-model-refactor-and-devices6-skeleton
    provides: verdict envelope + PRODUCERS, BuildContext, Topology, data_rate hub attribution, golden harness
provides:
  - NetAdapter model (src/net.rs), pick_for_usb, speed_label
  - Sysfs::usb_net_adapters (src/sysfs/net.rs)
  - DeviceSummary.network, BuildContext.net_adapters / with_net_adapters
  - Snapshot.net_adapters, build_summaries_with_net
  - network verdict producer (usb_link_limits)
  - net.* CLI properties, --list finding line, --json network object, tree hint
  - six net_* golden scenarios
affects: [06-02 Devices6 network section and daemon refresh, 06-03 ethtool and below_adapter_maximum, phases 4/5/7/8 merges of verdict.rs/output.rs/manager.rs]

actuals:
  tokens: 31400
  tasks: 3
  commits: 4
plan_head_before: ba52b1fdb1ba22007ff47b4ea2a58429cc031fd2
plan_head_after: ce18c1e4d9eccddbb76eea3d86a7257a197374ff

tech-stack:
  added: []
  patterns:
    - "class/net qualification by link text only (device basename + device/subsystem), never canonicalize"
    - "Optional model section with skip_serializing_if keeps older model.json goldens byte-identical"

key-files:
  created:
    - src/net.rs
    - src/sysfs/net.rs
    - tests/net_adapters.rs
    - tests/golden/net_*.{tree.txt,list.txt,json,model.json} (24 files)
  modified:
    - src/lib.rs
    - src/sysfs/mod.rs
    - src/sysfs/manager.rs
    - src/summary/mod.rs
    - src/summary/context.rs
    - src/summary/usb.rs
    - src/summary/typec.rs
    - src/verdict.rs
    - src/output.rs
    - tests/fixture_builder.rs
    - tests/golden.rs

key-decisions:
  - "usb_link_limits text uses bos::rate_str (2.5 Gbps / 480 Mbps), not D-07's 2500 Mbps example (inferred)"
  - "NetAdapter carries adapter_max_mbps and advertised_max_mbps from the start, always None until 06-03 (inferred)"
  - "net.* properties go last, after product_db (inferred)"
  - "Tree shows ifname + Ethernet speed only; the verdict appears in --list and --json (inferred)"
  - "duplex folds to None whenever speed is unknown: r8152 reports half with no link (Rule 1, seen live)"
  - "Error counters parse as u64 before saturating, so values above i64::MAX still saturate (inferred)"

patterns-established:
  - "A cross-device fact is a slice on BuildContext plus a typed Option field on DeviceSummary"

requirements-completed: [NET-01]

coverage:
  - id: D1
    description: "USB Ethernet netdevs join their USB device; wireless, PCIe, Thunderbolt, virtual, non-Ethernet and USB-device-bound netdevs join nothing"
    requirement: NET-01
    verification:
      - kind: integration
        ref: "tests/net_adapters.rs (15 tests)"
        status: pass
      - kind: unit
        ref: "src/sysfs/net.rs tests (interface names, value folding)"
        status: pass
    human_judgment: false
  - id: D2
    description: "usb_link_limits (notice) when carrier up and Ethernet speed > USB speed; hub culprit only when data_rate names one"
    requirement: NET-01
    verification:
      - kind: unit
        ref: "src/verdict.rs network_* tests"
        status: pass
    human_judgment: false
  - id: D3
    description: "CLI tree, --list and --json show the adapter facts and the finding; six goldens pinned; older goldens unchanged"
    requirement: NET-01
    verification:
      - kind: integration
        ref: "cargo test --test golden (29 scenarios)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Real USB Ethernet adapter with a live link on a 480 Mbps USB link raises usb_link_limits"
    requirement: NET-01
    verification: []
    human_judgment: true
    rationale: "Needs a real USB adapter with a cable in a USB 2.0 port; only a link-down RTL8153 was available on the dev box"

duration: 12min
completed: 2026-12-08
status: complete
---

# Phase 6 Plan 01: USB Ethernet adapters from sysfs Summary

**USB Ethernet netdevs from `/sys/class/net` join their USB device's summary as `network`, raise `usb_link_limits` when the Ethernet link outruns the USB link (naming a USB 2.0 hub when `data_rate` does), and show in the CLI tree, `--list` and `--json`, pinned by six new golden scenarios.**

## Performance

- **Duration:** about 12 min
- **Started:** 2026-12-08T00:43:39Z
- **Completed:** 2026-12-08
- **Tasks:** 3 of 3
- **Files:** 11 modified, 3 source/test files and 24 goldens created

## Accomplishments

- `NetAdapter` model, `Sysfs::usb_net_adapters` reader and the join to `DeviceSummary.network` through `BuildContext.net_adapters` and `build_summaries_with_net`; `build_summaries` keeps its signature.
- `network` producer in `PRODUCERS`: `usb_link_limits`, notice, strict `net > usb` with carrier up.
- CLI rendering and six golden scenarios; all 20 older scenarios byte-identical.

## Final `NetAdapter` fields

`ifname: String`, `usb_bus_port: String`, `speed_mbps: Option<u32>`, `duplex: Option<String>`, `carrier: Option<bool>`, `operstate: Option<String>`, `rx_errors: Option<u32>`, `tx_errors: Option<u32>`, `adapter_max_mbps: Option<u32>`, `advertised_max_mbps: Option<u32>`. Derives `Debug, Clone, Default, PartialEq, Eq, Serialize`; snake_case serde names. Folding: speed `-1`/`0`/garbage/unreadable gives `None`; duplex `unknown`, unreadable or without a known speed gives `None`; carrier `1`/`0` else `None`; operstate `unknown` gives `None`; counters saturate at `u32::MAX`.

`pick_for_usb` order: carrier up first, then higher `speed_mbps`, then smaller ifname.

## `net.*` property keys and labels

Pushed after `product_db`, each only when known:

| Key | Label |
|---|---|
| `net.ifname` | Network interface |
| `net.speed_mbps` | Ethernet speed (Mbps) |
| `net.duplex` | Duplex |
| `net.carrier` | Carrier (`true`/`false`) |
| `net.operstate` | Interface state |
| `net.rx_errors` | RX errors |
| `net.tx_errors` | TX errors |
| `net.adapter_max_mbps` | Adapter maximum (Mbps) (06-03 fills it) |

## Formats

- Tree hint (dim, after any class hint): `(<ifname>: <speed_label> Ethernet)`, or `(<ifname>: no Ethernet link)` when carrier is not up or speed is unknown. Ifname escaped through `term()`.
- `--list` finding: `  • Network: <summary>` and, when the detail is non-empty, a dim indented second line. No warning glyph.
- `--json`: a `network` object after `dataRate` with `ifname`, `speedMbps`, `duplex`, `carrier`, `operstate`, `rxErrors`, `txErrors`, `adapterMaxMbps` (each only when known) and `verdict` {`code`, `severity`, `summary`, `detail`} when a network verdict exists.
- Verdict text: summary `Ethernet linked at <net> over a <usb> USB link`; detail `The USB link carries less than the Ethernet link`, or with a hub `The hub <id> on the USB path holds the link at <usb>, less than the Ethernet link`. Facts in order: `net_speed_mbps`, `usb_speed_mbps`, `adapter_max_mbps` (when known), `limiting_hub_id` (hub only).

## Golden scenarios

| Scenario | Network output |
|---|---|
| `net_2g5_on_usb2_port` | RTL8156 at 480 Mbps, 2500 full up: `Network: Ethernet linked at 2.5 Gbps over a 480 Mbps USB link`, culprit unknown, detail "The USB link carries less than the Ethernet link" |
| `net_1g_on_5g_link` | AX88179A at 5 Gbps, 1000 full up: facts only, tree `(enp0s20f0u3: 1 Gbps Ethernet)`, no verdict |
| `net_link_down` | RTL8156 at 5 Gbps, speed -1: ifname, carrier false, state down, counters; no speed, no duplex, no verdict; tree `(enp0s20f0u3: no Ethernet link)` |
| `net_wireless_dongle` | RTL8811CU dongle with `wireless/`: no network facts anywhere |
| `net_pcie_nic` | `enp38s0` on PCIe next to a USB mouse: no network facts anywhere |
| `net_behind_usb2_hub` | AX88179A behind the USB 2.0 hub `2-1`, 1000 full up: `Network: Ethernet linked at 1 Gbps over a 480 Mbps USB link`, culprit hub, `limiting_hub_id` `usb:2-1`, detail names the hub |

## Task Commits

1. **Task 1: tracer, class/net to usb_link_limits** - `09a8296` (feat)
2. **Task 2: exclusions, value folding, deterministic pick, hub culprit** - `384bca0` (feat)
3. **Task 3: CLI tree, list, JSON and six goldens** - `e3b30ca` (feat)
4. **Fix: duplex only with a link** - `ce18c1e` (fix)

## Decisions Made

All inferred and reversible until 0.13.0 ships: the five listed in the plan objective (rate_str wording, `adapter_max_mbps`/`advertised_max_mbps` present but `None`, `net.*` after `product_db`, tree shows ifname and speed only, path-style fixture ifnames), plus: counters parse as `u64` before saturating (the plan said `read_int`, which is `i64` and would drop counters above `i64::MAX`); USB speed comes from `DeviceSummary.link_speed_mbps`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Duplex reported without a link**
- **Found during:** Task 3 live check on the dev box
- **Issue:** A real RTL8153 (`r8152`, no cable) reads `speed` -1, `carrier` 0 but `duplex` `half`; the CLI showed "Duplex: half" for a link that does not exist.
- **Fix:** `fold_duplex` returns `None` when the speed is unknown; unit and fixture tests added; `NetAdapter.duplex` doc updated. No golden changed (the link-down scenario already used `unknown`).
- **Files modified:** src/sysfs/net.rs, src/net.rs, tests/net_adapters.rs
- **Commit:** ce18c1e

**Total deviations:** 1 auto-fixed (Rule 1). **Impact:** none on scope; D-04 holds for every listed value.

## Verification

- Targeted after each task: `cargo test --lib net::`, `--lib verdict::`, `--test net_adapters`, `--test golden`.
- Full suites once at the end (rerun after the duplex fix): `cargo test` 477 passed, `cargo test --no-default-features` 268 passed, `cargo test --no-default-features --features dbus` 530 passed.
- `cargo fmt --all --check`, clippy (default and `--all-features`, `-D warnings`) and both rustdoc gates clean.
- Guards: no pre-existing golden changed, `tests/dbus_interface.rs`, `Cargo.toml` and `Cargo.lock` untouched.
- Live: the dev box now has a USB RTL8153 (`5-2.1.1`, behind a dock, link down); the CLI shows its facts and `(…: no Ethernet link)`, no verdict. The PCIe `enp38s0`, `wlo1`, docker bridges and veths show nothing.

## Pending human UAT

- Plug a USB Ethernet adapter with a cable into a USB 2.0 port (or behind a USB 2.0 hub) with a gigabit or faster link partner, and confirm `usbeehive --list` shows `Network: Ethernet linked at … over a 480 Mbps USB link` (and the hub when one is in the path).
- Assumption A4 (every USB NIC driver binds its netdev to a USB interface, not the device) holds for `r8152` on this box; other drivers (`cdc_ncm`, `ax88179_178a`, `asix`) are unconfirmed on hardware.

## Known Stubs

None. `adapter_max_mbps` and `advertised_max_mbps` are always `None` by design until 06-03's `ethtool` probe fills them.

## Threat Flags

None beyond the plan's threat model (T-06-01 escaped ifname tested in `net_hint_escapes_the_interface_name`; T-06-02 covered by the value tests).

## Requirement status

`requirements.mark-complete NET-01` was reverted on purpose (inferred): NET-01 also covers the Devices6 side, which 06-02 delivers (its plan lists NET-01 too). REQUIREMENTS.md keeps NET-01 pending until then.

## Next Phase Readiness

06-02 can read `DeviceSummary.network` in the Devices6 `network` section and `Snapshot.net_adapters` for the daemon timer. 06-03 fills `adapter_max_mbps` / `advertised_max_mbps` and extends the `network` producer.

## Self-Check: PASSED

Files: src/net.rs, src/sysfs/net.rs, tests/net_adapters.rs, tests/golden/net_* present. Commits 09a8296, 384bca0, e3b30ca, ce18c1e are ancestors of HEAD.
