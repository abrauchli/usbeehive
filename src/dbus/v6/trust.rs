//! The Devices6 `trust` section (DBUS-V6-DESIGN-SPEC section 5, trust
//! rows): `trust.state` and the graded `trust.flags` of the cable on a
//! Type-C port, both from the one grader in [`crate::trust`] (D-15).
//!
//! The section exists whenever a cable is attached. With no identity VDOs
//! read the state is `not_read` and `flags` is absent: no flag is possible
//! then (LINK-04), so "not read" is never shown as "clean". With VDOs read
//! and nothing to flag, `flags` is an empty list. Every token comes from the
//! explicit matches in [`crate::trust`] (`wire_token`, tables 4.29-4.32),
//! which the CLI JSON uses too.

use super::{dict_list, put, SectionMap};
use crate::summary::{BuildContext, DeviceSummary};
use crate::trust::{TrustReport, TrustState};

/// Build the `trust` section of `s`: Type-C port entries with a cable.
pub(super) fn trust(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let r: &TrustReport = s.trust.as_ref()?;
    let mut map = SectionMap::new();
    put(&mut map, "state", r.state.wire_token());
    if r.state != TrustState::NotRead {
        let list = r
            .flags
            .iter()
            .map(|f| {
                let mut m = SectionMap::new();
                put(&mut m, "code", f.code.wire_token());
                put(&mut m, "severity", f.severity.wire_token());
                put(&mut m, "kind", f.kind.wire_token());
                m
            })
            .collect();
        map.insert("flags".to_string(), dict_list(list)?);
    }
    Some(("trust", map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cable::CableInfo;
    use crate::trust::{FlagCode, FlagKind, FlagSeverity};
    use crate::typec::{TypeCCable, TypeCIdentity, TypeCPort};
    use std::collections::HashMap;
    use zbus::OwnedVariant;

    const PASSIVE_HDR: u32 = 3 << 27;
    const APPLE_VID: u32 = 0x05AC;

    fn port_with(vdos: Option<Vec<u32>>, rev: &str) -> DeviceSummary {
        let cable = TypeCCable {
            r#type: "passive".into(),
            identity: vdos.map(|vdos| TypeCIdentity {
                vendor_id: vdos.first().map(|h| (h & 0xFFFF) as u16).unwrap_or(0),
                product_id: 0,
                vdos,
            }),
            pd_revision: rev.into(),
            ..Default::default()
        };
        let info = CableInfo::from_typec_cable(&cable);
        let port = TypeCPort {
            port_name: "port0".into(),
            cable: Some(cable),
            ..Default::default()
        };
        DeviceSummary::from_typec_port(&port, None, Some(info), None)
    }

    fn state(s: &DeviceSummary) -> String {
        let (name, map) = trust(s, &BuildContext::default()).unwrap();
        assert_eq!(name, "trust");
        String::try_from(map["state"].try_clone().unwrap()).unwrap()
    }

    /// `(code, severity, kind)` of every flag, in order.
    fn flags(s: &DeviceSummary) -> Vec<(String, String, String)> {
        let (_, map) = trust(s, &BuildContext::default()).unwrap();
        let list: Vec<OwnedVariant> = Vec::try_from(map["flags"].try_clone().unwrap()).unwrap();
        list.into_iter()
            .map(|v| {
                let d = HashMap::<String, OwnedVariant>::try_from(v).unwrap();
                let s = |k: &str| String::try_from(d[k].try_clone().unwrap()).unwrap();
                (s("code"), s("severity"), s("kind"))
            })
            .collect()
    }

    fn flag(code: &str, severity: &str, kind: &str) -> (String, String, String) {
        (code.into(), severity.into(), kind.into())
    }

    #[test]
    fn zero_vid_with_a_clean_vdo_is_a_note() {
        let s = port_with(
            Some(vec![PASSIVE_HDR, 0, 0, 1 | (1 << 5) | (1 << 13)]),
            "3.0",
        );
        assert_eq!(flags(&s), vec![flag("zero_vid", "note", "trust")]);
        assert_eq!(state(&s), "noted");
    }

    #[test]
    fn unknown_vid_is_a_trust_warning() {
        let s = port_with(
            Some(vec![PASSIVE_HDR | 0xBEEF, 0, 0, 1 | (1 << 5) | (1 << 13)]),
            "3.0",
        );
        assert_eq!(flags(&s), vec![flag("vid_unknown", "warning", "trust")]);
        assert_eq!(state(&s), "warned");
    }

    #[test]
    fn reserved_encodings_and_bits_are_warnings() {
        // Reserved speed 5, reserved current 3, PD 3.x passive bits 8..7,
        // reserved latency 0.
        let vdo = 5 | (3 << 5) | (1 << 7) | (1 << 8);
        let s = port_with(Some(vec![PASSIVE_HDR | APPLE_VID, 0, 0, vdo]), "3.0");
        assert_eq!(
            flags(&s),
            vec![
                flag("reserved_bits", "warning", "trust"),
                flag("reserved_speed", "warning", "decode"),
                flag("reserved_current", "warning", "decode"),
                flag("reserved_latency", "warning", "decode"),
            ]
        );
    }

    #[test]
    fn clean_is_an_empty_list_not_read_has_no_flags_and_no_cable_no_section() {
        let clean = port_with(
            Some(vec![
                PASSIVE_HDR | APPLE_VID,
                0,
                0,
                2 | (2 << 5) | (1 << 13),
            ]),
            "3.1",
        );
        assert!(flags(&clean).is_empty());
        assert_eq!(state(&clean), "clean");

        for unread in [port_with(None, "3.1"), port_with(Some(vec![]), "3.1")] {
            assert_eq!(state(&unread), "not_read");
            let (_, map) = trust(&unread, &BuildContext::default()).unwrap();
            assert!(!map.contains_key("flags"), "no flags are possible");
        }
        let no_cable = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        assert!(trust(&no_cable, &BuildContext::default()).is_none());
    }

    #[test]
    fn tokens_follow_tables_4_29_to_4_32() {
        for (state, token) in [
            (TrustState::Proven, "proven"),
            (TrustState::Clean, "clean"),
            (TrustState::Noted, "noted"),
            (TrustState::Warned, "warned"),
            (TrustState::NotRead, "not_read"),
        ] {
            assert_eq!(state.wire_token(), token);
        }
        for (code, token) in [
            (FlagCode::ZeroVid, "zero_vid"),
            (FlagCode::VidUnknown, "vid_unknown"),
            (FlagCode::ReservedBits, "reserved_bits"),
            (FlagCode::InvalidVdoVersion, "invalid_vdo_version"),
            (FlagCode::InvalidTermination, "invalid_termination"),
            (FlagCode::EprWith20vMax, "epr_with_20v_max"),
            (FlagCode::ReservedLatency, "reserved_latency"),
            (FlagCode::ReservedSpeed, "reserved_speed"),
            (FlagCode::ReservedCurrent, "reserved_current"),
        ] {
            assert_eq!(code.wire_token(), token);
        }
        assert_eq!(FlagSeverity::Note.wire_token(), "note");
        assert_eq!(FlagSeverity::Warning.wire_token(), "warning");
        assert_eq!(FlagKind::Trust.wire_token(), "trust");
        assert_eq!(FlagKind::Decode.wire_token(), "decode");
    }
}
