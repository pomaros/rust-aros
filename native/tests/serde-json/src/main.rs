// Copyright (c) 2026 John Knipper
// SPDX-License-Identifier: MIT
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Machine { model_name: String, cores: u8, tags: Vec<String>, kind: Kind }

#[derive(Serialize, Deserialize, Debug, PartialEq)]
enum Kind { Native { generation: u32 }, Hosted }

fn main() {
    let m = Machine { model_name: "Machine d'été".into(), cores: 8, tags: vec!["m1".into(), "aros".into()], kind: Kind::Native { generation: 1 } };
    let text = serde_json::to_string_pretty(&m).unwrap();
    println!("{text}");
    assert_eq!(serde_json::from_str::<Machine>(&text).unwrap(), m);
    println!("round trip ok");
}
