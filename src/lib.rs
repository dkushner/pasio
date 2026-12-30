#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
//! Zero-copy ISO 8583 parsing for high-throughput message routers.
//!
//! A [`Spec`] describes the message format of your network. It parses bytes into a [`Message`],
//! which finds every field without copying the buffer and decodes a [`Field`] only when you read it.
//!
//! ```
//! use pasio::{Class, Dialect, Spec};
//!
//! let spec = Spec::iso87(Dialect::ASCII);
//! let message = spec.parse(b"01007000000000000000164242424242424242123456000000000100")?;
//!
//! assert_eq!(message.mti().class(), Class::Authorization);
//! assert_eq!(message.require(2)?.as_str()?, "4242424242424242");
//! assert_eq!(message.require(4)?.as_u64()?, 100);
//! # Ok::<(), pasio::Error>(())
//! ```
//!
//! # Where to Start
//!
//! - [`Spec`] and [`Dialect`] describe a network, starting from the 1987 or 1993 edition.
//! - [`Message`] and [`Field`] read what was parsed.
//! - [`Draft`] changes a message or builds a new one.
//! - [`Framing`] splits a stream connection into messages.
//! - [`Error`] says what went wrong and in which field, without including its content.
//!
//! [`Spec::parse`] checks the structure of a message. Call [`Message::validate`] to check the
//! characters inside its fields too.
//!
//! # Features
//!
//! Both are off by default.
//!
//! - `serde` implements `Deserialize` for [`Spec`] and [`Framing`], so that they can be part of a
//!   larger configuration, such as a TOML, JSON or YAML file.
//! - `toml` loads a spec from a TOML file. It includes `serde`. See
//!   [`Spec::from_toml`](https://docs.rs/pasio/latest/pasio/struct.Spec.html#method.from_toml).
//!
//! The [README](https://github.com/dkushner/pasio#readme) covers routing, forwarding and the TOML
//! format.

extern crate alloc;

#[cfg(feature = "serde")]
mod deserialize;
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

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
