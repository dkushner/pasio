#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![doc = include_str!("../README.md")]

extern crate alloc;

mod draft;
mod encoding;
mod error;
mod field;
mod framing;
mod index;
mod message;
mod mti;
mod spec;
mod tables;
#[cfg(feature = "toml")]
mod toml_spec;

pub use draft::Draft;
pub use encoding::{Encoding, Prefix};
pub use error::{Error, ErrorKind};
pub use field::Field;
pub use framing::{Frame, Framing};
pub use message::{Fields, Message};
pub use mti::{Class, Function, Mti, Origin, Version};
pub use spec::{Content, Dialect, FieldSpec, Length, LengthUnit, Pad, Spec, Tertiary};
#[cfg(feature = "toml")]
pub use toml_spec::TomlError;

/// The highest field number a message can carry, reached with a tertiary bitmap.
pub const MAX_FIELD: u8 = 192;
