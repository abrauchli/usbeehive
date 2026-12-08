//! Escaping of device-supplied text for terminals and plain-text reports.
//!
//! USB descriptors, Type-C identities and EDID blocks are written by device
//! makers, so every string they carry is untrusted. [`escape_controls`] is
//! the one escaper the `usbeehive` CLI text output and the cable report
//! ([`crate::report`]) share.

use std::borrow::Cow;

/// Escape a device-supplied string for a terminal or a plain-text report.
///
/// Ranges ported from upstream WhatCable `Output/TerminalFieldEncoder.swift`.
/// C0 and C1 controls (`U+0000..=U+001F`, `U+007F..=U+009F`, which cover ESC,
/// CR, LF and the 8-bit CSI `U+009B`) and the bidi marks and overrides
/// (`U+061C`, `U+200E..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`) become
/// `\u{HEX}` text (uppercase, unpadded), so a device string can neither
/// change terminal state, forge an output line nor reverse the text around
/// it.
///
/// Beyond upstream, which leaves them raw, the line and paragraph separators
/// (`U+2028..=U+2029`) and the invisible format characters `U+200B` (zero
/// width space), `U+2060..=U+2064` (word joiner, invisible operators) and
/// `U+FEFF` (byte order mark) are escaped too: they cannot change terminal
/// state, but they can split a line or hide text in the cable report, a
/// public issue body. Zero-width joiners and non-joiners stay raw on purpose:
/// emoji and script shaping need them and they cannot reorder or hide text.
///
/// Apply it to the device string only, never to the caller's own formatting
/// (color codes, line ends). A string with nothing to escape is returned
/// borrowed. JSON output does not need it: serde already escapes C0, and JSON
/// consumers render the strings themselves.
///
/// ```
/// use usbeehive::text::escape_controls;
///
/// assert_eq!(escape_controls("Evil\u{1b}[2J"), "Evil\\u{1B}[2J");
/// assert_eq!(escape_controls("Cable"), "Cable");
/// ```
pub fn escape_controls(s: &str) -> Cow<'_, str> {
    fn needs_escape(c: char) -> bool {
        matches!(
            c as u32,
            0x00..=0x1F
                | 0x7F..=0x9F
                | 0x061C
                | 0x200B
                | 0x200E..=0x200F
                | 0x2028..=0x202E
                | 0x2060..=0x2064
                | 0x2066..=0x2069
                | 0xFEFF
        )
    }
    if !s.chars().any(needs_escape) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if needs_escape(c) {
            out.push_str(&format!("\\u{{{:X}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_controls_escapes_upstream_ranges() {
        assert_eq!(escape_controls("\u{1b}"), "\\u{1B}");
        assert_eq!(escape_controls("\r\n"), "\\u{D}\\u{A}");
        assert_eq!(escape_controls("\u{0}"), "\\u{0}");
        assert_eq!(escape_controls("\u{7f}"), "\\u{7F}");
        assert_eq!(escape_controls("\u{9b}"), "\\u{9B}");
        assert_eq!(escape_controls("\u{9f}"), "\\u{9F}");
        assert_eq!(escape_controls("\u{61c}"), "\\u{61C}");
        assert_eq!(escape_controls("\u{200e}"), "\\u{200E}");
        assert_eq!(escape_controls("\u{200f}"), "\\u{200F}");
        assert_eq!(escape_controls("\u{202a}"), "\\u{202A}");
        assert_eq!(escape_controls("\u{202e}"), "\\u{202E}");
        assert_eq!(escape_controls("\u{2066}"), "\\u{2066}");
        assert_eq!(escape_controls("\u{2069}"), "\\u{2069}");
        assert_eq!(
            escape_controls("Evil\u{1b}]0;x\u{7}Cable"),
            "Evil\\u{1B}]0;x\\u{7}Cable"
        );
    }

    #[test]
    fn escape_controls_escapes_separators_and_invisible_format_characters() {
        // IN-04: beyond upstream WhatCable.
        for (c, escaped) in [
            ('\u{200b}', "\\u{200B}"),
            ('\u{2028}', "\\u{2028}"),
            ('\u{2029}', "\\u{2029}"),
            ('\u{2060}', "\\u{2060}"),
            ('\u{2064}', "\\u{2064}"),
            ('\u{feff}', "\\u{FEFF}"),
        ] {
            assert_eq!(escape_controls(&c.to_string()), escaped, "{c:?}");
        }
        assert_eq!(
            escape_controls("Ca\u{2028}ble\u{feff}"),
            "Ca\\u{2028}ble\\u{FEFF}"
        );
        // Neighbors stay raw: U+2027, U+205F, U+2065 (unassigned), U+FEFE.
        for s in ["\u{2027}", "\u{205f}", "\u{2065}", "\u{fefe}"] {
            assert!(matches!(escape_controls(s), Cow::Borrowed(_)), "{s:?}");
        }
    }

    #[test]
    fn escape_controls_leaves_clean_and_emoji_strings() {
        assert!(matches!(escape_controls("Cable"), Cow::Borrowed("Cable")));
        assert!(matches!(escape_controls(""), Cow::Borrowed("")));
        for s in [
            "\u{200d}", // ZWJ, needed by emoji sequences
            "\u{1f468}\u{200d}\u{1f4bb}",
            "\u{2014}", // em dash
            "é",
            "\u{a0}",   // NBSP, just above the C1 range
            "\u{200c}", // ZWNJ, just below U+200E
            "\u{2070}", // just above U+2069
        ] {
            assert!(matches!(escape_controls(s), Cow::Borrowed(_)), "{s:?}");
        }
    }
}
