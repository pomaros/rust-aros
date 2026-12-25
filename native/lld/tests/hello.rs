// Copyright (c) 2026 John Knipper
// SPDX-License-Identifier: MIT
use std::collections::BTreeMap;
fn main() {
    let mut m = BTreeMap::new();
    for a in std::env::args() { *m.entry(a.len()).or_insert(0) += 1; }
    println!("Hello from Rust linked on AROS: {:?}", m);
    let t = std::thread::spawn(|| (1..=100u64).sum::<u64>());
    println!("thread sum = {}", t.join().unwrap());
}
