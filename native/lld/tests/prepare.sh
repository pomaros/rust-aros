#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# Compiles the test programs' objects on this machine and collects them with their rlibs and the link arguments in
# WORK/lld/tests/files (flat, relative names). files/rust.args is what rustc gave its linker, one argument a line.
# Environment: WORK, AROS_RUST_SDK.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/../../common.sh"
O=$WORK/lld/tests; F=$O/files
rm -rf "$O"; mkdir -p "$F"
"$CROSSTOOLS/bin/clang" --target=aarch64-unknown-aros --sysroot="$DEVELOPER" -O2 -mcmodel=large -fno-pic -fno-pie \
    -c "$H/hello.c" -o "$F/hello-c.o"
# rustc's linker: keep the arguments and the files, then link as the SDK does
cat > "$O/keep-cc" <<K
#!/bin/sh
: > "$F/rust.args"
for a in "\$@"; do
    case \$a in
        */raw-dylibs) printf '%s\n' . >> "$F/rust.args";;
        /*.o|/*.rlib|*.rcgu.o) cp "\$a" "$F/"; basename "\$a" >> "$F/rust.args";;
        *) printf '%s\n' "\$a" >> "$F/rust.args";;
    esac
done
exec "$AROS_RUST_SDK/bin/aarch64-aros-cc" "\$@"
K
chmod +x "$O/keep-cc"
cd "$O"
"$AROS_RUST_SDK/bin/rustc" --edition 2024 --target "$AROS_RUST_SDK/share/$T.json" -Z unstable-options -O \
    -C linker="$O/keep-cc" "$H/hello.rs" -o hello-rs
ls -l "$F"; cat "$F/rust.args"
