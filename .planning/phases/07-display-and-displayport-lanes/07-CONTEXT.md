# Phase 7: Display and DisplayPort lanes - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** `--auto` (unattended; every decision below is inferred from planning artifacts and marked so)

<domain>
## Phase Boundary

Type-C ports report the DisplayPort lane count from the bracketed pin assignment (LINK-09). External monitors become their own `drm:` entries with EDID facts parsed by pure `src/edid/` parsers (DISP-01, DISP-02). A `display` verdict compares the EDID top mode with the live KMS mode when the optional `drm` feature and seat access allow it, else reads `unknown_mode` (DISP-03). Link rate and DSC stay unknown. No display verdict names the cable unless proven. Output reaches CLI text, CLI JSON and Devices6.

</domain>

<decisions>
## Implementation Decisions

### Lane count (LINK-09)
- **D-01:** `TypeCAltMode` gains `dp_pin_assignment: Option<String>` (the bracketed pin from `<altmode>/displayport/pin_assignment`, read via `reader::read_bracketed`) and `dp_configuration: Option<String>`; read only for SVID 0xFF01. (inferred: additive field, literals in tests are fixed in the same commit)
- **D-02:** Lanes derive only from an ACTIVE DP altmode: pin C or E = 4, D = 2; A, B (deprecated) and F (reserved) = no lane count. Advertised-only or no bracketed pin = no `typec.dp_lanes`. Properties `typec.dp_lanes`-style keys: summary property `transport.dp_lanes` (u32 text) and `transport.dp_pin_assignment` (lowercase token); Devices6 `typec.dp_lanes` (`u`) and `typec.dp_pin_assignment` (`s`, table 4.40).

### EDID parsers (DISP-01)
- **D-03:** Port from upstream whatcable (`EDIDBaseBlockParser`, `EDIDCTAParser`, `EDIDDisplayIDParser` plus its timing decoders, `EDIDTimingFormulas`, `EDIDEstablishedTimings`, `EDIDBlockWalker`, timing tables) into `src/edid/` as pure, always-compiled modules (no feature gate). Each ported file keeps an attribution header (WhatCable, MIT; edid-decode, MIT, v4l-utils) and `THIRD_PARTY_NOTICES.md` gets the edid-decode entry copied in form from upstream's. `EDIDVTBParser`, pixel-encoding and the macOS IOKit-specific files are not ported. (inferred: ROADMAP note left the port scope open; research-confirmed minimum for "top mode" and "name")
- **D-04:** Parsers never panic: every index goes through checked slicing, short/truncated/over-long input returns a best-effort `EdidInfo` or an error value, bad checksum is a recorded flag not a failure. Fuzz-style tests: every prefix length of the real fixtures, random bytes, 0xFF fill, oversized extension counts.
- **D-05:** "Top mode" = highest pixel count, ties broken by refresh, across base-block detailed timings, CTA detailed timings and VICs, DisplayID timings. Estabished/standard timings count too. Exposed as `max_width_px`, `max_height_px`, `max_refresh_hz`.
- **D-06:** EDID serial number and the descriptor serial string are parsed to nothing the model stores or prints (T-02-02). Test fixtures are real EDIDs from this host's `/sys/class/drm/*/edid` with serial bytes (ID serial 12..16 and any 0xFF descriptor) zeroed and checksum fixed.

### DRM reader and entries (DISP-02)
- **D-07:** `src/sysfs/drm.rs` reads `/sys/class/drm/card*-*` (skip entries without `-`; skip `Writer`/render nodes): `status`, `enabled`, raw `edid`, `connector_id`, `modes`. Only `status == connected` connectors become `display` entries (category `display`, id `drm:<connector name>` e.g. `drm:card1-DP-1`). Internal panels (`eDP`, `LVDS`, `DSI`) are excluded: "external monitors" per U-04.
- **D-08:** `Category::Display` is added. Devices5 is frozen: the Devices5 list/get/signals filter out `Display` entries so its output and `tests/dbus_interface.rs` are unchanged. CLI tree lists display entries after USB; `--list`, `--json` include them.
- **D-09:** `Snapshot` gets `displays: Vec<DrmConnector>` (raw), filled by the manager from the sysfs handle, and `build_summaries` stays unchanged: display summaries are appended by a new `display::summaries(...)` call in the manager so other phases' edits to `build_summaries` do not collide. (inferred)
- **D-10:** Join to Type-C (`topology.via`): a display joins a Type-C port only when unambiguous: the connector is `DP` type, and exactly one port has DP altmode active and exactly one connected non-eDP DP connector exists; or sysfs gives a direct link. Otherwise no `via`. Kept in a separate `Topology` section from Phase 5's TB tree. (inferred; research should look for a kernel sysfs link first)
- **D-11:** `DAEMON_SUBSYSTEMS` gains `drm` (one entry).

### Verdict (DISP-03)
- **D-12:** `drm` Cargo feature (off by default, implied by none) = `dep:libc` plus `sysfs`. The live mode is read with raw KMS ioctls (`GETCONNECTOR`, `GETENCODER`, `GETCRTC`) on `/dev/dri/cardN` opened read/write; no new crate (MSRV 1.85 risk). Unsafe is allowed locally in that one module, as in `watch`. A refused open gives `not_permitted`, no CRTC gives `not_driven`, success `read`, feature absent `feature_disabled` (table 4.35). Under `--sysfs-root` (non-`/sys` root) the live read is never attempted. (inferred)
- **D-13:** Verdict logic: no EDID top mode or live mode not `read` -> `unknown_mode` (info). Live mode >= top mode (pixels, refresh within 1 Hz) -> `fine` (not published, as the other families' Fine). Live below top mode -> `adapter_limit` (culprit `adapter`) only when the DP alt-mode lane count is known to be 2 AND the top mode's uncompressed 8 bpc bandwidth exceeds 2 lanes at HBR3; otherwise `below_monitor_maximum` (culprit `unknown`). Wording hedged ("may", "reads"), never "cable". Link rate and DSC never read; `unknown` facts omitted. (inferred thresholds)
- **D-14:** Verdict is derived on demand from typed fields on `DeviceSummary` (a new `display: Option<DisplayInfo>` typed field), like the other families; one `PRODUCERS` line and `verdict:display` + `display` in `FEATURES`.

### Output
- **D-15:** CLI text shows monitor name, connector, top mode, live mode (when read) and lane count on the Type-C port line, with `output.rs` labels one per property. Goldens regenerate only for new fixture scenarios plus intended diffs.
- **D-16:** Devices6 `display` section per spec rows 1089-1099 (`display.connector`, `connector_type`, `pnp_id`, `edid_version`, `max_*`, `live_*`, `live_mode_status`); product name from the EDID monitor-name descriptor in `identity.product` (untrusted text).

### Amendments after research (inferred, 2026-12-07; supersede the numbered decision they name)
- **D-05a (supersedes D-05):** top mode = highest pixel count among modes with the monitor's native picture size (the base-block preferred timing's aspect/native area); modes the monitor only accepts in YCbCr 4:2:0 and pure scaled TV formats are excluded. Rationale: on this host's 3440x1440 monitor, plain max-pixels picks 3840x2160, a scaled TV mode. Research 07-RESEARCH.md has the rule.
- **D-13a (amends D-13):** `fine` is published at `info` like the spec 7.2 table and the charging `fine` (not suppressed). `--sysfs-root` replay and no-feature builds give `unknown_mode`; the live status for a replayed tree is the new token `not_live` (spec table 4.35 addition) and is checked BEFORE the `drm` feature so goldens are identical with and without the feature.
- **D-10a (amends D-10):** the join first follows the kernel's `typec_connector` symlink in the connector directory (and `drm_connector` in the port directory); the unambiguous heuristic applies only when no link exists.
- **D-12a (amends D-12):** use `libc::_IOWR` (raise the libc floor as research says), drop DRM master right after opening, never call GETCONNECTOR with a zero mode count. CI and the AGENTS.md release gate add `cargo test --features drm` (and clippy with it).
- **D-02a:** a lane count needs the DP altmode active AND configuration not `[USB]`; the bracketed pin alone is not enough.

### Claude's Discretion
Internal struct names, test layout, error type of the parsers, exact bandwidth formula constants.

</decisions>

<canonical_refs>
## Canonical References

- `.planning/specs/DBUS-V6-DESIGN-SPEC.md` - user decisions block (U-04), tables 4.35, 4.36, 4.40, key table rows `display.*`, `typec.dp_*`, verdict `display` codes (7.2), Phase 7 section
- `.planning/REQUIREMENTS.md` - LINK-09, DISP-01..03
- `.planning/ROADMAP.md` - Phase 7 success criteria
- `.planning/phases/03-model-refactor-and-devices6-skeleton/03-10-SUMMARY.md` - file-touch map
- `AGENTS.md` - "Adding a Devices6 section or verdict family" recipe, release gate
- Upstream parsers: `git -C /home/blk/projects/oss/whatcable show origin/main:Sources/WhatCableCore/Display/<file>` and its `THIRD_PARTY_NOTICES.md`

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `src/sysfs/reader.rs` helpers (`read_attr`, `read_bracketed`, `read_hex`); `src/sysfs/typec.rs::read_altmodes`
- `src/verdict.rs` `PRODUCERS`/`Family::Display` already present; `src/dbus/v6.rs` `SECTION_BUILDERS`/`FEATURES`; `src/dbus/v6/typec.rs` (DP keys already there)
- `tests/fixture_builder.rs` for fixture trees

### Established Patterns
- Token fns: unmapped -> `unknown`, absent -> no key. Summary carries machine keys, `output.rs` owns English.
- Snapshot diff keyed by summary id; verdict fingerprints derived on demand.

### Integration Points
- `src/sysfs/manager.rs` refresh and `Snapshot`; `src/topology.rs` (own DRM section); `src/summary/typec.rs` (one call for lanes); `src/dbus/v5.rs` filter.

</code_context>

<specifics>
## Specific Ideas

This host has a real Samsung monitor (PnP `SAM`) on `card1-HDMI-A-1` for read-only sanity checks and zeroed-serial fixtures. Live KMS read works via the `video`-group ACL on `/dev/dri/card1` when the session has seat access.

</specifics>

<deferred>
## Deferred Ideas

- Capturing EDIDs in `--capture-sysfs` (needs serial scrubbing inside the EDID); until then replay fixtures are hand-built.
- DP link rate and DSC (debugfs/DPCD, root).
- VTB/pixel-encoding EDID extras.

</deferred>

---

*Phase: 7-Display and DisplayPort lanes*
*Context gathered: 2026-12-07*
