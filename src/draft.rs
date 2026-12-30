use alloc::vec::Vec;
use core::fmt;
use core::ops::Range;

use crate::encoding::{Encoding, from_latin1, hex_digit, write_bytes};
use crate::error::{Error, ErrorKind};
use crate::index::bit;
use crate::{
  Content, Field, FieldSpec, Length, LengthUnit, MAX_FIELD, Message, Mti, Pad, Spec, Tertiary,
};

/// A message being built or modified.
///
/// Fields can be set in any order. Bitmaps are worked out when the message is written.
///
/// ```
/// use pasio::{Dialect, Mti, Spec};
///
/// let spec = Spec::iso87(Dialect::ASCII);
/// let request = spec.parse(b"02004020000000000000104111111111000001")?;
///
/// let mut response = request.edit();
/// response.mti(Mti::new(0x0210)).set(39, "00")?.remove(2);
/// assert_eq!(response.to_vec(), b"0210002000000200000000000100");
/// # Ok::<(), pasio::Error>(())
/// ```
#[derive(Clone)]
pub struct Draft<'a> {
  spec: &'a Spec,
  source: Option<&'a Message<'a>>,
  mti: Mti,
  header: Range<usize>,
  arena: Vec<u8>,
  changes: Vec<(u8, Option<Range<usize>>)>,
}

impl<'a> Draft<'a> {
  pub(crate) fn new(spec: &'a Spec, mti: Mti) -> Self {
    Draft {
      spec,
      source: None,
      mti,
      header: 0..spec.header,
      arena: alloc::vec![0; spec.header],
      changes: Vec::new(),
    }
  }

  pub(crate) fn from_message(message: &'a Message<'a>) -> Self {
    Draft {
      spec: message.spec(),
      source: Some(message),
      mti: message.mti(),
      header: 0..message.header().len(),
      arena: message.header().to_vec(),
      changes: Vec::new(),
    }
  }

  /// Sets the message type.
  pub fn mti(&mut self, mti: Mti) -> &mut Self {
    self.mti = mti;
    self
  }

  /// Sets the header, which is zero filled or copied from the source otherwise.
  ///
  /// # Errors
  ///
  /// Fails if the length differs from [`Spec::header`].
  pub fn header(&mut self, header: &[u8]) -> Result<&mut Self, Error> {
    if header.len() != self.spec.header {
      return Err(Error::content(0));
    }
    self.header = self.arena.len()..self.arena.len() + header.len();
    self.arena.extend_from_slice(header);
    Ok(self)
  }

  /// Removes a field if it is there.
  pub fn remove(&mut self, number: u8) -> &mut Self {
    self.change(number, None);
    self
  }

  /// Sets a field from text. Fields of type `b` take hexadecimal digits.
  ///
  /// Fixed fields are padded, numbers with zeros on the left and text with spaces on
  /// the right.
  ///
  /// # Errors
  ///
  /// Fails if the field is undefined or the value does not match its format.
  pub fn set(&mut self, number: u8, value: &str) -> Result<&mut Self, Error> {
    self.encode(number, |field, out| match field.content {
      Content::Binary => {
        let digits = value.as_bytes();
        let bytes: Option<Vec<u8>> = digits
          .chunks(2)
          .map(|pair| Some(hex_digit(pair[0])? << 4 | hex_digit(*pair.get(1)?)?))
          .collect();
        put_bytes(field, &bytes.ok_or(ErrorKind::InvalidContent)?, out)
      }
      _ => put_text(field, value, out),
    })
  }

  /// Sets a field of type `b` from bytes.
  ///
  /// # Errors
  ///
  /// Fails if the field is undefined, has another type, or the size does not match.
  pub fn set_bytes(&mut self, number: u8, value: &[u8]) -> Result<&mut Self, Error> {
    self.encode(number, |field, out| match field.content {
      Content::Binary => put_bytes(field, value, out),
      _ => Err(ErrorKind::InvalidContent),
    })
  }

  /// Copies a field from another message, which may have another spec.
  ///
  /// A field that both specs define alike is copied byte for byte. Otherwise its value is written in
  /// the format of this message, without the spaces that pad a fixed text.
  ///
  /// ```
  /// use pasio::{Dialect, Error, Message, Spec};
  ///
  /// /// Writes a message in another format, without the MACs that would no longer match.
  /// fn convert(message: &Message, spec: &Spec) -> Result<Vec<u8>, Error> {
  ///   let mut converted = spec.draft(message.mti());
  ///   for field in message.fields().filter(|field| ![64, 128].contains(&field.number())) {
  ///     converted.copy(&field)?;
  ///   }
  ///   Ok(converted.to_vec())
  /// }
  ///
  /// let (ascii, bcd) = (Spec::iso87(Dialect::ASCII), Spec::iso87(Dialect::BCD));
  /// let message = ascii.parse(b"08000020000000000000000001")?;
  /// assert_eq!(convert(&message, &bcd)?, b"\x08\x00\0\x20\0\0\0\0\0\0\0\0\x01");
  /// # Ok::<(), pasio::Error>(())
  /// ```
  ///
  /// # Errors
  ///
  /// Fails if the field is undefined here or its value does not match its format here. Bytes are
  /// never turned into text, or text into bytes. A number that is shorter than its fixed length here
  /// also fails, because zeros in front can change the meaning of a code. Use [`Draft::set`] where
  /// they do not.
  pub fn copy(&mut self, field: &Field) -> Result<&mut Self, Error> {
    let number = field.number();
    let target = self.spec.field(number).copied();
    if target.as_ref() == Some(field.spec()) {
      return self.encode(number, |_, out| {
        out.extend_from_slice(field.wire());
        Ok(())
      });
    }
    let is_binary = |spec: &FieldSpec| spec.content == Content::Binary;
    if target.is_some_and(|target| is_binary(&target) != is_binary(field.spec())) {
      return Err(Error::content(number));
    }
    if is_binary(field.spec()) {
      return self.set_bytes(number, &field.bytes()?);
    }
    let text = field.text()?;
    let value = match is_padded(field.spec()) {
      true => text.trim_end_matches(' '),
      false => &text,
    };
    if target.is_some_and(|target| needs_zeros(&target, value)) {
      return Err(Error::content(number));
    }
    self.set(number, value)
  }

  fn encode(
    &mut self,
    number: u8,
    put: impl FnOnce(&FieldSpec, &mut Vec<u8>) -> Result<(), ErrorKind>,
  ) -> Result<&mut Self, Error> {
    let error = |kind| Error::new(kind, number, 0);
    let field = self
      .spec
      .field(number)
      .filter(|_| !self.spec.is_bitmap(number));
    let field = field.ok_or(error(ErrorKind::UndefinedField))?;
    let start = self.arena.len();
    if let Err(kind) = put(field, &mut self.arena) {
      self.arena.truncate(start);
      return Err(error(kind));
    }
    let range = start..self.arena.len();
    self.change(number, Some(range));
    Ok(self)
  }

  fn change(&mut self, number: u8, value: Option<Range<usize>>) {
    if !(2..=MAX_FIELD).contains(&number) || self.spec.is_bitmap(number) {
      return;
    }
    match self
      .changes
      .binary_search_by_key(&number, |change| change.0)
    {
      Ok(at) => self.changes[at].1 = value,
      Err(at) => self.changes.insert(at, (number, value)),
    }
  }

  /// The message as bytes.
  pub fn to_vec(&self) -> Vec<u8> {
    let mut out = Vec::new();
    self.write_to(&mut out);
    out
  }

  /// Appends the message to a buffer, which can be reused to avoid allocation.
  pub fn write_to(&self, out: &mut Vec<u8>) {
    let present = self.present();
    out.extend_from_slice(&self.arena[self.header.clone()]);
    match self.spec.mti {
      Encoding::Bcd => out.extend_from_slice(&self.mti.packed().to_be_bytes()),
      encoding => out.extend(
        self
          .mti
          .to_ascii()
          .map(|digit| from_latin1(encoding, digit)),
      ),
    }

    let in_field = self.spec.tertiary == Tertiary::InField65;
    let mut bitmaps = present;
    if present[2] != 0 {
      bitmaps[1] |= 1 << 63;
    }
    if bitmaps[1] != 0 {
      bitmaps[0] |= 1 << 63;
    }
    let bitmap = |word: u64, out: &mut Vec<u8>| {
      write_bytes(self.spec.bitmap, &word.to_be_bytes(), out);
    };
    bitmap(bitmaps[0], out);
    if bitmaps[1] != 0 || self.spec.fixed_secondary {
      bitmap(bitmaps[1], out);
    }
    if present[2] != 0 && !in_field {
      bitmap(present[2], out);
    }

    let wire = self.source.map_or(&[][..], |source| source.wire());
    let mut copied = self.source.map_or(0, |source| source.index.data());
    let mut splice = |number: u8, out: &mut Vec<u8>| {
      if let Some(source) = self.source {
        let (start, end) = source.index.span(self.spec, wire, number);
        out.extend_from_slice(&wire[copied..start]);
        copied = end;
      }
    };
    let split = match in_field {
      true => self.changes.partition_point(|change| change.0 < 65),
      false => self.changes.len(),
    };
    let (before, after) = self.changes.split_at(split);
    for (number, value) in before {
      splice(*number, out);
      out.extend_from_slice(&self.arena[value.clone().unwrap_or_default()]);
    }
    if in_field {
      splice(65, out);
      if present[2] != 0 {
        bitmap(present[2], out);
      }
    }
    for (number, value) in after {
      splice(*number, out);
      out.extend_from_slice(&self.arena[value.clone().unwrap_or_default()]);
    }
    out.extend_from_slice(&wire[copied..]);
  }

  /// The fields that will be written, as bitmap words without continuation bits.
  fn present(&self) -> [u64; 3] {
    let mut present = self.source.map_or([0; 3], |source| source.index.present);
    for (number, value) in &self.changes {
      let (word, mask) = bit(*number);
      present[word] &= !mask;
      if value.is_some() {
        present[word] |= mask;
      }
    }
    if self.spec.tertiary == Tertiary::InField65 {
      present[1] &= !(1 << 63);
    }
    present
  }
}

impl fmt::Debug for Draft<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "Draft({}, ", self.mti)?;
    f.debug_list()
      .entries(self.changes.iter().map(|change| change.0))
      .finish()?;
    f.write_str(" changed)")
  }
}

/// Whether spaces fill up a shorter value.
fn is_padded(field: &FieldSpec) -> bool {
  let is_digits = matches!(
    field.content,
    Content::Numeric | Content::SignedNumeric | Content::Binary | Content::Track
  );
  matches!(field.length, Length::Fixed(_)) && !is_digits
}

/// Whether zeros fill up this value.
fn needs_zeros(field: &FieldSpec, value: &str) -> bool {
  let is_number = matches!(field.content, Content::Numeric | Content::SignedNumeric);
  is_number && fixed_size(field).is_some_and(|size| value.len() < size)
}

/// The size of a fixed text or number, with its sign.
fn fixed_size(field: &FieldSpec) -> Option<usize> {
  let Length::Fixed(length) = field.length else {
    return None;
  };
  let is_packed_bytes = field.encoding == Encoding::Bcd && field.unit == LengthUnit::WireBytes;
  let digits = length as usize * if is_packed_bytes { 2 } else { 1 };
  Some(digits + usize::from(field.content == Content::SignedNumeric))
}

fn put_length(
  field: &FieldSpec,
  length: usize,
  wire: usize,
  out: &mut Vec<u8>,
) -> Result<(), ErrorKind> {
  let Length::Variable { digits, max } = field.length else {
    return Ok(());
  };
  let declared = match field.unit {
    LengthUnit::Value => length,
    LengthUnit::WireBytes => wire,
  };
  let declared = u32::try_from(declared).unwrap_or(u32::MAX);
  if declared > max
    || !field
      .prefix
      .write(field.prefix.width(digits), declared, out)
  {
    return Err(ErrorKind::TooLong {
      length: declared,
      max,
    });
  }
  Ok(())
}

fn put_bytes(field: &FieldSpec, bytes: &[u8], out: &mut Vec<u8>) -> Result<(), ErrorKind> {
  if let Length::Fixed(length) = field.length {
    let expected = match (field.unit, field.encoding) {
      (LengthUnit::WireBytes, Encoding::HexAscii | Encoding::HexEbcdic) => length / 2,
      _ => length,
    };
    if bytes.len() != expected as usize {
      return Err(ErrorKind::InvalidContent);
    }
  }
  let wire = match field.encoding {
    Encoding::HexAscii | Encoding::HexEbcdic => bytes.len() * 2,
    _ => bytes.len(),
  };
  put_length(field, bytes.len(), wire, out)?;
  write_bytes(field.encoding, bytes, out);
  Ok(())
}

fn put_text(field: &FieldSpec, value: &str, out: &mut Vec<u8>) -> Result<(), ErrorKind> {
  let latin1 = field.encoding != Encoding::Ascii;
  let mut text: Vec<u8> = if latin1 {
    let chars = value
      .chars()
      .map(|c| u8::try_from(c).map_err(|_| ErrorKind::InvalidContent));
    chars.collect::<Result<_, _>>()?
  } else {
    value.as_bytes().to_vec()
  };
  if !text.iter().all(|c| field.content.allows(*c)) {
    return Err(ErrorKind::InvalidContent);
  }

  let signed = field.content == Content::SignedNumeric;
  if signed && !matches!(&text[..], [b'C' | b'D', digits @ ..] if is_number(digits)) {
    return Err(ErrorKind::InvalidContent);
  }
  let packed = field.encoding == Encoding::Bcd;
  if let Some(target) = fixed_size(field) {
    if text.len() > target {
      return Err(ErrorKind::TooLong {
        length: text.len() as u32,
        max: target as u32,
      });
    }
    let missing = target - text.len();
    match field.content {
      Content::Numeric => drop(text.splice(0..0, core::iter::repeat_n(b'0', missing))),
      Content::SignedNumeric => drop(text.splice(1..1, core::iter::repeat_n(b'0', missing))),
      _ if missing > 0 && packed => return Err(ErrorKind::InvalidContent),
      _ => text.resize(target, b' '),
    }
  }
  if packed {
    return put_packed(field, &text, out);
  }
  put_length(field, text.len(), text.len(), out)?;
  out.extend(text.iter().map(|c| from_latin1(field.encoding, *c)));
  Ok(())
}

fn is_number(digits: &[u8]) -> bool {
  !digits.is_empty() && digits.iter().all(u8::is_ascii_digit)
}

fn put_packed(field: &FieldSpec, text: &[u8], out: &mut Vec<u8>) -> Result<(), ErrorKind> {
  let signed = field.content == Content::SignedNumeric;
  let (sign, digits) = text.split_at(usize::from(signed));
  let odd = digits.len() % 2 == 1;
  if odd && field.unit == LengthUnit::WireBytes {
    return Err(ErrorKind::InvalidContent);
  }
  let nibble = |c: &u8| match c {
    b'=' if field.content == Content::Track => Ok(13),
    c => hex_digit(*c).ok_or(ErrorKind::InvalidContent),
  };
  let nibbles = digits.iter().map(nibble).collect::<Result<Vec<u8>, _>>()?;

  put_length(field, digits.len(), digits.len().div_ceil(2), out)?;
  out.extend_from_slice(sign);
  let mut rest = &nibbles[..];
  if odd && field.pad == Pad::Left {
    out.push(rest[0]);
    rest = &rest[1..];
  }
  for pair in rest.chunks(2) {
    out.push(pair[0] << 4 | pair.get(1).copied().unwrap_or(0));
  }
  Ok(())
}
