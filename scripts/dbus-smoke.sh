#!/usr/bin/env bash
# Live-bus smoke test of usbeehived: both interfaces on a private session bus.
#
# Builds the daemon, starts it under its own `dbus-run-session` (so it never
# displaces a usbeehived on your real session bus), then checks with gdbus:
#   - introspecting /org/usbeehive/Devices lists org.usbeehive.Devices5 and
#     org.usbeehive.Devices6
#   - the Devices6 Generation property reaches at least 1
#   - Devices6.ListDevices and Devices5.ListDevices succeed
#   - Devices6.GetDevice on an unknown id fails with
#     org.usbeehive.Error.NoSuchDevice
#   - the Devices6 Features property lists verdict:fault (LIVE-02)
#
# The daemon reads the host's real /sys, so the script asserts shapes and
# error names, never device counts. Signal delivery needs a real hot-plug
# and is not covered here.
#
# Usage: scripts/dbus-smoke.sh    (honors CARGO_TARGET_DIR and TMPDIR)
# Prints `dbus-smoke: OK` and exits 0, or `dbus-smoke: FAIL <reason>` plus
# the daemon log and exits 1. Needs dbus-run-session and gdbus.

set -euo pipefail

if [[ -z "${USBEEHIVE_SMOKE_INNER:-}" ]]; then
    for tool in dbus-run-session gdbus cargo; do
        if ! command -v "$tool" >/dev/null 2>&1; then
            echo "dbus-smoke: FAIL $tool not found" >&2
            exit 1
        fi
    done
    export USBEEHIVE_SMOKE_INNER=1
    exec dbus-run-session -- bash "$0" "$@"
fi

DEST=org.usbeehive.Devices
OBJ=/org/usbeehive/Devices
TRIES=100

cd "$(dirname "$0")/.."

log=$(mktemp "${TMPDIR:-/tmp}/usbeehive-dbus-smoke.XXXXXX")
daemon_pid=""

cleanup() {
    if [[ -n "$daemon_pid" ]] && kill -0 "$daemon_pid" 2>/dev/null; then
        kill "$daemon_pid" 2>/dev/null || true
        wait "$daemon_pid" 2>/dev/null || true
    fi
    rm -f "$log"
}
trap cleanup EXIT

fail() {
    echo "dbus-smoke: FAIL $*" >&2
    echo "--- usbeehived log ---" >&2
    cat "$log" >&2 || true
    exit 1
}

cargo build --quiet --no-default-features --features dbus --bin usbeehived
bin="${CARGO_TARGET_DIR:-target}/debug/usbeehived"
[[ -x "$bin" ]] || fail "daemon binary not found at $bin"

"$bin" 2>"$log" &
daemon_pid=$!

# 1. Wait for the name to appear (bounded poll, 0.1 s apart).
introspection=""
for ((i = 0; i < TRIES; i++)); do
    kill -0 "$daemon_pid" 2>/dev/null || fail "daemon exited during startup"
    if introspection=$(gdbus introspect --session --dest "$DEST" --object-path "$OBJ" 2>/dev/null); then
        break
    fi
    introspection=""
    sleep 0.1
done
[[ -n "$introspection" ]] || fail "timed out waiting for $DEST on the private bus"

# 2. Both interfaces on the one path.
for iface in org.usbeehive.Devices5 org.usbeehive.Devices6; do
    grep -q "interface $iface " <<<"$introspection" || fail "introspection lacks $iface"
done

# 3. Generation reaches at least 1 once the initial enumeration ran.
generation=0
for ((i = 0; i < TRIES; i++)); do
    reply=$(gdbus call --session --dest "$DEST" --object-path "$OBJ" \
        --method org.freedesktop.DBus.Properties.Get \
        org.usbeehive.Devices6 Generation 2>/dev/null) || reply=""
    if [[ "$reply" =~ uint32\ ([0-9]+) ]]; then
        generation=${BASH_REMATCH[1]}
        ((generation >= 1)) && break
    fi
    sleep 0.1
done
((generation >= 1)) || fail "Devices6 Generation stayed at $generation"

# 4. Both ListDevices methods answer.
gdbus call --session --dest "$DEST" --object-path "$OBJ" \
    --method org.usbeehive.Devices6.ListDevices >/dev/null ||
    fail "org.usbeehive.Devices6.ListDevices failed"
gdbus call --session --dest "$DEST" --object-path "$OBJ" \
    --method org.usbeehive.Devices5.ListDevices >/dev/null ||
    fail "org.usbeehive.Devices5.ListDevices failed"

# 5. GetDevice on an unknown id is the typed error, not a generic failure.
if err=$(gdbus call --session --dest "$DEST" --object-path "$OBJ" \
    --method org.usbeehive.Devices6.GetDevice usb:no-such-device 2>&1); then
    fail "GetDevice usb:no-such-device succeeded: $err"
fi
grep -q 'org.usbeehive.Error.NoSuchDevice' <<<"$err" ||
    fail "GetDevice error is not org.usbeehive.Error.NoSuchDevice: $err"

# 6. The Devices6 Features property advertises the fault verdict family.
features=$(gdbus call --session --dest "$DEST" --object-path "$OBJ" \
    --method org.freedesktop.DBus.Properties.Get \
    org.usbeehive.Devices6 Features 2>&1) ||
    fail "Devices6 Features unreadable: $features"
grep -q "'verdict:fault'" <<<"$features" ||
    fail "Devices6 Features lacks verdict:fault: $features"

echo "dbus-smoke: OK (Devices5 + Devices6 served, Generation $generation, Features lists verdict:fault)"
