# Devices6 consumer spec: usbee

> 2026-12-07. Phase 2 deliverable for WIRE-03. Written from the usbee source
> at commit `63a2b20` (`chore: release v2.11.0`, the HEAD of
> `/home/blk/projects/oss/usbee` when this spec was written; read only,
> nothing there was edited or run). Companion of
> `.planning/specs/DBUS-V6-DESIGN-SPEC.md`, which defines every key, token,
> verdict family, code and signal named here; section references of the form
> "design 8.2" point into it. The changes described here belong to usbee's
> own GSD project (REQUIREMENTS FUT-04); usbeehive ships none of them.
> Convention: `(inferred)` marks a choice made while writing this spec that no
> D-XX decision in `02-CONTEXT.md` fixes. Devices6 keys are named in the
> `section.key` form of design section 5; verdicts by family and code
> (`charging` / `cable_limit`).

## 1. Sources read

Every usbee file below was read at `63a2b20`. File paths are relative to
`usbee@bitcreed.us/` unless they start with `tests/` or name the repo root.

| File | Functions and constants read | What this spec takes from it |
|---|---|---|
| `CLAUDE.md` (repo root) | Constraints: "Heavy lifting belongs in `usbeehive`", "every user-visible string must go through gettext", the architecture rule (all USB knowledge via D-Bus), "What NOT to Use" (string concatenation for user-visible strings) | Why usbee deletes derivations the daemon now owns (section 3), and why notification text is composed in usbee under gettext from `code` and `facts` rather than shown from the daemon's English (section 2, item 7) |
| `src/dbus-client.js` | `BUS_NAME`, `OBJECT_PATH`, `INTERFACE_NAME`, `IFACE_XML`, `UsbeehiveProxy` (`Gio.DBusProxy.makeProxyWrapper`), `kindOf()`, `DBusClient._onAppeared` and its seven `connectSignal` handlers (`DeviceAdded`, `DeviceRemoved`, `DeviceChanged`, `CapabilityDegraded`, `CapabilityRestored`, `DataRateDegraded`, `DataRateRestored`) including the pre-removal headline lookup in the `DeviceRemoved` and `DataRateDegraded` handlers, `_applyVersionGate`, `_probeInterfaceGeneration`, `_onProxyOwnerChanged`, `_onProxyOwnerAcquired`, `_scheduleRefresh` (150 ms trailing debounce), `_onVanished`, `_snapshotImmediate` (`ListDevicesRemote`) | The proxy and signal changes (section 2, items 1-2, 4-6), the debounce, `kindOf()` and pre-removal lookup deletions (section 3), the unpacking call sites (section 5) |
| `src/notifier.js` | `SUPPRESSION_WINDOW_US`, `Notifier.onDaemonAppeared`, `onDaemonVanished`, `onCapabilityDegraded`, `onCapabilityRestored`, `onDataRateDegraded`, `onDataRateRestored`, `onDeviceAdded`, `onDeviceRemoved`, `_emitDeviceChange`, `_emitDegraded`, `_emitDataRateDegraded`, `_muteById`, `_addActions`, `_muteByPort`, the `_notifications` map keyed on an int port number or a string id | The single VerdictChanged notification path, its (`id`, family) key and the suppression-window deletion (sections 2 and 3); the existing plain-text discipline (T-02-07) |
| `src/notify-policy.js` | `dataRateMuteEntries`, `isDataRateMuted`, `withDataRateMute`, `withoutDataRateMute`, `shouldToastDeviceChange` (scope gate, the `connectType === 'hardwired'` rule, the `'TypeCPort'`, `'Phone'`, `'Storage'` compares) | The hardwired-gate deletion and the token switch (sections 2 and 3); the mute helpers that become one `verdict-mutes` list |
| `src/device-store.js` | `unpackDeviceEntry` (21 tuple positions, nested `(uuus)`, `(bsssb)`, `(usuuuub)`), `formatWatts`, `formatVolts`, `formatAmps`, `deriveTileText` (Tiers 0-4: `charging_diag`, `power_in_mw`, `power_out_mw`, `contract_mw`, `power_role`, `port_number`, `'TypeCPort'`, `'Charging'`, `'Sourcing'`, `'Empty'`), `deriveSubtitle`, `hasIssue`, `DeviceStore.setDevices`, `tileText` | The store boundary where sections are unpacked once (sections 2 and 5), the tile's use of the charging verdict and power keys (section 4) |
| `src/link-verdict.js` | `KNOWN_VERDICTS`, `PEER_STATES_KNOWN`, `SUPERSPEED_MBPS`, `HIGHSPEED_MBPS`, `VERDICT_STYLE_SUFFIXES`, `propsOf`, `isBuiltInDevice`, `formatRate`, `formatCapabilityBrand`, `verdictStyleClass`, `verdictTileStyleClass`, `verdictTileStyleClasses`, `intProp`, `deriveLinkInfo` (including the `usb_link_degraded` belt-and-braces `isWarning`), `deriveShowCapability`, `deriveConnectorHint`, `deriveHubInfo`, `deriveAltMode`, `resolveHeadline`, `formatUsbId`, `usbIdRowText`, `maxPdoIndex`, `hasLinkIssue`, `deriveCapabilityTile` | The link-verdict and hub-budget deletions (section 3), the ledger readers (section 4), hub depth (section 6) |
| `src/property-policy.js` | `HIDDEN_KEYS`, `DEDICATED_KEYS`, `GATED_KEYS`, `KNOWN_KEYS`, `propertyTier`, `shouldRenderProperty`, `isTechnicalKey` | Which tier each Devices5 key renders in, hence what each ledger change does to the popover (section 4); the full key map is section 8 (plan 02-04) |
| `src/label-table.js` | `LABEL_SPECS`, `LABELLED_KEYS`, `labelForKey`, `UNIT_BY_KEY`, `valueTable` (`port.connect_type`, `power.source`, `usb_altmode_state`), `flagValueTable` (`cable.no_emarker`, `usb_bos_suppressed`), `formatValueForKey` | The verbatim value rendering that ledger changes reach (section 4); the full key map is section 8 (plan 02-04) |
| `src/popover.js` | `readFilterFlags`, `visibleDevices` (`'TypeCPort'`, `'Empty'`, `'Hub'` compares), `buildDeviceRow`, `populateDeviceRowMenu` (Summary row from `subtitle`, USB ID row, charging rows, cable-trust row, property loop, `charger_max` suppression, `primary_driver === ''` row, `device_subclass` row), `buildLinkBlock`, `connectorHintText`, `buildHubBlock`, `buildAltModeBlock`, `buildTransportPillStrip`, `buildPdoListBlock`, `buildPropertyRow` (labels set through `.text`, never markup) | Where each ledger key is rendered (section 4), the plain-text rule (section 2, item 10), hub rows (section 6) |
| `src/daemon-status.js` | `MIN_USBEEHIVE_VERSION` (`'0.10.0'`), `IFACE_GENERATION` (`5`), `DaemonState`, `isAwaitingFirstSnapshot`, `isVersionAtLeast` | The version-gate change (section 2, item 9) |
| `src/tile.js` | The `store.connect('changed')` handler that copies `store.tileText` (`deriveTileText`) into the toggle's title and subtitle, `_applyVerdictClass` with `verdictTileStyleClasses()` | That the tile consumes only `deriveTileText` tokens, so the tile changes live in `device-store.js` and `link-verdict.js` (sections 2 and 4) |
| `src/device-icon.js` | `DEVICE_CLASS_ICON` (19 Devices5 `DeviceClass` names), `iconForDevice` (`'TypeCPort'` shortcut) | A token-compare site the plan did not list (section 2, item 8) |
| `dbus-iface.xml` | The single `org.usbeehive.Devices5` interface element (byte-compared against `IFACE_XML` by usbee's tests) | Section 2, item 1; the replacement XML is section 9.4 (plan 02-04) |
| `schemas/org.gnome.shell.extensions.usbee.gschema.xml` | Keys `port-mutes` (`as`, stringified port numbers), `data-rate-mutes` (`a(ss)`, id and headline pairs), `device-change-notify-scope` (`all`, `power`, `off`) | The two mute lists that unify as `verdict-mutes` (section 3); the migration is section 9.2 (plan 02-04) |
| `prefs.js` | The muted-rows builder reading `port-mutes` and `data-rate-mutes`, its `GLib.markup_escape_text` use | The mute lists have a second reader, in the preferences process (section 3) |
| `tests/dbus-client.test.js` | The proxy double (`ListDevicesRemote`, `connectSignal` recorder) and the source-grep checks for `connectSignal('DeviceChanged'`, `connectSignal('DataRateDegraded'`, `connectSignal('DataRateRestored'` | The signal-set change breaks these assertions on purpose (section 2, item 2; test impact is section 9.3, plan 02-04) |

Searches run over `src/`, `prefs.js` and `extension.js` to establish what
usbee does not read: `SnapshotJson` (comments only: usbee dropped its
client-side declaration in quick task 260915-ib9), `decode_warning`,
`cable\.vpd`, `max_vbus` (no hits), `RefreshRemote|DiagnoseRemote|ListPortsRemote`
(no hits: `Refresh` and `Diagnose` are declared and never called, `ListPorts`
likewise), `recursiveUnpack` (no hits), `usb:` and bus-port string parsing
(comments only, section 6).

## 2. What usbee must change

Per D-15, with the consumer side of D-10, D-11 and D-12. Each item names the
usbee file and function it touches. usbee switches to Devices6 outright: no
dual-interface code (D-12, design section 10).

1. **Proxy moves to `org.usbeehive.Devices6`.** `src/dbus-client.js`:
   `INTERFACE_NAME` becomes `org.usbeehive.Devices6`; `BUS_NAME`
   (`org.usbeehive.Devices`) and `OBJECT_PATH` (`/org/usbeehive/Devices`)
   stay (D-01). `IFACE_XML` and `dbus-iface.xml` are replaced by the Devices6
   element of design section 11 (the exact usbee copy is section 9.4, plan
   02-04). `ListPorts` and `Diagnose` are no longer declared (D-06; usbee
   never called either). `Refresh` now returns the `Generation` (`u`), not
   the entry count; usbee declares it but calls it nowhere, so only the
   argument name changes.
2. **Seven signal subscriptions become two.** In `DBusClient._onAppeared`,
   the `connectSignal` calls for `DeviceAdded`, `DeviceRemoved`,
   `DeviceChanged`, `CapabilityDegraded`, `CapabilityRestored`,
   `DataRateDegraded` and `DataRateRestored` are replaced by one
   `connectSignal('VerdictChanged', ...)` with arguments
   `[id, family, change, verdict]` and one `connectSignal('DevicesChanged', ...)`
   with arguments `[generation, kind, rootId, members, detail]` (design 8.1,
   8.2, 8.3). Both are registered with `this._registry.addProxySignal` as
   today. `verdict` and `detail` arrive as objects of boxed `GLib.Variant`s
   and are unpacked in the handler (section 5).
3. **The store reads the core plus sections.** `src/device-store.js`
   `unpackDeviceEntry` destructures the six core strings `id`, `category`,
   `status`, `headline`, `subtitle`, `icon` and unpacks the `sections`
   dictionary once (section 5) into `device.sections`, so every reader asks
   for `device.sections.power?.requested_mw` (the key `power.requested_mw`)
   instead of a tuple position or a `properties` pair. `propsOf()` and every
   `props.get(...)` call in `link-verdict.js` and `popover.js` read the
   section key named in design 6.2 instead (the per-key map is section 8,
   plan 02-04).
4. **`GetDevice` fetches one entry.** `GetDevice(s) -> (ssssssa{sv})` (design
   2.3) is available when usbee wants current facts for one id without a full
   `ListDevices`, for example to refresh the facts of an entry named in a
   `VerdictChanged` (design 8.1 says a change of `facts` alone does not fire).
   An unknown id is the D-Bus error `org.usbeehive.Error.NoSuchDevice`; the
   callback treats it as "entry gone" and logs nothing (inferred).
5. **Refetch only on a newer generation (D-11).** `DBusClient` holds the
   generation of its last snapshot. On `DevicesChanged` it calls
   `_snapshotImmediate()` only when `generation` exceeds the held value, then
   holds `generation`; an event at or below it is already covered and
   ignored (design 8.2). Every event of one daemon refresh carries the same
   generation, so a burst costs one `ListDevices`. On daemon appearance
   (`_onAppeared` and `_onProxyOwnerAcquired`, the `NameOwnerChanged` path)
   the held generation resets to `0` and usbee fetches unconditionally, as
   today. usbee must not read the held value from the proxy's cached
   `Generation` property: design 8.2 publishes it without
   `PropertiesChanged`, so the cache goes stale (inferred); the
   `DevicesChanged` argument is the source. On `VerdictChanged`, usbee
   replaces (`raised`, `updated`) or removes (`cleared`) the family's verdict
   on the stored entry in place and emits `changed`, with no `ListDevices`
   (inferred: the payload carries the whole envelope).
6. **Notifications come from `VerdictChanged` at severity `warning` only.**
   `src/notifier.js` gets one entry point for verdicts, called with
   `(id, family, change, verdict)`. It raises or updates a notification when
   `change` is `raised` or `updated` and `verdict.severity` is `warning`, and
   dismisses it on `cleared` or on an `updated` to any other severity (design
   7.1, 8.1). Notifications are keyed and muted on the pair (`id`, family):
   one persistent notification per pair, replacing today's int-port and
   string-id keys. `info` and `notice` verdicts never notify; they reach the
   popover and the tile only (D-08). Device-change toasts come from
   `DevicesChanged` `added` and `removed` with `detail` `notable` true, one
   toast per event titled from the root's headline (`members[0]`), with the
   count of further members when there are any (inferred); `changed` and
   `reconnected` never toast (inferred: `reconnected` is the dock that came
   back, not a new device). The `device-change-notify-scope` filter stays; its
   `power` scope reads the root's `category` and `identity.device_class` from
   the store snapshot that holds the root (the pre-refetch snapshot for
   `removed`, the post-refetch one for `added`) (inferred).
7. **User-visible text is composed in usbee.** Per usbee's i18n rule (every
   user-visible string through gettext) and D-08 (the daemon's `summary` and
   `detail` are advisory English; Devices6 text states the finding and leaves
   remedies to clients), usbee composes notification titles, bodies and
   popover verdict rows from `family`, `code`, `culprit` and `facts` through
   `_('…').format(…)`, using the existing formatters (`formatWatts`,
   `formatRate`, `formatVolts`, `formatAmps`) for the typed facts. For a
   `code` usbee does not know, it falls back to the daemon's `summary` (and
   `detail` when present) verbatim, as plain text; for a known code it never
   shows the daemon's prose (inferred, extending what `onDataRateDegraded`
   already does with the Devices5 `detail`). The headline of a `VerdictChanged`
   entry comes from the store, else from the `members` of the
   `DevicesChanged` that added it (design 8.2 emits that event first), else
   the id (inferred).
8. **Token comparisons switch to design section 4 tokens.** Every string
   compare against a Devices5 `Debug` name or label moves to its lower_snake_case
   token, and every unknown token keeps collapsing to "say nothing" (design
   section 3, rule 8):
   - `src/link-verdict.js` `KNOWN_VERDICTS` and `VERDICT_STYLE_SUFFIXES`:
     `AtCapability`, `BelowCapability`, `Degraded` become the `data_rate`
     codes `at_capability`, `below_capability`, `degraded` (table 4.7), read
     from the `data_rate` verdict's `code`;
   - category (table 4.1): `'TypeCPort'` becomes `typec_port` and `'Hub'`
     becomes `hub` in `device-store.js` `deriveTileText`, `popover.js`
     `visibleDevices` and `buildTransportPillStrip`, `device-icon.js`
     `iconForDevice`, `notify-policy.js` `shouldToastDeviceChange`;
   - status (table 4.2): `'Charging'`, `'Sourcing'`, `'Empty'` become
     `charging`, `sourcing`, `empty` in `deriveTileText`, `visibleDevices`
     and `populateDeviceRowMenu`;
   - device class (table 4.3): the 19 keys of `device-icon.js`
     `DEVICE_CLASS_ICON` and `'Phone'`, `'Storage'` in
     `shouldToastDeviceChange` become `phone`, `storage` and the other table
     4.3 tokens, read from `identity.device_class`;
   - power role (table 4.5): `'Sink'`, `'Source'` in `deriveTileText` become
     `sink`, `source`, read from `power.role`;
   - charging bottleneck (table 4.8): no client compare exists today (usbee
     reads only `is_warning`); the `charging` verdict's `code` is the new
     input for item 7;
   - PDO kind (table 4.6): `'PPS'` and `'Fixed'` in `buildPdoListBlock`
     become `pps` and `fixed`, read from `power.pdos`;
   - Billboard state (table 4.19): the `valueTable` entries and
     `deriveAltMode`'s `'Unsuccessful'` become `not_attempted`, `successful`,
     `unsuccessful`, `unspecified_error`, read from `typec.billboard_state`;
   - connect type (table 4.12): `'not used'` in `valueTable` becomes
     `not_used`, read from `topology.connect_type`.
9. **Version gate.** `src/daemon-status.js`: `MIN_USBEEHIVE_VERSION` becomes
   `'0.13.0'` (the first daemon serving Devices6, D-12) and
   `IFACE_GENERATION` becomes `6`. `isVersionAtLeast` is unchanged. Against a
   0.12.x daemon the Devices6 proxy's `Version` is unreadable, so
   `_probeInterfaceGeneration` runs, finds at most `Devices5` (not above 6)
   and leaves the state at `OUT_OF_DATE`, which is the right message; against
   a future Devices7-only daemon it still reports `TOO_NEW`. The minimum
   daemon version and its rationale are section 9.1 (plan 02-04).
10. **Device-supplied strings stay plain text (threat T-02-07).** `headline`,
    `subtitle`, `identity.vendor`, `identity.product`, `identity.product_db`,
    `cable.vendor`, the `members` headlines and every verdict `summary` and
    `detail` are untrusted (design 2.1, section 3, T-02-01). `popover.js`
    already sets them through `.text` in `buildPropertyRow`, never markup, and
    keeps doing so. Notifications built from `VerdictChanged` and
    `DevicesChanged` pass them only into `MessageTray.Notification` `title`
    and `body` with body markup left off (the default), never through Pango
    markup or a template literal; `prefs.js` keeps escaping with
    `GLib.markup_escape_text` wherever it builds markup.
11. **Absence means unknown.** Readers stop treating `0`, `-1` and `""` as
    sentinels (`formatUsbId`'s both-zero rule, `active_pdo_index ?? -1`,
    `primary_driver === ''`, `power_in_mw || 0` used as a displayed value)
    and test for `undefined` instead (design section 3, rule 4; section 5
    below).

## 3. What usbee can delete

Per D-15 ("heavy lifting belongs in usbeehive"): each row is code usbee runs
today to derive, group or filter something the Devices6 daemon now publishes
or does itself. The Devices6 replacement column names what makes the code
unnecessary; the last column says what stays in usbee, which is presentation
only.

| usbee code | File | Why the daemon now owns it | Devices6 replacement | What stays in usbee |
|---|---|---|---|---|
| Client debounce: `_scheduleRefresh`, `_debounceId`, `_dropDebounce` and the 150 ms `GLib.timeout_add` | `src/dbus-client.js` | The daemon settles hot-plug events (about 1.5 s, LIVE-01) and emits one `DevicesChanged` per group per settle window; all events of one refresh share one `generation` | `DevicesChanged` grouping (design 8.2) plus the D-11 generation rule (section 2, item 5); even the Phase 3 ungrouped skeleton costs one refetch per refresh because the generation dedups it | One `_snapshotImmediate()` call per event with a newer generation |
| `kindOf()` and the hardwired gate (`kind.connectType === 'hardwired'`) in `shouldToastDeviceChange` | `src/dbus-client.js`, `src/notify-policy.js` | The daemon knows `topology.connect_type` and suspend/resume re-enumeration and marks such events not worth surfacing | `DevicesChanged` `detail` key `notable` (`false` for hardwired roots, `reason` `resume`, and every `changed` event; design 8.2, D-10) | The `device-change-notify-scope` setting (`off`, `power`, `all`) as a user preference |
| The pre-removal headline lookup in the `DeviceRemoved` handler (`this._store?.devices?.find(...)`, `dev?.headline \|\| id`) | `src/dbus-client.js` | The daemon has the previous snapshot and sends the headline with the removal | `DevicesChanged` `members`, `(id, headline)` pairs, with `removed` headlines from the previous snapshot (design 8.2, D-10) | Rendering the headline in the toast title |
| The 2.5 s suppression window: `SUPPRESSION_WINDOW_US`, `onDaemonAppeared`, `_suppressUntil` and its checks in `onCapabilityDegraded`, `onDataRateDegraded`, `_emitDeviceChange` | `src/notifier.js`, called from `src/dbus-client.js` | The daemon never replays devices or verdicts on start; the initial enumeration emits nothing and the baseline is `ListDevices` (D-11, design 8.2). (Deleting the window is inferred, as D-15 says: it existed to drop a replay burst that Devices6 rules out.) | No replay on start (D-11); `Generation` restarts at `1` with the daemon | `onDaemonVanished`, which still drops live notifications when the daemon leaves |
| `deriveConnectorHint`, `PEER_STATES_KNOWN`, `SUPERSPEED_MBPS`, `HIGHSPEED_MBPS`, and the `'ss-cause-unknown'` token behind `connectorHintText` | `src/link-verdict.js`, `src/popover.js` | The daemon sees the whole path (hubs, companion ports, host and cable ceilings) and names who limits the link, which usbee's comments say it cannot (`port.peer_id` is not a fact about the receptacle) | The `data_rate` verdict's `culprit` with facts `limiting_hub_id` or `companion_missing` (FIX-11), and the `data_link` verdict's `code` and `culprit` (design 7.2) | One gettext sentence per culprit and code; the store lookup of the `limiting_hub_id` entry's headline |
| The `usb_link_degraded` belt-and-braces check in `deriveLinkInfo` (`isWarning = verdict === 'Degraded' \|\| props.get('usb_link_degraded') === 'true'`) and its `HIDDEN_KEYS` entry | `src/link-verdict.js`, `src/property-policy.js` | The verdict carries its own severity, so no second flag can disagree with it | The `data_rate` verdict's `severity`: `warning` only for `degraded` (design 7.1, 7.2) | `isWarning = severity === 'warning'` |
| The hub over-budget derivation: `overBudget` in `deriveHubInfo` and its use in `hasLinkIssue` and `buildHubBlock` | `src/link-verdict.js`, `src/popover.js` | The daemon compares budget with committed draw (inferred per D-08, flagged to the user there) | The `hub_power` family: `within_budget` (`info`) or `over_budget` (`notice`), facts `budget_ma`, `committed_ma` (design 7.2) | The Ports and Bus power rows, now from `topology.hub_ports_used`, `topology.hub_ports_total`, `topology.hub_power_budget_ma`, `topology.hub_power_committed_ma`; the amber key label when the `hub_power` code is `over_budget` |
| `intProp()` and every `Number.parseInt` of a property string (`usb_capable_speed_mbps`, `usb_functional_floor_mbps`, `hub.*`) | `src/link-verdict.js` | Devices6 publishes numbers as `u`, never stringified (design section 3, rule 3) | Typed numbers such as `link.capable_speed_mbps`, `link.functional_floor_mbps`, `topology.hub_ports_used` | A `typeof v === 'number'` check that keeps absent as unknown |
| Tuple-index unpacking in `unpackDeviceEntry` (`tuple[0]` to `tuple[20]`, the nested `(uuus)`, `(bsssb)`, `(usuuuub)` positions, the `?? -1` and `\|\| [0, 0, 0, '']` defaults) and `propsOf()` over `properties: a(ss)` | `src/device-store.js`, `src/link-verdict.js` | The entry is a frozen six-string core plus keyed sections; facts are found by name (D-02) | Keyed sections (design 2.1, 2.2) unpacked once at the store boundary (section 5) | Destructuring the six core strings |
| The `active_pdo_index` fallback in `buildPdoListBlock` (`pdo.index === device.active_pdo_index`) (inferred addition) | `src/popover.js` | `active_pdo_index` is dropped; the active flag is the only marker | `power.pdos` elements with `active` (design 6.1) | The active marker and `maxPdoIndex` (the ceiling marker is a display choice, not a verdict) |
| Comma splitting in `deriveAltMode` (`split(',')` of `usb_altmode_svids`, `usb_altmode_failure`) (inferred addition) | `src/link-verdict.js` | Lists are lists on Devices6 (design section 3, rule 3) | `typec.billboard_altmodes` (`aa{sv}`, `svid` as `u`) and `typec.billboard_failures` (`as`) | The `no_usb_pd` row and SVID naming (`0xff01` DisplayPort, `0x8087` Thunderbolt) |
| The two notification paths and their mute lists: `onCapabilityDegraded`, `onCapabilityRestored`, `_emitDegraded`, `_addActions`, `_muteByPort` with `port-mutes` (`as` of port numbers); `onDataRateDegraded`, `onDataRateRestored`, `_emitDataRateDegraded`, `_muteById` with `data-rate-mutes` (`a(ss)`); `dataRateMuteEntries`, `isDataRateMuted`, `withDataRateMute`, `withoutDataRateMute`; the two muted-row lists in `prefs.js` | `src/notifier.js`, `src/notify-policy.js`, `src/dbus-client.js`, `prefs.js`, the gschema | Devices5 split charging (`CapabilityDegraded`, keyed on a port number) from data rate (`DataRateDegraded`, keyed on an id); Devices6 has one verdict signal keyed on the entry id for every family (D-10) | One `VerdictChanged` path keyed on (`id`, family) and one `verdict-mutes` list; plan 02-04 specifies the GSettings migration from `port-mutes` and `data-rate-mutes` (section 9.2) | One emit function with per-family gettext text, one mute action ("Don't notify about this again"), one muted-rows list in the preferences |

Nothing in this table removes a safety net without its replacement: the
debounce and the suppression window go only because the daemon groups per
settle window and never replays (design section 8, threat T-02-08), and
notifications stay limited to severity `warning` with per-verdict muting
(section 2, item 6).
