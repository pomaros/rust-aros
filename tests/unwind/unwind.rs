// Copyright (C) 2026 John KNIPPER <code@jkn.me>
// SPDX-License-Identifier: MIT
//! Panics that are caught: build with -Cpanic=unwind and run on AROS.
use std::panic::{catch_unwind, panic_any, resume_unwind};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

static DROPS: AtomicU32 = AtomicU32::new(0);
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        DROPS.fetch_add(1, Ordering::Relaxed);
    }
}

#[inline(never)]
fn deep(n: u32, silent: bool) -> u32 {
    let _guard = Guard;
    if n == 0 {
        if silent { resume_unwind(Box::new(7u32)) } else { panic_any(8u32) }
    }
    std::hint::black_box(deep(n - 1, silent)) + 1
}

fn main() {
    let caught = catch_unwind(|| deep(20, true)).unwrap_err();
    assert_eq!(caught.downcast_ref::<u32>(), Some(&7));
    assert_eq!(DROPS.load(Ordering::Relaxed), 21);
    let caught = catch_unwind(|| deep(3, false)).unwrap_err();
    assert_eq!(caught.downcast_ref::<u32>(), Some(&8));
    let joined = std::thread::spawn(|| { let _g = Guard; let v: Vec<u8> = vec![]; v[std::hint::black_box(3)] }).join();
    assert!(joined.is_err());
    assert_eq!(DROPS.load(Ordering::Relaxed), 26);
    let start = Instant::now();
    let threads: Vec<_> = (0..4).map(|_| std::thread::spawn(|| for _ in 0..1000 { assert!(catch_unwind(|| deep(20, true)).is_err()); })).collect();
    for t in threads { t.join().unwrap(); }
    println!("PASS unwind: {:.1} us per caught panic of 21 frames", start.elapsed().as_secs_f64() * 1e6 / 4000.0);
}
