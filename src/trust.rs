//! Graded cable trust (LINK-04, LINK-05): one grader for the CLI, the CLI
//! JSON and Devices6 (D-15).
//!
//! [`grade`] turns a cable's e-marker facts into a [`TrustReport`]: a
//! [`TrustState`] plus every [`TrustFlag`] with its severity (`note` or
//! `warning`) and kind (`trust`: who made the cable; `decode`: the VDO
//! contradicts the spec). Every flag states what the e-marker claims; none
//! is a counterfeit verdict, and vendors are "known", never "registered".
//! There is no red tier (LINK-05): flags never lift the state above
//! [`TrustState::Warned`].
//!
//! The grading rules are ported from upstream WhatCable
//! `Sources/WhatCableCore/Cable/CableTrustReport.swift` (Darryl Morley, MIT):
//! no identity VDOs or a non-cable identity raise no flags; a zero vendor ID
//! is a note when the Cable VDO decodes clean or a known, non-power-brick
//! partner vouches for the cable, else a warning; `0xFFFF` (opted out of
//! USB-IF registration) raises nothing; any other VID no vendor table knows
//! is a warning.
//!
//! [`TrustState::Proven`] needs evidence (LINK-05, D-15): the port's data
//! link ran at the cable's rated speed with nothing else holding it back,
//! or the PD contract reached the cable's rated power. Both are the
//! controller's negotiated figures, never a measurement, so the text says
//! "negotiated" or "contract". The power proof reads the selected source
//! PDO (what the source agreed to offer), not the sink's requested current,
//! so it does not follow the load. A link that contradicts the e-marker, or
//! an EPR claim with a 20 V maximum, never proves a cable. Precedence
//! (inferred, research A5): EPR contradiction, then proven, warned, noted,
//! clean. The weaker contract proof never lifts a warned cable.
//!
//! Proven does not hide warnings (WR-05). A cable the link proved keeps
//! `proven` over `warned` (D-15: the rate really ran), but its flags stay in
//! `trust.flags`, the `cable_trust` verdict always carries `notes_count` and
//! `warnings_count`, and with a warning-severity flag the verdict reads
//! `notice` with culprit `cable` (still below `warning`, D-02) and the CLI
//! line is yellow, not green.
//!
//! The `cable_trust` verdict (spec 7.2) is derived from the stored report by
//! this module's producer in the verdict `PRODUCERS` table; it lives on the
//! Type-C port entry ([`crate::DeviceSummary::verdicts`]).

use crate::cable::CableInfo;
use crate::datalink::{rate_label, same_tier, DataLinkCode, DataLinkVerdict};
use crate::pd::{decode_id_header, CableDecodeWarning, ProductType};
use crate::power::{watts_label, PowerDeliveryPort};
use crate::summary::{Category, DeviceSummary};
use crate::typec::TypeCPort;
use crate::vendor;
use crate::verdict::{envelope, Culprit, FactValue, Family, Severity, Verdict, VerdictRef};

/// Overall trust grade of one cable (spec table 4.29).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustState {
    /// The link or the PD contract showed the cable meeting its rating.
    Proven,
    /// Identity VDOs read, nothing flagged, not proven.
    Clean,
    /// Only note-severity flags.
    Noted,
    /// At least one warning-severity flag.
    Warned,
    /// A cable is present but no identity VDOs were read: no flag is
    /// possible, so this is never shown as clean.
    NotRead,
}

impl TrustState {
    /// The spec table 4.29 token.
    pub fn wire_token(self) -> &'static str {
        match self {
            TrustState::Proven => "proven",
            TrustState::Clean => "clean",
            TrustState::Noted => "noted",
            TrustState::Warned => "warned",
            TrustState::NotRead => "not_read",
        }
    }
}

/// What a flag is about (spec table 4.30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FlagCode {
    /// The e-marker's vendor ID is zero.
    ZeroVid,
    /// The vendor ID is in no vendor table.
    VidUnknown,
    /// Reserved Cable VDO bits are set for this cable type and revision.
    ReservedBits,
    /// The Cable VDO version field is invalid for the cable type.
    InvalidVdoVersion,
    /// The termination field is invalid for the cable type.
    InvalidTermination,
    /// EPR capable claimed with a 20 V maximum VBUS.
    EprWith20vMax,
    /// The latency field uses a reserved encoding.
    ReservedLatency,
    /// The speed field uses a reserved encoding.
    ReservedSpeed,
    /// The current field uses a reserved encoding.
    ReservedCurrent,
}

impl FlagCode {
    /// The spec table 4.30 token.
    pub fn wire_token(self) -> &'static str {
        match self {
            FlagCode::ZeroVid => "zero_vid",
            FlagCode::VidUnknown => "vid_unknown",
            FlagCode::ReservedBits => "reserved_bits",
            FlagCode::InvalidVdoVersion => "invalid_vdo_version",
            FlagCode::InvalidTermination => "invalid_termination",
            FlagCode::EprWith20vMax => "epr_with_20v_max",
            FlagCode::ReservedLatency => "reserved_latency",
            FlagCode::ReservedSpeed => "reserved_speed",
            FlagCode::ReservedCurrent => "reserved_current",
        }
    }
}

/// How strongly a flag reads (spec table 4.31).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagSeverity {
    /// Worth showing, not a problem on its own.
    Note,
    /// Worth a warning badge.
    Warning,
}

impl FlagSeverity {
    /// The spec table 4.31 token.
    pub fn wire_token(self) -> &'static str {
        match self {
            FlagSeverity::Note => "note",
            FlagSeverity::Warning => "warning",
        }
    }
}

/// Whether a flag is about the maker or about the VDO (spec table 4.32).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagKind {
    /// A signal about who made the cable.
    Trust,
    /// The VDO contradicts the spec.
    Decode,
}

impl FlagKind {
    /// The spec table 4.32 token.
    pub fn wire_token(self) -> &'static str {
        match self {
            FlagKind::Trust => "trust",
            FlagKind::Decode => "decode",
        }
    }
}

/// One graded flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrustFlag {
    /// What the flag is about.
    pub code: FlagCode,
    /// Note or warning.
    pub severity: FlagSeverity,
    /// Trust or decode.
    pub kind: FlagKind,
    /// The decode warning behind a decode flag (its raw value), `None` for
    /// a trust flag.
    pub warning: Option<CableDecodeWarning>,
}

impl TrustFlag {
    fn trust(code: FlagCode, severity: FlagSeverity) -> Self {
        TrustFlag {
            code,
            severity,
            kind: FlagKind::Trust,
            warning: None,
        }
    }

    fn decode(w: CableDecodeWarning) -> Self {
        let code = match w {
            CableDecodeWarning::ReservedSpeed(_) => FlagCode::ReservedSpeed,
            CableDecodeWarning::ReservedCurrent(_) => FlagCode::ReservedCurrent,
            CableDecodeWarning::InvalidVdoVersion(_) => FlagCode::InvalidVdoVersion,
            CableDecodeWarning::InvalidTermination(_) => FlagCode::InvalidTermination,
            CableDecodeWarning::EprWith20vMax => FlagCode::EprWith20vMax,
            CableDecodeWarning::ReservedLatency(_) => FlagCode::ReservedLatency,
        };
        TrustFlag {
            code,
            severity: FlagSeverity::Warning,
            kind: FlagKind::Decode,
            warning: Some(w),
        }
    }

    /// One line of English stating what the e-marker claims. `vid` is the
    /// cable's vendor ID (for [`FlagCode::VidUnknown`]).
    pub fn sentence(&self, vid: u16) -> String {
        if let Some(w) = self.warning {
            return match w {
                CableDecodeWarning::ReservedSpeed(n) => {
                    format!("the e-marker uses a reserved speed value {n}")
                }
                CableDecodeWarning::ReservedCurrent(n) => {
                    format!("the e-marker uses a reserved current value {n}")
                }
                CableDecodeWarning::ReservedLatency(n) => {
                    format!("the e-marker uses a reserved latency value {n}")
                }
                CableDecodeWarning::InvalidVdoVersion(n) => {
                    format!("the e-marker's VDO version {n} is invalid for this cable type")
                }
                CableDecodeWarning::InvalidTermination(n) => {
                    format!("the e-marker's termination value {n} is invalid for this cable type")
                }
                CableDecodeWarning::EprWith20vMax => {
                    "the e-marker claims EPR but a 20 V maximum VBUS".into()
                }
            };
        }
        match self.code {
            FlagCode::ZeroVid => "vendor ID is zero; the e-marker may be unprogrammed".into(),
            FlagCode::VidUnknown => format!("vendor ID 0x{vid:04X} is not a known vendor"),
            FlagCode::ReservedBits => "the e-marker sets reserved Cable VDO bits".into(),
            other => format!("the e-marker field {} is out of spec", other.wire_token()),
        }
    }
}

/// The graded trust of one cable: the state, every flag, and the figures
/// the state was decided on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustReport {
    /// The overall grade.
    pub state: TrustState,
    /// Every flag, whatever the state (an empty list means "read, nothing
    /// to flag").
    pub flags: Vec<TrustFlag>,
    /// The link rate that proved the cable, in Mbps.
    pub proven_speed_mbps: Option<u32>,
    /// The negotiated PD power that proved the cable, in mW.
    pub proven_power_mw: Option<u32>,
    /// The cable's data ceiling the proof was measured against, in Mbps.
    pub cable_max_mbps: Option<u32>,
    /// The cable's maximum VBUS, in mV.
    pub cable_max_vbus_mv: Option<u32>,
    /// The cable's e-marker vendor ID (`0` when not read).
    pub vendor_id: u16,
}

impl TrustReport {
    /// Number of note-severity flags.
    pub fn notes(&self) -> usize {
        self.flags
            .iter()
            .filter(|f| f.severity == FlagSeverity::Note)
            .count()
    }

    /// Number of warning-severity flags.
    pub fn warnings(&self) -> usize {
        self.flags
            .iter()
            .filter(|f| f.severity == FlagSeverity::Warning)
            .count()
    }

    /// `true` when the cable claims EPR with a 20 V maximum (flag
    /// [`FlagCode::EprWith20vMax`]): the one warning-level `cable_trust`
    /// code (D-02).
    pub fn epr_contradiction(&self) -> bool {
        self.flags.iter().any(|f| f.code == FlagCode::EprWith20vMax)
    }

    /// The `cable_trust` verdict code (spec 7.2): the state token, or
    /// `epr_contradiction`, which takes precedence.
    pub fn code(&self) -> &'static str {
        if self.epr_contradiction() {
            "epr_contradiction"
        } else {
            self.state.wire_token()
        }
    }

    /// The state in a few words, for "Cable trust: …".
    pub fn state_sentence(&self) -> String {
        if self.epr_contradiction() {
            return "the EPR claim contradicts the 20 V maximum".into();
        }
        match self.state {
            TrustState::Proven => match (self.proven_speed_mbps, self.proven_power_mw) {
                (Some(mbps), _) => format!(
                    "proven, negotiated {} over this cable meets its rating",
                    rate_label(mbps)
                ),
                (None, Some(mw)) => format!(
                    "proven, the negotiated {} PD contract meets this cable's rating (a contract, not a test)",
                    watts_label(mw)
                ),
                (None, None) => "proven".into(),
            },
            TrustState::Clean => "clean, no flags".into(),
            TrustState::Noted => "noted".into(),
            TrustState::Warned => "warned".into(),
            TrustState::NotRead => "e-marker not read, no flags possible".into(),
        }
    }
}

/// The built-in vendor table as a name lookup: `None` for a VID the table
/// does not know.
pub fn builtin_vendor_name(vid: u16) -> Option<String> {
    let name = vendor::lookup(vid);
    (!vendor::is_hex_fallback(&name)).then_some(name)
}

/// Grade the cable on `port` (decoded as `cable`).
///
/// `data_link` is the port's data-link outcome, `pd` the port's PD
/// capabilities (the contract proof reads the selected source PDO from it)
/// and `vendor_name` the vendor lookup (`None` for an unknown VID). The
/// cable's identity VDOs come from `port.cable`; none read gives
/// [`TrustState::NotRead`] and no flags.
pub fn grade(
    port: &TypeCPort,
    cable: &CableInfo,
    data_link: Option<&DataLinkVerdict>,
    pd: Option<&PowerDeliveryPort>,
    vendor_name: impl Fn(u16) -> Option<String>,
) -> TrustReport {
    let mut report = TrustReport {
        state: TrustState::NotRead,
        flags: Vec::new(),
        proven_speed_mbps: None,
        proven_power_mw: None,
        cable_max_mbps: None,
        cable_max_vbus_mv: cable.max_vbus_volts.map(|v| v.saturating_mul(1000)),
        vendor_id: cable.vendor_id,
    };
    let Some((id, &id_header)) = port
        .cable
        .as_ref()
        .and_then(|c| c.identity.as_ref())
        .and_then(|id| id.vdos.first().map(|h| (id, h)))
    else {
        return report;
    };
    report.flags = flags(port, cable, id.vendor_id, id_header, &vendor_name);
    report.state = if report.warnings() > 0 {
        TrustState::Warned
    } else if report.notes() > 0 {
        TrustState::Noted
    } else {
        TrustState::Clean
    };
    // A VPD or other non-cable identity has no cable rating to meet.
    if report.epr_contradiction() || cable.vpd.is_some() {
        return report;
    }
    if let Some((active, rated)) = data_link.and_then(proven_speed) {
        report.proven_speed_mbps = Some(active);
        report.cable_max_mbps = Some(rated);
    }
    // The contract is weaker evidence than a link that carried the rate: it
    // never lifts a warned cable, and only proves one the link did not.
    if report.proven_speed_mbps.is_none() && report.warnings() == 0 {
        report.proven_power_mw = proven_power_mw(port, pd, cable);
    }
    if report.proven_speed_mbps.is_some() || report.proven_power_mw.is_some() {
        // A power proof still names the cable's data ceiling when known.
        report.cable_max_mbps = report
            .cable_max_mbps
            .or_else(|| data_link.and_then(|v| v.ceilings.cable));
        report.state = TrustState::Proven;
    }
    report
}

/// `(active, cable)` Mbps when the data link shows the cable at its rated
/// speed: nothing else limits the link (`Fine`), the cable is the floor
/// (`CableLimit`) or the device is (`DeviceLimit`, a tie with the cable
/// names the device), and the active rate is in the cable ceiling's tier or
/// above it. `CableContradictsActive` and every other code prove nothing.
///
/// `cable` is the e-marker's own figure, never floored to the link. The
/// only way a link runs above it without a contradiction is a live
/// Thunderbolt link over a cable the e-marker does not bind
/// ([`crate::datalink::LinkPath::cable_may_exceed_emarker`]); there the link
/// really carried the rate, so the proof stands with the e-marker figure
/// reported next to it.
fn proven_speed(v: &DataLinkVerdict) -> Option<(u32, u32)> {
    if !matches!(
        v.code,
        DataLinkCode::Fine | DataLinkCode::CableLimit | DataLinkCode::DeviceLimit
    ) {
        return None;
    }
    let active = v.ceilings.active;
    let rated = v.ceilings.cable?;
    (active > 0 && (same_tier(active, rated) || active >= rated)).then_some((active, rated))
}

/// The PD contract's power in mW when it meets the cable's rated power
/// (`max_watts`, which must be known): the maximum power of the source PDO
/// the port's online UCSI supply sits on (`voltage_now` picks the PDO,
/// [`PowerDeliveryPort::contract_power_mw`]). It is what the source agreed
/// to offer, not the sink's requested current (`current_now`), so the grade
/// does not follow the load or the battery state. A contract is no test of
/// the cable: the source caps it to the cable's own e-marker. `None`
/// without a PD port whose PDOs match the live voltage.
fn proven_power_mw(
    port: &TypeCPort,
    pd: Option<&PowerDeliveryPort>,
    cable: &CableInfo,
) -> Option<u32> {
    let psy = port.power_supply.as_ref().filter(|p| p.online)?;
    let live_mv = u32::try_from(psy.voltage_now_uv? / 1000)
        .ok()
        .filter(|&v| v > 0)?;
    let contract = pd?.contract_power_mw(live_mv)?;
    let rated_mw = u64::from(cable.max_watts) * 1000;
    (rated_mw > 0 && u64::from(contract) >= rated_mw).then_some(contract)
}

/// Every flag of a cable whose identity was read: `vid` and `id_header`
/// come from its SOP' identity.
fn flags(
    port: &TypeCPort,
    cable: &CableInfo,
    vid: u16,
    id_header: u32,
    vendor_name: &impl Fn(u16) -> Option<String>,
) -> Vec<TrustFlag> {
    // A VCONN-powered device or any other non-cable identity: its VDOs are
    // not cable e-marker data, so there is nothing to judge.
    let is_cable = matches!(
        decode_id_header(id_header).ufp_product_type,
        Some(ProductType::PassiveCable | ProductType::ActiveCable)
    );
    if !is_cable {
        return Vec::new();
    }
    let mut out = Vec::new();
    if vid == 0 {
        // A blank VID next to a well-formed Cable VDO is overwhelmingly a
        // genuine cable that never had a VID burned in; so is one whose
        // partner (not a power brick, whose maker says nothing about the
        // cable) is a known vendor.
        let vdo_clean = cable.speed.is_some()
            && cable.decode_warnings.is_empty()
            && cable.conformance_warnings.is_empty();
        let severity = if vdo_clean || partner_vouches(port, vendor_name) {
            FlagSeverity::Note
        } else {
            FlagSeverity::Warning
        };
        out.push(TrustFlag::trust(FlagCode::ZeroVid, severity));
    } else if vid != 0xFFFF
        && vendor_name(vid).is_none()
        && crate::emarker_silicon::chip_vendor(vid).is_none()
    {
        // 0xFFFF is the spec's "opted out of USB-IF registration": no flag.
        // An e-marker chip maker's VID counts as known (research A6), but
        // the silicon hit is no trust signal of its own.
        out.push(TrustFlag::trust(
            FlagCode::VidUnknown,
            FlagSeverity::Warning,
        ));
    }
    if cable.trust.reserved_bits_set {
        out.push(TrustFlag::trust(
            FlagCode::ReservedBits,
            FlagSeverity::Warning,
        ));
    }
    out.extend(
        cable
            .decode_warnings
            .iter()
            .chain(&cable.conformance_warnings)
            .map(|&w| TrustFlag::decode(w)),
    );
    out
}

/// `true` when the port's partner identity is a known, non-zero vendor and
/// its DFP product type is not a power brick.
fn partner_vouches(port: &TypeCPort, vendor_name: &impl Fn(u16) -> Option<String>) -> bool {
    let Some(&hdr) = port
        .partner
        .as_ref()
        .and_then(|p| p.identity.as_ref())
        .and_then(|id| id.vdos.first())
    else {
        return false;
    };
    let h = decode_id_header(hdr);
    h.vendor_id != 0
        && vendor_name(h.vendor_id).is_some()
        && h.dfp_product_type != Some(ProductType::PowerBrick)
}

impl Verdict for TrustReport {
    fn family(&self) -> Family {
        Family::CableTrust
    }

    fn code(&self) -> Option<&'static str> {
        Some(TrustReport::code(self))
    }

    /// Spec 7.2: only `epr_contradiction` reaches `warning` (D-02). A
    /// proven cable that still carries a warning-severity flag reads
    /// `notice`, like a warned one, so the verdict alone never looks clean.
    fn severity(&self) -> Severity {
        if self.epr_contradiction() {
            return Severity::Warning;
        }
        match self.state {
            TrustState::Warned => Severity::Notice,
            TrustState::Proven if self.warnings() > 0 => Severity::Notice,
            TrustState::Proven | TrustState::Clean | TrustState::Noted | TrustState::NotRead => {
                Severity::Info
            }
        }
    }

    fn culprit(&self) -> Culprit {
        if self.epr_contradiction() {
            return Culprit::Cable;
        }
        match self.state {
            TrustState::Proven if self.warnings() > 0 => Culprit::Cable,
            TrustState::Proven | TrustState::Clean => Culprit::None,
            TrustState::Noted | TrustState::Warned => Culprit::Cable,
            TrustState::NotRead => Culprit::Unknown,
        }
    }
}

fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

/// `cable_trust` producer (spec 7.2): from [`DeviceSummary::trust`] on a
/// Type-C port entry.
pub(crate) fn producer(s: &DeviceSummary) -> Option<VerdictRef> {
    if s.category != Category::TypeCPort {
        return None;
    }
    let r = s.trust.as_ref()?;
    let count = |n: usize| FactValue::UInt(u32::try_from(n).unwrap_or(u32::MAX));
    let mut facts: Vec<(String, FactValue)> = Vec::new();
    let summary = if r.epr_contradiction() {
        if let Some(mv) = r.cable_max_vbus_mv {
            facts.push(("cable_max_vbus_mv".into(), FactValue::UInt(mv)));
        }
        "The cable's e-marker claims EPR but a 20 V maximum".to_string()
    } else {
        match r.state {
            TrustState::Proven => {
                match (r.proven_speed_mbps, r.proven_power_mw) {
                    (Some(mbps), _) => {
                        facts.push(("proven_speed_mbps".into(), FactValue::UInt(mbps)))
                    }
                    (None, Some(mw)) => facts.push(("proven_power_mw".into(), FactValue::UInt(mw))),
                    (None, None) => {}
                }
                if let Some(c) = r.cable_max_mbps {
                    facts.push(("cable_max_mbps".into(), FactValue::UInt(c)));
                }
                // A proof does not hide the flags (WR-05): the counts stay
                // in the facts.
                facts.push(("notes_count".into(), count(r.notes())));
                facts.push(("warnings_count".into(), count(r.warnings())));
                match (r.proven_speed_mbps, r.proven_power_mw) {
                    (Some(mbps), _) => format!(
                        "The link negotiated {} over the cable, meeting its rating",
                        rate_label(mbps)
                    ),
                    (None, Some(mw)) => format!(
                        "The negotiated {} PD contract meets the cable's rating (a contract, not a test of the cable)",
                        watts_label(mw)
                    ),
                    (None, None) => "The cable met its rating".to_string(),
                }
            }
            TrustState::Clean => {
                facts.push(("notes_count".into(), FactValue::UInt(0)));
                facts.push(("warnings_count".into(), FactValue::UInt(0)));
                "The cable's e-marker was read and nothing is flagged".to_string()
            }
            TrustState::Noted => {
                facts.push(("notes_count".into(), count(r.notes())));
                format!("The cable's e-marker carries {}", plural(r.notes(), "note"))
            }
            TrustState::Warned => {
                facts.push(("notes_count".into(), count(r.notes())));
                facts.push(("warnings_count".into(), count(r.warnings())));
                format!(
                    "The cable's e-marker carries {}",
                    plural(r.warnings(), "warning")
                )
            }
            TrustState::NotRead => {
                "The cable's e-marker was not read, so nothing can be flagged".to_string()
            }
        }
    };
    let detail = r
        .flags
        .iter()
        .map(|f| format!("{}: {}", f.severity.wire_token(), f.sentence(r.vendor_id)))
        .collect::<Vec<_>>()
        .join("; ");
    envelope(r, summary, detail, facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typec::{TypeCCable, TypeCIdentity, TypeCPartner};

    const PASSIVE_HDR: u32 = 3 << 27;
    const VPD_HDR: u32 = 6 << 27;
    const DFP_POWER_BRICK: u32 = 3 << 23;
    const APPLE: u32 = 0x05AC;
    /// Passive Gen 2, 3 A, 1 m latency: decodes clean.
    const CLEAN_VDO: u32 = 2 | (1 << 5) | (1 << 13);
    /// Reserved speed 5.
    const RESERVED_SPEED_VDO: u32 = 5 | (1 << 5) | (1 << 13);
    /// Passive Gen 2, 5 A, EPR capable with a 20 V maximum, 1 m latency.
    const EPR_20V_VDO: u32 = 2 | (2 << 5) | (1 << 13) | (1 << 17);

    fn port(vdos: Option<Vec<u32>>, partner_hdr: Option<u32>) -> (TypeCPort, CableInfo) {
        let cable = TypeCCable {
            r#type: "passive".into(),
            identity: vdos.map(|vdos| TypeCIdentity {
                vendor_id: vdos.first().map(|h| (h & 0xFFFF) as u16).unwrap_or(0),
                product_id: 0,
                vdos,
            }),
            pd_revision: "3.0".into(),
            ..Default::default()
        };
        let info = CableInfo::from_typec_cable(&cable);
        let port = TypeCPort {
            port_name: "port0".into(),
            cable: Some(cable),
            partner: partner_hdr.map(|h| TypeCPartner {
                identity: Some(TypeCIdentity {
                    vendor_id: (h & 0xFFFF) as u16,
                    product_id: 0,
                    vdos: vec![h, 0, 0, 0],
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        (port, info)
    }

    fn graded(vdos: Option<Vec<u32>>, partner: Option<u32>) -> TrustReport {
        let (p, c) = port(vdos, partner);
        grade(&p, &c, None, None, builtin_vendor_name)
    }

    fn codes(r: &TrustReport) -> Vec<(&'static str, &'static str, &'static str)> {
        r.flags
            .iter()
            .map(|f| {
                (
                    f.code.wire_token(),
                    f.severity.wire_token(),
                    f.kind.wire_token(),
                )
            })
            .collect()
    }

    #[test]
    fn no_vdos_is_not_read_without_flags() {
        let r = graded(None, None);
        assert_eq!(r.state, TrustState::NotRead);
        assert!(r.flags.is_empty());
        let r = graded(Some(vec![]), None);
        assert_eq!(r.state, TrustState::NotRead);
    }

    #[test]
    fn zero_vid_with_a_clean_vdo_is_a_note() {
        let r = graded(Some(vec![PASSIVE_HDR, 0, 0, CLEAN_VDO]), None);
        assert_eq!(codes(&r), [("zero_vid", "note", "trust")]);
        assert_eq!(r.state, TrustState::Noted);
    }

    #[test]
    fn zero_vid_with_a_decode_warning_is_a_warning() {
        let r = graded(Some(vec![PASSIVE_HDR, 0, 0, RESERVED_SPEED_VDO]), None);
        assert_eq!(
            codes(&r),
            [
                ("zero_vid", "warning", "trust"),
                ("reserved_speed", "warning", "decode"),
            ]
        );
        assert_eq!(r.state, TrustState::Warned);
    }

    #[test]
    fn known_partner_softens_a_zero_vid_unless_a_power_brick() {
        let vdos = vec![PASSIVE_HDR, 0, 0, RESERVED_SPEED_VDO];
        let r = graded(Some(vdos.clone()), Some(APPLE));
        assert_eq!(r.flags[0].severity, FlagSeverity::Note);
        let r = graded(Some(vdos.clone()), Some(APPLE | DFP_POWER_BRICK));
        assert_eq!(r.flags[0].severity, FlagSeverity::Warning);
        // An unknown partner vouches for nothing.
        let r = graded(Some(vdos), Some(0xBEEF));
        assert_eq!(r.flags[0].severity, FlagSeverity::Warning);
    }

    #[test]
    fn vendor_id_rules() {
        let r = graded(Some(vec![PASSIVE_HDR | 0xFFFF, 0, 0, CLEAN_VDO]), None);
        assert!(r.flags.is_empty(), "0xFFFF opted out, no flag");
        assert_eq!(r.state, TrustState::Clean);
        let r = graded(Some(vec![PASSIVE_HDR | 0x1234, 0, 0, CLEAN_VDO]), None);
        assert_eq!(codes(&r), [("vid_unknown", "warning", "trust")]);
        assert_eq!(r.state, TrustState::Warned);
        let r = graded(Some(vec![PASSIVE_HDR | APPLE, 0, 0, CLEAN_VDO]), None);
        assert!(r.flags.is_empty());
    }

    #[test]
    fn a_vid_known_to_usb_ids_is_a_known_vendor() {
        // D-14 with LINK-07: the system usb.ids makes a VID known.
        let names = crate::usbids::NameDb::with_usb_ids(crate::usbids::parse("1234  Example\n"));
        let (p, c) = port(Some(vec![PASSIVE_HDR | 0x1234, 0, 0, CLEAN_VDO]), None);
        let r = grade(&p, &c, None, None, |vid| {
            names.vendor_name(vid).map(|v| v.name)
        });
        assert!(r.flags.is_empty(), "{:?}", r.flags);
        assert_eq!(r.state, TrustState::Clean);
        // Without it, the same VID is unknown.
        let r = grade(&p, &c, None, None, |vid| {
            crate::usbids::NameDb::default()
                .vendor_name(vid)
                .map(|v| v.name)
        });
        assert_eq!(codes(&r), [("vid_unknown", "warning", "trust")]);
    }

    #[test]
    fn a_chip_maker_vid_is_never_unknown() {
        // No built-in name for 0x315C, but it is CPS's e-marker silicon.
        assert!(builtin_vendor_name(0x315C).is_none());
        let r = graded(Some(vec![PASSIVE_HDR | 0x315C, 0, 0, CLEAN_VDO]), None);
        assert!(r.flags.is_empty(), "{:?}", r.flags);
        assert_eq!(r.state, TrustState::Clean);
        // Even with a lookup that knows nothing.
        let (p, c) = port(Some(vec![PASSIVE_HDR | 0x2E99, 0, 0, CLEAN_VDO]), None);
        let r = grade(&p, &c, None, None, |_| None);
        assert!(r.flags.is_empty());
    }

    #[test]
    fn a_non_cable_identity_raises_no_flags() {
        let r = graded(Some(vec![VPD_HDR, 0, 0, 0x1200_451F]), None);
        assert!(r.flags.is_empty());
        assert_eq!(r.state, TrustState::Clean);
    }

    #[test]
    fn reserved_bits_are_a_trust_warning() {
        let vdo = CLEAN_VDO | (1 << 7) | (1 << 8);
        let r = graded(Some(vec![PASSIVE_HDR | APPLE, 0, 0, vdo]), None);
        assert_eq!(codes(&r), [("reserved_bits", "warning", "trust")]);
    }

    #[test]
    fn conformance_warnings_are_decode_flags() {
        // Latency 0 (reserved) on an otherwise clean VDO.
        let r = graded(Some(vec![PASSIVE_HDR | APPLE, 0, 0, 2 | (1 << 5)]), None);
        assert_eq!(codes(&r), [("reserved_latency", "warning", "decode")]);
        assert_eq!(r.state, TrustState::Warned);
        // It also takes the corroboration away from a zero VID.
        let r = graded(Some(vec![PASSIVE_HDR, 0, 0, 2 | (1 << 5)]), None);
        assert_eq!(r.flags[0].severity, FlagSeverity::Warning);
    }

    #[test]
    fn epr_with_a_20v_maximum_is_the_epr_contradiction() {
        let r = graded(Some(vec![PASSIVE_HDR | APPLE, 0, 0, EPR_20V_VDO]), None);
        assert_eq!(codes(&r), [("epr_with_20v_max", "warning", "decode")]);
        assert_eq!(r.state, TrustState::Warned);
        assert!(r.epr_contradiction());
        let v = producer(&summary_with(r)).unwrap();
        assert_eq!(
            (v.code, v.severity, v.culprit),
            ("epr_contradiction", Severity::Warning, Culprit::Cable)
        );
        assert_eq!(
            v.facts,
            [("cable_max_vbus_mv".into(), FactValue::UInt(20_000))]
        );
        // 50 V with the EPR bit: no contradiction.
        let vdo = EPR_20V_VDO | (3 << 9);
        let r = graded(Some(vec![PASSIVE_HDR | APPLE, 0, 0, vdo]), None);
        assert!(!r.epr_contradiction());
        assert_eq!(r.state, TrustState::Clean);
    }

    fn link(code: DataLinkCode, active: u32, cable: Option<u32>) -> DataLinkVerdict {
        DataLinkVerdict {
            code,
            ceilings: crate::datalink::Ceilings {
                active,
                cable,
                ..Default::default()
            },
            path: Default::default(),
        }
    }

    fn graded_with_link(vdos: Vec<u32>, v: &DataLinkVerdict) -> TrustReport {
        let (p, c) = port(Some(vdos), None);
        grade(&p, &c, Some(v), None, builtin_vendor_name)
    }

    /// A source PDO of `volts` V and `amps` A as a PD port's capability.
    fn pd_with(volts: u32, amps: u32) -> PowerDeliveryPort {
        PowerDeliveryPort {
            source_capabilities: vec![crate::power::PowerDataObject {
                voltage_mv: volts * 1000,
                current_ma: amps * 1000,
                power_mw: volts * amps * 1000,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// Port 0 whose online UCSI supply sits at `volts` V and requests
    /// `requested_amps` A, behind a passive cable rated by `vdo`, graded
    /// against `pd`.
    fn graded_with_power(
        vdo: u32,
        volts: i64,
        requested_amps: i64,
        pd: Option<&PowerDeliveryPort>,
    ) -> TrustReport {
        let (mut p, c) = port(Some(vec![PASSIVE_HDR | APPLE, 0, 0, vdo]), None);
        p.power_supply = Some(crate::typec::TypeCPowerSupply {
            online: true,
            voltage_now_uv: Some(volts * 1_000_000),
            current_now_ua: Some(requested_amps * 1_000_000),
            ..Default::default()
        });
        grade(&p, &c, None, pd, builtin_vendor_name)
    }

    #[test]
    fn proven_by_a_link_at_the_rated_speed() {
        let vdos = vec![PASSIVE_HDR | APPLE, 0, 0, CLEAN_VDO];
        let r = graded_with_link(
            vdos.clone(),
            &link(DataLinkCode::Fine, 20_000, Some(20_000)),
        );
        assert_eq!(r.state, TrustState::Proven);
        assert_eq!(r.proven_speed_mbps, Some(20_000));
        assert_eq!(r.cable_max_mbps, Some(20_000));

        let r = graded_with_link(
            vdos.clone(),
            &link(DataLinkCode::CableLimit, 5000, Some(5000)),
        );
        assert_eq!(r.state, TrustState::Proven);

        // A USB 2.0-only device on a USB 2.0 cable: the verdict names the
        // device, yet the link ran at the cable's rating.
        let r = graded_with_link(
            vdos.clone(),
            &link(DataLinkCode::DeviceLimit, 480, Some(480)),
        );
        assert_eq!(r.state, TrustState::Proven);
        assert_eq!(r.proven_speed_mbps, Some(480));
        // A device slower than the cable says nothing about the cable.
        let r = graded_with_link(
            vdos.clone(),
            &link(DataLinkCode::DeviceLimit, 5000, Some(10_000)),
        );
        assert_eq!(r.state, TrustState::Clean);
        assert_eq!(r.proven_speed_mbps, None);

        // The cable is faster than everything on the path: not proven.
        let r = graded_with_link(vdos.clone(), &link(DataLinkCode::Fine, 5000, Some(40_000)));
        assert_eq!(r.state, TrustState::Clean);
        assert_eq!(r.proven_speed_mbps, None);

        // A live Thunderbolt link above the Gen 2 e-marker of a TBT3 cable
        // proved the cable: the e-marker figure stays the reported rating.
        let mut tbt3 = link(DataLinkCode::Fine, 40_000, Some(20_000));
        tbt3.path.cable_may_exceed_emarker = true;
        let r = graded_with_link(vdos.clone(), &tbt3);
        assert_eq!(r.state, TrustState::Proven);
        assert_eq!(r.proven_speed_mbps, Some(40_000));
        assert_eq!(r.cable_max_mbps, Some(20_000));

        // A link that contradicts the e-marker never proves it.
        let r = graded_with_link(
            vdos.clone(),
            &link(DataLinkCode::CableContradictsActive, 10_000, Some(5000)),
        );
        assert_ne!(r.state, TrustState::Proven);
        // Nor does an unknown cable ceiling.
        let r = graded_with_link(vdos, &link(DataLinkCode::Fine, 10_000, None));
        assert_eq!(r.state, TrustState::Clean);
    }

    #[test]
    fn proven_by_the_pd_contract_at_the_rated_power() {
        // 5 A, 20 V cable: 100 W.
        let vdo = 2 | (2 << 5) | (1 << 13);
        let pd = pd_with(20, 5);
        let r = graded_with_power(vdo, 20, 5, Some(&pd));
        assert_eq!(r.state, TrustState::Proven);
        assert_eq!(r.proven_power_mw, Some(100_000));
        // WR-02: the grade follows the contract, not the load. A sink that
        // asks for 1 A (battery topped off) holds the same 100 W contract.
        for requested in [1, 3, 5] {
            let r = graded_with_power(vdo, 20, requested, Some(&pd));
            assert_eq!(r.state, TrustState::Proven, "requested {requested} A");
            assert_eq!(r.proven_power_mw, Some(100_000));
        }
        // A 60 W contract (20 V, 3 A) of a 100 W cable proves nothing, even
        // when the sink requests 5 A.
        let r = graded_with_power(vdo, 20, 5, Some(&pd_with(20, 3)));
        assert_eq!(r.state, TrustState::Clean);
        // Without a PD port the contract is unknown: nothing to prove.
        let r = graded_with_power(vdo, 20, 5, None);
        assert_eq!(r.state, TrustState::Clean);
        // A PDO the live voltage does not select proves nothing.
        let r = graded_with_power(vdo, 9, 5, Some(&pd));
        assert_eq!(r.state, TrustState::Clean);
        // Reserved current: max_watts unknown, nothing to meet.
        let r = graded_with_power(2 | (3 << 5) | (1 << 13), 20, 5, Some(&pd));
        assert_ne!(r.state, TrustState::Proven);
        // An offline supply proves nothing.
        let (mut p, c) = port(Some(vec![PASSIVE_HDR | APPLE, 0, 0, vdo]), None);
        p.power_supply = Some(crate::typec::TypeCPowerSupply {
            online: false,
            voltage_now_uv: Some(20_000_000),
            current_now_ua: Some(5_000_000),
            ..Default::default()
        });
        assert_eq!(
            grade(&p, &c, None, Some(&pd), builtin_vendor_name).state,
            TrustState::Clean
        );
    }

    #[test]
    fn a_contract_never_lifts_a_warned_cable() {
        // Zero VID with no vouching partner and a reserved-speed VDO: a
        // warning; the 100 W contract must leave it warned.
        let vdo = 5 | (2 << 5) | (1 << 13);
        let (mut p, c) = port(Some(vec![PASSIVE_HDR, 0, 0, vdo]), None);
        p.power_supply = Some(crate::typec::TypeCPowerSupply {
            online: true,
            voltage_now_uv: Some(20_000_000),
            current_now_ua: Some(5_000_000),
            ..Default::default()
        });
        let r = grade(&p, &c, None, Some(&pd_with(20, 5)), builtin_vendor_name);
        assert!(r.warnings() > 0, "{:?}", r.flags);
        assert_eq!(r.state, TrustState::Warned);
        assert_eq!(r.proven_power_mw, None);
    }

    #[test]
    fn epr_contradiction_wins_over_proven_and_proven_keeps_its_flags() {
        let r = graded_with_link(
            vec![PASSIVE_HDR | APPLE, 0, 0, EPR_20V_VDO],
            &link(DataLinkCode::Fine, 10_000, Some(10_000)),
        );
        assert_ne!(r.state, TrustState::Proven);
        assert_eq!(r.code(), "epr_contradiction");

        // Zero VID on a clean VDO is a note; the link proves the cable and
        // the flag stays listed. With the reserved latency 0 it is a warning.
        let r = graded_with_link(
            vec![PASSIVE_HDR, 0, 0, CLEAN_VDO],
            &link(DataLinkCode::Fine, 10_000, Some(10_000)),
        );
        assert_eq!(r.state, TrustState::Proven);
        assert_eq!(codes(&r), [("zero_vid", "note", "trust")]);
        let r = graded_with_link(
            vec![PASSIVE_HDR, 0, 0, 2 | (1 << 5)],
            &link(DataLinkCode::Fine, 10_000, Some(10_000)),
        );
        assert_eq!(r.state, TrustState::Proven);
        assert_eq!(r.flags[0].severity, FlagSeverity::Warning);
        assert_eq!(r.warnings(), 2, "zero_vid and reserved_latency kept");
    }

    #[test]
    fn proven_producer_and_wording() {
        let r = graded_with_link(
            vec![PASSIVE_HDR | APPLE, 0, 0, CLEAN_VDO],
            &link(DataLinkCode::Fine, 10_000, Some(10_000)),
        );
        assert!(r.state_sentence().contains("negotiated"));
        let v = producer(&summary_with(r)).unwrap();
        assert_eq!(
            (v.code, v.severity, v.culprit),
            ("proven", Severity::Info, Culprit::None)
        );
        assert_eq!(
            v.facts,
            [
                ("proven_speed_mbps".into(), FactValue::UInt(10_000)),
                ("cable_max_mbps".into(), FactValue::UInt(10_000)),
                ("notes_count".into(), FactValue::UInt(0)),
                ("warnings_count".into(), FactValue::UInt(0)),
            ]
        );
        assert!(v.summary.contains("negotiated"), "{}", v.summary);

        let r = graded_with_power(2 | (2 << 5) | (1 << 13), 20, 5, Some(&pd_with(20, 5)));
        let text = r.state_sentence();
        assert!(text.contains("negotiated 100W PD contract"), "{text}");
        let v = producer(&summary_with(r)).unwrap();
        assert_eq!(
            v.facts,
            [
                ("proven_power_mw".into(), FactValue::UInt(100_000)),
                ("notes_count".into(), FactValue::UInt(0)),
                ("warnings_count".into(), FactValue::UInt(0)),
            ]
        );
        for t in [text, v.summary, v.detail] {
            assert!(!t.to_lowercase().contains("delivered"), "{t}");
        }
    }

    #[test]
    fn a_proven_contract_keeps_its_fraction_of_a_watt() {
        let mut r = graded_with_power(2 | (2 << 5) | (1 << 13), 20, 5, Some(&pd_with(20, 5)));
        r.proven_power_mw = Some(67_500);
        let text = r.state_sentence();
        assert!(text.contains("negotiated 67.5W PD contract"), "{text}");
        let v = producer(&summary_with(r)).unwrap();
        assert!(
            v.summary.contains("negotiated 67.5W PD contract"),
            "{}",
            v.summary
        );
    }

    #[test]
    fn proven_does_not_hide_warnings_from_the_verdict() {
        // Zero VID with a reserved latency: two warnings (see above), and a
        // link that carried the rated speed proves the cable anyway (D-15).
        let r = graded_with_link(
            vec![PASSIVE_HDR, 0, 0, 2 | (1 << 5)],
            &link(DataLinkCode::Fine, 10_000, Some(10_000)),
        );
        assert_eq!(r.state, TrustState::Proven);
        let v = producer(&summary_with(r)).unwrap();
        // Still below `warning` (D-02), but not a clean green verdict.
        assert_eq!(
            (v.code, v.severity, v.culprit),
            ("proven", Severity::Notice, Culprit::Cable)
        );
        assert_eq!(
            v.facts,
            [
                ("proven_speed_mbps".into(), FactValue::UInt(10_000)),
                ("cable_max_mbps".into(), FactValue::UInt(10_000)),
                ("notes_count".into(), FactValue::UInt(0)),
                ("warnings_count".into(), FactValue::UInt(2)),
            ]
        );
        // Note-only flags leave a proven verdict at info.
        let r = graded_with_link(
            vec![PASSIVE_HDR, 0, 0, CLEAN_VDO],
            &link(DataLinkCode::Fine, 10_000, Some(10_000)),
        );
        assert_eq!(r.state, TrustState::Proven);
        assert_eq!((r.notes(), r.warnings()), (1, 0));
        let v = producer(&summary_with(r)).unwrap();
        assert_eq!((v.severity, v.culprit), (Severity::Info, Culprit::None));
        assert!(v
            .facts
            .contains(&("notes_count".into(), FactValue::UInt(1))));
    }

    fn summary_with(report: TrustReport) -> DeviceSummary {
        let mut s = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        s.trust = Some(report);
        s
    }

    #[test]
    fn producer_follows_spec_7_2() {
        let noted = graded(Some(vec![PASSIVE_HDR, 0, 0, CLEAN_VDO]), None);
        let v = producer(&summary_with(noted)).unwrap();
        assert_eq!(v.family, Family::CableTrust);
        assert_eq!(
            (v.code, v.severity, v.culprit),
            ("noted", Severity::Info, Culprit::Cable)
        );
        assert_eq!(v.facts, [("notes_count".into(), FactValue::UInt(1))]);

        let clean = graded(Some(vec![PASSIVE_HDR | APPLE, 0, 0, CLEAN_VDO]), None);
        let v = producer(&summary_with(clean)).unwrap();
        assert_eq!(
            (v.code, v.severity, v.culprit),
            ("clean", Severity::Info, Culprit::None)
        );
        assert_eq!(
            v.facts,
            [
                ("notes_count".into(), FactValue::UInt(0)),
                ("warnings_count".into(), FactValue::UInt(0)),
            ]
        );

        let unread = graded(None, None);
        let v = producer(&summary_with(unread)).unwrap();
        assert_eq!(
            (v.code, v.severity, v.culprit),
            ("not_read", Severity::Info, Culprit::Unknown)
        );
        assert!(v.facts.is_empty());

        let warned = graded(Some(vec![PASSIVE_HDR | 0x1234, 0, 0, CLEAN_VDO]), None);
        let v = producer(&summary_with(warned)).unwrap();
        assert_eq!(
            (v.code, v.severity, v.culprit),
            ("warned", Severity::Notice, Culprit::Cable)
        );
        assert_eq!(
            v.facts,
            [
                ("notes_count".into(), FactValue::UInt(0)),
                ("warnings_count".into(), FactValue::UInt(1)),
            ]
        );
        assert!(v.detail.contains("not a known vendor"), "{}", v.detail);

        // Only Type-C port entries carry the verdict.
        let mut usb = summary_with(graded(None, None));
        usb.category = Category::UsbDevice;
        assert!(producer(&usb).is_none());
    }

    #[test]
    fn wording_never_says_registered_or_delivered() {
        let reports = [
            graded(None, None),
            graded(Some(vec![PASSIVE_HDR, 0, 0, CLEAN_VDO]), None),
            graded(Some(vec![PASSIVE_HDR, 0, 0, RESERVED_SPEED_VDO]), None),
            graded(Some(vec![PASSIVE_HDR | 0x1234, 0, 0, CLEAN_VDO]), None),
            graded(Some(vec![PASSIVE_HDR | APPLE, 0, 0, CLEAN_VDO]), None),
            graded(Some(vec![PASSIVE_HDR | APPLE, 0, 0, EPR_20V_VDO]), None),
            graded(Some(vec![PASSIVE_HDR | APPLE, 0, 0, 1 << 21]), None),
        ];
        for r in reports {
            let v = producer(&summary_with(r.clone())).unwrap();
            let mut text = format!("{} {} {}", r.state_sentence(), v.summary, v.detail);
            for f in &r.flags {
                text.push_str(&f.sentence(r.vendor_id));
            }
            let lower = text.to_lowercase();
            assert!(!lower.contains("registered"), "{text}");
            assert!(!lower.contains("delivered"), "{text}");
        }
    }
}
