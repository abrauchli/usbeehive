---
phase: 07-display-and-displayport-lanes
plan: 04
subsystem: display
tags: [display, drm, edid, sysfs, devices6, devices5, topology, typec, golden, cli]

requires:
  - phase: 07-display-and-displayport-lanes
    provides: "07-01 TypeCAltMode dp_configuration / dp_hpd / dp_lanes(); 07-02/07-03 edid::parse, EdidInfo::top_mode()"
provides:
  - "usbeehive::display: LiveMode (+status_token, table 4.35 incl. not_live), DrmConnector, DisplayMode, DisplayInfo, split_connector_name, connector_type_token (table 4.36), summaries(displays, typec_ports)"
  - "Sysfs::drm_connectors / Sysfs::drm_dir: connected external connectors, EDID parsed and bytes dropped (D-06)"
  - "Category::Display, DeviceSummary.display, drm:<card-connector> ids, Snapshot.displays"
  - "CLI: Displays block after the USB tree, list entry, JSON display object (connector, connectorType, pnpId, edidVersion, monitorName, topMode, liveModeStatus, liveMode, typecPort, dpLanes)"
  - "Devices6 display section + Features 'display'; topology.via on joined displays; identity without device_class"
  - "Devices5 filters displays from ListDevices, SnapshotJson, DeviceCount, Refresh count and the added/removed/changed signal plan"
  - "topology::typec_port_for_display (link first, then the unambiguous DP heuristic)"
  - "usbeehived watches drm; spec table 4.35 row not_live"
affects: [07-05 display verdict (reads DisplayInfo.top_mode, live, dp_lanes; replaces live_mode_for_root's /sys branch with the KMS read)]

tech-stack:
  added: []
  patterns:
    - "Display summaries appended by the manager after the unchanged build_summaries (D-09)"
    - "Devices5 freeze by category filter (lists) and by id prefix drm: (signal plan, since removed ids have no summary)"

key-files:
  created:
    - src/display.rs
    - src/sysfs/drm.rs
    - src/dbus/v6/display.rs
    - tests/golden/display_hdmi_monitor.{tree.txt,list.txt,json,model.json}
    - tests/golden/display_dp_altmode_via_typec_link.{tree.txt,list.txt,json,model.json}
  modified:
    - src/lib.rs
    - src/summary/mod.rs
    - src/summary/usb.rs
    - src/summary/typec.rs
    - src/sysfs/mod.rs
    - src/sysfs/reader.rs
    - src/sysfs/manager.rs
    - src/output.rs
    - src/topology.rs
    - src/dbus/v6.rs
    - src/dbus/v6/identity.rs
    - src/dbus/v6/topology.rs
    - src/dbus/v5.rs
    - src/dbus/emit.rs
    - src/bin/usbeehived.rs
    - tests/fixture_builder.rs
    - tests/golden.rs
    - tests/dbus_v6_interface.rs
    - .planning/specs/DBUS-V6-DESIGN-SPEC.md
    - .planning/REQUIREMENTS.md

key-decisions:
  - "connector_type_token also maps eDP -> edp (spec table 4.36 lists it), although eDP connectors never become entries"
  - "The tree prints a bold 'Displays' heading before the monitors; the list view colors display headlines magenta"
  - "CLI JSON display object omits absent facts (no nulls); topMode.refreshHz is the raw f64, the text view rounds to 2 decimals"
  - "The join helper lives in a new 'Display joins' section of topology.rs as a free fn with fully qualified paths, so the shared import block is untouched; the old 'DRM joins' placeholder comment now points at it"
  - "Heuristic join requires a present displayport/configuration that is not USB (same as dp_entered_pin), plus hpd not low"
  - "live_mode_for_root (manager.rs, private): /sys -> FeatureDisabled, any other root -> NotLive (D-13a; root checked first)"

requirements-completed: [DISP-02]

coverage:
  - id: D1
    description: "Connector name parsing: external allowlist DP, HDMI-A, HDMI-B, DVI-D, DVI-I, VGA, USB; card/render/version nodes and internal/virtual/TV types skipped; table 4.36 tokens"
    requirement: DISP-02
    verification:
      - kind: unit
        ref: "src/display.rs#split_keeps_external_connectors, split_skips_nodes_and_internal_types, connector_type_tokens_follow_table_4_36"
        status: pass
    human_judgment: false
  - id: D2
    description: "Sysfs::drm_connectors keeps only connected external connectors, parses connector_id/enabled, resolves typec_connector, empty EDID gives None; injected EDID serial never reaches the snapshot"
    requirement: DISP-02
    verification:
      - kind: unit
        ref: "src/sysfs/drm.rs#keeps_only_connected_external_connectors, empty_edid_and_missing_attributes_give_none, injected_serial_never_reaches_the_snapshot"
        status: pass
    human_judgment: false
  - id: D3
    description: "HDMI monitor is a drm: entry in tree (after USB), list and JSON with name, PnP id, EDID version and top mode; eDP and disconnected connectors absent; model.json (Devices5 view) unchanged"
    requirement: DISP-02
    verification:
      - kind: integration
        ref: "tests/golden.rs#display_hdmi_monitor"
        status: pass
    human_judgment: false
  - id: D4
    description: "Devices6 display section keys and types, identity without device_class/vendor_id/product_id, Features lists display"
    requirement: DISP-02
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs#display_entry_has_identity_and_display_sections, features_lists_exactly_the_populated_sections_and_families; src/dbus/v6/display.rs#tests"
        status: pass
    human_judgment: false
  - id: D5
    description: "Devices5 frozen: ListDevices, SnapshotJson, DeviceCount and the signal plan exclude displays; tests/dbus_interface.rs unedited and green"
    requirement: DISP-02
    verification:
      - kind: integration
        ref: "tests/dbus_v6_interface.rs#devices5_ignores_displays; src/dbus/v5.rs#device_count_leaves_displays_out; src/dbus/emit.rs#plan_v5_skips_display_ids; tests/dbus_interface.rs"
        status: pass
    human_judgment: false
  - id: D6
    description: "Type-C join: link first, then one DP connector + exactly one entered DP port (hpd not low); joined display carries via typec:port0 and the port's lanes in CLI, JSON and Devices6 topology.via"
    requirement: DISP-02
    verification:
      - kind: unit
        ref: "src/topology.rs#display_join_tests; src/display.rs#joined_display_carries_via_and_lanes, unjoined_display_has_no_via"
        status: pass
      - kind: integration
        ref: "tests/golden.rs#display_dp_altmode_via_typec_link; tests/dbus_v6_interface.rs#display_on_typec_has_topology_via"
        status: pass
    human_judgment: false
  - id: D7
    description: "Real USB-C DP alt-mode monitor shows under Displays with 'Connected through' its port"
    verification: []
    human_judgment: true
    rationale: "This host has no Type-C class; the kernel typec_connector link needs ACPI _PLD pairing on real hardware"

actuals:
  tokens: 22110
  tasks: 3
  commits: 3
plan_head_before: 54c7079788a7545ccb6b00467174d452c85153b7
plan_head_after: 49074eba0769cac90e5c7b98f489a9fcc1d92443

duration: 20min
completed: 2026-12-08
status: complete
---

# Phase 7 Plan 04: External monitors as drm: display entries Summary

**Each connected external monitor is now its own `drm:card<N>-<connector>` entry (EDID name, PnP id, version, native top mode) in the CLI tree/list/JSON and Devices6's new `display` section, Devices5 stays byte-identical, the daemon watches `drm`, and a DP alt-mode monitor joins its Type-C port (link first, else the unambiguous heuristic) with `topology.via` and the port's lane count.**

## Performance

- **Duration:** about 20 min
- **Completed:** 2026-12-08T01:52Z
- **Tasks:** 3 (1 tracer)
- **Files:** 30 changed (3 new source files, 8 new golden views), 1,984 insertions

## Accomplishments
- `src/display.rs`: pure model and summaries; `src/sysfs/drm.rs` reader keeps only `EdidInfo` (D-06).
- Manager appends display summaries after the unchanged `build_summaries` (D-09); replayed trees read `not_live`, `/sys` reads `feature_disabled` until 07-05 adds KMS.
- CLI: "Displays" block after the USB tree and legend, labels "Connector", "Manufacturer code", "EDID version", "Top mode" (`3440×1440 at 99.98 Hz`), "Live mode", "Connected through"; JSON `display` object.
- Devices6 `display` section (9th builder), `display` in Features, `topology.via` for joined displays, no `device_class` on displays.
- Devices5: one private `devices5()` filter feeds ListDevices, SnapshotJson, DeviceCount and Refresh's count; `plan_v5` drops `drm:` ids. No Devices5 doc comment touched.
- Real-host smoke (read-only): `usbeehive` shows the Samsung LS34A650U on HDMI-A-1 with top mode 3440×1440 at 99.98 Hz, `liveModeStatus: feature_disabled`.

## Task Commits

1. **Task 1: HDMI monitor as a display entry in tree, list and JSON (tracer)** - `bd453ae` (feat)
2. **Task 2: Devices6 display section; Devices5 ignores displays; daemon watches drm** - `04e91e5` (feat)
3. **Task 3: DP alt-mode display joins its Type-C port** - `49074eb` (feat)

## Decisions Made
See `key-decisions` in the frontmatter. All are within the plan's discretion and reversible before 0.13.0 ships.

## Deviations from Plan

### Adjusted
**1. Task 3 commit also touches `src/dbus/v6/display.rs`** (its unit test calls `display::summaries`, whose signature gains `typec_ports` in Task 3). Not in the plan's Task 3 file list; one-line test change.

**2. DeviceCount and Refresh's count are pinned by a unit test in `src/dbus/v5.rs`** (`device_count_leaves_displays_out`), not in `tests/dbus_v6_interface.rs`: the zbus property method is private to the crate and `Refresh` needs a live signal emitter. Refresh uses the same `devices5()` filter. `devices5_ignores_displays` covers ListDevices and SnapshotJson from the integration side.

**3. `typec_port_for_display` uses fully qualified paths** instead of new `use` lines, so `src/topology.rs`'s import block (shared with Phase 5) is untouched. The stale "DRM joins" placeholder comment inside `impl Topology` was rewritten to point at the new section.

**4. Additive tests beyond the behavior list:** `live_mode_is_not_live_off_sys` (manager), `daemon_watches_usb_typec_and_drm` (usbeehived), `display_modes_render_in_words` (output), v6 display unit tests.

No auto-fixes were needed.

## Verification
- `cargo test`: 600 passed, 0 failed
- `cargo test --no-default-features`: 404 passed, 0 failed
- `cargo test --no-default-features --features dbus`: 667 passed, 0 failed
- `cargo fmt --all --check`; `cargo clippy --all-targets [--all-features | --no-default-features] -- -D warnings`; both `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps [--all-features]`: clean
- `scripts/dbus-smoke.sh`: OK (Devices5 + Devices6 served, Generation 1)
- `git diff 54c7079 HEAD -- tests/golden` lists only the 8 new `display_*` files; `tests/dbus_interface.rs` unchanged vs `4b4c409`; `Cargo.toml` / `Cargo.lock` unchanged

## Pending Human UAT
- On a machine with USB-C DisplayPort alt mode: `usbeehive` shows the monitor under "Displays" with "Connected through: typec:portN" and the port's "DisplayPort lanes". Not blocking. (Whether the kernel `typec_connector` link exists depends on firmware `_PLD`; without it, only the single-DP-connector heuristic joins.)

## Notes for 07-05
- `live_mode_for_root` in `src/sysfs/manager.rs` is the seam for the KMS read: keep the non-`/sys` check first.
- The state fingerprint (`state_fingerprint_with`) does not cover `display.*` keys, so a live-mode change fires no Devices5/Devices6 `changed`; Devices5 never sees displays anyway, and the display verdict will reach Devices6 through verdict transitions.
- CHANGELOG entries (display entries, `Category::Display`, `DeviceSummary.display`, `Snapshot.displays`, Devices6 `display`) are left for 07-05 per the phase plan.

## Self-Check: PASSED
- Created files exist; commits bd453ae, 04e91e5, 49074eb are ancestors of HEAD; every acceptance grep of the three tasks returns >= 1.
