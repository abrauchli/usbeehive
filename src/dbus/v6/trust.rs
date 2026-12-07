//! The Devices6 `trust` section (DBUS-V6-DESIGN-SPEC section 5, trust
//! rows): the existing cable flags as `trust.flags` (D-21).
//!
//! The section exists only when the cable's identity VDOs were read: no
//! VDOs means no flags are possible (LINK-04), so "not read" is never shown
//! as "clean". With VDOs read and nothing to flag, `flags` is an empty list.
//!
//! Grading (inferred, reversible): a zero VID is a `note`, never a
//! counterfeit claim (FIX-10); an unknown VID and reserved bits are trust
//! `warning`s; reserved speed and current encodings are decode `warning`s.
//! `trust.state` and the LINK-04 decode checks are Phase 5.

use super::{cable::cable_identity, dict_list, put, SectionMap};
use crate::pd::CableDecodeWarning;
use crate::summary::{BuildContext, DeviceSummary};

/// One trust flag: code (table 4.30), severity (4.31), kind (4.32).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Flag {
    code: &'static str,
    severity: &'static str,
    kind: &'static str,
}

const ZERO_VID: Flag = Flag {
    code: "zero_vid",
    severity: "note",
    kind: "trust",
};
const VID_UNKNOWN: Flag = Flag {
    code: "vid_unknown",
    severity: "warning",
    kind: "trust",
};
const RESERVED_BITS: Flag = Flag {
    code: "reserved_bits",
    severity: "warning",
    kind: "trust",
};

/// Build the `trust` section of `s`: Type-C port entries whose cable
/// identity VDOs were read.
pub(super) fn trust(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    cable_identity(s)?;
    let c = s.cable.as_ref()?;

    let mut flags: Vec<Flag> = Vec::new();
    if c.trust.zero_vid {
        flags.push(ZERO_VID);
    }
    if c.trust.vid_unknown {
        flags.push(VID_UNKNOWN);
    }
    if c.trust.reserved_bits_set {
        flags.push(RESERVED_BITS);
    }
    flags.extend(c.decode_warnings.iter().map(|&w| decode_flag(w)));

    let list = flags
        .into_iter()
        .map(|f| {
            let mut m = SectionMap::new();
            put(&mut m, "code", f.code);
            put(&mut m, "severity", f.severity);
            put(&mut m, "kind", f.kind);
            m
        })
        .collect();
    let mut map = SectionMap::new();
    map.insert("flags".to_string(), dict_list(list)?);
    Some(("trust", map))
}

/// Table 4.30 code of a decode warning, graded a decode `warning`.
pub(super) fn decode_flag(w: CableDecodeWarning) -> Flag {
    let code = match w {
        CableDecodeWarning::ReservedSpeed(_) => "reserved_speed",
        CableDecodeWarning::ReservedCurrent(_) => "reserved_current",
    };
    Flag {
        code,
        severity: "warning",
        kind: "decode",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cable::CableInfo;
    use crate::typec::{TypeCCable, TypeCIdentity, TypeCPort};
    use std::collections::HashMap;
    use zbus::zvariant::OwnedValue;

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

    /// `(code, severity, kind)` of every flag, in order.
    fn flags(s: &DeviceSummary) -> Vec<(String, String, String)> {
        let (name, map) = trust(s, &BuildContext::default()).unwrap();
        assert_eq!(name, "trust");
        let list: Vec<OwnedValue> = Vec::try_from(map["flags"].try_clone().unwrap()).unwrap();
        list.into_iter()
            .map(|v| {
                let d = HashMap::<String, OwnedValue>::try_from(v).unwrap();
                let s = |k: &str| String::try_from(d[k].try_clone().unwrap()).unwrap();
                (s("code"), s("severity"), s("kind"))
            })
            .collect()
    }

    fn flag(code: &str, severity: &str, kind: &str) -> (String, String, String) {
        (code.into(), severity.into(), kind.into())
    }

    #[test]
    fn zero_vid_is_a_note() {
        let s = port_with(Some(vec![PASSIVE_HDR, 0, 0, 1 | (1 << 5)]), "3.0");
        assert_eq!(flags(&s), vec![flag("zero_vid", "note", "trust")]);
    }

    #[test]
    fn unknown_vid_is_a_trust_warning() {
        let s = port_with(Some(vec![PASSIVE_HDR | 0xBEEF, 0, 0, 1 | (1 << 5)]), "3.0");
        assert_eq!(flags(&s), vec![flag("vid_unknown", "warning", "trust")]);
    }

    #[test]
    fn reserved_encodings_and_bits_are_warnings() {
        // Reserved speed 5, reserved current 3, PD 3.x passive bits 8..7.
        let vdo = 5 | (3 << 5) | (1 << 7) | (1 << 8);
        let s = port_with(Some(vec![PASSIVE_HDR | APPLE_VID, 0, 0, vdo]), "3.0");
        assert_eq!(
            flags(&s),
            vec![
                flag("reserved_bits", "warning", "trust"),
                flag("reserved_speed", "warning", "decode"),
                flag("reserved_current", "warning", "decode"),
            ]
        );
    }

    #[test]
    fn clean_vdos_give_an_empty_list_and_no_vdos_no_section() {
        let clean = port_with(
            Some(vec![PASSIVE_HDR | APPLE_VID, 0, 0, 2 | (2 << 5)]),
            "3.1",
        );
        assert!(flags(&clean).is_empty());

        let unread = port_with(None, "3.1");
        assert!(trust(&unread, &BuildContext::default()).is_none());
        let empty = port_with(Some(vec![]), "3.1");
        assert!(trust(&empty, &BuildContext::default()).is_none());
        let no_cable = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        assert!(trust(&no_cable, &BuildContext::default()).is_none());
    }

    #[test]
    fn decode_flags_follow_tables_4_30_to_4_32() {
        let f = decode_flag(CableDecodeWarning::ReservedSpeed(7));
        assert_eq!(
            (f.code, f.severity, f.kind),
            ("reserved_speed", "warning", "decode")
        );
        let f = decode_flag(CableDecodeWarning::ReservedCurrent(3));
        assert_eq!(f.code, "reserved_current");
        assert_eq!((ZERO_VID.code, ZERO_VID.severity), ("zero_vid", "note"));
    }
}
