<!-- Copyright (c) 2026 John Knipper -->
<!-- SPDX-License-Identifier: MIT -->
# The native toolchain

Rust programs compiled on the AROS machine itself, on AArch64: `rustc`, `cargo`, a linker, an assembler and
rust-analyzer's macro server. All of it is cross-compiled with the Rust SDK of this repository.

| Path | Program |
|---|---|
| `rustc/` | `rustc` 1.101.0-nightly: the commit of the official compiler in [`toolchain/`](../toolchain/README.md) (`75a75c3e0`) with `rustc-aros.diff` and the Cranelift backend linked in. `macro-server.sh` builds `rust-analyzer-proc-macro-srv` in the same workspace. |
| `cargo/` | the `cargo` of that release with `cargo-aros.diff`, and `libtest` for `cargo test` |
| `lld/` | `ld.lld` (the ELF linker of LLVM 20.1.0), `aarch64-aros-as` (LLVM's AArch64 assembler, for inline assembly) and `aros-link`, which takes the arguments of a C compiler driver for a link |
| `common.sh`, `aros-cargo.py` | what the build scripts share: the checks of their environment, and the call of the SDK's cargo |
| `all.sh`, `assemble.sh` | the whole build, and the installation directory made from its results |
| `tests/` | two Cargo projects to build on AROS: every kind of procedural macro, and `serde_json` |

The compiler builds programs with build scripts, procedural macros (derive, attribute and function-like) and inline
assembly. It has compiled and run a `serde_json` project on an Apple M1.

This compiler is patched. The cross toolchain in `toolchain/` uses the official one without changes, and both read the
same std: the version text and the target file are identical.

## Inputs

The build host needs Python 3.12, git, rsync, a C compiler, CMake and Ninja. The host of these builds is macOS
on Apple Silicon. The scripts read their inputs from the environment and stop with a message when one is missing.

| Variable | Content |
|---|---|
| `WORK` | a directory for sources, objects and results; about 10 GB for LLVM and the two Cargo builds |
| `AROS_RUST_SDK` | the `PREFIX` of `toolchain/integrate.py`. It names the AROS SDK, the cross tools and `collect-aros` it was made with, and the scripts take them from there. |
| `AROS_CRATE_STORE` | the output of `crates/store.py` |
| `AROS_CORE` | a checkout of [aros-core](https://github.com/pomaros/aros-core) that has `tools/elfresolve`; its patches in `tools/crosstools/llvm` make LLVM build for AROS |
| `AROS_LIBCXX` | the directory of a `libc++.a` of LLVM 20.1.0 for AROS, compiled with `-mcmodel=large -fno-pic` against the same AROS SDK |
| `LLVM_TARBALLS` | the directory of `llvm-20.1.0.src.tar.xz`, `lld-20.1.0.src.tar.xz` and `cmake-20.1.0.src.tar.xz` |
| `AROS_CURL` | the prefix of a static libcurl for AROS: `include/` and `lib/libcurl.a`. It uses mbedTLS, opens `bsdsocket.library` in each thread and has HTTP/1.1. |
| `AROS_MBEDTLS` | the prefix of its mbedTLS, with all of the library in `lib/libmbedtls.a` |
| `JOBS` | parallel jobs, 4 by default |

This repository does not build libc++, libcurl or mbedTLS. The sources of rustc, cargo and rust-analyzer are fetched
from GitHub at pinned commits.

## Build

```sh
python3 crates/store.py --output "$AROS_CRATE_STORE"
native/all.sh OUTPUT
```

`all.sh` runs these steps, which can also be run one by one:

| Order | Command | Result in `WORK` |
|---|---|---|
| 1 | `native/lld/build.sh` | `lld/out/{ld.lld,aarch64-aros-as,aros-link}`, `lld/sdk` |
| 2 | `native/cargo/build.sh` | `cargo/out` |
| 3 | `native/rustc/build.sh` | `rustc/out/bin/rustc` |
| 4 | `native/rustc/macro-server.sh` | `rustc/out/libexec/rust-analyzer-proc-macro-srv` |
| 5 | `native/assemble.sh OUTPUT` | the installation, in `OUTPUT` |

The profile `quick` (`native/rustc/build.sh aros quick`, `native/cargo/build.sh quick`) builds without LTO, faster and
with larger results. `sources` in place of the mode or profile only fetches and patches the sources.

`aros-cargo.py` verifies the hashes the SDK recorded before and after each build, and works on a copy of the lockfiles
kept here.

## Installation

`OUTPUT` holds about 400 MB. Copy it to any drawer of the AROS machine, keep the E bit of the programs, and add its
`bin` to the path.

```text
bin/rustc, bin/cargo
libexec/rust-analyzer-proc-macro-srv
lib/rustlib/src/rust/library/                   the sources of std, for rust-analyzer
lib/rustlib/aarch64-unknown-aros/
    aarch64-unknown-aros.json, target.json      the description of the host
    lib/                                        std, libtest
    bin/                                        aarch64-aros-cc (aros-link), ld.lld, aarch64-aros-as
    sdk/lib/                                    start files and link libraries
```

What the AROS system has to provide:

- posixc.library with `dlopen()` of modules, for procedural macros: rustc and the macro server load them;
- aros-core commit `5762f77449` or later, for programs that kill a child which has loaded a module;
- for crates from crates.io, a TCP/IP stack and the certificates in `ENV:SYS/Certificates/ca-bundle.crt`.

## rustc

- The host is described by `lib/rustlib/aarch64-unknown-aros/aarch64-unknown-aros.json`. It has to stay the file std
  was compiled with, because its hash is in the metadata of the crates.
- Panics unwind by default, where the target file says abort: `catch_unwind` and `#[should_panic]` need it.
  `-Cpanic=abort` still aborts.
- The code is not position-independent, since AROS programs have no global offset table.
- The crate store holds `unicode-ident` and `unicode-properties` under newer version numbers than their content has.
  rust-analyzer asks for those numbers, and the compiler needs one Unicode version in all its crates.
- A procedural macro is linked as a module for `dlopen()`; other shared libraries do not exist on AROS.

`rustc/build.sh host` builds the same compiler for the build host, and `rustc/try.sh FILE.rs OUTPUT` compiles a program
for AROS with it, to try the backend without compiling on AROS.

## cargo

- HTTP is libcurl on mbedTLS, with HTTP/1.1. `git` dependencies use libgit2 with the same transport, over `https` and
  `http`; there is no `ssh` and no `git://`.
- `CARGO_HOME` is `HOME:.cargo` by default.
- `rustc` is looked for beside cargo first, then on the path, unless `RUSTC` or the configuration names one.
- `PATH` is read in both of its forms: DOS paths separated by `;`, and the Unix form with `:` that posixc gives a
  program started from a Shell.
- DOS has no `.` and `..`: cargo resolves them before a path reaches the system or an environment variable.
- File locks are posixc's `flock()`.

## The linker

`aros-link` builds the link line of clang's AROS driver, then runs collect-aros's code in its own process:
`ld.lld -r` on the inputs, symbol sets and undefined symbols read from the result, and `ld.lld -r -T script` for the
program. `lld/driver/collect-aros/` is an unchanged copy of aros-core's files; `SOURCE` names the commit.
With `-shared` it links a module for `dlopen()`, which exports the names of the version script.

AROS paths (`DATA:dir/file`) and Unix paths (`/DATA/dir/file`) both work, in arguments and in `@response` files.
`-v` prints the commands, and `COLLECT_AROS_DEBUG=1` keeps the intermediate files. `-s`, `--strip-all` and
`--strip-debug` all leave out the debug sections and nothing else, because a program keeps its relocations.

| Variable | Meaning | Default |
|---|---|---|
| `AROS_LINK_SDK` | the directory whose `lib/` holds the start files and libraries | `sdk` beside the program, then beside its drawer |
| `AROS_LINK_LD` | the linker | `ld.lld` beside the program |
| `AROS_LINK_THREADS` | `--threads=` for `ld.lld` | 1, the fastest for small programs |
| `TMPDIR` | intermediate files | `T:` |

## Tests

```sh
native/lld/build.sh host
native/lld/tests/prepare.sh
native/lld/tests/compare.sh
native/lld/tests/on-aros.sh HOST
```

`compare.sh` links a C and a Rust program with `aros-link` and with the cross tools and requires the same bytes, then
checks that wrong links are refused. `on-aros.sh` links and runs them on an AROS machine reached with `ssh`.

On the AROS machine, `cargo run` in `tests/macros` prints `Été: 3 tokens / 42`, and in `tests/serde-json` it ends with `round trip ok`. `cargo build --features boom` in `tests/macros` has to fail with the
message of a panic inside a macro.

## Limits

- Cranelift is the only backend. There is no LLVM backend and no LTO, and Cranelift optimises less than LLVM.
  `ld.lld` refuses LLVM bitcode.
- AArch64 only.
- rustdoc, rustfmt, clippy and rustup are not included, so there is no `cargo doc` and there are no documentation tests.
- No `dylib` or `cdylib` crates.
- `std` reports file locking as unsupported.

## License

The files here are under the MIT License, except the copy of collect-aros (AROS Public License 1.1). The patches modify
code that keeps its own license: rustc, cargo and rust-analyzer (MIT OR Apache-2.0), and LLVM (Apache-2.0 WITH
LLVM-exception, `lld/LICENSE-LLVM.TXT`). [NOTICE](../NOTICE) lists them.
