#![recursion_limit = "4096"]

extern crate alloc;
extern crate proc_macro;
extern crate proc_macro2;

#[macro_use]
extern crate syn;
#[macro_use]
extern crate quote;

use anyhow::{bail, Error};
use proc_macro::TokenStream;
use quote::quote;
use syn::DeriveInput;

mod internals;
mod message;


#[proc_macro_derive(Message, attributes(pasio))]
pub fn derive_message(input: TokenStream) -> TokenStream {
    let mut input = parse_macro_input!(input as DeriveInput);
    message::expand_derive_message(&mut input)
        .unwrap_or_else(to_compile_errors)
        .into()
}

fn to_compile_errors(errors: Vec<syn::Error>) -> proc_macro2::TokenStream {
    let compile_errors = errors.iter().map(syn::Error::to_compile_error);
    quote!(#(#compile_errors)*)
}