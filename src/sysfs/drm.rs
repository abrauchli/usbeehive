//! Connected external DRM connectors from `/sys/class/drm/` (DISP-02).

use crate::display::{split_connector_name, DrmConnector, LiveMode};
use crate::edid;

use super::reader::{self, Sysfs};

impl Sysfs {
    /// Every connected external connector under `class/drm`, sorted by
    /// directory name.
    ///
    /// Skips the card and render nodes, `version`, internal panels and every
    /// connector whose `status` is not `connected`
    /// ([`split_connector_name`]). The EDID is parsed here and its bytes are
    /// dropped at once: [`DrmConnector`] keeps only the parsed facts, never
    /// the serial number (D-06). `live` is [`LiveMode::Unknown`]; the device
    /// manager sets it.
    pub fn drm_connectors(&self) -> Vec<DrmConnector> {
        reader::subdirs(self.drm_dir())
            .into_iter()
            .filter_map(|dir| {
                let name = dir.file_name()?.to_str()?.to_string();
                let (kind, connector) = split_connector_name(&name)?;
                let (kind, connector) = (kind.to_string(), connector.to_string());
                if reader::read_attr(dir.join("status"))? != "connected" {
                    return None;
                }
                let enabled = match reader::read_attr(dir.join("enabled")).as_deref() {
                    Some("enabled") => Some(true),
                    Some("disabled") => Some(false),
                    _ => None,
                };
                let edid =
                    reader::read_bytes(dir.join("edid")).and_then(|bytes| edid::parse(&bytes).ok());
                Some(DrmConnector {
                    name,
                    connector_type: kind,
                    connector,
                    connector_id: reader::read_int(dir.join("connector_id"))
                        .and_then(|v| u32::try_from(v).ok()),
                    enabled,
                    edid,
                    typec_link: reader::resolve_link(dir.join("typec_connector")),
                    live: LiveMode::Unknown,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edid::test_vectors::SAMSUNG;
    use crate::sysfs::reader::tempdir_lite::TmpDir;
    use std::fs;
    use std::path::Path;

    fn write(dir: &Path, name: &str, value: &[u8]) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(name), value).unwrap();
    }

    fn connector(root: &Path, name: &str, status: &str, edid: &[u8]) -> std::path::PathBuf {
        let dir = root.join("class/drm").join(name);
        write(&dir, "status", format!("{status}\n").as_bytes());
        write(&dir, "enabled", b"disabled\n");
        write(&dir, "connector_id", b"129\n");
        write(&dir, "edid", edid);
        dir
    }

    #[test]
    fn keeps_only_connected_external_connectors() {
        let tmp = TmpDir::new("drm-connectors");
        let root = tmp.path();
        fs::create_dir_all(root.join("class/drm/card1")).unwrap();
        fs::create_dir_all(root.join("class/drm/renderD128")).unwrap();
        write(&root.join("class/drm"), "version", b"drm 1.1.0 20060810\n");
        let hdmi = connector(root, "card1-HDMI-A-1", "connected", SAMSUNG);
        connector(root, "card1-eDP-1", "connected", SAMSUNG);
        connector(root, "card1-DP-1", "disconnected", b"");
        connector(root, "card1-Writeback-1", "connected", b"");
        std::os::unix::fs::symlink("../../typec/port0", hdmi.join("typec_connector")).unwrap();

        let got = Sysfs::with_root(root).drm_connectors();
        assert_eq!(got.len(), 1, "{got:?}");
        let c = &got[0];
        assert_eq!(c.name, "card1-HDMI-A-1");
        assert_eq!(c.connector_type, "HDMI-A");
        assert_eq!(c.connector, "HDMI-A-1");
        assert_eq!(c.connector_id, Some(129));
        assert_eq!(c.enabled, Some(false));
        assert_eq!(c.typec_link.as_deref(), Some("port0"));
        assert_eq!(c.live, LiveMode::Unknown);
        let e = c.edid.as_ref().unwrap();
        assert_eq!(e.monitor_name.as_deref(), Some("LS34A650U"));
    }

    #[test]
    fn empty_edid_and_missing_attributes_give_none() {
        let tmp = TmpDir::new("drm-empty-edid");
        let root = tmp.path();
        let dir = connector(root, "card0-DP-2", "connected", b"");
        fs::remove_file(dir.join("connector_id")).unwrap();
        write(&dir, "enabled", b"enabled\n");
        let got = Sysfs::with_root(root).drm_connectors();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].edid, None);
        assert_eq!(got[0].connector_id, None);
        assert_eq!(got[0].enabled, Some(true));
        assert_eq!(got[0].typec_link, None);
    }

    #[test]
    fn missing_drm_class_is_empty() {
        let tmp = TmpDir::new("drm-missing");
        assert!(Sysfs::with_root(tmp.path()).drm_connectors().is_empty());
    }

    /// D-06: a serial injected into the EDID leaves no trace in the
    /// snapshot the manager builds from it.
    #[test]
    fn injected_serial_never_reaches_the_snapshot() {
        let tmp = TmpDir::new("drm-serial");
        let root = tmp.path();
        let mut bytes = SAMSUNG.to_vec();
        bytes[12..16].copy_from_slice(b"NAB0");
        bytes[113..126].copy_from_slice(b"SECRET1234567");
        connector(root, "card1-HDMI-A-1", "connected", &bytes);
        let mut mgr = crate::DeviceManager::with_sysfs(Sysfs::with_root(root));
        mgr.refresh();
        assert_eq!(mgr.snapshot().displays.len(), 1);
        let dbg = format!("{:?}", mgr.snapshot());
        assert!(dbg.contains("LS34A650U"), "{dbg}");
        assert!(!dbg.contains("SECRET"), "{dbg}");
        assert!(!dbg.contains("NAB0"), "{dbg}");
    }
}
