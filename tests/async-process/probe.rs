// Copyright (C) 2026 John KNIPPER <code@jkn.me>
// SPDX-License-Identifier: MIT
//! async-process, async-io and polling on AROS, used the way Zed's
//! `util::command` uses `smol::process`: piped stdio read concurrently,
//! stdin written, `status().await`, `kill_on_drop`, several children at once.
//! One `[RUSTASYNC] case=NAME result=PASS|FAIL detail` line per case, then
//! `[RUSTASYNC] result=PASS|FAIL cases=N failures=M`; exit code 0 or 20.
//! The same binary is the child (first argument `child-*`).

use std::ffi::c_int;
use std::fmt::Display;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_lite::{future, AsyncReadExt, AsyncWriteExt};
use smol::process::Command;

fn me() -> String {
    std::env::args().next().unwrap_or_default()
}

fn child(mode: &str, args: &[String]) -> ! {
    match mode {
        "child-echo" => {
            print!("{}", args[0]);
            eprint!("err:{}", args[0]);
            std::process::exit(args[1].parse().unwrap_or(1));
        }
        // N bytes on stdout and on stderr, in alternating 4 KiB chunks, so
        // that a reader that drains only one pipe blocks the child.
        "child-big" => {
            let total: usize = args[0].parse().unwrap();
            let chunk = [b'o'; 4096];
            let echunk = [b'e'; 4096];
            let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
            let mut done = 0;
            while done < total {
                let n = (total - done).min(4096);
                out.write_all(&chunk[..n]).unwrap();
                out.flush().unwrap();
                err.write_all(&echunk[..n]).unwrap();
                done += n;
            }
            std::process::exit(0);
        }
        "child-count" => {
            let mut buf = Vec::new();
            std::io::stdin().read_to_end(&mut buf).unwrap();
            print!("{}", buf.len());
            std::process::exit(0);
        }
        // Waits for the AROS break (what kill() sends) for up to N seconds.
        "child-break" => {
            unsafe { signal(SIGINT, on_sigint) };
            println!("ready");
            let none = [0u32; 4];
            let deadline = Instant::now() + Duration::from_secs(args[0].parse().unwrap());
            while !INTERRUPTED.load(Ordering::SeqCst) && Instant::now() < deadline {
                unsafe { sigsuspend(&none) };
            }
            std::process::exit(if INTERRUPTED.load(Ordering::SeqCst) { 42 } else { 1 });
        }
        // Sleeps without looking at the break.
        "child-sleep" => {
            println!("ready");
            std::thread::sleep(Duration::from_secs(args[0].parse().unwrap()));
            std::process::exit(0);
        }
        _ => std::process::exit(99),
    }
}

struct Report {
    cases: u32,
    failures: u32,
}

impl Report {
    fn case(&mut self, name: &str, ok: bool, detail: impl Display) {
        self.cases += 1;
        if !ok {
            self.failures += 1;
        }
        println!("[RUSTASYNC] case={name} result={} {detail}", if ok { "PASS" } else { "FAIL" });
    }
}

/// A case that does not finish in time is a failure, not a hang.
fn bounded<T>(seconds: u64, f: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
    future::block_on(future::or(f, async {
        async_io::Timer::after(Duration::from_secs(seconds)).await;
        Err(format!("timed out after {seconds} s"))
    }))
}

fn cmd(args: &[&str]) -> Command {
    let mut c = Command::new(me());
    c.args(args);
    c
}

const SIGINT: c_int = 2;
static INTERRUPTED: AtomicBool = AtomicBool::new(false);
extern "C" fn on_sigint(_: c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

unsafe extern "C" {
    fn signal(sig: c_int, handler: extern "C" fn(c_int)) -> usize;
    fn sigsuspend(mask: *const [u32; 4]) -> c_int;
    fn kill(pid: isize, sig: c_int) -> c_int;
    fn eventfd(initval: u32, flags: c_int) -> c_int;
    fn eventfd_write(fd: c_int, value: u64) -> c_int;
    fn eventfd_read(fd: c_int, value: *mut u64) -> c_int;
    fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
}
const O_NONBLOCK: c_int = 0x800;
const O_CLOEXEC: c_int = 0x10000;

fn pipe() -> (OwnedFd, OwnedFd) {
    let mut fds = [-1; 2];
    assert_eq!(unsafe { pipe2(fds.as_mut_ptr(), O_CLOEXEC) }, 0);
    unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) }
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    if argv.len() > 1 && argv[1].starts_with("child-") {
        child(&argv[1], &argv[2..]);
    }
    println!("[RUSTASYNC] self={}", me());
    let mut r = Report { cases: 0, failures: 0 };

    // output(): both pipes and the exit status.
    let got = bounded(30, async {
        cmd(&["child-echo", "hello", "7"]).output().await.map_err(|e| e.to_string())
    });
    match got {
        Ok(o) => r.case(
            "output",
            o.stdout == b"hello" && o.stderr == b"err:hello" && o.status.code() == Some(7),
            format_args!("stdout {:?} stderr {:?} status {:?}", String::from_utf8_lossy(&o.stdout),
                         String::from_utf8_lossy(&o.stderr), o.status),
        ),
        Err(e) => r.case("output", false, e),
    }

    // Zed's language-server pattern: stdout and stderr read concurrently
    // while the child writes more than a pipe holds to each, then status.
    let size = 256 * 1024;
    let got = bounded(60, async {
        let mut child = cmd(&["child-big", &size.to_string()])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let (o, e) = future::zip(
            async {
                let mut v = Vec::new();
                out.read_to_end(&mut v).await.map(|_| v)
            },
            async {
                let mut v = Vec::new();
                err.read_to_end(&mut v).await.map(|_| v)
            },
        )
        .await;
        let status = child.status().await.map_err(|e| e.to_string())?;
        Ok((o.map_err(|e| e.to_string())?, e.map_err(|e| e.to_string())?, status))
    });
    match got {
        Ok((o, e, s)) => r.case(
            "concurrent-stdout-stderr",
            o.len() == size && e.len() == size && o.iter().all(|&b| b == b'o') && s.success(),
            format_args!("stdout {} stderr {} bytes, status {s:?}", o.len(), e.len()),
        ),
        Err(e) => r.case("concurrent-stdout-stderr", false, e),
    }

    // stdin written asynchronously, then closed; the child counts it.
    let size = 200 * 1024;
    let got = bounded(60, async {
        let mut child = cmd(&["child-count"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut stdin = child.stdin.take().unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let data = vec![b'x'; size];
        let (w, o) = future::zip(
            async move {
                let res = stdin.write_all(&data).await;
                drop(stdin);
                res
            },
            async {
                let mut s = String::new();
                stdout.read_to_string(&mut s).await.map(|_| s)
            },
        )
        .await;
        w.map_err(|e| e.to_string())?;
        let status = child.status().await.map_err(|e| e.to_string())?;
        Ok((o.map_err(|e| e.to_string())?, status))
    });
    match got {
        Ok((count, s)) => r.case("stdin-write", count == size.to_string() && s.success(),
                                 format_args!("child counted {count:?} of {size}, status {s:?}")),
        Err(e) => r.case("stdin-write", false, e),
    }

    // status().await alone, and try_status before and after.
    let got = bounded(30, async {
        let mut child = cmd(&["child-echo", "", "42"]).stdout(Stdio::null()).stderr(Stdio::null())
            .spawn().map_err(|e| e.to_string())?;
        let status = child.status().await.map_err(|e| e.to_string())?;
        let again = child.try_status().map_err(|e| e.to_string())?;
        Ok((status, again))
    });
    match got {
        Ok((s, again)) => r.case("status-await", s.code() == Some(42) && again == Some(s),
                                 format_args!("status {s:?} try_status after {again:?}")),
        Err(e) => r.case("status-await", false, e),
    }

    // kill_on_drop: the child is gone soon after its handle is dropped.
    // AROS kill() is the break: a child that waits for it is gone at once;
    // one that never looks at it keeps running (reported, not judged).
    let killed_on_drop = |mode: &'static str, limit: u64| {
        bounded(limit + 10, async move {
            let mut child = cmd(&[mode, "60"]).stdout(Stdio::piped()).kill_on_drop(true)
                .spawn().map_err(|e| e.to_string())?;
            let pid = child.id() as isize;
            let mut line = [0u8; 6];
            child.stdout.take().unwrap().read_exact(&mut line).await.map_err(|e| e.to_string())?;
            let alive = unsafe { kill(pid, 0) };
            let start = Instant::now();
            drop(child);
            loop {
                if unsafe { kill(pid, 0) } != 0 {
                    return Ok((alive, Some(start.elapsed())));
                }
                if start.elapsed() > Duration::from_secs(limit) {
                    return Ok((alive, None));
                }
                async_io::Timer::after(Duration::from_millis(20)).await;
            }
        })
    };
    match killed_on_drop("child-break", 10) {
        Ok((alive, gone)) => r.case("kill-on-drop", alive == 0 && gone.is_some(),
                                    format_args!("kill(0) before drop {alive}, gone after {gone:?}")),
        Err(e) => r.case("kill-on-drop", false, e),
    }
    match killed_on_drop("child-sleep", 3) {
        Ok((_, Some(t))) => println!("[RUSTASYNC] note: a child that ignores the break was gone after {t:?}"),
        Ok((_, None)) => println!("[RUSTASYNC] note: a child that ignores the break still runs 3 s after kill_on_drop"),
        Err(e) => println!("[RUSTASYNC] note: ignoring-child check failed: {e}"),
    }

    // Several children at once on one executor.
    let got = bounded(60, async {
        let ex = smol::Executor::new();
        let tasks: Vec<_> = (0..8)
            .map(|i| {
                ex.spawn(async move {
                    let text = format!("c{i}");
                    let o = cmd(&["child-echo", &text, &(10 + i).to_string()]).output().await
                        .map_err(|e| format!("{text}: {e}"))?;
                    if o.stdout == text.as_bytes() && o.status.code() == Some(10 + i) {
                        Ok(())
                    } else {
                        Err(format!("{text}: {:?} {:?}", String::from_utf8_lossy(&o.stdout), o.status))
                    }
                })
            })
            .collect();
        ex.run(async {
            let mut bad = Vec::new();
            for t in tasks {
                if let Err(e) = t.await {
                    bad.push(e);
                }
            }
            Ok(bad)
        })
        .await
    });
    match got {
        Ok(bad) => r.case("many-children", bad.is_empty(), format_args!("8 children, failures {bad:?}")),
        Err(e) => r.case("many-children", false, e),
    }

    // polling: a pipe read end and the poller's own notification.
    let (rd, wr) = pipe();
    let wr = std::fs::File::from(wr);
    let poller = std::sync::Arc::new(polling::Poller::new().unwrap());
    unsafe { poller.add(rd.as_raw_fd(), polling::Event::readable(1)).unwrap() };
    let mut events = polling::Events::new();
    let idle = poller.wait(&mut events, Some(Duration::from_millis(50))).unwrap();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        (&wr).write_all(b"p").unwrap();
        wr
    });
    events.clear();
    let start = Instant::now();
    let n = poller.wait(&mut events, Some(Duration::from_secs(5))).unwrap();
    let waited = start.elapsed();
    let readable = events.iter().any(|e| e.key == 1 && e.readable);
    let wr = writer.join().unwrap();
    let mut byte = [0u8; 1];
    let drained = std::fs::File::from(rd.try_clone().unwrap()).read(&mut byte).unwrap_or(0);
    // Re-arm (polling is oneshot), then only the notification may wake us.
    poller.modify(&rd, polling::Event::readable(1)).unwrap();
    let p2 = poller.clone();
    let notifier = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        p2.notify().unwrap();
    });
    events.clear();
    let nstart = Instant::now();
    let woken = poller.wait(&mut events, Some(Duration::from_secs(5))).unwrap();
    let wake_time = nstart.elapsed();
    notifier.join().unwrap();
    r.case(
        "polling-pipe-notify",
        idle == 0 && n == 1 && readable && drained == 1 && woken == 0
            && wake_time >= Duration::from_millis(40) && wake_time < Duration::from_secs(2),
        format_args!("idle {idle}, pipe event {n} readable {readable} after {waited:?}, \
                      notify woke with {woken} events in {wake_time:?}"),
    );
    poller.delete(&rd).unwrap();
    drop(wr);

    // async-io: a pipe and an eventfd as Async sources.
    let got = bounded(20, async {
        let (rd, wr) = pipe();
        let mut reader = async_io::Async::new(std::fs::File::from(rd)).map_err(|e| e.to_string())?;
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            let mut w = std::fs::File::from(wr);
            w.write_all(b"async-io").unwrap();
        });
        let mut got = Vec::new();
        reader.read_to_end(&mut got).await.map_err(|e| e.to_string())?;
        writer.join().unwrap();
        Ok(got)
    });
    match got {
        Ok(v) => r.case("async-io-pipe", v == b"async-io", format_args!("{:?}", String::from_utf8_lossy(&v))),
        Err(e) => r.case("async-io-pipe", false, e),
    }
    let got = bounded(20, async {
        let fd = unsafe { eventfd(0, O_NONBLOCK | O_CLOEXEC) };
        if fd < 0 {
            return Err("eventfd() failed".to_string());
        }
        let source = async_io::Async::new(unsafe { OwnedFd::from_raw_fd(fd) }).map_err(|e| e.to_string())?;
        let raw = source.as_raw_fd();
        let poster = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            unsafe { eventfd_write(raw, 3) }
        });
        let start = Instant::now();
        source.readable().await.map_err(|e| e.to_string())?;
        let waited = start.elapsed();
        let mut value = 0u64;
        let read = unsafe { eventfd_read(raw, &mut value) };
        Ok((poster.join().unwrap(), read, value, waited))
    });
    match got {
        Ok((w, rd, v, waited)) => r.case("async-io-eventfd", w == 0 && rd == 0 && v == 3,
                                         format_args!("write {w} read {rd} value {v} after {waited:?}")),
        Err(e) => r.case("async-io-eventfd", false, e),
    }

    let start = Instant::now();
    future::block_on(async_io::Timer::after(Duration::from_millis(100)));
    let slept = start.elapsed();
    r.case("async-io-timer", slept >= Duration::from_millis(100) && slept < Duration::from_secs(2),
           format_args!("100 ms timer took {slept:?}"));

    println!("[RUSTASYNC] result={} cases={} failures={}",
             if r.failures == 0 { "PASS" } else { "FAIL" }, r.cases, r.failures);
    std::process::exit(if r.failures == 0 { 0 } else { 20 });
}
