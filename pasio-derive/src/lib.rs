#![recursion_limit = "4096"]

#[macro_use]
extern crate syn;
#[macro_use]
extern crate quote;

extern crate alloc;
extern crate proc_macro;
extern crate proc_macro2;

use proc_macro::TokenStream;
use syn::DeriveInput;

mod enc;
mod internals;

#[macro_use]
mod bound;
#[macro_use]
mod fragment;

mod attempt;
mod dec;
mod dummy;
mod enc;
mod pretend;

#[proc_macro_derive(Encode, attributes(pasio))]
pub fn derive_encode(input: TokenStream) -> TokenStream {
  let mut input = parse_macro_input!(input as DeriveInput);
  enc::expand_derive_encode(&mut input)
    .unwrap_or_else(to_compile_errors)
    .into()
}

fn to_compile_errors(errors: Vec<syn::Error>) -> proc_macro2::TokenStream {
  let compile_errors = errors.iter().map(syn::Error::to_compile_error);
  quote!(#(#compile_errors)*)
}
