# async-process, async-io and polling on AROS

`probe.rs` is an AROS command that uses `smol::process` (async-process) the
way Zed's `util::command` does: `output()`, stdout and stderr read
concurrently while the child writes 256 KiB to each (more than a pipe holds),
200 KiB written to stdin while stdout is read, `status().await` and
`try_status`, `kill_on_drop` with a child that waits for the AROS break, and
eight children at once on one executor. It also checks `polling` on a pipe and
on the poller's own notification, `async-io` on a pipe and on an `eventfd()`,
and an `async-io` timer. A last line reports, without judging it, whether a
child that never looks at the break survives `kill_on_drop`.

It prints one `[RUSTASYNC] case=NAME result=PASS|FAIL ...` line per case and
ends with `[RUSTASYNC] result=PASS cases=N failures=0`; the command returns 0
on success, 20 otherwise. Every case is bounded by a timer.

```sh
python3 crates/store.py --output STORE --cargo-cache ~/.cargo/registry/cache/index.crates.io-*
python3 tests/async-process/build.py --std-build BUILD --store STORE --output NEW_DIRECTORY
```

`BUILD` is a `toolchain/build.py` output made with `--sdk` (or use
`--install-prefix PREFIX`). async-process (Zed's fork, rev `0b6d6713`), rustix
1.1.6, errno 0.3.14 and libc 0.2.190 come from the store; smol 2.0.2,
async-io 2.6.0, polling 3.11.0 and the rest from the local Cargo registry,
offline. The SDK must provide `poll()`, `pipe2()`, `eventfd()` and
`pidfd_open()` in its `libposixc.a`. The command is
`NEW_DIRECTORY/RustAsyncProbe`.

On AROS, async-process waits on a pidfd for every child (its "wait" backend,
as on Linux); the SIGCHLD backend and `async-signal` are not built. polling
and async-io need no AROS change: polling takes its `poll()` backend and a
`pipe2()` notification pipe, async-io sets `O_NONBLOCK` with `fcntl()`.

## Results

PomAROS Hosted (Darwin AArch64), 2026-12-19, aros-core-sync build at
326fc16852: polling, the `eventfd()` source and the timer pass; every process
case and the `async-io` pipe case fail with "os error 0", for two C-library
reasons:

- On hosted, a failing posixc call does not set the program's `errno`, so
  `EAGAIN` from a non-blocking read is lost (see
  [`process-spawn`](../process-spawn/README.md)).
- `fcntl(F_SETFL, O_NONBLOCK)` on a pidfd fails, and async-io sets that flag
  on every source.

With a hosted-only link-time aid that supplies `EAGAIN` for `read()`/`write()`
on a non-ready non-blocking descriptor, and the pidfd opened with
`PIDFD_NONBLOCK`, all 10 cases pass twice in a row; a child that ignores the
break still runs 3 s after `kill_on_drop`. The native M1 has not run it yet.
