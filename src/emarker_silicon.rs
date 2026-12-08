//! E-marker silicon makers (LINK-06): vendor IDs that belong to the
//! companies that make e-marker chips, not to cable brands.
//!
//! Ported from upstream WhatCable
//! `Sources/WhatCableCore/Database/EmarkerSilicon.swift` (Darryl Morley,
//! MIT). An e-marker that was never reprogrammed answers Discover Identity
//! with its chip maker's default VID, so naming that VID as the cable brand
//! would be wrong. A hit reads "e-marker chip by X" instead. It is a
//! presentation hint only: a factory-default VID is ordinary on genuine
//! cables, so it is never a trust signal and never changes a verdict.

/// Short name of the e-marker chip maker whose own vendor ID is `vid`, or
/// `None` for any other VID. Short because it reads inside a sentence.
pub fn chip_vendor(vid: u16) -> Option<&'static str> {
    match vid {
        // Chengdu Convenientpower Semiconductor.
        0x315C => Some("CPS"),
        // VIA Labs.
        0x2109 => Some("VIA"),
        0x2E87 => Some("Injoinic"),
        0x2E99 => Some("Hynetek"),
        0x04B4 => Some("Cypress"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_silicon_vendor_ids_resolve_to_their_short_name() {
        assert_eq!(chip_vendor(0x315C), Some("CPS"));
        assert_eq!(chip_vendor(0x2109), Some("VIA"));
        assert_eq!(chip_vendor(0x2E87), Some("Injoinic"));
        assert_eq!(chip_vendor(0x2E99), Some("Hynetek"));
        assert_eq!(chip_vendor(0x04B4), Some("Cypress"));
    }

    #[test]
    fn a_cable_brand_vendor_id_resolves_to_none() {
        assert_eq!(chip_vendor(0x05AC), None); // Apple
        assert_eq!(chip_vendor(0x2B1D), None); // an e-marker VID from a cable maker
        assert_eq!(chip_vendor(0), None);
    }
}
