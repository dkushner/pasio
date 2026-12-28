use alloc::borrow::Cow;
use alloc::string::String;
use core::fmt;

use crate::encoding::{Encoding, HEX, hex_digit, to_latin1};
use crate::error::{Error, ErrorKind};
use crate::index::Index;
use crate::{Content, FieldSpec, Length, LengthUnit, Pad, Spec};

/// One field of a message, borrowed from its buffer.
///
/// `Debug` shows the number and size but never the content.
#[derive(Clone, Copy)]
pub struct Field<'a> {
  number: u8,
  spec: &'a FieldSpec,
  wire: &'a [u8],
  raw: &'a [u8],
  declared: u32,
}

impl<'a> Field<'a> {
  #[inline]
  pub(crate) fn locate(spec: &'a Spec, buf: &'a [u8], index: &Index, number: u8) -> Option<Self> {
    let (start, end) = index.range(spec, buf, number)?;
    let field = spec.field(number)?;
    let layout = spec.layout(number);
    let wire = buf.get(start..end)?;
    let (prefix, raw) = wire.split_at_checked(usize::from(layout.prefix_width))?;
    let declared = match field.length {
      Length::Fixed(length) => length,
      Length::Variable { .. } => layout.declared(prefix),
    };
    Some(Field {
      number,
      spec: field,
      wire,
      raw,
      declared,
    })
  }

  /// The field number.
  pub fn number(&self) -> u8 {
    self.number
  }

  /// The definition from the spec.
  pub fn spec(&self) -> &'a FieldSpec {
    self.spec
  }

  /// The content as it appears on the wire, without the length prefix.
  #[inline]
  pub fn raw(&self) -> &'a [u8] {
    self.raw
  }

  /// The field as it appears on the wire, length prefix included.
  #[inline]
  pub fn wire(&self) -> &'a [u8] {
    self.wire
  }

  /// The number of characters, digits or bytes in the value.
  pub fn len(&self) -> usize {
    match self.spec.encoding {
      Encoding::HexAscii | Encoding::HexEbcdic => self.raw.len() / 2,
      Encoding::Bcd => {
        let (sign, digits) = self.split_sign();
        let odd = self.spec.unit == LengthUnit::Value && self.declared % 2 == 1;
        (sign.len() + digits.len() * 2).saturating_sub(usize::from(odd))
      }
      _ => self.raw.len(),
    }
  }

  /// Whether the value has no content, which a variable field may have.
  pub fn is_empty(&self) -> bool {
    self.raw.is_empty()
  }

  /// In packed signed amounts the sign is a character of its own.
  fn split_sign(&self) -> (&'a [u8], &'a [u8]) {
    let signed = self.spec.content == Content::SignedNumeric;
    self.raw.split_at(usize::from(signed).min(self.raw.len()))
  }

  /// The characters of the value in Latin-1, whatever the encoding.
  fn chars(&self) -> impl Iterator<Item = u8> + use<'a> {
    let encoding = self.spec.encoding;
    let packed = encoding == Encoding::Bcd;
    let (plain, digits) = if packed {
      self.split_sign()
    } else {
      (self.raw, &[][..])
    };
    let odd = packed && self.spec.unit == LengthUnit::Value && self.declared % 2 == 1;
    let nibbles = digits.len() * 2;
    let filler = usize::from(odd && nibbles > 0);
    let (skip, take) = match self.spec.pad {
      Pad::Left => (filler, nibbles - filler),
      Pad::Right => (0, nibbles - filler),
    };
    let track = self.spec.content == Content::Track;
    let unpacked = digits
      .iter()
      .flat_map(|byte| [byte >> 4, byte & 15])
      .skip(skip)
      .take(take)
      .map(move |nibble| match nibble {
        13 if track => b'=',
        _ => HEX[usize::from(nibble)],
      });
    plain
      .iter()
      .map(move |byte| to_latin1(encoding, *byte))
      .chain(unpacked)
  }

  /// The value as a string slice, without copying.
  ///
  /// # Errors
  ///
  /// Fails if the field is not stored as ASCII or is not valid UTF-8. [`Field::text`]
  /// handles every encoding.
  #[inline]
  pub fn as_str(&self) -> Result<&'a str, Error> {
    match self.spec.encoding {
      Encoding::Ascii | Encoding::HexAscii => {
        core::str::from_utf8(self.raw).map_err(|_| Error::content(self.number))
      }
      _ => Err(Error::content(self.number)),
    }
  }

  /// The value as text. Bytes appear as hexadecimal digits.
  ///
  /// This borrows when the wire form is ASCII and allocates otherwise.
  ///
  /// # Errors
  ///
  /// Fails if an ASCII field is not valid UTF-8.
  pub fn text(&self) -> Result<Cow<'a, str>, Error> {
    match self.spec.encoding {
      Encoding::Ascii | Encoding::HexAscii => self.as_str().map(Cow::Borrowed),
      Encoding::Binary => {
        let nibbles = self.raw.iter().flat_map(|byte| [byte >> 4, byte & 15]);
        Ok(
          nibbles
            .map(|n| char::from(HEX[usize::from(n)]))
            .collect::<String>()
            .into(),
        )
      }
      _ => Ok(self.chars().map(char::from).collect::<String>().into()),
    }
  }

  /// The value as bytes. Hexadecimal and packed fields are converted.
  ///
  /// # Errors
  ///
  /// Fails if a hexadecimal field contains other characters.
  pub fn bytes(&self) -> Result<Cow<'a, [u8]>, Error> {
    match self.spec.encoding {
      Encoding::HexAscii | Encoding::HexEbcdic => {
        let digit = |byte: &u8| {
          hex_digit(to_latin1(self.spec.encoding, *byte)).ok_or(Error::content(self.number))
        };
        let pairs = self.raw.chunks_exact(2);
        if !pairs.remainder().is_empty() {
          return Err(Error::content(self.number));
        }
        pairs
          .map(|pair| Ok(digit(&pair[0])? << 4 | digit(&pair[1])?))
          .collect()
      }
      _ => Ok(Cow::Borrowed(self.raw)),
    }
  }

  /// The value as an unsigned number.
  ///
  /// # Errors
  ///
  /// Fails if the value is empty, contains anything but digits, or does not fit.
  #[inline]
  pub fn as_u64(&self) -> Result<u64, Error> {
    if self.is_empty() {
      return Err(Error::content(self.number));
    }
    if self.spec.encoding == Encoding::Bcd {
      return self.number_from(self.chars());
    }
    let encoding = self.spec.encoding;
    self.number_from(self.raw.iter().map(|byte| to_latin1(encoding, *byte)))
  }

  /// The value of a signed amount, where `D` makes it negative.
  ///
  /// # Errors
  ///
  /// Fails if the sign is not `C` or `D`, or the rest is not a number that fits.
  pub fn as_signed(&self) -> Result<i64, Error> {
    let mut chars = self.chars();
    let sign = match chars.next() {
      Some(b'C') => 1,
      Some(b'D') => -1,
      _ => return Err(Error::content(self.number)),
    };
    let mut chars = chars.peekable();
    if chars.peek().is_none() {
      return Err(Error::content(self.number));
    }
    let magnitude = i64::try_from(self.number_from(chars)?);
    magnitude
      .map(|value| value * sign)
      .map_err(|_| Error::new(ErrorKind::Overflow, self.number, 0))
  }

  /// The number formed by the first `count` digits, such as a BIN.
  ///
  /// Returns `None` if there are fewer digits, if they are followed too soon by another
  /// character, or if `count` exceeds 19. It works on account numbers and on track data.
  ///
  /// ```
  /// use pasio::{Dialect, Mti, Spec};
  ///
  /// let spec = Spec::iso87(Dialect::BCD);
  /// let mut draft = spec.draft(Mti::new(0x0200));
  /// draft.set(35, "4111111111111111=2912")?;
  /// let bytes = draft.to_vec();
  /// assert_eq!(spec.parse(&bytes)?.require(35)?.leading_digits(8), Some(41111111));
  /// # Ok::<(), pasio::Error>(())
  /// ```
  #[inline]
  pub fn leading_digits(&self, count: usize) -> Option<u64> {
    if count > 19 {
      return None;
    }
    if self.spec.encoding == Encoding::Bcd {
      return leading(self.chars(), count);
    }
    let encoding = self.spec.encoding;
    leading(
      self.raw.iter().map(|byte| to_latin1(encoding, *byte)),
      count,
    )
  }

  #[inline]
  fn number_from(&self, chars: impl Iterator<Item = u8>) -> Result<u64, Error> {
    let mut total = 0u64;
    for byte in chars {
      let digit = byte.wrapping_sub(b'0');
      if digit > 9 {
        return Err(Error::content(self.number));
      }
      total = total
        .checked_mul(10)
        .and_then(|value| value.checked_add(u64::from(digit)))
        .ok_or(Error::new(ErrorKind::Overflow, self.number, 0))?;
    }
    Ok(total)
  }

  /// Checks the content against the format in the spec.
  ///
  /// # Errors
  ///
  /// Fails if a character is not allowed.
  pub fn validate(&self) -> Result<(), Error> {
    let valid = match self.spec.content {
      Content::Binary => self.bytes().is_ok(),
      Content::SignedNumeric => {
        let mut chars = self.chars();
        matches!(chars.next(), Some(b'C' | b'D')) && chars.all(|c| c.is_ascii_digit())
      }
      content if self.spec.encoding == Encoding::Bcd => self.chars().all(|c| content.allows(c)),
      content => {
        let encoding = self.spec.encoding;
        self
          .raw
          .iter()
          .all(|byte| content.allows(to_latin1(encoding, *byte)))
      }
    };
    if valid {
      Ok(())
    } else {
      Err(Error::content(self.number))
    }
  }
}

#[inline]
fn leading(mut chars: impl Iterator<Item = u8>, count: usize) -> Option<u64> {
  (0..count).try_fold(0, |total, _| {
    let digit = chars.next()?.wrapping_sub(b'0');
    (digit < 10).then(|| total * 10 + u64::from(digit))
  })
}

impl Content {
  /// Whether a Latin-1 character may appear in a field of this type.
  pub(crate) fn allows(self, c: u8) -> bool {
    match self {
      Content::Numeric => c.is_ascii_digit(),
      Content::SignedNumeric => c.is_ascii_digit() || matches!(c, b'C' | b'D'),
      Content::Alpha => c.is_ascii_alphabetic() || c == b' ',
      Content::Alphanumeric | Content::AlphanumericPad => c.is_ascii_alphanumeric() || c == b' ',
      Content::NumericSpecial => !c.is_ascii_alphabetic() && c >= b' ',
      Content::Text => c >= b' ',
      Content::Binary => true,
      Content::Track => (b'0'..=b'?').contains(&c) || matches!(c, b'D' | b'F'),
    }
  }
}

impl fmt::Debug for Field<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "Field({}, len {})", self.number, self.len())
  }
}
