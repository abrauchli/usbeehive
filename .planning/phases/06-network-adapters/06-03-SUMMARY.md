---
phase: 06-network-adapters
plan: 03
subsystem: net, sysfs, verdicts, dbus, docs
tags: [rust, ethtool, genetlink, rustix, usb-ethernet, verdict, docs, release-gate]

requires:
  - phase: 06-network-adapters
    provides: "06-01: NetAdapter with adapter_max_mbps / advertised_max_mbps, Sysfs::usb_net_adapters, network producer (usb_link_limits); 06-02: Devices6 network section, FEATURES with network names, daemon 5 s refresh"
provides:
  - "`ethtool` Cargo feature (off by default, `dep:rustix` + `sysfs`)"
  - "net::ethtool pure genetlink codec (always built)"
  - "sysfs/ethtool.rs rustix socket shell (cfg ethtool)"
  - "Sysfs::is_live"
  - "below_adapter_maximum in the network producer"
  - "`ethtool` capability name in FEATURES (ethtool builds only)"
  - "README, CHANGELOG [Unreleased] and AGENTS.md entries for phase 6"
affects: [phase 7 drm feature next to Cargo features and reader.rs, phases 4/5/7/8 merges of verdict.rs, v6.rs FEATURES, README, CHANGELOG, AGENTS.md]

actuals:
  tokens: 11740
  tasks: 3
  commits: 3
plan_head_before: 291948c524f033ca9b2f7c6f7841e3e42a30d2c9
plan_head_after: 587500f6fb7573ca89e1f7f5622a977863911304

tech-stack:
  added: ["rustix (optional, features std + net; already locked at 1.1.4)"]
  patterns:
    - "Pure byte codec always built and tested on captured hex; a thin cfg-gated syscall shell"
    - "Host-only queries gated on Sysfs::is_live, so fixture and capture roots never reach the host"
    - "cfg-gated array element in a const list, with cfg!-aware exact-equality tests"

key-files:
  created:
    - src/net/ethtool.rs
    - src/sysfs/ethtool.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - src/net.rs
    - src/sysfs/mod.rs
    - src/sysfs/reader.rs
    - src/sysfs/net.rs
    - tests/net_adapters.rs
    - src/verdict.rs
    - src/dbus/v6.rs
    - tests/dbus_v6_interface.rs
    - README.md
    - CHANGELOG.md
    - AGENTS.md

key-decisions:
  - "Codec at src/net/ethtool.rs, pub and always built (inferred, from the plan)"
  - "Receive timeout 200 ms, at most 4 datagrams per request (inferred, from the plan)"
  - "`ethtool` sits right after `verdicts` in FEATURES (inferred, from the plan)"
  - "ci.yml unchanged (inferred, from the plan)"
  - "below_adapter_maximum gates on the advertised maximum; the adapter_max_mbps fact stays the supported maximum (D-19, inferred)"
  - "Added pub fn net::ethtool::is_answer so an error reply ends the receive loop at once instead of waiting out the timeout (inferred)"
  - "parse_link_modes returns None when neither VALUE nor MASK has a speed bit (speedless = None overall) (inferred)"
  - "Summary text names the advertised maximum; when it is below the supported one the wording is 'below the X the adapter advertises' instead of 'the adapter's X maximum' (inferred)"
  - "One netlink socket per adapter per refresh, fixed seqs 1 and 2 (inferred)"

patterns-established:
  - "Host-only probes check Sysfs::is_live(); with_root / try_with_root are never live, even for /sys"

requirements-completed: [NET-02, NET-01]

coverage:
  - id: D1
    description: "Pure codec: byte-exact LINKMODES request vs the kernel echo, family request layout, live enp38s0 reply gives 1000/1000, error/prefix/garbage/wrong-seq/empty give None, synthesized 2.5G/5G/speedless/SIZE/advertised-below-supported bitsets, NLA_F_NESTED masking, link-mode table"
    requirement: NET-02
    verification:
      - kind: unit
        ref: "src/net/ethtool.rs tests (8)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Socket shell returns None within 1 s for lo (EOPNOTSUPP), an unused 15-byte name (ENODEV) and invalid names"
    requirement: NET-02
    verification:
      - kind: unit
        ref: "src/sysfs/ethtool.rs tests (3, --features ethtool)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Only Sysfs::linux() is live; a fixture adapter named after a real host NIC keeps both maxima None; goldens identical under --features ethtool"
    requirement: NET-02
    verification:
      - kind: unit
        ref: "sysfs::reader::tests::only_the_linux_handle_is_live"
        status: pass
      - kind: integration
        ref: "tests/net_adapters.rs fixture_roots_never_probe_the_host; cargo test --features ethtool --test golden (29)"
        status: pass
    human_judgment: false
  - id: D4
    description: "below_adapter_maximum fires below the advertised max, not at a capped advertised max, not without carrier/speed/advertised; USB limit wins with adapter_max_mbps as third fact"
    requirement: NET-02
    verification:
      - kind: unit
        ref: "src/verdict.rs network_below_adapter_maximum*, network_usb_limit_wins_over_adapter_maximum"
        status: pass
    human_judgment: false
  - id: D5
    description: "Features lists ethtool after verdicts only in ethtool builds"
    requirement: NET-02
    verification:
      - kind: unit
        ref: "dbus::v6 features_list_the_populated_sections_and_families (dbus and all-features)"
        status: pass
      - kind: integration
        ref: "tests/dbus_v6_interface.rs features_lists_exactly_the_populated_sections_and_families (all-features)"
        status: pass
    human_judgment: false
  - id: D6
    description: "A real 2.5 GbE adapter on a 5 Gbps port linked at 1 Gbps shows below_adapter_maximum as an unprivileged user"
    requirement: NET-02
    verification: []
    human_judgment: true
    rationale: "Needs a 2.5 GbE USB adapter and a gigabit link partner; the dev box has only a link-down RTL8153"

duration: 8min
completed: 2026-12-08
status: complete
---

# Phase 6 Plan 03: ethtool link modes, below_adapter_maximum and the phase docs Summary

**An optional `ethtool` feature reads each USB Ethernet adapter's supported and advertised link modes over one unprivileged generic-netlink round trip (rustix, no unsafe code), fills `adapter_max_mbps`, and raises a hedged `below_adapter_maximum` when the Ethernet side holds the link below the advertised maximum. The probe runs only on the live `/sys`, so every golden is identical with the feature. README, CHANGELOG and AGENTS.md document the phase, and the full release gate is green.**

## Performance

- **Duration:** about 8 min
- **Started:** 2026-12-08T00:58:26Z
- **Completed:** 2026-12-08T01:06Z
- **Tasks:** 3 of 3
- **Files:** 2 created, 13 modified

## Codec API (`usbeehive::net::ethtool`, always built)

- `pub struct LinkModes { pub supported_max_mbps: Option<u32>, pub advertised_max_mbps: Option<u32> }`
- `pub fn encode_family_request(seq: u32) -> Vec<u8>`: `CTRL_CMD_GETFAMILY` "ethtool", `NLM_F_REQUEST` only
- `pub fn encode_linkmodes_request(family: u16, seq: u32, ifname: &str) -> Option<Vec<u8>>`: `None` for an empty name, more than 15 bytes or a NUL; HEADER nested with DEV_NAME and FLAGS = COMPACT_BITSETS
- `pub fn is_answer(reply: &[u8], seq: u32) -> bool`: the datagram holds a well-formed message with that seq (reply or error); added so an error reply ends the receive loop
- `pub fn parse_family_id(reply: &[u8], seq: u32) -> Option<u16>`
- `pub fn parse_link_modes(reply: &[u8], family: u16, seq: u32) -> Option<LinkModes>`: `None` when neither maximum is known
- `pub fn link_mode_mbps(bit: u32) -> Option<u32>`: one `match` over bits 0..=124
- The netlink, genetlink and ethtool constants, each `pub` with its uapi header named

The socket shell `sysfs/ethtool.rs` exposes `pub(crate) fn link_modes(ifname) -> Option<LinkModes>`. It uses `socket_with(NETLINK, RAW, CLOEXEC, netlink::GENERIC)`, `bind(SocketAddrNetlink::new(0, 0))` and `set_socket_timeout(Recv, 200 ms)`, reads at most 4 datagrams per request into an 8 KiB buffer, and maps every error to `None`. `Sysfs::usb_net_adapters` calls it only under `cfg(feature = "ethtool")` and `self.is_live()`.

## Lock diff

`git diff --numstat b2e6148 -- Cargo.lock` gives `1	0	Cargo.lock`: the single line `"rustix",` in the `usbeehive` package's dependency list, and no new package. `cargo +1.85 build --locked --all-features` passes.

## Final `FEATURES`

- Without `ethtool`: `identity`, `link`, `topology`, `power`, `typec`, `cable`, `trust`, `network`, `kernel`, `verdicts`, `verdict:charging`, `verdict:data_rate`, `verdict:network`, `verdict:hub_power`
- With `ethtool` (or `--all-features`): the same, with `ethtool` right after `verdicts`

## Verdict text

- `below_adapter_maximum` (notice, culprit unknown):
  - facts: `net_speed_mbps`, then `adapter_max_mbps` (the supported maximum, when known)
  - summary, normally: "Ethernet linked at 1 Gbps, below the adapter's 2.5 Gbps maximum"
  - summary when the advertised maximum is below the supported one: "Ethernet linked at 100 Mbps, below the 1 Gbps the adapter advertises"
  - detail: "The cable, the switch or router port, or the link partner can each hold an Ethernet link below the adapter's maximum"
- `usb_link_limits` is unchanged and wins over `below_adapter_maximum`.

## Task Commits

1. **Task 1: ethtool LINKMODES probe end to end** - `b0093db` (feat)
2. **Task 2: below_adapter_maximum and the ethtool Features name** - `8bf170e` (feat)
3. **Task 3: README, CHANGELOG and AGENTS.md, then the gate** - `587500f` (docs)

## Gate (read raw through `rtk bypass`; no `warning:` or `error:` line in any)

| Command | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo clippy --all-targets --all-features -- -D warnings` | clean |
| `cargo test` | 492 passed, 0 failed |
| `cargo test --no-default-features` | 280 passed, 0 failed |
| `cargo test --no-default-features --features dbus` | 555 passed, 0 failed |
| `cargo test --features ethtool` | 496 passed, 0 failed |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` | clean |
| `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` | clean |
| `cargo +1.85 build --locked --all-features` | ok |
| `cargo build --no-default-features --features cli,sysfs` | ok |
| `cargo build --no-default-features --features cli,sysfs,ethtool` | ok |
| `scripts/dbus-smoke.sh` | `dbus-smoke: OK (Devices5 + Devices6 served, Generation 1)` |

Targeted runs after each task:
- Task 1: `--lib net::ethtool` 8 passed, `--features ethtool --lib sysfs::` 93 passed, `--features ethtool --test net_adapters` 16 passed, both `cli,sysfs` builds and the MSRV locked build
- Task 2: `--lib verdict::` 27 passed, `--features ethtool --test golden` 29 passed with no golden changed, `dbus::v6` 53 passed under `dbus` and under `--all-features`, `--all-features --test dbus_v6_interface` 27 passed

## Dev-box sanity run

The plan expected no `network` object, because it assumed the box had only PCIe and Wi-Fi NICs. The box now also has the USB RTL8153 that 06-01 found (`r8152`, on `5-2.1.1:1.0` behind a dock, no cable, name `enx<MAC>`). As uid 1000, with no capabilities, `usbeehive --json` built with `--features ethtool` printed this for it:

```
"network": { "adapterMaxMbps": 1000, "carrier": false, "ifname": "enx…", "operstate": "down", "rxErrors": 0, "txErrors": 0 }
```

`--list` added `Adapter maximum (Mbps): 1000`. The whole run took 0.04 s. So the unprivileged probe works end to end on real hardware. It raised no verdict, because the carrier is down. PCIe `enp38s0`, `wlo1`, the docker bridges and the veths show nothing. A `--sysfs-root tests/fixture-root` run with the same binary is unaffected.

## Decisions Made

Every decision below is inferred and can be reversed until 0.13.0 ships:
- the five in the plan objective: codec location, timeout and datagram bound, the `FEATURES` position, `ci.yml` unchanged, D-19 gating on the advertised maximum
- `is_answer`: a sixth public codec fn. Without it, an `EOPNOTSUPP` or `ENODEV` reply would leave the shell reading until the timeout, about 600 ms per probe. With it, the reply ends the probe at once.
- `parse_link_modes` returns `None` when neither bitset half has a speed bit, which is the "speedless input" truth
- summary wording when advertising is capped below the supported maximum: "below the X the adapter advertises", so the text never contradicts the `adapter_max_mbps` fact
- one socket per adapter per refresh, with fixed seqs 1 and 2

## Deviations from Plan

**1. [Rule 2 - Missing functionality] `is_answer` added to the codec**
- **Found during:** Task 1
- **Issue:** The shell had no way to tell an error reply from a reply to another request. It would keep reading after an error reply until the 200 ms timeout ran out, up to 4 times, so a probe could take 600 ms or more and come close to the one-second bound.
- **Fix:** `pub fn is_answer(reply, seq)`. The receive loop stops on the first datagram that answers its seq. Unit-tested in `live_reply_gives_gigabit`, `bad_replies_give_none` and `family_reply_parses_with_nested_flags`.
- **Files modified:** src/net/ethtool.rs, src/sysfs/ethtool.rs
- **Commit:** b0093db

**2. [Plan expectation] The dev-box sanity run shows a `network` object**
- The plan expected none. A USB RTL8153 is plugged in, as 06-01 recorded. The output is recorded above. Nothing was changed.

**Total deviations:** 1 auto-fixed (Rule 2), 1 differing expectation. **Impact:** none on scope.

## Guards

- `tests/dbus_interface.rs` is unchanged since `b2e6148`
- no 06-03 commit touches `tests/golden`
- `default = ["cli", "sysfs", "watch"]` is unchanged, and `version = "0.12.1"` stays
- no `allow(unsafe_code)` appears in either ethtool file

## Pending human UAT

1. Plug a 2.5 GbE USB adapter into a USB 2 port with a gigabit-or-faster link partner. `usb_link_limits` should appear in the CLI (`--list`, `--json`) and in Devices6 `verdicts.network`.
2. Put the same adapter on a 5 Gbps port, linked at 1 Gbps (a gigabit switch). Run as an unprivileged user with `--features ethtool`. `below_adapter_maximum` should appear, with `adapter_max_mbps` 2500 and text naming cable, switch or router port and link partner. Cap advertising with `ethtool -s <if> advertise …` to 1 Gbps: no verdict should appear (D-19).
3. Assumption A4: the netdev binds to a USB interface on `r8152` (holds on the dev box), `ax88179_178a` and `cdc_ncm`.
4. With `usbeehived` running, pull and replug the cable. `network.carrier` and a Devices6 `DevicesChanged` `changed` should follow within about 5 s.

## Known Stubs

None.

## Threat Flags

None beyond the plan's threat model:
- T-06-09: prefix, garbage, error and wrong-seq tests
- T-06-10: 200 ms `SO_RCVTIMEO`, 4 datagrams, one-second test bound
- T-06-11: seq and family checks
- T-06-12: only GET messages are encoded, pinned byte-exact
- T-06-13: `is_live` and the `--features ethtool` golden run
- T-06-14: no local unsafe allow
- T-06-SC: one-line lock diff

## Requirement status

NET-02 is marked complete. Its criteria are met: the optional `ethtool` feature adds `below_adapter_maximum` without root and is skipped under `--sysfs-root`, `cli,sysfs` builds with and without it, and staleness is handled by the 06-02 timer and documented for CLI `--watch`. NET-01 was already complete (06-02). Real-hardware checks remain human UAT.

## Next Phase Readiness

Phase 6 is fully executed. Phase 7's `drm` feature can add its own live-root check next to `Sysfs::is_live` and its feature line next to `ethtool` in `Cargo.toml`.

## Self-Check: PASSED

Files `src/net/ethtool.rs` and `src/sysfs/ethtool.rs` are present. Commits `b0093db`, `8bf170e` and `587500f` are ancestors of HEAD.
