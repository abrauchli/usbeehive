//! The Devices6 `display` section (DBUS-V6-DESIGN-SPEC section 5, display
//! rows): an external monitor's connector, EDID facts, top mode and live
//! mode (DISP-01..03).
//!
//! Keys: `connector` (`s`), `connector_type` (`s`, table 4.36), `pnp_id`
//! (`s`), `edid_version` (`s`), `max_width_px`, `max_height_px` (`u`) and
//! `max_refresh_hz` (`d`) from the EDID top mode, `live_width_px`,
//! `live_height_px` (`u`) and `live_refresh_hz` (`d`) only when the live
//! mode was read, and `live_mode_status` (`s`, table 4.35). An absent fact
//! publishes no key. The monitor name travels in `identity.product`.

use super::{put, SectionMap};
use crate::display::{connector_type_token, LiveMode};
use crate::summary::{BuildContext, DeviceSummary};

/// Build the `display` section of `s`: display entries only.
pub(super) fn display(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let d = s.display.as_ref()?;
    let mut map = SectionMap::new();
    put(&mut map, "connector", d.connector.clone());
    put(
        &mut map,
        "connector_type",
        connector_type_token(&d.connector_type),
    );
    if let Some(p) = &d.pnp_id {
        put(&mut map, "pnp_id", p.clone());
    }
    if let Some(v) = &d.edid_version {
        put(&mut map, "edid_version", v.clone());
    }
    if let Some(m) = &d.top_mode {
        put(&mut map, "max_width_px", m.width_px);
        put(&mut map, "max_height_px", m.height_px);
        put(&mut map, "max_refresh_hz", m.refresh_hz);
    }
    if let LiveMode::Read {
        width_px,
        height_px,
        refresh_hz,
    } = d.live
    {
        put(&mut map, "live_width_px", width_px);
        put(&mut map, "live_height_px", height_px);
        put(&mut map, "live_refresh_hz", refresh_hz);
    }
    put(&mut map, "live_mode_status", d.live.status_token());
    Some(("display", map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{summaries, DrmConnector};
    use crate::edid::test_vectors::SAMSUNG;
    use zbus::zvariant::Value;

    fn summary(live: LiveMode, edid: bool) -> DeviceSummary {
        let c = DrmConnector {
            name: "card0-DP-1".into(),
            connector_type: "DP".into(),
            connector: "DP-1".into(),
            connector_id: None,
            enabled: Some(true),
            edid: edid.then(|| crate::edid::parse(SAMSUNG).unwrap()),
            typec_link: None,
            live,
        };
        summaries(&[c], &[]).remove(0)
    }

    fn section(s: &DeviceSummary) -> SectionMap {
        display(s, &BuildContext::default()).unwrap().1
    }

    fn get<'a>(map: &'a SectionMap, key: &str) -> Option<&'a Value<'static>> {
        map.get(key).map(|v| &**v)
    }

    fn u(map: &SectionMap, key: &str) -> u32 {
        match get(map, key) {
            Some(Value::U32(v)) => *v,
            other => panic!("{key}: {other:?}"),
        }
    }

    fn d(map: &SectionMap, key: &str) -> f64 {
        match get(map, key) {
            Some(Value::F64(v)) => *v,
            other => panic!("{key}: {other:?}"),
        }
    }

    fn s<'a>(map: &'a SectionMap, key: &str) -> &'a str {
        match get(map, key) {
            Some(Value::Str(v)) => v.as_str(),
            other => panic!("{key}: {other:?}"),
        }
    }

    #[test]
    fn read_live_mode_publishes_live_keys() {
        let map = section(&summary(
            LiveMode::Read {
                width_px: 2560,
                height_px: 1440,
                refresh_hz: 59.95,
            },
            true,
        ));
        assert_eq!(s(&map, "connector"), "DP-1");
        assert_eq!(s(&map, "connector_type"), "displayport");
        assert_eq!(u(&map, "max_width_px"), 3440);
        assert_eq!(u(&map, "live_width_px"), 2560);
        assert_eq!(u(&map, "live_height_px"), 1440);
        assert!((d(&map, "live_refresh_hz") - 59.95).abs() < 1e-9);
        assert_eq!(s(&map, "live_mode_status"), "read");
    }

    #[test]
    fn edid_less_display_has_only_connector_and_status() {
        let map = section(&summary(LiveMode::NotDriven, false));
        let keys: Vec<&str> = map.keys().map(String::as_str).collect();
        assert_eq!(keys, ["connector", "connector_type", "live_mode_status"]);
        assert_eq!(s(&map, "live_mode_status"), "not_driven");
    }

    #[test]
    fn non_display_entries_have_no_section() {
        let usb = DeviceSummary::from_usb_device(&crate::usb::UsbDevice::default());
        assert!(display(&usb, &BuildContext::default()).is_none());
    }
}
