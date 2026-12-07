# Phase 2: Devices6 interface design - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** `--auto` (decisions inferred from planning artifacts, usbeehive `src/dbus.rs`, CHANGELOG Devices1-5 history, the three `DBUS-*-SPEC.md` files and the usbee source; every decision here is `(inferred)` unless it restates a user direction)

<domain>
## Phase Boundary

Paper design only. Output is two specs under `.planning/specs/`: `DBUS-V6-DESIGN-SPEC.md` (wire contract, key/type/since table, verdict envelope, signals, semantic-change ledger, serving decision) and `DBUS-V6-CONSUMER-SPEC.md` (what usbee changes and can delete, v5/v6 transition). No edits to `src/`, `tests/` (Phase 1 owns them in parallel) and none to the usbee repo (read only). The user allowed the interface bump and wants other wire warts fixed in the same bump with an extensible shape so future fields never force Devices7.

</domain>

<decisions>
## Implementation Decisions

### Wire shape
- **D-01:** Interface `org.usbeehive.Devices6` on the unchanged bus name `org.usbeehive.Devices` and path `/org/usbeehive/Devices`. — **Reversibility:** one-way — a published wire contract usbee compiles against.
- **D-02:** An entry is a small frozen typed core plus extensible sections: `(ssssssa{sv})` = `id, category, status, headline, subtitle, icon, sections`. The core never gains a field. `sections` maps a section name to a `v` holding an `a{sv}` of facts. Every other fact lives in a section. — **Reversibility:** one-way — the core signature is the one thing that can force a Devices7.
- **D-03:** Sections: `identity` (device_class, device_subclass, vendor, product, vendor_id, product_id, vendor_source, driver, serial, mount, product_db, xid), `link` (negotiated and BOS capability facts, usb_version, TB/USB4 link), `topology` (parent_id, via, hub_depth_raw, hub_depth_external, port/companion/connect_type, hub occupancy and budget, usb_device/typec cross refs), `power` (requested/sourcing/contract mW, role, source, PDO list as `aa{sv}`), `typec` (port_number, roles, orientation, pd_revision, transport flags active vs advertised, altmodes, DP lanes), `cable`, `trust`, `battery`, `network`, `display`, `kernel` (quirks as `as`), `verdicts`, `sources`.
- **D-04:** Value typing rules: only `s b u i d as aa{sv} a{sv}` (no 64-bit, no `ay`: GJS unpack hazards); units in key suffixes (`_mbps`, `_mw`, `_ma`, `_mv`); numbers are numbers and flags are booleans (no `"true"` strings, no stringified ints); absence means unknown, never zero, never `-1`, never `""`. A published key never changes type or meaning; an unknown key or section is ignored by clients; enum values are additive with an `unknown` fallback.
- **D-05:** Enum wire tokens become explicit `lower_snake_case` tables instead of Rust `Debug` names (`UsbDevice` becomes `usb_device`, `AtCapability` becomes `at_capability`), so renaming a Rust variant can no longer change the wire silently. — **Reversibility:** costly — every consumer string compare changes once, in this bump.
- **D-06:** Properties on the interface: `Version` s, `DeviceCount` u, plus new `SchemaVersion` u (additive-revision counter, 1 at 0.13.0), `Generation` u (monotonic snapshot counter) and `Features` as (section and capability names the daemon populates). Methods: `ListDevices() -> a(ssssssa{sv})`, `GetDevice(s) -> (ssssssa{sv})`, `Refresh() -> u`, `SnapshotJson() -> s` (mirrors CLI `--json`, not the wire contract). `ListPorts` and `Diagnose` are dropped (usbee declares both and calls neither; `Diagnose` is subsumed by the verdicts section).
- **D-07:** Pure `a{sv}` for the whole entry was rejected (a typed core keeps `introspect`/`busctl` output readable and gives unpackers one fixed prefix); positional growth was rejected (it caused Devices2-5).

### Verdict envelope
- **D-08:** One generic verdict, in the `verdicts` section as `aa{sv}` (one per family per entry): `family` s, `code` s, `severity` s (`info|notice|warning`), `culprit` s (`none|host|cable|device|hub|charger|sink|battery|adapter|monitor|unknown`), `summary` s, `detail` s (advisory English only; clients may compose their own from `code` and `facts`; the daemon stops embedding remedies), `facts` a{sv} (typed numbers behind the verdict, e.g. both rates), `since_generation` u. Families: `charging`, `data_rate`, `data_link`, `cable_trust`, `network`, `display`, `fault`, `hub_power`. A `warning` is the only severity that deserves a notification. Replaces `charging_diag (bsssb)` and the `usb_link_verdict`/`usb_link_degraded` properties and `Diagnose`. (`hub_power` moves the over-budget comparison usbee derives client-side into the daemon: inferred, flagged to the user.)
- **D-09:** Verdict codes carry over the existing vocabulary in lower_snake_case: charging `no_charger|charger_limit|cable_limit|cable_no_emarker|device_limit|sink_limit|fine` plus the Phase 4 battery codes; data_rate `at_capability|below_capability|degraded`; data_link `cable_limit|host_limit|device_limit|hub_limit|degraded|unknown_cable|cable_contradicts_active|blocked_by_security|host_to_host`; network `usb_link_limits|below_adapter_maximum`. Phases 4-8 add codes, never new shapes.

### Signals
- **D-10:** Replace the three entry signals and the two verdict pairs with two signals. `VerdictChanged(s id, s family, s change, a{sv} verdict)`: `change` is `raised|updated|cleared`, emitted for any severity transition; it is keyed on the string id for every family (charging stops using the port number; the port number is a `typec` fact). `DevicesChanged(u generation, s kind, s root_id, a(ss) members, a{sv} detail)`: `kind` is `added|removed|changed|reconnected`; one event per dock/group per settle window; `members` carries `(id, headline)` so Removed no longer needs a pre-removal store lookup; `detail` keys `notable` b (false for hardwired devices and suspend/resume re-enumeration, which usbee currently filters itself), `previous_ids` as for `reconnected`, `reason` s. Fault hints are verdicts of family `fault`, raised only (they clear with the connection).
- **D-11:** The daemon never replays existing verdicts on start; the baseline is in `ListDevices`. Clients refetch on `DevicesChanged` when `generation` exceeds the one they hold; `Generation` is also readable. — **Reversibility:** costly — replay behavior is a client assumption.

### Serving and transition
- **D-12:** `usbeehived` 0.13.0 serves Devices5 and Devices6 side by side on the one object path, both fed the corrected values (PID, 240 W, DFP Host, active-only transport flags, hub-aware advice). Devices5 signatures stay byte-identical, gain no keys beyond the bug-fix value changes, its tests stay frozen. Devices5 is annotated deprecated in introspection. Earliest removal: usbeehive 0.14.0, and only after usbee has shipped its Devices6 release (the user decides the date). Old usbee keeps working against 0.13.0 through Devices5 (its generation probe only triggers when `Version` is unreadable), so usbee needs no dual-interface code: it switches to Devices6 outright and raises its minimum daemon to 0.13.0. — **Reversibility:** one-way — removal of Devices5 breaks installed usbee.
- **D-13:** The CHANGELOG semantic-change ledger (Phase 9 writes it, this phase specifies it): PID instead of bcdDevice, 240 W/EPR cap, DFP product type 2 = Host, active-only transport flags (advertised under its own key), reserved speed/current values, hub-limited advice, plus the Devices6-only renames (`power_in_mw` becomes `requested_mw`, etc.). Each entry: old meaning, new meaning, how Devices5 and Devices6 carry it.

### Topology and docks
- **D-14:** Publish `topology.parent_id` (the parent hub's id) and `topology.via` (the Type-C port id or Thunderbolt router that a separate xHCI tree hangs off, when resolvable) so grouping and hub chains need no id-string parsing. A Thunderbolt dock with its own xHCI is a separate USB tree: its root hub has no `parent_id` and carries `via`. `hub_depth_raw` counts hub ancestors excluding the root hub; `hub_depth_external` excludes hubs built into the host. Exact derivation is Phase 3 research.

### Consumer spec (usbee)
- **D-15:** `DBUS-V6-CONSUMER-SPEC.md` cites usbee `notifier.js`, `notify-policy.js`, `dbus-client.js`, `device-store.js`, `link-verdict.js`, `property-policy.js`, `popover.js`. It lists deletions: client debounce in `_scheduleRefresh`, `kindOf()`/hardwired gate and pre-removal headline lookup, the 2.5 s suppression window (inferred), `deriveConnectorHint`/`PEER_STATES_KNOWN` and the SuperSpeed/HighSpeed constants, `usb_link_degraded` belt-and-braces, `hasLinkIssue` hub over-budget derivation, `intProp` string parsing, tuple-index unpacking, the two separate Capability/DataRate notification paths and mute lists (unify as `verdict-mutes`, with a GSettings migration from `port-mutes`/`data-rate-mutes`). It covers `recursiveUnpack()` (a{sv} values arrive as boxed `GLib.Variant`s; unpack each section once at the store boundary), hub depth, Thunderbolt docks with their own xHCI, and the old-key to new-key map for every `property-policy.js` and `label-table.js` key.

### Claude's Discretion
- Exact section/key names beyond those above, the full key/type/since table layout, and the introspection XML text, provided D-02 to D-06 hold.
- Whether the design spec embeds the proposed `dbus-iface.xml` (recommended, usbee byte-compares its copy).

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Project
- `.planning/ROADMAP.md` Phase 2 success criteria 1-5; `.planning/REQUIREMENTS.md` WIRE-01..03
- `.planning/specs/WHATCABLE-SYNC.md` section "D-Bus interface revision (user direction, 2026-12-07)"; the same file lists every wire change B1-B14

### Current wire
- `src/dbus.rs` (read only; Phase 1 owns `src/`), `src/bin/usbeehived.rs` (signal emission, 500 ms refresh loop), `CHANGELOG.md` (Devices1 to Devices5 history)
- `.planning/specs/DBUS-BOS-CONSUMER-SPEC.md`, `DBUS-FURTHER-SPEC.md`, `DBUS-TRIM-CONSUMER-SPEC.md` (existing key vocabulary and false-positive rules)

### Consumer (read only; do not modify)
- `/home/blk/projects/oss/usbee/CLAUDE.md` (project rules; "heavy lifting belongs in usbeehive")
- `/home/blk/projects/oss/usbee/usbee@bitcreed.us/dbus-iface.xml`, `src/dbus-client.js`, `src/notifier.js`, `src/notify-policy.js`, `src/device-store.js`, `src/link-verdict.js`, `src/property-policy.js`, `src/label-table.js`, `src/popover.js`, `src/daemon-status.js`, `schemas/org.gnome.shell.extensions.usbee.gschema.xml`

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `DeviceEntry`, `PowerEntry`, `DiagnosticEntry`, `PdoEntry` in `src/dbus.rs`: the v5 types that stay frozen; the v6 types are new, built from `DeviceSummary`.
- `SnapshotDiff` (`added/removed/changed/newly_degraded/resolved/newly_rate_degraded/rate_restored`) already separates the transitions v6 signals report.

### Established Patterns
- Additive `properties` keys without a bump (0.10.x-0.12.x) produced the sprawl: about 45 flat string keys with dotted pseudo-namespaces; flag keys present only when true.
- usbee refuses unknown enum values by collapsing to null and gates by daemon `Version`.

### Integration Points
- Phase 3 builds the Devices6 skeleton to this spec; Phases 4-8 add their family under it; Phase 9 writes the CHANGELOG ledger from D-13.

</code_context>

<specifics>
## Specific Ideas

No specific requirements beyond the user direction in `WHATCABLE-SYNC.md`: fix awkward wire shapes while bumping, keep it additive-friendly, let the daemon own grouping and verdict logic.

</specifics>

<deferred>
## Deferred Ideas

- Pushing a daemon-side `tier` hint (default/technical/hidden) per key so usbee's `property-policy.js` tier sets disappear: nice, not required; note in the consumer spec as a follow-up.
- A hub-depth over-limit verdict (USB tier limit): out of milestone scope.

</deferred>

---

*Phase: 02-devices6-interface-design*
*Context gathered: 2026-12-07*
