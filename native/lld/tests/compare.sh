#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# On this machine: aros-link (build.sh host, with WORK/lld/sdk and the cross ld.lld) against the cross toolchain, on
# the files of prepare.sh. After llvm-objcopy --strip-debug (the cross SDK's libraries hold debug sections, those of
# WORK/lld/sdk do not) both must be the same bytes. Environment: WORK, AROS_RUST_SDK.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/../../common.sh"
X=$CROSSTOOLS/bin; L=$WORK/lld; O=$L/tests; LINK=$L/out/aros-link.host
need_file "$LINK" "run build.sh host"; need_file "$L/sdk/lib/startup.o" "run build.sh sdk"; need_file "$O/files/rust.args" "run prepare.sh"
export AROS_LINK_SDK=$L/sdk AROS_LINK_LD=$X/ld.lld
failed=0
cd "$O/files"
for t in c rust; do
    if [ $t = c ]; then set -- hello-c.o; else set -- @rust.args; fi
    "$AROS_RUST_SDK/bin/aarch64-aros-cc" "$@" -Wl,--strip-debug -o "$O/$t.cross"
    "$LINK" "$@" -Wl,--strip-debug -o "$O/$t.native"
    for k in cross native; do "$X/llvm-objcopy" --strip-debug "$O/$t.$k"; done
    if cmp "$O/$t.cross" "$O/$t.native"; then echo "$t: identical, $(wc -c < "$O/$t.native") bytes"; else echo "$t: DIFFERENT"; failed=1; fi
done

# errors: each has to fail with a message and leave no output
printf 'extern int nowhere(void); int main(void) { return nowhere(); }\n' > "$O/undef.c"
"$X/clang" --target=aarch64-unknown-aros -mcmodel=large -fno-pic -c "$O/undef.c" -o "$O/undef.o"
refused() { # NAME ARGUMENT...
    n=$1; shift; rm -f "$O/undef"
    if "$LINK" "$@" -o "$O/undef" || [ -e "$O/undef" ]; then echo "$n: NOT REFUSED"; failed=1; else echo "$n: refused"; fi
}
refused "undefined symbol" "$O/undef.o"
refused "missing input" "$O/missing.o"
refused "missing library" "$O/undef.o" -lnotthere
refused "unsupported option" -dynamiclib "$O/files/hello-c.o"
exit $failed
