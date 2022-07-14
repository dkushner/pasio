use core::fmt::Debug;
use bytes::{BufMut, Buf};

use crate::encoding::DecodeContext;
use crate::{EncodeError, DecodeError};

/// An ISO 8583 message.
pub trait Message: Debug + Send + Sync {
  /// Encodes the message into a buffer.
  /// 
  /// This method will panic if buffer has insufficient capacity.
  /// 
  /// Intended for use only by implementors of `Message`.
  #[doc(hidden)]
  fn encode_raw<B>(&self, buf: &mut B)
  where
    B: BufMut,
    Self: Sized;

  /// Decodes a field from a buffer and merges it into `self`.
  /// 
  /// Intended for use only by implementors of `Message`.
  #[doc(hidden)]
  fn merge_field<B>(
    &mut self,
    bit: u32,
    buf: &mut B,
    ctx: DecodeContext,
  ) -> Result<(), DecodeError>
  where
    B: Buf,
    Self: Sized;

  /// Returns the encoded length of the message.
  fn encoded_len(&self) -> usize;

  /// Encodes the message to a buffer.
  /// 
  /// An error is returned if the buffer does not have sufficient capacity.
  fn encode<B>(&self, buf: &mut B) -> Result<(), EncodeError>
  where
    B: BufMut,
    Self: Sized,
  {
    let required = self.encoded_len();
    let remaining = buf.remaining_mut();
    if required > buf.remaining_mut() {
      return Err(EncodeError::new(required, remaining));
    }

    self.encode_raw(buf);
    Ok(())
  }

  /// Encodes the message to a newly allocated buffer.
  fn encode_to_vec(&self) -> Vec<u8> 
  where
    Self: Sized,
  {
    let mut buf = Vec::with_capacity(self.encoded_len());
    
    self.encode_raw(&mut buf);
    buf
  }

  /// Decodes an instance of the message from a buffer.
  /// 
  /// The entire buffer will be consumed.
  fn decode<B>(mut buf: B) -> Result<Self, DecodeError>
  where
    B: Buf,
    Self: Default,
  {
    let mut message = Self::default();
    Self::merge(&mut message, &mut buf).map(|_| message)
  }

  /// Decodes an instance of the message from a buffer and merges it into `self`.
  /// 
  /// The entire buffer will be consumed.
  fn merge<B>(&mut self, mut buf: B) -> Result<(), DecodeError>
  where
    B: Buf,
    Self: Sized,
  {
    let ctx = DecodeContext::default();
    Ok(())
  }

  fn clear(&mut self);
}

impl<M> Message for Box<M>
where
  M: Message,
{
  fn encode_raw<B>(&self, buf: &mut B) 
  where
    B: BufMut,
  {
    (**self).encode_raw(buf)
  }

  fn merge_field<B>(
    &mut self,
    bit: u32,
    buf: &mut B,
    ctx: DecodeContext,
  ) -> Result<(), DecodeError>
  where
    B: Buf,
  {
    (**self).merge_field(bit, buf, ctx)
  }

  fn encoded_len(&self) -> usize {
    (**self).encoded_len()
  }

  fn clear(&mut self) {
    (**self).clear()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const _MESSAGE_IS_OBJECT_SAFE: Option<&dyn Message> = None;
}