//! The `network` section of a USB Ethernet adapter's `usb:` entry; unknown facts and the kernel's
//! own `unknown` publish no key, never the raw string.

use super::{put, SectionMap};
use crate::net::duplex_token;
use crate::summary::{BuildContext, DeviceSummary};

/// Build the `network` section of `s`:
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

/// Table 4.34 (RFC 2863 names); the kernel's `unknown` gives no key.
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
    use zbus::Variant;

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

    fn get(map: &SectionMap, key: &str) -> Variant<'static> {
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
        assert_eq!(get(&map, "ifname"), Variant::from("enp0s20f0u1u1"));
        assert_eq!(get(&map, "speed_mbps"), Variant::U32(1000));
        assert_eq!(get(&map, "duplex"), Variant::from("full"));
        assert_eq!(get(&map, "carrier"), Variant::Bool(true));
        assert_eq!(get(&map, "operstate"), Variant::from("up"));
        assert_eq!(get(&map, "rx_errors_count"), Variant::U32(0));
        assert_eq!(get(&map, "tx_errors_count"), Variant::U32(3));
    }

    #[test]
    fn adapter_max_is_published_when_known() {
        let map = section_of(NetAdapter {
            adapter_max_mbps: Some(2500),
            ..nic()
        });
        assert_eq!(get(&map, "adapter_max_mbps"), Variant::U32(2500));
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
        assert_eq!(get(&map, "carrier"), Variant::Bool(false));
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
        assert_eq!(get(&map, "duplex"), Variant::from("unknown"));
        assert_eq!(get(&map, "operstate"), Variant::from("unknown"));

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
