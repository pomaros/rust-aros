#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Write src/smoke.wasm, the test module, assembled by hand (no wat parser):

    (import "host" "yield" (func))           ;; async host function
    (memory (export "mem") 1 4)
    (func (export "load") (param i32) (result i32) local.get 0 i32.load)
    (func (export "grow") (param i32) (result i32) local.get 0 memory.grow)
    (func (export "run") (param i32) (result i32) call 0 local.get 0 i32.const 1 i32.add)
    (func (export "spin") loop br 0 end)
"""
from pathlib import Path


def leb(n):
    out = bytearray()
    while True:
        b, n = n & 0x7f, n >> 7
        out.append(b | 0x80 if n else b)
        if not n:
            return bytes(out)


def name(s): return leb(len(s)) + s.encode()
def vec(items): return leb(len(items)) + b''.join(items)
def section(i, body): return bytes([i]) + leb(len(body)) + body
def body(code): return leb(len(code) + 1) + b'\x00' + code


types = vec([b'\x60\x01\x7f\x01\x7f', b'\x60\x00\x00'])
imports = vec([name('host') + name('yield') + b'\x00' + leb(1)])
funcs = vec([leb(0), leb(0), leb(0), leb(1)])
memory = vec([b'\x01\x01\x04'])
exports = vec([name('mem') + b'\x02\x00', name('load') + b'\x00\x01', name('grow') + b'\x00\x02',
               name('run') + b'\x00\x03', name('spin') + b'\x00\x04'])
code = vec([body(b'\x20\x00\x28\x02\x00\x0b'), body(b'\x20\x00\x40\x00\x0b'),
            body(b'\x10\x00\x20\x00\x41\x01\x6a\x0b'), body(b'\x03\x40\x0c\x00\x0b\x0b')])
module = (b'\x00asm\x01\x00\x00\x00' + section(1, types) + section(2, imports) + section(3, funcs)
          + section(5, memory) + section(7, exports) + section(10, code))
(Path(__file__).resolve().parent / 'src/smoke.wasm').write_bytes(module)
