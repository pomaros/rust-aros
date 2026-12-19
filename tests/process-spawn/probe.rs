// Copyright (C) 2026 John KNIPPER <code@jkn.me>
// SPDX-License-Identifier: MIT
//! Guest probe for std::process on AROS (posix_spawn, waitpid, kill).
//!
//! Run without arguments it starts copies of itself in the child modes
//! below and prints one `[RUSTSPAWN] case=NAME result=PASS|FAIL` line per
//! case, then `[RUSTSPAWN] result=PASS|FAIL cases=N failures=M`. It never
//! panics on a failed check, and every wait is bounded, so one broken case
//! does not hide the others.
use std::ffi::c_int;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const SIGINT: c_int = 2;

unsafe extern "C" {
    fn signal(sig: c_int, handler: extern "C" fn(c_int)) -> usize;
    fn sigsuspend(mask: *const [u32; 4]) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn kill(pid: isize, sig: c_int) -> c_int;
}

static INTERRUPTED: AtomicBool = AtomicBool::new(false);
extern "C" fn on_sigint(_: c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

fn child(mode: &str, args: &[String]) -> i32 {
    let mut out = io::stdout();
    match (mode, args) {
        // TEXT to stdout, then exit with CODE.
        ("child-echo", [text, code]) => {
            out.write_all(text.as_bytes()).unwrap();
            out.flush().unwrap();
            code.parse().unwrap()
        }
        // TEXT to stderr.
        ("child-err", [text]) => {
            io::stderr().write_all(text.as_bytes()).unwrap();
            0
        }
        // The number of bytes on stdin up to end of file (mod 256).
        ("child-count", []) => {
            let mut data = Vec::new();
            match io::stdin().read_to_end(&mut data) {
                Ok(n) => (n % 256) as i32,
                Err(_) => 99,
            }
        }
        ("child-pwd", []) => {
            let dir = std::env::current_dir().unwrap();
            write!(out, "{}", dir.display()).unwrap();
            out.flush().unwrap();
            0
        }
        // The value of NAME, or <unset>.
        ("child-env", [name]) => {
            let value = std::env::var(name).unwrap_or_else(|_| "<unset>".into());
            write!(out, "{value}").unwrap();
            out.flush().unwrap();
            0
        }
        ("child-sleep", [ms, code]) => {
            thread::sleep(Duration::from_millis(ms.parse().unwrap()));
            code.parse().unwrap()
        }
        // Report readiness, then wait for the break kill() sends.
        ("child-break", []) => {
            unsafe { signal(SIGINT, on_sigint) };
            out.write_all(b"ready\n").unwrap();
            out.flush().unwrap();
            unsafe { close(1) };
            let none = [0u32; 4];
            let deadline = Instant::now() + Duration::from_secs(20);
            while !INTERRUPTED.load(Ordering::SeqCst) && Instant::now() < deadline {
                unsafe { sigsuspend(&none) };
            }
            if INTERRUPTED.load(Ordering::SeqCst) { 42 } else { 1 }
        }
        _ => 98,
    }
}

struct Report {
    cases: u32,
    failures: u32,
}

impl Report {
    fn case(&mut self, name: &str, pass: bool, detail: impl std::fmt::Display) {
        self.cases += 1;
        if !pass {
            self.failures += 1;
        }
        println!("[RUSTSPAWN] case={name} result={} {detail}", if pass { "PASS" } else { "FAIL" });
    }
}

/// wait() with a deadline, through try_wait(); kills the child on timeout.
fn wait_bounded(child: &mut Child, limit: Duration) -> io::Result<Option<ExitStatus>> {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn me() -> String {
    std::env::args().next().expect("argv[0]")
}

fn cmd(args: &[&str]) -> Command {
    let mut command = Command::new(me());
    command.args(args);
    command
}

/// output() through a thread, so a hang shows as a failed case.
fn output_bounded(mut command: Command) -> Result<std::process::Output, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(command.output());
    });
    match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(e)) => Err(format!("error {e} kind {:?}", e.kind())),
        Err(_) => Err("timed out".into()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 && args[1].starts_with("child-") {
        std::process::exit(child(&args[1], &args[2..]));
    }
    let mut r = Report { cases: 0, failures: 0 };
    println!("[RUSTSPAWN] self={}", me());

    // Output capture through pipes, exit code.
    match output_bounded(cmd(&["child-echo", "hello from the child", "7"])) {
        Ok(o) => r.case(
            "stdout-pipe",
            o.stdout == b"hello from the child" && o.status.code() == Some(7) && !o.status.success(),
            format_args!("stdout {:?} status {:?}", String::from_utf8_lossy(&o.stdout), o.status),
        ),
        Err(e) => r.case("stdout-pipe", false, e),
    }
    match output_bounded(cmd(&["child-err", "to stderr"])) {
        Ok(o) => r.case(
            "stderr-pipe",
            o.stderr == b"to stderr" && o.stdout.is_empty() && o.status.success(),
            format_args!("stderr {:?} stdout {:?} status {:?}",
                String::from_utf8_lossy(&o.stderr), String::from_utf8_lossy(&o.stdout), o.status),
        ),
        Err(e) => r.case("stderr-pipe", false, e),
    }
    match cmd(&["child-echo", "", "0"]).status() {
        Ok(s) => r.case("exit-success", s.success() && s.code() == Some(0), format_args!("{s:?}")),
        Err(e) => r.case("exit-success", false, e),
    }
    match cmd(&["child-echo", "", "200"]).stdout(Stdio::null()).status() {
        Ok(s) => r.case("exit-code-200", s.code() == Some(200), format_args!("{s:?} {s}")),
        Err(e) => r.case("exit-code-200", false, e),
    }

    // Input through a pipe.
    match cmd(&["child-count"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn() {
        Ok(mut c) => {
            let data = vec![b'x'; 4096 + 77];
            let written = c.stdin.take().unwrap().write_all(&data);
            let status = wait_bounded(&mut c, Duration::from_secs(20));
            r.case(
                "stdin-pipe",
                written.is_ok() && matches!(status, Ok(Some(s)) if s.code() == Some(((4096 + 77) % 256) as i32)),
                format_args!("write {written:?} status {status:?} (expected code {})", (4096 + 77) % 256),
            );
        }
        Err(e) => r.case("stdin-pipe", false, e),
    }

    // A missing program.
    for (name, program) in [("missing-absolute", "RAM:no-such-program"), ("missing-search", "no-such-program-in-path")] {
        match Command::new(program).spawn() {
            Ok(mut c) => {
                let _ = c.kill();
                r.case(name, false, "spawned");
            }
            Err(e) => r.case(name, e.kind() == ErrorKind::NotFound, format_args!("{e} kind {:?}", e.kind())),
        }
    }
    match Command::new("no-such-program-in-path").env("PATH", "RAM:no/such/dir").spawn() {
        Ok(mut c) => {
            let _ = c.kill();
            r.case("missing-changed-path", false, "spawned");
        }
        Err(e) => r.case("missing-changed-path", e.kind() == ErrorKind::NotFound,
                         format_args!("{e} kind {:?}", e.kind())),
    }

    // Current directory.
    let dir = "RAM:rust-spawn-cwd";
    let _ = std::fs::create_dir(dir);
    let mut c = cmd(&["child-pwd"]);
    c.current_dir(dir);
    match output_bounded(c) {
        Ok(o) => {
            let got = String::from_utf8_lossy(&o.stdout).into_owned();
            r.case("current-dir", got.trim_end_matches('/').ends_with("rust-spawn-cwd") && o.status.success(),
                   format_args!("child cwd {got:?} status {:?}", o.status));
        }
        Err(e) => r.case("current-dir", false, e),
    }
    let parent_cwd = std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default();
    match output_bounded(cmd(&["child-pwd"])) {
        Ok(o) => {
            let got = String::from_utf8_lossy(&o.stdout).into_owned();
            r.case("inherited-dir", got == parent_cwd, format_args!("child {got:?} parent {parent_cwd:?}"));
        }
        Err(e) => r.case("inherited-dir", false, e),
    }

    // Environment.
    let mut c = cmd(&["child-env", "RUST_SPAWN_PROBE"]);
    c.env("RUST_SPAWN_PROBE", "value-42");
    match output_bounded(c) {
        Ok(o) => r.case("env-set", o.stdout == b"value-42", format_args!("{:?}", String::from_utf8_lossy(&o.stdout))),
        Err(e) => r.case("env-set", false, e),
    }
    unsafe { std::env::set_var("RUST_SPAWN_INHERITED", "from-parent") };
    match output_bounded(cmd(&["child-env", "RUST_SPAWN_INHERITED"])) {
        Ok(o) => r.case("env-inherited", o.stdout == b"from-parent", format_args!("{:?}", String::from_utf8_lossy(&o.stdout))),
        Err(e) => r.case("env-inherited", false, e),
    }
    let mut c = cmd(&["child-env", "RUST_SPAWN_INHERITED"]);
    c.env_remove("RUST_SPAWN_INHERITED");
    match output_bounded(c) {
        Ok(o) => r.case("env-removed", o.stdout == b"<unset>", format_args!("{:?}", String::from_utf8_lossy(&o.stdout))),
        Err(e) => r.case("env-removed", false, e),
    }
    let mut c = cmd(&["child-env", "RUST_SPAWN_INHERITED"]);
    c.env_clear().env("ONLY", "1");
    match output_bounded(c) {
        Ok(o) => r.case("env-clear", o.stdout == b"<unset>", format_args!("{:?}", String::from_utf8_lossy(&o.stdout))),
        Err(e) => r.case("env-clear", false, e),
    }

    // A changed PATH is searched by std, as posixc's posix_spawnp()
    // searches the caller's: both must find (or miss) the same program.
    // PATH holds AROS paths separated by ';'; an empty entry is the current
    // directory and a relative entry is relative to the caller's.
    let file = me().rsplit(['/', ':']).next().unwrap_or_default().to_string();
    let saved_path = std::env::var_os("PATH");
    let outcome = |r: io::Result<ExitStatus>| match r {
        Ok(s) => format!("exit {:?}", s.code()),
        Err(e) => format!("{:?}", e.kind()),
    };
    let restore_path = || match &saved_path {
        Some(p) => unsafe { std::env::set_var("PATH", p) },
        None => unsafe { std::env::remove_var("PATH") },
    };
    // From SYS:, the entry "Tests" names the probe's directory.
    let saved_dir = std::env::current_dir();
    let moved = std::env::set_current_dir("SYS:").is_ok();
    for (path, expect_found) in
        [("", false), ("Tests", true), ("SYS:Tests", true), ("RAM:nowhere;SYS:Tests", true), ("RAM:nowhere", false)]
    {
        let rust = outcome(Command::new(&file).args(["child-echo", "", "3"]).env("PATH", path).status());
        unsafe { std::env::set_var("PATH", path) };
        let posixc = outcome(Command::new(&file).args(["child-echo", "", "3"]).status());
        restore_path();
        let expected = if expect_found { "exit Some(3)" } else { "NotFound" };
        r.case(&format!("path-search[{path:?}]"), moved && rust == posixc && rust == expected,
               format_args!("std search: {rust}, posix_spawnp with the caller's PATH: {posixc}, expected {expected}"));
    }
    // A relative entry names the caller's directory, not the child's.
    let rust = outcome(Command::new(&file).args(["child-echo", "", "3"]).env("PATH", "Tests")
                           .current_dir("RAM:").status());
    r.case("path-relative-caller-dir", moved && rust == "exit Some(3)",
           format_args!("PATH=Tests from SYS:, child in RAM:: {rust}"));
    // A name in no PATH entry is still found in C: (after the Shell path),
    // whether std searched a changed PATH first or posix_spawnp() did.
    let plain = outcome(Command::new("Date").stdout(Stdio::null()).status());
    let changed = outcome(Command::new("Date").env("PATH", "RAM:nowhere").stdout(Stdio::null()).status());
    r.case("path-search-c", plain == "exit Some(0)" && changed == plain,
           format_args!("Date: {plain}, with PATH=RAM:nowhere: {changed}"));
    let joined = std::env::join_paths(["SYS:Tools", "Work:bin"]).map(|p| p.into_string());
    let split: Vec<_> = std::env::split_paths("SYS:Tools;Work:bin").collect();
    r.case("path-syntax", matches!(&joined, Ok(Ok(j)) if j == "SYS:Tools;Work:bin")
               && split == [std::path::PathBuf::from("SYS:Tools"), std::path::PathBuf::from("Work:bin")],
           format_args!("join_paths {joined:?} split_paths {split:?}"));
    if let Ok(dir) = saved_dir {
        let _ = std::env::set_current_dir(dir);
    }

    // try_wait before and after exit, kill and wait after exit.
    match cmd(&["child-sleep", "400", "5"]).spawn() {
        Ok(mut c) => {
            let early = c.try_wait();
            let status = wait_bounded(&mut c, Duration::from_secs(20));
            let late = c.try_wait();
            let killed = c.kill();
            r.case(
                "try-wait",
                matches!(early, Ok(None)) && matches!(status, Ok(Some(s)) if s.code() == Some(5))
                    && matches!(late, Ok(Some(s)) if s.code() == Some(5)) && killed.is_ok(),
                format_args!("before {early:?} exit {status:?} after {late:?} kill-after-exit {killed:?}"),
            );
        }
        Err(e) => r.case("try-wait", false, e),
    }

    // kill then wait: the child waits for the AROS break and exits 42.
    match cmd(&["child-break"]).stdout(Stdio::piped()).spawn() {
        Ok(mut c) => {
            let pid = c.id() as isize;
            let mut line = String::new();
            let _ = BufReader::new(c.stdout.take().unwrap()).read_line(&mut line);
            let alive = unsafe { kill(pid, 0) };
            let killed = c.kill();
            let (tx, rx) = std::sync::mpsc::channel();
            let waiter = thread::spawn(move || {
                let status = c.wait();
                let _ = tx.send(status);
                c
            });
            let status = rx.recv_timeout(Duration::from_secs(20));
            let after = if status.is_ok() { waiter.join().ok().map(|mut c| c.kill()) } else { None };
            let gone = unsafe { kill(pid, 0) };
            let gone_errno = io::Error::last_os_error();
            r.case(
                "kill-wait",
                line == "ready\n" && alive == 0 && killed.is_ok()
                    && matches!(status, Ok(Ok(s)) if s.code() == Some(42))
                    && matches!(after, Some(Ok(()))) && gone == -1,
                format_args!("read {line:?} kill(0) before {alive} kill {killed:?} wait {status:?} \
                              kill-after-wait {after:?} kill(0) after {gone} ({gone_errno}, errno check informative on hosted)"),
            );
        }
        Err(e) => r.case("kill-wait", false, e),
    }

    // Several threads spawning at once.
    let threads: Vec<_> = (0..4)
        .map(|t| {
            thread::spawn(move || {
                let mut bad = Vec::new();
                for i in 0..5 {
                    let text = format!("t{t}-{i}");
                    let code = (t * 10 + i) as i32;
                    match cmd(&["child-echo", &text, &code.to_string()]).output() {
                        Ok(o) if o.stdout == text.as_bytes() && o.status.code() == Some(code) => {}
                        Ok(o) => bad.push(format!("{text}: {:?} {:?}", String::from_utf8_lossy(&o.stdout), o.status)),
                        Err(e) => bad.push(format!("{text}: {e}")),
                    }
                }
                bad
            })
        })
        .collect();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let bad: Vec<String> = threads.into_iter().flat_map(|h| h.join().unwrap_or_else(|_| vec!["panic".into()])).collect();
        let _ = tx.send(bad);
    });
    match rx.recv_timeout(Duration::from_secs(60)) {
        Ok(bad) => r.case("threads", bad.is_empty(), format_args!("4 threads x 5 children, failures {bad:?}")),
        Err(_) => r.case("threads", false, "timed out"),
    }

    // What posix_spawn() cannot do is a clear Unsupported error.
    let mut c = cmd(&["child-echo", "", "0"]);
    unsafe { c.pre_exec(|| Ok(())) };
    let e = c.spawn().err();
    r.case("pre-exec-unsupported", matches!(&e, Some(e) if e.kind() == ErrorKind::Unsupported), format_args!("{e:?}"));
    let e = cmd(&["child-echo", "", "0"]).process_group(0).spawn().err();
    r.case("process-group-unsupported", matches!(&e, Some(e) if e.kind() == ErrorKind::Unsupported), format_args!("{e:?}"));
    let e = cmd(&["child-echo", "", "0"]).uid(0).spawn().err();
    r.case("uid-unsupported", matches!(&e, Some(e) if e.kind() == ErrorKind::Unsupported), format_args!("{e:?}"));

    println!("[RUSTSPAWN] result={} cases={} failures={}",
             if r.failures == 0 { "PASS" } else { "FAIL" }, r.cases, r.failures);
    std::process::exit(if r.failures == 0 { 0 } else { 20 });
}
