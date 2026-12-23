//! An optional, user-fetched cable fingerprints file (LINK-08).
//!
//! usbeehive bundles no cable database and no USB-IF data. A user who has
//! one puts it at the path [`fingerprints_path`] finds; a cable whose
//! e-marker VID and PID (and XID, when the row names one) match a row is
//! then named from it (Devices6 `cable.fingerprint_name`, a CLI line). A
//! match is a name only: the VID, PID and XID are the cable's own claims,
//! so it never changes the cable's trust state, flags or vendor source.
//!
//! The file is a JSON list of objects:
//!
//! ```json
//! [
//!   { "vid": 4660, "pid": 22136, "name": "Example Cable" },
//!   { "vid": "0x1234", "pid": "0x5679", "xid": 4096, "name": "Example Cable 2" }
//! ]
//! ```
//!
//! `vid` and `pid` (16 bit) and the optional `xid` (32 bit) are numbers or
//! `"0x"` hex strings; `name` is a non-empty string of at most
//! [`MAX_NAME_CHARS`] characters. Rows that do not fit are skipped, never
//! failing the file. Parsing needs the `cli` or `dbus` feature (the JSON
//! parser); without one, [`Fingerprints`] can still be built in code.

use std::path::PathBuf;

/// The largest fingerprints file [`load`] reads (4 MiB). A bigger file is
/// ignored.
pub const MAX_FINGERPRINT_BYTES: u64 = 4 * 1024 * 1024;

/// The longest name a row may carry, in characters.
pub const MAX_NAME_CHARS: usize = 128;

/// Environment variable that names the fingerprints file explicitly.
pub const FINGERPRINTS_ENV: &str = "USBEEHIVE_CABLE_FINGERPRINTS";

/// One row of the fingerprints file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    /// E-marker ID Header vendor ID.
    pub vid: u16,
    /// Product VDO product ID.
    pub pid: u16,
    /// `cert_stat` XID; `None` matches any.
    pub xid: Option<u32>,
    /// The cable's name, untrusted text.
    pub name: String,
}

/// The rows of a fingerprints file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fingerprints {
    rows: Vec<Fingerprint>,
}

impl Fingerprints {
    /// A table of `rows` (used as given: no length or emptiness checks).
    pub fn new(rows: Vec<Fingerprint>) -> Self {
        Fingerprints { rows }
    }

    /// The rows, in file order.
    pub fn rows(&self) -> &[Fingerprint] {
        &self.rows
    }

    /// The name for a cable claiming `vid`, `pid` and `xid` (`None` when its
    /// e-marker declares no XID). A row naming an XID matches only that
    /// XID and wins over a row without one; otherwise the first match in
    /// file order wins.
    pub fn lookup(&self, vid: u16, pid: u16, xid: Option<u32>) -> Option<&str> {
        let mut candidates = self.rows.iter().filter(|r| r.vid == vid && r.pid == pid);
        let exact = xid.and_then(|x| {
            self.rows
                .iter()
                .find(|r| r.vid == vid && r.pid == pid && r.xid == Some(x))
        });
        exact
            .or_else(|| candidates.find(|r| r.xid.is_none()))
            .map(|r| r.name.as_str())
    }
}

/// Parse a fingerprints file: a JSON list of `{vid, pid, xid?, name}`
/// objects. Anything else (bad JSON, not a list) gives an empty table; a
/// row that does not fit is skipped.
#[cfg(any(feature = "cli", feature = "dbus"))]
pub fn parse(text: &str) -> Fingerprints {
    use serde_json::Value;

    fn number(v: &Value, max: u64) -> Option<u64> {
        let n = match v {
            Value::Number(n) => n.as_u64()?,
            Value::String(s) => {
                let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
                // `from_str_radix` also accepts a leading `+`; the grammar is
                // "0x" and hex digits only.
                if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return None;
                }
                u64::from_str_radix(hex, 16).ok()?
            }
            _ => return None,
        };
        (n <= max).then_some(n)
    }

    fn row(v: &Value) -> Option<Fingerprint> {
        let o = v.as_object()?;
        let vid = number(o.get("vid")?, u64::from(u16::MAX))? as u16;
        let pid = number(o.get("pid")?, u64::from(u16::MAX))? as u16;
        let xid = match o.get("xid") {
            None | Some(Value::Null) => None,
            // XID 0 is "no XID" (cert_stat zero): it constrains nothing.
            Some(x) => Some(number(x, u64::from(u32::MAX))? as u32).filter(|&x| x != 0),
        };
        let name = o.get("name")?.as_str()?.trim();
        if name.is_empty()
            || name.chars().count() > MAX_NAME_CHARS
            || !crate::usbids::name_is_publishable(name)
        {
            return None;
        }
        Some(Fingerprint {
            vid,
            pid,
            xid,
            name: name.to_string(),
        })
    }

    Fingerprints {
        rows: json_rows(text)
            .unwrap_or_default()
            .iter()
            .filter_map(row)
            .collect(),
    }
}

/// The elements of the JSON list in `text`, or why there are none.
#[cfg(any(feature = "cli", feature = "dbus"))]
fn json_rows(text: &str) -> Result<Vec<serde_json::Value>, String> {
    match serde_json::from_str(text) {
        Ok(serde_json::Value::Array(rows)) => Ok(rows),
        Ok(_) => Err("not a JSON list".into()),
        Err(e) => Err(format!("not valid JSON: {e}")),
    }
}

/// Read and parse the fingerprints file at `path`. `None` when it is not a
/// regular file, is larger than [`MAX_FINGERPRINT_BYTES`] or cannot be
/// read.
#[cfg(any(feature = "cli", feature = "dbus"))]
pub fn load(path: &std::path::Path) -> Option<Fingerprints> {
    let text = crate::usbids::read_capped(path, MAX_FINGERPRINT_BYTES)?;
    Some(parse(&text))
}

/// Why the fingerprints file that [`fingerprints_path`] finds gives no
/// names, as one line naming the file; `None` when nothing is wrong.
///
/// [`parse`] and [`load`] are silent about a bad file, so a program calls
/// this to tell its user. It reports a file that cannot be read, is larger
/// than [`MAX_FINGERPRINT_BYTES`] or is not a JSON list, and a path named by
/// [`FINGERPRINTS_ENV`] that is not a regular file. A default path without a
/// regular file is the normal case, and skipped rows are not a problem.
#[cfg(any(feature = "cli", feature = "dbus"))]
pub fn check(env: impl Fn(&str) -> Option<String>) -> Option<String> {
    let explicit = env(FINGERPRINTS_ENV).is_some_and(|p| !p.is_empty());
    let path = fingerprints_path(env)?;
    // The metadata comes first: opening a FIFO would block.
    let reason = match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() => {
            if meta.len() > MAX_FINGERPRINT_BYTES {
                format!("larger than {} MiB", MAX_FINGERPRINT_BYTES / (1024 * 1024))
            } else {
                match crate::usbids::read_capped(&path, MAX_FINGERPRINT_BYTES) {
                    Some(text) => json_rows(&text).err()?,
                    None => std::fs::File::open(&path)
                        .err()
                        .map_or_else(|| "cannot be read".into(), |e| e.to_string()),
                }
            }
        }
        _ if !explicit => return None,
        Ok(_) => "not a regular file".into(),
        Err(e) => e.to_string(),
    };
    Some(format!(
        "ignoring the cable fingerprints file {}: {reason}",
        path.display()
    ))
}

/// Where the fingerprints file is looked for, in this order:
///
/// 1. `$USBEEHIVE_CABLE_FINGERPRINTS` when set and non-empty.
/// 2. `$XDG_DATA_HOME/usbeehive/cable-fingerprints.json` when
///    `XDG_DATA_HOME` is an absolute path.
/// 3. `$HOME/.local/share/usbeehive/cable-fingerprints.json` (the XDG
///    default) when `HOME` is set.
///
/// The path need not exist; the caller checks. `env` is injected so the
/// order is testable without touching the process environment.
pub fn fingerprints_path(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(p) = env(FINGERPRINTS_ENV).filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let data_home = env("XDG_DATA_HOME")
        .filter(|d| d.starts_with('/'))
        .map(PathBuf::from)
        .or_else(|| {
            env("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| PathBuf::from(h).join(".local/share"))
        })?;
    Some(data_home.join("usbeehive/cable-fingerprints.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn path_order() {
        let all = [
            (FINGERPRINTS_ENV, "/f.json"),
            ("XDG_DATA_HOME", "/data"),
            ("HOME", "/home/u"),
        ];
        assert_eq!(
            fingerprints_path(env_of(&all)),
            Some(PathBuf::from("/f.json"))
        );
        assert_eq!(
            fingerprints_path(env_of(&all[1..])),
            Some(PathBuf::from("/data/usbeehive/cable-fingerprints.json"))
        );
        assert_eq!(
            fingerprints_path(env_of(&all[2..])),
            Some(PathBuf::from(
                "/home/u/.local/share/usbeehive/cable-fingerprints.json"
            ))
        );
        // A relative XDG_DATA_HOME is invalid per the XDG spec: ignored.
        assert_eq!(
            fingerprints_path(env_of(&[("XDG_DATA_HOME", "rel"), ("HOME", "/h")])),
            Some(PathBuf::from(
                "/h/.local/share/usbeehive/cable-fingerprints.json"
            ))
        );
        assert_eq!(fingerprints_path(env_of(&[(FINGERPRINTS_ENV, "")])), None);
        assert_eq!(fingerprints_path(env_of(&[])), None);
    }

    #[test]
    fn lookup_prefers_an_xid_match_and_respects_xid_rows() {
        let row = |xid: Option<u32>, name: &str| Fingerprint {
            vid: 1,
            pid: 2,
            xid,
            name: name.into(),
        };
        let f = Fingerprints::new(vec![row(Some(7), "Seven"), row(None, "Any")]);
        assert_eq!(f.lookup(1, 2, Some(7)), Some("Seven"));
        assert_eq!(f.lookup(1, 2, Some(8)), Some("Any"));
        assert_eq!(f.lookup(1, 2, None), Some("Any"));
        assert_eq!(f.lookup(1, 3, None), None);
        let only_xid = Fingerprints::new(vec![row(Some(7), "Seven")]);
        assert_eq!(only_xid.lookup(1, 2, None), None);
        assert_eq!(only_xid.lookup(1, 2, Some(8)), None);
    }

    #[cfg(any(feature = "cli", feature = "dbus"))]
    #[test]
    fn parse_keeps_good_rows_and_skips_the_rest() {
        let f = parse(
            r#"[{"vid":4660,"pid":22136,"name":"Example Cable"},{"vid":"bad"},{"vid":1,"pid":2,"name":""}]"#,
        );
        assert_eq!(f.rows().len(), 1);
        assert_eq!(f.lookup(0x1234, 0x5678, None), Some("Example Cable"));

        let f = parse(
            r#"[{"vid":"0x0001","pid":2,"xid":"0x10","name":" Hex "},
                {"vid":70000,"pid":1,"name":"too big"},
                {"vid":1,"pid":1,"xid":-1,"name":"bad xid"},
                {"vid":1,"pid":1,"name":5},
                {"vid":3,"pid":4,"xid":0,"name":"zero xid"},
                "not an object", null, 7]"#,
        );
        assert_eq!(f.rows().len(), 2);
        assert_eq!(f.lookup(1, 2, Some(16)), Some("Hex"));
        assert_eq!(
            f.lookup(1, 2, None),
            None,
            "an xid row matches only that xid"
        );
        assert_eq!(f.lookup(3, 4, None), Some("zero xid"));

        // A sign or any non-hex character is no hex number (IN-04).
        let signed = parse(
            r#"[{"vid":"0x+ff","pid":1,"name":"plus"},
                {"vid":"0x-1","pid":1,"name":"minus"},
                {"vid":"0x","pid":1,"name":"empty"},
                {"vid":"0x1 ","pid":1,"name":"space"},
                {"vid":"0xff","pid":"0X0a","name":"ok"}]"#,
        );
        assert_eq!(signed.rows().len(), 1);
        assert_eq!(signed.lookup(0xff, 0x0a, None), Some("ok"));

        let long = format!(
            r#"[{{"vid":1,"pid":1,"name":"{}"}}]"#,
            "x".repeat(MAX_NAME_CHARS + 1)
        );
        assert!(parse(&long).rows().is_empty());
        for doc in ["{}", "\"x\"", "not json", "", "[", "null"] {
            assert!(parse(doc).rows().is_empty(), "{doc}");
        }
    }

    #[cfg(any(feature = "cli", feature = "dbus"))]
    #[test]
    fn names_with_control_or_bidi_characters_are_skipped() {
        // JSON escapes decode to the characters themselves (WR-03).
        let f = parse(
            r#"[{"vid":1,"pid":1,"name":"Evil\u0000Cable"},
                {"vid":1,"pid":2,"name":"Esc\u001b[31m"},
                {"vid":1,"pid":3,"name":"Flip\u202egnp"},
                {"vid":1,"pid":4,"name":"Line\nbreak"},
                {"vid":1,"pid":5,"name":"Fine Cable"}]"#,
        );
        assert_eq!(f.rows().len(), 1);
        assert_eq!(f.lookup(1, 5, None), Some("Fine Cable"));
    }

    #[cfg(any(feature = "cli", feature = "dbus"))]
    #[test]
    fn check_reports_why_a_file_gives_no_names() {
        let dir = crate::sysfs::reader::tempdir_lite::TmpDir::new("usbeehive-fp-check");
        let file = dir.path().join("f.json");
        let explicit =
            |p: &std::path::Path| check(env_of(&[(FINGERPRINTS_ENV, p.to_str().unwrap())]));
        let assert_reason = |got: Option<String>, p: &std::path::Path, reason: &str| {
            let got = got.unwrap_or_else(|| panic!("no message for {reason}"));
            assert!(got.contains(p.to_str().unwrap()), "{got}");
            assert!(got.contains(reason), "{got}");
            assert_eq!(got.lines().count(), 1, "{got}");
        };

        assert_reason(explicit(&file), &file, "No such file");
        assert_reason(explicit(dir.path()), dir.path(), "not a regular file");
        std::fs::write(&file, r#"[{"vid":1,"pid":2,"name":"A"},]"#).unwrap();
        assert_reason(explicit(&file), &file, "not valid JSON");
        std::fs::write(&file, "{}").unwrap();
        assert_reason(explicit(&file), &file, "not a JSON list");
        std::fs::File::create(&file)
            .unwrap()
            .set_len(MAX_FINGERPRINT_BYTES + 1)
            .unwrap();
        assert_reason(explicit(&file), &file, "larger than 4 MiB");

        // Valid, also when every row is skipped.
        for text in [r#"[{"vid":1,"pid":2,"name":"A"}]"#, r#"[{"vid":"bad"}, 7]"#] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(explicit(&file), None, "{text}");
        }

        // The default path: silent without a file, checked with one.
        let data = dir.path().to_str().unwrap();
        for vars in [
            &[("XDG_DATA_HOME", data)][..],
            &[(FINGERPRINTS_ENV, ""), ("XDG_DATA_HOME", data)],
            &[],
        ] {
            assert_eq!(check(env_of(vars)), None, "{vars:?}");
        }
        let default = dir.path().join("usbeehive/cable-fingerprints.json");
        std::fs::create_dir_all(&default).unwrap();
        assert_eq!(check(env_of(&[("XDG_DATA_HOME", data)])), None);
        std::fs::remove_dir(&default).unwrap();
        std::fs::write(&default, "nope").unwrap();
        assert_reason(
            check(env_of(&[("XDG_DATA_HOME", data)])),
            &default,
            "not valid JSON",
        );
    }

    #[cfg(any(feature = "cli", feature = "dbus"))]
    #[test]
    fn load_ignores_non_regular_and_oversized_files() {
        assert!(load(std::path::Path::new("/")).is_none());
        assert!(load(std::path::Path::new("/nonexistent/f.json")).is_none());
        let dir = crate::sysfs::reader::tempdir_lite::TmpDir::new("usbeehive-fp");
        let p = dir.path().join("cable-fingerprints.json");
        std::fs::write(&p, r#"[{"vid":1,"pid":2,"name":"A"}]"#).unwrap();
        assert_eq!(load(&p).unwrap().rows().len(), 1);
        std::fs::File::create(&p)
            .unwrap()
            .set_len(MAX_FINGERPRINT_BYTES + 1)
            .unwrap();
        assert!(load(&p).is_none());
    }
}
