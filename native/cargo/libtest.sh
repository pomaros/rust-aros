#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# The `test` crate (libtest) for native AROS, compiled against the std of the
# Rust SDK, which does not have it: `cargo test` links it into every test program.
#   libtest.sh OUTPUT-DIR     writes libgetopts-*.rlib and libtest-*.rlib
# They go beside the std rlibs, in lib/rustlib/aarch64-unknown-aros/lib. Environment: WORK, AROS_RUST_SDK.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/../common.sh"
[ $# = 1 ] || die "usage: libtest.sh OUTPUT-DIR"
O=$1; mkdir -p "$O"
LIB=$RUST_NATIVE/sysroot/lib/rustlib/src/rust/library
# The hash of the std rlib ties the two crates to the std they were compiled against.
TAG=$(basename "$(ls "$RUST_NATIVE/sysroot/lib/rustlib/$T"/lib/libstd-*.rlib)" .rlib); TAG=${TAG#libstd-}
export RUSTC_BOOTSTRAP=1
one() { # NAME EDITION SOURCE ...
    n=$1; e=$2; s=$3; shift 3
    "$AROS_RUST_SDK/bin/rustc" --crate-name "$n" --edition "$e" "$s" --crate-type rlib \
        --target "$AROS_RUST_SDK/share/$T.json" -Zunstable-options -Zforce-unstable-if-unmarked \
        -Copt-level=3 -Cpanic=unwind -Cembed-bitcode=no -Cmetadata="aros-$TAG" -Cextra-filename="-$TAG" \
        --cap-lints allow --remap-path-prefix "$LIB=/rustc/library" --out-dir "$O" -L dependency="$O" "$@"
}
one getopts 2021 "$LIB/vendor/getopts-0.2.24/src/lib.rs"
one test 2024 "$LIB/test/src/lib.rs" --cfg enable_unstable_features --extern libc --extern getopts="$O/libgetopts-$TAG.rlib"
ls -l "$O"
