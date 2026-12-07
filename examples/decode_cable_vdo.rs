//! Decode a hex ID Header and Cable VDO from the command line and print the
//! parsed view. When the ID Header names a VCONN-Powered Device, the second
//! VDO is decoded as a VPD VDO instead.
//!
//! Run with:
//!
//! ```sh
//! cargo run --example decode_cable_vdo -- 0x18000000 0x00082052 3.0
//! ```
//!
//! The optional third argument is the cable's PD revision (as in
//! `usb_power_delivery_revision`); without it the decoder picks the layout
//! from the VDO itself.

use std::process::ExitCode;

use usbeehive::pd::{
    cable_current_label, cable_decode_warning_label, cable_speed_label, decode_cable_vdo,
    decode_id_header, decode_vpd_vdo, product_type_label, CableKind, PdRevision, ProductType,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: decode_cable_vdo <hex-id-header> [hex-cable-vdo] [pd-revision]");
        return ExitCode::from(2);
    }

    let id_hex = parse_hex(&args[0]);
    let id_hdr = decode_id_header(id_hex);
    println!("ID Header VDO: 0x{id_hex:08x}");
    println!("  vendor_id    = 0x{:04x}", id_hdr.vendor_id);
    if let Some(p) = id_hdr.ufp_product_type {
        println!(
            "  ufp_product  = {} ({})",
            product_type_label(p),
            p_label(p)
        );
    }
    if let Some(p) = id_hdr.dfp_product_type {
        println!(
            "  dfp_product  = {} ({})",
            product_type_label(p),
            p_label(p)
        );
    }
    println!("  comm host    = {}", id_hdr.usb_comm_capable_as_host);
    println!("  comm device  = {}", id_hdr.usb_comm_capable_as_device);
    println!("  modal_op     = {}", id_hdr.modal_operation);

    if let Some(cable_arg) = args.get(1) {
        let cable_hex = parse_hex(cable_arg);
        if id_hdr.ufp_product_type == Some(ProductType::Vpd) {
            // A VCONN-Powered Device answers on SOP' with a VPD VDO, not a
            // Cable VDO.
            let vpd = decode_vpd_vdo(cable_hex);
            println!();
            println!("VPD VDO: 0x{cable_hex:08x}");
            println!("  hw / fw      = {} / {}", vpd.hw_version, vpd.fw_version);
            println!("  vdo version  = {}", vpd.vdo_version);
            println!("  max VBUS     = {}V", vpd.max_vbus_volts);
            println!(
                "  CT current   = {}",
                cable_current_label(vpd.charge_through_current)
            );
            println!("  VBUS imp.    = {} mOhm", vpd.vbus_impedance_mohm);
            println!("  GND imp.     = {} mOhm", vpd.ground_impedance_mohm);
            println!("  charge thru  = {}", vpd.charge_through);
            return ExitCode::SUCCESS;
        }
        let kind = if id_hdr.ufp_product_type == Some(ProductType::ActiveCable) {
            CableKind::Active
        } else {
            CableKind::Passive
        };
        let rev = args.get(2).and_then(|s| PdRevision::parse(s));
        let cable = decode_cable_vdo(cable_hex, kind, rev);
        println!();
        println!("Cable VDO: 0x{cable_hex:08x}");
        println!("  kind         = {kind:?}");
        match rev {
            Some(r) => println!("  PD revision  = {}.{}", r.major, r.minor),
            None => println!("  PD revision  = unknown"),
        }
        println!("  layout       = {:?}", cable.layout);
        println!("  speed        = {}", cable_speed_label(cable.speed));
        println!(
            "  current      = {}",
            cable_current_label(cable.current_rating)
        );
        match cable.max_vbus_volts {
            Some(v) if cable.max_vbus_deprecated => {
                println!("  max VBUS     = {v}V (deprecated encoding)")
            }
            Some(v) => println!("  max VBUS     = {v}V"),
            None => println!("  max VBUS     = unknown"),
        }
        println!("  EPR capable  = {}", cable.epr_capable);
        println!("  max watts    = {}W", cable.max_watts);
        println!("  vbus thru    = {}", cable.vbus_through_cable);
        for w in cable.warnings() {
            println!("  warning      = {}", cable_decode_warning_label(w));
        }
    }

    ExitCode::SUCCESS
}

fn parse_hex(s: &str) -> u32 {
    let s = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    u32::from_str_radix(s, 16).unwrap_or_else(|_| {
        eprintln!("not a hex u32: {s}");
        std::process::exit(2);
    })
}

fn p_label(p: ProductType) -> &'static str {
    use usbeehive::pd::ProductType::*;
    match p {
        Hub => "hub",
        Peripheral => "peripheral",
        PassiveCable => "passive cable",
        ActiveCable => "active cable",
        Ama => "AMA",
        Vpd => "VPD",
        Host => "host",
        PowerBrick => "power brick",
        Other => "other",
        Undefined => "undefined",
        _ => "unknown",
    }
}
