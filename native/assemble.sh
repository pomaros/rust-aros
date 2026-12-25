#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# assemble.sh OUTPUT: the Rust installation for an AROS machine, from the results in WORK, in OUTPUT, a new directory.
# README.md describes its layout. Environment: WORK, AROS_RUST_SDK.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/common.sh"
[ $# = 1 ] || die "usage: assemble.sh OUTPUT"
OUT=$1; [ ! -e "$OUT" ] || die "$OUT exists: give a new directory"
need_file "$WORK/rustc/out/bin/rustc" "run rustc/build.sh"
need_file "$WORK/rustc/out/libexec/rust-analyzer-proc-macro-srv" "run rustc/macro-server.sh"
need_file "$WORK/cargo/out/bin/cargo" "run cargo/build.sh"
for p in ld.lld aarch64-aros-as aros-link; do need_file "$WORK/lld/out/$p" "run lld/build.sh"; done
need_file "$WORK/lld/sdk/lib/startup.o" "run lld/build.sh"

D=$OUT/lib/rustlib/$T; S=$RUST_NATIVE/sysroot/lib/rustlib
mkdir -p "$OUT/bin" "$D/bin"
cp -R "$S/$T/lib" "$D/lib"
cp -R "$WORK/cargo/out/." "$OUT/"
cp -R "$WORK/rustc/out/." "$OUT/"
cp "$RUST_NATIVE/$T.json" "$D/$T.json"
cmp "$D/$T.json" "$D/target.json" || die "cargo was built with another Rust SDK"
cp "$WORK/lld/out/aros-link" "$D/bin/aarch64-aros-cc"       # the target's linker is aarch64-aros-cc
cp "$WORK/lld/out/ld.lld" "$WORK/lld/out/aarch64-aros-as" "$D/bin/"
cp -R "$WORK/lld/sdk" "$D/sdk"
# The standard library's sources, for rust-analyzer
for d in alloc backtrace core panic_abort panic_unwind portable-simd proc_macro std std_detect stdarch test unwind; do
    mkdir -p "$OUT/lib/rustlib/src/rust/library/$d"
    rsync -a --prune-empty-dirs --include '*/' --include '*.rs' --include '*.md' --exclude '*' \
        "$S/src/rust/library/$d/" "$OUT/lib/rustlib/src/rust/library/$d/"
done
chmod 755 "$OUT"/bin/* "$OUT"/libexec/* "$D"/bin/*
du -sh "$OUT"
