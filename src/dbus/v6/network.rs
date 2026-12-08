//! The Devices6 `network` section (DBUS-V6-DESIGN-SPEC section 2.2 and
//! the `network.*` rows of section 5): the netdev of a USB Ethernet
//! adapter, on the adapter's existing `usb:` entry (NET-01).
//!
//! The builder reads [`DeviceSummary::network`] only. [`super::entries`]
//! hands every builder a topology-only [`BuildContext`], so the adapter list
//! on the context is empty on the wire; the summary already carries the
//! adapter the manager joined to this USB device.
//!
//! Every fact the kernel could not report is left out (absence means
//! unknown). `duplex` and `operstate` go through explicit `match` arms to
//! spec tables 4.33 and 4.34: an empty value or the kernel's own `unknown`
//! publishes no key, any other value outside the table publishes `unknown`,
//! never the raw kernel string. Speeds and error counters are `u`; the
//! counters already saturate at `u32::MAX` in the model.

use super::{put, SectionMap};
use crate::summary::{BuildContext, DeviceSummary};

/// Build the `network` section of `s`: a USB entry with a joined netdev.
pub(super) fn network(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let n = s.network.as_ref()?;
    let mut map = SectionMap::new();
    put(&mut map, "ifname", n.ifname.as_str());
    if let Some(v) = n.speed_mbps {
        put(&mut map, "speed_mbps", v);
    }
    if let Some(t) = n.duplex.as_deref().and_then(duplex_token) {
        put(&mut map, "duplex", t);
    }
    if let Some(v) = n.carrier {
        put(&mut map, "carrier", v);
    }
    if let Some(t) = n.operstate.as_deref().and_then(operstate_token) {
        put(&mut map, "operstate", t);
    }
    if let Some(v) = n.rx_errors {
        put(&mut map, "rx_errors_count", v);
    }
    if let Some(v) = n.tx_errors {
        put(&mut map, "tx_errors_count", v);
    }
    if let Some(v) = n.adapter_max_mbps {
        put(&mut map, "adapter_max_mbps", v);
    }
    Some(("network", map))
}

/// Spec table 4.33, from the kernel `duplex`; the kernel's own `unknown`
/// publishes no key.
pub(super) fn duplex_token(kernel: &str) -> Option<&'static str> {
    match kernel {
        "full" => Some("full"),
        "half" => Some("half"),
        "" | "unknown" => None,
        _ => Some("unknown"),
    }
}

/// Spec table 4.34, from the kernel `operstate` (RFC 2863 names); the
/// kernel's own `unknown` publishes no key.
pub(super) fn operstate_token(kernel: &str) -> Option<&'static str> {
    match kernel {
        "up" => Some("up"),
        "down" => Some("down"),
        "dormant" => Some("dormant"),
        "lowerlayerdown" => Some("lower_layer_down"),
        "notpresent" => Some("not_present"),
        "testing" => Some("testing"),
        "" | "unknown" => None,
        _ => Some("unknown"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::NetAdapter;
    use crate::usb::UsbDevice;
    use zbus::zvariant::Value;

    fn nic() -> NetAdapter {
        NetAdapter {
            ifname: "enp0s20f0u1u1".into(),
            usb_bus_port: "2-1.1".into(),
            speed_mbps: Some(1000),
            duplex: Some("full".into()),
            carrier: Some(true),
            operstate: Some("up".into()),
            rx_errors: Some(0),
            tx_errors: Some(3),
            adapter_max_mbps: None,
            advertised_max_mbps: None,
        }
    }

    /// The summary of USB device `2-1.1` with `adapters` joined to it.
    fn summary_with(adapters: &[NetAdapter]) -> DeviceSummary {
        let dev = UsbDevice {
            bus_port: "2-1.1".into(),
            ..Default::default()
        };
        let ctx = BuildContext::default().with_net_adapters(adapters);
        DeviceSummary::from_usb_device_in(&dev, &ctx)
    }

    fn section_of(n: NetAdapter) -> SectionMap {
        let (name, map) = network(&summary_with(&[n]), &BuildContext::default()).unwrap();
        assert_eq!(name, "network");
        map
    }

    fn get(map: &SectionMap, key: &str) -> Value<'static> {
        map[key].try_clone().unwrap().into()
    }

    #[test]
    fn section_carries_every_known_fact_with_spec_types() {
        let map = section_of(nic());
        assert_eq!(
            map.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "carrier",
                "duplex",
                "ifname",
                "operstate",
                "rx_errors_count",
                "speed_mbps",
                "tx_errors_count",
            ]
        );
        assert_eq!(get(&map, "ifname"), Value::from("enp0s20f0u1u1"));
        assert_eq!(get(&map, "speed_mbps"), Value::U32(1000));
        assert_eq!(get(&map, "duplex"), Value::from("full"));
        assert_eq!(get(&map, "carrier"), Value::Bool(true));
        assert_eq!(get(&map, "operstate"), Value::from("up"));
        assert_eq!(get(&map, "rx_errors_count"), Value::U32(0));
        assert_eq!(get(&map, "tx_errors_count"), Value::U32(3));
    }

    #[test]
    fn adapter_max_is_published_when_known() {
        let map = section_of(NetAdapter {
            adapter_max_mbps: Some(2500),
            ..nic()
        });
        assert_eq!(get(&map, "adapter_max_mbps"), Value::U32(2500));
    }

    #[test]
    fn absent_facts_publish_no_key_and_false_carrier_is_false() {
        let map = section_of(NetAdapter {
            speed_mbps: None,
            carrier: None,
            duplex: None,
            operstate: None,
            rx_errors: None,
            tx_errors: None,
            ..nic()
        });
        assert_eq!(map.keys().collect::<Vec<_>>(), ["ifname"]);

        let map = section_of(NetAdapter {
            carrier: Some(false),
            ..nic()
        });
        assert_eq!(get(&map, "carrier"), Value::Bool(false));
    }

    #[test]
    fn a_summary_without_an_adapter_has_no_section() {
        assert!(network(&summary_with(&[]), &BuildContext::default()).is_none());
    }

    #[test]
    fn unmapped_kernel_values_publish_unknown_and_empty_ones_no_key() {
        let map = section_of(NetAdapter {
            duplex: Some("simplex".into()),
            operstate: Some("weird".into()),
            ..nic()
        });
        assert_eq!(get(&map, "duplex"), Value::from("unknown"));
        assert_eq!(get(&map, "operstate"), Value::from("unknown"));

        let map = section_of(NetAdapter {
            duplex: Some("unknown".into()),
            operstate: Some(String::new()),
            ..nic()
        });
        assert!(!map.contains_key("duplex"), "{map:?}");
        assert!(!map.contains_key("operstate"), "{map:?}");
    }

    #[test]
    fn duplex_tokens_follow_table_4_33() {
        assert_eq!(duplex_token("full"), Some("full"));
        assert_eq!(duplex_token("half"), Some("half"));
        assert_eq!(duplex_token(""), None);
        assert_eq!(duplex_token("unknown"), None);
        assert_eq!(duplex_token("FULL"), Some("unknown"));
    }

    #[test]
    fn operstate_tokens_follow_table_4_34() {
        for (kernel, token) in [
            ("up", "up"),
            ("down", "down"),
            ("dormant", "dormant"),
            ("testing", "testing"),
            ("lowerlayerdown", "lower_layer_down"),
            ("notpresent", "not_present"),
            ("lower_layer_down", "unknown"),
            ("bogus", "unknown"),
        ] {
            assert_eq!(operstate_token(kernel), Some(token), "{kernel}");
        }
        assert_eq!(operstate_token(""), None);
        assert_eq!(operstate_token("unknown"), None);
    }

    #[test]
    fn devices5_entries_never_carry_a_net_key() {
        let s = summary_with(&[nic()]);
        assert!(
            s.properties.iter().any(|(k, _)| k.starts_with("net.")),
            "the summary carries net.* properties for the CLI"
        );
        let entry = crate::dbus::v5::DeviceEntry::from(&s);
        let leaked: Vec<&str> = entry
            .properties
            .iter()
            .map(|(k, _)| k.as_str())
            .filter(|k| k.starts_with("net."))
            .collect();
        assert!(leaked.is_empty(), "Devices5 leaked {leaked:?}");
    }
}
