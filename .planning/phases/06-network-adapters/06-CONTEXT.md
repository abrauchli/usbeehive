# Phase 6: Network adapters - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** `--auto` (unattended). Every choice below is `(inferred)` from the design spec, ROADMAP and 03-10 file-touch map unless it cites a locked ID.

<domain>
## Phase Boundary

USB Ethernet adapters show speed, duplex, carrier, operstate and error counters next to their USB device, and get a `network` verdict saying whether the USB link (`usb_link_limits`, sysfs alone, NET-01) or the wire side (`below_adapter_maximum`, optional `ethtool` feature, NET-02) limits throughput. Out of scope: Wi-Fi, PCIe and Thunderbolt NICs, tuning advice, any Devices6 reshaping.
</domain>

<decisions>
## Implementation Decisions

### Model and join (NET-01)
- **D-01:** New pure model `src/net.rs` (`NetAdapter`: ifname, speed_mbps, duplex, carrier, operstate, rx/tx error counts, optional adapter_max_mbps) plus reader `src/sysfs/net.rs` going through `crate::sysfs::reader` only. Missing paths give empty results, never a panic.
- **D-02:** The join: for each `/sys/class/net/<if>`, resolve its `device` link to the USB interface directory (`1-2:1.0`), take its parent USB device id (`1-2`) and attach the adapter to that `UsbDevice`'s summary. Only interfaces with `type` = 1 (Ethernet), no `wireless/` dir and no `phy80211`, whose resolved device is on the `usb` subsystem, qualify. PCIe, Thunderbolt, virtual (bridge, veth, docker) and wireless interfaces get nothing.
- **D-03:** The adapter is a section on the existing `usb:` entry (spec 2.1), not its own entry. Snapshot gains the net list; `BuildContext` gains one `Default`-able field (net index by USB parent id), filled in `sysfs/manager.rs`, read once in `from_usb_device_in`.
- **D-04:** Kernel value handling: `speed` of -1 or unreadable (interface down) publishes no `speed_mbps`; `duplex` `unknown` or unreadable publishes no key; `carrier` unreadable (interface down) publishes no key; `operstate` `unknown` no key; any other unmapped operstate/duplex string publishes `unknown` (Phase 3 rule). Error counters saturate at `u32::MAX`.
- **D-05:** Devices6 section `network` per spec keys 5 (`ifname`, `speed_mbps`, `duplex`, `carrier`, `operstate`, `rx_errors_count`, `tx_errors_count`, `adapter_max_mbps`), enum tokens per spec tables 4.33 and 4.34, in `src/dbus/v6/network.rs`; one `SECTION_BUILDERS` line, `network` in `FEATURES` (and `verdict:network`, plus `ethtool` capability name only when the feature is built and usable).

### Verdict `usb_link_limits` (NET-01)
- **D-06:** Family `Network` producer in `verdict.rs` (one fn, one `PRODUCERS` line, edit the "No producer yet" doc line). Rule: carrier up, `speed_mbps` known, USB negotiated speed known, and `net_speed_mbps > usb_speed_mbps` gives `usb_link_limits`, severity `notice`. Equal or lower Ethernet speed gives no verdict. A 2.5 GbE link on 480 Mbps is the roadmap case; 1 GbE on 480 also fires; 100 Mbit on 480 does not. (inferred: strict comparison, no protocol-overhead margin, because the sysfs-alone verdict must never blame USB on a guess.)
- **D-07:** Culprit per spec 7.2: `hub` with `limiting_hub_id` when the entry's own `data_rate` assessment names a hub, else `unknown`. Facts `net_speed_mbps`, `usb_speed_mbps` (and `limiting_hub_id`). Summary states the finding ("Ethernet linked at 2500 Mbps over a 480 Mbps USB link"), no remedy.
- **D-08:** No verdict when the interface is down, carrier absent, wireless, or not USB. Typed value lives on `DeviceSummary` like the other families and is derived to the envelope on demand.

### Verdict `below_adapter_maximum` and ethtool (NET-02)
- **D-09:** Cargo feature `ethtool`, off by default (inferred: it adds a dependency or unsafe socket code), not implied by `dbus`; `--no-default-features --features cli,sysfs` must keep building with and without it. Queries `ETHTOOL_MSG_LINKMODES_GET` over generic netlink (family `ethtool`), unprivileged read; no root, no `ioctl` fallback needing capabilities. Planner/researcher chooses between a small sync crate (e.g. `neli`) and a hand-rolled genetlink socket via `libc`, subject to MSRV 1.85 (`cargo +1.85 build --locked --all-features`), sync only, no tokio, and `#![deny(unsafe_code)]` (a local re-allow as in `watch.rs` is acceptable).
- **D-10:** Pure decode lives in a separate parser fn over bytes (`src/net.rs` or `src/ethtool.rs`) so tests run on byte fixtures; the socket part is a thin shell. Adapter maximum = highest speed among the `supported` link-mode bits (the `ours`/supported bitset), mapped from a table of mode bits to Mbps.
- **D-11:** `below_adapter_maximum` (severity `notice`, culprit `unknown`, facts `net_speed_mbps`, `adapter_max_mbps`) fires when carrier is up and `net_speed_mbps < adapter_max_mbps` and `usb_link_limits` did not already fire (USB limit wins: one verdict per family). Text names cable, switch and router together and blames none.
- **D-12:** The probe is skipped under `--sysfs-root` (fixture and capture roots) and any non-real root, so goldens and fixtures never touch the host; every failure (feature off, family missing, EPERM, parse error, timeout) degrades to an absent `adapter_max_mbps`, never an error and never a hang (bounded socket receive timeout).

### Staleness (SC3)
- **D-13:** The `net` uevent subsystem is added to `DAEMON_SUBSYSTEMS` (one entry) for add/remove/rename. The kernel sends no uevent on carrier or speed change, so the daemon also requests a timer wake (about 5 s, reusing the existing `WatchConfig` timer) only while the snapshot holds at least one USB network adapter; if that proves invasive in `usbeehived.rs`, fall back to documenting the staleness in the README (SC3 allows either). The CLI `--watch` path follows the same rule or documents it.

### CLI and docs
- **D-14:** CLI tree, `--list` and `--json` show the adapter facts next to the USB device through the `output.rs` label table (one label per new property), the verdict as a one-line finding. Goldens regenerate in the same commit as the code that causes each change, reviewed.
- **D-15:** Fixtures: new `tests/fixture_builder.rs` helper writes `class/net/<if>` trees linked to a USB interface dir; scenarios cover 2.5G-on-480, 1G-on-5G (no verdict), down interface (-1), wireless, PCIe NIC, and a hub-limited case. Real USB-Ethernet behavior is pending human UAT.
- **D-16:** README and CHANGELOG `[Unreleased]` get small additive entries (feature, wire keys, staleness note); AGENTS.md Key files table gains `src/net.rs`, `src/sysfs/net.rs`.

### Research resolutions (inferred, orchestrator, 2026-12-07)
- **D-17:** Per 06-RESEARCH.md: adapter lives on `DeviceSummary.network: Option<NetAdapter>` (skip_serializing_if none, goldens of other scenarios stay byte-identical); `BuildContext` carries a `&[NetAdapter]` slice; add `build_summaries_with_net` rather than changing `build_summaries`.
- **D-18:** ethtool transport is `rustix` with `net` feature (already in Cargo.lock), hand-encoded genetlink, no `unsafe`, no `NLM_F_ACK`, mask attribute types with 0x3fff. Feature `ethtool = ["dep:rustix", "sysfs"]`. Probe gated on a live flag on `Sysfs` (true only for `Sysfs::linux()`).
- **D-19:** `below_adapter_maximum` fires only when the link is below the advertised maximum (narrowing D-11); `usb_link_limits` includes `adapter_max_mbps` fact when known.
- **D-20:** Devices6 fingerprint includes `net.carrier` and `net.speed_mbps` (Devices5 untouched). Capturing `class/net` is deferred (MAC-bearing `enx` names); README notes it. Phase gate adds `cargo test --features ethtool`.

### Claude's Discretion
- Exact summary and detail wording, internal type names, mode-bit table layout, and whether `adapter_max_mbps` is stored on `NetAdapter` or beside it.
- Whether the timer wake lives in the daemon closure or `WatchConfig`.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Wire contract
- `.planning/specs/DBUS-V6-DESIGN-SPEC.md` sections 2.1 (network row), 2.2 (`network` section), 4.33, 4.34, 4.47, 5 (`network.*` keys, `verdicts.network`), 7.1 facts (`net_speed_mbps`, `usb_speed_mbps`, `adapter_max_mbps`, `limiting_hub_id`), 7.2 `network`, and the "User decisions" block at the top
- `.planning/ROADMAP.md` Phase 6 goal and success criteria; `.planning/REQUIREMENTS.md` NET-01, NET-02
- `.planning/phases/03-model-refactor-and-devices6-skeleton/03-10-SUMMARY.md` file-touch map (Phase 6 row and merge hot spots)
- `AGENTS.md` "Adding a Devices6 section or verdict family", code conventions (sysfs reads via `reader`, no panics, MSRV), release gate commands

### Code seams
- `src/verdict.rs` (`Family::Network`, `PRODUCERS`), `src/summary/context.rs`, `src/summary/usb.rs`, `src/sysfs/manager.rs`, `src/dbus/v6.rs`, `src/dbus/v6/verdicts.rs`, `src/bin/usbeehived.rs`, `src/output.rs`, `src/watch.rs` (timer), `src/bos.rs` (`DataRateAssessment` culprit/limiting hub)
- `tests/fixture_builder.rs`, `tests/golden.rs`; `tests/dbus_interface.rs` stays unedited
</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `Sysfs` reader helpers (`read_attr`, `read_int`, `resolve_link`) for all `/sys/class/net` reads.
- `Topology` and `BuildContext` for cross-device facts; `DataRateAssessment` for the hub culprit.
- Verdict envelope and `PRODUCERS` table; Phase 3 token-fn rule (`None` for absent, `unknown` for unmapped).

### Established Patterns
- One new section file, one registry line, one `FEATURES` name; golden diffs in the same commit as the cause.
- Devices5 is frozen: no key added to it.

### Integration Points
- `build_summaries` in `sysfs/manager.rs` (shared hot spot: keep the edit a few lines, logic in `sysfs/net.rs`).
- `DAEMON_SUBSYSTEMS`, `WatchConfig` timer.

### Dev box note
No USB-backed interface here (`enp38s0` is PCIe igb, `wlo1` is PCIe iwlwifi): a read-only run must show no `network` section anywhere, which doubles as the negative sanity check.
</code_context>

<specifics>
## Specific Ideas

No specific requirements beyond the roadmap examples (2.5 GbE on 480 Mbps).
</specifics>

<deferred>
## Deferred Ideas

- Wi-Fi USB dongles and PCIe NIC verdicts: out of scope by roadmap.
- Per-interface throughput measurement (rx/tx byte rates): not requested.
- Reading ethtool via `ioctl` as a fallback: rejected (needs a socket and sometimes capabilities).
</deferred>

---

*Phase: 6-Network adapters*
*Context gathered: 2026-12-07*
