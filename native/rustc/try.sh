#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# try.sh FILE.rs OUTPUT [RUSTC-ARGUMENT...]: compiles a program for AROS on this machine with the compiler of
# "build.sh host" (or $RUSTC_HOST) and the std and linker of the Rust SDK. Environment: WORK, AROS_RUST_SDK.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/../common.sh"
[ $# -ge 2 ] || die "usage: try.sh FILE.rs OUTPUT [RUSTC-ARGUMENT...]"
C=${RUSTC_HOST:-$WORK/rustc/rustc.host}; F=$1; O=$2; shift 2
need_file "$C" "run build.sh host"
exec "$C" --sysroot "$RUST_NATIVE/sysroot" --target "$AROS_RUST_SDK/share/$T.json" -Zunstable-options \
    -Clinker="$AROS_RUST_SDK/bin/aarch64-aros-cc" -Lnative="$DEVELOPER/lib" --edition 2024 "$F" -o "$O" "$@"
