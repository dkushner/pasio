use alloc::boxed::Box;

use crate::encoding::{Encoding, Prefix};
use crate::error::{Error, ErrorKind};
use crate::index::Index;
use crate::{Draft, MAX_FIELD, Message, Mti, tables};

/// The representation each part of a message defaults to.
///
/// Start from a constant and override what your network does differently.
///
/// ```
/// use pasio::{Dialect, Encoding, Spec};
///
/// let hex_bitmap = Dialect { bitmap: Encoding::HexAscii, ..Dialect::BCD };
/// let spec = Spec::iso87(hex_bitmap);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dialect {
  /// The message type indicator.
  pub mti: Encoding,
  /// Every bitmap.
  pub bitmap: Encoding,
  /// Fields of type `n`.
  pub numeric: Encoding,
  /// Fields of type `a`, `an`, `ans` and similar.
  pub text: Encoding,
  /// Fields of type `z`.
  pub track: Encoding,
  /// Fields of type `b`.
  pub binary: Encoding,
  /// Length prefixes.
  pub prefix: Prefix,
}

impl Dialect {
  /// Everything is printable ASCII, with hexadecimal bitmaps and binary fields.
  pub const ASCII: Self = Dialect {
    mti: Encoding::Ascii,
    bitmap: Encoding::HexAscii,
    numeric: Encoding::Ascii,
    text: Encoding::Ascii,
    track: Encoding::Ascii,
    binary: Encoding::HexAscii,
    prefix: Prefix::Ascii,
  };

  /// ASCII text with raw bitmaps and binary fields.
  pub const ASCII_BINARY: Self = Dialect {
    bitmap: Encoding::Binary,
    binary: Encoding::Binary,
    ..Self::ASCII
  };

  /// Packed decimal numbers, tracks and lengths with ASCII text, common on terminals.
  pub const BCD: Self = Dialect {
    mti: Encoding::Bcd,
    bitmap: Encoding::Binary,
    numeric: Encoding::Bcd,
    text: Encoding::Ascii,
    track: Encoding::Bcd,
    binary: Encoding::Binary,
    prefix: Prefix::Bcd,
  };

  /// EBCDIC code page 1047 throughout, with raw bitmaps and binary fields.
  pub const EBCDIC: Self = Dialect {
    mti: Encoding::Ebcdic1047,
    bitmap: Encoding::Binary,
    numeric: Encoding::Ebcdic1047,
    text: Encoding::Ebcdic1047,
    track: Encoding::Ebcdic1047,
    binary: Encoding::Binary,
    prefix: Prefix::Ebcdic,
  };

  /// Reads a format in the notation of the standard, applying this dialect.
  ///
  /// `n 6` is fixed length. `n..19` has a length prefix with one digit per dot. `x+n 8` is a credit or debit sign followed by eight digits.
  /// Lengths of `b` fields count bytes.
  ///
  /// # Errors
  ///
  /// Fails with [`ErrorKind::InvalidSpec`] if the notation is not recognised.
  pub fn field(&self, format: &str) -> Result<FieldSpec, Error> {
    let invalid = || Error::new(ErrorKind::InvalidSpec, 0, 0);
    let split = format.find([' ', '.']).ok_or_else(invalid)?;
    let (name, rest) = format.split_at(split);
    let content = match name {
      "n" => Content::Numeric,
      "x+n" => Content::SignedNumeric,
      "a" => Content::Alpha,
      "an" => Content::Alphanumeric,
      "anp" => Content::AlphanumericPad,
      "ns" => Content::NumericSpecial,
      "as" | "ans" => Content::Text,
      "b" => Content::Binary,
      "z" => Content::Track,
      _ => return Err(invalid()),
    };
    let dots = rest.bytes().take_while(|b| *b == b'.').count();
    let size = rest[dots..].trim().parse().map_err(|_| invalid())?;
    let length = match dots {
      0 => Length::Fixed(size),
      _ => Length::Variable {
        digits: dots.min(7) as u8,
        max: size,
      },
    };
    let encoding = match content {
      Content::Numeric | Content::SignedNumeric => self.numeric,
      Content::Track => self.track,
      Content::Binary => self.binary,
      _ => self.text,
    };
    let spec = FieldSpec {
      content,
      length,
      encoding,
      prefix: self.prefix,
      pad: if content == Content::Track {
        Pad::Right
      } else {
        Pad::Left
      },
      unit: LengthUnit::Value,
    };
    Layout::new(&spec).map(|_| spec).ok_or_else(invalid)
  }
}

/// The characters a field may contain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Content {
  /// Digits, `n`.
  Numeric,
  /// `C` or `D` followed by digits, `x+n`.
  SignedNumeric,
  /// Letters, `a`.
  Alpha,
  /// Letters and digits, `an`. Spaces are accepted since fixed fields are padded with them.
  Alphanumeric,
  /// Letters, digits and spaces, `anp`.
  AlphanumericPad,
  /// Digits and special characters, `ns`.
  NumericSpecial,
  /// Any character, `ans`.
  Text,
  /// Bytes, `b`.
  Binary,
  /// Magnetic stripe track data, `z`.
  Track,
}

/// The size of a field, in digits, characters or bytes depending on its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Length {
  /// Always this size. For [`Content::SignedNumeric`] the sign is not counted.
  Fixed(u32),
  /// Preceded by a length.
  Variable {
    /// Decimal digits in the length prefix, from one to six.
    digits: u8,
    /// The largest size accepted.
    max: u32,
  },
}

/// Which end of an odd packed decimal value holds the filler digit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
  feature = "serde",
  derive(serde::Deserialize),
  serde(rename_all = "kebab-case")
)]
pub enum Pad {
  /// The first digit is filler, so `123` is `01 23`.
  Left,
  /// The last digit is filler, so `123` is `12 30`.
  Right,
}

/// What a length prefix counts when the value and its wire form differ in size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
  feature = "serde",
  derive(serde::Deserialize),
  serde(rename_all = "kebab-case")
)]
pub enum LengthUnit {
  /// Digits of a packed value or bytes of a hexadecimal value.
  Value,
  /// Bytes on the wire.
  WireBytes,
}

/// The definition of one field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSpec {
  /// The permitted characters.
  pub content: Content,
  /// The size.
  pub length: Length,
  /// The representation of the content.
  pub encoding: Encoding,
  /// The representation of the length, for variable fields.
  pub prefix: Prefix,
  /// The position of the filler digit in odd packed values.
  pub pad: Pad,
  /// What the length counts.
  pub unit: LengthUnit,
}

impl FieldSpec {
  /// Replaces the representation of the content.
  pub const fn encoding(mut self, encoding: Encoding) -> Self {
    self.encoding = encoding;
    self
  }

  /// Replaces the representation of the length.
  pub const fn prefix(mut self, prefix: Prefix) -> Self {
    self.prefix = prefix;
    self
  }

  /// Replaces the position of the filler digit.
  pub const fn pad(mut self, pad: Pad) -> Self {
    self.pad = pad;
    self
  }

  /// Replaces what the length counts.
  pub const fn unit(mut self, unit: LengthUnit) -> Self {
    self.unit = unit;
    self
  }
}

/// Where a tertiary bitmap, covering fields 129 to 192, is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[cfg_attr(
  feature = "serde",
  derive(serde::Deserialize),
  serde(rename_all = "kebab-case")
)]
pub enum Tertiary {
  /// There is none and field 65 is ordinary data.
  #[default]
  Absent,
  /// Directly after the secondary bitmap when bit 65 is set.
  Contiguous,
  /// Among the data elements, in the position of field 65.
  #[cfg_attr(feature = "serde", serde(rename = "in-field-65"))]
  InField65,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scale {
  Undefined,
  Single,
  Packed,
  Double,
}

/// The part of a field definition needed to find where the field ends.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout {
  pub(crate) prefix_width: u8,
  prefix: Prefix,
  scale: Scale,
  /// The wire size of a fixed field or the largest length of a variable one.
  limit: u32,
}

impl Layout {
  const UNDEFINED: Self = Layout {
    prefix_width: 0,
    prefix: Prefix::Ascii,
    scale: Scale::Undefined,
    limit: 0,
  };

  fn new(spec: &FieldSpec) -> Option<Self> {
    let scale = match (spec.unit, spec.encoding) {
      (LengthUnit::WireBytes, _) => Scale::Single,
      (_, Encoding::Bcd) => Scale::Packed,
      (_, Encoding::HexAscii | Encoding::HexEbcdic) => Scale::Double,
      _ => Scale::Single,
    };
    let signed = spec.content == Content::SignedNumeric;
    match spec.length {
      Length::Fixed(length) if (1..=1 << 20).contains(&length) => Some(Layout {
        prefix_width: 0,
        prefix: spec.prefix,
        scale,
        limit: scale.wire(length) + u32::from(signed),
      }),
      Length::Variable {
        digits: digits @ 1..=6,
        max,
      } if max < 1 << 24 && !signed => Some(Layout {
        prefix_width: spec.prefix.width(digits),
        prefix: spec.prefix,
        scale,
        limit: max,
      }),
      _ => None,
    }
  }

  /// Finds the end of a field that starts at `start`.
  #[inline]
  pub(crate) fn end(&self, buf: &[u8], start: usize) -> Result<usize, ErrorKind> {
    if self.prefix_width == 0 {
      if self.scale == Scale::Undefined {
        return Err(ErrorKind::UndefinedField);
      }
      return within(buf, start + self.limit as usize);
    }
    let data = start + usize::from(self.prefix_width);
    let Some(prefix) = buf.get(start..data) else {
      return Err(ErrorKind::Truncated);
    };
    let length = self.prefix.read(prefix).ok_or(ErrorKind::InvalidLength)?;
    if length > self.limit {
      return Err(ErrorKind::TooLong {
        length,
        max: self.limit,
      });
    }
    within(buf, data + self.scale.wire(length) as usize)
  }

  /// The length a prefix declares, in the unit of the spec.
  pub(crate) fn declared(&self, prefix: &[u8]) -> u32 {
    self.prefix.read(prefix).unwrap_or(0)
  }
}

#[inline]
fn within(buf: &[u8], end: usize) -> Result<usize, ErrorKind> {
  if end <= buf.len() {
    Ok(end)
  } else {
    Err(ErrorKind::Truncated)
  }
}

impl Scale {
  #[inline]
  fn wire(self, length: u32) -> u32 {
    match self {
      Scale::Packed => length.div_ceil(2),
      Scale::Double => length * 2,
      _ => length,
    }
  }
}

/// A complete description of a message format.
///
/// Build one per format at startup and share it. It is immutable while parsing.
#[derive(Clone, Debug)]
pub struct Spec {
  pub(crate) mti: Encoding,
  pub(crate) bitmap: Encoding,
  pub(crate) header: usize,
  pub(crate) tertiary: Tertiary,
  pub(crate) fixed_secondary: bool,
  fields: Box<[Option<FieldSpec>; MAX_FIELD as usize + 1]>,
  layouts: Box<[Layout; 256]>,
}

impl Spec {
  /// The 1987 edition in the given dialect.
  pub fn iso87(dialect: Dialect) -> Self {
    Self::from_table(dialect, tables::ISO_1987)
  }

  /// The 1993 edition in the given dialect.
  pub fn iso93(dialect: Dialect) -> Self {
    Self::from_table(dialect, tables::ISO_1993)
  }

  /// A spec without any fields.
  ///
  /// The dialect supplies the indicator and bitmap encodings. Add fields with [`Spec::with`].
  pub fn empty(dialect: Dialect) -> Self {
    Spec {
      mti: dialect.mti,
      bitmap: dialect.bitmap,
      header: 0,
      tertiary: Tertiary::Absent,
      fixed_secondary: false,
      fields: Box::new([None; MAX_FIELD as usize + 1]),
      layouts: Box::new([Layout::UNDEFINED; 256]),
    }
  }

  fn from_table(dialect: Dialect, table: &[(u8, &str)]) -> Self {
    table
      .iter()
      .fold(Self::empty(dialect), |spec, (number, format)| {
        dialect
          .field(format)
          .and_then(|field| spec.with(*number, field))
          .expect("built in tables are valid")
      })
  }

  /// Adds or replaces a field.
  ///
  /// ```
  /// use pasio::{Dialect, Pad, Spec};
  ///
  /// let dialect = Dialect::BCD;
  /// let spec = Spec::iso87(dialect)
  ///   .with(22, dialect.field("n 3")?.pad(Pad::Right))?
  ///   .with(55, dialect.field("b...255")?)?;
  /// # Ok::<(), pasio::Error>(())
  /// ```
  ///
  /// # Errors
  ///
  /// Fails with [`ErrorKind::InvalidSpec`] if the number is not between 2 and 192,
  /// or if the definition has an unusable length.
  pub fn with(mut self, number: u8, field: FieldSpec) -> Result<Self, Error> {
    let layout = Layout::new(&field).filter(|_| (2..=MAX_FIELD).contains(&number));
    let layout = layout.ok_or_else(|| Error::new(ErrorKind::InvalidSpec, number, 0))?;
    self.fields[usize::from(number)] = Some(field);
    self.layouts[usize::from(number)] = layout;
    Ok(self)
  }

  /// Expects a header of this many bytes, such as a TPDU, before the message type.
  pub fn header(mut self, length: usize) -> Self {
    self.header = length;
    self
  }

  /// Sets where the tertiary bitmap is found.
  pub fn tertiary(mut self, tertiary: Tertiary) -> Self {
    self.tertiary = tertiary;
    self
  }

  /// Expects a secondary bitmap in every message, whether or not bit 1 is set.
  pub fn fixed_secondary(mut self, fixed: bool) -> Self {
    self.fixed_secondary = fixed;
    self
  }

  /// The definition of a field.
  pub fn field(&self, number: u8) -> Option<&FieldSpec> {
    self.fields.get(usize::from(number))?.as_ref()
  }

  /// Whether field 65 announces or holds a tertiary bitmap, which is read and written automatically.
  #[inline]
  pub(crate) fn is_bitmap(&self, number: u8) -> bool {
    number == 65 && self.tertiary != Tertiary::Absent
  }

  #[inline]
  pub(crate) fn layout(&self, number: u8) -> &Layout {
    &self.layouts[usize::from(number)]
  }

  /// Parses a buffer that holds exactly one message.
  ///
  /// This locates every field and checks every length. Content is not decoded
  /// until it is read, and [`Message::validate`] checks it on request.
  ///
  /// # Errors
  ///
  /// Fails if the structure is broken, truncated or followed by further data.
  #[inline]
  pub fn parse<'a>(&'a self, buf: &'a [u8]) -> Result<Message<'a>, Error> {
    let message = self.parse_prefix(buf)?;
    if message.wire_len() < buf.len() {
      return Err(Error::new(ErrorKind::TrailingData, 0, message.wire_len()));
    }
    Ok(message)
  }

  /// Parses a message at the start of a buffer and tolerates data after it.
  ///
  /// [`Message::wire_len`] tells where the message ends.
  ///
  /// # Errors
  ///
  /// Fails if the structure is broken or truncated.
  #[inline]
  pub fn parse_prefix<'a>(&'a self, buf: &'a [u8]) -> Result<Message<'a>, Error> {
    let index = Index::parse(self, buf)?;
    Ok(Message::new(self, buf, index))
  }

  /// Starts a new message.
  pub fn draft(&self, mti: Mti) -> Draft<'_> {
    Draft::new(self, mti)
  }
}
