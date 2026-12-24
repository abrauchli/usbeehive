//! Text and JSON rendering for [`DeviceManager`].

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::{self, Write};

use serde_json::{json, Map, Value};
use usbeehive::bos::DataRateVerdict;
use usbeehive::datalink::{DataLinkCode, DataLinkVerdict};
use usbeehive::display::{connector_type_token, DisplayInfo, LiveMode};
use usbeehive::pd::{cable_current_label, cable_speed_label};
use usbeehive::power::watts_label;
use usbeehive::sources::{sources_for, Source};
use usbeehive::summary::{Category, DeviceSummary, PowerSummary, Status};
use usbeehive::text::escape_controls as term;
use usbeehive::thunderbolt::ThunderboltRouter;
use usbeehive::topology::Topology;
use usbeehive::trust::{FlagSeverity, TrustReport, TrustState};
use usbeehive::typec::TypeCCurrent;
use usbeehive::usb::{tree_roots, UsbDevice};
use usbeehive::usbclass;
use usbeehive::usbids::VendorSource;
use usbeehive::{DeviceManager, Family, LinkSpeed, NetAdapter, Severity, VerdictRef};

/// Machine property keys → English display labels. The daemon emits
/// machine keys only; the CLI text renderer owns the display vocabulary.
/// Unknown keys fall through to their raw form so adding a new property
/// key on the daemon side surfaces without an `output.rs` change (just
/// uglier).
fn property_label(key: &str) -> String {
    match key {
        "serial" => "Serial".into(),
        "mount" => "Mount".into(),
        "drivers" => "Drivers".into(),
        "data_role" => "Data role".into(),
        "power_mode" => "Power mode".into(),
        "pd_revision" => "PD revision".into(),
        "plug_orientation" => "Plug orientation".into(),
        "pd_contract" => "PD contract".into(),
        "cable_speed" => "Cable speed".into(),
        "cable_max_current" => "Cable max current".into(),
        "cable_max_power" => "Cable max power".into(),
        "cable_type" => "Cable type".into(),
        "cable_vendor" => "Cable vendor".into(),
        "charger_max" => "Charger max".into(),
        "usb_max_power_ma" => "Max bus power (mA)".into(),
        "usb_device" => "USB device".into(),
        // Capability (BOS) keys — see `crate::bos`.
        "usb_capable_speed" => "Device capable of".into(),
        "usb_capable_speed_mbps" => "Device capable of (Mbps)".into(),
        "usb_capable_gen" => "Device generation".into(),
        "usb_capable_rx_lanes" => "Capable RX lanes".into(),
        "usb_capable_tx_lanes" => "Capable TX lanes".into(),
        "usb_functional_floor_mbps" => "Needs at least (Mbps)".into(),
        "usb_link_limited_by" => "Limited by".into(),
        "usb_bos_container_id" => "Container ID".into(),
        "usb_altmode_svids" => "Alt-mode SVIDs".into(),
        "usb_altmode_state" => "Alt-mode state".into(),
        "usb_altmode_failure" => "Alt-mode failure".into(),
        // DisplayPort altmode lane count and pin assignment (LINK-09).
        "transport.dp_lanes" => "DisplayPort lanes".into(),
        "transport.dp_pin_assignment" => "DisplayPort pin assignment".into(),
        // Physical connector / port.
        "port.id" => "Port".into(),
        "port.peer_id" => "Companion port".into(),
        "port.peer_state" => "Companion port state".into(),
        "port.connect_type" => "Connector".into(),
        // Hub depth, root hub excluded (crate::topology::HubDepth).
        "topology.hub_depth_raw" => "Hubs above".into(),
        "topology.hub_depth_external" => "External hubs above".into(),
        "hub.ports_total" => "Hub ports".into(),
        "hub.ports_used" => "Hub ports in use".into(),
        // Power source / budget. Declared maxima, never measured draw.
        "power.source" => "Powered by".into(),
        "hub.power_budget_ma" => "Hub budget (mA)".into(),
        "hub.power_committed_ma" => "Hub committed (mA)".into(),
        // Kernel workarounds and hardware-database name.
        "kernel.quirks" => "Kernel workaround".into(),
        "product_db" => "Model (USB database)".into(),
        // USB network adapter (crate::net). Kernel facts, not verdicts.
        "net.ifname" => "Network interface".into(),
        "net.speed_mbps" => "Ethernet speed (Mbps)".into(),
        "net.duplex" => "Duplex".into(),
        "net.carrier" => "Carrier".into(),
        "net.operstate" => "Interface state".into(),
        "net.rx_errors" => "RX errors".into(),
        "net.tx_errors" => "TX errors".into(),
        "net.adapter_max_mbps" => "Adapter maximum (Mbps)".into(),
        // External monitors (DISP-01, DISP-02).
        "display.connector" => "Connector".into(),
        "display.pnp_id" => "Manufacturer code".into(),
        "display.edid_version" => "EDID version".into(),
        "display.top_mode" => "Top mode".into(),
        "display.live_mode" => "Live mode".into(),
        "display.via" => "Connected through".into(),
        other => other.into(),
    }
}

/// Display label for boolean-flag properties (the `transport.*` family
/// and the `cable.trust.*` family), or `None` for value-bearing keys.
///
/// Flag keys are only present in the bag when their condition fires —
/// absence means "off", presence means "on" — so the renderer prints
/// just the label, not `key: true`.
fn property_flag_label(key: &str) -> Option<&'static str> {
    Some(match key {
        "transport.usb2" => "USB 2.0 link",
        "transport.usb3" => "USB 3.x link",
        "transport.usb4" => "USB4 link",
        "transport.dp_altmode" => "DisplayPort altmode",
        "transport.tb" => "Thunderbolt 3 altmode",
        // Offered by the partner but not entered (the active keys above
        // mean entered). Facts, not warnings — normal style.
        "transport.dp_advertised" => "DisplayPort altmode advertised (not entered)",
        "transport.tb_advertised" => "Thunderbolt 3 altmode advertised (not entered)",
        // A note, not a warning: a zero VID usually means an unprogrammed
        // or generic e-marker, not a fake cable. Normal style.
        "cable.trust.zero_vid" => "Cable note: vendor ID is zero; the e-marker may be unprogrammed",
        "cable.trust.vid_unknown" => "Cable trust: unknown VID",
        "cable.trust.reserved_bits" => "Cable trust: reserved bits set",
        // A hint, not a trust warning — renders in the normal style.
        "cable.no_emarker" => "No cable e-marker visible (3A limit may apply)",
        // A fact, not a warning — renders in the normal style.
        "cable.vpd" => "VCONN-powered device on the cable path (not a cable)",
        // The USB 2 half of a SuperSpeed hub came up without its twin: the
        // SuperSpeed link is missing, not the hub (crate::bos::attribute).
        "usb_link_companion_missing" => {
            "Only the USB 2 half of the hub above came up; its SuperSpeed link (cable or host port) did not"
        }
        // Not a fault: the kernel simply never read this device's BOS.
        "usb_bos_suppressed" => "Capability unknown (kernel suppresses BOS for this device)",
        _ => return None,
    })
}

/// The Devices6 `section.key` whose source labels the Devices5 property
/// `key` in text (OUT-01); `None` for a property that is never labeled.
fn property_source_key(key: &str) -> Option<&'static str> {
    Some(match key {
        "cable_speed" => "cable.speed",
        "cable_max_current" => "cable.current",
        "cable_max_power" => "cable.max_power_mw",
        "cable_type" => "cable.type",
        "cable_vendor" => "cable.vendor",
        "charger_max" => "power.charger_max_mw",
        "pd_contract" => "power.contract_mv",
        "usb_max_power_ma" => "power.declared_max_ma",
        "usb_capable_speed" | "usb_capable_speed_mbps" => "link.capable_speed_mbps",
        "usb_capable_gen" => "link.capable_gen",
        "usb_capable_rx_lanes" => "link.capable_rx_lanes",
        "usb_capable_tx_lanes" => "link.capable_tx_lanes",
        "usb_functional_floor_mbps" => "link.functional_floor_mbps",
        "product_db" => "identity.product_db",
        "kernel.quirks" => "kernel.quirks",
        "net.speed_mbps" => "network.speed_mbps",
        "net.duplex" => "network.duplex",
        "net.carrier" => "network.carrier",
        "net.rx_errors" => "network.rx_errors_count",
        "net.tx_errors" => "network.tx_errors_count",
        "net.adapter_max_mbps" => "network.adapter_max_mbps",
        "display.pnp_id" => "display.pnp_id",
        "display.edid_version" => "display.edid_version",
        "display.top_mode" => "display.max_width_px",
        "display.live_mode" => "display.live_width_px",
        _ => return None,
    })
}

/// The source of the Devices5 property `key`, from the entry's
/// [`sources_for`] map.
fn property_source(sources: &BTreeMap<&'static str, Source>, key: &str) -> Option<Source> {
    property_source_key(key).and_then(|k| sources.get(k).copied())
}

/// The dim trailing source tag (` [charger claim]`), empty without a
/// source. Formatter text: never passed through `term`.
fn source_tag(source: Option<Source>) -> String {
    source.map_or_else(String::new, |s| format!(" {DIM}[{}]{RESET}", s.label()))
}

/// Render one property as a bullet line, handling both flag-style
/// (`{label}` when value == "true") and value-bearing (`{label}: {value}`).
/// A value-bearing line ends with the dim tag of `source`; flag lines and
/// the two yellow cable warnings never carry one. `devices` names the entry a
/// value links to ([`text_value`]).
fn write_property<W: Write>(
    w: &mut W,
    key: &str,
    value: &str,
    source: Option<Source>,
    devices: &[DeviceSummary],
) -> io::Result<()> {
    if let Some(label) = property_flag_label(key) {
        if value == "true" {
            // Cable-trust flags are warnings; color them yellow so they
            // stand out against the routine transport / link bullets. The
            // zero-VID flag is a hedged note, not a warning (normal style).
            let warning = (key.starts_with("cable.trust.") && key != "cable.trust.zero_vid")
                || key == "usb_link_companion_missing";
            let color = if warning { YELLOW } else { "" };
            return writeln!(w, "  {DIM}• {RESET}{color}{label}{RESET}");
        }
        // Unexpected non-"true" value on a flag key — fall through to
        // the raw renderer so we don't silently swallow the data.
    }
    // Value-bearing warning: a slow cable on a fast device is the app's
    // headline use case — same yellow as the cable.trust.* flags.
    if key == "cable.data_speed_limit" {
        return writeln!(
            w,
            "  {DIM}• {RESET}{YELLOW}Cable limits data to {}{RESET}",
            term(value)
        );
    }
    // The e-marker uses reserved speed/current encodings: a yellow warning
    // naming them (the ratings themselves read "Reserved").
    if key == "cable.decode_warning" {
        return writeln!(
            w,
            "  {DIM}• {RESET}{YELLOW}Cable e-marker warning: {}{RESET}",
            term(value)
        );
    }
    // Unknown keys fall through to their raw (device-reachable) form, so
    // the label is escaped as well as the value.
    writeln!(
        w,
        "  {DIM}• {RESET}{}: {}{}",
        term(&property_label(key)),
        term(&text_value(key, value, devices)),
        source_tag(source)
    )
}

/// The value the text views print for the property `key` of `dev`: the
/// charger's maximum with its fraction of a watt, which the frozen Devices5
/// property cuts off (`7W` for 7.5 W), and every other value as is. The CLI
/// JSON keeps the property's value.
fn exact_value<'a>(dev: &DeviceSummary, key: &str, value: &'a str) -> Cow<'a, str> {
    match (key, &dev.power_delivery) {
        ("charger_max", Some(pd)) => watts_label(pd.max_source_power_mw).into(),
        _ => value.into(),
    }
}

/// A property value in words for the text views: the clear machine tokens
/// and display modes spelled out, and an entry id as that entry's headline.
/// Everything else as is. The result can hold device strings, so the caller
/// escapes it. The CLI JSON keeps the tokens.
fn text_value<'a>(key: &str, value: &'a str, devices: &'a [DeviceSummary]) -> Cow<'a, str> {
    match (key, value) {
        ("power_mode", "usb_power_delivery") => "USB Power Delivery".into(),
        ("power_mode", "default") => "USB default power".into(),
        ("net.carrier", "true") => "yes".into(),
        ("net.carrier", "false") => "no".into(),
        ("usb_device" | "display.via", id) => match devices.iter().find(|d| d.id() == id) {
            Some(d) => d.headline.as_str().into(),
            None => match id.strip_prefix("typec:port") {
                Some(n) => format!("USB-C Port {n}").into(),
                None => id.into(),
            },
        },
        // `3440x1440@99.98`; an unexpected shape prints raw.
        ("display.top_mode" | "display.live_mode", mode) => {
            mode_text(mode).map_or(mode.into(), Cow::from)
        }
        _ => value.into(),
    }
}

/// `3440x1440@99.98` as `3440×1440 at 99.98 Hz`; `None` when the value is
/// not in that shape (it then prints raw).
fn mode_text(value: &str) -> Option<String> {
    let (size, hz) = value.split_once('@')?;
    let (wpx, hpx) = size.split_once('x')?;
    let (wpx, hpx): (u32, u32) = (wpx.parse().ok()?, hpx.parse().ok()?);
    let hz: f64 = hz.parse().ok()?;
    Some(format!("{wpx}×{hpx} at {hz:.2} Hz"))
}

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const ITALIC: &str = "\x1b[3m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const BLUE: &str = "\x1b[34m";
const CYAN: &str = "\x1b[36m";
const MAGENTA: &str = "\x1b[35m";
const BRIGHT_BLACK: &str = "\x1b[90m";
const BRIGHT_BLUE: &str = "\x1b[94m";
const BRIGHT_MAGENTA: &str = "\x1b[95m";

/// The 12 SGR sequences the formatter owns. Device strings reach the text
/// views only through `term()` (FIX-09), which escapes every control, so
/// these are the only raw ESC bytes a text view can carry; the plain
/// render removes exactly these and nothing else (never a generic ANSI
/// strip, which could hide a device escape). Mirrors `SGR_TAGS` in
/// `tests/golden.rs`.
const FORMATTER_SGR: [&str; 12] = [
    RESET,
    BOLD,
    DIM,
    ITALIC,
    GREEN,
    YELLOW,
    BLUE,
    CYAN,
    MAGENTA,
    BRIGHT_BLACK,
    BRIGHT_BLUE,
    BRIGHT_MAGENTA,
];

/// `bytes` without the formatter's 12 SGR sequences ([`FORMATTER_SGR`]).
/// The sequences are prefix-free, so one left-to-right pass removes each
/// occurrence; every other byte is copied unchanged.
fn strip_formatter_sgr_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b {
            if let Some(sgr) = FORMATTER_SGR
                .iter()
                .find(|sgr| bytes[i..].starts_with(sgr.as_bytes()))
            {
                i += sgr.len();
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// When the CLI colors its text output (`--color`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum ColorChoice {
    /// Color only when stdout is a terminal; `NO_COLOR` turns it off and
    /// `CLICOLOR_FORCE` turns it on (and wins over `NO_COLOR`).
    Auto,
    /// Always color, whatever stdout is and whatever the environment says.
    Always,
    /// Never color.
    Never,
}

/// Whether the text views are colored. Pure: the caller passes whether
/// stdout is a terminal and the raw `NO_COLOR` / `CLICOLOR_FORCE` values.
///
/// `Always` and `Never` override the environment. `Auto` colors when
/// `CLICOLOR_FORCE` is set, non-empty and not `"0"`; otherwise not when
/// `NO_COLOR` is set and non-empty; otherwise only on a terminal.
pub fn color_enabled(
    choice: ColorChoice,
    is_tty: bool,
    no_color: Option<&std::ffi::OsStr>,
    clicolor_force: Option<&std::ffi::OsStr>,
) -> bool {
    match choice {
        ColorChoice::Always => true,
        ColorChoice::Never => false,
        ColorChoice::Auto => {
            if clicolor_force.is_some_and(|v| !v.is_empty() && v != "0") {
                true
            } else if no_color.is_some_and(|v| !v.is_empty()) {
                false
            } else {
                is_tty
            }
        }
    }
}

/// Render through `render`, colored straight into `w`, or plain: rendered
/// into a buffer through the same code, then written without the
/// formatter's SGR sequences.
fn render_colored<W: Write>(
    w: &mut W,
    color: bool,
    render: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    if color {
        return render(w);
    }
    let mut buf = Vec::new();
    render(&mut buf)?;
    w.write_all(&strip_formatter_sgr_bytes(&buf))
}

/// Render the manager's current snapshot as text, colorized when `color`.
pub fn print_text<W: Write>(
    w: &mut W,
    mgr: &DeviceManager,
    show_raw: bool,
    color: bool,
) -> io::Result<()> {
    render_colored(w, color, |mut w| {
        print_text_iter(&mut w, mgr.devices(), show_raw)
    })
}

fn print_text_iter<W: Write>(
    w: &mut W,
    devices: &[DeviceSummary],
    show_raw: bool,
) -> io::Result<()> {
    if devices.is_empty() {
        return writeln!(w, "No USB devices found.");
    }
    for (i, dev) in devices.iter().enumerate() {
        if i > 0 {
            writeln!(w)?;
        }
        let color = match dev.category {
            Category::TypeCPort => CYAN,
            Category::Hub => BLUE,
            Category::UsbDevice => GREEN,
            Category::Display | Category::ThunderboltDevice | Category::ThunderboltPeer => MAGENTA,
        };
        writeln!(w, "{BOLD}{color}{}{RESET}", term(&dev.headline))?;
        if !dev.subtitle.is_empty() {
            writeln!(w, "  {}", term(&dev.subtitle))?;
        }
        let sources = sources_for(dev);
        let tag = |key: &str| source_tag(sources.get(key).copied());
        // Render the typed top-level fields first — link speed, version,
        // VID:PID — then the looser properties bag. A Thunderbolt entry
        // shows its lanes and class instead of a USB speed tier.
        if let Some(r) = &dev.tb_router {
            write_tb_lines(w, r)?;
        } else if dev.link_speed_mbps > 0 {
            let label = usbeehive::usb::link_speed_tier(dev.link_speed_mbps).label();
            writeln!(w, "  {DIM}• {RESET}{label}{}", tag("link.speed_mbps"))?;
        }
        if !dev.usb_version.is_empty() {
            writeln!(
                w,
                "  {DIM}• {RESET}USB {}{}",
                term(&dev.usb_version),
                tag("link.usb_version")
            )?;
        }
        if dev.vendor_id != 0 || dev.product_id != 0 {
            // A usb.ids name (D-24) follows the IDs; the built-in table's
            // name is already in the subtitle.
            let db_name = match &dev.vendor_db {
                Some(v) if v.source == VendorSource::UsbIds => {
                    format!(" ({}){}", term(&v.name), tag("identity.vendor"))
                }
                _ => String::new(),
            };
            writeln!(
                w,
                "  {DIM}• {RESET}VID:PID {:04x}:{:04x}{db_name}",
                dev.vendor_id, dev.product_id
            )?;
        }
        if !dev.primary_driver.is_empty() {
            writeln!(
                w,
                "  {DIM}• {RESET}Driver: {}{}",
                term(&dev.primary_driver),
                tag("identity.driver")
            )?;
        }
        write_power_lines(w, &dev.live_power(), &sources, sinking_typec_level(dev))?;
        for (key, value) in &dev.properties {
            // `usb_max_power_ma` is shown in mA — the daemon emits the raw
            // descriptor value (bMaxPower), so don't multiply.
            if !hidden_in_text(dev, key) && !said_in_prose(dev, key, value) {
                let value = exact_value(dev, key, value);
                write_property(w, key, &value, property_source(&sources, key), devices)?;
            }
        }
        if let Some(r) = &dev.trust {
            write_trust(w, r, dev)?;
        }
        write_tb_route(w, dev)?;
        if shows_data_link(dev, devices) {
            if let Some(v) = &dev.data_link {
                write_data_link(w, v)?;
            }
        }
        write_charging(w, dev)?;
        write_data_rate(w, dev)?;
        // The network verdict and an over-budget hub as one finding line
        // each. A `notice`, so no warning glyph.
        for v in dev.verdicts() {
            let label = match (v.family, v.severity) {
                (Family::Network, _) => "Network",
                (Family::HubPower, Severity::Notice) => "Hub power",
                _ => continue,
            };
            writeln!(w, "  {DIM}• {RESET}{label}: {}", term(&v.summary))?;
            if !v.detail.is_empty() {
                writeln!(w, "    {DIM}{}{RESET}", term(&v.detail))?;
            }
        }
        write_display_verdict(w, dev)?;
        if let Some(pd) = &dev.power_delivery {
            if !pd.source_capabilities.is_empty() {
                // The partner of a sourcing port is no charger, so its
                // heading carries no `[charger claim]` tag either.
                if dev.is_sourcing() {
                    writeln!(w, "  {BOLD}Partner's source profiles:{RESET}")?;
                } else {
                    writeln!(w, "  {BOLD}Charger profiles:{RESET}{}", tag("power.pdos"))?;
                }
                for pdo in &pd.source_capabilities {
                    let marker = if pdo.is_active {
                        format!("{GREEN} ◀ active{RESET}")
                    } else {
                        String::new()
                    };
                    // A battery supply declares its power, not a current.
                    let current = match pdo.current_ma {
                        0 => String::new(),
                        _ => format!(" @ {}", pdo.current_label()),
                    };
                    writeln!(
                        w,
                        "    {}{current} — {}{marker}",
                        pdo.voltage_label(),
                        pdo.power_label()
                    )?;
                }
            }
        }
        if show_raw {
            let attrs = dev
                .usb_device
                .as_ref()
                .map(|u| &u.raw_attributes)
                .or_else(|| dev.typec_port.as_ref().map(|t| &t.raw_attributes))
                .or_else(|| dev.tb_router.as_ref().map(|r| &r.raw_attributes));
            if let Some(attrs) = attrs {
                if !attrs.is_empty() {
                    writeln!(w, "  {DIM}Raw sysfs attributes:{RESET}")?;
                    for (k, v) in attrs.iter() {
                        writeln!(w, "    {} = {}", term(k), term(v))?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Render the bus topology as a tree, colorized when `color`.
///
/// Color encodes the upstream link speed of each node (see `speed_color`).
/// Hubs render in italic. Type-C ports are listed above the tree, external
/// monitors below it.
pub fn print_tree<W: Write>(w: &mut W, mgr: &DeviceManager, color: bool) -> io::Result<()> {
    render_colored(w, color, |mut w| print_tree_colored(&mut w, mgr))
}

/// [`print_tree`] with color.
fn print_tree_colored<W: Write>(w: &mut W, mgr: &DeviceManager) -> io::Result<()> {
    let mut printed_anything = false;
    let displays: Vec<&DeviceSummary> = mgr
        .devices()
        .iter()
        .filter(|s| s.category == Category::Display)
        .collect();

    for s in mgr.devices() {
        if s.category == Category::TypeCPort {
            print_typec_summary(w, s, mgr.devices())?;
            printed_anything = true;
        }
    }
    for s in mgr.devices() {
        if let Some(r) = &s.tb_router {
            print_tb_summary(w, s, r, shows_data_link(s, mgr.devices()))?;
            printed_anything = true;
        }
    }

    let usb = mgr.usb_devices();
    let net = &mgr.snapshot().net_adapters;
    // An empty root hub is not worth a block: with nothing else to show, the
    // tree says so instead of printing a bare legend.
    let roots: Vec<_> = tree_roots(usb)
        .into_iter()
        .filter(|r| !(r.is_root_hub && r.children.is_empty()))
        .collect();
    // The gap after the Type-C/Thunderbolt block only when something follows
    // it: a root block or the legend, or the Displays block.
    if printed_anything && (!roots.is_empty() || !displays.is_empty()) {
        writeln!(w)?;
    }
    if roots.is_empty() {
        if !printed_anything && displays.is_empty() {
            return writeln!(w, "No USB devices found.");
        }
        // The gap above was written because the Displays block follows.
        return print_displays(w, &displays, mgr.devices(), false);
    }

    let mut last_was_root_block = false;
    for root in roots {
        if last_was_root_block {
            writeln!(w)?;
        }
        print_root(w, root, net)?;
        last_was_root_block = true;
    }

    writeln!(w)?;
    print_legend(w)?;
    print_displays(w, &displays, mgr.devices(), true)
}

/// The "Displays" block: one external monitor each, after the USB tree.
/// `devices` is the whole snapshot, `gap` puts a blank line before the block.
fn print_displays<W: Write>(
    w: &mut W,
    displays: &[&DeviceSummary],
    devices: &[DeviceSummary],
    gap: bool,
) -> io::Result<()> {
    if displays.is_empty() {
        return Ok(());
    }
    if gap {
        writeln!(w)?;
    }
    writeln!(w, "{BOLD}Displays{RESET}")?;
    for dev in displays {
        writeln!(w, "{BOLD}{MAGENTA}{}{RESET}", term(&dev.headline))?;
        if !dev.subtitle.is_empty() {
            writeln!(w, "  {}", term(&dev.subtitle))?;
        }
        let sources = sources_for(dev);
        for (key, value) in &dev.properties {
            write_property(w, key, value, property_source(&sources, key), devices)?;
        }
        write_display_verdict(w, dev)?;
    }
    Ok(())
}

/// The entry's `display` verdict (DISP-03): `✓` for `fine`, `⚠` for a
/// notice, a dim `•` for `unknown_mode`, then the detail dimmed.
fn write_display_verdict<W: Write>(w: &mut W, dev: &DeviceSummary) -> io::Result<()> {
    let Some(v) = display_verdict(dev) else {
        return Ok(());
    };
    match (v.code, v.severity) {
        ("fine", _) => writeln!(w, "  {GREEN}✓ {}{RESET}", term(&v.summary))?,
        (_, Severity::Notice | Severity::Warning) => {
            writeln!(w, "  {YELLOW}⚠ {}{RESET}", term(&v.summary))?
        }
        _ => writeln!(w, "  {DIM}• {RESET}{}", term(&v.summary))?,
    }
    if !v.detail.is_empty() {
        writeln!(w, "    {DIM}{}{RESET}", term(&v.detail))?;
    }
    Ok(())
}

/// The `display` family verdict of an entry, if it carries one.
fn display_verdict(dev: &DeviceSummary) -> Option<VerdictRef> {
    dev.verdicts()
        .into_iter()
        .find(|v| v.family == Family::Display)
}

fn print_typec_summary<W: Write>(
    w: &mut W,
    dev: &DeviceSummary,
    devices: &[DeviceSummary],
) -> io::Result<()> {
    writeln!(w, "{BOLD}{CYAN}{}{RESET}", term(&dev.headline))?;
    if !dev.subtitle.is_empty() {
        writeln!(w, "  {}", term(&dev.subtitle))?;
    }
    let sources = sources_for(dev);
    write_power_lines(w, &dev.live_power(), &sources, sinking_typec_level(dev))?;
    for (key, value) in &dev.properties {
        if !hidden_in_text(dev, key) {
            let value = exact_value(dev, key, value);
            write_property(w, key, &value, property_source(&sources, key), devices)?;
        }
    }
    if let Some(r) = &dev.trust {
        write_trust(w, r, dev)?;
    }
    write_tb_route(w, dev)?;
    if let Some(v) = &dev.data_link {
        write_data_link(w, v)?;
    }
    write_charging(w, dev)
}

/// The charging verdict of a Type-C port: yellow `⚠` for a warning, green
/// `✓` otherwise, then the detail dimmed. Nothing on a port that powers its
/// partner ([`DeviceSummary::charging_verdict`]).
fn write_charging<W: Write>(w: &mut W, dev: &DeviceSummary) -> io::Result<()> {
    let Some(diag) = dev.charging_verdict() else {
        return Ok(());
    };
    if diag.is_warning {
        writeln!(w, "  {YELLOW}⚠ {}{RESET}", term(&diag.summary))?;
    } else {
        writeln!(w, "  {GREEN}✓ {}{RESET}", term(&diag.summary))?;
    }
    if !diag.detail.is_empty() {
        writeln!(w, "    {DIM}{}{RESET}", term(&diag.detail))?;
    }
    Ok(())
}

/// The data-rate verdict of a USB device: a yellow `⚠` when the link is below
/// what the device needs, otherwise a plain bullet, then the detail dimmed.
/// The detail can name a hub by its product string.
fn write_data_rate<W: Write>(w: &mut W, dev: &DeviceSummary) -> io::Result<()> {
    let Some(a) = dev
        .data_rate
        .as_ref()
        .filter(|a| a.verdict != DataRateVerdict::Unknown)
    else {
        return Ok(());
    };
    if a.is_warning {
        writeln!(w, "  {YELLOW}⚠ {}{RESET}", term(&a.summary))?;
    } else {
        writeln!(w, "  {DIM}• {RESET}{}", term(&a.summary))?;
    }
    if !a.detail.is_empty() {
        writeln!(w, "    {DIM}{}{RESET}", term(&a.detail))?;
    }
    Ok(())
}

/// True for a property the list view leaves out because it says the same in
/// words: the data-rate verdict and its warning flag ([`write_data_rate`]),
/// the limiting hub when that verdict's detail names it, and the capable
/// speed in Mbps next to its label. The CLI JSON keeps them all.
fn said_in_prose(dev: &DeviceSummary, key: &str, value: &str) -> bool {
    match key {
        "usb_link_verdict" | "usb_link_degraded" => true,
        "usb_link_limited_by" => dev
            .data_rate
            .as_ref()
            .is_some_and(|a| a.detail.contains(value)),
        "usb_capable_speed_mbps" => dev.properties.iter().any(|(k, _)| k == "usb_capable_speed"),
        _ => false,
    }
}

/// Property keys that only mean something with USB PD in use.
const PD_ONLY_KEYS: &[&str] = &["pd_revision", "pd_contract"];

/// True for a property the CLI text and JSON views leave out: one shown
/// graded elsewhere ([`graded_elsewhere`]), a PD-only key
/// ([`PD_ONLY_KEYS`]) on a Type-C port that runs without USB PD
/// (`TypeCPort::uses_usb_pd`), or the charger's maximum on a port that
/// powers its partner. All stay in `properties` for Devices5.
fn hidden_property(dev: &DeviceSummary, key: &str) -> bool {
    graded_elsewhere(dev, key)
        || (PD_ONLY_KEYS.contains(&key) && !may_use_usb_pd(dev))
        || (key == "charger_max" && dev.is_sourcing())
}

/// True for a property the text views leave out: every [`hidden_property`],
/// and the system-wide USB4 flag on a port that is not known to carry the
/// USB4 link ([`DeviceSummary::usb4_active`]). The CLI JSON keeps that flag,
/// as Devices5 does.
fn hidden_in_text(dev: &DeviceSummary, key: &str) -> bool {
    hidden_property(dev, key) || (key == "transport.usb4" && dev.usb4_active != Some(true))
}

/// False only for a Type-C port that runs without USB PD.
fn may_use_usb_pd(dev: &DeviceSummary) -> bool {
    dev.typec_port.as_ref().is_none_or(|p| p.uses_usb_pd())
}

/// `true` when the Devices5 property `key` of `dev` is shown by the graded
/// trust lines instead (the legacy `cable.trust.*` and `cable.decode_warning`
/// keys, and `cable_vendor` when the VID is an e-marker chip maker's; they
/// all stay in `properties` for Devices5).
fn graded_elsewhere(dev: &DeviceSummary, key: &str) -> bool {
    if dev.trust.is_none() {
        return false;
    }
    let chip = dev
        .cable
        .as_ref()
        .is_some_and(|c| c.emarker_chip_vendor.is_some());
    key.starts_with("cable.trust.")
        || key == "cable.decode_warning"
        || (chip && key == "cable_vendor")
}

/// The graded cable trust under a Type-C port (D-15): "e-marker chip by X"
/// when the VID is a chip maker's (D-16), "Cable claimed XID 0x…" when the
/// e-marker declares one (D-22), "Cable matches fingerprint: …" for a match
/// in the user's fingerprints file (D-23), then "Cable trust: {state}" and
/// one indented line per flag. Warnings, a warned state and an EPR
/// contradiction are yellow, a proven state green; notes use the normal
/// style.
fn write_trust<W: Write>(w: &mut W, r: &TrustReport, dev: &DeviceSummary) -> io::Result<()> {
    if let Some(chip) = dev.cable.as_ref().and_then(|c| c.emarker_chip_vendor) {
        writeln!(w, "  {DIM}• {RESET}e-marker chip by {chip}")?;
    }
    // The e-marker's cert_stat VDO (vdos[1]): a USB-IF XID it claims,
    // never verified (D-18, D-22: CLI text only).
    if let Some(xid) = dev
        .typec_port
        .as_ref()
        .and_then(|p| p.cable.as_ref())
        .and_then(|c| c.identity.as_ref())
        .and_then(|id| id.vdos.get(1).copied())
        .filter(|&x| x != 0)
    {
        writeln!(w, "  {DIM}• {RESET}Cable claimed XID 0x{xid:x}")?;
    }
    // A name from the user's fingerprints file (LINK-08): a lookup on the
    // e-marker's claims, not a trust signal (D-23).
    if let Some(name) = dev
        .cable
        .as_ref()
        .and_then(|c| c.fingerprint_name.as_deref())
    {
        writeln!(
            w,
            "  {DIM}• {RESET}Cable matches fingerprint: {} (by the e-marker's own claims)",
            term(name)
        )?;
    }
    // LINK-05: a green "proven"; a warned state, an EPR contradiction or a
    // proven cable that still carries a warning is yellow (no red tier). The
    // flags below keep their own colors.
    let (color, reset) = if r.epr_contradiction() || r.warnings() > 0 {
        (YELLOW, RESET)
    } else {
        match r.state {
            TrustState::Proven => (GREEN, RESET),
            TrustState::Warned => (YELLOW, RESET),
            TrustState::Clean | TrustState::Noted | TrustState::NotRead => ("", ""),
        }
    };
    writeln!(
        w,
        "  {DIM}• {RESET}{color}Cable trust: {}{reset}",
        r.state_sentence()
    )?;
    for f in &r.flags {
        let (color, reset) = match f.severity {
            FlagSeverity::Warning => (YELLOW, RESET),
            FlagSeverity::Note => ("", ""),
        };
        writeln!(
            w,
            "    {color}{}: {}{reset}",
            f.severity.wire_token(),
            f.sentence(r.vendor_id)
        )?;
    }
    Ok(())
}

/// The CLI JSON `trust` object of a Type-C port with a cable: the state, the
/// `cable_trust` code and every flag. Unknown figures are absent keys.
fn trust_json(r: &TrustReport) -> Value {
    let mut o = Map::new();
    o.insert("state".into(), Value::String(r.state.wire_token().into()));
    o.insert("code".into(), Value::String(r.code().into()));
    let flags = r
        .flags
        .iter()
        .map(|f| {
            json!({
                "code": f.code.wire_token(),
                "severity": f.severity.wire_token(),
                "kind": f.kind.wire_token(),
            })
        })
        .collect();
    // Not read: no flag is possible, so no list (like Devices6).
    if r.state != TrustState::NotRead {
        o.insert("flags".into(), Value::Array(flags));
    }
    for (k, x) in [
        ("provenSpeedMbps", r.proven_speed_mbps),
        ("provenPowerMW", r.proven_power_mw),
        ("cableMaxMbps", r.cable_max_mbps),
    ] {
        if let Some(x) = x {
            o.insert(k.into(), Value::Number(x.into()));
        }
    }
    Value::Object(o)
}

/// "Thunderbolt route 0-1" under a Type-C port joined to a router (D-07).
fn write_tb_route<W: Write>(w: &mut W, dev: &DeviceSummary) -> io::Result<()> {
    match &dev.tb_route {
        Some(route) => writeln!(w, "  {DIM}• {RESET}Thunderbolt route {}", term(route)),
        None => Ok(()),
    }
}

/// `true` when `dev` renders its own "Data link" line (D-13): a Type-C
/// port always, a Thunderbolt entry only when no Type-C port in `devices`
/// is joined to it (then the line sits under that port), so each verdict
/// shows once. USB entries never: their verdict is the port's.
fn shows_data_link(dev: &DeviceSummary, devices: &[DeviceSummary]) -> bool {
    match dev.category {
        Category::TypeCPort => true,
        Category::ThunderboltDevice | Category::ThunderboltPeer => {
            dev.tb_router.as_ref().is_some_and(|r| {
                !devices.iter().any(|d| {
                    d.category == Category::TypeCPort && d.tb_route.as_deref() == Some(&r.route)
                })
            })
        }
        Category::UsbDevice | Category::Hub | Category::Display => false,
    }
}

/// The "Data link" bullet under a Type-C port (D-13): the active rate and
/// the party that limits it, with the figures behind it. A finding that
/// holds the link back (`notice`) is yellow.
fn write_data_link<W: Write>(w: &mut W, v: &DataLinkVerdict) -> io::Result<()> {
    let (color, reset) = match v.code.severity() {
        usbeehive::Severity::Notice | usbeehive::Severity::Warning => (YELLOW, RESET),
        usbeehive::Severity::Info | usbeehive::Severity::Fine => ("", ""),
    };
    let active = if v.code == DataLinkCode::BlockedBySecurity && v.ceilings.active == 0 {
        "blocked".to_string()
    } else {
        usbeehive::datalink::rate_label(v.ceilings.active)
    };
    writeln!(
        w,
        "  {DIM}• {RESET}{color}Data link: {active} — {}{reset}",
        v.finding()
    )
}

/// The CLI JSON `dataLink` object of a Type-C port: the code (`fine` when nothing limits the
/// link), the culprit and the known figures. An unknown figure is an absent
/// key.
fn data_link_json(v: &DataLinkVerdict) -> Value {
    let mut o = Map::new();
    o.insert(
        "code".into(),
        Value::String(v.code.wire_token().unwrap_or("fine").into()),
    );
    o.insert(
        "culprit".into(),
        Value::String(v.code.culprit().wire_token().into()),
    );
    let c = &v.ceilings;
    if c.active > 0 {
        o.insert("activeMbps".into(), Value::Number(c.active.into()));
    }
    for (k, x) in [
        ("hostMaxMbps", c.host),
        ("cableMaxMbps", c.cable),
        ("deviceMaxMbps", c.device),
        ("hubMaxMbps", c.hub),
    ] {
        if let Some(x) = x {
            o.insert(k.into(), Value::Number(x.into()));
        }
    }
    if let Some(id) = &v.path.limiting_hub_id {
        o.insert("limitingHubId".into(), Value::String(id.clone()));
    }
    // The host-to-host fact (spec 7.2): the lanes the peer link uses.
    if v.code == DataLinkCode::HostToHost {
        if let Some(lanes) = v.path.lanes {
            o.insert("lanes".into(), Value::Number(lanes.into()));
        }
    }
    if v.path.companion_missing {
        o.insert("companionMissing".into(), Value::Bool(true));
    }
    Value::Object(o)
}

/// A Thunderbolt router or XDomain peer entry in the tree view.
fn print_tb_summary<W: Write>(
    w: &mut W,
    dev: &DeviceSummary,
    r: &ThunderboltRouter,
    show_link: bool,
) -> io::Result<()> {
    writeln!(w, "{BOLD}{MAGENTA}{}{RESET}", term(&dev.headline))?;
    if !dev.subtitle.is_empty() {
        writeln!(w, "  {}", term(&dev.subtitle))?;
    }
    write_tb_lines(w, r)?;
    match &dev.data_link {
        Some(v) if show_link => write_data_link(w, v),
        _ => Ok(()),
    }
}

/// Gb/s text for a per-lane rate in Mbps: `20000` gives `"20"`, `12500`
/// gives `"12.5"`.
fn gbps_text(mbps: u32) -> String {
    if mbps.is_multiple_of(1000) {
        format!("{}", mbps / 1000)
    } else {
        format!("{:.1}", f64::from(mbps) / 1000.0)
    }
}

/// The Thunderbolt bullets shared by the list and tree views: the link
/// (lanes, per-lane rate and class), the chain position from the route, and
/// the host-to-host marker of an XDomain peer.
fn write_tb_lines<W: Write>(w: &mut W, r: &ThunderboltRouter) -> io::Result<()> {
    if let (Some(lanes), Some(lane_mbps)) = (r.rx_lanes, r.rx_lane_speed_mbps) {
        let class = r
            .class_label()
            .map(|l| format!(" ({l})"))
            .unwrap_or_default();
        writeln!(
            w,
            "  {DIM}• {RESET}Thunderbolt link: {lanes} × {} Gb/s{class}",
            gbps_text(lane_mbps)
        )?;
    }
    match Topology::tb_depth(&r.route) {
        Some(depth) => writeln!(w, "  {DIM}• {RESET}Route {}, depth {depth}", term(&r.route))?,
        None => writeln!(w, "  {DIM}• {RESET}Route {}", term(&r.route))?,
    }
    if r.xdomain {
        writeln!(w, "  {DIM}• {RESET}Host-to-host (XDomain) link")?;
    }
    Ok(())
}

/// Render the inbound/outbound power bullets. PD wattages are negotiated
/// ceilings (UCSI reports the RDO operating point, never measured flow),
/// so every figure carries "up to"; when the active contract allows more
/// than the sink requests, the contract is shown alongside so a low
/// number reads as sink policy rather than a bad cable.
///
/// "Charging in" is labeled with the UCSI request's source when it is
/// published, else as the charger's claim: the summary then estimates it
/// from the charger's PDOs.
///
/// `level` is the Type-C current level of a sinking port without USB PD
/// (`None` otherwise). At USB default power there is no figure, so the line
/// reads "Charging in: USB default power"; 1.5 A and 3.0 A give their
/// figure through the normal line.
fn write_power_lines<W: Write>(
    w: &mut W,
    power: &PowerSummary,
    sources: &BTreeMap<&'static str, Source>,
    level: Option<TypeCCurrent>,
) -> io::Result<()> {
    let tag = source_tag(Some(
        sources
            .get("power.requested_mw")
            .copied()
            .unwrap_or(Source::ChargerClaim),
    ));
    if power.power_in_mw > 0 {
        let w_in = watts_label(power.power_in_mw);
        if power.contract_mw > power.power_in_mw {
            let contract = watts_label(power.contract_mw);
            writeln!(
                w,
                "  {DIM}• {RESET}Charging in: up to {w_in} ({contract} contract){tag}"
            )?;
        } else {
            writeln!(w, "  {DIM}• {RESET}Charging in: up to {w_in}{tag}")?;
        }
    } else if level == Some(TypeCCurrent::Default) {
        writeln!(w, "  {DIM}• {RESET}Charging in: USB default power{tag}")?;
    }
    if power.power_out_mw > 0 {
        let w_out = watts_label(power.power_out_mw);
        let tag = source_tag(sources.get("power.sourcing_mw").copied());
        writeln!(w, "  {DIM}• {RESET}Sourcing out: up to {w_out}{tag}")?;
    }
    Ok(())
}

/// The Type-C current level of a port without USB PD while it sinks
/// (status `Charging`); `None` for any other entry.
fn sinking_typec_level(dev: &DeviceSummary) -> Option<TypeCCurrent> {
    dev.typec_port
        .as_ref()
        .and_then(|p| p.typec_current())
        .filter(|_| dev.live_status() == Status::Charging)
}

/// The dim tree hint of a USB device that carries a network interface:
/// `(<ifname>: <speed> Ethernet)`, `(<ifname>: Ethernet link up)` when the
/// carrier is up but the driver reports no speed (USB tethering), or
/// `(<ifname>: no Ethernet link)` when the carrier is down or unknown. Empty
/// without one. The ifname is user-settable, so it is escaped.
fn net_hint(net: &[NetAdapter], dev: &UsbDevice) -> String {
    let Some(n) = usbeehive::net::pick_for_usb(net, &dev.bus_port) else {
        return String::new();
    };
    let link = match (n.carrier, n.speed_label()) {
        (Some(true), Some(speed)) => format!("{speed} Ethernet"),
        (Some(true), None) => "Ethernet link up".to_string(),
        _ => "no Ethernet link".to_string(),
    };
    format!("  {DIM}({}: {link}){RESET}", term(&n.ifname))
}

fn print_root<W: Write>(w: &mut W, dev: &UsbDevice, net: &[NetAdapter]) -> io::Result<()> {
    let color = speed_color(dev.link_speed_tier());
    if dev.is_root_hub {
        writeln!(
            w,
            "{color}● {}{RESET}  {DIM}{}{RESET}",
            term(&dev.bus_port),
            root_label(dev)
        )?;
    } else {
        let style = if dev.is_hub { ITALIC } else { "" };
        writeln!(
            w,
            "{color}{style}{}{RESET}{}",
            term(&dev.display_name()),
            net_hint(net, dev)
        )?;
    }
    let n = dev.children.len();
    for (i, child) in dev.children.iter().enumerate() {
        print_branch(w, child, "", i + 1 == n, dev, net)?;
    }
    Ok(())
}

fn print_branch<W: Write>(
    w: &mut W,
    dev: &UsbDevice,
    prefix: &str,
    last: bool,
    parent: &UsbDevice,
    net: &[NetAdapter],
) -> io::Result<()> {
    let connector = if last { "└─ " } else { "├─ " };
    let color = speed_color(dev.link_speed_tier());
    let style = if dev.is_hub { ITALIC } else { "" };
    let name = dev.display_name();

    let mut hint = String::new();
    if !dev.is_hub && name == parent.display_name() {
        let cls = first_class_name(dev);
        if !cls.is_empty() {
            hint = format!("  {DIM}({cls}){RESET}");
        }
    }
    hint.push_str(&net_hint(net, dev));

    // Compare the raw names for the hint above; escape only for printing.
    let name = term(&name);
    writeln!(w, "{prefix}{color}{connector}{style}{name}{RESET}{hint}")?;

    let next_prefix = format!("{prefix}{DIM}{}{RESET}", if last { "   " } else { "│  " });
    let n = dev.children.len();
    for (i, child) in dev.children.iter().enumerate() {
        print_branch(w, child, &next_prefix, i + 1 == n, dev, net)?;
    }
    Ok(())
}

fn print_legend<W: Write>(w: &mut W) -> io::Result<()> {
    writeln!(
        w,
        "{DIM}Link:{RESET}  \
         {BRIGHT_MAGENTA}●{RESET} {DIM}40G{RESET}  \
         {MAGENTA}●{RESET} {DIM}20G{RESET}  \
         {BRIGHT_BLUE}●{RESET} {DIM}10G{RESET}  \
         {CYAN}●{RESET} {DIM}5G{RESET}  \
         {GREEN}●{RESET} {DIM}480M{RESET}  \
         {YELLOW}●{RESET} {DIM}12M{RESET}  \
         {BRIGHT_BLACK}●{RESET} {DIM}1.5M{RESET}   \
         {DIM}{ITALIC}italic{RESET}{DIM} = hub{RESET}"
    )
}

fn speed_color(tier: LinkSpeed) -> &'static str {
    // Low Speed and Unknown share gray.
    match tier {
        LinkSpeed::Usb4 => BRIGHT_MAGENTA,
        LinkSpeed::SuperPlus20 => MAGENTA,
        LinkSpeed::SuperPlus => BRIGHT_BLUE,
        LinkSpeed::Super => CYAN,
        LinkSpeed::High => GREEN,
        LinkSpeed::Full => YELLOW,
        LinkSpeed::Low | LinkSpeed::Unknown => BRIGHT_BLACK,
    }
}

fn root_label(d: &UsbDevice) -> &'static str {
    match d.link_speed_tier() {
        LinkSpeed::Usb4 => "USB4 root",
        LinkSpeed::SuperPlus20 => "USB 3.2 root",
        LinkSpeed::SuperPlus => "USB 3.1 root",
        LinkSpeed::Super => "USB 3.0 root",
        LinkSpeed::High => "USB 2.0 root",
        LinkSpeed::Full => "USB 1.1 root",
        LinkSpeed::Low | LinkSpeed::Unknown => "USB root",
    }
}

fn first_class_name(dev: &UsbDevice) -> String {
    dev.function_class_names()
        .into_iter()
        .next()
        .unwrap_or_default()
}

/// Render the manager's snapshot as pretty-printed JSON.
pub fn print_json<W: Write>(w: &mut W, mgr: &DeviceManager, show_raw: bool) -> io::Result<()> {
    let devices = mgr.devices();
    let arr: Vec<Value> = devices
        .iter()
        .map(|d| {
            let mut v = device_json(d, show_raw);
            // A Thunderbolt entry carries `dataLink` only when no port shows
            // it (the same rule as the text views).
            if d.tb_router.is_some() && shows_data_link(d, devices) {
                if let (Some(dl), Some(o)) = (&d.data_link, v.as_object_mut()) {
                    o.insert("dataLink".into(), data_link_json(dl));
                }
            }
            v
        })
        .collect();
    let s = serde_json::to_string_pretty(&arr).unwrap();
    writeln!(w, "{s}")
}

fn hex_vidpid(v: u16) -> String {
    format!("0x{v:04x}")
}

fn raw_to_value(map: &std::collections::BTreeMap<String, String>) -> Value {
    let mut out = Map::new();
    for (k, v) in map {
        out.insert(k.clone(), Value::String(v.clone()));
    }
    Value::Object(out)
}

/// The `--json` `network` object of a USB device carrying `n`.
fn network_json(dev: &DeviceSummary, n: &NetAdapter) -> Value {
    let mut net = Map::new();
    net.insert("ifname".into(), Value::String(n.ifname.clone()));
    if let Some(v) = n.speed_mbps {
        net.insert("speedMbps".into(), Value::Number(v.into()));
    }
    if let Some(d) = &n.duplex {
        net.insert("duplex".into(), Value::String(d.clone()));
    }
    if let Some(c) = n.carrier {
        net.insert("carrier".into(), Value::Bool(c));
    }
    if let Some(o) = &n.operstate {
        net.insert("operstate".into(), Value::String(o.clone()));
    }
    for (k, v) in [
        ("rxErrors", n.rx_errors),
        ("txErrors", n.tx_errors),
        ("adapterMaxMbps", n.adapter_max_mbps),
    ] {
        if let Some(v) = v {
            net.insert(k.into(), Value::Number(v.into()));
        }
    }
    if let Some(v) = verdict_json(dev, Family::Network) {
        net.insert("verdict".into(), v);
    }
    Value::Object(net)
}

/// The `family` verdict of an entry as a JSON object, if it carries one.
fn verdict_json(dev: &DeviceSummary, family: Family) -> Option<Value> {
    let v = dev.verdicts().into_iter().find(|v| v.family == family)?;
    Some(json!({
        "code": v.code,
        "severity": v.severity.wire_token(),
        "summary": v.summary,
        "detail": v.detail,
    }))
}

/// The `thunderbolt` object of a router or XDomain peer entry. An absent
/// fact is an absent key; `raw` never carries `key`, `unique_id` or
/// `boot_acl` (they are not read into `raw_attributes`).
fn tb_json(r: &ThunderboltRouter, show_raw: bool) -> Value {
    let mut t = Map::new();
    t.insert("route".into(), Value::String(r.route.clone()));
    if let Some(depth) = Topology::tb_depth(&r.route) {
        t.insert("depth".into(), Value::Number(depth.into()));
    }
    if r.generation > 0 {
        t.insert("generation".into(), Value::Number(r.generation.into()));
    }
    for (k, v) in [
        ("rxLanes", r.rx_lanes),
        ("txLanes", r.tx_lanes),
        ("rxLaneSpeedMbps", r.rx_lane_speed_mbps),
        ("txLaneSpeedMbps", r.tx_lane_speed_mbps),
    ] {
        if let Some(v) = v {
            t.insert(k.into(), Value::Number(v.into()));
        }
    }
    if let Some(l) = r.class_label() {
        t.insert("class".into(), Value::String(l.into()));
    }
    t.insert("xdomain".into(), Value::Bool(r.xdomain));
    if show_raw {
        t.insert("raw".into(), raw_to_value(&r.raw_attributes));
    }
    Value::Object(t)
}

pub(crate) fn device_json(dev: &DeviceSummary, show_raw: bool) -> Value {
    let category = match dev.category {
        Category::TypeCPort => "typec",
        Category::Hub => "hub",
        Category::UsbDevice => "usb",
        Category::Display => "display",
        Category::ThunderboltDevice => "thunderbolt",
        Category::ThunderboltPeer => "thunderbolt_peer",
    };
    let mut obj = Map::new();
    obj.insert("category".into(), Value::String(category.into()));
    obj.insert(
        "deviceClass".into(),
        Value::String(format!("{:?}", dev.device_class)),
    );
    obj.insert(
        "deviceSubclass".into(),
        Value::String(dev.device_subclass.clone()),
    );
    obj.insert(
        "status".into(),
        Value::String(format!("{:?}", dev.live_status())),
    );
    obj.insert("headline".into(), Value::String(dev.headline.clone()));
    obj.insert("subtitle".into(), Value::String(dev.subtitle.clone()));
    obj.insert("icon".into(), Value::String(dev.icon.clone()));
    obj.insert("vendor".into(), Value::String(dev.vendor.clone()));
    obj.insert("product".into(), Value::String(dev.product.clone()));
    obj.insert("vendorId".into(), Value::String(hex_vidpid(dev.vendor_id)));
    obj.insert(
        "productId".into(),
        Value::String(hex_vidpid(dev.product_id)),
    );
    obj.insert(
        "primaryDriver".into(),
        Value::String(dev.primary_driver.clone()),
    );
    obj.insert(
        "linkSpeedMbps".into(),
        Value::Number(dev.link_speed_mbps.into()),
    );
    obj.insert("usbVersion".into(), Value::String(dev.usb_version.clone()));
    let power = dev.live_power();
    obj.insert(
        "power".into(),
        json!({
            "powerInMW": power.power_in_mw,
            "powerOutMW": power.power_out_mw,
            "contractMW": power.contract_mw,
            "powerRole": format!("{:?}", power.power_role),
        }),
    );
    // Properties: array of [key, value] tuples — mirrors the D-Bus a(ss)
    // wire shape so jq users can use the same key vocabulary. The legacy
    // cable trust keys give way to the graded `trust` object, as in the text
    // views (Devices5 still carries them). `transport.usb4` is the
    // system-wide flag here, set on every port with a partner while any USB4
    // link is up.
    obj.insert(
        "properties".into(),
        Value::Array(
            dev.properties
                .iter()
                .filter(|(k, _)| !hidden_property(dev, k))
                .map(|(k, v)| {
                    Value::Array(vec![Value::String(k.clone()), Value::String(v.clone())])
                })
                .collect(),
        ),
    );
    // Where each labeled fact came from (OUT-01): the Devices6 `sources`
    // keys and tokens, only when the entry has a labeled fact.
    let sources = sources_for(dev);
    if !sources.is_empty() {
        obj.insert(
            "sources".into(),
            Value::Object(
                sources
                    .iter()
                    .map(|(k, s)| ((*k).to_string(), Value::String(s.wire_token().into())))
                    .collect(),
            ),
        );
    }

    if let Some(u) = &dev.usb_device {
        let interfaces: Vec<Value> = u
            .interfaces
            .iter()
            .map(|i| {
                json!({
                    "class": usbclass::class_name(i.class_code),
                    "driver": i.driver,
                })
            })
            .collect();
        let mut usb = json!({
            "vendorId": hex_vidpid(u.vendor_id),
            "productId": hex_vidpid(u.product_id),
            "manufacturer": u.manufacturer,
            "product": u.product,
            "speed": u.speed,
            "speedLabel": u.speed_label(),
            "version": u.version,
            "maxPowerMA": u.max_power_ma,
            "serial": u.serial,
            "removable": u.removable,
            "bus": u.bus_num,
            "device": u.dev_num,
            "isHub": u.is_hub,
            "interfaces": interfaces,
        });
        if u.quirks != 0 {
            usb.as_object_mut()
                .unwrap()
                .insert("quirks".into(), Value::Number(u.quirks.into()));
            usb.as_object_mut().unwrap().insert(
                "bosSuppressedByQuirk".into(),
                Value::Bool(u.bos_suppressed_by_quirk()),
            );
        }
        if let Some(bos) = &u.bos {
            if let Ok(v) = serde_json::to_value(bos) {
                usb.as_object_mut().unwrap().insert("bos".into(), v);
            }
        }
        if show_raw {
            usb.as_object_mut()
                .unwrap()
                .insert("raw".into(), raw_to_value(&u.raw_attributes));
        }
        obj.insert("usb".into(), usb);
    }

    // Capability-vs-negotiated data rate. Absent (not null) when the device
    // published no BOS — the normal USB 2.0-only case.
    if let Some(a) = &dev.data_rate {
        if let Ok(v) = serde_json::to_value(a) {
            obj.insert("dataRate".into(), v);
        }
    }

    // USB network adapter: kernel facts, each only when known, plus the
    // network verdict. Absent (not null) without an adapter.
    if let Some(n) = &dev.network {
        obj.insert("network".into(), network_json(dev, n));
    }

    // A bus-powered hub's budget against what its children declare.
    if let Some(v) = verdict_json(dev, Family::HubPower) {
        obj.insert("hubPower".into(), v);
    }

    if let Some(r) = &dev.tb_router {
        obj.insert("thunderbolt".into(), tb_json(r, show_raw));
    }

    // On the port only, like the CLI "Data link" line (D-13); the attached
    // entry's copy is the same outcome.
    if dev.category == Category::TypeCPort {
        if let Some(v) = &dev.data_link {
            obj.insert("dataLink".into(), data_link_json(v));
        }
    }

    if let Some(tc) = &dev.typec_port {
        let mut t = json!({
            "port": tc.port_number,
            "dataRole": tc.current_data_role(),
            "powerRole": tc.current_power_role(),
            "portType": tc.port_type,
            "powerOpMode": tc.power_op_mode,
            "connected": tc.is_connected(),
        });
        if let Some(psy) = &tc.power_supply {
            let mut ps = Map::new();
            ps.insert("name".into(), Value::String(psy.name.clone()));
            ps.insert("online".into(), Value::Bool(psy.online));
            for (k, v) in [
                ("voltageNowUV", psy.voltage_now_uv),
                ("currentNowUA", psy.current_now_ua),
                ("currentMaxUA", psy.current_max_ua),
                ("voltageMinUV", psy.voltage_min_uv),
                ("voltageMaxUV", psy.voltage_max_uv),
            ] {
                if let Some(val) = v {
                    ps.insert(k.into(), Value::Number(val.into()));
                }
            }
            if let Some(mw) = psy.negotiated_power_mw() {
                ps.insert("negotiatedPowerMW".into(), Value::Number(mw.into()));
            }
            ps.insert("chargeType".into(), Value::String(psy.charge_type.clone()));
            ps.insert("usbType".into(), Value::String(psy.usb_type.clone()));
            t.as_object_mut()
                .unwrap()
                .insert("powerSupply".into(), Value::Object(ps));
        }
        if let Some(route) = &dev.tb_route {
            t.as_object_mut()
                .unwrap()
                .insert("thunderboltRoute".into(), Value::String(route.clone()));
        }
        if show_raw {
            t.as_object_mut()
                .unwrap()
                .insert("raw".into(), raw_to_value(&tc.raw_attributes));
        }
        obj.insert("typec".into(), t);
    }

    if let Some(c) = &dev.cable {
        let mut cab = json!({
            "type": c.cable_type,
            "maxWatts": c.max_watts,
            "vendorId": hex_vidpid(c.vendor_id),
            "vendorName": c.vendor_name,
        });
        if let Some(chip) = c.emarker_chip_vendor {
            cab.as_object_mut()
                .unwrap()
                .insert("emarkerChipVendor".into(), Value::String(chip.into()));
        }
        if let Some(s) = c.speed {
            cab.as_object_mut()
                .unwrap()
                .insert("speed".into(), Value::String(cable_speed_label(s).into()));
        }
        if let Some(curr) = c.current_rating {
            cab.as_object_mut().unwrap().insert(
                "current".into(),
                Value::String(cable_current_label(curr).into()),
            );
        }
        obj.insert("cable".into(), cab);
    }

    if let Some(r) = &dev.trust {
        obj.insert("trust".into(), trust_json(r));
    }

    if let Some(pd) = &dev.power_delivery {
        let pdos: Vec<Value> = pd
            .source_capabilities
            .iter()
            .map(|p| {
                json!({
                    "type": p.r#type.label(),
                    "voltageMV": p.voltage_mv,
                    "currentMA": p.current_ma,
                    "powerMW": p.power_mw,
                    "active": p.is_active,
                })
            })
            .collect();
        obj.insert(
            "powerDelivery".into(),
            json!({
                "sourceCapabilities": pdos,
                "maxPowerMW": pd.max_source_power_mw,
            }),
        );
    }

    if let Some(d) = &dev.display {
        let mut display = display_json(d);
        if let (Some(v), Value::Object(o)) = (display_verdict(dev), &mut display) {
            o.insert(
                "verdict".into(),
                json!({
                    "code": v.code,
                    "severity": v.severity.wire_token(),
                    "culprit": v.culprit.wire_token(),
                    "summary": v.summary,
                    "detail": v.detail,
                }),
            );
        }
        obj.insert("display".into(), display);
    }

    if let Some(d) = dev.charging_verdict() {
        obj.insert(
            "charging".into(),
            json!({
                "summary": d.summary,
                "detail": d.detail,
                "isWarning": d.is_warning,
            }),
        );
    }

    Value::Object(obj)
}

/// The `display` object of a display entry: known facts only.
fn display_json(d: &DisplayInfo) -> Value {
    let mut o = Map::new();
    o.insert("connector".into(), Value::String(d.connector.clone()));
    o.insert(
        "connectorType".into(),
        Value::String(connector_type_token(&d.connector_type).into()),
    );
    for (key, value) in [
        ("pnpId", &d.pnp_id),
        ("edidVersion", &d.edid_version),
        ("monitorName", &d.monitor_name),
    ] {
        if let Some(v) = value {
            o.insert(key.into(), Value::String(v.clone()));
        }
    }
    if let Some(m) = &d.top_mode {
        o.insert(
            "topMode".into(),
            json!({
                "widthPx": m.width_px,
                "heightPx": m.height_px,
                "refreshHz": m.refresh_hz,
            }),
        );
    }
    if let Some((width_px, height_px)) = d.tile_size_px {
        o.insert(
            "tileSize".into(),
            json!({ "widthPx": width_px, "heightPx": height_px }),
        );
    }
    if let Some(port) = &d.typec_port_id {
        o.insert("typecPort".into(), Value::String(port.clone()));
    }
    if let Some(lanes) = d.dp_lanes {
        o.insert("dpLanes".into(), Value::Number(lanes.into()));
    }
    o.insert(
        "liveModeStatus".into(),
        Value::String(d.live.status_token().into()),
    );
    if let LiveMode::Read {
        width_px,
        height_px,
        refresh_hz,
    } = d.live
    {
        o.insert(
            "liveMode".into(),
            json!({
                "widthPx": width_px,
                "heightPx": height_px,
                "refreshHz": refresh_hz,
            }),
        );
    }
    Value::Object(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use usbeehive::summary::Status;
    use usbeehive::usb::UsbDevice;

    #[test]
    fn empty_text_says_no_devices() {
        let mut buf = Vec::new();
        print_text_iter(&mut buf, &[], false).unwrap();
        assert!(String::from_utf8_lossy(&buf).contains("No USB devices found."));
    }

    fn render_property_string(key: &str, value: &str) -> String {
        let mut buf = Vec::new();
        write_property(&mut buf, key, value, None, &[]).unwrap();
        String::from_utf8(buf).unwrap()
    }

    fn render_sourced(key: &str, value: &str, source: Option<Source>) -> String {
        let mut buf = Vec::new();
        write_property(&mut buf, key, value, source, &[]).unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn a_sourced_value_line_ends_with_its_dim_tag() {
        let tagged = render_sourced("charger_max", "65W", Some(Source::ChargerClaim));
        let plain = render_sourced("charger_max", "65W", None);
        assert_eq!(
            tagged,
            format!(
                "{} {DIM}[charger claim]{RESET}\n",
                plain.trim_end_matches('\n')
            )
        );
        assert_eq!(plain, render_property_string("charger_max", "65W"));
        let mode = render_sourced(
            "display.live_mode",
            "2560x1440@59.95",
            Some(Source::Negotiated),
        );
        assert!(
            mode.ends_with(&format!("59.95 Hz {DIM}[negotiated]{RESET}\n")),
            "{mode:?}"
        );
    }

    #[test]
    fn a_flag_line_never_carries_a_tag() {
        let out = render_sourced("cable.trust.zero_vid", "true", Some(Source::EmarkerClaim));
        assert!(!out.contains("claim]"), "{out:?}");
        let out = render_sourced(
            "cable.data_speed_limit",
            "USB 2.0",
            Some(Source::EmarkerClaim),
        );
        assert!(!out.contains("claim]"), "{out:?}");
    }

    #[test]
    fn the_usb4_line_follows_the_port_and_not_the_system_flag() {
        for (active, lines) in [(Some(true), 1), (Some(false), 0), (None, 0)] {
            let mut dev = DeviceSummary::from_usb_device(&UsbDevice::default());
            dev.properties
                .push(("transport.usb4".into(), "true".into()));
            dev.usb4_active = active;
            let mut buf = Vec::new();
            print_text_iter(&mut buf, &[dev], false).unwrap();
            let out = String::from_utf8(buf).unwrap();
            assert_eq!(out.matches("USB4 link").count(), lines, "{active:?}: {out}");
        }
    }

    #[test]
    fn json_keeps_the_system_usb4_flag() {
        for active in [Some(true), Some(false), None] {
            let mut dev = DeviceSummary::from_usb_device(&UsbDevice::default());
            dev.properties
                .push(("transport.usb4".into(), "true".into()));
            dev.usb4_active = active;
            let v = device_json(&dev, false);
            assert!(
                v["properties"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(["transport.usb4", "true"])),
                "{active:?}: {}",
                v["properties"]
            );
        }
    }

    #[test]
    fn json_sources_equal_sources_for() {
        let mut s = DeviceSummary::from_typec_port(
            &usbeehive::typec::TypeCPort::default(),
            None,
            None,
            None,
        );
        assert!(device_json(&s, false).get("sources").is_none());
        s.cable = Some(usbeehive::cable::CableInfo {
            max_watts: 100,
            ..Default::default()
        });
        let v = device_json(&s, false);
        let obj = v["sources"].as_object().expect("sources object");
        let expected = sources_for(&s);
        assert_eq!(obj.len(), expected.len());
        for (k, src) in expected {
            assert_eq!(obj[k], src.wire_token(), "{k}");
        }
        assert_eq!(obj["cable.max_power_mw"], "emarker_claim");
    }

    #[test]
    fn display_modes_render_in_words() {
        let out = render_property_string("display.top_mode", "3440x1440@99.98");
        assert!(out.contains("Top mode: 3440×1440 at 99.98 Hz"), "{out}");
        let out = render_property_string("display.live_mode", "2560x1440@59.95");
        assert!(out.contains("Live mode: 2560×1440 at 59.95 Hz"), "{out}");
        let out = render_property_string("display.top_mode", "garbage");
        assert!(out.contains("Top mode: garbage"), "{out}");
        let out = render_property_string("display.pnp_id", "SAM");
        assert!(out.contains("Manufacturer code: SAM"), "{out}");
    }

    #[test]
    fn machine_tokens_render_in_words() {
        let hub = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            product: format!("Evil{HOSTILE}"),
            ..Default::default()
        });
        let devices = [hub];
        let render = |key: &str, value: &str| {
            let mut buf = Vec::new();
            write_property(&mut buf, key, value, None, &devices).unwrap();
            strip_formatter_sgr(&String::from_utf8(buf).unwrap())
        };
        for (key, value, expected) in [
            (
                "power_mode",
                "usb_power_delivery",
                "Power mode: USB Power Delivery",
            ),
            ("power_mode", "default", "Power mode: USB default power"),
            ("power_mode", "3.0A", "Power mode: 3.0A"),
            ("net.carrier", "true", "Carrier: yes"),
            ("net.carrier", "false", "Carrier: no"),
            // An entry that is not in the list: a port by its number, a USB
            // device by its id.
            (
                "display.via",
                "typec:port1",
                "Connected through: USB-C Port 1",
            ),
            ("usb_device", "usb:9-9", "USB device: usb:9-9"),
        ] {
            assert_eq!(render(key, value), format!("  • {expected}\n"));
        }
        // A linked entry by its headline, a device string: escaped, one line.
        let out = render("usb_device", "usb:1-1");
        assert!(out.contains("USB device: Evil"), "{out}");
        assert!(out.contains("A\\u{1B}[2J\\u{D}\\u{A}FAKE"), "{out}");
        assert_eq!(out.lines().count(), 1, "{out}");
    }

    #[test]
    fn dp_lane_properties_render_with_values() {
        let out = render_property_string("transport.dp_lanes", "2");
        assert!(out.contains("DisplayPort lanes: 2"), "{out}");
        let out = render_property_string("transport.dp_pin_assignment", "d");
        assert!(out.contains("DisplayPort pin assignment: d"), "{out}");
    }

    #[test]
    fn flag_properties_render_label_only_when_true() {
        // `transport.*` and `cable.trust.*` are boolean flags — the
        // renderer should drop the trailing ": true".
        let out = render_property_string("transport.usb4", "true");
        assert!(out.contains("USB4 link"), "{out}");
        assert!(!out.contains("true"), "{out}");

        let out = render_property_string("transport.dp_altmode", "true");
        assert!(out.contains("DisplayPort altmode"), "{out}");

        // Advertised-but-not-entered altmodes: their own labels, no yellow.
        let out = render_property_string("transport.dp_advertised", "true");
        assert!(
            out.contains("DisplayPort altmode advertised (not entered)"),
            "{out}"
        );
        assert!(!out.contains(YELLOW), "{out}");
        let out = render_property_string("transport.tb_advertised", "true");
        assert!(
            out.contains("Thunderbolt 3 altmode advertised (not entered)"),
            "{out}"
        );
        assert!(!out.contains(YELLOW), "{out}");

        // Zero VID is a hedged note in the normal style, never an
        // accusation.
        let out = render_property_string("cable.trust.zero_vid", "true");
        assert!(out.contains("vendor ID is zero"), "{out}");
        assert!(out.contains("may be unprogrammed"), "{out}");
        assert!(!out.contains("counterfeit"), "{out}");
        assert!(!out.contains(YELLOW), "{out}");

        // The other trust flags stay yellow warnings.
        let out = render_property_string("cable.trust.vid_unknown", "true");
        assert!(out.contains(YELLOW), "{out}");
        let out = render_property_string("cable.trust.reserved_bits", "true");
        assert!(out.contains(YELLOW), "{out}");

        // The no-e-marker hint is informational — label only, no yellow.
        let out = render_property_string("cable.no_emarker", "true");
        assert!(out.contains("No cable e-marker visible"), "{out}");
        assert!(!out.contains(YELLOW), "{out}");

        // The VPD note is a fact, not a warning — normal style.
        let out = render_property_string("cable.vpd", "true");
        assert!(
            out.contains("VCONN-powered device on the cable path (not a cable)"),
            "{out}"
        );
        assert!(!out.contains(YELLOW), "{out}");
    }

    #[test]
    fn value_bearing_properties_keep_colon_format() {
        let out = render_property_string("charger_max", "100W");
        assert!(out.contains("Charger max: 100W"), "{out}");

        let out = render_property_string("cable_speed", "USB 3.2 Gen 2");
        assert!(out.contains("Cable speed: USB 3.2 Gen 2"), "{out}");
    }

    #[test]
    fn data_speed_limit_renders_yellow_sentence() {
        // Value-bearing warning — prose form, yellow like cable.trust.*.
        let out = render_property_string("cable.data_speed_limit", "USB 2.0");
        assert!(out.contains("Cable limits data to USB 2.0"), "{out}");
        assert!(out.contains(YELLOW), "{out}");
    }

    #[test]
    fn decode_warning_renders_yellow_sentence() {
        let out = render_property_string("cable.decode_warning", "reserved speed value 5");
        assert!(
            out.contains("Cable e-marker warning: reserved speed value 5"),
            "{out}"
        );
        assert!(out.contains(YELLOW), "{out}");
    }

    #[test]
    fn unknown_property_falls_through_to_raw_key() {
        let out = render_property_string("future.unknown.key", "42");
        assert!(out.contains("future.unknown.key: 42"), "{out}");
    }

    #[test]
    fn flag_property_with_non_true_value_falls_through() {
        // Defensive: if the daemon ever emits a non-"true" value on a flag
        // key, we should print it raw rather than silently dropping data.
        let out = render_property_string("transport.usb4", "partial");
        assert!(out.contains("transport.usb4: partial"), "{out}");
    }

    #[test]
    fn json_for_usb_summary_has_expected_keys() {
        let dev = UsbDevice {
            vendor_id: 0x05AC,
            product_id: 0x12A8,
            product: "iPhone".into(),
            version: "2.10".into(),
            speed: 480,
            ..Default::default()
        };
        let summary = DeviceSummary::from_usb_device(&dev);
        let v = device_json(&summary, false);
        let obj = v.as_object().unwrap();
        assert_eq!(obj["category"], "usb");
        assert_eq!(obj["headline"], "iPhone");
        let usb = obj["usb"].as_object().unwrap();
        assert_eq!(usb["vendorId"], "0x05ac");
        assert_eq!(usb["productId"], "0x12a8");
        assert_eq!(usb["speedLabel"], "High Speed 480 Mbps");
    }

    #[test]
    fn typec_summary_serializes() {
        let port = usbeehive::typec::TypeCPort {
            port_number: 0,
            data_role: "host [device]".into(),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, None, None, None);
        assert_eq!(s.status, Status::Empty);
        let v = device_json(&s, false);
        assert_eq!(v["category"], "typec");
        assert_eq!(v["typec"]["dataRole"], "device");
    }

    #[test]
    fn speed_color_buckets() {
        assert_eq!(speed_color(LinkSpeed::Unknown), BRIGHT_BLACK);
        assert_eq!(speed_color(LinkSpeed::Low), BRIGHT_BLACK);
        assert_eq!(speed_color(LinkSpeed::Full), YELLOW);
        assert_eq!(speed_color(LinkSpeed::High), GREEN);
        assert_eq!(speed_color(LinkSpeed::Super), CYAN);
        assert_eq!(speed_color(LinkSpeed::SuperPlus), BRIGHT_BLUE);
        assert_eq!(speed_color(LinkSpeed::SuperPlus20), MAGENTA);
        assert_eq!(speed_color(LinkSpeed::Usb4), BRIGHT_MAGENTA);
    }

    #[test]
    fn root_label_picks_spec_for_speed() {
        let mut d = UsbDevice {
            speed: 480,
            ..Default::default()
        };
        assert_eq!(root_label(&d), "USB 2.0 root");
        d.speed = 10_000;
        assert_eq!(root_label(&d), "USB 3.1 root");
        d.speed = 40_000;
        assert_eq!(root_label(&d), "USB4 root");
    }

    #[test]
    fn print_tree_legend_appears_when_devices_exist() {
        use usbeehive::DeviceManager;
        use usbeehive::Sysfs;
        let mgr = DeviceManager::with_sysfs(Sysfs::with_root("/no/such/usbeehive/path"));
        let mut buf = Vec::new();
        print_tree(&mut buf, &mgr, true).unwrap();
        let out = String::from_utf8_lossy(&buf);
        assert!(out.contains("No USB devices found."));
    }

    #[test]
    fn text_output_renders_charger_profiles() {
        use usbeehive::power::{PdoType, PowerDataObject, PowerDeliveryPort};
        use usbeehive::typec::{TypeCPartner, TypeCPort};
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![
                PowerDataObject {
                    r#type: PdoType::FixedSupply,
                    voltage_mv: 20_000,
                    current_ma: 5_000,
                    power_mw: 100_000,
                    is_active: true,
                    ..Default::default()
                },
                PowerDataObject {
                    r#type: PdoType::VariableSupply,
                    voltage_mv: 5_000,
                    max_voltage_mv: 20_000,
                    current_ma: 3_000,
                    power_mw: 60_000,
                    ..Default::default()
                },
                PowerDataObject {
                    r#type: PdoType::Battery,
                    voltage_mv: 5_000,
                    max_voltage_mv: 20_000,
                    power_mw: 45_000,
                    ..Default::default()
                },
            ],
            max_source_power_mw: 100_000,
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port, Some(pd), None, None);
        let mut buf = Vec::new();
        print_text_iter(&mut buf, &[s], false).unwrap();
        let out = String::from_utf8_lossy(&buf);
        assert!(out.contains("Charger profiles:"));
        assert!(out.contains("20.0V @ 5.00A"));
        assert!(out.contains("◀ active"));
        assert!(out.contains("    5.0-20.0V @ 3.00A — 60W\n"), "{out}");
        assert!(out.contains("    5.0-20.0V — 45W\n"), "{out}");
    }

    /// A port in the given `power_role` whose partner declares one 5 V 1.5 A
    /// source profile.
    fn port_with_a_7_5_w_partner(power_role: &str) -> DeviceSummary {
        use usbeehive::power::{PdoType, PowerDataObject, PowerDeliveryPort};
        use usbeehive::typec::{TypeCPartner, TypeCPort};
        let port = TypeCPort {
            power_role: power_role.into(),
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![PowerDataObject {
                r#type: PdoType::FixedSupply,
                voltage_mv: 5_000,
                current_ma: 1_500,
                power_mw: 7_500,
                ..Default::default()
            }],
            max_source_power_mw: 7_500,
            ..Default::default()
        };
        DeviceSummary::from_typec_port(&port, Some(pd), None, None)
    }

    #[test]
    fn a_powered_partner_lists_its_own_source_profiles() {
        let render = |role: &str| {
            let mut buf = Vec::new();
            print_text_iter(&mut buf, &[port_with_a_7_5_w_partner(role)], false).unwrap();
            String::from_utf8(buf).unwrap()
        };
        let sourcing = render("[source] sink");
        assert!(
            sourcing.contains(&format!("{BOLD}Partner's source profiles:{RESET}\n")),
            "{sourcing}"
        );
        assert!(sourcing.contains("5.0V @ 1.50A — 7.5W"), "{sourcing}");
        assert!(!sourcing.to_lowercase().contains("charger"), "{sourcing}");

        let sinking = render("source [sink]");
        assert!(
            sinking.contains(&format!(
                "{BOLD}Charger profiles:{RESET} {DIM}[charger claim]{RESET}\n"
            )),
            "{sinking}"
        );
        assert!(!sinking.contains("Partner's"), "{sinking}");
    }

    #[test]
    fn the_charger_maximum_reads_exact_in_text_and_whole_in_json() {
        let dev = port_with_a_7_5_w_partner("source [sink]");
        let mut list = Vec::new();
        print_text_iter(&mut list, std::slice::from_ref(&dev), false).unwrap();
        let mut tree = Vec::new();
        print_typec_summary(&mut tree, &dev, &[]).unwrap();
        for out in [list, tree] {
            let out = String::from_utf8(out).unwrap();
            assert!(out.contains("Charger max: 7.5W"), "{out}");
            assert!(!out.contains("7W"), "{out}");
        }
        // The property itself is the frozen Devices5 value.
        assert!(device_json(&dev, false)["properties"]
            .as_array()
            .unwrap()
            .contains(&json!(["charger_max", "7W"])));
    }

    // --- FIX-09: terminal escaping ---------------------------------------

    /// ESC, CR, LF and RLO: the hostile mix used by the sink tests.
    const HOSTILE: &str = "A\u{1b}[2J\r\nFAKE\u{202e}Z";

    /// True for every char `term` must escape.
    fn in_escape_set(c: char) -> bool {
        matches!(
            c as u32,
            0x00..=0x1F
                | 0x7F..=0x9F
                | 0x061C
                | 0x200E..=0x200F
                | 0x202A..=0x202E
                | 0x2066..=0x2069
        )
    }

    /// Drop the formatter's own SGR sequences (the 12 constants), leaving
    /// only what device strings contributed.
    fn strip_formatter_sgr(s: &str) -> String {
        String::from_utf8(strip_formatter_sgr_bytes(s.as_bytes())).expect("UTF-8 in, UTF-8 out")
    }

    // --- color gating -----------------------------------------------------

    #[test]
    fn color_always_and_never_ignore_terminal_and_environment() {
        use std::ffi::OsStr;
        let no_colors: [Option<&OsStr>; 3] = [None, Some(OsStr::new("")), Some(OsStr::new("1"))];
        let forces: [Option<&OsStr>; 4] = [
            None,
            Some(OsStr::new("")),
            Some(OsStr::new("0")),
            Some(OsStr::new("1")),
        ];
        for tty in [false, true] {
            for no_color in no_colors {
                for force in forces {
                    assert!(
                        color_enabled(ColorChoice::Always, tty, no_color, force),
                        "always: tty={tty} NO_COLOR={no_color:?} CLICOLOR_FORCE={force:?}"
                    );
                    assert!(
                        !color_enabled(ColorChoice::Never, tty, no_color, force),
                        "never: tty={tty} NO_COLOR={no_color:?} CLICOLOR_FORCE={force:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn color_auto_follows_terminal_no_color_and_clicolor_force() {
        use std::ffi::OsStr;
        let one = Some(OsStr::new("1"));
        let zero = Some(OsStr::new("0"));
        let empty = Some(OsStr::new(""));
        let auto = |tty, nc, cf| color_enabled(ColorChoice::Auto, tty, nc, cf);
        assert!(!auto(false, None, None), "piped, no env");
        assert!(auto(true, None, None), "terminal, no env");
        assert!(!auto(true, one, None), "terminal, NO_COLOR=1");
        assert!(auto(true, empty, None), "terminal, NO_COLOR empty");
        assert!(auto(false, None, one), "piped, CLICOLOR_FORCE=1");
        assert!(!auto(false, None, zero), "piped, CLICOLOR_FORCE=0");
        assert!(!auto(false, None, empty), "piped, CLICOLOR_FORCE empty");
        assert!(auto(true, one, one), "CLICOLOR_FORCE wins over NO_COLOR");
        assert!(
            auto(false, one, one),
            "CLICOLOR_FORCE wins over NO_COLOR, piped"
        );
    }

    #[test]
    fn color_off_renders_the_colored_output_minus_the_formatter_codes() {
        let s = summary_with("plain");
        let mut colored = Vec::new();
        render_colored(&mut colored, true, |mut w| {
            print_text_iter(&mut w, std::slice::from_ref(&s), true)
        })
        .unwrap();
        let mut plain = Vec::new();
        render_colored(&mut plain, false, |mut w| {
            print_text_iter(&mut w, std::slice::from_ref(&s), true)
        })
        .unwrap();
        assert!(colored.contains(&0x1b), "the colored render carries SGR");
        assert!(!plain.contains(&0x1b), "the plain render carries no ESC");
        assert_eq!(plain, strip_formatter_sgr_bytes(&colored));
    }

    #[test]
    fn color_strip_removes_only_the_formatter_codes() {
        // A foreign escape (not one of the 12) survives the strip.
        let raw = format!("{BOLD}a{RESET}\x1b[31mb{BRIGHT_MAGENTA}c{RESET}\x1b[2J");
        assert_eq!(
            strip_formatter_sgr_bytes(raw.as_bytes()),
            b"a\x1b[31mbc\x1b[2J".to_vec()
        );
        for sgr in FORMATTER_SGR {
            assert!(
                strip_formatter_sgr_bytes(sgr.as_bytes()).is_empty(),
                "{sgr:?}"
            );
        }
    }

    fn summary_with(text: &str) -> DeviceSummary {
        use usbeehive::diagnostic::{Bottleneck, ChargingDiagnostic};
        let mut s = DeviceSummary::from_usb_device(&UsbDevice {
            speed: 480,
            version: "2.00".into(),
            ..Default::default()
        });
        s.headline = format!("H{text}");
        s.subtitle = format!("S{text}");
        s.primary_driver = format!("D{text}");
        s.properties.push(("serial".into(), format!("V{text}")));
        s.properties.push((format!("k{text}"), format!("u{text}")));
        s.properties
            .push(("cable.data_speed_limit".into(), format!("L{text}")));
        s.charging_diag = Some(ChargingDiagnostic {
            bottleneck: Bottleneck::CableLimit,
            summary: format!("G{text}"),
            detail: format!("T{text}"),
            is_warning: true,
        });
        s
    }

    #[test]
    fn text_output_never_emits_device_controls() {
        let render = |s: DeviceSummary| {
            let mut buf = Vec::new();
            print_text_iter(&mut buf, &[s], false).unwrap();
            String::from_utf8(buf).unwrap()
        };
        let hostile = strip_formatter_sgr(&render(summary_with(HOSTILE)));
        let clean = strip_formatter_sgr(&render(summary_with("plain")));
        let leaked: Vec<char> = hostile
            .chars()
            .filter(|&c| c != '\n' && in_escape_set(c))
            .collect();
        assert!(leaked.is_empty(), "leaked {leaked:?} in {hostile}");
        assert_eq!(
            hostile.lines().count(),
            clean.lines().count(),
            "a device string forged a row:\n{hostile}"
        );
        assert!(hostile.contains("HA\\u{1B}[2J\\u{D}\\u{A}FAKE\\u{202E}Z"));
    }

    #[test]
    fn raw_attributes_are_escaped() {
        let mut dev = UsbDevice {
            speed: 480,
            ..Default::default()
        };
        dev.raw_attributes
            .insert(format!("k{HOSTILE}"), format!("v{HOSTILE}"));
        let s = DeviceSummary::from_usb_device(&dev);
        let mut buf = Vec::new();
        print_text_iter(&mut buf, &[s], true).unwrap();
        let out = strip_formatter_sgr(&String::from_utf8(buf).unwrap());
        assert!(!out.chars().any(|c| c != '\n' && in_escape_set(c)), "{out}");
        assert!(
            out.contains("vA\\u{1B}[2J\\u{D}\\u{A}FAKE\\u{202E}Z"),
            "{out}"
        );
    }

    #[test]
    fn tree_escapes_display_name() {
        let child = UsbDevice {
            product: "Evil\u{1b}]0;x\u{7}Cable\u{202e}gpj.exe".into(),
            speed: 480,
            ..Default::default()
        };
        let root = UsbDevice {
            product: format!("Hub{HOSTILE}"),
            bus_port: "usb1".into(),
            speed: 480,
            children: vec![child],
            ..Default::default()
        };
        let mut buf = Vec::new();
        print_root(&mut buf, &root, &[]).unwrap();
        let out = strip_formatter_sgr(&String::from_utf8(buf).unwrap());
        assert!(!out.chars().any(|c| c != '\n' && in_escape_set(c)), "{out}");
        // One line for the root, one for the child.
        assert_eq!(out.lines().count(), 2, "{out}");
        assert!(
            out.contains("Evil\\u{1B}]0;x\\u{7}Cable\\u{202E}gpj.exe"),
            "{out}"
        );
    }

    #[test]
    fn json_output_not_escaped() {
        let s = summary_with(HOSTILE);
        let v = device_json(&s, false);
        assert_eq!(v["headline"], format!("H{HOSTILE}"));
        let text = serde_json::to_string_pretty(&v).unwrap();
        // serde escapes C0 itself; RLO stays raw; no `\u{..}` text appears.
        assert!(text.contains("HA\\u001b[2J\\r\\nFAKE\u{202e}Z"), "{text}");
        assert!(!text.contains("\\u{"), "{text}");
    }

    #[test]
    fn net_hint_names_the_link_and_escapes_the_interface_name() {
        let dev = UsbDevice {
            bus_port: "2-1".into(),
            ..Default::default()
        };
        let mut n = NetAdapter {
            ifname: "eth\u{1b}[2J\u{202e}x".into(),
            usb_bus_port: "2-1".into(),
            speed_mbps: Some(2500),
            carrier: Some(true),
            ..Default::default()
        };
        let hint = net_hint(std::slice::from_ref(&n), &dev);
        assert!(
            hint.contains("eth\\u{1B}[2J\\u{202E}x: 2.5 Gbps Ethernet"),
            "{hint}"
        );
        assert!(!hint.contains('\u{202e}'), "{hint}");
        assert_eq!(
            hint.matches('\u{1b}').count(),
            2,
            "only DIM and RESET: {hint}"
        );

        assert!(net_hint(&[], &dev).is_empty());

        // The speed counts only with the carrier up; a phone's tethering
        // interface is up without one.
        n.ifname = "usb0".into();
        for (carrier, speed, expected) in [
            (Some(true), Some(1000), "(usb0: 1 Gbps Ethernet)"),
            (Some(true), None, "(usb0: Ethernet link up)"),
            (Some(false), Some(1000), "(usb0: no Ethernet link)"),
            (Some(false), None, "(usb0: no Ethernet link)"),
            (None, None, "(usb0: no Ethernet link)"),
        ] {
            n.carrier = carrier;
            n.speed_mbps = speed;
            let hint = net_hint(std::slice::from_ref(&n), &dev);
            assert!(hint.contains(expected), "{carrier:?} {speed:?}: {hint}");
        }
    }
}
