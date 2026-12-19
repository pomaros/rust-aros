# std::process on AROS

`probe.rs` is an AROS command that starts copies of itself in child modes and
checks what `std::process` gives a program: output and error capture through
pipes, input through a pipe, exit codes, missing programs (`NotFound`),
`current_dir`, the environment (set, inherited, removed, cleared), a `PATH`
changed for the child (std's search against posixc's `posix_spawnp()` on the
same value), `try_wait` before and after exit, `kill` then `wait` (the child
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
`+reserve-x18`, aros-core-sync posixc.library with `posix_spawn`), 2026-12-19:
25 of 25 cases pass. The native M1 has not run it yet.

On hosted, posixc.library keeps a private `errno` (the hosted build links
`stdc.static` into every library), so `io::Error::last_os_error()` after a
failing posixc call reads 0 there: the probe only prints the errno of
`kill(pid, 0)` after the child is gone. Errors that posix_spawn() returns as
its result (ENOENT, EACCES) are not affected. Rust programs themselves link
the shared `stdc.library` errno, not `stdc.static`.
