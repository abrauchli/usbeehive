//! External monitors on DRM connectors (DISP-02).
//!
//! The sysfs layer (`Sysfs::drm_connectors`, `sysfs` feature) reads each
//! connected external connector under `/sys/class/drm` into a
//! [`DrmConnector`]: the kernel facts plus the parsed [`EdidInfo`], never the
//! raw EDID bytes (the bytes carry the monitor's serial number, D-06).
//! Everything else here is pure: [`summaries`] turns those connectors into
//! one [`DeviceSummary`] each, with category [`Category::Display`] and the
//! id `drm:<connector name>` (`drm:card1-HDMI-A-1`).
//!
//! Only external connector types become entries ([`split_connector_name`]):
//! internal panels (eDP, LVDS, DSI), virtual and writeback connectors, the
//! card node, render nodes and the `version` file are skipped.

use serde::Serialize;

use crate::edid::{EdidInfo, EdidMode};
use crate::summary::{Category, DeviceClass, DeviceSummary, PowerSummary, Status};
use crate::typec::TypeCPort;

/// Whether the live (currently driven) mode of a display was read, and the
/// mode when it was (spec table 4.35).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveMode {
    /// Read from KMS.
    Read {
        /// Horizontal pixels of the live mode.
        width_px: u32,
        /// Vertical pixels of the live mode.
        height_px: u32,
        /// Refresh rate of the live mode, Hz.
        refresh_hz: f64,
    },
    /// The KMS read was refused (no access to the card node).
    NotPermitted,
    /// The connector is connected but no CRTC drives it.
    NotDriven,
    /// Built without the `drm` feature.
    FeatureDisabled,
    /// Read from a replayed sysfs tree (`--sysfs-root`): the live mode is
    /// never read there, with or without the `drm` feature.
    NotLive,
    /// Not determined.
    Unknown,
}

impl LiveMode {
    /// The `display.live_mode_status` token (spec table 4.35).
    pub fn status_token(&self) -> &'static str {
        match self {
            LiveMode::Read { .. } => "read",
            LiveMode::NotPermitted => "not_permitted",
            LiveMode::NotDriven => "not_driven",
            LiveMode::FeatureDisabled => "feature_disabled",
            LiveMode::NotLive => "not_live",
            LiveMode::Unknown => "unknown",
        }
    }
}

/// One connected external DRM connector, as the sysfs layer reads it.
///
/// Holds the parsed EDID only: the raw bytes, and with them the EDID serial
/// number, are dropped by the reader (D-06).
#[derive(Debug, Clone, PartialEq)]
pub struct DrmConnector {
    /// Directory name under `class/drm`, e.g. `card1-HDMI-A-1`.
    pub name: String,
    /// Kernel connector type, e.g. `HDMI-A` or `DP`.
    pub connector_type: String,
    /// Connector name without the card prefix, e.g. `HDMI-A-1`.
    pub connector: String,
    /// KMS object id from `connector_id` (kernels from about 6.5 on).
    pub connector_id: Option<u32>,
    /// `enabled` attribute: an encoder is bound to the connector.
    pub enabled: Option<bool>,
    /// The parsed EDID, `None` when it is missing, empty or unparseable.
    pub edid: Option<EdidInfo>,
    /// Basename of the kernel's `typec_connector` link (e.g. `port0`), when
    /// firmware pairs the connector with a Type-C port.
    pub typec_link: Option<String>,
    /// Live mode outcome; the device manager sets it after reading.
    pub live: LiveMode,
}

/// A display mode, reduced from an [`EdidMode`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct DisplayMode {
    /// Horizontal pixels.
    pub width_px: u32,
    /// Vertical pixels.
    pub height_px: u32,
    /// Refresh rate, Hz.
    pub refresh_hz: f64,
    /// Pixel clock, Hz.
    pub pixel_clock_hz: u64,
}

impl From<&EdidMode> for DisplayMode {
    fn from(m: &EdidMode) -> Self {
        DisplayMode {
            width_px: m.width,
            height_px: m.height,
            refresh_hz: m.refresh_hz(),
            pixel_clock_hz: m.pixel_clock_hz,
        }
    }
}

/// How a display was joined to its Type-C port
/// ([`crate::topology::typec_join_for_display`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayJoin {
    /// The kernel's `typec_connector` link names the port.
    KernelLink,
    /// The unambiguous-case heuristic (one DP connector, one port with an
    /// entered DisplayPort altmode); it can mis-join.
    Heuristic,
}

/// Typed display facts on a [`DeviceSummary`] of [`Category::Display`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DisplayInfo {
    /// Directory name under `class/drm`, e.g. `card1-HDMI-A-1`; the entry
    /// id is `drm:<drm_name>`.
    pub drm_name: String,
    /// Connector name without the card prefix, e.g. `HDMI-A-1`.
    pub connector: String,
    /// Kernel connector type, e.g. `HDMI-A` ([`connector_type_token`] maps
    /// it).
    pub connector_type: String,
    /// An EDID was read and parsed. `false` when the `edid` file is
    /// missing, empty or unparseable (common behind KVMs and some adapters).
    pub has_edid: bool,
    /// EDID three-letter manufacturer code, e.g. `SAM`.
    pub pnp_id: Option<String>,
    /// EDID version, e.g. `1.3`.
    pub edid_version: Option<String>,
    /// EDID monitor name (0xFC descriptor). Untrusted text from the monitor.
    pub monitor_name: Option<String>,
    /// The monitor's top mode ([`EdidInfo::top_mode`]).
    pub top_mode: Option<DisplayMode>,
    /// One tile's picture, `(width, height)`, when the EDID declares a tiled
    /// display of more than one tile ([`EdidInfo::tile_size`]). A tiled
    /// monitor may be driven one tile per connector; a live mode of this size
    /// counts as the top mode only when every tile is live
    /// ([`Self::tiles_live`]). Serialized only when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile_size_px: Option<(u32, u32)>,
    /// Connectors, this one included, that run exactly one declared tile at
    /// the top refresh (within 1 Hz) of a monitor with this EDID's maker,
    /// name, tile and top mode; 0 without a declared tile. The display
    /// verdict reads one tile as `fine` only when this reaches the number of
    /// tiles the top mode spans (the top mode divided exactly by the tile).
    /// The serial is never read (D-06),
    /// so two identical tiled monitors count together. Never serialized.
    #[serde(skip)]
    pub tiles_live: u32,
    /// Live mode outcome.
    pub live: LiveMode,
    /// Id of the Type-C port the monitor hangs off (`typec:port0`), when
    /// the join is unambiguous.
    pub typec_port_id: Option<String>,
    /// DisplayPort lanes on that Type-C port, when known.
    pub dp_lanes: Option<u32>,
    /// How [`Self::typec_port_id`] was joined; `None` without a join.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typec_join: Option<DisplayJoin>,
    /// The joined port's partner declares itself an Alternate Mode Adapter
    /// (Discover Identity ID Header, UFP product type). `false` when it
    /// declares anything else (a USB-C monitor usually says hub or
    /// peripheral), no identity, or there is no join.
    pub dp_partner_is_adapter: bool,
}

/// External connector types (spec table 4.36 minus eDP): every other
/// kernel type is internal (eDP, LVDS, DSI, DPI, SPI), virtual (Virtual,
/// Writeback) or a legacy TV output.
const EXTERNAL_TYPES: [&str; 7] = ["DP", "HDMI-A", "HDMI-B", "DVI-D", "DVI-I", "VGA", "USB"];

/// Split a `class/drm` directory name into (connector type, connector name)
/// for an external connector: `card1-HDMI-A-1` gives `("HDMI-A",
/// "HDMI-A-1")`. `None` for the card node (`card1`), render nodes,
/// `version`, and every connector type outside the external allowlist.
pub fn split_connector_name(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix("card")?;
    let (card, connector) = rest.split_once('-')?;
    if card.is_empty() || !card.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (kind, index) = connector.rsplit_once('-')?;
    if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    EXTERNAL_TYPES.contains(&kind).then_some((kind, connector))
}

/// The `display.connector_type` token for a kernel connector type (spec
/// table 4.36); anything unmapped is `unknown`.
pub fn connector_type_token(kind: &str) -> &'static str {
    match kind {
        "DP" => "displayport",
        "eDP" => "edp",
        "HDMI-A" => "hdmi_a",
        "HDMI-B" => "hdmi_b",
        "DVI-D" => "dvi_d",
        "DVI-I" => "dvi_i",
        "VGA" => "vga",
        "USB" => "usb",
        _ => "unknown",
    }
}

/// `{w}x{h}@{hz}` with the refresh to two decimals, the value of the
/// `display.top_mode` and `display.live_mode` properties.
fn mode_property(width_px: u32, height_px: u32, refresh_hz: f64) -> String {
    format!("{width_px}x{height_px}@{refresh_hz:.2}")
}

/// How many tiles a tiled monitor's top mode spans: the top mode divided
/// exactly by the declared tile, more than one. `None` when the tile does not
/// divide the top mode, which then is not the tiled composite and proves
/// nothing about the tiles (D-26, WR-02).
pub(crate) fn tile_count(top: &DisplayMode, tile: (u32, u32)) -> Option<u32> {
    let (w, h) = tile;
    if w == 0 || h == 0 || !top.width_px.is_multiple_of(w) || !top.height_px.is_multiple_of(h) {
        return None;
    }
    (top.width_px / w)
        .checked_mul(top.height_px / h)
        .filter(|n| *n > 1)
}

/// `true` when the live mode is exactly `tile` at the top refresh, within
/// 1 Hz.
pub(crate) fn runs_one_tile(live: LiveMode, top: &DisplayMode, tile: (u32, u32)) -> bool {
    matches!(live, LiveMode::Read { width_px, height_px, refresh_hz }
        if (width_px, height_px) == tile && refresh_hz >= top.refresh_hz - 1.0)
}

/// [`DisplayInfo::tiles_live`]: the connectors in `all` (`c` included) whose
/// EDID names the same maker, monitor name, tile and top mode as `c`'s and
/// that run one tile. 0 when `c` declares no tile or no top mode.
fn tiles_live(c: &DrmConnector, all: &[DrmConnector]) -> u32 {
    let Some(edid) = c.edid.as_ref() else {
        return 0;
    };
    let (Some(tile), Some(top)) = (edid.tile_size, edid.top_mode().map(DisplayMode::from)) else {
        return 0;
    };
    let same_model = |other: &EdidInfo| {
        other.tile_size == Some(tile)
            && other.pnp_id == edid.pnp_id
            && other.monitor_name == edid.monitor_name
            && other
                .top_mode()
                .is_some_and(|m| (m.width, m.height) == (top.width_px, top.height_px))
    };
    let live = all
        .iter()
        .filter(|o| o.edid.as_ref().is_some_and(same_model) && runs_one_tile(o.live, &top, tile))
        .count();
    u32::try_from(live).unwrap_or(u32::MAX)
}

/// The typed facts of one connector, joined to its Type-C port when
/// [`crate::topology::typec_port_for_display`] finds one.
fn display_info(c: &DrmConnector, all: &[DrmConnector], typec_ports: &[TypeCPort]) -> DisplayInfo {
    let edid = c.edid.as_ref();
    let join = crate::topology::typec_join_for_display(c, all, typec_ports);
    let port = join.map(|(p, _)| p);
    let partner = port.and_then(|p| p.partner.as_ref());
    DisplayInfo {
        drm_name: c.name.clone(),
        connector: c.connector.clone(),
        connector_type: c.connector_type.clone(),
        has_edid: edid.is_some(),
        pnp_id: edid.and_then(|e| e.pnp_id.clone()),
        edid_version: edid.and_then(|e| e.edid_version.clone()),
        monitor_name: edid.and_then(|e| e.monitor_name.clone()),
        top_mode: edid.and_then(EdidInfo::top_mode).map(DisplayMode::from),
        tile_size_px: edid.and_then(|e| e.tile_size),
        tiles_live: tiles_live(c, all),
        live: c.live,
        typec_port_id: port.map(|p| format!("typec:{}", p.port_name)),
        dp_lanes: partner.and_then(|partner| partner.altmodes.iter().find_map(|a| a.dp_lanes())),
        typec_join: join.map(|(_, j)| j),
        dp_partner_is_adapter: partner
            .and_then(|partner| partner.identity.as_ref())
            .and_then(|id| id.vdos.first())
            .is_some_and(|&header| {
                crate::pd::decode_id_header(header).ufp_product_type
                    == Some(crate::pd::ProductType::Ama)
            }),
    }
}

/// One [`DeviceSummary`] per connector, in input order.
///
/// Headline and product are the EDID monitor name (untrusted text; the CLI
/// escapes it), else `Display on <connector>`. Properties: `display.connector`,
/// `display.pnp_id`, `display.edid_version`, `display.top_mode`
/// (`3440x1440@99.98`), `display.live_mode` when the live mode was read, and
/// `display.via` (`typec:port0`) when the monitor joins a Type-C port
/// ([`crate::topology::typec_port_for_display`]), which also sets
/// [`DisplayInfo::typec_port_id`] and that port's [`DisplayInfo::dp_lanes`].
pub fn summaries(displays: &[DrmConnector], typec_ports: &[TypeCPort]) -> Vec<DeviceSummary> {
    displays
        .iter()
        .map(|c| summary(display_info(c, displays, typec_ports)))
        .collect()
}

fn summary(info: DisplayInfo) -> DeviceSummary {
    let mut properties: Vec<(String, String)> =
        vec![("display.connector".into(), info.connector.clone())];
    if let Some(p) = &info.pnp_id {
        properties.push(("display.pnp_id".into(), p.clone()));
    }
    if let Some(v) = &info.edid_version {
        properties.push(("display.edid_version".into(), v.clone()));
    }
    if let Some(m) = &info.top_mode {
        properties.push((
            "display.top_mode".into(),
            mode_property(m.width_px, m.height_px, m.refresh_hz),
        ));
    }
    if let LiveMode::Read {
        width_px,
        height_px,
        refresh_hz,
    } = info.live
    {
        properties.push((
            "display.live_mode".into(),
            mode_property(width_px, height_px, refresh_hz),
        ));
    }
    if let Some(via) = &info.typec_port_id {
        properties.push(("display.via".into(), via.clone()));
    }
    let name = info.monitor_name.clone().unwrap_or_default();
    let headline = if name.is_empty() {
        format!("Display on {}", info.connector)
    } else {
        name.clone()
    };
    DeviceSummary {
        category: Category::Display,
        device_class: DeviceClass::Unknown,
        device_subclass: String::new(),
        status: Status::Connected,
        headline,
        subtitle: info.connector.clone(),
        icon: "video-display".into(),
        vendor: String::new(),
        product: name,
        vendor_id: 0,
        product_id: 0,
        primary_driver: String::new(),
        properties,
        link_speed_mbps: 0,
        usb_version: String::new(),
        power: PowerSummary::default(),
        charging_diag: None,
        charging: None,
        data_rate: None,
        battery: None,
        usb_device: None,
        typec_port: None,
        power_delivery: None,
        cable: None,
        network: None,
        display: Some(info),
        tb_router: None,
        data_link: None,
        tb_route: None,
        usb4_active: None,
        trust: None,
        vendor_db: None,
        fault: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edid::test_vectors::SAMSUNG;

    fn connector(name: &str, edid: Option<&[u8]>) -> DrmConnector {
        let (kind, conn) = split_connector_name(name).expect("external connector");
        DrmConnector {
            name: name.into(),
            connector_type: kind.into(),
            connector: conn.into(),
            connector_id: Some(129),
            enabled: Some(false),
            edid: edid.and_then(|b| crate::edid::parse(b).ok()),
            typec_link: None,
            live: LiveMode::NotLive,
        }
    }

    fn prop<'a>(s: &'a DeviceSummary, key: &str) -> Option<&'a str> {
        s.properties
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn split_keeps_external_connectors() {
        assert_eq!(
            split_connector_name("card1-HDMI-A-1"),
            Some(("HDMI-A", "HDMI-A-1"))
        );
        assert_eq!(split_connector_name("card0-DP-3"), Some(("DP", "DP-3")));
        assert_eq!(
            split_connector_name("card12-DVI-I-2"),
            Some(("DVI-I", "DVI-I-2"))
        );
        assert_eq!(split_connector_name("card0-USB-1"), Some(("USB", "USB-1")));
        assert_eq!(split_connector_name("card0-VGA-1"), Some(("VGA", "VGA-1")));
    }

    #[test]
    fn split_skips_nodes_and_internal_types() {
        for name in [
            "card1",
            "renderD128",
            "version",
            "card1-Writeback-1",
            "card1-eDP-1",
            "card0-LVDS-1",
            "card0-DSI-1",
            "card0-Virtual-1",
            "card0-DPI-1",
            "card0-SPI-1",
            "card0-TV-1",
            "card0-SVIDEO-1",
            "card0-Composite-1",
            "card0-Component-1",
            "card0-DIN-1",
            "card0-DVI-A-1",
            "card0-Unknown-1",
            "card-DP-1",
            "cardX-DP-1",
            "card0-DP",
            "card0-DP-",
            "card0-DP-x",
            "",
        ] {
            assert_eq!(split_connector_name(name), None, "{name}");
        }
    }

    #[test]
    fn connector_type_tokens_follow_table_4_36() {
        for (kind, token) in [
            ("DP", "displayport"),
            ("eDP", "edp"),
            ("HDMI-A", "hdmi_a"),
            ("HDMI-B", "hdmi_b"),
            ("DVI-D", "dvi_d"),
            ("DVI-I", "dvi_i"),
            ("VGA", "vga"),
            ("USB", "usb"),
            ("LVDS", "unknown"),
            ("Writeback", "unknown"),
            ("", "unknown"),
        ] {
            assert_eq!(connector_type_token(kind), token, "{kind}");
        }
    }

    #[test]
    fn live_mode_tokens_follow_table_4_35() {
        let read = LiveMode::Read {
            width_px: 1,
            height_px: 1,
            refresh_hz: 60.0,
        };
        for (mode, token) in [
            (read, "read"),
            (LiveMode::NotPermitted, "not_permitted"),
            (LiveMode::NotDriven, "not_driven"),
            (LiveMode::FeatureDisabled, "feature_disabled"),
            (LiveMode::NotLive, "not_live"),
            (LiveMode::Unknown, "unknown"),
        ] {
            assert_eq!(mode.status_token(), token);
        }
    }

    #[test]
    fn samsung_summary_carries_name_pnp_version_and_top_mode() {
        let s = &summaries(&[connector("card1-HDMI-A-1", Some(SAMSUNG))], &[])[0];
        assert_eq!(s.category, Category::Display);
        assert_eq!(s.device_class, DeviceClass::Unknown);
        assert_eq!(s.status, Status::Connected);
        assert_eq!(s.id(), "drm:card1-HDMI-A-1");
        assert_eq!(s.headline, "LS34A650U");
        assert_eq!(s.product, "LS34A650U");
        assert_eq!(s.subtitle, "HDMI-A-1");
        assert_eq!(s.icon, "video-display");
        assert!(s.vendor.is_empty());
        assert_eq!((s.vendor_id, s.product_id), (0, 0));
        assert_eq!(prop(s, "display.connector"), Some("HDMI-A-1"));
        assert_eq!(prop(s, "display.pnp_id"), Some("SAM"));
        assert_eq!(prop(s, "display.edid_version"), Some("1.3"));
        assert_eq!(prop(s, "display.top_mode"), Some("3440x1440@99.98"));
        assert_eq!(prop(s, "display.live_mode"), None);
        let d = s.display.as_ref().unwrap();
        assert_eq!(d.drm_name, "card1-HDMI-A-1");
        assert!(d.has_edid);
        assert_eq!(d.connector_type, "HDMI-A");
        let top = d.top_mode.unwrap();
        assert_eq!((top.width_px, top.height_px), (3440, 1440));
        assert_eq!(top.pixel_clock_hz, 543_500_000);
        assert!((top.refresh_hz - 99.98).abs() < 0.01);
        assert_eq!(d.live, LiveMode::NotLive);
        assert_eq!(d.typec_port_id, None);
    }

    #[test]
    fn studio_display_carries_its_5k_top_and_tile_size() {
        let bytes = crate::edid::test_vectors::hex(crate::edid::test_vectors::STUDIO_DISPLAY);
        let s = &summaries(&[connector("card1-DP-1", Some(&bytes))], &[])[0];
        let d = s.display.as_ref().unwrap();
        let top = d.top_mode.unwrap();
        assert_eq!((top.width_px, top.height_px), (5120, 2880));
        assert_eq!(d.tile_size_px, Some((2560, 2880)));
        // Untiled monitors carry none, and it never serializes as null.
        let s = &summaries(&[connector("card1-HDMI-A-1", Some(SAMSUNG))], &[])[0];
        let d = s.display.as_ref().unwrap();
        assert_eq!(d.tile_size_px, None);
        let json = serde_json::to_string(d).unwrap();
        assert!(!json.contains("tile_size_px"), "{json}");
    }

    #[test]
    fn tiles_live_counts_the_connectors_running_a_tile_of_the_same_monitor() {
        let bytes = crate::edid::test_vectors::hex(crate::edid::test_vectors::STUDIO_DISPLAY);
        let tile = LiveMode::Read {
            width_px: 2560,
            height_px: 2880,
            refresh_hz: 60.0,
        };
        let mut a = connector("card1-DP-1", Some(&bytes));
        a.live = tile;
        let mut b = connector("card1-DP-2", Some(&bytes));
        // One tile driven, the other connector dark: 1 of 2.
        let live = |cs: &[DrmConnector]| -> Vec<u32> {
            summaries(cs, &[])
                .iter()
                .map(|s| s.display.as_ref().unwrap().tiles_live)
                .collect()
        };
        assert_eq!(live(&[a.clone(), b.clone()]), [1, 1]);
        // Both tiles driven: 2 on each entry.
        b.live = tile;
        assert_eq!(live(&[a.clone(), b.clone()]), [2, 2]);
        // Another monitor model never counts, and an untiled one reads 0.
        let mut c = connector("card1-HDMI-A-1", Some(SAMSUNG));
        c.live = tile;
        assert_eq!(live(&[a.clone(), c]), [1, 0]);
        // A tile mode far below the top refresh is not a live tile.
        a.live = LiveMode::Read {
            width_px: 2560,
            height_px: 2880,
            refresh_hz: 30.0,
        };
        assert_eq!(live(&[a, b]), [1, 1]);
        let top = DisplayMode {
            width_px: 5120,
            height_px: 2880,
            refresh_hz: 60.0,
            pixel_clock_hz: 0,
        };
        assert_eq!(tile_count(&top, (2560, 2880)), Some(2));
        assert_eq!(tile_count(&top, (5120, 2880)), None);
        assert_eq!(tile_count(&top, (1700, 2880)), None);
        assert_eq!(tile_count(&top, (0, 2880)), None);
    }

    #[test]
    fn edid_less_connector_gets_a_generic_headline() {
        let s = &summaries(&[connector("card0-DP-2", None)], &[])[0];
        assert_eq!(s.headline, "Display on DP-2");
        assert!(s.product.is_empty());
        assert_eq!(
            s.properties,
            vec![("display.connector".to_string(), "DP-2".to_string())]
        );
        let d = s.display.as_ref().unwrap();
        assert!(!d.has_edid);
        assert_eq!((d.pnp_id.as_deref(), d.top_mode), (None, None));
    }

    #[test]
    fn live_mode_property_only_when_read() {
        let mut c = connector("card1-HDMI-A-1", Some(SAMSUNG));
        c.live = LiveMode::Read {
            width_px: 2560,
            height_px: 1440,
            refresh_hz: 59.951,
        };
        let s = &summaries(&[c], &[])[0];
        assert_eq!(prop(s, "display.live_mode"), Some("2560x1440@59.95"));
    }

    fn dp_port(pin: &str) -> TypeCPort {
        TypeCPort {
            port_name: "port0".into(),
            partner: Some(crate::typec::TypeCPartner {
                altmodes: vec![crate::typec::TypeCAltMode {
                    svid: 0xFF01,
                    mode: 1,
                    active: true,
                    dp_pin_assignment: Some(pin.into()),
                    dp_configuration: Some("source".into()),
                    dp_hpd: Some(true),
                }],
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn joined_display_carries_via_and_lanes() {
        let mut c = connector("card0-DP-1", Some(SAMSUNG));
        c.typec_link = Some("port0".into());
        let s = &summaries(&[c], &[dp_port("C")])[0];
        let d = s.display.as_ref().unwrap();
        assert_eq!(d.typec_port_id.as_deref(), Some("typec:port0"));
        assert_eq!(d.dp_lanes, Some(4));
        assert_eq!(d.typec_join, Some(DisplayJoin::KernelLink));
        assert!(!d.dp_partner_is_adapter);
        assert_eq!(prop(s, "display.via"), Some("typec:port0"));
    }

    #[test]
    fn unjoined_display_has_no_via() {
        let s = &summaries(
            &[connector("card1-HDMI-A-1", Some(SAMSUNG))],
            &[dp_port("D")],
        )[0];
        let d = s.display.as_ref().unwrap();
        assert_eq!((d.typec_port_id.as_deref(), d.dp_lanes), (None, None));
        assert_eq!(d.typec_join, None);
        assert_eq!(prop(s, "display.via"), None);
    }

    #[test]
    fn partner_adapter_comes_from_the_id_header() {
        // ID Header UFP product type in bits 29..27: 0b101 is an Alternate
        // Mode Adapter, 0b001 a hub (what a USB-C monitor usually says).
        for (ufp, adapter) in [(0b101u32, true), (0b001, false)] {
            let mut port = dp_port("D");
            port.partner.as_mut().unwrap().identity = Some(crate::typec::TypeCIdentity {
                vdos: vec![ufp << 27],
                ..Default::default()
            });
            let mut c = connector("card0-DP-1", Some(SAMSUNG));
            c.typec_link = Some("port0".into());
            let s = &summaries(&[c], &[port])[0];
            let d = s.display.as_ref().unwrap();
            assert_eq!(d.dp_partner_is_adapter, adapter, "ufp {ufp:#b}");
            assert_eq!(d.dp_lanes, Some(2));
        }
    }
}
