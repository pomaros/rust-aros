// Copyright (c) 2026 John Knipper
// SPDX-License-Identifier: MIT
// Runs the linker the way rustc does: std::process::Command with captured output and full AROS paths.
//   spawn-link LINKER DIR OUT [JOBS [ROUNDS]]     DIR holds rust.args and its files
use std::process::Command;
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (linker, dir, out) = (a[0].clone(), a[1].clone(), a[2].clone());
    let jobs: usize = a.get(3).map_or(1, |s| s.parse().unwrap());
    let rounds: usize = a.get(4).map_or(1, |s| s.parse().unwrap());
    let text = std::fs::read_to_string(format!("{dir}/rust.args")).unwrap();
    let args: Vec<String> = text
        .lines()
        .map(|l| match l {
            "." => dir.clone(),
            _ if l.ends_with(".o") || l.ends_with(".rlib") => format!("{dir}/{l}"),
            _ => l.to_string(),
        })
        .collect();
    let mut bad = 0;
    for round in 0..rounds {
        let start = Instant::now();
        let threads: Vec<_> = (0..jobs)
            .map(|j| {
                let (linker, args, out) = (linker.clone(), args.clone(), format!("{out}{j}"));
                std::thread::spawn(move || {
                    let r = Command::new(&linker).args(&args).arg("-o").arg(&out).output();
                    match r {
                        Ok(o) if o.status.success() => (0, format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))),
                        Ok(o) => (1, format!("{:?}: {}", o.status, String::from_utf8_lossy(&o.stderr))),
                        Err(e) => (1, format!("not started: {e}")),
                    }
                })
            })
            .collect();
        for t in threads {
            let (code, text) = t.join().unwrap();
            bad += code;
            if !text.is_empty() {
                println!("{text}");
            }
        }
        println!("round {round}: {jobs} link(s) in {:.0} ms", start.elapsed().as_secs_f64() * 1000.0);
    }
    println!("{bad} failed");
    std::process::exit((bad != 0) as i32);
}
