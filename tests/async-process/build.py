#!/usr/bin/env python3
# Copyright (C) 2026 John KNIPPER <code@jkn.me>
# SPDX-License-Identifier: MIT
"""Build the async-process/async-io/polling probe as an AROS command.

    build.py --std-build BUILD --store STORE --output NEW_DIRECTORY
    build.py --install-prefix PREFIX --store STORE --output NEW_DIRECTORY

BUILD is a toolchain/build.py output made with --sdk (it holds the linker
driver and cargo-config.toml); PREFIX an integrate.py installation; STORE a
crates/store.py output, whose async-process, rustix, errno and libc replace the
crates.io ones. Other crates come from the local Cargo registry (offline).
The command is OUTPUT/RustAsyncProbe; nothing is run.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys

HERE = Path(__file__).resolve().parent


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument('--std-build', type=Path)
    source.add_argument('--install-prefix', type=Path)
    parser.add_argument('--store', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    if output.exists():
        parser.error('output must be a new directory')
    env = {k: v for k, v in os.environ.items() if not k.startswith('CARGO_') and k not in
           ('RUSTFLAGS', 'RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER', 'RUSTC_BOOTSTRAP')}
    if args.std_build:
        build = args.std_build.resolve()
        result = json.loads((build / 'result.json').read_text())
        if result.get('native_link') != 'PASS':
            parser.error('the std build must have been made with --sdk')
        # The wrapper is "exec COMPILER --sysroot ..."; Cargo sits beside it.
        compiler = Path((build / 'rustc').read_text().split()[2].strip("'"))
        cargo = str(compiler.parent / 'cargo')
        config = build / 'cargo-config.toml'
        env['RUSTC'] = str(build / 'rustc')
        target = ['--target', str(build / 'aarch64-unknown-aros.json'), '-Zjson-target-spec']
        tools = Path(result['crosstools']) / 'bin'
    else:
        prefix = args.install_prefix.resolve()
        cargo = str(prefix / 'bin/cargo')
        config = prefix / 'cargo-config.toml'
        env['RUSTC'] = str(prefix / 'bin/rustc')
        target = []
        manifest = json.loads((prefix / 'aros-official-rust.json').read_text())
        tools = next(Path(p).parent for p in manifest['inputs'] if p.endswith('/bin/clang'))
    output.mkdir(parents=True)
    (output / 'src').mkdir()
    store = args.store.resolve()
    (output / 'Cargo.toml').write_text(
        '[package]\nname="rust-async-probe"\nversion="0.1.0"\nedition="2024"\n'
        '[workspace]\n[profile.dev]\npanic="abort"\n'
        '[dependencies]\nsmol="=2.0.2"\nasync-process="=2.5.0"\nasync-io="=2.6.0"\n'
        'polling="=3.11.0"\nfutures-lite="2"\n'
        # errno is rustix's; the AROS one is the store's 0.3.14.
        'errno="=0.3.14"\n'
        '[patch.crates-io]\n'
        f'async-process={{path="{store}/async-process-0b6d6713570a"}}\n'
        f'rustix={{path="{store}/rustix-1.1.6"}}\n'
        f'libc={{path="{store}/libc-0.2.190"}}\n'
        f'errno={{path="{store}/errno-0.3.14"}}\n')
    shutil.copyfile(HERE / 'probe.rs', output / 'src/main.rs')
    # A private Cargo home that reads the user's registry (offline).
    home = output / 'cargo-home'
    home.mkdir()
    registry = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo')) / 'registry'
    (home / 'registry').symlink_to(registry)
    env.update(CARGO_HOME=str(home), CARGO_TARGET_DIR=str(output / 'target'),
               CARGO_INCREMENTAL='0')
    command = [cargo, '--config', str(config), 'build', '--offline',
               '--manifest-path', str(output / 'Cargo.toml'), *target]
    (output / 'build-command.json').write_text(json.dumps(command, indent=2) + '\n')
    result = subprocess.run(command, cwd=output, env=env, text=True,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    (output / 'build.log').write_text(result.stdout)
    if result.returncode:
        sys.exit(result.stdout[-6000:])
    built = output / 'target/aarch64-unknown-aros/debug/rust-async-probe'
    data = built.read_bytes()
    if (data[:6] != b'\x7fELF\x02\x01' or data[7] != 15 or
            struct.unpack_from('<HH', data, 16) != (1, 183)):
        sys.exit('the probe is not an AROS AArch64 ELF ET_REL')
    undefined = subprocess.run([str(tools / 'llvm-nm'), '--undefined-only', str(built)],
                               check=True, capture_output=True, text=True).stdout
    if undefined.strip():
        sys.exit('the probe has undefined symbols:\n' + undefined)
    binary = output / 'RustAsyncProbe'
    shutil.copyfile(built, binary)
    # posix_spawn() refuses a file without the AROS execute bit (EACCES).
    binary.chmod(0o755)
    print(json.dumps({'probe': str(binary), 'sha256': hashlib.sha256(binary.read_bytes()).hexdigest(),
                      'runtime': 'UNTESTED'}, indent=2))


if __name__ == '__main__':
    main()
