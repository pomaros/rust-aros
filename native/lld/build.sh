#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# ld.lld (LLVM 20.1.0, ELF, no LTO), aarch64-aros-as (its assembler) and aros-link for native AROS on AArch64.
#   build.sh [lld|link|sdk|host|all]      default: all, which is lld, link and sdk
#   lld    WORK/lld/out/ld.lld and aarch64-aros-as; PROGRAMS names one of them
#   link   WORK/lld/out/aros-link
#   sdk    WORK/lld/sdk/lib: the start files and link libraries aros-link gives the linker
#   host   WORK/lld/out/aros-link.host: aros-link for this machine, for tests/compare.sh
# Environment: WORK, AROS_RUST_SDK, JOBS (4); for lld also AROS_CORE, AROS_LIBCXX, LLVM_TARBALLS. See ../README.md.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/../common.sh"
L=$WORK/lld; X=$CROSSTOOLS; D=$DEVELOPER
mkdir -p "$L/out"

build_lld() {
    need AROS_CORE "a checkout of aros-core"
    need AROS_LIBCXX "the directory of libc++.a for AROS, compiled with -mcmodel=large"
    need LLVM_TARBALLS "the directory of {llvm,lld,cmake}-20.1.0.src.tar.xz"
    sh "$H/check-libcxx-abi.sh" "$AROS_LIBCXX/libc++.a" "$D" "$X/bin"
    S=$L/src
    if [ ! -f "$S/.ready" ]; then
        rm -rf "$S"; mkdir -p "$S"
        for n in llvm lld cmake; do
            mkdir "$S/$n"
            tar xf "$LLVM_TARBALLS/$n-20.1.0.src.tar.xz" --strip-components 1 -C "$S/$n" --exclude '*/test' --exclude '*/unittests'
        done
        for n in llvm lld; do ( cd "$S/$n"; patch -s -p1 < "$AROS_CORE/tools/crosstools/llvm/$n-20.1.0.src-aros.diff" ); done
        ( cd "$S"; patch -s -p1 < "$H/lld-aros-run.diff" )
        touch "$S/.ready"
    fi
    F="--target=aarch64-unknown-aros -mcmodel=large -fno-pic -fno-pie"
    export COMPILER_PATH="$COLLECT:$X/bin"
    cmake -G Ninja -S "$S/llvm" -B "$L/obj" \
        -DCMAKE_MODULE_PATH="$H/cmake" -DCMAKE_SYSTEM_NAME=AROS -DCMAKE_SYSTEM_PROCESSOR=aarch64 \
        -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_COMPILER="$X/bin/clang" -DCMAKE_CXX_COMPILER="$X/bin/clang++" \
        -DCMAKE_AR="$X/bin/llvm-ar" -DCMAKE_RANLIB="$X/bin/llvm-ranlib" -DCMAKE_SYSROOT="$D" \
        -DCMAKE_C_FLAGS="$F" -DCMAKE_CXX_FLAGS="$F" -DCMAKE_EXE_LINKER_FLAGS="$D/lib/nixmain.o -L$AROS_LIBCXX" -DLLVM_NO_DEAD_STRIP=ON \
        -DCMAKE_C_FLAGS_RELEASE="-O2 -DNDEBUG" -DCMAKE_CXX_FLAGS_RELEASE="-O2 -DNDEBUG" \
        -DCMAKE_POSITION_INDEPENDENT_CODE=OFF -DLLVM_ENABLE_PIC=OFF \
        -DLLVM_TARGETS_TO_BUILD=AArch64 -DLLVM_DEFAULT_TARGET_TRIPLE=aarch64-unknown-aros \
        -DLLVM_HOST_TRIPLE=aarch64-unknown-aros -DLLVM_TARGET_ARCH=host \
        -DLLVM_TABLEGEN="$X/bin/llvm-tblgen" -DLLVM_ENABLE_THREADS=ON \
        -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_TERMINFO=OFF \
        -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_ENABLE_LIBPFM=OFF -DLLVM_ENABLE_PLUGINS=OFF -DLLVM_ENABLE_BINDINGS=OFF \
        -DHAVE_DLOPEN=OFF -DLLVM_ENABLE_CRASH_OVERRIDES=OFF -DLLVM_ENABLE_BACKTRACES=OFF -DLLVM_ENABLE_UNWIND_TABLES=OFF \
        -DLLVM_INCLUDE_TESTS=OFF -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF -DLLVM_INCLUDE_DOCS=OFF \
        -DLLVM_BUILD_TOOLS=OFF -DLLVM_BUILD_UTILS=OFF -DLLVM_INCLUDE_UTILS=OFF -DLLVM_APPEND_VC_REV=OFF \
        -DLLVM_EXTERNAL_PROJECTS=arosld -DLLVM_EXTERNAL_AROSLD_SOURCE_DIR="$H/lld-main" -DLLD_SRC="$S/lld"
    run_long ninja -C "$L/obj" -j "$JOBS" ${PROGRAMS:-ld.lld aarch64-aros-as}
    for p in ${PROGRAMS:-ld.lld aarch64-aros-as}; do
        "$X/bin/llvm-objcopy" --strip-debug "$L/obj/bin/$p" "$L/out/$p"
        check_program "$L/out/$p"
    done
}

link_cc() { # OBJECT|"" COMPILER ARGUMENT...
    o=$1; shift
    "$@" -O2 -Wall -Wno-unused-function -Wno-unused-parameter -D_GNU_SOURCE -I"$H/driver" -I"$H/driver/collect-aros" \
        "$H/driver/aros-link.c" "$H/driver/docommand.c" "$H/driver/backend-elf64.c" "$H/driver/collect-aros/gensets.c" ${o:+"$o"}
}

build_link() {
    # nixmain.o: posixc accepts DATA:dir/file, /DATA/dir/file and ../file
    link_cc "$D/lib/nixmain.o" "$X/bin/clang" --target=aarch64-unknown-aros --sysroot="$D" -B"$COLLECT" -mcmodel=large \
        -fno-pic -fno-pie -DOBJLIBDIR='"SYS:Developer/lib"' -o "$L/aros-link.debug"
    "$X/bin/llvm-objcopy" --strip-debug "$L/aros-link.debug" "$L/out/aros-link"
    rm "$L/aros-link.debug"
    check_program "$L/out/aros-link"
}

build_host() { link_cc "" cc -DOBJLIBDIR='""' -o "$L/out/aros-link.host"; }

build_sdk() {
    M=$L/sdk
    rm -rf "$M"; mkdir -p "$M/lib"
    for o in startup dlmodule-startup cxx-startup nixmain detach static-cxx-cxa-pure-virtual; do cp "$D/lib/$o.o" "$M/lib/"; done
    # every library aros-link names, and libm
    for l in $(grep -o '"-l[a-zA-Z0-9_.][a-zA-Z0-9_.]*"' "$H/driver/aros-link.c" | sed 's/"-l//;s/"//' | sort -u) m; do
        case $l in
            aros_rs_platform|unwind) cp "$RUST_NATIVE/lib$l.a" "$M/lib/";;
            clang_rt.builtins) cp "$X/lib/clang/20/lib/$T/libclang_rt.builtins.a" "$M/lib/";;
            *) cp "$D/lib/lib$l.a" "$M/lib/";;
        esac
    done
    for a in "$M"/lib/*.a "$M"/lib/*.o; do "$X/bin/llvm-objcopy" --strip-debug "$a"; done
    ( cd "$M/lib"; shasum -a 256 * ) > "$M/SHA256SUMS"
    du -sh "$M"
}

case ${1:-all} in
    link) build_link;;
    host) build_host;;
    sdk) build_sdk;;
    lld) build_lld;;
    all) build_lld; build_link; build_sdk;;
    *) die "usage: build.sh [lld|link|sdk|host|all]";;
esac
