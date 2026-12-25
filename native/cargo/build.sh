#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# cargo 1.101.0-nightly, the one that goes with the rustc of the SDK, for native AROS.
#   build.sh [PROFILE]    PROFILE: release (default), or quick: no LTO; "sources" only fetches and patches WORK/cargo/src
# Output: WORK/cargo/out, with the layout of the installation: bin/cargo,
#   lib/rustlib/aarch64-unknown-aros/{target.json,lib/libtest-*.rlib,lib/libgetopts-*.rlib}.
# Environment: WORK, AROS_RUST_SDK, AROS_CRATE_STORE, AROS_CORE, AROS_CURL, AROS_MBEDTLS, JOBS (4). See ../README.md.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/../common.sh"
PROFILE=${1:-release}
checkout "$WORK/cargo/src" https://github.com/rust-lang/cargo 3d7cf6e937d6127d0f49881bf689c560b36d35c4 "$H/cargo-aros.diff"
[ "$PROFILE" != sources ] || exit 0

export CFG_RELEASE=1.101.0-nightly CFG_RELEASE_CHANNEL=nightly
run_long python3 "$NATIVE/aros-cargo.py" cargo build --profile "$PROFILE" -p cargo --bin cargo -j "$JOBS"

O=$WORK/cargo/out; L=$O/lib/rustlib/$T
rm -rf "$O"; mkdir -p "$L/lib"
finish_program "$WORK/cargo/target/$T/$PROFILE/cargo" "$O/bin/cargo"
sh "$H/libtest.sh" "$L/lib"
# rustc describes its host with this file. It has to stay the one std was
# compiled with: its hash is in the metadata of the crates.
cp "$AROS_RUST_SDK/share/$T.json" "$L/target.json"
