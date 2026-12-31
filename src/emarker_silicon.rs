//! Vendor IDs of e-marker chip makers (ported from WhatCable `EmarkerSilicon.swift`, Darryl Morley,
//! MIT).
//! An unreprogrammed e-marker answers with its chip maker's VID: a presentation hint, never a trust
//! signal.

/// Short chip maker name (it reads inside a sentence) for its own vendor ID.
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
