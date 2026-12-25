// Copyright (c) 2026 John Knipper
// SPDX-License-Identifier: MIT
use proc_macro::{TokenStream, TokenTree};

/// Implements `describe()` returning the type's name and its token count.
#[proc_macro_derive(Describe)]
pub fn describe(input: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = input.into_iter().collect();
    let name = tokens.iter().skip_while(|t| t.to_string() != "struct").nth(1).expect("a struct").to_string();
    format!("impl {name} {{ pub fn describe() -> &'static str {{ \"{name}: {} tokens\" }} }}", tokens.len()).parse().unwrap()
}

#[proc_macro]
pub fn boom(_: TokenStream) -> TokenStream { panic!("a panic inside a macro") }

#[proc_macro_attribute]
pub fn twice(_: TokenStream, item: TokenStream) -> TokenStream {
    let text = item.to_string();
    let copy = text.replacen("fn ", "fn second_", 1);
    format!("{text}\n{copy}").parse().unwrap()
}
