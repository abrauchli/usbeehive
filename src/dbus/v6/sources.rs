//! The Devices6 `sources` section (DBUS-V6-DESIGN-SPEC sections 2.2 and
//! 4.21): where each labeled fact of the entry came from, as `section.key`
//! to a table 4.21 token.
//!
//! Built from [`crate::sources::sources_for`], the same map the CLI JSON
//! `sources` object and the CLI text tags use, so the three cannot drift.
//! An entry without a labeled fact carries no `sources` section.

use super::{put, SectionMap};
use crate::summary::{BuildContext, DeviceSummary};

/// Build the `sources` section of `s`; `None` when no fact is labeled.
pub(super) fn sources(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let labels = crate::sources::sources_for(s);
    if labels.is_empty() {
        return None;
    }
    let mut map = SectionMap::new();
    for (key, src) in labels {
        put(&mut map, key, src.wire_token());
    }
    Some(("sources", map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cable::CableInfo;
    use crate::typec::TypeCPort;
    use zbus::zvariant::Value;

    #[test]
    fn a_bare_port_has_no_sources_section() {
        let s = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        assert!(sources(&s, &BuildContext::default()).is_none());
    }

    #[test]
    fn a_cable_rating_publishes_its_token() {
        let mut s = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        s.cable = Some(CableInfo {
            max_watts: 100,
            ..CableInfo::default()
        });
        let (name, map) = sources(&s, &BuildContext::default()).unwrap();
        assert_eq!(name, "sources");
        let v: Value<'static> = map["cable.max_power_mw"].try_clone().unwrap().into();
        assert_eq!(v, Value::from("emarker_claim"));
    }
}
