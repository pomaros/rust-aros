// Copyright (c) 2026 John Knipper
// SPDX-License-Identifier: MIT
#[derive(mac::Describe)]
struct Été { _café: u32 }

#[mac::twice]
fn hello() -> u32 { 21 }

#[cfg(feature = "boom")]
mac::boom!();

fn main() {
    println!("{} / {}", Été::describe(), hello() + second_hello());
}
