#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 John Knipper
"""How std hands `.` and `..` to DOS: runs lex.rs of the std patch on the host."""
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
patch = (ROOT / 'toolchain/rust-src-aros.diff').read_text()
body = re.search(r'(?m)^\+\+\+ b/library/std/src/sys/path/aros/lex\.rs\n@@.*\n((?:\+.*\n)+)', patch).group(1)
lex = ''.join(line[1:] + '\n' for line in body.splitlines())
CASES = '''
#[test] fn dots() {
    let r = |s: &str| resolve_dots(s.as_bytes()).map(|v| String::from_utf8(v).unwrap());
    for (path, dos) in [("a/../b", "a//b"), ("../b", "/b"), ("../../b", "//b"), ("./b", "b"), (".", ""),
        ("..", "/"), ("a/.", "a"), ("a/..", "a//"), ("a/./b", "a/b"), ("DATA:x/a/../f", "DATA:x/a//f"),
        ("DATA:../f", "DATA:f"), ("DATA:./f", "DATA:f"), ("DATA:.", "DATA:"), (":a/../b", ":a//b"),
        ("/a/./b", "/a/b"), ("a//../b", "a///b"), ("a/../../b", "a///b")] {
        assert_eq!(r(path).as_deref(), Some(dos), "{path}");
    }
    for path in ["", "a", "a.b/c..d", "...", ".x/..y", "DATA:", "DATA:a//b/", "/", "a/"] {
        assert_eq!(r(path), None, "{path}");
    }
}
'''
with tempfile.TemporaryDirectory() as work:
    source, binary = Path(work, 'lex.rs'), Path(work, 'lex')
    source.write_text('#![allow(dead_code)]\n' + lex + CASES)
    subprocess.run(['rustc', '--edition', '2024', '--test', '-o', str(binary), str(source)], check=True)
    subprocess.run([str(binary)], check=True)
