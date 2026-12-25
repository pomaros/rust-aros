#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# rustc 1.101.0-nightly with the Cranelift backend linked in, for native AROS.
#   build.sh [aros|host|sources] [PROFILE]    PROFILE: release (default), or quick: no LTO, a third of the time
#   aros      WORK/rustc/out/bin/rustc
#   host      the same compiler for this machine, WORK/rustc/rustc.host: see try.sh
#   sources   only fetches and patches the sources, in WORK/rustc/src
# Environment: WORK, AROS_RUST_SDK, AROS_CRATE_STORE, AROS_CORE, JOBS (4). See ../README.md.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/../common.sh"
COMMIT=75a75c3e0a67d3fa3d03982775f5bb0356e7b510
MODE=${1:-aros}; PROFILE=${2:-release}
case $MODE in aros|host|sources) ;; *) die "usage: build.sh [aros|host|sources] [PROFILE]";; esac

checkout "$WORK/rustc/src" https://github.com/rust-lang/rust $COMMIT "$H/rustc-aros.diff" \
    /Cargo.toml /Cargo.lock /src/version /compiler/ /library/proc_macro/ /tests/ui/attributes/doc_examples/
[ $MODE != sources ] || exit 0

# What rust-lang's bootstrap sets for the compiler crates. The version text is
# the official compiler's: it must equal the one in the metadata of the SDK's std.
export RUSTC_BOOTSTRAP=1 CFG_RELEASE=1.101.0-nightly CFG_RELEASE_CHANNEL=nightly CFG_RELEASE_NUM=1.101.0
export CFG_VERSION="1.101.0-nightly (75a75c3e0 2026-09-26)" CFG_VER_HASH=$COMMIT CFG_VER_DATE=2026-09-26 CFG_SHORT_COMMIT_HASH=75a75c3e0
export CFG_DEFAULT_CODEGEN_BACKEND=cranelift RUSTC_INSTALL_BINDIR=bin REAL_LIBRARY_PATH_VAR=PATH
[ $MODE = aros ] || T=$HOST_TRIPLE
export CFG_COMPILER_HOST_TRIPLE=$T
PACKAGE=${PACKAGE:-rustc-main}
set -- build --profile "$PROFILE" -p "$PACKAGE" -j "$JOBS"
[ $MODE = aros ] || set -- "$@" --target "$T"
run_long python3 "$NATIVE/aros-cargo.py" rustc "$@"

B=$WORK/rustc/target/$T/$PROFILE
if [ $MODE = host ]; then
    cp "$B/rustc-main" "$WORK/rustc/rustc.host"; ls -l "$WORK/rustc/rustc.host"
elif [ "$PACKAGE" = proc-macro-srv-cli ]; then      # macro-server.sh
    finish_program "$B/rust-analyzer-proc-macro-srv" "$WORK/rustc/out/libexec/rust-analyzer-proc-macro-srv"
else
    finish_program "$B/rustc-main" "$WORK/rustc/out/bin/rustc"
fi
