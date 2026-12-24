//! Cable reports for the usbeehive issue tracker (OUT-02).
//!
//! [`cable_report`] turns a snapshot's summaries into a Markdown report of
//! every USB-C port with a partner or a cable, plus a link that opens a
//! pre-filled GitHub issue form for it. This module only builds the text: it
//! never opens a browser and never sends anything. The person filing the
//! report opens the link, reviews the form and submits it.
//!
//! Every device-supplied string (names from descriptors, `usb.ids`, the
//! fingerprints file) is escaped with [`crate::text::escape_controls`] and
//! placed inside a fenced code block whose fence is longer than any backtick
//! run in it, so a string can neither leave its block nor forge a table row.
//! Tables hold fixed vocabulary and numbers only.
//!
//! Never included: USB serial numbers, BOS Container IDs, Thunderbolt unique
//! ids and keys, and raw sysfs attribute maps. The report reads none of
//! them, so none can reach the Markdown or the link.

use std::fmt::Write as _;

use crate::pd::{cable_current_label, cable_speed_label};
use crate::power::watts_label;
use crate::sources::sources_for;
use crate::summary::{cable_identity, DeviceSummary};
use crate::text::escape_controls;
use crate::vendor;

/// The longest issue link [`cable_report`] produces, in bytes.
///
/// GitHub rejects URLs near 8 KB (`414 URI Too Long`); the exact limit is
/// undocumented, so this keeps a margin. A longer report is cut at a line
/// boundary in the link only, never in [`Report::markdown`].
pub const MAX_URL_LEN: usize = 7500;

/// The issue form the link opens (`.github/ISSUE_TEMPLATE/cable-report.yml`).
const ISSUE_BASE: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/issues/new?template=cable-report.yml"
);

/// The last line of a report cut to fit [`MAX_URL_LEN`].
const TRUNCATED: &str = "(report truncated; paste the full Markdown above)";

/// The sentence of a report with no USB-C port to describe.
const NO_PORT: &str = "No USB-C port with a partner or cable was found.";

/// A cable report: the Markdown and the issue link that carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The full Markdown report.
    pub markdown: String,
    /// A `/issues/new` link to the cable-report form with the title and the
    /// report pre-filled, percent-encoded, at most [`MAX_URL_LEN`] bytes.
    /// Opening it sends nothing; the form still has to be submitted.
    pub issue_url: String,
}

/// Build the cable report of `devices` (as from `DeviceManager::devices`).
///
/// One section per USB-C port with a partner or a cable: the device names
/// (escaped, fenced), a facts table with each fact's source, the raw
/// identity VDOs in hex, the cable trust state and flags, the charger
/// profiles and the verdict summaries. With no such port the report says so,
/// and the link still opens the form.
pub fn cable_report(devices: &[DeviceSummary]) -> Report {
    let ports: Vec<&DeviceSummary> = devices
        .iter()
        .filter(|d| {
            d.typec_port
                .as_ref()
                .is_some_and(|p| p.partner.is_some() || p.cable.is_some())
        })
        .collect();

    let mut md = String::new();
    md.push_str("# usbeehive cable report\n\n");
    let _ = writeln!(md, "usbeehive {}", env!("CARGO_PKG_VERSION"));
    if ports.is_empty() {
        md.push('\n');
        md.push_str(NO_PORT);
        md.push('\n');
    }
    for dev in &ports {
        write_port(&mut md, dev);
    }

    let title = title(&ports);
    let issue_url = issue_url(&title, &md);
    Report {
        markdown: md,
        issue_url,
    }
}

/// The issue title, from fixed vocabulary only: the first cable's VID and
/// speed. A cable without a read SOP' identity has no VID (its `vendor_id`
/// is a 0 placeholder, not the `zero_vid` trust fact), so the title says
/// so instead.
fn title(ports: &[&DeviceSummary]) -> String {
    let Some((dev, c)) = ports.iter().find_map(|d| d.cable.as_ref().map(|c| (*d, c))) else {
        return "[Cable report] no USB-C cable found".into();
    };
    if cable_identity(dev).is_none() {
        return "[Cable report] cable without a readable e-marker".into();
    }
    let speed = c.speed.map(cable_speed_label).unwrap_or("speed unknown");
    format!("[Cable report] VID 0x{:04X}, {speed}", c.vendor_id)
}

/// One `## USB-C port <n>` section.
fn write_port(md: &mut String, dev: &DeviceSummary) {
    let Some(port) = &dev.typec_port else {
        return;
    };
    let _ = write!(md, "\n## USB-C port {}\n", port.port_number);
    write_names(md, dev);
    write_facts(md, dev);
    write_vdos(md, dev);
    write_trust(md, dev);
    write_profiles(md, dev);
    write_verdicts(md, dev);
}

/// The device-supplied names, escaped, in one fenced block.
fn write_names(md: &mut String, dev: &DeviceSummary) {
    let mut lines: Vec<String> = Vec::new();
    let mut push = |label: &str, value: &str| {
        if !value.is_empty() {
            lines.push(format!("{label}: {}", escape_controls(value)));
        }
    };
    push("Headline", &dev.headline);
    push("Subtitle", &dev.subtitle);
    push("Vendor", &dev.vendor);
    push("Product", &dev.product);
    if let Some(v) = dev.vendor_db.as_ref().filter(|v| v.name != dev.vendor) {
        push("Vendor (name database)", &v.name);
    }
    if let Some(c) = &dev.cable {
        let name = match &c.vendor_db {
            Some(v) => v.name.as_str(),
            None => c.vendor_name.as_str(),
        };
        if !vendor::is_hex_fallback(name) {
            push("Cable vendor", name);
        }
        if let Some(chip) = c.emarker_chip_vendor {
            push("E-marker chip by", chip);
        }
        if let Some(name) = c.fingerprint_name.as_deref() {
            push("Cable fingerprint", name);
        }
    }
    if lines.is_empty() {
        return;
    }
    let body = lines.join("\n");
    let fence = fence_for(&body);
    let _ = write!(
        md,
        "\nNames (device-supplied, escaped):\n\n{fence}text\n{body}\n{fence}\n"
    );
}

/// The facts table: fixed vocabulary and numbers, each with its source.
fn write_facts(md: &mut String, dev: &DeviceSummary) {
    let sources = sources_for(dev);
    let mut rows: Vec<(&str, String, &str)> = Vec::new();
    let mut row = |fact: &'static str, value: String, key: &str| {
        let src = sources.get(key).map(|s| s.label()).unwrap_or("");
        rows.push((fact, value, src));
    };
    let port = dev.typec_port.as_ref();
    let yes_no = |b: bool| if b { "yes" } else { "no" }.to_string();
    row(
        "Partner connected",
        yes_no(port.is_some_and(|p| p.partner.is_some())),
        "",
    );
    row(
        "Cable present",
        yes_no(port.is_some_and(|p| p.cable.is_some())),
        "",
    );
    if let Some(c) = &dev.cable {
        if let Some(s) = c.speed {
            row("Cable speed", cable_speed_label(s).into(), "cable.speed");
        }
        if let Some(i) = c.current_rating {
            row(
                "Cable max current",
                cable_current_label(i).into(),
                "cable.current",
            );
        }
        if c.max_watts > 0 {
            row(
                "Cable max power",
                format!("{}W", c.max_watts),
                "cable.max_power_mw",
            );
        }
        if let Some(v) = c.max_vbus_volts {
            row("Cable max VBUS", format!("{v}V"), "cable.max_vbus_mv");
        }
        if c.vdo_layout.is_some() {
            row(
                "Cable EPR capable",
                yes_no(c.epr_capable),
                "cable.epr_capable",
            );
        }
        if c.is_active || c.is_passive {
            let kind = if c.is_active { "active" } else { "passive" };
            row("Cable type", kind.into(), "cable.type");
        }
        if let Some(ns) = c.latency_max_ns {
            row(
                "Cable latency",
                format!("up to {ns} ns"),
                "cable.latency_max_ns",
            );
        }
    }
    if let Some(id) = cable_identity(dev) {
        row(
            "Cable VID",
            format!("0x{:04X}", id.vendor_id),
            "cable.vendor_id",
        );
        row(
            "Cable PID",
            format!("0x{:04X}", id.product_id),
            "cable.product_id",
        );
    }
    if let Some(pd) = &dev.power_delivery {
        if sources.contains_key("power.charger_max_mw") {
            row(
                "Charger maximum",
                watts_label(pd.max_source_power_mw),
                "power.charger_max_mw",
            );
        }
    }
    // Only a reading the `power` section would publish (a distrusted UCSI
    // reading is left out).
    if sources.contains_key("power.requested_mw") {
        if let Some(mw) = port
            .and_then(|p| p.power_supply.as_ref())
            .and_then(|p| p.negotiated_power_mw())
        {
            row(
                "Requested power",
                watts_label(u32::try_from(mw).unwrap_or(u32::MAX)),
                "power.requested_mw",
            );
        }
    }
    md.push_str("\n| Fact | Value | Source |\n|---|---|---|\n");
    for (fact, value, src) in rows {
        let _ = writeln!(md, "| {fact} | {value} | {src} |");
    }
}

/// The raw identity VDOs of the cable and the partner, in USB-PD spec order.
fn write_vdos(md: &mut String, dev: &DeviceSummary) {
    let partner = dev
        .typec_port
        .as_ref()
        .and_then(|p| p.partner.as_ref())
        .and_then(|p| p.identity.as_ref())
        .filter(|id| !id.vdos.is_empty());
    let cable = cable_identity(dev);
    if cable.is_none() && partner.is_none() {
        return;
    }
    md.push_str("\nRaw identity VDOs:\n\n| Identity | Index | Role | Value |\n|---|---|---|---|\n");
    let is_vpd = dev.cable.as_ref().is_some_and(|c| c.vpd.is_some());
    for (who, id, is_cable) in [
        ("cable (SOP')", cable, true),
        ("partner (SOP)", partner, false),
    ] {
        let Some(id) = id else {
            continue;
        };
        for (i, vdo) in id.vdos.iter().enumerate() {
            let _ = writeln!(
                md,
                "| {who} | {i} | {} | 0x{vdo:08X} |",
                vdo_role(i, is_cable, is_vpd)
            );
        }
    }
}

/// The USB-PD role of identity VDO `i` (spec order: ID Header, Cert Stat,
/// Product, then the product type VDOs).
fn vdo_role(i: usize, is_cable: bool, is_vpd: bool) -> &'static str {
    match (i, is_cable) {
        (0, _) => "ID Header",
        (1, _) => "Cert Stat",
        (2, _) => "Product",
        (3, true) if is_vpd => "VPD VDO",
        (3, true) => "Cable VDO",
        (3, false) => "Product Type VDO 1",
        (4, _) => "Product Type VDO 2",
        (5, _) => "Product Type VDO 3",
        _ => "Other",
    }
}

/// The cable trust state and one bullet per flag.
fn write_trust(md: &mut String, dev: &DeviceSummary) {
    let Some(r) = &dev.trust else {
        return;
    };
    let _ = write!(md, "\nCable trust: {}\n", r.state_sentence());
    if !r.flags.is_empty() {
        md.push('\n');
    }
    for f in &r.flags {
        let _ = writeln!(
            md,
            "- {}: {}",
            f.severity.wire_token(),
            escape_controls(&f.sentence(r.vendor_id))
        );
    }
}

/// One bullet per source profile of the partner, the active one marked. The
/// heading calls the partner a charger only when this machine does not power
/// it.
fn write_profiles(md: &mut String, dev: &DeviceSummary) {
    let Some(pd) = dev
        .power_delivery
        .as_ref()
        .filter(|pd| !pd.source_capabilities.is_empty())
    else {
        return;
    };
    md.push_str(if dev.is_sourcing() {
        "\nPartner's source profiles:\n\n"
    } else {
        "\nCharger profiles:\n\n"
    });
    for pdo in &pd.source_capabilities {
        let active = if pdo.is_active { " (active)" } else { "" };
        // A battery supply declares its power, not a current.
        let current = match pdo.current_ma {
            0 => String::new(),
            _ => format!(" at {}", pdo.current_label()),
        };
        let _ = writeln!(
            md,
            "- {}{current} = {}{active}",
            pdo.voltage_label(),
            pdo.power_label()
        );
    }
}

/// One bullet per verdict summary.
fn write_verdicts(md: &mut String, dev: &DeviceSummary) {
    let verdicts = dev.verdicts();
    if verdicts.is_empty() {
        return;
    }
    md.push_str("\nVerdicts:\n\n");
    for v in &verdicts {
        let _ = writeln!(
            md,
            "- {} ({}): {}",
            v.family.wire_token(),
            v.severity.wire_token().unwrap_or("fine"),
            escape_controls(&v.summary)
        );
    }
}

/// The issue link for `title` and `body`, cut to [`MAX_URL_LEN`].
fn issue_url(title: &str, body: &str) -> String {
    let head = format!("{ISSUE_BASE}&title={}&report=", percent_encode(title));
    let full = percent_encode(body);
    if head.len() + full.len() <= MAX_URL_LEN {
        return head + &full;
    }
    head.clone() + &percent_encode(&truncated_body(body, MAX_URL_LEN - head.len()))
}

/// The longest prefix of `body`'s lines, outside any fenced block, whose
/// encoding plus the [`TRUNCATED`] line fits `budget` bytes.
fn truncated_body(body: &str, budget: usize) -> String {
    let tail = percent_encode(TRUNCATED).len();
    let mut used = 0;
    let mut keep = 0;
    let mut cut = 0;
    let mut in_fence = false;
    for (i, line) in body.lines().enumerate() {
        // `%0A` after every kept line.
        used += percent_encode(line).len() + 3;
        if used + tail > budget {
            break;
        }
        // A fence line is the only line this module starts with a backtick.
        if line.starts_with('`') {
            in_fence = !in_fence;
        }
        if !in_fence {
            keep = i + 1;
            cut = used;
        }
    }
    debug_assert!(cut + tail <= budget);
    let mut out: String = body.lines().take(keep).fold(String::new(), |mut s, l| {
        s.push_str(l);
        s.push('\n');
        s
    });
    out.push_str(TRUNCATED);
    out
}

/// Percent-encode every byte of `s` outside the RFC 3986 unreserved set
/// (`A-Z a-z 0-9 - . _ ~`), uppercase hex.
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// A Markdown code fence for `content`: one backtick longer than its longest
/// backtick run, at least three.
fn fence_for(content: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in content.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bos::{BosCapability, BosDescriptors};
    use crate::cable::CableInfo;
    use crate::typec::{TypeCCable, TypeCIdentity, TypeCPartner, TypeCPort};
    use crate::usb::UsbDevice;

    #[test]
    fn profiles_show_the_voltage_range_and_no_undeclared_current() {
        use crate::power::{PdoType, PowerDataObject, PowerDeliveryPort};
        let pdo = |r#type, current_ma, power_mw| PowerDataObject {
            r#type,
            voltage_mv: 5_000,
            max_voltage_mv: 20_000,
            current_ma,
            power_mw,
            ..Default::default()
        };
        let mut dev = emarked_port(0);
        dev.power_delivery = Some(PowerDeliveryPort {
            source_capabilities: vec![
                pdo(PdoType::VariableSupply, 3_000, 60_000),
                pdo(PdoType::Battery, 0, 45_000),
            ],
            ..Default::default()
        });
        let mut md = String::new();
        write_profiles(&mut md, &dev);
        assert!(md.contains("- 5.0-20.0V at 3.00A = 60W\n"), "{md}");
        assert!(md.contains("- 5.0-20.0V = 45W\n"), "{md}");
    }

    /// Decode a percent-encoded value (test helper).
    fn percent_decode(s: &str) -> String {
        let b = s.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        String::from_utf8(out).unwrap()
    }

    /// The decoded value of query parameter `name` in `url`.
    fn param(url: &str, name: &str) -> String {
        let query = url.split_once('?').unwrap().1;
        let raw = query
            .split('&')
            .find_map(|kv| kv.strip_prefix(&format!("{name}=")))
            .unwrap();
        percent_decode(raw)
    }

    /// A Type-C port with a partner and a passive 240 W EPR cable
    /// (Apple VID, 10 Gbps, 5 A, 50 V), as the `epr_charger_epr_cable`
    /// golden scenario builds it.
    fn emarked_port(n: i32) -> DeviceSummary {
        let cable = TypeCCable {
            r#type: "passive".into(),
            plug_type: "type-c".into(),
            identity: Some(TypeCIdentity {
                vendor_id: 0x05AC,
                product_id: 0,
                vdos: vec![
                    (3 << 27) | 0x05AC,
                    0,
                    0,
                    2 | (2 << 5) | (3 << 9) | (1 << 13) | (1 << 17),
                ],
            }),
            pd_revision: "3.1".into(),
            ..Default::default()
        };
        let info = CableInfo::from_typec_cable(&cable);
        let port = TypeCPort {
            port_name: format!("port{n}"),
            port_number: n,
            partner: Some(TypeCPartner::default()),
            cable: Some(cable),
            ..Default::default()
        };
        DeviceSummary::from_typec_port(&port, None, Some(info), None)
    }

    #[test]
    fn percent_encode_keeps_only_unreserved() {
        assert_eq!(
            percent_encode("a b&c#d%e~f.g-h_i/ü"),
            "a%20b%26c%23d%25e~f.g-h_i%2F%C3%BC"
        );
        assert_eq!(percent_encode("AZaz09"), "AZaz09");
        assert_eq!(percent_encode("\n=+?"), "%0A%3D%2B%3F");
    }

    #[test]
    fn fence_is_longer_than_any_backtick_run() {
        assert_eq!(fence_for("plain"), "```");
        assert_eq!(fence_for("a ``` b"), "````");
        assert_eq!(fence_for("````"), "`````");
        assert_eq!(fence_for("a `b` c"), "```");
    }

    #[test]
    fn no_port_says_so_and_still_links_the_form() {
        let usb = DeviceSummary::from_usb_device(&UsbDevice::default());
        let bare = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        for devices in [vec![], vec![usb, bare]] {
            let r = cable_report(&devices);
            assert!(r.markdown.contains(NO_PORT), "{}", r.markdown);
            assert!(r.markdown.contains(env!("CARGO_PKG_VERSION")));
            assert!(r.issue_url.starts_with(
                "https://github.com/abrauchli/usbeehive/issues/new?template=cable-report.yml&title="
            ));
            assert_eq!(
                param(&r.issue_url, "title"),
                "[Cable report] no USB-C cable found"
            );
            assert_eq!(param(&r.issue_url, "report"), r.markdown);
        }
    }

    #[test]
    fn emarked_cable_report_has_facts_vdos_trust_and_title() {
        let r = cable_report(&[emarked_port(0)]);
        let md = &r.markdown;
        assert!(md.starts_with("# usbeehive cable report\n"), "{md}");
        assert!(md.contains(&format!("usbeehive {}\n", env!("CARGO_PKG_VERSION"))));
        assert!(md.contains("## USB-C port 0\n"), "{md}");
        assert!(md.contains("| Fact | Value | Source |"), "{md}");
        assert!(
            md.contains("| Cable speed | USB 3.2 Gen 2 (10 Gbps) | emarker claim |"),
            "{md}"
        );
        assert!(
            md.contains("| Cable max current | 5A | emarker claim |"),
            "{md}"
        );
        assert!(
            md.contains("| Cable max power | 240W | emarker claim |"),
            "{md}"
        );
        assert!(
            md.contains("| Cable VID | 0x05AC | emarker claim |"),
            "{md}"
        );
        assert!(
            md.contains("| cable (SOP') | 0 | ID Header | 0x180005AC |"),
            "{md}"
        );
        assert!(md.contains("| cable (SOP') | 1 | Cert Stat | 0x00000000 |"));
        assert!(md.contains("| cable (SOP') | 2 | Product | 0x00000000 |"));
        assert!(
            md.contains("| cable (SOP') | 3 | Cable VDO | 0x00022642 |"),
            "{md}"
        );
        assert_eq!(
            param(&r.issue_url, "title"),
            "[Cable report] VID 0x05AC, USB 3.2 Gen 2 (10 Gbps)"
        );
        assert_eq!(param(&r.issue_url, "report"), *md);
    }

    #[test]
    fn a_cable_without_an_emarker_has_no_vid_in_the_title() {
        // IN-03: the kernel saw a cable but no SOP' identity was read, so
        // `CableInfo::vendor_id` is a 0 placeholder, not a VID.
        let cable = TypeCCable {
            r#type: "passive".into(),
            plug_type: "type-c".into(),
            ..Default::default()
        };
        let info = CableInfo::from_typec_cable(&cable);
        assert_eq!(info.vendor_id, 0);
        let port = TypeCPort {
            port_name: "port0".into(),
            partner: Some(TypeCPartner::default()),
            cable: Some(cable),
            ..Default::default()
        };
        let dev = DeviceSummary::from_typec_port(&port, None, Some(info), None);
        let r = cable_report(&[dev]);
        assert_eq!(
            param(&r.issue_url, "title"),
            "[Cable report] cable without a readable e-marker"
        );
        assert!(!r.markdown.contains("Cable VID"), "{}", r.markdown);
    }

    #[test]
    fn trust_profiles_and_verdicts_appear() {
        use crate::power::{PdoType, PowerDataObject, PowerDeliveryPort};
        let mut s = emarked_port(1);
        // No vendor name for the VID: a `vid_unknown` note.
        let report = crate::trust::grade(
            s.typec_port.as_ref().unwrap(),
            s.cable.as_ref().unwrap(),
            None,
            None,
            |_| None,
        );
        assert!(!report.flags.is_empty());
        let sentence = report.state_sentence();
        let flags: Vec<String> = report
            .flags
            .iter()
            .map(|f| {
                format!(
                    "- {}: {}\n",
                    f.severity.wire_token(),
                    f.sentence(report.vendor_id)
                )
            })
            .collect();
        s.trust = Some(report);
        s.power_delivery = Some(PowerDeliveryPort {
            source_capabilities: vec![PowerDataObject {
                r#type: PdoType::FixedSupply,
                voltage_mv: 20_000,
                current_ma: 5_000,
                power_mw: 100_000,
                is_active: true,
                ..Default::default()
            }],
            max_source_power_mw: 100_000,
            ..Default::default()
        });
        let md = cable_report(&[s.clone()]).markdown;
        assert!(md.contains(&format!("Cable trust: {sentence}\n")), "{md}");
        for f in &flags {
            assert!(md.contains(f.as_str()), "{md}");
        }
        assert!(md.contains("- 20.0V at 5.00A = 100W (active)\n"), "{md}");
        assert!(
            md.contains("| Charger maximum | 100W | charger claim |"),
            "{md}"
        );
        for v in s.verdicts() {
            assert!(md.contains(&v.summary), "{md}");
        }
    }

    #[test]
    fn power_rows_keep_the_decimal() {
        use crate::power::{PowerDataObject, PowerDeliveryPort};
        use crate::summary::PowerRole;
        use crate::typec::TypeCPowerSupply;
        // A sink on USB PD that requests 5 V at 0.5 A from a 7.5 W charger.
        let mut s = emarked_port(0);
        let port = s.typec_port.as_mut().unwrap();
        port.power_op_mode = "usb_power_delivery".into();
        port.power_supply = Some(TypeCPowerSupply {
            online: true,
            voltage_now_uv: Some(5_000_000),
            current_now_ua: Some(500_000),
            ..Default::default()
        });
        s.power.power_role = PowerRole::Sink;
        s.power.power_in_mw = 2_500;
        s.power_delivery = Some(PowerDeliveryPort {
            source_capabilities: vec![PowerDataObject {
                voltage_mv: 5_000,
                current_ma: 1_500,
                power_mw: 7_500,
                index: 1,
                is_active: true,
                ..Default::default()
            }],
            max_source_power_mw: 7_500,
            active_source_pdo_index: Some(1),
            ..Default::default()
        });
        let md = cable_report(&[s]).markdown;
        assert!(
            md.contains("| Charger maximum | 7.5W | charger claim |"),
            "{md}"
        );
        assert!(
            md.contains("| Requested power | 2.5W | negotiated |"),
            "{md}"
        );
        assert!(md.contains("- 5.0V at 1.50A = 7.5W (active)\n"), "{md}");
    }

    #[test]
    fn the_profiles_heading_names_the_side_that_declares_them() {
        use crate::power::{PowerDataObject, PowerDeliveryPort};
        const CHARGER: &str = "\nCharger profiles:\n";
        const PARTNER: &str = "\nPartner's source profiles:\n";
        for (role, heading, other) in [
            ("[source] sink", PARTNER, CHARGER),
            ("source [sink]", CHARGER, PARTNER),
        ] {
            let mut s = emarked_port(0);
            s.typec_port.as_mut().unwrap().power_role = role.into();
            s.power_delivery = Some(PowerDeliveryPort {
                source_capabilities: vec![PowerDataObject {
                    voltage_mv: 5_000,
                    current_ma: 1_500,
                    power_mw: 7_500,
                    ..Default::default()
                }],
                max_source_power_mw: 7_500,
                ..Default::default()
            });
            let md = cable_report(&[s]).markdown;
            assert!(md.contains(heading), "{role}: {md}");
            assert!(!md.contains(other), "{role}: {md}");
        }
    }

    #[test]
    fn serials_and_container_ids_never_appear_and_strings_stay_fenced() {
        let usb = UsbDevice {
            serial: "SERIAL-LEAK-123".into(),
            product: "Evil\u{1b}[2J``` | forged |".into(),
            bos: Some(BosDescriptors {
                capabilities: vec![BosCapability::ContainerId { uuid: [0xAB; 16] }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let container = usb.bos.as_ref().unwrap().container_id_string().unwrap();
        let mut s = emarked_port(0);
        s.product = usb.product.clone();
        s.usb_device = Some(usb.clone());
        let usb_entry = DeviceSummary::from_usb_device(&usb);
        let r = cable_report(&[usb_entry, s]);
        for text in [&r.markdown, &param(&r.issue_url, "report"), &r.issue_url] {
            assert!(!text.contains("SERIAL-LEAK-123"), "{text}");
            assert!(!text.contains(&container), "{text}");
            assert!(!text.contains('\u{1b}'), "{text}");
        }
        // The product appears escaped, inside a four-backtick fence.
        let escaped = "Product: Evil\\u{1B}[2J``` | forged |";
        let at = r.markdown.find(escaped).expect(&r.markdown);
        let open = r.markdown[..at].rfind("````text\n").expect(&r.markdown);
        assert!(!r.markdown[open + 8..at].contains("\n````\n"));
        assert!(r.markdown[at..].contains("\n````\n"));
        // Never in a table row.
        for line in r.markdown.lines().filter(|l| l.starts_with('|')) {
            assert!(!line.contains("Evil"), "{line}");
        }
    }

    #[test]
    fn issue_url_has_no_labels_or_body_and_fits_the_cap() {
        let r = cable_report(&[emarked_port(0)]);
        assert!(!r.issue_url.contains("labels="));
        assert!(!r.issue_url.contains("body="));
        assert!(r.issue_url.contains("&report="));
        assert!(r.issue_url.len() <= MAX_URL_LEN);
    }

    #[test]
    fn oversized_report_is_cut_at_a_line_boundary() {
        let devices: Vec<DeviceSummary> = (0..60).map(emarked_port).collect();
        let r = cable_report(&devices);
        assert!(percent_encode(&r.markdown).len() > MAX_URL_LEN);
        assert!(r.issue_url.len() <= MAX_URL_LEN, "{}", r.issue_url.len());
        assert!(!r.issue_url.contains("labels="));
        let body = param(&r.issue_url, "report");
        assert!(body.ends_with(&format!("\n{TRUNCATED}")), "{body}");
        let kept = body.strip_suffix(TRUNCATED).unwrap();
        assert!(kept.ends_with('\n'));
        assert!(r.markdown.starts_with(kept), "cut inside a line");
        assert!(kept.contains("## USB-C port 0\n"));
        // Every fence the kept part opens it also closes.
        let fences = kept.lines().filter(|l| l.starts_with('`')).count();
        assert_eq!(fences % 2, 0, "{kept}");
        // The Markdown itself is never cut.
        assert!(r.markdown.contains("## USB-C port 59\n"));
        assert!(!r.markdown.contains(TRUNCATED));
    }
}
