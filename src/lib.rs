#![doc(html_root_url = "https://docs.rs/pasio/0.1.0")]
#![cfg_attr(not(feature = "std"), no_std)]

#[doc(hidden)]
pub extern crate alloc;

#[doc(hidden)]
pub mod encoding;

mod error;
mod message;
mod types;

pub use crate::error::EncodeError;
pub use crate::error::DecodeError;
pub use crate::message::Message;

#[cfg(not(feature = "no-recursion-limit"))]
const RECURSION_LIMIT: u32 = 100;

#[cfg(feature = "pasio-derive")]
#[allow(unused_imports)]
#[macro_use]
extern crate pasio_derive;

#[cfg(feature = "pasio-derive")]
#[doc(hidden)]
pub use pasio_derive::*;
