use core::fmt;

use crate::error::{Error, ErrorKind};
use crate::index::{Bits, Index};
use crate::{Draft, Field, Mti, Spec};

/// A parsed message that borrows its buffer.
///
/// `Debug` shows the type and the sizes of the fields but never their content.
#[derive(Clone)]
pub struct Message<'a> {
  spec: &'a Spec,
  buf: &'a [u8],
  pub(crate) index: Index,
}

impl<'a> Message<'a> {
  #[inline]
  pub(crate) fn new(spec: &'a Spec, buf: &'a [u8], index: Index) -> Self {
    Message { spec, buf, index }
  }

  /// The message type indicator.
  #[inline]
  pub fn mti(&self) -> Mti {
    self.index.mti
  }

  /// The bytes before the message type, whose number is set by [`Spec::header`].
  pub fn header(&self) -> &'a [u8] {
    self.buf.get(..self.spec.header).unwrap_or_default()
  }

  /// The spec this message was parsed with.
  pub fn spec(&self) -> &'a Spec {
    self.spec
  }

  /// The bytes of the message, header included.
  pub fn wire(&self) -> &'a [u8] {
    self.buf.get(..self.wire_len()).unwrap_or(self.buf)
  }

  /// The size of the message, header included.
  #[inline]
  pub fn wire_len(&self) -> usize {
    self.index.end()
  }

  /// Whether a field is present.
  #[inline]
  pub fn contains(&self, number: u8) -> bool {
    self.index.contains(number) && !self.spec.is_bitmap(number)
  }

  /// A field, if present.
  ///
  /// Bitmaps are not fields, so 1 is always absent, and so is 65 if the spec has a tertiary bitmap.
  #[inline]
  pub fn get(&self, number: u8) -> Option<Field<'a>> {
    if self.spec.is_bitmap(number) {
      return None;
    }
    Field::locate(self.spec, self.buf, &self.index, number)
  }

  /// A field that has to be present.
  ///
  /// # Errors
  ///
  /// Fails with [`ErrorKind::MissingField`] if it is not.
  #[inline]
  pub fn require(&self, number: u8) -> Result<Field<'a>, Error> {
    self
      .get(number)
      .ok_or_else(|| Error::new(ErrorKind::MissingField, number, 0))
  }

  /// The fields in ascending order.
  pub fn fields(&self) -> Fields<'_, 'a> {
    let mut present = self.index.present;
    if self.spec.is_bitmap(65) {
      present[1] &= !(1 << 63);
    }
    Fields {
      message: self,
      numbers: Bits::new(present),
    }
  }

  /// Checks the content of every field against its format.
  ///
  /// # Errors
  ///
  /// Fails on the first field with characters its type does not allow.
  pub fn validate(&self) -> Result<(), Error> {
    self.fields().try_for_each(|field| field.validate())
  }

  /// Starts a modified copy. Fields left alone are copied byte for byte.
  pub fn edit(&self) -> Draft<'_> {
    Draft::from_message(self)
  }
}

/// Iterates over the fields of a [`Message`].
#[derive(Clone)]
pub struct Fields<'m, 'a> {
  message: &'m Message<'a>,
  numbers: Bits,
}

impl<'a> Iterator for Fields<'_, 'a> {
  type Item = Field<'a>;

  #[inline]
  fn next(&mut self) -> Option<Field<'a>> {
    self.message.get(self.numbers.next()?)
  }
}

impl fmt::Debug for Message<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "Message({}, ", self.mti())?;
    f.debug_list().entries(self.fields()).finish()?;
    f.write_str(")")
  }
}
