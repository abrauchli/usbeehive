# Roadmap

Future enhancements under consideration. Entries here are specced but
**not committed** — each needs a go/no-go decision before implementation.
Decided work is tracked in `.planning/` and shipped work in `CHANGELOG.md`.

## Undecided

### Link-speed memory (per-device best-seen speed)

**Status:** undecided · specced 2026-06-10

**Motivation.** A USB 3.x device on a USB 2.0-only cable re-presents
itself with USB 2.x descriptors — a single sysfs snapshot contains
nothing to flag. Verified live with a Pixel 7 (10 Gbps over C-to-C,
480 Mbps over two different A-to-C cables, identical descriptors on
both): the only evidence of degradation exists *across time*. The
daemon is long-running and had seen the same serial link at 10 Gbps
minutes earlier; it just doesn't remember. This is the strongest
"wrong cable/port" signal the app could produce — squarely the
project's headline purpose.

**Design sketch.**

- In-memory map in the daemon (likely `SysfsManager`):
  `VID:PID + serial → best link speed seen (Mbps)`. Track only
  devices with a non-empty serial to avoid collisions. No
  persistence in v1 — a live cable swap is the headline use case;
  across-reboot memory (XDG state dir) is a possible v2.
- On enumeration below the best-seen speed, emit an additive
  property on the USB device entry:
  `usb.link_speed_drop = "<best-seen speed label>"` (e.g.
  `"10 Gbps"`).
- CLI: yellow hint line, e.g.
  `Linked at 480 Mbps — this device previously reached 10 Gbps`.
- Wording must stay a neutral hint, never "bad cable": a drop is
  equally caused by a 2.0-only hub/port on the host side.

**Wire impact.** None — additive `properties` key under the
documented org.usbeehive.Devices5 conventions.

**usbee impact.** Label-table entry for `usb.link_speed_drop`
(+ pot entry, CHANGELOG). Later candidate for the existing
notification machinery (port-degradation notifier), but v1 is a
popover row only.

**Open questions.**

- Eviction: unbounded map is fine for a laptop's device population,
  but should hot-unplug clear entries, or is "best ever this
  daemon-lifetime" the right semantic? (Leaning: keep for daemon
  lifetime; that's what makes the cable-swap case work.)
- Should the CLI one-shot mode (`--list`) share the memory? It runs
  a fresh process per invocation, so it would only benefit if the
  daemon is queried over D-Bus instead of reading sysfs directly.
- Speed regression vs. deliberate slow link (user plugs into a 2.0
  hub on purpose): acceptable as a hint, or does it need a per-device
  mute like port notifications have in usbee?

**Rejected alternatives** (from the 2026-06-10 cable experiment):

- Detecting capability from descriptors on a 2.0 link — impossible;
  the device legitimately re-presents itself as USB 2.x.
- Grading A-to-C cables beyond data wiring — BC 1.2 / charging
  current quality is invisible in sysfs; 2.0-only A-to-C cables of
  different build quality are protocol-indistinguishable.

### HDMI cable check from SCDC (link lock and error counters)

**Status:** undecided · specced 2026-12-10

**Motivation.** The `display` verdict never names the cable because
nothing unprivileged proves it. HDMI 2.0 sinks expose SCDC (Status
and Control Data Channel, I2C address 0x54 on the connector's DDC bus)
with per-channel lock flags and character error counters, which is
direct evidence of the cable's signal quality. Verified live
2026-12-10 on an i915 laptop (Tiger Lake, native HDMI 2.0) with a
Samsung 4K monitor on `card1-HDMI-A-1`, same cable throughout:

| Mode | TMDS clock | Scrambling | Lock `0x40` | Errors ch0 / ch1 / ch2 |
|---|---|---|---|---|
| 3840×2160 at 30 Hz | 297 MHz | off | `0x0f` (all locked) | 0 / 0 / 0 |
| 3840×2160 at 60 Hz | 594 MHz | on | `0x03` (ch1, ch2 unlocked) | 0 / saturated / saturated |
| 4096×2160 at 60 Hz | 594 MHz | on | `0x03` | 0 / saturated / saturated |

The counters clear on read: a second read milliseconds later already
held ~300–350 errors on ch1 and ch2, and every block's checksum was
valid. Read alone, that is the signature of a cable not rated Premium
High Speed. **But the picture was clean:** at 3840×2160 at 60 Hz (later
with HDR on) the user saw no sparkles or dropouts, while SCDC kept
reporting ch1 and ch2 unlocked with saturated counters. A sink cannot
show a full-color picture with two TMDS channels truly unlocked, so
this sink's SCDC status and CED are not trustworthy: the cable was
never proven bad. Any verdict built on SCDC must survive sinks like
this one.

**Design sketch.**

- Reader: the DDC bus from `/sys/class/drm/cardN-HDMI-A-M/ddc`
  (`-> i2c-K`), then `/dev/i2c-K` with one combined `I2C_RDWR`
  transaction per read (offset write + read). Separate `write()` +
  `read()` returned garbage through i915's gmbus. Read `0x01` (sink
  version, must be ≥1), `0x20`–`0x21` (TMDS config: scrambling, clock
  ratio; scrambler status), `0x40` (bit0 clock detected, bits1–3
  ch0–ch2 locked), `0x50`–`0x56` (CED: per channel 15-bit count with
  bit15 valid, then checksum). Read twice a short interval apart and
  use the second read (the first holds an unknown accumulation window).
- Access: `/dev/i2c-*` needs the `i2c-dev` module and root or an
  `i2c` group ACL. The daemon runs on the session bus without root,
  so this is an opt-in path: a privileged one-shot (`usbeehive
  --deep` under sudo/pkexec) or a udev rule granting the seat user
  access to DDC buses of connected HDMI connectors only.
- Only meaningful when the sink has SCDC and the link runs above
  340 MHz (scrambling on). Below that, report nothing new: a clean
  read at 297 MHz says nothing about the cable's 594 MHz capability.
- New `display` verdict, e.g. `cable_limit` (culprit `cable`), raised
  only when the clock is detected and a channel is unlocked or its
  valid error count is non-zero across two reads. Wording: "This
  cable can't carry 3840×2160 at 60 Hz cleanly: two of its three data
  channels drop out. Use a Premium High Speed HDMI cable, or 30 Hz."
  The 2026-12-10 sink shows this rule alone would blame a working
  cable: it needs a plausibility gate first, e.g. treat "channels
  unlocked" as impossible while the source reports an active pipe (a
  lying sink, so read as unknown); require the same sink to read
  clean on a known-good cable before trusting its counters; or only
  hedge ("the monitor reports signal errors") and never name the
  cable from SCDC alone. Validate on several sinks before shipping.
- DP analog (same opt-in path, separate entry if pursued): i915
  debugfs `port_clock`/`lane_count` against `i915_dp_max_link_rate`/
  `i915_dp_max_lane_count`, or DPCD over `/dev/drm_dp_aux*`; trained
  below both ends' maximum means the link fell back.

**Wire impact.** Additive verdict code and facts (`scdc_locked`,
`scdc_errors_ch0..2`) under Devices6; none when the read is absent.

**Open questions.**

- Is SCDC status trustworthy on enough sinks to be worth it? The one
  sink tested reports two channels unlocked under a clean picture. If
  most consumer sinks misreport, drop the entry.
- `--deep` one-shot vs. a udev ACL: the ACL exposes raw I2C (EDID
  writes, monitor DDC/CI) to the user; scope it to read-only use?
- Safety of DDC reads while the compositor drives the link: the
  kernel serializes the adapter, and no issue was seen, but i915-only
  so far; check amdgpu and nouveau before shipping.
- HDMI 2.1 FRL links use other SCDC registers (`0x40` bit layout and
  FRL lane CED at `0x50`+ differ): skip or decode separately.
- Sinks behind DP-to-HDMI converters (LSPCON, dongles) may not pass
  SCDC through; they must read as unknown, never as clean.
