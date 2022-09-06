use bytes::{Buf, BufMut};
use core::fmt::Debug;

use crate::encoding::DecodeContext;
use crate::{DecodeError, EncodeError};

/// A data structure that may be encoded into ISO 8583
/// wire format of some description.
pub trait Message {
    fn encode<E>(&self, encoder: E) -> Result<E::Ok, E::Error>
    where
        E: Encoder;
}

/// Implements an encoded representation of an ISO 8583 format message.
pub trait Encoder: Sized {
    type Ok;

    type Error: Error;
}
