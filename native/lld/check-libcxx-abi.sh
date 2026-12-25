#!/bin/sh
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 John Knipper
# check-libcxx-abi.sh LIBCXX.a SDK CLANG-BIN: fails when the archive was compiled against a pthread_mutex_t
# older than the SDK's. pthread_mutex_t gained `initialized` in what was tail padding, so the size is the same
# and nothing else notices: a std::shared_mutex on the heap then keeps whatever that word held.
# Compares the last byte that std::__shared_mutex_base's constructor clears in its mutex with the header's.
set -e
A=$1; SDK=$2; B=$3; T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
printf '#include <stddef.h>\n#include <pthread.h>\nunsigned want = offsetof(struct pthread_mutex, initialized) + sizeof(((struct pthread_mutex *)0)->initialized);\n' > "$T/t.c"
"$B/clang" --target=aarch64-unknown-aros --sysroot="$SDK" -isystem "$SDK/include" -S -o "$T/t.s" "$T/t.c"
WANT=$(awk '$1==".word"{print $2; exit}' "$T/t.s"); [ -n "$WANT" ] || { echo "cannot read the header's layout"; exit 1; }
A=$(cd "$(dirname "$A")" && pwd)/$(basename "$A"); ( cd "$T" && "$B/llvm-ar" x "$A" shared_mutex.cpp.obj )
"$B/llvm-objdump" -d --no-show-raw-insn --disassemble-symbols=_ZNSt3__119__shared_mutex_baseC2Ev "$T/shared_mutex.cpp.obj" > "$T/d"
WANT=$WANT python3 -B - "$T/d" "$A" <<'P'
import os, re, sys
want = int(os.environ['WANT']); done = set()
for line in open(sys.argv[1]):
    m = re.search(r'\t(str|stur|stp)\s+(.*?), \[x0(?:, #(0x[0-9a-f]+))?\]', line)
    if not m: continue
    size = {'w': 4, 'x': 8, 'q': 16, 'd': 8}[m[2][0]] * (2 if m[1] == 'stp' else 1)
    start = int(m[3] or '0', 16); done.update(range(start, start + size))
missing = [n for n in range(want - 4, want) if n not in done]
if not done: sys.exit('libcxx-abi=UNKNOWN: constructor not understood')
if missing: sys.exit(f'libcxx-abi=STALE: mutex byte {missing[0]:#x} of {want:#x} is never written: {sys.argv[2]}')
print(f'libcxx-abi=OK mutex={want:#x} {sys.argv[2]}')
P
