// SPDX-License-Identifier: MIT
// Copyright (c) 2026 John Knipper
//! Accented file names and `..` through std, on AROS: exits with the number of failures.
use std::{ffi::OsStr, fs, os::unix::ffi::OsStrExt, path::Path, process};
fn main() {
    let base = Path::new("RAM:names-probe");
    let _ = fs::remove_dir_all(base);
    let mut bad = 0;
    let mut check = |what: &str, ok: bool| { println!("{} {what}", if ok { "ok " } else { "BAD" }); bad += !ok as i32; };
    fs::create_dir_all(base.join("été/dedans")).unwrap();
    fs::write(base.join("été/café.txt"), "crème").unwrap();
    let names: Vec<String> = fs::read_dir(base.join("été")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    check(&format!("listing {names:?}"), names.contains(&"café.txt".into()));
    check("read back", fs::read_to_string(base.join("été/café.txt")).ok().as_deref() == Some("crème"));
    check("..", fs::read_to_string(base.join("été/dedans/../café.txt")).ok().as_deref() == Some("crème"));
    check(". and .. twice", fs::read_to_string(base.join("./été/dedans/../../été/café.txt")).ok().as_deref() == Some("crème"));
    // The name as DOS programs write it, on a volume that stores what it is given.
    fs::write(base.join(OsStr::from_bytes(b"dos\xe9")), "").unwrap();
    let dos: Vec<_> = fs::read_dir(base).unwrap().map(|e| e.unwrap().file_name()).collect();
    check(&format!("a DOS name reads as UTF-8 {dos:?}"), dos.contains(&"dosé".into()));
    std::env::set_current_dir(base.join("été/dedans")).unwrap();
    check("relative ..", fs::read_to_string("../café.txt").ok().as_deref() == Some("crème"));
    check("rename", fs::rename("../café.txt", "../thé.txt").is_ok() && Path::new("../thé.txt").exists() && !Path::new("../café.txt").exists());
    let c = fs::canonicalize("../thé.txt"); check(&format!("canonicalize {c:?}"), c.is_ok_and(|p| p.to_str().unwrap().ends_with("thé.txt")));
    std::env::set_current_dir("RAM:").unwrap();
    check("remove", fs::remove_dir_all(base).is_ok());
    process::exit(bad);
}
