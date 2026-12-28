use core::fmt;

/// Why a message could not be parsed, read or built.
///
/// Field content is never included, so errors are safe to log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
  kind: ErrorKind,
  field: u8,
  offset: u32,
}

/// The category of an [`Error`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
  /// The message ends before its fields do.
  Truncated,
  /// The message type indicator is not four decimal digits.
  InvalidMti,
  /// A hexadecimal bitmap contains something other than hexadecimal digits.
  InvalidBitmap,
  /// A length prefix contains something other than digits.
  InvalidLength,
  /// A length exceeds the maximum the spec allows.
  TooLong {
    /// The declared length.
    length: u32,
    /// The largest permitted length.
    max: u32,
  },
  /// The bitmap announces a field the spec does not define, so its end is unknown.
  UndefinedField,
  /// Bytes remain after the last field.
  TrailingData,
  /// The field is not present.
  MissingField,
  /// The content does not match the format in the spec or the requested type.
  InvalidContent,
  /// The value does not fit the requested type.
  Overflow,
  /// A field definition or field number is not usable.
  InvalidSpec,
}

impl Error {
  #[cold]
  pub(crate) fn new(kind: ErrorKind, field: u8, offset: usize) -> Self {
    let offset = u32::try_from(offset).unwrap_or(u32::MAX);
    Error {
      kind,
      field,
      offset,
    }
  }

  #[cold]
  pub(crate) fn content(field: u8) -> Self {
    Error::new(ErrorKind::InvalidContent, field, 0)
  }

  /// The category of the failure.
  pub fn kind(&self) -> ErrorKind {
    self.kind
  }

  /// The field involved. Zero stands for the header, type indicator, bitmap or framing.
  pub fn field(&self) -> u8 {
    self.field
  }

  /// Where in the buffer parsing stopped. Zero for errors not raised by parsing.
  pub fn offset(&self) -> usize {
    self.offset as usize
  }
}

impl fmt::Display for Error {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self.kind {
      ErrorKind::Truncated => f.write_str("message ends too early")?,
      ErrorKind::InvalidMti => f.write_str("invalid message type indicator")?,
      ErrorKind::InvalidBitmap => f.write_str("invalid bitmap")?,
      ErrorKind::InvalidLength => f.write_str("invalid length prefix")?,
      ErrorKind::TooLong { length, max } => write!(f, "length {length} exceeds maximum {max}")?,
      ErrorKind::UndefinedField => f.write_str("field is not defined by the spec")?,
      ErrorKind::TrailingData => f.write_str("unexpected data after the last field")?,
      ErrorKind::MissingField => f.write_str("field is not present")?,
      ErrorKind::InvalidContent => f.write_str("content does not match the field format")?,
      ErrorKind::Overflow => f.write_str("value is out of range")?,
      ErrorKind::InvalidSpec => f.write_str("invalid field definition")?,
    }
    if self.field > 0 {
      write!(f, " (field {})", self.field)?;
    }
    if self.offset > 0 {
      write!(f, " at offset {}", self.offset)?;
    }
    Ok(())
  }
}

impl core::error::Error for Error {}
