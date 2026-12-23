#!/usr/bin/env bash
# The pre-release gate: everything that must pass before a version bump.
#
# CI (.github/workflows/ci.yml) runs the same feature sets in parallel jobs.
# A change to the commands here needs the same change there, and the other
# way around.
#
# The format and rustdoc lines are not optional: `cargo publish` checks
# neither, and two releases (0.11.0 and 0.12.0) shipped with a red CI
# because of that.
#
# Usage: scripts/gate.sh    (needs the libudev headers and the stable and
#                            1.89 toolchains)
# Stops at the first failure; prints `gate: OK` when everything passed.

set -euo pipefail

cd "$(dirname "$0")/.."

run() {
    printf '\n==> %s\n' "$*"
    "$@"
}

run cargo fmt --all --check

run cargo clippy --all-targets -- -D warnings
run cargo clippy --all-targets --all-features -- -D warnings

run cargo test
run cargo test --no-default-features
run cargo test --all-features

# The documented daemon build without the CLI.
run cargo check --locked --no-default-features --features dbus

run env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
run env RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features

# MSRV, including the daemon's zbus family.
run cargo +1.89 build --locked --all-features

printf '\ngate: OK\n'
