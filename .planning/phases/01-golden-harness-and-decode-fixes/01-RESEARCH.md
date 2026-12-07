# Phase 1: Golden harness and decode fixes - Research

**Researched:** 2026-12-07
**Domain:** Rust CLI golden testing, USB-PD Cable/ID-Header/Product/VPD VDO decoding, Linux Type-C sysfs ABI, terminal output hardening
**Confidence:** HIGH (every anchor below was read in `src/` this session. The MSRV fix was probed on the real toolchain. Bit layouts are cross-checked between the kernel `pd_vdo.h` and upstream WhatCable `origin/main`.)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Golden harness (HARN-01, HARN-02)
- **D-01:** Goldens live in `tests/golden/<scenario>.{txt,json}`, rendered from `tests/fixture_builder.rs` trees through the same renderers the CLI uses (text and JSON), compared byte for byte. [inferred]
- **D-02:** Regenerate via env var `USBEEHIVE_UPDATE_GOLDEN=1`: rewrites files, then the test fails on purpose with a "goldens regenerated, review the diff" message. [inferred; spec B16]
- **D-03:** Normalization: version string replaced by a placeholder, tempdir fixture root replaced by `<ROOT>`, no color, the vendor DB injected (tests use the static `vendor.rs` table / a pinned mini `usb.ids`, never the host file). Tests pass with or without a host `usb.ids`. [inferred; PITFALLS 14]
- **D-04:** Each golden scenario has a comment naming the real-world case it models. Scenarios cover: charger+cable (passive 5 A), active cable, PD 2.0 cable (`0x00402FB2`), USB device behind hub, DFP host/power-brick partners, DP/TB altmode advertised vs active, hostile strings (control/bidi), zero VID, kernel-active cable with passive VDO, VPD identity.
- **D-05:** Task order is mandatory: the harness plus 0.12.1 goldens are committed first (HARN-02); each FIX then commits its code, tests and golden diff together.

#### MSRV and toolchain (HARN-03)
- **D-06:** `resolver = "3"` in `Cargo.toml`, `cargo update` so zbus/zvariant resolve to MSRV-1.85-compatible versions; keep `rust-version = "1.85"`. CI `msrv` job builds `--locked --all-features`. If `cargo +1.85` is not installed locally, install via rustup or record as pending verification. [inferred; STACK.md]

#### Capture command (HARN-04)
- **D-07:** New CLI flag `--capture-sysfs <dir>` copies the relevant attribute files (USB devices, typec, usb_power_delivery, thunderbolt, power_supply where present) into a replayable tree and writes the reference JSON next to it; serial numbers stripped. Reads go through `sysfs::reader` helpers; missing paths skipped. Replay: `usbeehive --sysfs-root <capture>`. [inferred; PITFALLS 13]

#### Cable VDO decode (FIX-01..04, FIX-07)
- **D-08:** `decode_cable_vdo` takes the PD revision (`Option<PdRevision>` from `usb_power_delivery_revision`) plus cable kind. PD 2.0 or unknown with bits 8..7 set: max VBUS unknown/20 V, no EPR claim, no reserved-bit flags. PD 3.x: encodings 1 and 2 deprecated (20 V), 3 = 50 V.
- **D-09:** Max cable power: delivery voltage capped at 48 V. 240 W only when the EPR-capable bit is set, otherwise 100 W. The cap and EPR rule live in ONE function/const in `pd.rs` so the user can change it (awaiting user confirmation). [inferred, deviates from upstream; FIX-02]
- **D-10:** VBUS-through-cable read only for active cables; reserved-bits mask follows cable type (bit 3 = SOP'' controller on active; contradiction on passive PD 3.x only).
- **D-11:** Reserved speed (5-7) and current (3) become `Reserved` enum variants plus a decode warning; decoder signature changes once for FIX-01/03/04 together.
- **D-12:** Classification: never downgrade a kernel-active cable; passive VDO with bit 3 set counts as active evidence; decode the cable VDO only when ID header product type says cable; add a VPD VDO decoder (struct, decoded but only minimally surfaced).

#### Partner and device facts (FIX-05, FIX-06, FIX-08)
- **D-13:** DFP type 2 = Host, 3 = Power Brick; fix the `pd.rs` test. USB4 labels per spec. `product_id` = Product VDO bits 31:16; fixture where it differs from bcdDevice.
- **D-14:** `transport.dp_altmode` / `transport.tb` true only for an active altmode; advertised facts under new keys (`transport.dp_advertised`, `transport.tb_advertised`). [inferred names]

#### Output (FIX-09, FIX-10)
- **D-15:** Text output escapes C0/C1 controls and bidi overrides in device-supplied strings (`\u{..}` style); one helper in `output.rs`; JSON unchanged.
- **D-16:** Zero VID: hedged note ("vendor ID is zero; the e-marker may be unprogrammed"), never "counterfeit".

### Claude's Discretion
Exact golden file naming, helper module layout, flag wording of capture help text, escape syntax details.

### Deferred Ideas (OUT OF SCOPE)
- FIX-11 hub-blind advice (Phase 3). Trust grading and warnings surfaced as flags (Phase 5). Hardware UAT of Type-C/PD fixes: pending human UAT.

### Specifics
Hardware captures `yogi-charging*.json` are untracked reference data; do not commit.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| HARN-01 | Golden text+JSON tests over fixture trees, byte for byte; env var regenerates and fails; version/root normalized; vendor DB injected | §Golden harness design: run the binary via `CARGO_BIN_EXE_usbeehive` with `env_clear()`. Normalizer pipeline (root, version, SGR→tags, residual controls→`⟦U+XX⟧`). The host-independence claim is verified by probe |
| HARN-02 | 0.12.1 goldens exist before any fix | §Plan/wave ordering: the harness plan is wave 1 and every FIX plan depends on it. Scenario list maps each D-04 case to the FIX whose diff it shows |
| HARN-03 | `resolver = "3"`; `cargo +1.85 build --locked --all-features` passes; CI MSRV job builds all features | §MSRV. The failure today was reproduced and the fix probed in a scratch copy (zbus 5.13.2 / zvariant 5.9.2 build on 1.85.1). `cargo +1.85` **is installed** |
| HARN-04 | Capture command dumps a replayable sysfs tree plus reference JSON | §Capture design: mirror canonical `/sys/devices` paths, recreate class/bus symlinks, whitelist walker, serial stripping, round-trip test from a fixture source. The dev box has real USB devices for a live round trip |
| FIX-01 | Max-VBUS 1/2 deprecated→20 V, 3=50 V; revision-aware; unknown rev + bits 8..7 → max VBUS unknown | §Decode table; `pd.rs:273-278`; vectors `0x00402FB2`, `0x00082052` decoded bit by bit |
| FIX-02 | 48 V cap, 240 W only with EPR bit 17, else 100 W, everywhere | §One-function power rule; every baked-in 250 site listed with line |
| FIX-03 | VBUS-through only for active; reserved mask by type; PD 3.x only | §Decode table; `pd.rs:242-249,284`; affected tests listed |
| FIX-04 | Reserved speed/current visible + warning; one signature change | §`Reserved(u8)` variants; `Ord` hazard on `CableSpeed` documented |
| FIX-05 | DFP 2=Host, 3=Power Brick; test fixed; USB4 labels | `pd.rs:185-191,307-311,137-138,419-425`; the subtitle DFP fallback makes it user-visible |
| FIX-06 | `product_id` = Product VDO bits 31:16 | `sysfs/typec.rs:32-34`; kernel `PD_PRODUCT_PID`; visible only in the model-snapshot golden |
| FIX-07 | Never downgrade kernel-active; bit-3 contradiction = active evidence; decode cable VDO only for cable ID header; VPD decoder | §Classification rules (Linux port of upstream `CableClassification.resolve`); VPD Table 6.45 layout |
| FIX-08 | Transport flags only for active altmodes; advertised under own key | **Latent bug found:** `read_altmodes` scans the wrong directory, so the flags never fire on real kernels (§Pitfall 1) |
| FIX-09 | Escape C0/C1/bidi in text output; JSON unchanged | Upstream `TerminalFieldEncoder` ranges quoted; every text sink in `output.rs` listed |
| FIX-10 | Zero VID: hedged note, not "likely counterfeit" | `output.rs:78`, yellow at `output.rs:99`; test `output.rs:683-686` |
</phase_requirements>

## Project Constraints (from AGENTS.md / CLAUDE.md)

- Rust 2021, MSRV 1.85; `#![warn(missing_docs)]`, `#![deny(unsafe_code)]` (`src/lib.rs`); new public items need doc comments. [VERIFIED: AGENTS.md "Code conventions"]
- **All sysfs reads go through `crate::sysfs::reader`**: no raw `std::fs` reads of `/sys` outside that module. Missing paths give `None` or empty, never a panic. [VERIFIED: AGENTS.md]
- Identity VDOs stay in **USB-PD spec order** (`id_header, cert_stat, product, product_type_vdo1..3`). `vdos[0]` is the ID Header and `vdos[3]` the Cable/VPD VDO. [VERIFIED: AGENTS.md; `src/sysfs/typec.rs:38-45`]
- Files derived from Swift upstream keep the WhatCable attribution header. The VPD decoder and the classification and escaping ports are derived from upstream. [VERIFIED: AGENTS.md]
- `serde` derive for anything that ends up in `--json`.
- Pre-commit gate (all must pass): `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`, `cargo test --no-default-features --features dbus`, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` (plus `--all-features`). [VERIFIED: AGENTS.md "Pre-release gate"]
- Global rules (user CLAUDE.md): conventional commits, path-scoped `git commit -- <paths>`, never `git add -A`, US spelling, fix bugs found along the way, no human-pace estimates. **Do not commit `yogi-charging*.json`.**
- Phase-2 isolation: another agent writes `.planning/phases/02-*` and `.planning/specs/DBUS-V6-CONSUMER-SPEC.md`. WIRE-02 intends **Devices5 tests frozen**, so Phase 1 should not edit `tests/dbus_interface.rs` (none of its assertions are affected, see §Test impact).

## Summary

The CLI renderer (`src/output.rs`) is a **private module of the binary crate** (`src/main.rs:9`: `mod output;`), so integration tests cannot call it. The golden harness should run the real binary through `env!("CARGO_BIN_EXE_usbeehive")` with `--sysfs-root <fixture>`, exactly as `tests/cli_smoke.rs:45-47` already does. A cheap in-process fourth artifact, `serde_json::to_string_pretty(mgr.devices())`, is the exact payload D-Bus `SnapshotJson` returns (`src/dbus.rs:439-441`). Add it: several fixes (PID, DFP, VPD, classification source) never reach CLI text or JSON, so without it they would not show up as golden diffs. Text output **always** emits ANSI color (no TTY or `NO_COLOR` check exists; a probe piped through `cat -v` shows `^[[1m...`). Normalization must therefore handle color in the harness. Map the 12 formatter SGR constants to readable tags rather than stripping them, because FIX-10 changes a color. 0.12.1 output is already host-independent: vendor names come from the static `vendor.rs`. The only host database, the udev hwdb `product_db`, is **not reachable for fixture roots**: libudev rejected a `/tmp` syspath for a device hwdb knows (`046d:c31c` → "Keyboard K120"). So "passes with no/different `usb.ids`" holds today. The harness should still pin `USBEEHIVE_USB_IDS` and `env_clear()` so the Phase 5 usb.ids reader cannot leak host data later.

The decode fixes are all local to `pd.rs`, `cable.rs`, `sysfs/typec.rs`, `typec.rs`, `summary.rs:885-1019` and `output.rs`. The central change is one new signature, `decode_cable_vdo(vdo, kind, rev: Option<PdRevision>)`, plus a layout decision: PD 2.0 when the cable revision says 2.x, or when the revision is unknown and a passive VDO has bits 8..7 set; PD 3.x otherwise. Today's fixtures write no cable revision and set no bits 8..7, so they keep their current decode, apart from the deliberate 250→100/240 W change. One **latent bug** surfaced: partner altmodes live *under the partner directory* (`/sys/class/typec/port0-partner/port0-partner.0`), but `read_altmodes` scans the *siblings of the port directory*, so `transport.dp_altmode`/`transport.tb` can never fire on a real kernel. FIX-08 must fix the lookup location, not only the `active` check.

HARN-03 is verified end to end. Today `cargo +1.85 build --locked --all-features` fails, listing `zbus@5.15.0 requires rustc 1.87`. With `resolver = "3"` plus `cargo update`, the lock resolves zbus 5.13.2, zvariant 5.9.2, zbus_names 4.3.1 and zvariant_utils 3.3.0. The 1.85.1 all-features build then succeeds, and `cargo test --all-features` on stable stays green. Toolchain `1.85-x86_64-unknown-linux-gnu` (rustc 1.85.1) is installed locally.

**Primary recommendation:** Wave 1: harness plus 0.12.1 goldens (incl. model snapshot), with HARN-03 in parallel. Then the FIX plans **sequentially**, since every one rewrites `tests/golden/*`. Order: decoder rework (FIX-01..04 in one signature change), then classification/identity (FIX-05..07), then output/transport (FIX-08..10). HARN-04 (capture) can run alongside the fix waves in its own worktree, because it touches `reader.rs`/`main.rs`/new files and no golden.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| VDO bit decoding (cable, VPD, ID header, revision-aware) | Pure core library (`pd.rs`, always compiled) | — | No IO; serde-only consumers (`default-features = false`) must get correct decodes |
| Cable classification (kernel vs e-marker vs layout) | Core model (`cable.rs`) | sysfs (`sysfs/typec.rs` supplies kernel `type` and cable `usb_power_delivery_revision`) | Combines two evidence sources; must stay pure and testable with struct literals |
| Product ID / altmode reading | sysfs layer (`sysfs/typec.rs` via `reader`) | — | Kernel ABI facts; the location bug lives here |
| Transport flags, subtitle wording | Summary (`summary.rs`) | — | Machine keys shared by CLI and D-Bus Devices5 |
| Label text, color, escaping | CLI renderer (`output.rs`, binary-private) | — | D-15: one helper; daemon emits machine keys only (`output.rs:12-16`) |
| Golden comparison | Integration test (`tests/golden.rs`) | Binary (spawned) | Renderer is binary-private; spawning tests what users see |
| Capture walker | sysfs layer (new `src/sysfs/capture.rs`) | CLI flag in `main.rs` | Reads must go through `reader`; writing to the destination is ordinary `std::fs` |
| MSRV resolution | Build config (`Cargo.toml`, `Cargo.lock`, `ci.yml`) | — | No code change |

## Standard Stack

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| (std) `std::process::Command` + `env!("CARGO_BIN_EXE_usbeehive")` | Rust 1.85+ | Spawn the CLI from integration tests | Already used in `tests/cli_smoke.rs:45-47`; Cargo sets `CARGO_BIN_EXE_<name>` for integration tests when the bin target builds [VERIFIED: tests/cli_smoke.rs:45-47] |
| serde_json (dev-dep) | 1.x (locked) | Model-snapshot golden and JSON parsing in tests | Already `[dev-dependencies] serde_json = "1"` [VERIFIED: Cargo.toml] |
| zbus / zvariant | 5.13.2 / 5.9.2 after resolver 3 | Unchanged API; MSRV-1.85-compatible versions | Probed this session (see §MSRV) |

### Supporting
None. **Add no new crates.** `insta` was considered and rejected below. A hand-written ~80-line harness matches the crate's no-extra-dev-deps style: `fixture_builder.rs:12-13` spells out its own tempdir "to avoid a `tempfile` dev-dependency".

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| Hand-rolled golden harness | `insta` snapshot crate | insta's `INSTA_UPDATE` does not fail the run on regenerate (D-02 requires failure). It adds a dev-dep, its MSRV must be checked against 1.85, and `.snap` metadata headers break the byte-for-byte file contract. Reject. [ASSUMED: insta behavior from training knowledge] |
| Spawning the binary | Move `output.rs` into the library behind `cli` | Gives in-process calls but adds public API (`missing_docs`), churn and semver surface. Not needed. |
| Harness strips color | Add `NO_COLOR`/`--color` to the CLI | Product change outside scope; the harness-side tag mapping preserves color semantics (needed for FIX-10) without touching the product |

**Installation:** none.

**Version verification:** zbus/zvariant versions confirmed from the regenerated scratch `Cargo.lock` this session (`zbus 5.13.2`, `zbus_names 4.3.1`, `zvariant 5.9.2`, `zvariant_utils 3.3.0`).

## Package Legitimacy Audit

No external packages are installed in this phase. The `cargo update` under `resolver = "3"` only moves already-locked crates within their existing semver ranges (a re-resolve, not new dependencies).

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| (none new) | — | — | — | — | — | — |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none
Note for the planner: the plain `cargo update` probe touched **75 packages** (all within existing ranges, e.g. `clap 4.6.1 -> 4.6.10`). Reviewing that lock diff is a human-scale task. A narrower alternative is `cargo update -p zbus -p zvariant` (plus whatever the resolver then pulls), which keeps the lock diff small. Either satisfies HARN-03.

## Architecture Patterns

### System Architecture Diagram

```
                      ┌──────────────── tests/golden.rs ─────────────────┐
fixture_builder.rs ──►│ TempRoot (sysfs tree on disk, kernel-exact files) │
                      └──────┬───────────────────────────────┬───────────┘
                             │ spawn (env_clear, pinned       │ in-process
                             │ USBEEHIVE_USB_IDS)             │ DeviceManager::with_sysfs
                             ▼                                ▼
               usbeehive --sysfs-root ROOT          mgr.refresh(); mgr.devices()
               [tree | --list | --json (+--raw)]        │
                             │ stdout bytes             │ serde_json pretty (= D-Bus SnapshotJson shape)
                             ▼                          ▼
                    normalize(): ROOT→<ROOT>, version→<VERSION>,
                    SGR consts→⟨tags⟩, residual C0/C1/bidi→⟦U+XXXX⟧
                             │
                 USBEEHIVE_UPDATE_GOLDEN=1 ? ──yes──► write tests/golden/<scn>.<view> ; panic("regenerated, review diff")
                             │ no
                             ▼
                  compare byte-for-byte with tests/golden/<scn>.<view> ──mismatch──► fail with first differing line

Decode path (runtime):
/sys/class/typec/portN-cable/{type,usb_power_delivery_revision,identity/*}
   └─► sysfs/typec.rs (reader) ─► TypeCCable{type, pd_revision, identity.vdos[spec order]}
         └─► cable.rs CableInfo::from_typec_cable
               ├─ decode_id_header(vdos[0]) ─► ufp product type
               ├─ cable? ─► decode_cable_vdo(vdos[3], kind, PdRevision::parse(rev))
               ├─ VPD?   ─► decode_vpd_vdo(vdos[3])   (no cable ratings)
               └─ resolve active/passive: kernel "active" ∨ header active ∨ (PD3 passive ∧ bit3)
                     └─► summary.rs properties ─► output.rs labels/escape ─► stdout
                                                └─► dbus.rs Devices5 entries / SnapshotJson
```

### Recommended Project Structure (new/changed files only)
```
tests/
├── golden.rs              # NEW harness + scenarios (#![cfg(feature = "cli")]), `mod fixture_builder;`
├── golden/                # NEW goldens: <scenario>.tree.txt, .list.txt, .json, .model.json (+ .raw variants where useful)
│   └── usb.ids            # NEW pinned mini usb.ids (unused by 0.12.1; forward-pins Phase 5)
├── capture.rs             # NEW (HARN-04) round-trip: fixture → --capture-sysfs → replay JSON equality, serials absent
└── fixture_builder.rs     # + write_cable_pd_revision, write_partner_altmode (kernel-exact location), hostile-string helpers
src/
├── pd.rs                  # PdRevision, CableKind, Reserved variants, decode_cable_vdo(vdo,kind,rev), decode_vpd_vdo, cable_max_watts()
├── cable.rs               # classification resolve, VPD gate, revision-aware reserved check
├── typec.rs               # TypeCCable.pd_revision (#[serde(default)]); TypeCIdentity.bcd_device (optional, additive)
├── sysfs/typec.rs         # product_id >> 16; cable revision read; read_altmodes under partner dir
├── sysfs/reader.rs        # + read_link / canonicalize / list helpers for capture (coordinate names with MODEL-04)
├── sysfs/capture.rs       # NEW (feature sysfs) Sysfs::capture_into(dest)
├── summary.rs             # transport active vs advertised; DFP subtitle fallback; Reserved speed excluded from comparisons
├── output.rs              # term_escape helper at every text sink; new labels; zero-VID note style
└── main.rs                # --capture-sysfs <DIR>
```

### Pattern 1: Golden harness (binary-spawning, normalized, fail-on-regenerate)
**What:** One test fn per scenario. Each builds a fixture, renders N views, normalizes them and compares.
**When:** Every scenario in D-04.
**Example:**
```rust
// tests/golden.rs. Source: pattern of tests/cli_smoke.rs:45-47 + D-02/D-03
#![cfg(feature = "cli")]
mod fixture_builder;
use fixture_builder::*;
use std::{fs, path::{Path, PathBuf}, process::Command};

const UPDATE_ENV: &str = "USBEEHIVE_UPDATE_GOLDEN";

fn golden_dir() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden") }

fn run_cli(root: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new(env!("CARGO_BIN_EXE_usbeehive"))
        .env_clear()                                   // no host USBEEHIVE_*, XDG_*, NO_COLOR leakage
        .env("USBEEHIVE_USB_IDS", golden_dir().join("usb.ids")) // forward-pin for Phase 5 reader
        .args(args).arg("--sysfs-root").arg(root)
        .output().expect("binary runs");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

/// Formatter-owned SGR sequences (src/output.rs:120-131) → readable tags.
const SGR_TAGS: &[(&str, &str)] = &[
    ("\x1b[0m", "⟨/⟩"), ("\x1b[1m", "⟨bold⟩"), ("\x1b[2m", "⟨dim⟩"), ("\x1b[3m", "⟨italic⟩"),
    ("\x1b[32m", "⟨green⟩"), ("\x1b[33m", "⟨yellow⟩"), ("\x1b[34m", "⟨blue⟩"), ("\x1b[36m", "⟨cyan⟩"),
    ("\x1b[35m", "⟨magenta⟩"), ("\x1b[90m", "⟨gray⟩"), ("\x1b[94m", "⟨bright-blue⟩"), ("\x1b[95m", "⟨bright-magenta⟩"),
];

fn normalize(raw: &[u8], root: &Path) -> String {
    let mut s = String::from_utf8(raw.to_vec()).expect("CLI output is UTF-8");
    if let Ok(c) = fs::canonicalize(root) { s = s.replace(c.to_str().unwrap(), "<ROOT>"); }
    s = s.replace(root.to_str().unwrap(), "<ROOT>");
    s = s.replace(env!("CARGO_PKG_VERSION"), "<VERSION>");
    // Also the clear-screen the --watch path emits is never reached (no --watch in goldens).
    for (seq, tag) in SGR_TAGS { s = s.replace(seq, tag); }
    // Anything still a control/bidi scalar came from device data: make it visible, injectively.
    s.chars().map(|c| match c as u32 {
        0x0A => "\n".to_string(),
        0x00..=0x1F | 0x7F..=0x9F | 0x061C | 0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069
            => format!("⟦U+{:04X}⟧", c as u32),
        _ => c.to_string(),
    }).collect()
}

fn check(name: &str, actual: &str) {
    let path = golden_dir().join(name);
    if std::env::var_os(UPDATE_ENV).is_some() {
        fs::create_dir_all(golden_dir()).unwrap();
        fs::write(&path, actual).unwrap();
        panic!("{name}: goldens regenerated; review `git diff tests/golden` and rerun without {UPDATE_ENV}");
    }
    let expected = fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden {name}; run with {UPDATE_ENV}=1"));
    if expected != actual {
        let (i, (e, a)) = expected.lines().zip(actual.lines()).enumerate()
            .find(|(_, (e, a))| e != a).unwrap_or((0, ("<len>", "<len>")));
        panic!("{name} differs at line {}:\n  golden: {e}\n  actual: {a}", i + 1);
    }
}
```
The SGR constant list is verbatim from `src/output.rs:120-131`: `RESET "\x1b[0m"`, `BOLD "\x1b[1m"`, `DIM "\x1b[2m"`, `ITALIC "\x1b[3m"`, `GREEN "\x1b[32m"`, `YELLOW "\x1b[33m"`, `BLUE "\x1b[34m"`, `CYAN "\x1b[36m"`, `MAGENTA "\x1b[35m"`, `BRIGHT_BLACK "\x1b[90m"`, `BRIGHT_BLUE "\x1b[94m"`, `BRIGHT_MAGENTA "\x1b[95m"`. [VERIFIED: src/output.rs:120-131] The tag names (`⟨bold⟩` etc.) and the `⟦U+XXXX⟧` marker are discretionary (CONTEXT: "escape syntax details").

Views per scenario: `tree.txt` (no flag), `list.txt` (`--list`), `json` (`--json`), `model.json` (in-process `serde_json::to_string_pretty(mgr.devices())` normalized the same way). For the hostile-strings scenario also `list-raw.txt` (`--list --raw`) and `json-raw.json`, because `--raw` prints device strings verbatim at `output.rs:220-222`.

### Pattern 2: Revision-aware Cable VDO decode
**What:** Pick the layout first, then decode fields. All rules for the power figure sit in one function.
**Decode table (recommended):**

| Layout chosen when | speed bits 2..0 | current 6..5 | VBUS-through bit 4 | bit 3 | max VBUS | EPR bit 17 | reserved-bit trust flag |
|---|---|---|---|---|---|---|---|
| **PD 2.0**: cable rev major == 2, OR rev unknown AND kind Passive AND bits 8..7 ≠ 0 | 0 USB2, 1 Gen1, 2 Gen2; 3..7 → `Reserved(n)` [ASSUMED for 3..7 under PD 2.0] | 0 default, 1 3A, 2 5A, 3 → `Reserved(3)` | valid (both kinds) | SOP'' controller present (valid, never a flag) | known 2.0: `Some(20)`; unknown+directionality: `None` | ignored | never |
| **PD 3.x passive**: rev major ≥ 3, or unknown with bits 8..7 = 0 | 0..4 per table, 5..7 → `Reserved(n)` | same | **not read** (reserved) | contradiction → active evidence (not a trust flag) | 0→20, 1→20, 2→20 (deprecated), 3→50 | read | bits 8..7 (`0x180`) |
| **PD 3.x active** (ID header active; unknown rev counts as 3.x because bits 8..7 are SBU fields here) | same | same | read | SOP'' controller present (never a flag) | same | read | none |

Power (D-09, one function):
```rust
// src/pd.rs. Source: upstream USBPDVDO.swift decodeCableVDO (48 V clamp) + D-09 EPR rule (deviation, needs user OK)
/// Highest voltage USB-PD ever delivers (EPR fixed 48 V); the 50 V e-marker value is insulation headroom.
pub const MAX_PD_DELIVERY_VOLTS: u32 = 48;

/// Rated cable power in watts. 50 V cables reach 48 V only with the EPR-capable bit; without it the
/// cable cannot enter EPR, so the SPR ceiling (20 V) applies. Unknown max VBUS uses the SPR floor.
pub fn cable_max_watts(max_vbus_volts: Option<u32>, epr_capable: bool, current: CableCurrent) -> u32 {
    let volts = match max_vbus_volts {
        Some(v) if v > 20 && epr_capable => v.min(MAX_PD_DELIVERY_VOLTS),
        _ => 20,
    };
    match cable_current_amps(current) { Some(a) => (volts as f64 * a).round() as u32, None => 0 }
}
```
`cable_current_amps(Reserved(_)) → None` keeps `max_watts = 0` (unknown). This preserves the invariant pinned by `cable.rs:248-277` (`max_watts > 0 ⇒ current_rating.is_some()`) and keeps `Bottleneck::CableLimit` (`diagnostic.rs:89`: `if cable_max_w > 0 && cable_max_w < charger_max_w`) from firing on garbage. [VERIFIED: src/diagnostic.rs:89]

`PdRevision`: parse the kernel's `"X.Y"` string. The ABI says the value is "Revision number ... or 0.0 when USB Power Delivery is not supported" [CITED: Documentation/ABI/testing/sysfs-class-typec, `<port>-{partner|cable}/usb_power_delivery_revision`, Jan 2021]. Map `"0.0"`, absent and garbage to `None`. UCSI fills the cable revision only for UCSI ≥ 2.1, and only the major revision (`UCSI_CABLE_PROP_FLAG_PD_MAJOR_REV_AS_BCD`) [CITED: drivers/usb/typec/ucsi/ucsi.c `ucsi_register_cable`]. Expect `None` on most UCSI laptops.

### Pattern 3: Cable classification (Linux port of upstream `CableClassification.resolve`)
```
hdr = decode_id_header(vdos[0])
match hdr.ufp_product_type:
  ActiveCable  → decode active layout; type = Active (source: Emarker)
  PassiveCable → decode passive layout with rev;
                 if kernel type == "active"            → Active (source: Kernel)       // never downgrade
                 elif PD3 layout && bit3                → Active (source: LayoutContradiction)
                 else                                    → Passive (source: Emarker)
  Vpd          → vpd = decode_vpd_vdo(vdos[3]); no speed/current/watts; type from kernel only
  _            → no VDO decode; type from kernel string (today's behavior for missing identity)
reserved-bit flag: only when resolved type == header type (no flag on a promoted cable: upstream keeps
                   the passive-layout decode "to avoid raising false trust flags")
```
Upstream gates promotion on a genuine passive self-report, because "not active" also covers VPD and AMA [VERIFIED: whatcable origin/main Cable/CableClassification.swift, `resolve`]. Upstream decodes the cable VDO only when `idHeader?.isCable == true` (passive or active) and the VPD VDO only when the UFP product type is `.vpd` [VERIFIED: whatcable origin/main PD/USBPDSOP.swift:103-119]. **Linux-specific deviation (recommended):** gate the bit-3 contradiction on the PD 3.x layout. PD 2.0 defines bit 3 as "SOP'' controller present?" for passive cables too [CITED: include/linux/usb/pd_vdo.h, "Cable VDO (for both Passive and Active Cable VDO in PD Rev2.0)" `<3>`]. Upstream has no revision input on macOS. The kernel `type` on UCSI comes from the PPM (`desc.active = !!(UCSI_CABLE_PROP_FLAG_ACTIVE_CABLE & cable_prop.flags)`) [CITED: ucsi.c], which plays the role of upstream's port-controller `ActiveCable` flag. Store the source as `CableInfo.classification` (serde enum) so the model golden shows it.

VPD VDO (PD R3.2 Table 6.45): bits 31..28 HW, 27..24 FW, 23..21 VDO version (only 000 valid), 16..15 max VBUS (00=20 V, 01/10 deprecated→20 V, 11=50 V), 14 charge-through current (0=3 A, 1=5 A), 12..7 VBUS impedance (2 mΩ units), 6..1 ground impedance (1 mΩ units), 0 charge-through support [VERIFIED: whatcable origin/main PD/USBPDVDO.swift `decodeVPDVDO`; bits 16:15, 14, 0 also CITED in kernel pd_vdo.h "VPD VDO"].

### Pattern 4: Terminal escaping at the text sink
```rust
// src/output.rs. Source: upstream Output/TerminalFieldEncoder.swift (ranges verbatim)
fn term(s: &str) -> std::borrow::Cow<'_, str> {
    let bad = |c: char| matches!(c as u32,
        0x00..=0x1F | 0x7F..=0x9F | 0x061C | 0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069);
    if !s.chars().any(bad) { return s.into(); }
    s.chars().map(|c| if bad(c) { format!("\\u{{{:X}}}", c as u32) } else { c.to_string() }).collect::<String>().into()
}
```
Upstream's set is `0x00...0x1F, 0x7F...0x9F, 0x061C, 0x200E...0x200F, 0x202A...0x202E, 0x2066...0x2069`, emitted as `\u{HEX}` uppercase; zero-width joiners are deliberately not escaped (emoji) [VERIFIED: whatcable origin/main Output/TerminalFieldEncoder.swift]. Apply `term()` to **every** model string interpolated into text: `dev.headline`/`subtitle` (`output.rs:152-155`, `274-277`), property values and unknown keys (`write_property` `output.rs:94-118`), `primary_driver` (`:173`), raw attribute keys/values (`:220-222`), tree names `display_name()` (`:321`, `:340-350`), `diag.summary`/`detail` (`:183-188`). Keep the ANSI constants and `\n` outside the escaped field (the formatter adds them after encoding). JSON (`print_json`) is untouched: serde_json already escapes C0 controls. Bidi characters stay raw in JSON by design (FIX-09: "JSON stays as is"). The golden normalizer makes them visible for review.

### Anti-Patterns to Avoid
- **Stripping ANSI in the harness with a regex `\x1b\[[0-9;]*m`:** it would also delete a hostile device-supplied `\x1b[31m` and mask a FIX-09 regression. It would also hide FIX-10's yellow→plain change. Map only the 12 exact constants.
- **Comparing against live hwdb/usb.ids:** never; use `env_clear()` plus the pinned `USBEEHIVE_USB_IDS`.
- **`CableSpeed::Reserved` participating in `Ord` comparisons:** `CableSpeed` derives `PartialOrd, Ord` in declaration order and the cable-vs-partner check relies on it (`pd.rs:55-70`, `summary.rs:1039-1078`). A `Reserved(u8)` variant (declare it last) must be filtered out before `cable_speed < ps` and before `cable.data_speed_limit`. Otherwise a reserved cable reads as "faster than USB4" (never flagged) or, if declared first, raises "Cable limits data to Reserved".
- **Editing `tests/dbus_interface.rs`:** not needed (no affected assertions). Edits would conflict with WIRE-02's frozen Devices5 tests.
- **Changing `write_typec_cable`'s signature:** it is called from the frozen `dbus_interface.rs`. Add new helpers instead (`write_cable_pd_revision`, `write_partner_altmode`).

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Locating the CLI binary in tests | `cargo build` + path guessing | `env!("CARGO_BIN_EXE_usbeehive")` | Cargo builds the bin and sets the var for integration tests (`tests/cli_smoke.rs:45-47`) |
| MSRV-compatible lock | Manual `cargo update --precise` pins per crate | `resolver = "3"` (MSRV-aware resolution) + `cargo update` | Probed: "Locking 75 packages to highest Rust 1.85 compatible versions" |
| Escape ranges | A new invented set | Upstream `TerminalFieldEncoder` set | Already corpus-tested upstream; parity simplifies cross-project bug reports |
| Altmode discovery path | Guessing from fixtures | Kernel doc: altmodes are children of the partner device | Pitfall 13 (self-confirming fixtures) is exactly how the current bug survived |
| Temp dirs | `tempfile` dev-dep | Existing `fixture_builder::TempRoot` | Project convention |

**Key insight:** in this domain the tests and the code have shared the same misreading (DFP test `pd.rs:307-311`, PID fixture `0x12A8_0001`, sibling altmode layout). Every new vector must come from an independent source: kernel `pd_vdo.h`, kernel ABI docs, upstream decoders, or upstream's real VDOs. The author's reading of the code is not one.

## Runtime State Inventory

Not a rename/migration phase. One note for completeness: the **D-Bus Devices5 wire values** change for running daemons once users upgrade (240/100 W `cable_max_power`, subtitle "Power Brick/Host", the active-only `transport.*` flags, the new `transport.*_advertised` keys). That is a code change with a CHANGELOG `## [Unreleased]` note. No stored data, OS registrations, secrets or build artifacts carry these values. **None found in stored-data / OS-registered / secrets / build-artifact categories: verified by reading `src/dbus.rs` (no persistence) and `src/bin/usbeehived.rs` exists as a stateless publisher.** [ASSUMED for usbeehived statelessness: file not opened this session]

## Common Pitfalls

### Pitfall 1: Partner altmodes are read from the wrong directory (latent bug, blocks FIX-08)
**What goes wrong:** `read_altmodes(path, "port0-partner")` scans `port_dir.parent()`, which is `class/typec/`, for `port0-partner.N`: `let Some(parent) = port_dir.parent() ... let needle = format!("{prefix}.");` [VERIFIED: src/sysfs/typec.rs:212-242, called at :281]. The kernel documents: "Note that the Alternate Mode devices will not be attached to the typec class" and partner modes "will be presented under /sys/class/typec/port0-partner/" [CITED: Documentation/driver-api/usb/typec.rst]. So on a real kernel the scan finds nothing, and `transport.dp_altmode`/`transport.tb` never fire. No fixture in `tests/` creates altmodes. The only test builds `TypeCAltMode` literals (`summary.rs:1843-1874`).
**How to avoid:** Read `<partner_dir>/<partner_name>.<n>/{svid,mode,active}`. Per the ABI, `active` is boolean (kernel prints `yes`/`no`) and `svid` is hex [CITED: Documentation/ABI/testing/sysfs-bus-typec]. Add `fixture_builder::write_partner_altmode` that writes the kernel-exact location. The 0.12.1 golden for the altmode scenario will then show **no** transport flags, and the fix diff shows them appear. Note this in the CHANGELOG as a fix. Keeping the sibling scan as a fallback is unnecessary (no real kernel produces it).
**Warning signs:** a DP dock on real hardware never shows "DisplayPort altmode".

### Pitfall 2: PD 2.0 directionality bits decoded as 50 V and reserved bits
**What goes wrong:** `0x00402FB2` decodes bit by bit (computed this session) as speed 2, bit3 0, bit4 1, current 1 (3 A), bit7 1, bit8 1, vbus 3, term 1, latency 1, EPR 0, plug 0, VDO ver 2. 0.12.1 renders 50 V × 3 A = **150 W** and sets `cable.trust.reserved_bits`, because the passive mask `0x0000_0188` covers bits 7/8 [VERIFIED: src/pd.rs:248 `let mask: u32 = if is_active { 0x0000_0008 } else { 0x0000_0188 };`]. Expected after the fix (rev "2.0" *or* unknown): 60 W, max VBUS 20 V or unknown, no reserved flag.
**How to avoid:** the D-08 layout selection. Add both `0x00402FB2` and `0x00082052` as unit vectors. `0x00082052` is passive Gen2, 5 A, 20 V, bit 4 set, plug Type-C: expected 100 W, `vbus_through_cable == false`, no trust flag.

### Pitfall 3: Fixtures without a cable revision change meaning silently
**What goes wrong:** `write_typec_cable` writes no `usb_power_delivery_revision` [VERIFIED: tests/fixture_builder.rs:294-310], so every existing cable fixture becomes "revision unknown". The cable.rs test `trust_reserved_bits_fires_on_dirty_vdo` uses bit 3 on a passive cable [VERIFIED: src/cable.rs:207-219, `let dirty = 1u32 | (1 << 5) | (1 << 3); // bit 3 is reserved`]. After FIX-03/07 bit 3 is a contradiction (active evidence), not a reserved flag. A bit-7 replacement under *unknown* revision hits the PD 2.0 heuristic, so it also raises no flag.
**How to avoid:** add `pd_revision: String` to `TypeCCable` (`#[serde(default)]`) and set `"3.0"` in tests that assert the reserved flag. Add `fixture_builder::write_cable_pd_revision(root, port, "3.1")`.

### Pitfall 4: 240 vs 100 W changes diagnostics, not just a number
**What goes wrong:** a 50 V/5 A cable without the EPR bit drops from 250 W to 100 W. Against a >100 W (EPR) charger, `Bottleneck::CableLimit` now fires: "Cable rated for 100W, but charger can deliver 140W". That verdict is correct, but it is a new warning users will see. `tests/typec_pd_scenarios.rs:69-83` uses VDO `2 | (2<<5) | (3<<9)` (no EPR) with a 100 W charger. It stays `Fine` (100 is not < 100), but its `assert_eq!(cable.max_watts, 250)` (`:148`) becomes 100.
**How to avoid:** include a golden scenario with an EPR (bit 17) cable on a 140 W EPR charger (expect 240 W, Fine) and one without the bit (expect 100 W, CableLimit). D-09's 100 W rule is marked "awaiting user confirmation": keep it in `cable_max_watts` only.

### Pitfall 5: FIX-05 and FIX-06 are invisible in CLI output
**What goes wrong:** the DFP type is used nowhere in summary/output (only `examples/decode_cable_vdo.rs:33`). The typec subtitle uses only the UFP type (`summary.rs:888-892`: `hdr.ufp_product_type.unwrap_or(crate::pd::ProductType::Undefined)`) [VERIFIED: src/summary.rs:885-900]. `TypeCIdentity.product_id` is not in CLI JSON (`device_json` never emits identity, `output.rs:438-651`). It appears only in the serde snapshot (`DeviceSummary.typec_port`, `summary.rs:224-232`).
**How to avoid:** (a) the `model.json` golden view. (b) Recommended (inferred UX decision): when the UFP type is `None`/`Undefined` and the DFP type is `Some`, use the DFP label in the subtitle. A charger partner then reads "Apple — Power Brick" instead of "Apple — Unknown". This is also what makes CONTEXT's "Devices5 wire value: DFP Host" true. The planner should mark it `[inferred]` in the plan.

### Pitfall 6: Golden flakiness sources (Pitfall 14) checked against this codebase
| Source | Status in 0.12.1 | Evidence |
|---|---|---|
| Tempdir root in output | Not in CLI text/JSON; **present in model.json** (`sysfs_path`) | `TypeCPort.sysfs_path` (`typec.rs:137`), `TypeCPowerSupply.sysfs_path` (`typec.rs:83`) are serde fields |
| Crate version | Not in any render (only `--version`, `dbus.rs:499`) | grep `CARGO_PKG_VERSION`: only `src/dbus.rs:499` |
| Host usb.ids | Not read at all in 0.12.1 (static `vendor.rs`) | grep `usb.ids|hwdata`: no reader |
| udev hwdb `product_db` | Not reachable for fixture roots | Probe: fixture with `046d:c31c` (hwdb: "Keyboard K120") under `/tmp` → no `product_db` line; the same build on live `/sys` emits 3 `product_db` entries |
| Color/TTY | Always on, no detection | Probe `--list | cat -v` shows `^[[1m^[[32m...` |
| `read_dir` order | Interfaces sorted by number (`sysfs/usb.rs:69`), `reader::subdirs` sorted (`reader.rs:155-166`), attrs in `BTreeMap` | read this session |
| JSON key order | `serde_json` default `Map` = BTreeMap (keys alphabetical in probe output); no `preserve_order` in Cargo.lock | grep |
| HashMap in serialized types | none (HashMaps only in diff logic) | grep |

### Pitfall 7: Capture copies too much (serials, MACs) or loops
**What goes wrong:** recursively copying `/sys/devices/.../usbN` pulls in `net/*/address` (MACs), SCSI `vpd_pg80` (disk serials), HID report descriptors, and follows `subsystem`/`device` symlink cycles.
**How to avoid:** a whitelist walker that never follows symlinks. Record each symlink's target text verbatim, and only for the names the reader uses: `port`, `peer`, `driver`, `usb_power_delivery`, and partner→USB `<bus-port>` links. Copy files only at enumerated depths (see §Capture design). Strip `serial` (USB), `serial_number` and `POWER_SUPPLY_SERIAL_NUMBER=` lines in `uevent` (power_supply), and `unique_id` (thunderbolt). Reject any relative path containing `..` when writing. Refuse a non-empty destination.

### Pitfall 8: Example and doc builds break on enum/signature changes
`cargo test` compiles examples. `examples/decode_cable_vdo.rs:74-85` matches `ProductType` exhaustively (`Hub => "hub", ... Undefined => "undefined"`), and `:46` calls `decode_cable_vdo(cable_hex, /* is_active */ false)` [VERIFIED: examples/decode_cable_vdo.rs]. Doc examples with the old signature/250 live at `src/pd.rs:17-27`, `src/lib.rs:23-32` and `README.md:133-141` (`assert_eq!(v.max_watts, 250);`). Whether README is a doctest is not verified, so update it regardless. `examples/cable_info.rs` constructs `TypeCCable`/`TypeCIdentity` literals.

## Code Examples

### Kernel-exact altmode fixture helper
```rust
// tests/fixture_builder.rs. Location per Documentation/driver-api/usb/typec.rst (children of the partner device)
pub fn write_partner_altmode(root: &Path, port: &str, index: u32, svid: u16, mode: u32, active: bool) {
    let dir = root.join("class/typec").join(format!("{port}-partner")).join(format!("{port}-partner.{index}"));
    write_attr(&dir, "svid", &format!("{svid:04x}"));
    write_attr(&dir, "mode", &mode.to_string());
    write_attr(&dir, "active", if active { "yes" } else { "no" });
}
```
The `svid` text format (`%04x`) and `yes`/`no` are [ASSUMED] kernel `show` formats. `reader::read_hex` accepts both bare and `0x` hex, and the parser accepts `"yes" | "1"` (`sysfs/typec.rs:232-234`), so the choice is low-risk.

### Transport flags (FIX-08, D-14)
```rust
// src/summary.rs, replacing :964-977
let dp = partner.altmodes.iter().filter(|a| a.svid == 0xFF01);
let tb = partner.altmodes.iter().filter(|a| a.svid == 0x8087);
let (dp_active, dp_adv) = (dp.clone().any(|a| a.active), dp.count() > 0);
let (tb_active, tb_adv) = (tb.clone().any(|a| a.active), tb.count() > 0);
if dp_active { push("transport.dp_altmode") } else if dp_adv { push("transport.dp_advertised") }
if tb_active { push("transport.tb") }          else if tb_adv { push("transport.tb_advertised") }
```
Recommended semantics: `*_advertised` = "advertised but not entered". With an active key the result is tri-state (active / advertised-only / neither), per Pitfall 15 in PITFALLS.md, and an active mode never prints two bullets. Labels (discretionary): "DisplayPort altmode advertised (not entered)", "Thunderbolt 3 altmode advertised (not entered)". UCSI marks the active altmode from `UCSI_GET_CURRENT_CAM` (`ucsi_altmode_update_active`) [CITED: ucsi.c], so `active` is meaningful on UCSI too. HPD/DRM cross-checks are Phase 7.

### Current code that each fix replaces (verbatim anchors)
- `src/pd.rs:185-191`: `fn dfp_from_bits(bits: u32) -> Option<ProductType> { match bits { 1 => Some(ProductType::Hub), 2 => Some(ProductType::Peripheral), _ => None, } }` → add `ProductType::Host`, `ProductType::PowerBrick`; 2 → Host, 3 → PowerBrick. The kernel agrees: `IDH_PTYPE_DFP_HUB 1`, `IDH_PTYPE_DFP_HOST 2`, `IDH_PTYPE_DFP_PB 3` [CITED: pd_vdo.h].
- `src/pd.rs:307-311`: test `id_header_dfp_field` asserts `decode_id_header(2 << 23).dfp_product_type == Some(ProductType::Peripheral)` → `Host`; add `3 << 23 → PowerBrick`.
- `src/pd.rs:137-138`: `CableSpeed::Usb4Gen3 => "USB4 Gen 3 (20/40 Gbps)", CableSpeed::Usb4Gen4 => "USB4 Gen 4 (40/80 Gbps)"` → `"USB4 Gen 3 (40 Gbps, Thunderbolt 4 class)"`, `"USB4 Gen 4 (80 Gbps, Thunderbolt 5 class)"` (upstream `reportLabel` verbatim). Test `pd.rs:422-425` asserts the old Gen 4 label.
- `src/pd.rs:273-278`: `let max_vbus_volts = match (vdo >> 9) & 0x3 { 1 => 30, 2 => 40, 3 => 50, _ => 20, };`. Note that the kernel header still documents `01b == 30V, 10b == 40V` (PD 3.0 text) [CITED: pd_vdo.h "Passive Cable VDO (PD Rev3.0+)"]. Deprecation to 20 V follows PD R3.2 via upstream: "Per USB PD R3.2 Table 6.42: 00=20V, 01..10=Deprecated (treat as 20V), 11=50V" [VERIFIED: whatcable origin/main USBPDVDO.swift]. For power it makes no difference either way: nothing delivers 30/40 V without EPR.
- `src/pd.rs:280`: `let max_watts = (max_vbus_volts as f64 * amps) as u32;` → `cable_max_watts(...)`.
- `src/pd.rs:284`: `vbus_through_cable: (vdo >> 4) & 1 != 0,` → only for the active or PD 2.0 layout.
- `src/pd.rs:261-272`: `_ => CableSpeed::Usb20` / `_ => CableCurrent::UsbDefault` swallow reserved values → `Reserved(n)`.
- `src/sysfs/typec.rs:32-34`: `if let Some(v) = reader::read_hex(id_path.join("product")) { id.product_id = (v & 0xFFFF) as u16; }` → `(v >> 16) as u16` per `#define PD_PRODUCT_PID(vdo) (((vdo) >> 16) & 0xffff)` and Product VDO `<31:16> : USB Product ID`, `<15:0> : USB bcdDevice` [CITED: pd_vdo.h]. Optionally keep `bcd_device = (v & 0xFFFF) as u16` as a new serde field.
- `src/cable.rs:100-110`: `let active = hdr.ufp_product_type == Some(ProductType::ActiveCable); if let Some(&fourth) = id.vdos.get(3) { let v = decode_cable_vdo(fourth, active); ... info.is_active = v.is_active; info.is_passive = !v.is_active; info.trust.reserved_bits_set = cable_vdo_reserved_bits_set(fourth, active); }` → Pattern 3.
- `src/output.rs:78`: `"cable.trust.zero_vid" => "Cable trust: zero VID (likely counterfeit)",` and `:99` colors all `cable.trust.*` yellow → hedged label per D-16, rendered without yellow (a note). Keep the machine key `cable.trust.zero_vid` unchanged (wire stability).

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| Max VBUS 01/10 = 30/40 V | Deprecated → treat as 20 V | USB-PD R3.1/R3.2 (kernel header still shows the PD 3.0 text) | FIX-01 |
| 50 V × 5 A = 250 W | Deliverable ceiling 48 V (EPR) → 240 W; EPR needs bit 17 | PD 3.1 EPR | FIX-02 |
| DFP field reuses UFP meanings | DFP: 1 Hub, 2 Host, 3 Power Brick | PD 3.0+ Table 6.34 (as cited by upstream) | FIX-05 |
| One Cable VDO layout | PD 2.0 (directionality, bits 4/3 valid for passive) vs PD 3.x (max VBUS at 10..9, 4..3 reserved on passive) | PD 3.0 | FIX-01/03 |
| CI MSRV job builds default features | Build `--locked --all-features` on 1.85 | this phase | HARN-03 |

**Deprecated/outdated:** the CHANGELOG claim that `altmodes` are "populated from `port{N}-partner.{M}/` sibling altmode directories" (CHANGELOG.md:496-497) describes the buggy layout. Correct it in the Unreleased entry.

## MSRV (HARN-03), verified

- Failure today (pasted output, `cargo +1.85 build --locked --all-features`):
  ```
  error: rustc 1.85.1 is not supported by the following packages:
    zbus@5.15.0 requires rustc 1.87
    zbus_macros@5.15.0 requires rustc 1.87
    zbus_names@4.3.2 requires rustc 1.87
    zvariant@5.11.0 requires rustc 1.87
    ...
  ```
- Fix probed in a scratch copy: `resolver = "3"` added under `rust-version = "1.85"` in `[package]`, then `cargo update` ("Locking 75 packages to highest Rust 1.85 compatible versions"). The lock now has zbus 5.13.2, zbus_names 4.3.1, zvariant 5.9.2, zvariant_utils 3.3.0. `cargo +1.85 build --locked --all-features` → `Finished`. `cargo +1.85 build --locked` → `Finished`. Stable `cargo test --locked --all-features`: all suites ok (227 lib unit tests among them).
- CI change: in `.github/workflows/ci.yml` `msrv` job, `run: cargo build --locked` → add `cargo build --locked --all-features` (keep the default-feature build too). The job already installs `libudev-dev`, which `dbus` (via `watch`) needs [VERIFIED: .github/workflows/ci.yml]. Also consider an all-features `cargo doc` step in the `docs` job (the AGENTS gate already runs it locally). Optional.
- Keep `zbus = { version = "5", optional = true }`. Raising the floor to `"5.13"` is unnecessary.

## Capture design (HARN-04)

**CLI:** `--capture-sysfs <DIR>` (conflicts with `--watch`; uses `--sysfs-root` as the source when given, else `/sys`). It refuses an existing non-empty DIR. Steps: copy, then render `usbeehive --json` **from the capture** into `<DIR>/usbeehive-reference.json` (placing it inside the root is harmless: enumerators only read `bus/` and `class/`). It prints a summary to stderr and exits. Rendering from the replay guarantees `usbeehive --sysfs-root <DIR> --json` equals the stored file. Optionally also write `usbeehive-live.json` so capture gaps show up as a diff.

**Why mirror canonical paths:** the reader joins relative symlinks against real directories. `read_port_view` does `dev_path.join(&port_link)` with targets like `../5-0:1.0/usb5-port2` (`sysfs/usb.rs:97-119`). UCSI power-supply matching canonicalizes the port path to find `USBC000:00` (`sysfs/typec.rs:74-77`). The dev box shows the real shape: `/sys/bus/usb/devices/5-2.1 -> ../../../devices/pci0000:00/0000:00:08.1/0000:2f:00.3/usb5/5-2/5-2.1`. So:

1. For each entry in `bus/usb/devices`, `class/typec`, `class/usb_power_delivery`, `class/power_supply`, `bus/thunderbolt/devices`: canonicalize (via a new `reader` helper), take the path relative to the sysfs root, and skip it if it escapes the root.
2. Mirror the directory at `<DIR>/<relative canonical path>` and create the class/bus entry as a **relative symlink** with the original link text.
3. Per-kind whitelist (files only, never recurse arbitrarily, never follow links):
   - USB device dir: regular files at depth 0, minus `serial`. `bos_descriptors` and any binary file are copied byte-exact via `reader::read_bytes` (64 KiB cap). Copy the `port` link. Interface dirs `*:*.*`: files plus the `driver` link. Hub port dirs `<iface>/*-port*`: files plus the `peer` link.
   - Type-C port dir: files. `<port>-partner` / `<port>-cable` / `<port>-plugN`: files, `identity/` files, altmode children `<name>.<n>/` files, the partner `usb_power_delivery` link, and partner bus-port child links (the partner→USB pairing; `partner_usb_name` scans for them, `sysfs/typec.rs:167-175`).
   - `usb_power_delivery/pdN`: recursive files (source/sink capability trees are small and identity-free).
   - `power_supply/*`: files; drop `serial_number`; filter `POWER_SUPPLY_SERIAL_NUMBER=` lines from `uevent`.
   - `thunderbolt/devices/*`: files minus `unique_id`.
4. Unreadable or write-only files (e.g. `remove`) are skipped silently. This matches `read_all_attrs`.

**Testability without Type-C hardware:**
- `tests/capture.rs`: build a fixture (incl. `write_typec_port_under_ucsi`, a hub with `port`/`peer` links, a device with `serial`). Run `--sysfs-root F --capture-sysfs C`. Assert `--json` from C equals `--json` from F, and that no `serial` file exists under C. This runs with no hardware.
- Live USB round trip on the dev box (it has root hubs, nested hubs 5-2.1.2 and hub ports, no typec): `--capture-sysfs` from `/sys`, then compare the JSON of the live system with the replay. **Expected difference:** `product_db` properties (udev hwdb works only on real `/sys` paths, so live shows 3, replay 0). Compare with a `--no-default-features --features cli,sysfs` build (no udev, so no `product_db`) or drop the `product_db` tuples with jq.
- Type-C capture on the laptop: human UAT (pending).

## Test impact per fix (existing tests that must change)

| Fix | Tests / files that change | Why |
|---|---|---|
| FIX-01 | `pd.rs` tests `cable_vdo_decodes_speed_current_voltage` (329-336), `cable_vdo_5a_50v_marks_250w` (338-345), `reserved_bits_*` (347-364) (signature); doc examples `pd.rs:17-27`, `lib.rs:23-32`, `README.md:133-141`; `examples/decode_cable_vdo.rs:46-55` | new signature, `max_vbus_volts: Option<u32>` |
| FIX-02 | `pd.rs:338-345` (250), `cable.rs:156` (`assert_eq!(info.max_watts, 250);`), `tests/typec_pd_scenarios.rs:69,148,151`, README:140, lib.rs:31, pd.rs:26 | 250 → 100 (no EPR) / 240 (EPR) |
| FIX-03 | `pd.rs` `reserved_bits_active_only_bit_3` (358-364, flips), `cable_vdo_vbus_through_bit` (372-378, passive no longer reads bit 4); `cable.rs` `trust_reserved_bits_fires_on_dirty_vdo` (207-219, bit 3 → use bit 7 + rev "3.0") | mask by type and revision |
| FIX-04 | `pd.rs` `cable_vdo_unknown_speed_falls_to_usb20` (366-370) → `Reserved(7)` | reserved visible |
| FIX-05 | `pd.rs` `id_header_dfp_field` (307-311), `label_helpers` (419-430); `examples/decode_cable_vdo.rs:74-85` exhaustive match | new variants, labels |
| FIX-06 | none fail; **add** a product_id assertion to `typec_pd_scenarios.rs` (fixture `0x12A8_0001` at :65 → PID `0x12A8`, bcd `0x0001`) | prove the fix |
| FIX-07 | `cable.rs` `cable_vdo_drives_active_flag` (142-159: only the 250 number); all 10 `TypeCCable {..}` literals in `cable.rs` + `examples/cable_info.rs` (new `pd_revision` field) | new field, new rules |
| FIX-08 | `summary.rs` `transport_dp_and_tb_from_partner_altmodes` (1843-1874: inactive 0x8087 must yield `transport.tb_advertised`, not `transport.tb`) | active-only |
| FIX-09 | none fail (`cli_smoke.rs` asserts plain substrings) | additive |
| FIX-10 | `output.rs` `flag_properties_render_label_only_when_true` (683-686: `contains("zero VID")`, `contains(YELLOW)`) | wording + color |
| all | `tests/dbus_interface.rs`: **no change expected**. Its only cable fixture is passive 3 A Gen1 20 V (60 W, unchanged) and it asserts only `contains_key("cable_max_power")` (:110) | keep frozen |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | `insta` does not fail on regenerate; tests MSRV unknown | Alternatives | Low: recommendation is hand-rolled anyway |
| A2 | PD 2.0 cable speed encodings 3..7 are reserved | Decode table | A PD 2.0 cable showing "reserved" instead of a value; low frequency |
| A3 | Kernel prints altmode `svid` as `%04x` and `active` as `yes`/`no` | Code Examples | Fixture format only; the reader is tolerant |
| A4 | Using the cable's own revision (no fallback to the port revision) is right; port rev ≠ cable layout | Pattern 2 | Unknown-revision cables are common on UCSI; the heuristic covers the 0x00402FB2 class |
| A5 | 100 W without EPR bit (D-09) | Pattern 2 | **Deviates from upstream; user confirmation pending** (CONTEXT says so) |
| A6 | DFP subtitle fallback ("Apple — Power Brick") is wanted | Pitfall 5 | Visible wording change; marked inferred |
| A7 | Reserved current → `max_watts = 0` (unknown) rather than treating it as default 0.9 A or 3 A (upstream treats reserved as `usbDefault` with 3 A) | Pattern 2 | Changes whether CableLimit can fire on a reserved-current cable |
| A8 | `*_advertised` means "advertised, not active" (not a superset) | Transport flags | Consumers wanting "supports DP" OR the two keys; document in CHANGELOG |
| A9 | Bit-3 contradiction promotion only under the PD 3.x layout (deviation from upstream, which lacks the revision) | Pattern 3 | An active-cable mis-program on an unknown-revision cable with bits 8..7 set is not promoted; kernel `type` still wins |
| A10 | `usbeehived` keeps no persisted state | Runtime State | None expected |
| A11 | Keep the USB BOS Container ID in captures (a per-device UUID, not a serial) | Capture design | Privacy-sensitive for shared captures; Phase 9 `--report` revisits |

## Open Questions

1. **Reserved-value warning surface (FIX-04).** Known: variants plus a warning are required, and B5 trust grading is Phase 5. Unclear: the key. Recommendation: one additive value property `cable.decode_warning` (e.g. `"reserved speed value 5"`), rendered yellow as "Cable e-marker uses a reserved value: …". The cable speed value then reads "Reserved (5)". Additive keys are non-breaking on Devices5 per `src/dbus.rs:45`.
2. **VPD surfacing.** Recommendation: `CableInfo.vpd: Option<VpdVdo>` (serde, visible in model.json). The summary emits no cable speed/power for a VPD and adds one flag `cable.vpd` labelled "VCONN-powered device on the cable path (not a cable)". Minimal per D-12.
3. **`#[non_exhaustive]` on `ProductType`, `CableSpeed`, `CableCurrent`, `CableVdo`.** PITFALLS recommends it for the 0.13 bump. It costs one wildcard arm in `examples/decode_cable_vdo.rs`. Recommendation: do it in the FIX-01 signature commit, since that commit breaks the API anyway.
4. **Live product_db in the capture reference.** Decide whether the reference JSON comes from the replay (recommended, self-consistent) or from the live system.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo/rustc stable | all | ✓ | 1.99.1 | — |
| Rust 1.85 toolchain | HARN-03 | ✓ | rustc 1.85.1 (`1.85-x86_64-unknown-linux-gnu`) | — |
| libudev (pkg-config) | default `watch` feature, dbus build | ✓ | 259 | `--no-default-features --features cli,sysfs` |
| systemd-hwdb | only to explain product_db | ✓ | — | — |
| jq | live capture diff | ✓ | 1.8.1 | python3 |
| Type-C / PD / TB hardware | HARN-04 Type-C capture, real-hardware UAT of FIX-01..08 | ✗ (dev box: no `/sys/class/typec`, no TB) | — | Fixture tests; user laptop UAT (pending) |
| cargo-semver-checks | optional release gate | ✗ | — | skip |
| Upstream checkout `~/projects/oss/whatcable` | reference reading | ✓ | origin/main 32c85575 | — |

**Missing dependencies with no fallback:** none block execution. Type-C hardware UAT is a human checkpoint.

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | built-in `cargo test` (libtest), no extra crates |
| Config file | none (Cargo.toml features gate test files via `#![cfg(feature = ...)]`) |
| Quick run command | `cargo test --test golden` (harness), `cargo test --lib pd::` / `cable::` (decoders) |
| Full suite command | the AGENTS gate: `cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo clippy --all-targets --all-features -- -D warnings && cargo test && cargo test --no-default-features && cargo test --no-default-features --features dbus && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` |
| Baseline (this session, default features) | all green: lib unit, bin unit, cli_smoke 7, typec_pd_scenarios 5, usb_enumeration 18, doctests 12; all-features run includes 227 lib unit tests |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| HARN-01 | goldens byte-equal; regenerate fails; normalization | integration | `cargo test --test golden`; `USBEEHIVE_UPDATE_GOLDEN=1 cargo test --test golden` must exit non-zero | ❌ Wave 0 |
| HARN-01 | host independence | integration | `XDG_DATA_DIRS=/nonexistent cargo test --test golden` and with a temp dir holding a different `usb.ids` (the harness `env_clear()`s the child anyway) | ❌ Wave 0 |
| HARN-02 | 0.12.1 goldens committed before the first fix | git check | `git log --diff-filter=A --format=%H -- tests/golden` precedes the first `fix(` commit touching `src/pd.rs` | manual/scripted |
| HARN-03 | MSRV all-features | build | `cargo +1.85 build --locked --all-features` | n/a |
| HARN-04 | capture round trip, serials stripped | integration | `cargo test --test capture` | ❌ Wave 0 |
| HARN-04 | live capture replays (USB only) | smoke | `usbeehive --capture-sysfs $T && diff <(nodb --json) <(nodb --sysfs-root $T --json)` with a cli,sysfs-only build | manual on dev box; Type-C part = human UAT |
| FIX-01..04 | decode vectors (PD 3 passive/active, PD 2.0 `0x00402FB2`, `0x00082052`, deprecated 1/2, EPR on/off, reserved 5-7/3) | unit | `cargo test --lib pd::` | ✅ extend `src/pd.rs` tests |
| FIX-05 | DFP 2/3; labels | unit + golden | `cargo test --lib pd:: && cargo test --test golden` | ✅ / ❌ |
| FIX-06 | PID from bits 31:16 | integration + model golden | `cargo test --test typec_pd_scenarios` | ✅ extend |
| FIX-07 | kernel-active never downgraded; contradiction; VPD not decoded | unit + golden | `cargo test --lib cable::` | ✅ extend |
| FIX-08 | active vs advertised; altmode location | unit + integration + golden | `cargo test --lib summary:: && cargo test --test typec_pd_scenarios` | ✅ extend |
| FIX-09 | escaping in text, JSON untouched | unit (`output.rs` tests) + golden (hostile scenario, raw views) | `cargo test --bin usbeehive && cargo test --test golden` | ✅ extend |
| FIX-10 | hedged zero-VID note | unit + golden | `cargo test --bin usbeehive` | ✅ update |

### Sampling Rate
- **Per task commit:** the targeted command from the table plus `cargo test --test golden`.
- **Per plan:** the full suite command once.
- **Phase gate:** full suite green plus `cargo +1.85 build --locked --all-features` before `/gsd-verify-work`.

### Wave 0 Gaps
- [ ] `tests/golden.rs`: harness and scenarios (HARN-01/02)
- [ ] `tests/golden/` files plus pinned `tests/golden/usb.ids`
- [ ] `tests/fixture_builder.rs`: `write_cable_pd_revision`, `write_partner_altmode`, a helper to write arbitrary byte strings into product/manufacturer for the hostile scenario (it can use `write_attr` with a `&str` holding control chars; C1 must be valid UTF-8, e.g. `"\u{9b}"`, because `read_attr` uses `read_to_string`, `reader.rs:93-101`)
- [ ] `tests/capture.rs` (HARN-04)

### Scenario → fix diff map (golden plan input)
| Scenario (D-04) | Fixture essentials | Expected first diff |
|---|---|---|
| empty Type-C port / no devices | baseline | none (pins format) |
| EPR charger + passive 5 A 50 V cable, EPR bit set, rev "3.1" | PDOs incl. 28 V/140 W; cable VDO `2 | 2<<5 | 3<<9 | 1<<17` | FIX-02: 250→240 W |
| same cable without EPR bit | as above minus bit 17 | FIX-02: 250→100 W + CableLimit |
| active USB4 Gen3 cable, kernel "active", bit 3 + bit 4 set | header `4<<27`, VDO speed 3 | FIX-03: reserved flag gone; FIX-05: label |
| PD 2.0 cable `0x00402FB2` (rev "2.0", plus an unknown-rev variant) | header `3<<27` | FIX-01/03: 150 W→60 W, reserved flag gone |
| reserved speed 5 / current 3 | passive rev "3.0" | FIX-04 |
| USB device behind hub (SuperSpeed device under a 480 M hub) | hub + `port`/`peer` links | none in Phase 1 (pins for FIX-11 in Phase 3) |
| DFP host partner (header DFP=2), power-brick partner (DFP=3, UFP=0) | partner identity only | FIX-05 subtitle (if fallback adopted) |
| partner PID ≠ bcd (`product` = `0x12A8_0001`) | partner identity | FIX-06 in `model.json` |
| DP active + TB advertised, kernel-exact altmode dirs | `write_partner_altmode` | FIX-08: flags appear correctly |
| hostile strings (OSC `\x1b]0;pwned\x07`, `\x1b[2J`, `\r\n` forged row, `\u{9b}`, `\u{202E}`, `\u{2066}`) in product/manufacturer/serial; also as cable vendor-less partner USB string | USB device + Type-C partner→USB link | FIX-09: `⟦U+001B⟧`→`\u{1B}` in text; JSON unchanged |
| zero-VID cable (clean VDO) | cable header VID 0 | FIX-10 wording/color |
| kernel-active cable with passive VDO | kernel `type` "active", header `3<<27` | FIX-07: passive→active |
| VPD at SOP' (header UFP=6) | cable identity with VPD VDO | FIX-07: no speed/power; VPD decoded |

## Security Domain

### Applicable ASVS Categories
| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | no | — |
| V3 Session Management | no | — |
| V4 Access Control | no | CLI runs unprivileged; nothing requires root |
| V5 Input Validation / Output Encoding | **yes** | Device strings are untrusted. Escape at the text sink (`term()`); JSON via serde_json; decoders total over all `u32` (no panics) |
| V6 Cryptography | no | — |
| V8 Data Protection | **yes** | Capture strips serials (`serial`, `serial_number`, `POWER_SUPPLY_SERIAL_NUMBER`, TB `unique_id`) |
| V12 Files and Resources | **yes** | Capture writes only under a new or empty destination, never follows symlinks, rejects `..` components, and copies links as text |

### Known Threat Patterns
| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Terminal escape injection via iProduct/iManufacturer/serial/raw attrs | Tampering / Spoofing | `term()` on every text interpolation (FIX-09); bidi overrides escaped |
| Forged output rows via embedded `\n`/`\r` in device strings | Spoofing | Same escaper (C0 includes LF/CR) |
| Personal data leak in shared captures | Information disclosure | Serial-stripping whitelist; no recursive copy of net/SCSI subtrees |
| Symlink escape in capture | Tampering | Never follow symlinks; mirror only paths under the sysfs root |
| Hostile replay tree (`--sysfs-root` from someone else) | Information disclosure (low) | Existing behavior. Replay reads only within joined paths; out of scope |

## Sources

### Primary (HIGH confidence)
- Codebase, read this session: `src/pd.rs` (full), `src/cable.rs` (full), `src/output.rs` (full), `src/main.rs` (full), `src/typec.rs` (full), `src/sysfs/typec.rs` (full), `src/summary.rs:150-240,840-1090,1840-1880,2088-2100,2520-2560`, `src/diagnostic.rs:60-140,210-235`, `src/sysfs/usb.rs:25-342`, `src/sysfs/reader.rs:1-192`, `tests/fixture_builder.rs` (full), `tests/typec_pd_scenarios.rs` (full), `tests/cli_smoke.rs` (full), `tests/dbus_interface.rs:25-130`, `examples/decode_cable_vdo.rs:20-90`, `Cargo.toml`, `.github/workflows/ci.yml`, `src/lib.rs:1-60`
- Probes: `cargo +1.85 build --locked --all-features` (fails, output pasted); scratch resolver-3 copy (builds; tests green); fixture CLI run (no hwdb leak, color always on); `systemd-hwdb query usb:v046DpC31C`; dev-box `/sys` layout
- Upstream `~/projects/oss/whatcable` origin/main 32c85575: `PD/USBPDVDO.swift`, `PD/USBPDSOP.swift:99-173`, `Cable/CableClassification.swift`, `Output/TerminalFieldEncoder.swift`

### Secondary (MEDIUM confidence, official kernel sources via WebFetch)
- `include/linux/usb/pd_vdo.h`: Product VDO, PD 2.0 and PD 3.0 cable layouts, DFP defines, `PD_PRODUCT_PID`
- `Documentation/ABI/testing/sysfs-class-typec`: `usb_power_delivery_revision` (cable, Jan 2021), cable `type` values, identity files show 0 until available
- `Documentation/ABI/testing/sysfs-bus-typec`: altmode `active` (boolean), `svid`, `mode`
- `Documentation/driver-api/usb/typec.rst`: altmodes are not typec-class devices; partner modes live under `port0-partner/`
- `drivers/usb/typec/ucsi/ucsi.c`: cable `desc.active` from the PPM flag; cable `pd_revision` only for UCSI ≥ 2.1, major only; partner altmode `active` from GET_CURRENT_CAM

### Tertiary (LOW confidence)
- `insta` behavior (training knowledge)

## Metadata

**Confidence breakdown:**
- Harness design: HIGH. Renderer location, color behavior and hwdb isolation were all verified by reading the code and by probe.
- MSRV: HIGH. Reproduced and fixed in a scratch copy on 1.85.1.
- Decode rules: HIGH for bit positions (kernel header plus upstream agree). MEDIUM for the policy choices A4/A5/A7/A9, which are deviations or inferences.
- Altmode location bug: HIGH (kernel doc quote plus code read). There is no hardware to observe it on.
- Capture design: MEDIUM. The approach is grounded in the dev-box layout, but real Type-C trees are unverified here.

**Research date:** 2026-12-07
**Valid until:** 2027-01-06 (stable domain; recheck zbus MSRV if the lock is refreshed again)
