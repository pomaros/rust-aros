#!/bin/sh
# Copyright (c) 2026 John Knipper
# SPDX-License-Identifier: MIT
# macro-server.sh [PROFILE]: rust-analyzer-proc-macro-srv for native AROS; rust-analyzer expands procedural macros
#   with it. It needs the compiler's own crates (rustc_private). They are static on AROS, so it is built in the
#   compiler's workspace from copies of rust-analyzer's two crates, with the features of the compiler's tree switched on.
#   Output: WORK/rustc/out/libexec/rust-analyzer-proc-macro-srv. PROFILE and environment: see build.sh.
#   SOURCES_ONLY=1 stops before the build.
set -eu
H=$(cd "$(dirname "$0")" && pwd); . "$H/../common.sh"
sh "$H/build.sh" sources
checkout "$WORK/rustc/rust-analyzer" https://github.com/rust-lang/rust-analyzer 93f48034d8e96a3428438ad77da548025550bf84 ""
RA=$WORK/rustc/rust-analyzer/crates; W=$WORK/rustc/src/aros-tools
PROFILE=${1:-release}
mkdir -p "$W"
for c in proc-macro-srv proc-macro-srv-cli; do
    mkdir -p "$W/$c"; rsync -a --delete --exclude tests --exclude proc-macro-test --exclude Cargo.toml "$RA/$c/" "$W/$c/"
done
# rustc_driver is the shared library of the official compiler; here its crates are named one by one.
python3 - "$RA" "$W" <<'P'
import re, sys, pathlib
ra, w = map(pathlib.Path, sys.argv[1:])
def deps(names):
    return "".join(f'{n} = {{ path = "{p}"{x} }}\n' for n, p, x in names)
noext = ', default-features = false'
(w / "proc-macro-srv/Cargo.toml").write_text('''[package]
name = "proc-macro-srv"
version = "0.0.0"
edition = "2024"
license = "MIT OR Apache-2.0"

[lib]
doctest = false

[features]
default = ["in-rust-tree"]
in-rust-tree = []

[dependencies]
rustc-hash = "2"
''' + deps([("paths", ra / "paths", ""), ("intern", ra / "intern", ""), ("stdx", ra / "stdx", ""),
            ("span", ra / "span", noext), ("tt", ra / "tt", noext),
            ("proc-macro-api", ra / "proc-macro-api", noext + ', features = ["in-proc-macro-srv"]')]
           + [(n, f"../../compiler/{n}", "") for n in
              ("rustc_codegen_ssa", "rustc_interface", "rustc_metadata", "rustc_proc_macro", "rustc_span")]))
(w / "proc-macro-srv-cli/Cargo.toml").write_text('''[package]
name = "proc-macro-srv-cli"
version = "0.0.0"
edition = "2024"
license = "MIT OR Apache-2.0"

[lib]
doctest = false

[[bin]]
name = "rust-analyzer-proc-macro-srv"
path = "src/main.rs"

[features]
default = ["in-rust-tree"]
in-rust-tree = []

[dependencies]
clap = { version = "4.5.42", default-features = false, features = ["std"] }
proc-macro-srv = { path = "../proc-macro-srv" }
''' + deps([("proc-macro-api", ra / "proc-macro-api", noext + ', features = ["in-proc-macro-srv"]'),
            ("span", ra / "span", noext)]))
for f in w.rglob("*.rs"):
    f.write_text(re.sub(r'(#\[cfg\(feature = "in-rust-tree"\)\]\n)?extern crate rustc_driver as _;\n', "", f.read_text()))
# This compiler's bridge knows raw identifiers only: the sources of rust-analyzer are younger.
b = w / "proc-macro-srv/src/server_impl/bridge.rs"; t = b.read_text()
for old, new in (("""    let kind = match ident.kind {
        tt::IdentKind::Normal => bridge::IdentKind::Normal,
        tt::IdentKind::Raw => bridge::IdentKind::Raw,
        tt::IdentKind::ForcedKeyword => bridge::IdentKind::ForcedKeyword,
    };
    bridge::Ident { sym: ident.sym, kind, span: ident.span }
""", """    bridge::Ident { sym: ident.sym, is_raw: matches!(ident.kind, tt::IdentKind::Raw), span: ident.span }
"""), ("""    let kind = match ident.kind {
        bridge::IdentKind::Normal => tt::IdentKind::Normal,
        bridge::IdentKind::Raw => tt::IdentKind::Raw,
        bridge::IdentKind::ForcedKeyword => tt::IdentKind::ForcedKeyword,
    };
""", """    let kind = if ident.is_raw { tt::IdentKind::Raw } else { tt::IdentKind::Normal };
""")):
    assert t.count(old) == 1
    t = t.replace(old, new)
b.write_text(t)
root = w.parent / "Cargo.toml"; s = root.read_text()
if "aros-tools" not in s:
    root.write_text(s.replace('members = ["compiler/rustc"]', 'members = ["compiler/rustc", "aros-tools/proc-macro-srv-cli"]'))
P
[ -z "${SOURCES_ONLY:-}" ] || exit 0
PACKAGE=proc-macro-srv-cli exec sh "$H/build.sh" aros "$PROFILE"
