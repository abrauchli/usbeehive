---
phase: 01-golden-harness-and-decode-fixes
verified: 2026-12-07T21:00:00Z
status: human_needed
score: 5/5 must-haves verified
covered_files:
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-01-PLAN.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-01-SUMMARY.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-02-PLAN.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-02-SUMMARY.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-03-PLAN.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-03-SUMMARY.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-04-PLAN.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-04-SUMMARY.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-05-PLAN.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-05-SUMMARY.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-06-PLAN.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-06-SUMMARY.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-07-PLAN.md"
  - ".planning/phases/01-golden-harness-and-decode-fixes/01-07-SUMMARY.md"
  - "src/cable.rs"
  - "src/output.rs"
  - "src/pd.rs"
  - "src/summary.rs"
  - "src/sysfs/capture.rs"
  - "src/sysfs/typec.rs"
  - "src/typec.rs"
  - "tests/golden.rs"
covered_digest: "v4:sha256:62a618a1786147e07653969180354c6adca0cc76afa27df829d7950e65c7ede7"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "Run `usbeehive --capture-sysfs <dir>` on a machine with a UCSI/Type-C port and a PD partner or e-marked cable, then `usbeehive --sysfs-root <dir>` and compare with `<dir>/usbeehive-reference.json`."
    expected: "The capture holds Type-C port, partner, cable, identity and altmode entries with serials stripped, and the replay JSON is byte-identical to the reference. (Verified here only on a USB-only host: 1045 files, 9 identifiers stripped, replay identical.)"
    why_human: "This host has no Type-C/PD hardware, so the Type-C whitelist branches of the capture walker only run against synthetic fixtures."
  - test: "On real hardware, plug a partner that enters DisplayPort alt mode (or a Thunderbolt dock) and run `usbeehive --json`."
    expected: "`transport.dp_altmode` / `transport.tb` appear only for an entered mode; `transport.dp_advertised` / `transport.tb_advertised` appear for offered-but-unentered modes; the partner altmodes are non-empty."
    why_human: "FIX-08 moves altmode reading to `<port>-partner/<port>-partner.<n>/` per the kernel docs. Only fixtures write that layout; a real kernel is needed to confirm the on-disk shape and `svid`/`active` formatting."
  - test: "Plug a known PD partner (a charger or laptop with a known USB PID) and compare `VID:PID` in the text output and `productId` in JSON against `lsusb` or the vendor's PID."
    expected: "The Type-C partner PID matches the Product VDO bits 31:16, not bcdDevice."
    why_human: "FIX-06 is pinned by fixtures and the kernel macro `PD_PRODUCT_PID`; a real identity VDO confirms it end to end."
  - test: "Plug real e-marked cables (a passive 5 A/EPR cable, a USB4 or Thunderbolt active cable, a PD 2.0 cable, and a VPD dongle) and read the cable lines."
    expected: "EPR cable shows 240 W, 5 A without the EPR bit shows 100 W; active USB4 cables show the Thunderbolt-class label and no reserved-bit flag; a PD 2.0 cable shows no 50 V or EPR claim; a VPD is not shown as a cable; a kernel-active cable is never shown passive."
    why_human: "Spec-accuracy on real e-markers (including firmware quirks such as UCSI filling only the major PD revision) cannot be established from synthetic VDOs."
---

# Phase 1: Golden harness and decode fixes Verification Report

**Phase Goal:** Golden tests pin every CLI text and JSON rendering, and cable, partner and device facts match the USB-PD spec and the kernel. Each correction shows up as a reviewed golden diff.
**Verified:** 2026-12-07
**Status:** human_needed (all automated checks pass; the only open items need real Type-C/PD hardware)
**Re-verification:** No, initial verification

## Goal Achievement

### Observable Truths (ROADMAP Success Criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Goldens compare byte for byte; independent of host `usb.ids`; regen env var rewrites and fails; 0.12.1 goldens committed before the first fix | VERIFIED | `cargo test --test golden`: 19 passed. With `USBEEHIVE_USB_IDS=/nonexistent XDG_DATA_DIRS=/nonexistent` still 19 passed (CLI child runs under `env_clear()`). `USBEEHIVE_UPDATE_GOLDEN=1` rewrote all files and panicked `goldens regenerated`; `git status` showed no diff afterwards. Goldens commits `c122803`, `cf3783e`, `bfae667` (14:04-14:06) precede the first decode fix `a3b6979` (14:27); `git diff f3a265b bfae667 -- src Cargo.toml Cargo.lock` is empty, so the goldens are 0.12.1 output (e.g. baseline `epr_charger_spr_cable.tree.txt` pins the bug: `Cable max power: 250W`). Every fix commit (`a3b6979`, `1e837e6`, `54c4d99`, `7d22a50`, `7d4b03d`, `384b504`, `7cc3ff1`, `5fc5145`, `24b8faa`) carries golden diffs. 16 scenarios, 4 views each, plus raw views for `hostile_strings`. |
| 2 | `cargo +1.85 build --locked --all-features` passes; CI builds all features on MSRV; capture writes fixture plus reference JSON; `--sysfs-root` replays it | VERIFIED (hardware part deferred) | `cargo +1.85 build --locked --all-features` finished OK, lock unchanged; `Cargo.toml` has `resolver = "3"`; `ci.yml` adds "Build with MSRV (all features)" and an all-features rustdoc step. Ran `--capture-sysfs` on this host: 1045 files, 85 links, 9 identifiers stripped, every `"serial"` in the reference empty; replaying with `--sysfs-root` equals `usbeehive-reference.json` byte for byte. `tests/capture.rs` passes. Real Type-C capture needs hardware (see human items). |
| 3 | PD 3.x 50 V cable 240 W with EPR bit, 100 W without; max-VBUS 1 and 2 read 20 V deprecated; PD 2.0 `0x00402FB2` no 50 V/EPR claim and no reserved flag; VBUS-through only on active; bit 3 on active raises no flag; reserved speed/current show as reserved with a warning | VERIFIED | `src/pd.rs` `cable_max_watts` (48 V cap, EPR gate), `decode_cable_vdo` (layout by revision, `enc==1\|2` deprecated 20 V, `vbus_through_cable: !pd3_passive && bit(4)`, `reserved_bits_set` only PD 3.x passive bits 8..7). Unit tests `epr_cable_50v_5a_marks_240w`, `cable_50v_5a_without_epr_bit_marks_100w`, `deprecated_max_vbus_encodings_read_20v`, `pd20_vector_with_revision`/`_without_revision`, `active_bits_3_and_4_are_fields_not_flags`, `reserved_*` all pass in the 267-test lib run. Goldens: `epr_charger_epr_cable` 240W, `epr_charger_spr_cable` 100W, `pd20_cable*` 60W with no EPR line, `reserved_values_cable` shows `Reserved` plus yellow `Cable e-marker warning: reserved speed value 5, reserved current value 3`. |
| 4 | DFP type 2 = Host, 3 = Power Brick with a `pd.rs` test; `product_id` = bits 31:16; kernel-active never passive; VPD not decoded as a cable; USB4 labels | VERIFIED | `dfp_from_bits` 2=Host, 3=PowerBrick; test `id_header_dfp_field` asserts it. `src/sysfs/typec.rs` `id.product_id = (v >> 16) as u16`; `tests/typec_pd_scenarios.rs` fixture `0x12A8_0001` asserts `0x12A8`; golden `dfp_host_partner` shows `product_id` 4776 and `Apple — USB Host`. `CableInfo::from_typec_cable` keeps kernel-active (`CableClassification::Kernel`), promotes on PD 3.x bit 3, decodes VPD via `decode_vpd_vdo` and returns nothing for non-cable headers; goldens `kernel_active_passive_vdo` and `passive_vdo_bit3` read `Cable type: active`, `vpd_identity` reads "VCONN-powered device on the cable path (not a cable)" with no speed/current/power. `cable_speed_label`: "USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)" and "USB4 Gen 4 (80 Gbps, Thunderbolt 5 class)". |
| 5 | `transport.dp_altmode`/`transport.tb` only for active altmode with the advertised fact on its own key; text escapes controls and bidi, JSON unchanged; zero VID hedged | VERIFIED | `src/summary.rs` tri-state per SVID (active key, else `*_advertised`). Golden `altmode_dp_active_tb_advertised`: JSON has `transport.dp_altmode` and `transport.tb_advertised`; text "DisplayPort altmode" and "Thunderbolt 3 altmode advertised (not entered)". `src/output.rs` `term()` escapes `0x00..=0x1F`, `0x7F..=0x9F`, `U+061C`, `U+200E-200F`, `U+202A-202E`, `U+2066-2069` as `\u{HEX}` on every device-string sink, including raw attribute keys and values; `hostile_strings` text goldens show `\u{1B}`, `\u{202E}` etc.; `git diff bfae667 HEAD -- tests/golden/hostile_strings.json` is empty (JSON unchanged). Zero VID label reads "Cable note: vendor ID is zero; the e-marker may be unprogrammed", normal style, and `grep counterfeit` finds only a negative assertion. |

**Score:** 5/5 truths verified (0 behavior-unverified)

### Requirements Coverage

| Requirement | Status | Evidence |
|-------------|--------|----------|
| HARN-01 | SATISFIED | `tests/golden.rs` renders `fixture_builder` trees to text, `--list`, `--json` and in-process model JSON; normalizes root and version; pins `USBEEHIVE_USB_IDS` to `tests/golden/usb.ids` under `env_clear()`; update mode rewrites then panics (observed). Note: nothing in `src/` reads `USBEEHIVE_USB_IDS` yet (LINK-07 is Phase 5), so host independence holds because the CLI uses a static vendor table and a udev lookup that misses on fixture paths; the pin is forward-looking. |
| HARN-02 | SATISFIED | Golden commits `c122803`, `cf3783e`, `bfae667` precede `a3b6979`; no `src/` change between plan commit `f3a265b` and `bfae667`. |
| HARN-03 | SATISFIED | `resolver = "3"`, `cargo +1.85 build --locked --all-features` OK, CI step added (`543a770`, `cffe747`). |
| HARN-04 | SATISFIED (hardware UAT open) | `src/sysfs/capture.rs` (909 lines) plus `--capture-sysfs` in `src/main.rs`; ran it here, replay identical, serials empty. |
| FIX-01 | SATISFIED | Revision-aware layout (`cable_vdo_layout`), deprecated encodings 1 and 2 as 20 V, unknown revision plus bits 8..7 set gives `max_vbus_volts: None` (test `pd20_vector_without_revision`). |
| FIX-02 | SATISFIED | `MAX_PD_DELIVERY_VOLTS = 48`, single rule in `cable_max_watts`; `grep` for 250 W in `src`, README, examples and tests finds nothing; README example asserts 240. The "240 W only with EPR bit" rule is flagged in code as an inferred decision (D-09) deviating from upstream, as REQUIREMENTS.md already states. |
| FIX-03 | SATISFIED | `vbus_through_cable: !pd3_passive && bit(4)`: read for active cables and for the PD 2.0 layout (where bit 4 is defined for passive cables too; the field is not surfaced in the CLI or JSON). Reserved-bits flag is PD 3.x passive bits 8..7 only; bit 3 on passive PD 3.x becomes `layout_contradiction`. |
| FIX-04 | SATISFIED | `CableSpeed::Reserved(u8)` / `CableCurrent::Reserved(u8)`, `CableDecodeWarning`, `cable.decode_warning` property rendered as a yellow sentence; `decode_cable_vdo` signature changed once to `(vdo, kind, rev)`. |
| FIX-05 | SATISFIED | See SC4; the old `pd.rs:308` test is replaced by `id_header_dfp_field`. |
| FIX-06 | SATISFIED | See SC4. Follow-up `24b8faa` also carries the partner PID into the Type-C summary (it was a hardcoded 0). |
| FIX-07 | SATISFIED | See SC4; unit tests in `src/cable.rs` cover active header, kernel-active, PD 3.x bit-3 promotion, PD 2.0 bit 3 staying passive, VPD and non-cable headers. |
| FIX-08 | SATISFIED (hardware UAT open) | See SC5; partner altmodes read from the partner's child directories, sorted by numeric index (tests `partner_altmodes_read_from_partner_children`, `partner_altmodes_sorted_by_numeric_index`). |
| FIX-09 | SATISFIED | See SC5. |
| FIX-10 | SATISFIED | See SC5. |
| FIX-11 | OUT OF SCOPE | Mapped to Phase 3 (unchecked in REQUIREMENTS.md, absent from Phase 1's requirement list). |

No orphaned requirements: every Phase 1 ID in REQUIREMENTS.md (HARN-01..04, FIX-01..10) is claimed by a plan (01-01..01-07).

### Phase Hygiene Checks

| Check | Result |
|-------|--------|
| SUMMARY.md for plans 01-01..01-07 | All 7 exist |
| `tests/dbus_interface.rs` unchanged since `c565741` | Yes (`git diff c565741 HEAD -- tests/dbus_interface.rs` empty); `cargo test --features dbus --test dbus_interface`: 15 passed |
| Version | `Cargo.toml` still `0.12.1`; CHANGELOG has only `[Unreleased]` |
| Phase 2 untouched by Phase 1 commits | No `(01-xx)` commit touches `.planning/specs/` or `.planning/phases/02*`. Two Phase 1 commits (`24b8faa`, `2fae596`) edit only doc comments in `src/dbus.rs` (Devices5 key docs), within plan 01-07's scope; no wire signature or code change |
| Full suite | `cargo test`: lib 267, golden 19, capture 12 and the other binaries all pass; `cargo fmt --check` clean; `cargo clippy --all-features --all-targets -D warnings` clean; `RUSTDOCFLAGS=-D warnings cargo doc --all-features` OK |
| Debt markers (TBD/FIXME/XXX) | Not present in phase-modified source; none flagged |
| Working tree | Clean apart from untracked files unrelated to this phase (`.planning/quick/...`, `.planning/state.json`, two `yogi-*.json`) |

### Anti-Patterns Found

None blocking. Informational only: the text goldens show a stray `⟨/⟩` reset after bullet labels for flag properties (for example `DisplayPort altmode⟨/⟩`). It is pre-existing 0.12.1 formatting (`{RESET}` after an uncolored label), harmless, and now pinned.

### Human Verification Required

See the `human_verification` frontmatter list: four hardware checks (real-machine capture with Type-C data, real altmode sysfs layout, real partner PID, real e-marked cables). These need Type-C/PD hardware; none is a code defect observed here.

### Gaps Summary

No gaps. All 5 roadmap success criteria and all 14 Phase 1 requirements (HARN-01..04, FIX-01..10) are backed by code, goldens and passing tests. Status is `human_needed` solely because hardware UAT cannot be run in this environment.

---

_Verified: 2026-12-07_
_Verifier: Claude (gsd-verifier)_
