#!/bin/sh
# SPDX-License-Identifier: MIT
# Build the wasmtime smoke test as an AROS command, OUTPUT/WasmtimeSmoke,
# against an integrate.py prefix and a crates/store.py store; nothing is run.
# usage: build.sh PREFIX STORE OUTPUT
# The command prints PASS/FAIL per check and WSMOKE_PASS when all pass.
set -eu
PREFIX=$(cd "$1" && pwd) STORE=$(cd "$2" && pwd) OUTPUT=$3
HERE=$(cd "$(dirname "$0")" && pwd)
[ -e "$OUTPUT" ] && { echo "$OUTPUT exists; give a new directory" >&2; exit 2; }
mkdir -p "$OUTPUT/target"
OUTPUT=$(cd "$OUTPUT" && pwd)
NATIVE=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["native_build"])' "$PREFIX/aros-official-rust.json")
SDK=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["sdk"])' "$NATIVE/result.json")
TOOLS=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["crosstools"])' "$NATIVE/result.json")
{
  echo '[patch.crates-io]'
  for c in libc-0.2.190 memmap2-0.9.10 rustix-1.1.6 errno-0.3.14 getrandom-0.4.3 parking_lot_core-0.9.12 \
           backtrace-0.3.76 mio-1.2.1 tempfile-3.27.0 socket2-0.6.5 tokio-1.54.1 target-lexicon-0.13.5 \
           wasmtime-48.0.10 cap-primitives-4.0.3 wasmtime-wasi-48.0.10 wasmtime-internal-fiber-48.0.10; do
    echo "${c%-*} = { path = \"$STORE/$c\" }"
  done
  echo "getrandom03 = { package = \"getrandom\", path = \"$STORE/getrandom-0.3.4\" }"
  echo "getrandom02 = { package = \"getrandom\", path = \"$STORE/getrandom-0.2.17\" }"
} > "$OUTPUT/patches.toml"
export RUSTC="$PREFIX/bin/rustc" RUSTDOC="$PREFIX/bin/rustdoc" CARGO_INCREMENTAL=0 AROS_SDK="$SDK"
export CC_aarch64_unknown_aros="$TOOLS/bin/clang" AR_aarch64_unknown_aros="$TOOLS/bin/llvm-ar"
export CFLAGS_aarch64_unknown_aros="--target=aarch64-unknown-aros --sysroot=$SDK -fno-pic -mcmodel=large -D_GNU_SOURCE -DHAVE_ENDIAN_H -Dasm=__asm__ -O2 -Wno-pointer-sign"
export CARGO_TARGET_DIR="$OUTPUT/target"
cp "$HERE/Cargo.lock" "$OUTPUT/Cargo.lock"
cd "$HERE"
"$PREFIX/bin/cargo" --config "$PREFIX/cargo-config.toml" --config "$OUTPUT/patches.toml" \
  --config "resolver.lockfile-path=\"$OUTPUT/Cargo.lock\"" build --release --locked
"$TOOLS/bin/llvm-objcopy" --strip-debug "$OUTPUT/target/aarch64-unknown-aros/release/wasmtime-smoke" "$OUTPUT/WasmtimeSmoke"
shasum -a 256 "$OUTPUT/WasmtimeSmoke"
