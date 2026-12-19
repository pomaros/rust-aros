# std::process on AROS

`probe.rs` is an AROS command that starts copies of itself in child modes and
checks what `std::process` gives a program: output and error capture through
pipes, input through a pipe, exit codes, missing programs (`NotFound`),
`current_dir`, the environment (set, inherited, removed, cleared), a `PATH`
changed for the child (std's search against posixc's `posix_spawnp()` on the
same value, AROS paths separated by `;`), a relative `PATH` entry taken from
the caller's directory while the child starts elsewhere, a bare name found in
`C:` with and without a changed `PATH`, `env::split_paths`/`join_paths` on
`;`, `try_wait` before and after exit, `kill` then `wait` (the child
waits for the AROS break and exits 42), four threads spawning five children
each, and the `Unsupported` errors for `pre_exec`, `process_group` and `uid`.

It prints one `[RUSTSPAWN] case=NAME result=PASS|FAIL ...` line per case and
ends with `[RUSTSPAWN] result=PASS cases=N failures=0`; the command returns 0
on success, 20 otherwise. Every wait is bounded, so a hang shows as a failed
case. Run it from a Shell in `SYS:Tests` (the PATH cases change to `SYS:`).

```sh
python3 tests/process-spawn/build.py --std-build BUILD --output NEW_DIRECTORY
python3 tests/process-spawn/build.py --install-prefix PREFIX --output NEW_DIRECTORY
```

`BUILD` is a `toolchain/build.py` output made with `--sdk`, `PREFIX` an
`integrate.py` installation. The SDK must provide `posix_spawn()` in its
`libposixc.a`. The command is `NEW_DIRECTORY/RustSpawnProbe`, mode 755:
posix_spawn() refuses a file without the execute bit.

## Results

PomAROS Hosted (Darwin AArch64, std built for the target with
`+reserve-x18`), 2026-12-19, with fd.library, posixc.library, stdc.library and
pipe-handler of an aros-core-sync build at 326fc16852 (poll(), pipe2() and the
program search rule): 28 of 28 cases pass, five runs in a row. The native M1
has not run this version yet.

On hosted, a failing posixc call does not set the program's `errno` (the same
cell, through `__stdc_geterrnoptr()`, keeps its old value), so
`io::Error::last_os_error()` reads 0 or a stale value there: the probe only
prints the errno of `kill(pid, 0)` after the child is gone. Errors that
posix_spawn() returns as its result (ENOENT, EACCES) are not affected. Because
`output()` reads non-blocking pipes until `EAGAIN`, it fails on hosted with
"os error 0" when the child is still writing as the parent drains a pipe; the
probe's children write once and exit, so its cases do not meet that window.
