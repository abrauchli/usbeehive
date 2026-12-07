# Phase 1: Golden harness and decode fixes - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** `--auto` (decisions below are inferred from planning artifacts and marked `[inferred]`)

<domain>
## Phase Boundary

Pin 0.12.1 CLI text and JSON output in byte-for-byte golden tests, then fix the verified decode bugs
(FIX-01..10) so each correction lands as a reviewed golden diff. Also: MSRV-aware resolver (HARN-03)
and a sysfs capture command (HARN-04). FIX-11 (hub-blind advice) is Phase 3. No new verdict families,
no D-Bus Devices6 work (Phase 2/3), no version bump, no release.

</domain>

<decisions>
## Implementation Decisions

### Golden harness (HARN-01, HARN-02)
- **D-01:** Goldens live in `tests/golden/<scenario>.{txt,json}`, rendered from `tests/fixture_builder.rs` trees through the same renderers the CLI uses (text and JSON), compared byte for byte. [inferred]
- **D-02:** Regenerate via env var `USBEEHIVE_UPDATE_GOLDEN=1`: rewrites files, then the test fails on purpose with a "goldens regenerated, review the diff" message. [inferred; spec B16]
- **D-03:** Normalization: version string replaced by a placeholder, tempdir fixture root replaced by `<ROOT>`, no color, the vendor DB injected (tests use the static `vendor.rs` table / a pinned mini `usb.ids`, never the host file). Tests pass with or without a host `usb.ids`. [inferred; PITFALLS 14]
- **D-04:** Each golden scenario has a comment naming the real-world case it models. Scenarios cover: charger+cable (passive 5 A), active cable, PD 2.0 cable (`0x00402FB2`), USB device behind hub, DFP host/power-brick partners, DP/TB altmode advertised vs active, hostile strings (control/bidi), zero VID, kernel-active cable with passive VDO, VPD identity.
- **D-05:** Task order is mandatory: the harness plus 0.12.1 goldens are committed first (HARN-02); each FIX then commits its code, tests and golden diff together.

### MSRV and toolchain (HARN-03)
- **D-06:** `resolver = "3"` in `Cargo.toml`, `cargo update` so zbus/zvariant resolve to MSRV-1.85-compatible versions; keep `rust-version = "1.85"`. CI `msrv` job builds `--locked --all-features`. If `cargo +1.85` is not installed locally, install via rustup or record as pending verification. [inferred; STACK.md]

### Capture command (HARN-04)
- **D-07:** New CLI flag `--capture-sysfs <dir>` copies the relevant attribute files (USB devices, typec, usb_power_delivery, thunderbolt, power_supply where present) into a replayable tree and writes the reference JSON next to it; serial numbers stripped. Reads go through `sysfs::reader` helpers; missing paths skipped. Replay: `usbeehive --sysfs-root <capture>`. [inferred; PITFALLS 13]

### Cable VDO decode (FIX-01..04, FIX-07)
- **D-08:** `decode_cable_vdo` takes the PD revision (`Option<PdRevision>` from `usb_power_delivery_revision`) plus cable kind. PD 2.0 or unknown with bits 8..7 set: max VBUS unknown/20 V, no EPR claim, no reserved-bit flags. PD 3.x: encodings 1 and 2 deprecated (20 V), 3 = 50 V.
- **D-09:** Max cable power: delivery voltage capped at 48 V. 240 W only when the EPR-capable bit is set, otherwise 100 W. The cap and EPR rule live in ONE function/const in `pd.rs` so the user can change it (awaiting user confirmation). [inferred, deviates from upstream; FIX-02]
- **D-10:** VBUS-through-cable read only for active cables; reserved-bits mask follows cable type (bit 3 = SOP'' controller on active; contradiction on passive PD 3.x only).
- **D-11:** Reserved speed (5-7) and current (3) become `Reserved` enum variants plus a decode warning; decoder signature changes once for FIX-01/03/04 together.
- **D-12:** Classification: never downgrade a kernel-active cable; passive VDO with bit 3 set counts as active evidence; decode the cable VDO only when ID header product type says cable; add a VPD VDO decoder (struct, decoded but only minimally surfaced).

### Partner and device facts (FIX-05, FIX-06, FIX-08)
- **D-13:** DFP type 2 = Host, 3 = Power Brick; fix the `pd.rs` test. USB4 labels per spec. `product_id` = Product VDO bits 31:16; fixture where it differs from bcdDevice.
- **D-14:** `transport.dp_altmode` / `transport.tb` true only for an active altmode; advertised facts under new keys (`transport.dp_advertised`, `transport.tb_advertised`). [inferred names]

### Output (FIX-09, FIX-10)
- **D-15:** Text output escapes C0/C1 controls and bidi overrides in device-supplied strings (`\u{..}` style); one helper in `output.rs`; JSON unchanged.
- **D-16:** Zero VID: hedged note ("vendor ID is zero; the e-marker may be unprogrammed"), never "counterfeit".

### Claude's Discretion
Exact golden file naming, helper module layout, flag wording of capture help text, escape syntax details.

</decisions>

<canonical_refs>
## Canonical References

- `.planning/specs/WHATCABLE-SYNC.md` - section A (bug fixes) and B16 (goldens); source of every FIX
- `.planning/research/PITFALLS.md` - Pitfalls 1 (PD 2.0 layout), 13 (self-confirming tests), 14 (golden flakiness)
- `.planning/research/STACK.md` - resolver 3 / MSRV 1.85 resolution
- `.planning/REQUIREMENTS.md`, `.planning/ROADMAP.md` (Phase 1 success criteria)
- `AGENTS.md` - conventions and pre-release gate commands
- Upstream: `git -C ~/projects/oss/whatcable show origin/main:Sources/WhatCableCore/PD/USBPDVDO.swift`, `Cable/CableClassification.swift`, `Output/TerminalFieldEncoder.swift`

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `tests/fixture_builder.rs`: programmatic sysfs trees; `DeviceManager::with_sysfs(Sysfs::with_root(..))`
- `src/output.rs`: text and JSON rendering; `src/pd.rs` decoders; `src/cable.rs` classification

### Established Patterns
- sysfs reads only via `crate::sysfs::reader`; missing paths -> None; serde for JSON.

### Integration Points
- `src/sysfs/typec.rs:32` product_id; `cable.rs:101-108` classification; `summary.rs:964-976` transport; `output.rs:78,321`.
- Devices5 D-Bus wire values change (240 W, DFP Host, active-only transport): note in CHANGELOG Unreleased; `tests/dbus_interface.rs` assertions updated only where values truly change.

</code_context>

<specifics>
Hardware captures `yogi-charging*.json` are untracked reference data; do not commit.
</specifics>

<deferred>
## Deferred Ideas

- FIX-11 hub-blind advice (Phase 3). Trust grading and warnings surfaced as flags (Phase 5). Hardware UAT of Type-C/PD fixes: pending human UAT.

</deferred>

---

*Phase: 1-Golden harness and decode fixes*
*Context gathered: 2026-12-07*
