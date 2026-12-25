#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# all.sh OUTPUT: builds the linker, cargo, rustc and the macro server, and assembles the installation in OUTPUT, a new
# directory. Environment: every variable of README.md.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/common.sh"
[ $# = 1 ] || die "usage: all.sh OUTPUT"
[ ! -e "$1" ] || die "$1 exists: give a new directory"
sh "$H/lld/build.sh" all
sh "$H/cargo/build.sh" release
sh "$H/rustc/build.sh" aros release
sh "$H/rustc/macro-server.sh" release
sh "$H/assemble.sh" "$1"
