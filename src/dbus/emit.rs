//! Signal emission for the `usbeehived` daemon.
//!
//! Emission is split in two so the daemon never holds the state lock while
//! it talks to the bus:
//!
//! 1. [`plan_v5`] is pure: it turns a [`SnapshotDiff`] plus the current
//!    summaries into an ordered list of [`Signal`]s, copying every argument
//!    (headline, diagnostic text) out of the snapshot. The daemon calls it
//!    under the lock, right after `State::refresh`.
//! 2. [`send`] is async I/O: it logs and emits each planned signal. The
//!    daemon calls it after the lock guard has dropped.
//!
//! Signal order is the Devices5 order the daemon has always used:
//! `DeviceAdded`, `DeviceRemoved`, `DeviceChanged`, `CapabilityDegraded`,
//! `CapabilityRestored`, `DataRateDegraded`, `DataRateRestored`.

use zbus::object_server::SignalEmitter;

use super::DevicesIface;
use crate::summary::DeviceSummary;
use crate::sysfs::manager::SnapshotDiff;

/// One D-Bus signal to emit, with owned arguments.
///
/// One variant per `org.usbeehive.Devices5` signal; the fields match the
/// signal arguments in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    /// `DeviceAdded (ss)`: a new device or port became visible.
    DeviceAdded {
        /// Summary id.
        id: String,
        /// The summary's headline, or the id when no summary matched.
        headline: String,
    },
    /// `DeviceRemoved (s)`: a device or port disappeared.
    DeviceRemoved {
        /// Summary id.
        id: String,
    },
    /// `DeviceChanged (s)`: a present device or port changed user-visible state.
    DeviceChanged {
        /// Summary id.
        id: String,
    },
    /// `CapabilityDegraded (iss)`: a port's charging diagnostic newly warns.
    CapabilityDegraded {
        /// Type-C port number.
        port: i32,
        /// Diagnostic headline, empty when the port has none.
        summary: String,
        /// Diagnostic detail, empty when the port has none.
        detail: String,
    },
    /// `CapabilityRestored (i)`: a port's charging warning cleared.
    CapabilityRestored {
        /// Type-C port number.
        port: i32,
    },
    /// `DataRateDegraded (sss)`: a device's data-rate assessment newly warns.
    DataRateDegraded {
        /// Summary id.
        id: String,
        /// Assessment headline, empty when the device has none.
        summary: String,
        /// Assessment detail, empty when the device has none.
        detail: String,
    },
    /// `DataRateRestored (s)`: a device's data-rate warning cleared.
    DataRateRestored {
        /// Summary id.
        id: String,
    },
}

/// Plan the Devices5 signals for `diff`, reading argument text from
/// `current` (the summaries of the snapshot the diff ends at).
///
/// Pure: no locking, no I/O. An empty diff plans no signal.
pub fn plan_v5(current: &[DeviceSummary], diff: &SnapshotDiff) -> Vec<Signal> {
    let by_id = |id: &str| current.iter().find(|s| s.id() == id);
    let mut signals = Vec::new();

    for id in &diff.added {
        let headline = by_id(id)
            .map(|s| s.headline.clone())
            .unwrap_or_else(|| id.clone());
        signals.push(Signal::DeviceAdded {
            id: id.clone(),
            headline,
        });
    }
    for id in &diff.removed {
        signals.push(Signal::DeviceRemoved { id: id.clone() });
    }
    for id in &diff.changed {
        signals.push(Signal::DeviceChanged { id: id.clone() });
    }
    for &port in &diff.newly_degraded {
        let (summary, detail) = current
            .iter()
            .find(|s| s.typec_port.as_ref().is_some_and(|p| p.port_number == port))
            .and_then(|s| {
                s.charging_diag
                    .as_ref()
                    .map(|d| (d.summary.clone(), d.detail.clone()))
            })
            .unwrap_or_default();
        signals.push(Signal::CapabilityDegraded {
            port,
            summary,
            detail,
        });
    }
    for &port in &diff.resolved {
        signals.push(Signal::CapabilityRestored { port });
    }
    // Data-rate warnings are keyed on the summary id, not a port number:
    // the device is typically a plain USB device behind a hub.
    for id in &diff.newly_rate_degraded {
        let (summary, detail) = by_id(id)
            .and_then(|s| {
                s.data_rate
                    .as_ref()
                    .map(|d| (d.summary.clone(), d.detail.clone()))
            })
            .unwrap_or_default();
        signals.push(Signal::DataRateDegraded {
            id: id.clone(),
            summary,
            detail,
        });
    }
    for id in &diff.rate_restored {
        signals.push(Signal::DataRateRestored { id: id.clone() });
    }
    signals
}

/// Log and emit `signals` in order on `emitter`.
///
/// A failed emission is logged and does not stop the remaining signals.
pub async fn send(emitter: &SignalEmitter<'_>, signals: &[Signal]) {
    for signal in signals {
        let (name, result) = match signal {
            Signal::DeviceAdded { id, headline } => {
                eprintln!("usbeehived: + {id} ({headline})");
                (
                    "device_added",
                    DevicesIface::device_added(emitter, id.clone(), headline.clone()).await,
                )
            }
            Signal::DeviceRemoved { id } => {
                eprintln!("usbeehived: - {id}");
                (
                    "device_removed",
                    DevicesIface::device_removed(emitter, id.clone()).await,
                )
            }
            Signal::DeviceChanged { id } => {
                eprintln!("usbeehived: ~ {id} changed");
                (
                    "device_changed",
                    DevicesIface::device_changed(emitter, id.clone()).await,
                )
            }
            Signal::CapabilityDegraded {
                port,
                summary,
                detail,
            } => {
                eprintln!("usbeehived: ! port {port} degraded — {summary}");
                (
                    "capability_degraded",
                    DevicesIface::capability_degraded(
                        emitter,
                        *port,
                        summary.clone(),
                        detail.clone(),
                    )
                    .await,
                )
            }
            Signal::CapabilityRestored { port } => {
                eprintln!("usbeehived: ✓ port {port} restored");
                (
                    "capability_restored",
                    DevicesIface::capability_restored(emitter, *port).await,
                )
            }
            Signal::DataRateDegraded {
                id,
                summary,
                detail,
            } => {
                eprintln!("usbeehived: ! {id} data rate degraded — {summary}");
                (
                    "data_rate_degraded",
                    DevicesIface::data_rate_degraded(
                        emitter,
                        id.clone(),
                        summary.clone(),
                        detail.clone(),
                    )
                    .await,
                )
            }
            Signal::DataRateRestored { id } => {
                eprintln!("usbeehived: ✓ {id} data rate restored");
                (
                    "data_rate_restored",
                    DevicesIface::data_rate_restored(emitter, id.clone()).await,
                )
            }
        };
        if let Err(e) = result {
            eprintln!("usbeehived: {name} emit failed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bos::{DataRateAssessment, DataRateVerdict};
    use crate::diagnostic::{Bottleneck, ChargingDiagnostic};
    use crate::typec::{TypeCPartner, TypeCPort};
    use crate::usb::UsbDevice;

    fn usb(bus_port: &str, product: &str) -> DeviceSummary {
        DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: bus_port.into(),
            product: product.into(),
            ..Default::default()
        })
    }

    fn typec(port_number: i32) -> DeviceSummary {
        DeviceSummary::from_typec_port(
            &TypeCPort {
                port_number,
                port_name: format!("port{port_number}"),
                partner: Some(TypeCPartner::default()),
                ..Default::default()
            },
            None,
            None,
            None,
        )
    }

    fn diag(summary: &str, detail: &str) -> ChargingDiagnostic {
        ChargingDiagnostic {
            bottleneck: Bottleneck::CableLimit,
            summary: summary.into(),
            detail: detail.into(),
            is_warning: true,
        }
    }

    fn rate(summary: &str, detail: &str) -> DataRateAssessment {
        DataRateAssessment {
            verdict: DataRateVerdict::Degraded,
            negotiated_mbps: 480,
            capable_mbps: 5000,
            functional_floor_mbps: 5000,
            capable_gen: String::new(),
            summary: summary.into(),
            detail: detail.into(),
            is_warning: true,
            culprit: crate::verdict::Culprit::Unknown,
            limiting_hub_id: None,
            companion_missing: false,
        }
    }

    fn full_diff() -> SnapshotDiff {
        SnapshotDiff {
            added: vec!["usb:1-1".into()],
            removed: vec!["usb:2-2".into()],
            changed: vec!["typec:0".into()],
            newly_degraded: vec![0],
            resolved: vec![1],
            newly_rate_degraded: vec!["usb:1-1".into()],
            rate_restored: vec!["usb:3-3".into()],
            ..Default::default()
        }
    }

    #[test]
    fn full_diff_plans_seven_signals_in_devices5_order() {
        let mut cam = usb("1-1", "Webcam");
        cam.data_rate = Some(rate("Running below its rated speed", "Linked at 480 Mbps"));
        let mut port0 = typec(0);
        port0.charging_diag = Some(diag("Cable is limiting", "Cable rated for 60W"));
        let current = vec![cam, port0];

        let signals = plan_v5(&current, &full_diff());
        assert_eq!(
            signals,
            vec![
                Signal::DeviceAdded {
                    id: "usb:1-1".into(),
                    headline: "Webcam".into(),
                },
                Signal::DeviceRemoved {
                    id: "usb:2-2".into()
                },
                Signal::DeviceChanged {
                    id: "typec:0".into()
                },
                Signal::CapabilityDegraded {
                    port: 0,
                    summary: "Cable is limiting".into(),
                    detail: "Cable rated for 60W".into(),
                },
                Signal::CapabilityRestored { port: 1 },
                Signal::DataRateDegraded {
                    id: "usb:1-1".into(),
                    summary: "Running below its rated speed".into(),
                    detail: "Linked at 480 Mbps".into(),
                },
                Signal::DataRateRestored {
                    id: "usb:3-3".into()
                },
            ]
        );
    }

    #[test]
    fn device_added_falls_back_to_the_id_without_a_summary() {
        let diff = SnapshotDiff {
            added: vec!["usb:9-9".into()],
            ..Default::default()
        };
        assert_eq!(
            plan_v5(&[usb("1-1", "Webcam")], &diff),
            vec![Signal::DeviceAdded {
                id: "usb:9-9".into(),
                headline: "usb:9-9".into(),
            }]
        );
    }

    #[test]
    fn degraded_signals_carry_empty_text_without_a_diagnostic() {
        let diff = SnapshotDiff {
            newly_degraded: vec![0, 5],
            newly_rate_degraded: vec!["usb:1-1".into(), "usb:7-7".into()],
            ..Default::default()
        };
        // Port 0 and usb:1-1 exist but carry no diagnostic; port 5 and
        // usb:7-7 do not exist at all.
        let current = vec![typec(0), usb("1-1", "Webcam")];
        let empty_port = |port| Signal::CapabilityDegraded {
            port,
            summary: String::new(),
            detail: String::new(),
        };
        let empty_rate = |id: &str| Signal::DataRateDegraded {
            id: id.into(),
            summary: String::new(),
            detail: String::new(),
        };
        assert_eq!(
            plan_v5(&current, &diff),
            vec![
                empty_port(0),
                empty_port(5),
                empty_rate("usb:1-1"),
                empty_rate("usb:7-7"),
            ]
        );
    }

    #[test]
    fn capability_degraded_reads_the_matching_port_only() {
        let mut port0 = typec(0);
        port0.charging_diag = Some(diag("port zero", "zero detail"));
        let mut port1 = typec(1);
        port1.charging_diag = Some(diag("port one", "one detail"));
        let diff = SnapshotDiff {
            newly_degraded: vec![1],
            ..Default::default()
        };
        assert_eq!(
            plan_v5(&[port0, port1], &diff),
            vec![Signal::CapabilityDegraded {
                port: 1,
                summary: "port one".into(),
                detail: "one detail".into(),
            }]
        );
    }

    #[test]
    fn empty_diff_plans_no_signal() {
        assert!(plan_v5(&[usb("1-1", "Webcam")], &SnapshotDiff::default()).is_empty());
    }
}
