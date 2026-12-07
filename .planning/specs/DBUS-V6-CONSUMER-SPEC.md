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
| `prefs.js` | The muted-rows builder reading `port-mutes` and `data-rate-mutes`, its `GLib.markup_escape_text` use; `USBEEHIVE_IFACE_XML`, its own minimal proxy declaring only `Version` on `org.usbeehive.Devices5` | The mute lists have a second reader, in the preferences process (section 3); the preferences window gates the daemon version through a second interface declaration (section 9.1) |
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
   02-04), and `prefs.js` `USBEEHIVE_IFACE_XML` names the same interface.
   `ListPorts` and `Diagnose` are no longer declared (D-06; usbee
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

## 4. Ledger keys in usbee

One row per row of the design section 9 semantic-change ledger, in ledger
order for the eleven bug fixes, then the Devices6-only rows grouped by the
usbee file that reads them. The first column repeats the ledger's "Change"
cell so the two tables can be matched row for row. "Effect on today's usbee
under 0.13.0 Devices5" is what an unmodified usbee 2.11.0 shows against a
0.13.0 daemon (D-12: Devices5 carries the bug-fix values and nothing else);
"Action under Devices6" is what usbee's Devices6 release does. Every
Devices6-only row has no Devices5 effect, because Devices5 keeps its shape
and values apart from the FIX rows (design section 10).

Readers were found by searching `src/`, `prefs.js` and `extension.js` at
`63a2b20` for each Devices5 key, positional field, enum string and signal
name the ledger names.

| Ledger entry | Requirement | usbee reads it in | Effect on today's usbee under 0.13.0 Devices5 | Action under Devices6 |
|---|---|---|---|---|
| Cable max-VBUS encodings | FIX-01 | `cable_max_power`: `label-table.js` `LABEL_SPECS` ("Cable max power"), rendered verbatim by the property loop in `popover.js` `populateDeviceRowMenu` (default tier in `property-policy.js` `KNOWN_KEYS`). The charging diagnostic: `device-store.js` `deriveTileText` Tier 0 and `hasIssue`, the Charging rows in `populateDeviceRowMenu`, `notifier.js` `_emitDegraded` (body is the daemon `detail`). `CapabilityDegraded` and `CapabilityRestored` in `dbus-client.js`. The new `SnapshotJson` cable field `max_vbus_volts` is not read by usbee (search `max_vbus`: no hits; `SnapshotJson`: comments only) | Values change with no code change: a PD 2.0 cable no longer reads as 50 V, so its "Cable max power" row drops; a cable-limit charging warning, its notification and the tile's "limited" Tier 0 can appear or vanish | Read `cable.max_power_mw` (`u`, formatted with `formatWatts(mw / 1000)`); `cable.max_vbus_mv` is new to usbee and renders as a technical row through `formatVolts` (inferred; key map in section 8); charging text from `charging` / `cable_limit` facts `cable_max_mw` and `charger_max_mw` (section 2, item 7) |
| 240 W cap and EPR rule | FIX-02 | Same readers as FIX-01 | A "250W" value never appears again (now "240W" or "100W"); a charger above 100 W on a 5 A cable without the EPR bit now raises a `CapabilityDegraded` notification (still subject to `port-mutes`), an amber Charging issue row and the tile's "limited" tier | `cable.max_power_mw`; `cable.epr_capable` is new to usbee (technical row, inferred); the `charging` / `cable_limit` notification composes from facts `cable_max_mw` and `charger_max_mw` |
| VBUS-through-cable and the reserved-bits mask | FIX-03 | `cable.trust.reserved_bits`: the cable-trust row in `popover.js` `populateDeviceRowMenu` ("reserved bits set in Cable VDO"), `DEDICATED_KEYS` in `property-policy.js`. VBUS-through-cable is on no Devices5 field | The amber "This cable looks unusual" row stops appearing for active and PD 2.0 cables; no code change | The trust row reads `trust.flags` (element `code` `reserved_bits`) and `trust.state`; the `cable_trust` verdict never reaches `warning`, so it never notifies (design 7.2) |
| Reserved speed and current values | FIX-04 | `cable_speed`, `cable_max_current`, `cable_max_power`: verbatim rows through `label-table.js` (`cable_max_current` is `GATED_KEYS`); `cable.data_speed_limit`: default-tier row. `cable.decode_warning` is not read by usbee (search `decode_warning`: no hits): as a key outside `KNOWN_KEYS` it renders only under "Show technical details", labeled with its raw key (`propertyTier` returns `tech`) | The cable speed and current rows show the reserved label instead of "USB 2.0" and "USB Default"; the max power row disappears; with technical details on, a raw `cable.decode_warning` row appears | `cable.speed` and `cable.current` token `reserved` map to a gettext label in `label-table.js` (section 8); `cable.speed_mbps`, `cable.max_current_ma` and `cable.max_power_mw` are absent, so no row; the trust row lists `trust.flags` elements `reserved_speed` and `reserved_current` (kind `decode`) |
| DFP product types and USB4 speed labels | FIX-05 | Positional `subtitle`: the Summary row in `populateDeviceRowMenu`; `cable_speed` and `cable.data_speed_limit`: verbatim rows | The Type-C port's Summary row names a power brick or host correctly; USB4 cable labels read "40 Gbps, Thunderbolt 4 class" and "80 Gbps, Thunderbolt 5 class"; no code change | Core `subtitle` keeps the Summary row; `cable.speed` tokens `usb4_gen3` and `usb4_gen4` map to gettext labels; `typec.partner_dfp_type` and `typec.partner_ufp_type` are new to usbee and optional (technical rows, inferred) |
| Type-C product ID | FIX-06 | `link-verdict.js` `formatUsbId` and `usbIdRowText` read positional `vendor_id` and `product_id`; Type-C port entries carry `0`/`0` under Devices5 and the both-zero rule suppresses the USB ID row. The corrected PIDs reach only `SnapshotJson`, which usbee does not declare (search `SnapshotJson`: comments only) | None | `identity.vendor_id` and `identity.product_id` are present on `typec_port` entries with a PD partner identity and absent otherwise, so `usbIdRowText` starts showing an ID row on such ports; the label "USB ID" still fits (a USB-IF VID:PID, inferred); `formatUsbId` replaces its both-zero rule with an absence test. `cable.product_id` is new to usbee (technical row, inferred) |
| Active/passive cable classification | FIX-07 | `cable_type` (`GATED_KEYS`, verbatim value); through the cable kind also `cable_max_power` and the `cable.trust.reserved_bits` trust row. `cable.vpd` is not read by usbee (search `cable\.vpd`: no hits): unknown key, technical tier, raw label | A kernel-active cable no longer shows as passive; a VCONN-powered device loses its cable speed, current and power rows; with technical details on, a raw `cable.vpd` row appears | `cable.type` token through `valueTable`; when `cable.vpd` is `true`, a gettext row ("powered device on the cable path", inferred wording) replaces the cable rows |
| Active-only transport flags | FIX-08 | `transport.dp_altmode`, `transport.tb`: `popover.js` `buildTransportPillStrip` (`DEDICATED_KEYS`). `transport.dp_advertised` and `transport.tb_advertised` are not read by usbee (search `advertised`: comment hits only): unknown keys, technical tier, raw labels. `DeviceChanged` in `dbus-client.js` (refresh only) | The DisplayPort and Thunderbolt pills appear only while the mode is entered, so a partner that merely advertises it loses its pill; with technical details on, two raw `transport.*_advertised` rows appear; `DeviceChanged` now fires on mode entry and exit, costing one extra `ListDevices`, no toast | Pills from `typec.dp_active`, `typec.tb_active`, `typec.usb4_active` (`=== true`); `typec.dp_advertised` and `typec.tb_advertised` may add a dimmed "supported" pill (inferred); a mode change arrives as `DevicesChanged` `changed` and refetches by generation |
| Text-output escaping | FIX-09 | Not read by usbee: no wire change (CLI text output only) | None | None; usbee keeps rendering device strings as plain text (section 2, item 10) |
| Zero-VID wording | FIX-10 | `cable.trust.zero_vid`: the cable-trust row in `populateDeviceRowMenu` ("vendor ID is zero"), amber key label | None: the Devices5 key and its value are unchanged | `trust.flags` element `zero_vid` arrives at severity `note` when the VDO is otherwise clean; usbee renders note-severity flags without the amber warning style and only warning-severity flags with it (inferred, following LINK-04's grading) |
| Hub-limited advice | FIX-11 | `notifier.js` `onDataRateDegraded` receives the `DataRateDegraded` `detail` and drops it unrendered (`_detail`); `usb_link_verdict` in `link-verdict.js` `deriveLinkInfo`, `deriveCapabilityTile`, `verdictStyleClass` | None visible: the changed `detail` is never rendered, `usb_link_verdict` keeps its values (the attribution changes, not the verdict), and the `BelowCapability` text is `SnapshotJson`-only | The `data_rate` verdict's `culprit` `hub` with fact `limiting_hub_id` lets usbee name the hub (its headline from the store) in the Link block and the notification body, replacing the "cable, port, or hub in between" candidate list; `companion_missing` selects a "SuperSpeed half did not connect" sentence (inferred wording); `deriveConnectorHint` goes (section 3) |
| Entry shape | WIRE-01 | `dbus-client.js` `IFACE_XML`, `dbus-iface.xml`, `_snapshotImmediate`; `device-store.js` `unpackDeviceEntry`, `setDevices` | None (Devices5 unchanged) | Six-string core plus sections, unpacked once (sections 2 and 5) |
| Methods | WIRE-01 | `dbus-client.js` `IFACE_XML` declares `ListPorts`, `Diagnose` and `Refresh`; none is called (search `RefreshRemote\|DiagnoseRemote\|ListPortsRemote`: no hits) | None | Drop `ListPorts` and `Diagnose`; `Refresh` returns `u` (`Generation`); add `GetDevice` (section 2, items 1 and 4) |
| Signal set | WIRE-01 | `dbus-client.js` `_onAppeared` (seven `connectSignal` calls); `tests/dbus-client.test.js` source checks for the signal names | None | Two subscriptions, `VerdictChanged` and `DevicesChanged` (section 2, item 2) |
| Charging signals keyed on the id | WIRE-01 | `dbus-client.js` `CapabilityDegraded` and `CapabilityRestored` handlers; `notifier.js` `onCapabilityDegraded`, `_emitDegraded` (title "USB-C Port %d — %s"), `_muteByPort`; `port-mutes`; `prefs.js` muted-port rows | None | Charging notifications keyed on the `typec:` id with the family; the title takes the port number from `typec.port_number` when present (inferred); mutes move to `verdict-mutes` (section 9.2, plan 02-04) |
| Debounce | LIVE-01 | `dbus-client.js` `_scheduleRefresh` (150 ms, on top of the daemon's) and the toasts of `notifier.js` `_emitDeviceChange` | Connect and disconnect toasts and the post-plug refresh arrive up to about 1 s later than with 0.12.x; no code change | The daemon's settle window replaces usbee's debounce, which goes (section 3) |
| `category`, `status` tokens | WIRE-01 | `device-store.js` `deriveTileText` (`'TypeCPort'`, `'Charging'`, `'Sourcing'`, `'Empty'`); `popover.js` `visibleDevices`, `populateDeviceRowMenu`, `buildTransportPillStrip`; `device-icon.js` `iconForDevice`; `notify-policy.js` `shouldToastDeviceChange` | None | Tokens from tables 4.1 and 4.2; the new categories `thunderbolt_device`, `thunderbolt_peer` and `display` fall to neutral rendering until usbee renders them (section 2, item 8) |
| `power_in_mw` rename | WIRE-01 | `device-store.js` `deriveTileText` (Tier 0 watts, Tier 1 `inMw`, `sinkLimited`) | None | Read `power.requested_mw`; absent means not sinking or no operating point |
| `power_out_mw` rename | WIRE-01 | `device-store.js` `deriveTileText` (Tier 0 and Tier 1 `outMw`) | None | Read `power.sourcing_mw` |
| `contract_mw` sentinel | WIRE-01 | `device-store.js` `deriveTileText` (`sinkLimited`: `contract_mw \|\| 0`) | None | Read `power.contract_mw`; "up to" only when both it and `power.requested_mw` are present |
| `power_role` tokens | WIRE-01 | `device-store.js` `deriveTileText` (`'Sink'`, `'Source'`) | None | Read `power.role` tokens `sink`, `source` (table 4.5) |
| `port_number` | WIRE-01 | `device-store.js` `deriveTileText` (Tier 1 tie-break on `port_number`); `notifier.js` charging title and map key | None | Read `typec.port_number`; the tie-break treats an absent number as last (inferred) |
| Charging diagnostic | WIRE-01 | `device-store.js` `deriveTileText` Tier 0 and `hasIssue` (`charging_diag.present`, `is_warning`); `popover.js` `populateDeviceRowMenu` Charging rows (`summary`, `detail`); `notifier.js` `_emitDegraded` | None | The `charging` verdict: `severity` `warning` replaces `is_warning`; row and notification text from `code` and `facts` (section 2, item 7) |
| `device_class` | WIRE-01 | `device-icon.js` `DEVICE_CLASS_ICON` (19 names); `notify-policy.js` `shouldToastDeviceChange` (`'Phone'`, `'Storage'`); `dbus-client.js` `kindOf()` | None | Read `identity.device_class` tokens (table 4.3); absent on Type-C ports instead of `Unknown` |
| `vendor_id`, `product_id` | WIRE-01 | `link-verdict.js` `formatUsbId` (both-zero rule), `usbIdRowText` | None | Read `identity.vendor_id`, `identity.product_id` (`u`, absent when unknown) |
| `link_speed_mbps` | WIRE-01 | `link-verdict.js` `deriveLinkInfo`, `deriveCapabilityTile` (`Number.isFinite(...) ? ... : 0`) | None | Read `link.speed_mbps`; absence already falls through `Number.isFinite` |
| Data-rate verdict | WIRE-01 | `link-verdict.js` `KNOWN_VERDICTS`, `VERDICT_STYLE_SUFFIXES`, `deriveLinkInfo`, `deriveShowCapability`, `deriveCapabilityTile`, `verdictStyleClass`, `verdictTileStyleClass`, `hasLinkIssue`; `popover.js` `buildLinkBlock`; `property-policy.js` (`usb_link_verdict` dedicated, `usb_link_degraded` hidden) | None | The `data_rate` verdict: `code` tokens `at_capability`, `below_capability`, `degraded`; `severity` replaces the flag (section 3) |
| Stringified integers | WIRE-01 | `link-verdict.js` `intProp` (`usb_capable_speed_mbps`, `usb_functional_floor_mbps`, `hub.ports_total`, `hub.ports_used`, `hub.power_budget_ma`, `hub.power_committed_ma`); `label-table.js` `UNIT_BY_KEY` (`usb_max_power_ma`, `usb_functional_floor_mbps`) | None | Typed `link.capable_speed_mbps`, `link.functional_floor_mbps`, `topology.hub_ports_total`, `topology.hub_ports_used`, `topology.hub_power_budget_ma`, `topology.hub_power_committed_ma`, `power.declared_max_ma`; the unit suffix is appended to a number, not a string |
| Capability labels | WIRE-01 | `link-verdict.js` `deriveLinkInfo` (`capableText` from `usb_capable_speed`, `capableGen` from `usb_capable_gen`), `deriveShowCapability`; `popover.js` `buildLinkBlock` (Capability row, "below the %s this device needs"); `label-table.js` ("Generation") | None | Format `link.capable_speed_mbps` with `formatRate` for the Capability row; `link.capable_gen` token mapped to a label (section 8) |
| Billboard state | WIRE-01 | `link-verdict.js` `deriveAltMode` (`'Unsuccessful'`); `label-table.js` `valueTable` (`usb_altmode_state`) | None | Read `typec.billboard_state` tokens (table 4.19) |
| Comma-joined lists | WIRE-01 | `link-verdict.js` `deriveAltMode` (`usb_altmode_svids`, `usb_altmode_failure`); `label-table.js` rows for `drivers` and `kernel.quirks` (verbatim comma strings) | None | `typec.billboard_altmodes`, `typec.billboard_failures`, `identity.drivers` and `kernel.quirks` arrive as arrays; usbee joins them with a gettext separator for display |
| Kernel-string tokens | WIRE-01 | `link-verdict.js` `PEER_STATES_KNOWN` and `deriveLinkInfo` (`port.peer_state`); `dbus-client.js` `kindOf()` and `label-table.js` `valueTable` (`port.connect_type`, `'not used'`); `label-table.js` verbatim rows for `power_mode` and `plug_orientation` | None | `topology.peer_port_state` is no longer read (its only reader is deleted, section 3); `topology.connect_type`, `typec.power_op_mode`, `typec.orientation` tokens map to labels (tables 4.12, 4.17, 4.18) |
| Empty-string sentinels | WIRE-01 | `popover.js` `populateDeviceRowMenu` ("Driver: not bound" when `primary_driver === ''`; Subclass row when `device_subclass` is non-empty); `link-verdict.js` `resolveHeadline` (`product`, `vendor`), `deriveLinkInfo` (`usb_version`) | None | Read `identity.driver`, `identity.device_subclass`, `identity.product`, `identity.vendor`, `link.usb_version`; the "not bound" row tests for an absent `identity.driver` on a `usb_device` or `hub` entry |
| PDO list | WIRE-01 | `popover.js` `buildPdoListBlock` (`pdo_list`, `is_active`, `active_pdo_index`, kinds `'PPS'`, `'Fixed'`, `max_voltage_mv > voltage_mv`); `link-verdict.js` `maxPdoIndex`; the `charger_max` suppression in `populateDeviceRowMenu` | None | Read `power.pdos` (`active`, kind tokens `pps`, `fixed`, `max_voltage_mv` absent for fixed supplies) |
| Flag strings | WIRE-01 | Every `=== 'true'` compare: `popover.js` trust row and `buildTransportPillStrip`; `link-verdict.js` `deriveLinkInfo` (`usb_bos_suppressed`); `label-table.js` `formatValueForKey` and `flagValueTable` | None | Booleans: `link.bos_suppressed`, `typec.dp_active`, `typec.tb_active`, `typec.usb4_active`, `typec.dp_advertised`, `typec.tb_advertised`, `cable.vpd`; test `=== true`, and a known `false` is a fact (design section 3, rule 5) |
| USB 2/3 transport flags | WIRE-01 | `popover.js` `buildTransportPillStrip` (`transport.usb2`, `transport.usb3`) | None | Derive the USB 2 and USB 3 pills from `link.speed_mbps` (1-480 and 5000 or more) |
| Cable trust flags | WIRE-01 | `popover.js` `populateDeviceRowMenu` cable-trust row (`cable.trust.zero_vid`, `cable.trust.vid_unknown`, `cable.trust.reserved_bits`); `property-policy.js` `DEDICATED_KEYS` | None | One row from `trust.state` and `trust.flags` (`code`, `severity`, `kind`) with gettext text per code; the `cable_trust` verdict feeds the popover only |
| Moved keys | WIRE-01 | `label-table.js` and `property-policy.js` entries for `serial`, `mount`, `product_db`, `usb_bos_container_id`, `port.id`, `port.peer_id`, `power.source`, `usb_device`, `pd_revision`, `data_role`; `link-verdict.js` `isBuiltInDevice` (`mount === 'fixed'`) and `resolveHeadline` (`product_db`) | None | Same values under `identity.serial`, `identity.mount`, `identity.product_db`, `identity.container_id`, `topology.port_id`, `topology.peer_port_id`, `power.source`, `topology.usb_device_id`, `typec.pd_revision`, `typec.data_role` (section 8) |
| PD contract prose | WIRE-01 | `label-table.js` ("PD contract"), default-tier verbatim row | None | Compose the row from `power.contract_mv` and `power.requested_ma` with `formatVolts` and `formatAmps` |
| Cable speed and current labels | WIRE-01 | `label-table.js` verbatim rows for `cable_speed` and `cable_max_current` | None | Tokens `cable.speed` and `cable.current` mapped to gettext labels, numbers `cable.speed_mbps` and `cable.max_current_ma` formatted by usbee |
| Watt strings | WIRE-01 | `label-table.js` verbatim rows for `cable_max_power` and `charger_max`; the `charger_max` suppression in `populateDeviceRowMenu` | None | `cable.max_power_mw` and `power.charger_max_mw` through `formatWatts(mw / 1000)` |
| Cable type and vendor | WIRE-01 | `label-table.js` rows for `cable_type` (gated) and `cable_vendor` (default) | None | `cable.type` token; `cable.vendor`; `cable.emarker_chip_vendor` is new to usbee (technical row, inferred) |
| Dropped derived keys | WIRE-01 | `label-table.js` (`cable.no_emarker` with its `flagValueTable` prose, `cable.data_speed_limit`), both default tier | None | The `charging` / `cable_no_emarker` verdict and `cable.emarker_read` replace the first; the `data_link` / `cable_limit` verdict with facts `active_mbps` and `cable_max_mbps` replaces the second |

## 5. Unpacking: recursiveUnpack()

What arrives. usbee's proxy comes from `Gio.DBusProxy.makeProxyWrapper`.
The GJS Gio override behind it (read from `modules/core/overrides/Gio.js` in
libgjs 1.88) hands every method reply, signal argument list and cached
property through `GLib.Variant.deepUnpack()`. `deepUnpack()` unpacks
containers recursively but stops at a `v`: a value inside an `a{sv}` comes
out as the inner `GLib.Variant`, still boxed. So with Devices6 the six core
strings arrive as JS strings, while each value of `sections`, each key of a
verdict envelope, each key of its `facts` and each key of a `DevicesChanged`
`detail` is a boxed `GLib.Variant`. `recursiveUnpack()` unpacks every level,
`v` included, to plain JS values (available since GJS 1.64; usbee's minimum,
GNOME 46, ships GJS 1.80). Checked with gjs 1.88: after `deepUnpack()` of a
`(sa{sv})` the `power` section is a `GLib.Variant` of type `a{sv}` and its
`requested_mw` again a `GLib.Variant`; `recursiveUnpack()` of a `verdicts`
value gives `[{"family":"charging","facts":{"cable_max_mw":60000}}]`.

Rule: no module outside the two boundaries below ever sees a
`GLib.Variant`. Both boundaries use one helper that maps an object of boxed
values to plain values by calling `recursiveUnpack()` once per value (a
zero-import module shared by `dbus-client.js` and `device-store.js`, so
bare-gjs CI can test it with real `GLib.Variant`s; inferred). That helper
call is the single unpack of an entry's `sections` and of each signal
`a{sv}` argument.

| Call site | What arrives after `deepUnpack()` | Where usbee unpacks | Result |
|---|---|---|---|
| `ListDevices` (`ListDevicesRemote((result, error) => ...)` in `_snapshotImmediate`) | `result` is `[entries]`; each entry is a JS array of six strings and a `sections` object whose values are `GLib.Variant` | `device-store.js` `unpackDeviceEntry`, called from `setDevices`: one helper call on `sections` | `{id, category, status, headline, subtitle, icon, sections: {identity: {...}, power: {...}, verdicts: [...], ...}}` |
| `GetDevice` (`GetDeviceRemote(id, (result, error) => ...)`) | `result` is `[entry]`, same entry shape | Same `unpackDeviceEntry` | One store entry |
| `VerdictChanged` (`connectSignal` handler `(_proxy, _sender, [id, family, change, verdict])`) | `id`, `family`, `change` are strings; `verdict` is an object of `GLib.Variant` values (`facts` among them) | `dbus-client.js` handler: one helper call on `verdict`, before anything else touches it | A verdict object identical in shape to one element of `device.sections.verdicts` |
| `DevicesChanged` (`connectSignal` handler `(_proxy, _sender, [generation, kind, rootId, members, detail])`) | `generation` a number, `kind` and `rootId` strings, `members` an array of `[id, headline]` string pairs (an `a(ss)` has no `v`), `detail` an object of `GLib.Variant` values | `dbus-client.js` handler: one helper call on `detail` | `detail.notable` boolean, `detail.reason` string, `detail.previous_ids` string array or `undefined` |

JS shapes of the design section 3 types after `recursiveUnpack()`:

| D-Bus type | JS value | Example |
|---|---|---|
| `s` | string | `typec.data_role` is `'host'` |
| `u` | number (an integer below 2^32, exact in a JS number) | `power.requested_mw` is `15000` |
| `i` | number | (allowed by design section 3; no key uses it at `SchemaVersion` 1) |
| `d` | number | `display.max_refresh_hz` is `59.95` |
| `b` | boolean | `typec.dp_active` is `false` |
| `as` | array of strings | `kernel.quirks` is `['reset_resume']` |
| `a{sv}` | plain object | a section, a verdict envelope, its `facts` |
| `aa{sv}` | array of plain objects | `power.pdos`, `typec.altmodes`, `trust.flags`, the `verdicts` section |

Absence. A key that is not in its section is `undefined` after unpacking,
and a section that is not published is `undefined` too (design 2.2 never
publishes an empty section), so readers use optional chaining
(`device.sections.cable?.max_power_mw`). `undefined` means unknown, and
usbee never defaults it to `0`, `false` or `''` (design section 3, rules 4
and 5): `?? 0`, `|| 0` and `|| false` on a wire value are bugs, because they
turn "the daemon does not know" into a claim. A flag is tested with
`=== true` or `=== false`, never for truthiness. A `facts` key the daemon
could not read is likewise left out, never sent as `0` (design 7.1).

## 6. Hub depth

Per D-14 and MODEL-06, from design section 5 (`topology` rows):

- `topology.hub_depth_raw` (`u`) counts the hub ancestors of an entry,
  excluding the root hub. A device on a root port is `0`; a device behind one
  dock hub is `1`.
- `topology.hub_depth_external` (`u`) counts the same ancestors, excluding
  hubs built into the host (for example a rate-matching hub on the
  mainboard). It is absent when built-in hubs cannot be told apart; the exact
  derivation is Phase 3 research.
- Both are absent on non-USB entries, and both restart at the top of a
  separate xHCI tree (section 7).
- `topology.parent_id` (`s`) is the entry id of the parent hub or router,
  absent when the parent is a root hub or host router (neither is an entry).

What usbee does today. usbee has no hub-chain concept: the popover is a flat,
issue-first sorted list (`popover.js` `visibleDevices`), and the
`show-hubs` setting hides hub rows unless `hasIssue()` holds. It parses no
ids. A search of `src/`, `prefs.js` and `extension.js` for `usb:` and for
`.split(` finds only comments (`dbus-client.js:308`, `notifier.js:82`,
`notifier.js:148`, `notifier.js:395`, `notify-policy.js:17`,
`notify-policy.js:20`), the version-string split in `daemon-status.js:161`
(`isVersionAtLeast`) and the comma split in `link-verdict.js:488`
(`deriveAltMode`). usbee uses ids only as opaque keys: the notification map,
the `data-rate-mutes` entries and each row's `_usbeeDeviceId`. So
`topology.parent_id` replaces no existing parsing; it is the only way usbee
may learn a hub chain, and usbee must keep never parsing bus ports out of an
id (inferred).

How usbee uses depth (inferred, presentation only):

- **Hubs hidden** (`show-hubs` off, the default): a device row whose
  `topology.hub_depth_external` is `1` or more says so in its detail panel,
  for example "Connected through 2 hubs", so hiding the hub rows does not hide
  that hubs are in the path. When `topology.hub_depth_external` is absent,
  usbee says nothing rather than falling back to `topology.hub_depth_raw`,
  whose built-in hubs the user cannot see or act on.
- **Hubs shown**: rows may be ordered parent before child and indented by
  `topology.hub_depth_raw`, with the chain found through `topology.parent_id`.
- **The limiting hub**: when the `data_rate` or `data_link` verdict names
  culprit `hub`, its fact `limiting_hub_id` is an entry id; usbee shows that
  entry's headline (from the store) in the device's Link block even when the
  hub row itself is hidden.
- The CLI keeps the full tree (`usbeehive` text output prints every hub);
  collapsing is a usbee display choice and never changes what the daemon
  publishes. A verdict for exceeding the USB tier limit is out of scope for
  this milestone (02-CONTEXT deferred ideas).

What `deriveHubInfo` and `buildHubBlock` change:

- `link-verdict.js` `deriveHubInfo` stops calling `intProp` and returns the
  typed `topology.hub_ports_used`, `topology.hub_ports_total`,
  `topology.hub_power_budget_ma` and `topology.hub_power_committed_ma`
  (absent stays `null`; `topology.hub_ports_used` of `0` is a real answer).
  Its `overBudget` stops comparing the two figures and becomes "the
  `hub_power` verdict's code is `over_budget`" (section 3).
- `popover.js` `buildHubBlock` renders the same Ports and Bus power rows from
  those keys and puts the amber key label on the Bus power row when the
  `hub_power` code is `over_budget`.
- `hub_power` / `over_budget` is a `notice`, not a `warning` (design 7.2:
  the draw is declared, never measured). Today an over-budget hub feeds
  `hasLinkIssue`, which also drives the tile's "Slow USB link" Tier 0, a
  wrong label for a power budget. Under Devices6, usbee keeps the tile's
  issue tier and the notification for severity `warning`, and gives a
  `notice` the row-level treatment only: amber key label, issue-first sort,
  and the escape hatch that keeps the hub visible when hubs are hidden
  (inferred).

## 7. Thunderbolt docks with their own xHCI

ROADMAP Notes: "Thunderbolt docks with their own xHCI form a separate USB
tree, which the consumer spec covers (WIRE-03)." Such a dock tunnels PCIe
to an xHCI controller inside the dock, so its USB ports appear on a new bus
with its own root hub, not below the laptop's Type-C port in the host's USB
tree. Bus numbers carry no hint of where the dock is plugged in.

What Devices6 publishes (D-14, design section 5 notes and `topology` rows):
root hubs are not entries, so the dock tree's top-level USB entries (the
devices and hubs on the dock xHCI's root ports) carry no
`topology.parent_id`. They carry `topology.via`, the id of the
`thunderbolt_device` entry (`tb:` id) the tree hangs off, or of the
`typec:` port when no router is visible, whenever the daemon can resolve the
join. Entries deeper in the dock tree carry `topology.parent_id` as usual,
and `topology.hub_depth_raw` and `topology.hub_depth_external` restart at
the dock tree's top, so a device on a dock port reads depth `0`. Chains of
Thunderbolt routers (daisy-chained docks) are described by
`topology.tb_route` and `topology.tb_depth` on the `tb:` entries, not by hub
depth.

How usbee groups such a tree (inferred where noted):

- **Find the tree top**: follow `topology.parent_id` from an entry until an
  entry has none. That top's `topology.via`, when present, is the group
  anchor for every entry in the tree.
- **Group under `topology.via`, never by bus number.** usbee shows the dock
  tree under, or captioned with, the anchor entry's headline (the dock's
  router, else the Type-C port), for example "Through: CalDigit TS4" in each
  device's detail panel (inferred wording). usbee never derives a group from
  the bus number inside an id; it parses no ids (section 6).
- **When `topology.via` is absent** on the top, usbee shows the tree as its
  own group without an anchor and guesses no port: not from the bus number,
  not from `topology.peer_port_id` (usbee's own `link-verdict.js` comments
  explain why the kernel's companion link is not a fact about a receptacle).
  A built-in tree, whose top is on the host's own controller, also has no
  `topology.via` and is simply the host.
- **Plug and unplug** follow the `DevicesChanged` grouping of design 8.2:
  one event per group per settle window, `root_id` the nearest changed
  ancestor, `members` root first. usbee raises at most one toast per event
  (section 2, item 6) and does not merge separate events itself: whether a
  dock's router and its xHCI tree fold into one event is the daemon's
  grouping job (LIVE-01, Phase 8) (inferred). usbee's minimum daemon is
  0.13.0, which ships with that grouping (all Phases 3-9 ship in 0.13.0,
  design section 5), so usbee never targets the ungrouped Phase 3 skeleton.
- **A dock that comes back on a new bus number** arrives as `DevicesChanged`
  `reconnected`, with `detail` `previous_ids` parallel to `members`. usbee
  shows no toast, moves anything it keeps per id (an open notification, a
  store entry awaiting refetch) from the previous id to the new one, and
  carries verdict mutes across the same way; the mute migration is section
  9.2 (plan 02-04) (inferred).
- **New categories**: `thunderbolt_device` and `thunderbolt_peer` entries
  render neutrally until usbee gives them an icon and rows (design section 3,
  rule 8); their link facts (`link.tb_generation`, `link.tb_class`,
  `link.rx_lanes`) and the `data_link` verdict are Phase 5 content, mapped in
  section 8 (plan 02-04).

## 8. Key map for property-policy.js and label-table.js

Per D-15. One row per Devices5 `properties` key usbee knows at `63a2b20`:
the 47 keys named in `src/property-policy.js` and `src/label-table.js` other
than the transport family, plus `transport.usb2`, `transport.usb3` and
`transport.usb4`, which `popover.js` `buildTransportPillStrip` renders
through the `transport.` prefix (all three are also in `DEDICATED_KEYS`,
which makes 50 known keys). The Devices6 key column copies design 6.2 for
the same Devices5 key; `dropped` names the replacement design 6.2 gives.
"usbee tier" is the `property-policy.js` set the key sits in today: hidden
(`HIDDEN_KEYS`), dedicated (`DEDICATED_KEYS`), gated (`GATED_KEYS`, the
`tech` tier) or known (the default tier of `KNOWN_KEYS`). "Type change"
says what usbee's formatting code stops doing. "usbee action" is keep (same
key string), rename (new key string, value handled as before), retype (new
key string and new value handling) or delete (the key is gone; its reader
moves to the replacement).

| Devices5 key | usbee tier | usbee label and value formatting | Devices6 key | Type change | usbee action |
|---|---|---|---|---|---|
| `serial` | gated | "Serial", value verbatim | `identity.serial` | None: `s` stays a plain string | rename |
| `mount` | known | "Mount", value verbatim; `link-verdict.js` `isBuiltInDevice` compares `'fixed'` | `identity.mount` | None for the two values in use (`removable`, `fixed`, table 4.23); an unknown token now means unmappable | rename |
| `drivers` | gated | "Drivers", the comma-joined string verbatim | `identity.drivers` | Stops showing a daemon-joined string: the value is an `as` array that usbee joins with a gettext separator; now present for a single driver too | retype |
| `data_role` | gated | "Data role", value verbatim | `typec.data_role` | Token 4.15 (`host`, `device`), mapped to a gettext label | rename |
| `power_mode` | gated | "Power mode", the kernel string verbatim | `typec.power_op_mode` | Stops showing the kernel string (`1.5A`): token 4.17 (`typec_1_5a`, `typec_3_0a`, `default`, `usb_power_delivery`) mapped to a gettext label | retype |
| `pd_revision` | gated | "PD revision", value verbatim | `typec.pd_revision` | None: still a string such as `"3.0"` | rename |
| `plug_orientation` | gated | "Plug orientation", value verbatim | `typec.orientation` | Token 4.18 (`normal`, `reverse`) mapped to a gettext label | rename |
| `pd_contract` | known | "PD contract", the daemon prose `"9.0V @ 2.00A"` verbatim | `power.contract_mv`, `power.requested_ma` | Stops showing daemon prose: one row composed from two `u` keys with `formatVolts(mv / 1000)` and `formatAmps(ma / 1000)` | retype (one row from two keys) |
| `cable_speed` | known | "Cable speed", the daemon label verbatim | `cable.speed` | Stops showing the daemon label: token 4.10 mapped to a gettext label; the number is `cable.speed_mbps` (`formatRate`) | retype |
| `cable_max_current` | gated | "Cable max current", `"3A"` verbatim | `cable.current` | Token 4.11 (`three_amp`, `five_amp`, `usb_default`, `reserved`) mapped to a gettext label; the number is `cable.max_current_ma` | retype |
| `cable_max_power` | known | "Cable max power", `"60W"` verbatim | `cable.max_power_mw` | Stops showing a `"65W"`-style string: milliwatts `u` through `formatWatts(mw / 1000)` | retype |
| `cable_type` | gated | "Cable type", value verbatim | `cable.type` | Token 4.9 (`active`, `passive`) mapped to a gettext label | rename |
| `cable_vendor` | known | "Cable vendor", value verbatim (untrusted text) | `cable.vendor` | None; chip-maker VIDs now arrive as `cable.emarker_chip_vendor` instead | rename |
| `cable.no_emarker` | known | "Cable e-marker", `flagValueTable` prose for `'true'` | dropped: `verdicts.charging` code `cable_no_emarker`; the fact itself is `cable.emarker_read` | Stops comparing to the string `"true"` | delete (label and flag prose go; the charging verdict row says it) |
| `cable.data_speed_limit` | known | "Cable data limit", the cable speed label verbatim | dropped: `verdicts.data_link` code `cable_limit` with both rates in `facts` | Stops showing a daemon label | delete (the data-link verdict row says it) |
| `usb_device` | known | "USB device", the `usb:` id verbatim | `topology.usb_device_id` | None: still an entry id, opaque to usbee | rename |
| `charger_max` | known | "Charger max", `"65W"` verbatim; skipped by the property loop when `pdo_list` is non-empty | `power.charger_max_mw` | Stops showing a `"65W"` string: milliwatts through `formatWatts(mw / 1000)`; the skip tests `power.pdos` | retype |
| `usb_max_power_ma` | known | "Max bus power", `UNIT_BY_KEY` appends `mA` to the string | `power.declared_max_ma` | The unit is appended to a number, not a string | retype |
| `usb_capable_gen` | gated | "Generation", `"Gen 2x1"` verbatim; `deriveLinkInfo` `capableGen` | `link.capable_gen` | Token 4.22 (`gen2x1`) mapped to a label | retype |
| `usb_functional_floor_mbps` | gated | "Needs at least", `UNIT_BY_KEY` `Mb/s`; `deriveLinkInfo` parses it with `intProp` | `link.functional_floor_mbps` | Stops `Number.parseInt`: a `u` | retype |
| `usb_bos_suppressed` | gated | "Capability", `flagValueTable` prose for `'true'`; `deriveLinkInfo` compares `'true'` | `link.bos_suppressed` | Stops comparing to `"true"`: a `b` tested `=== true`; every USB entry carries it, so the row renders only for `true` | retype |
| `usb_altmode_state` | gated | "Alt mode", `valueTable` (`NotAttempted`, `Successful`, `Unsuccessful`, `UnspecifiedError`); `deriveAltMode` compares `'Unsuccessful'` | `typec.billboard_state` | `valueTable` keys become tokens 4.19 (`not_attempted`, `successful`, `unsuccessful`, `unspecified_error`) | rename |
| `usb_altmode_failure` | gated | "Alt mode failure", the comma string verbatim; `deriveAltMode` splits on `,` | `typec.billboard_failures` | Stops splitting a comma list: an `as` of tokens 4.20 | retype |
| `port.id` | gated | "Port", value verbatim | `topology.port_id` | None | rename |
| `port.connect_type` | gated | "Connector", `valueTable` (`hotplug`, `hardwired`, `not used`); `dbus-client.js` `kindOf()` | `topology.connect_type` | `valueTable` key `not used` becomes `not_used` (table 4.12) | rename (`kindOf()` and the hardwired gate go, section 3) |
| `power.source` | gated | "Powered by", `valueTable` (`bus`, `self`) | `power.source` | None: same key string, now inside the `power` section, tokens 4.14 unchanged | keep |
| `kernel.quirks` | gated | "Kernel workaround", the uppercase comma string verbatim, never value-mapped | `kernel.quirks` | Stops showing a comma string: an `as` of lowercase tokens 4.24 (`no_lpm`), joined for display, still not translated | retype |
| `product_db` | gated | "Identified as", value verbatim; `resolveHeadline` reads it | `identity.product_db` | None | rename |
| `usb_link_degraded` | hidden | No row; `deriveLinkInfo` compares `'true'` as a second warning flag | dropped: `verdicts.data_rate` severity `warning` | Stops comparing to `"true"` | delete |
| `usb_bos_container_id` | hidden | No row | `identity.container_id` | None | rename (stays hidden) |
| `usb_capable_speed_mbps` | hidden | No row; `deriveLinkInfo` and `deriveCapabilityTile` parse it with `intProp` | `link.capable_speed_mbps` | Stops `Number.parseInt`: a `u`; it also replaces `usb_capable_speed` as the Capability row's source (`formatRate`), so it moves to dedicated | retype |
| `usb_capable_rx_lanes` | hidden | No row | `link.capable_rx_lanes` | A `u` instead of a decimal string | rename (stays hidden) |
| `usb_capable_tx_lanes` | hidden | No row | `link.capable_tx_lanes` | A `u` instead of a decimal string | rename (stays hidden) |
| `port.peer_id` | hidden | No row | `topology.peer_port_id` | None | rename (stays hidden) |
| `cable.trust.zero_vid` | dedicated | Cable-trust row in `populateDeviceRowMenu` ("vendor ID is zero"), compares `'true'` | `trust.flags` | Stops comparing to `"true"`: finds the `trust.flags` element with `code` `zero_vid` and styles it by its `severity` | retype |
| `cable.trust.vid_unknown` | dedicated | Cable-trust row, compares `'true'` | `trust.flags` | Finds the element with `code` `vid_unknown` | retype |
| `cable.trust.reserved_bits` | dedicated | Cable-trust row ("reserved bits set in Cable VDO"), compares `'true'` | `trust.flags` | Finds the element with `code` `reserved_bits` | retype |
| `transport.dp_altmode` | dedicated | DisplayPort pill, compares `'true'` | `typec.dp_active` | A `b` tested `=== true`; active only (FIX-08) | retype |
| `transport.tb` | dedicated | Thunderbolt pill, compares `'true'` | `typec.tb_active` | A `b` tested `=== true`; active only (FIX-08) | retype |
| `usb_link_verdict` | dedicated | Link row and its colors: `KNOWN_VERDICTS`, `VERDICT_STYLE_SUFFIXES`, `deriveLinkInfo`, `deriveCapabilityTile` compare `AtCapability`, `BelowCapability`, `Degraded` | `verdicts.data_rate` | Stops comparing Rust `Debug` names: reads the verdict's `code` (table 4.7) and `severity` | retype |
| `usb_capable_speed` | dedicated | Link row capability text (`capableText`), the daemon label verbatim | dropped: derivable from `link.capable_speed_mbps` | Stops showing a daemon label: usbee formats the number with `formatRate` | delete |
| `port.peer_state` | dedicated | Connector hint: `deriveLinkInfo` `peerState`, `PEER_STATES_KNOWN`, `deriveConnectorHint` | `topology.peer_port_state` | Token 4.13 (`not_attached`) instead of the kernel string; no reader remains | delete the reader (section 3); the key stays unread and hidden |
| `hub.ports_total` | dedicated | Hub Ports row, `deriveHubInfo` parses it with `intProp` | `topology.hub_ports_total` | Stops `Number.parseInt`: a `u` | retype |
| `hub.ports_used` | dedicated | Hub Ports row, `intProp`; `0` is a real answer | `topology.hub_ports_used` | A `u`; `0` stays a real answer, absence stays unknown | retype |
| `hub.power_budget_ma` | dedicated | Bus power row, `intProp`, and the client-side over-budget compare | `topology.hub_power_budget_ma` | A `u`; the over-budget compare goes to `verdicts.hub_power` (section 3) | retype |
| `hub.power_committed_ma` | dedicated | Bus power row, `intProp`, and the client-side over-budget compare | `topology.hub_power_committed_ma` | A `u`; the over-budget compare goes to `verdicts.hub_power` | retype |
| `usb_altmode_svids` | dedicated | Alt-mode row label: `deriveAltMode` splits the comma list of 4-digit hex and names `ff01` and `8087` | `typec.billboard_altmodes` | Stops splitting and hex-parsing: an `aa{sv}` whose elements carry `svid` as a `u` (`0xff01`), `mode` and `state` | retype |
| `transport.usb2` | dedicated | USB 2 pill, compares `'true'` | dropped: derivable from `link.speed_mbps` (1-480) | Stops comparing to `"true"`: the pill shows when `link.speed_mbps` is 1-480 | delete |
| `transport.usb3` | dedicated | USB 3 pill, compares `'true'` | dropped: derivable from `link.speed_mbps` (5000 or more) | Stops comparing to `"true"`: the pill shows when `link.speed_mbps` is 5000 or more | delete |
| `transport.usb4` | dedicated | USB 4 pill, compares `'true'` | `typec.usb4_active` | A `b` tested `=== true`; a known `false` is now published | retype |

Not in the table because usbee does not know them: the four Phase 1 keys of
design 6.2 (`transport.dp_advertised`, `transport.tb_advertised`,
`cable.decode_warning`, `cable.vpd`). Section 4 maps their Devices6 keys
(`typec.dp_advertised`, `typec.tb_advertised`, `trust.flags` elements of
kind `decode`, `cable.vpd`). One observation from the pill strip: its
`usb2 && device.category === 'TypeCPort'` branch is unreachable today,
because the daemon emits `transport.usb2` only on USB entries
(`src/summary.rs` `from_usb_device`); under Devices6 the same holds for
`link.speed_mbps`, so the branch can go with the key (inferred).

Second table: every tuple index `device-store.js` `unpackDeviceEntry` reads
from the Devices5 entry `(ssssssssssqqsa(ss)ius(uuus)(bsssb)a(usuuuub)i)`,
with its Devices6 location from design 6.1. `17.0` means element 0 of the
tuple at index 17; `19[].n` means element `n` of each PDO struct.

| Tuple index | Devices5 field | Devices6 location |
|---|---|---|
| 0 | `id` | core `id` (core position 0) |
| 1 | `category` | core `category` (core position 1), token 4.1 |
| 2 | `device_class` | `identity.device_class` |
| 3 | `device_subclass` | `identity.device_subclass` |
| 4 | `status` | core `status` (core position 2, no longer 4), token 4.2 |
| 5 | `headline` | core `headline` (core position 3) |
| 6 | `subtitle` | core `subtitle` (core position 4) |
| 7 | `icon` | core `icon` (core position 5) |
| 8 | `vendor` | `identity.vendor` |
| 9 | `product` | `identity.product` |
| 10 | `vendor_id` | `identity.vendor_id` |
| 11 | `product_id` | `identity.product_id` |
| 12 | `primary_driver` | `identity.driver` |
| 13 | `properties` | split across sections, per key as in the first table |
| 14 | `port_number` | `typec.port_number` |
| 15 | `link_speed_mbps` | `link.speed_mbps` |
| 16 | `usb_version` | `link.usb_version` |
| 17.0 | `power.power_in_mw` | `power.requested_mw` |
| 17.1 | `power.power_out_mw` | `power.sourcing_mw` |
| 17.2 | `power.contract_mw` | `power.contract_mw` |
| 17.3 | `power.power_role` | `power.role` |
| 18.0 | `charging_diag.present` | presence of `verdicts.charging` |
| 18.1 | `charging_diag.bottleneck` | `verdicts.charging` `code` (token 4.8) |
| 18.2 | `charging_diag.summary` | `verdicts.charging` `summary` |
| 18.3 | `charging_diag.detail` | `verdicts.charging` `detail` |
| 18.4 | `charging_diag.is_warning` | `verdicts.charging` `severity` `warning` |
| 19[].0 | `pdo_list[].index` | `power.pdos[].index` |
| 19[].1 | `pdo_list[].kind` | `power.pdos[].kind` (token 4.6) |
| 19[].2 | `pdo_list[].voltage_mv` | `power.pdos[].voltage_mv` |
| 19[].3 | `pdo_list[].max_voltage_mv` | `power.pdos[].max_voltage_mv` (absent for fixed supplies) |
| 19[].4 | `pdo_list[].current_ma` | `power.pdos[].current_ma` |
| 19[].5 | `pdo_list[].power_mw` | `power.pdos[].power_mw` |
| 19[].6 | `pdo_list[].is_active` | `power.pdos[].active` |
| 20 | `active_pdo_index` | dropped: the one `power.pdos` element with `active` true |

The tier sets of `property-policy.js` (`HIDDEN_KEYS`, `DEDICATED_KEYS`,
`GATED_KEYS`, `KNOWN_KEYS`) and `label-table.js` `LABEL_SPECS`, and so
`LABELLED_KEYS`, become sets of `section.key` strings, and the generic
property loop in `popover.js` `populateDeviceRowMenu` iterates the
flattened `section.key` pairs of `device.sections` (leaving out the
`verdicts` and `sources` sections, which are not rows, inferred) instead of
`device.properties`. Because the former positional fields now live in
sections too, the keys of the second table that other surfaces already show
(`identity.vendor`, `identity.product`, `identity.vendor_id`,
`identity.product_id`, `identity.driver`, `identity.device_class`,
`identity.device_subclass`, `typec.port_number`, `link.speed_mbps`,
`link.usb_version`, the `power` keys and `power.pdos`) join
`DEDICATED_KEYS`, or the loop would print them a second time (inferred).
Every Devices6 key usbee does not list keeps today's rule: technical tier,
raw key as its label, never a throw or a log. `formatValueForKey` takes the
typed value: numbers get the `UNIT_BY_KEY` suffix, booleans go through
`flagValueTable` only when `true`, arrays are joined, and token values go
through `valueTable`. `tests/forward-compat.test.js` keeps its KNOWN_KEYS
versus LABELLED_KEYS comparison unchanged in shape: every renderable known
key has a label and every labelled key is known. Its regex over
`LABEL_SPECS` (`[a-z0-9_.]+`) already accepts `section.key` strings.

## 9. Transition from Devices5 to Devices6

Per D-12 and design section 10: usbeehive 0.13.0 serves
`org.usbeehive.Devices5` and `org.usbeehive.Devices6` side by side on
`/org/usbeehive/Devices`, both fed the corrected values. Today's usbee
(2.11.0) keeps working against 0.13.0 through Devices5: its proxy's
`Version` read succeeds, so the version gate passes and the generation probe
never runs. The new usbee release switches to Devices6 outright. It carries
no Devices5 code path and no dual-interface logic, because every daemon it
accepts (0.13.0 or later) serves Devices6. Devices5 removal (not before
usbeehive 0.14.0, and only after this usbee release has shipped) therefore
breaks only usbee releases older than it.

### 9.1 Minimum daemon version

`src/daemon-status.js`: `MIN_USBEEHIVE_VERSION` moves from `'0.10.0'` to
`'0.13.0'`, the first daemon that serves Devices6 (D-12), and
`IFACE_GENERATION` moves from `5` to `6`. `isVersionAtLeast`, `UPDATE_CMD`,
`DaemonState` and `_probeInterfaceGeneration` keep their code. What each
`DaemonState` path does with old and new daemons:

| Daemon on the bus | `Version` read on the Devices6 proxy | Gate and probe | Resulting state |
|---|---|---|---|
| usbeehive 0.10.0 to 0.12.x (Devices5 only) | Unreadable: the object has no `org.usbeehive.Devices6`, so the cached property is `null` | `_applyVersionGate` fails closed and records `''`; the probe introspects, finds `Devices5` (5 is not above 6) and changes nothing | `OUT_OF_DATE`, showing `UPDATE_CMD` (`cargo install usbeehive --features=dbus && systemctl --user restart usbeehived`) |
| usbeehive older than 0.10.0 (Devices4 or before) | Unreadable, same reason | Same; the probe finds at most 4 | `OUT_OF_DATE` with `UPDATE_CMD` |
| usbeehive 0.13.0 or later serving Devices6 | `"0.13.0"` or later | Gate passes | `RUNNING` |
| A later daemon serving Devices6 and Devices7 | Readable on Devices6 | Gate passes | `RUNNING` (usbee keeps using Devices6) |
| A later daemon serving Devices7 only | Unreadable | The probe finds 7, which is above 6 | `TOO_NEW`: the user must update usbee |
| Another process owning `org.usbeehive.Devices` with no `org.usbeehive.Devices<N>` | Unreadable | The probe finds none | `OUT_OF_DATE` with an unknown version: the honest diagnosis (threat T-02-10) |

`TOO_NEW` is reached only when `Version` is unreadable, exactly as today.
Against a 0.12.x daemon the out-of-date message says "detected unknown",
because the Devices6 proxy cannot read the old daemon's `Version`. usbee may
read `Version` through `org.freedesktop.DBus.Properties.Get` on
`org.usbeehive.Devices5` inside the probe to name the old version, as an
optional refinement that keeps the state `OUT_OF_DATE` (inferred). `prefs.js`
has its own minimal proxy (`USBEEHIVE_IFACE_XML`, declaring only `Version`
on `org.usbeehive.Devices5`); it switches its interface name to
`org.usbeehive.Devices6` in the same change, or the preferences window
would keep gating through Devices5 and break when Devices5 is removed.

### 9.2 Mute-list migration

Per D-15 and threat T-02-09. Two GSettings keys replace `port-mutes` and
`data-rate-mutes` (names and types inferred):

| Key | Type | Default | Meaning |
|---|---|---|---|
| `verdict-mutes` | `a(sss)` | `[]` | (`id`, `family`, `headline`) triples. A `VerdictChanged` warning whose (`id`, `family`) pair is listed raises no notification. `headline` is stored so the preferences row can name the entry without a daemon lookup. |
| `verdict-mutes-migrated` | `b` | `false` | `true` once the one-time migration below has written `verdict-mutes` successfully |

The migration is a pure function in `src/notify-policy.js` (zero imports, so
bare-gjs CI tests it), `migratedVerdictMutes(portMutes, dataRateMutes,
verdictMutes, portLabel)`, returning the new `verdict-mutes` list:

1. Start from the current `verdict-mutes` entries, normalized as
   `dataRateMuteEntries` normalizes today (entries that are not three
   strings with a non-empty `id` and `family` are skipped).
2. For each `port-mutes` string N that parses as a non-negative integer
   (others are skipped, as `prefs.js` already skips poisoned entries): the
   triple (`typec:port<N>`, `charging`, `portLabel(N)`). The id form is the
   `typec:` row of design 2.1: `typec:` plus the kernel port name, which
   `src/sysfs/typec.rs` only accepts as `port<digits>`, and the kernel names
   the port with the same N that Devices5 sent as `port_number` (both come
   from `port<N>`), so `typec:port0` is the entry Devices5 called port 0.
   `portLabel` is the caller's `_('USB-C Port %d').format(N)`, translated
   once at migration time (inferred; the module itself stays free of
   gettext).
3. For each `data-rate-mutes` pair (`id`, `headline`) that
   `dataRateMuteEntries` keeps: the triple (`id`, `data_rate`,
   `headline || id`). Data-rate ids are `usb:` ids on both interfaces, so
   they carry over unchanged.
4. Add each triple only when no entry with the same (`id`, `family`) pair is
   present. An existing entry wins, so its headline is kept.

The caller runs it once per process start, in the extension process before
the notifier subscribes (`extension.js` `enable()` hands it to the
`Notifier`, inferred) and in `prefs.js` before the muted rows are built,
whichever runs first:

1. If `verdict-mutes-migrated` is `true`, stop.
2. Read `port-mutes`, `data-rate-mutes` and `verdict-mutes`; compute the
   merged list; write it to `verdict-mutes`.
3. Only if that write returns `true`, set `verdict-mutes-migrated` to
   `true`.

Why this neither drops nor duplicates a mute (T-02-09): the old keys are
read, never cleared, so a failed write leaves every mute where it was and
the next start retries; a run interrupted between steps 2 and 3, or two
processes migrating at once, recomputes the same union, and step 4 makes
the union idempotent (running it twice gives the result of running it
once). After the flag is set the old keys are never read again, so unmuting
an entry in `verdict-mutes` is not undone by a later run.

`port-mutes` and `data-rate-mutes` stay in the schema for one usbee release,
their descriptions marked deprecated and naming `verdict-mutes`, so a user
who downgrades to usbee 2.11.0 finds the mutes it wrote; new usbee never
writes them. The release after drops both keys (dconf keeps any stale value
harmlessly).

The mute action and the preferences list move to `verdict-mutes`. The
notification's single action ("Don't notify about this again") writes
(`id`, `family`, headline) through `withVerdictMute`, which replaces
`withDataRateMute` (idempotent, returns a new array). The notifier checks
`isVerdictMuted(entries, id, family)` live on every warning, as it reads
`port-mutes` live today. A `DevicesChanged` `reconnected` event rewrites the
`id` of every `verdict-mutes` entry found in `detail` `previous_ids` to the
member's new id (section 7). `prefs.js` lists `verdict-mutes` instead of the
two old lists: one row per triple, the headline clamped and escaped with
`GLib.markup_escape_text` as today, the subtitle by family ("Charging
warnings muted", "Data-rate warnings muted", else "Warnings muted",
inferred), and a trash button that removes that (`id`, `family`) entry
through `withoutVerdictMute`. It rebuilds on `changed::verdict-mutes`.

### 9.3 Store and unit-test impact

The store entry changes shape: `unpackDeviceEntry` returns
`{id, category, status, headline, subtitle, icon, sections}` with typed
section values (sections 5 and 8), so every test fixture built in the
Devices5 shape changes. In `tests/forward-compat.test.js` the `device()`
helper builds a Devices5-shaped store object (positional fields,
`properties` string pairs, the `power` object, `charging_diag`, `pdo_list`,
`active_pdo_index: -1`); it becomes a core-plus-sections builder, and the
named fixtures (`noBos`, `belowCapability`, `hubWithDeadCompanion`,
`atCapability`, `degraded`) keep their names and the machines they
describe, with typed values and a `data_rate` verdict instead of
`usb_link_verdict` strings. Per test file:

| Test file | Rewritten | Deleted with the code it covers |
|---|---|---|
| `tests/dbus-client.test.js` | The proxy double gains `GetDeviceRemote` and its `connectSignal` recorder expects `VerdictChanged` and `DevicesChanged`. "DeviceChanged — re-snapshots, never notifies" becomes "`DevicesChanged` `changed` refetches once per newer generation and never notifies", with the generation cases (newer refetches once, equal or older does nothing, daemon appearance resets the held value to `0`). "DataRate signals — subscribed, forwarded" becomes "`VerdictChanged` subscribed, unpacked once and forwarded", with a `cleared` case. The `_applyVersionGate` passing case moves from `'0.11.0'` to `'0.13.0'`, and a `'0.12.1'` daemon must fail. The daemon-is-newer probe test keeps its shape and compares against generation 6. | The direct `client._scheduleRefresh()` call and the debounce it simulates; the `dev?.headline \|\| id` pre-removal lookup check; the `DeviceAdded`/`DeviceRemoved`/`CapabilityDegraded`/`CapabilityRestored` notifier doubles (`onCapabilityDegraded`, `onDataRateDegraded` and friends) |
| `tests/daemon-status.test.js` | "MIN_USBEEHIVE_VERSION is '0.10.0'" becomes `'0.13.0'`; "IFACE_GENERATION is 5" becomes `6`; the `isVersionAtLeast` cases stay (they pass their own literals). The `prefs.js` import allowlist (`./src/daemon-status.js`, `./src/service-probe.js`) adds `./src/notify-policy.js`, which stays import-free, because `prefs.js` runs the migration (9.2). | None |
| `tests/forward-compat.test.js` | "dbus-client.js carries both new signals" checks `VerdictChanged` and `DevicesChanged` in `IFACE_XML` and `dbus-iface.xml`, and `INTERFACE_NAME = 'org.usbeehive.Devices6'`. The IFACE_XML byte-equality check stays word for word (the literal equals `dbus-iface.xml` less the DOCTYPE). The three SnapshotJson absence checks stay word for word (9.4 leaves `SnapshotJson` out). "Refresh is still declared" stays. The KNOWN_KEYS versus LABELLED_KEYS comparison stays in shape over `section.key` strings (section 8). "property-policy — unknown keys are contained" uses `section.key` literals. "notify-policy — data-rate mute list" becomes the verdict-mute list plus migration cases: run twice equals run once; poisoned `port-mutes` and `data-rate-mutes` entries are skipped; an existing (`id`, `family`) entry is neither duplicated nor overwritten. "notifier.js tiers the new signals correctly" becomes the single `VerdictChanged` path (severity `warning` only, `cleared` dismiss-only). `deriveLinkInfo`, `hasLinkIssue`, `deriveHubInfo`, `deriveAltMode`, `formatUsbId`, `maxPdoIndex`, `deriveCapabilityTile`, `verdictStyleClass` keep their sections with token and typed inputs. New: `unpackDeviceEntry` and the unpack helper over real `GLib.Variant` values (`(ssssssa{sv})`), proving no `GLib.Variant` leaves the boundary (section 5). | "Diagnose is still declared" (`Diagnose` is gone); "passes port.connect_type to the notifier" (`kindOf()` goes); "the connector hint names no socket and no cause" (`deriveConnectorHint` goes); the hardwired cases of "connect/disconnect toast discipline" (the `notable` flag replaces them; the scope cases stay); the suppression-window checks of the notifier section ("DataRateDegraded honours the suppression window"); `hasLinkIssue`'s over-budget comparison cases (the `hub_power` code replaces them) |
| `tests/service-probe.test.js` | Nothing: it covers the systemd unit probe, which does not touch the interface | None |

Each usbee test file is a bare-gjs script that counts `check()` results;
the counts change, the harness does not.

### 9.4 dbus-iface.xml

The proposed usbee `usbee@bitcreed.us/dbus-iface.xml` for Devices6: the
subset of design section 11 that usbee calls. It declares `ListDevices`,
`GetDevice`, `Refresh` (declared against a planned manual re-snapshot call
site, as today), the one property usbee reads (`Version`, for the gate),
and both signals. It leaves out `SnapshotJson` (usbee's forward-compat test
asserts it absent), `DeviceCount`, `SchemaVersion`, `Generation` and
`Features`, which usbee does not read (section 2, item 5 forbids reading the
cached `Generation`; inferred for the other three: a client may declare a
member when it gains a call site). Every element is copied from design
section 11 unchanged, annotation included.

```xml
<!DOCTYPE node PUBLIC "-//freedesktop//DTD D-BUS Object Introspection 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd">
<node>
  <interface name="org.usbeehive.Devices6">
    <method name="ListDevices">
      <arg type="a(ssssssa{sv})" direction="out" name="entries"/>
    </method>
    <method name="GetDevice">
      <arg type="s" direction="in" name="id"/>
      <arg type="(ssssssa{sv})" direction="out" name="entry"/>
    </method>
    <method name="Refresh">
      <arg type="u" direction="out" name="generation"/>
    </method>
    <property name="Version" type="s" access="read">
      <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="const"/>
    </property>
    <signal name="VerdictChanged">
      <arg type="s" name="id"/>
      <arg type="s" name="family"/>
      <arg type="s" name="change"/>
      <arg type="a{sv}" name="verdict"/>
    </signal>
    <signal name="DevicesChanged">
      <arg type="u" name="generation"/>
      <arg type="s" name="kind"/>
      <arg type="s" name="root_id"/>
      <arg type="a(ss)" name="members"/>
      <arg type="a{sv}" name="detail"/>
    </signal>
  </interface>
</node>
```

The `IFACE_XML` literal in `src/dbus-client.js` must be byte-equal to this
file less the DOCTYPE, as the existing forward-compat test enforces (it
strips the DOCTYPE from both and compares the rest). `INTERFACE_NAME`
becomes `'org.usbeehive.Devices6'`; `BUS_NAME` and `OBJECT_PATH` stay
(D-01). `prefs.js` `USBEEHIVE_IFACE_XML` declares only the `Version`
property of the same interface element (no test compares it).

## 10. Ordered usbee change list

In dependency order. All steps land in one usbee release; intermediate
states are development commits, never released. Paths are relative to
`usbee@bitcreed.us/` unless they start with `tests/`.

1. **Schema key and migration** (section 9.2). `schemas/org.gnome.shell.extensions.usbee.gschema.xml`
   adds `verdict-mutes` and `verdict-mutes-migrated` and marks `port-mutes`
   and `data-rate-mutes` deprecated; `src/notify-policy.js` gains
   `verdictMuteEntries`, `isVerdictMuted`, `withVerdictMute`,
   `withoutVerdictMute` and `migratedVerdictMutes`; `extension.js` (or
   `src/notifier.js` at construction) and `prefs.js` run the migration;
   `prefs.js` lists `verdict-mutes`. Tests: `tests/forward-compat.test.js`
   mute cases, `tests/daemon-status.test.js` allowlist.
2. **Interface declaration** (section 9.4). `dbus-iface.xml`, the
   `IFACE_XML` literal and `INTERFACE_NAME` in `src/dbus-client.js`, and
   `USBEEHIVE_IFACE_XML` in `prefs.js` move to `org.usbeehive.Devices6`.
   Tests: `tests/forward-compat.test.js` interface checks.
3. **Version floor and generation** (section 9.1). `src/daemon-status.js`
   `MIN_USBEEHIVE_VERSION` `'0.13.0'`, `IFACE_GENERATION` `6`. Tests:
   `tests/daemon-status.test.js`, the gate cases of `tests/dbus-client.test.js`.
4. **Unpacking and the store** (section 5). A new zero-import unpack helper
   module calling `recursiveUnpack()` once per value; `src/device-store.js`
   `unpackDeviceEntry` destructures the six core strings and unpacks
   `sections` once; `deriveTileText`, `deriveSubtitle` and `hasIssue` read
   `power.requested_mw`, `power.sourcing_mw`, `power.contract_mw`,
   `power.role`, `typec.port_number` and the `charging` verdict with
   tokens 4.1, 4.2 and 4.5; `src/device-icon.js` reads
   `identity.device_class` tokens 4.3. Tests: the `device()` fixture builder
   and the new unpack tests in `tests/forward-compat.test.js`.
5. **Key map** (section 8). `src/property-policy.js` tier sets and
   `src/label-table.js` `LABEL_SPECS`, `UNIT_BY_KEY`, `valueTable`,
   `flagValueTable` and `formatValueForKey` move to `section.key` strings
   and typed values; the property loop in `src/popover.js`
   `populateDeviceRowMenu` iterates flattened sections. Tests: the
   property-policy and label-table sections of `tests/forward-compat.test.js`.
6. **Link verdict** (section 3). `src/link-verdict.js` deletes `propsOf`,
   `intProp`, `deriveConnectorHint`, `PEER_STATES_KNOWN`,
   `SUPERSPEED_MBPS`, `HIGHSPEED_MBPS`, the `usb_link_degraded` check, the
   hub over-budget comparison and the comma splitting in `deriveAltMode`;
   `deriveLinkInfo`, `deriveCapabilityTile`, `verdictStyleClass`,
   `hasLinkIssue` and `deriveHubInfo` read the `data_rate`, `data_link` and
   `hub_power` verdicts (codes, `severity`, `culprit`, `facts`) and the typed
   `link` and `topology` keys. Tests: the link-verdict sections of
   `tests/forward-compat.test.js`.
7. **Notifier** (section 2, item 6). `src/notifier.js` gets one verdict
   entry point keyed and muted on (`id`, `family`), warning only, with
   gettext text from `code` and `facts`, and one device-change toast per
   `DevicesChanged` `added` or `removed` event with `detail` `notable`
   true, titled from `members`; it deletes `SUPPRESSION_WINDOW_US`,
   `onDaemonAppeared`'s window, `onCapabilityDegraded`,
   `onCapabilityRestored`, `onDataRateDegraded`, `onDataRateRestored`,
   `_emitDegraded`, `_emitDataRateDegraded`, `_muteByPort` and `_muteById`.
   `src/notify-policy.js` `shouldToastDeviceChange` drops the hardwired
   rule and compares tokens. Tests: the notifier and notify-policy sections
   of `tests/forward-compat.test.js`.
8. **D-Bus client** (section 2, items 2, 4, 5). `src/dbus-client.js`
   subscribes `VerdictChanged` and `DevicesChanged` through
   `addProxySignal`, unpacks `verdict` and `detail` once, applies verdicts
   to the store in place, refetches with `_snapshotImmediate()` only on a
   newer `generation` (reset to `0` on daemon appearance), moves per-id
   state and `verdict-mutes` ids on `reconnected`, and adds `GetDevice`. It
   deletes `_scheduleRefresh`, `_debounceId`, `_dropDebounce`, `kindOf()`,
   the pre-removal headline lookup and the seven old subscriptions. Tests:
   `tests/dbus-client.test.js`.
9. **Rendering** (sections 2, 4, 6, 7). `src/popover.js` `visibleDevices`,
   `populateDeviceRowMenu` (charging rows from the `charging` verdict, the
   trust row from `trust.state` and `trust.flags`, the USB ID row by
   absence, "Driver: not bound" by an absent `identity.driver`),
   `buildLinkBlock`, `buildHubBlock`, `buildAltModeBlock`,
   `buildTransportPillStrip` (`typec.dp_active`, `typec.tb_active`,
   `typec.usb4_active`, USB 2 and USB 3 pills from `link.speed_mbps`),
   `buildPdoListBlock` (`power.pdos`, tokens 4.6), the hub-depth caption
   and the `topology.via` grouping; `src/tile.js` `_applyVerdictClass` takes
   the token-based classes from `verdictTileStyleClasses()`. Tests: the
   popover and tile structural checks of `tests/forward-compat.test.js`.
10. **Tests** (section 9.3). Remaining fixture rewrites and deletions across
    `tests/dbus-client.test.js`, `tests/daemon-status.test.js` and
    `tests/forward-compat.test.js`; the full usbee suite passes against the
    new shape with no Devices5 fixture left.
11. **Release.** The usbee release that requires usbeehive 0.13.0: its
    version bump, `CHANGELOG.md` (requires usbeehive 0.13.0 or later;
    mutes migrate automatically; the old mute keys are deprecated), the
    `README.md` install note, and the packaged zip. It ships only after
    usbeehive 0.13.0 is published, because every user who updates usbee
    first would otherwise land in `OUT_OF_DATE` with an `UPDATE_CMD` that
    installs a daemon without Devices6.

## 11. Out of scope for this milestone

The ideas `02-CONTEXT.md` records as deferred, with no design here; neither
is part of this milestone:

- A daemon-side `tier` hint per key (default, technical, hidden), which would
  let usbee drop its `property-policy.js` tier sets: a follow-up, not
  required (section 8 keeps the tier sets in usbee).
- A hub-depth over-limit verdict (the USB tier limit): out of milestone
  scope (section 6).

The usbee code changes themselves belong to the usbee repository's own GSD
project, not to usbeehive: `.planning/REQUIREMENTS.md` lists "usbee code
changes" in its out-of-scope table ("Separate repo and GSD project") and
the adoption as FUT-04 ("usbee adoption of Devices6 (belongs to the usbee
repo)"). This spec is the input that project plans from; usbeehive ships
none of it.

Phase 2 success criteria (ROADMAP Phase 2), with the sections of the two
specs that satisfy each ("design" is `DBUS-V6-DESIGN-SPEC.md`, "consumer"
this file):

- SC1 (typed core plus `a{sv}` sections; a key/type/since entry for every
  milestone field; a published key never changes type; a missing key means
  unknown): design 2.1 (core `(ssssssa{sv})`, D-02), 2.2 (sections, D-03),
  3 (typing and evolution rules, D-04), 5 (key/type/since table: `battery`,
  `link.host_max_mbps` and `verdicts.data_link` for the data link,
  `link.tb_generation` and the other Thunderbolt link keys, `network`,
  `trust` and `verdicts.cable_trust`, `cable.emarker_chip_vendor`,
  `identity.vendor_source`, `identity.xid`, `topology.hub_depth_raw` and
  `topology.hub_depth_external`, `typec.dp_lanes`, `display`,
  `kernel.over_current_count` and `verdicts.fault`, `sources`).
- SC2 (one generic verdict shape, one verdict signal, a grouped change event
  with `reconnected`, replacing the per-family pairs): design 7.1 and 7.2
  (D-08, D-09), 8.1 `VerdictChanged`, 8.2 `DevicesChanged` (D-10, D-11),
  8.3 replaced Devices5 members; consumer 2 (items 2, 5, 6) and 3.
- SC3 (semantic-change ledger with old meaning, new meaning, and how
  Devices6 and the CHANGELOG carry it): design 9 (D-13); consumer 4 (usbee's
  reader of every ledger row).
- SC4 (serving decision: one object path, both interfaces with the corrected
  values, Devices5 signatures byte-identical and its tests frozen): design
  10 and 11 (D-12, the Devices5 deprecation annotation); consumer 9 (the
  transition for usbee).
- SC5 (consumer spec citing the usbee source, deletions, ledger-key uses,
  `recursiveUnpack()`, hub depth, Thunderbolt docks with their own xHCI):
  consumer 1 (sources at `63a2b20`: `notifier.js`, `dbus-client.js`,
  `link-verdict.js` and `popover.js` verdict rendering), 3 (deletions,
  D-15), 4 (ledger keys), 5 (`recursiveUnpack()`), 6 (hub depth, D-14), 7
  (Thunderbolt docks), and 8-10 (key map, transition, ordered change list).
