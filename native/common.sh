# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# Read by the build scripts of this directory: checks their environment, and takes the paths of the cross tools and
# of the AROS SDK from the Rust SDK that toolchain/integrate.py installed.

die() { echo "$(basename "$0"): $*" >&2; exit 1; }

# need NAME TEXT: the environment variable NAME has to be set
need() { eval "[ -n \"\${$1:-}\" ]" || die "set $1: $2"; }

# need_file FILE TEXT
need_file() { [ -e "$1" ] || die "$1 is missing: $2"; }

need WORK "a directory for sources, objects and results"
need AROS_RUST_SDK "the PREFIX of toolchain/integrate.py"
need_file "$AROS_RUST_SDK/aros-official-rust.json" "AROS_RUST_SDK is not a PREFIX of toolchain/integrate.py"
mkdir -p "$WORK"; WORK=$(cd "$WORK" && pwd)
export WORK AROS_RUST_SDK
NATIVE=$(cd "$(dirname "$0")" && while [ ! -f common.sh ]; do cd ..; done && pwd)
JOBS=${JOBS:-4}
T=aarch64-unknown-aros

# RUST_NATIVE (std and the adapters), DEVELOPER (the AROS SDK), CROSSTOOLS, COLLECT (the directory of collect-aros),
# HOST_TRIPLE
SDK_PATHS=$(python3 - "$AROS_RUST_SDK/aros-official-rust.json" <<'P'
import json, pathlib, shlex, sys
manifest = json.loads(pathlib.Path(sys.argv[1]).read_text())
native = pathlib.Path(manifest["native_build"])
result = json.loads((native / "result.json").read_text())
for name in ("sdk", "crosstools", "collect_aros"):
    if not result.get(name):
        sys.exit(f"the Rust SDK was built without --{name.replace('_', '-')}")
for name, value in (("RUST_NATIVE", native), ("DEVELOPER", result["sdk"]), ("CROSSTOOLS", result["crosstools"]),
                    ("COLLECT", pathlib.Path(result["collect_aros"]).parent), ("HOST_TRIPLE", manifest["host_triple"])):
    print(f"{name}={shlex.quote(str(value))}")
P
) || die "cannot read the paths of the Rust SDK"
eval "$SDK_PATHS"

# A long build: low priority, and a Mac stays awake
run_long() { if command -v caffeinate > /dev/null; then caffeinate -s -i nice "$@"; else nice "$@"; fi; }

# check_program FILE: no undefined symbol, relocations kept
check_program() {
    U=$("$CROSSTOOLS/bin/llvm-nm" --undefined-only "$1")
    [ -z "$U" ] || die "$1 has undefined symbols: $U"
    "$CROSSTOOLS/bin/llvm-readelf" -h "$1" | grep -q 'REL (Relocatable' || die "$1 is not ET_REL"
    ls -l "$1"
}

# finish_program INPUT OUTPUT: without debug sections, and with the relocations between its own symbols applied,
# so that it loads faster
finish_program() {
    need AROS_CORE "a checkout of aros-core"
    need_file "$AROS_CORE/tools/elfresolve/elfresolve.c" "AROS_CORE needs a newer aros-core"
    [ -x "$WORK/elfresolve" ] || cc -O2 -o "$WORK/elfresolve" "$AROS_CORE/tools/elfresolve/elfresolve.c"
    mkdir -p "$(dirname "$2")"
    "$CROSSTOOLS/bin/llvm-objcopy" --strip-debug "$1" "$2.stripped"
    check_program "$2.stripped"
    "$WORK/elfresolve" "$2.stripped" "$2"
    rm "$2.stripped"; chmod 755 "$2"
}

# checkout DIR URL COMMIT PATCH|"" [PATH...]: the sources at COMMIT with PATCH applied; with PATHs, only those
checkout() {
    if [ ! -f "$1/.git/aros-ready" ]; then
        rm -rf "$1"; git init -q "$1"
        git -C "$1" remote add origin "$2"
        dir=$1 commit=$3 patch=$4; shift 4
        [ $# = 0 ] || git -C "$dir" sparse-checkout set --no-cone "$@"
        git -C "$dir" fetch -q --depth 1 --filter=blob:none origin "$commit"
        git -C "$dir" checkout -q "$commit"
        [ -z "$patch" ] || git -C "$dir" apply "$patch"
        cat ${patch:+"$patch"} < /dev/null > "$dir/.git/aros-ready"
        set -- "$dir" "" "$commit" "$patch"
    fi
    [ "$(git -C "$1" rev-parse HEAD)" = "$3" ] || die "$1 is not at $3"
    [ -z "$4" ] || cmp -s "$1/.git/aros-ready" "$4" || die "$1 has an older $(basename "$4"): remove $1"
}
