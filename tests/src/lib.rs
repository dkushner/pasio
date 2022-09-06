#![allow(
    clippy::cognitive_complexity,
    clippy::module_inception,
    clippy::unreadable_literal
)]
#![cfg_attr(not(feature = "std"), no_std)]

#[macro_use]
extern crate cfg_if;

cfg_if! {
  if #[cfg(feature = "edition-2021")] {
    extern crate anyhow;
    extern crate bytes;
    extern crate pasio;
    extern crate pasio_types;
  }
}

#[cfg(test)]
mod struct_derive;
