#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# Copies WORK/lld/out and WORK/lld/sdk to RAM:lt of an AROS machine, links the C and the Rust program of prepare.sh
# there, runs them, compares both files with what this machine makes of the same inputs, and removes RAM:lt.
#   on-aros.sh HOST       HOST: the machine's name for ssh and scp
# Environment: WORK, AROS_RUST_SDK. Needs build.sh all and host, and prepare.sh.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/../../common.sh"
[ $# = 1 ] || die "usage: on-aros.sh HOST"
M=$1; L=$WORK/lld; O=$L/tests
for f in out/ld.lld out/aros-link out/aros-link.host sdk/lib/startup.o tests/files/rust.args; do need_file "$L/$f" "run build.sh all, build.sh host and prepare.sh"; done
"$AROS_RUST_SDK/bin/rustc" --edition 2024 --target "$AROS_RUST_SDK/share/$T.json" -Z unstable-options -O \
    "$H/spawn-link.rs" -o "$O/spawn-link" -C linker="$AROS_RUST_SDK/bin/aarch64-aros-cc"
ssh -n "$M" 'FailAt 500
MakeDir RAM:lt
MakeDir RAM:lt/sdk
MakeDir RAM:lt/sdk/lib' > /dev/null
scp -q "$L"/sdk/lib/* "$M:/RAM/lt/sdk/lib/"
scp -q "$L/out/ld.lld" "$L/out/aros-link" "$O"/files/* "$O/spawn-link" "$M:/RAM/lt/"
ssh -n "$M" 'FailAt 500
Stack 1000000
CD RAM:lt
C:Protect ld.lld +e
C:Protect aros-link +e
C:Protect spawn-link +e
RAM:lt/ld.lld --version
RAM:lt/aros-link hello-c.o -o hello-c
Echo "C link rc $RC"
C:Protect hello-c +e
hello-c one two
Echo "C run rc $RC"
RAM:lt/aros-link @rust.args
Echo "Rust link rc $RC"
C:Protect hello-rs +e
hello-rs one two
Echo "Rust run rc $RC"
spawn-link RAM:lt/aros-link RAM:lt RAM:lt/out 1 5
spawn-link RAM:lt/aros-link RAM:lt RAM:lt/out 4 5'
scp -q "$M:/RAM/lt/hello-c" "$O/c.aros"; scp -q "$M:/RAM/lt/hello-rs" "$O/rust.aros"
ssh -n "$M" 'Delete RAM:lt ALL QUIET'
cd "$O/files"; export AROS_LINK_SDK=$L/sdk AROS_LINK_LD=$CROSSTOOLS/bin/ld.lld
"$L/out/aros-link.host" hello-c.o -o ../c.here; "$L/out/aros-link.host" @rust.args -o ../rust.here
cmp ../c.aros ../c.here && echo "C: same bytes as here"
cmp ../rust.aros ../rust.here && echo "Rust: same bytes as here"
