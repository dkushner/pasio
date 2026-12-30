use alloc::vec::Vec;

use crate::encoding::Prefix;
use crate::error::{Error, ErrorKind};

/// How messages are delimited on a stream connection.
///
/// ```
/// use pasio::Framing;
///
/// let received = b"\x00\x04 ab \x00\x02c";
/// let frame = Framing::BINARY_2.split(received)?.unwrap();
/// assert_eq!(frame.message, b" ab ");
/// assert_eq!(Framing::BINARY_2.split(frame.rest)?, None);
/// # Ok::<(), pasio::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Framing {
  /// The representation of the length.
  pub prefix: Prefix,
  /// The size of the length in bytes, at most 4 for a binary one and 8 otherwise.
  pub width: u8,
  /// Bytes between the length and the message. They are skipped, and written as zero.
  pub reserved: u8,
  /// Whether the length counts itself and the reserved bytes.
  pub inclusive: bool,
  /// A byte that ends each message, such as ETX (`0x03`). The length counts it, but it is not part of
  /// the message. An empty message has none.
  pub trailer: Option<u8>,
  /// The largest accepted message. This bounds what a peer can make you buffer.
  pub max: u32,
}

/// A message taken off a buffer by [`Framing::split`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Frame<'a> {
  /// The message, without its length.
  pub message: &'a [u8],
  /// The bytes after it.
  pub rest: &'a [u8],
}

impl core::fmt::Debug for Frame<'_> {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(
      f,
      "Frame({} bytes, {} left)",
      self.message.len(),
      self.rest.len()
    )
  }
}

impl Framing {
  /// A two byte big-endian length.
  pub const BINARY_2: Self = Framing {
    prefix: Prefix::Binary,
    width: 2,
    reserved: 0,
    inclusive: false,
    trailer: None,
    max: 65_535,
  };
  /// A four byte big-endian length.
  pub const BINARY_4: Self = Framing {
    width: 4,
    ..Self::BINARY_2
  };
  /// A two byte big-endian length followed by two reserved bytes, as Visa uses.
  pub const BINARY_2_RESERVED_2: Self = Framing {
    reserved: 2,
    ..Self::BINARY_2
  };
  /// Four ASCII digits.
  pub const ASCII_4: Self = Framing {
    prefix: Prefix::Ascii,
    width: 4,
    ..Self::BINARY_2
  };
  /// Four ASCII hexadecimal characters.
  pub const HEX_4: Self = Framing {
    prefix: Prefix::HexAscii,
    ..Self::ASCII_4
  };
  /// Two bytes of packed decimal.
  pub const BCD_2: Self = Framing {
    prefix: Prefix::Bcd,
    ..Self::BINARY_2
  };

  /// The largest width that this prefix supports.
  pub(crate) fn widest(&self) -> u8 {
    match self.prefix {
      Prefix::Binary | Prefix::BinaryLittleEndian => 4,
      _ => 8,
    }
  }

  /// Takes the first message off a buffer.
  ///
  /// Returns `None` until the whole message is there. An empty message is a keepalive on
  /// many networks.
  ///
  /// # Errors
  ///
  /// Fails if the length is malformed or too large, or if the trailer is not where the length says.
  /// The stream cannot be resynchronised after that, so close the connection.
  #[inline]
  pub fn split<'a>(&self, buf: &'a [u8]) -> Result<Option<Frame<'a>>, Error> {
    let width = usize::from(self.width);
    if self.width > self.widest() {
      return Err(Error::new(ErrorKind::InvalidSpec, 0, 0));
    }
    let Some(prefix) = buf.get(..width) else {
      return Ok(None);
    };
    let invalid = Error::new(ErrorKind::InvalidLength, 0, 0);
    let mut length = self.prefix.read(prefix).ok_or(invalid)?;
    let start = width + usize::from(self.reserved);
    if self.inclusive {
      length = length.checked_sub(start as u32).ok_or(invalid)?;
    }
    let trailer = self.trailer.filter(|_| length > 0);
    length -= u32::from(trailer.is_some());
    if length > self.max {
      return Err(Error::new(
        ErrorKind::TooLong {
          length,
          max: self.max,
        },
        0,
        0,
      ));
    }
    let end = start + length as usize;
    let Some(message) = buf.get(start..end) else {
      return Ok(None);
    };
    let mut rest = &buf[end..];
    if let Some(trailer) = trailer {
      match rest.split_first() {
        None => return Ok(None),
        Some((last, after)) if *last == trailer => rest = after,
        Some(_) => return Err(invalid),
      }
    }
    Ok(Some(Frame { message, rest }))
  }

  /// Appends a message with its length in front.
  ///
  /// # Errors
  ///
  /// Fails if the message is longer than allowed or than the length can express.
  pub fn write(&self, message: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
    let length = u32::try_from(message.len()).unwrap_or(u32::MAX);
    let too_long = Error::new(
      ErrorKind::TooLong {
        length,
        max: self.max,
      },
      0,
      0,
    );
    if length > self.max {
      return Err(too_long);
    }
    let trailer = self.trailer.filter(|_| length > 0);
    let own = u32::from(self.width) + u32::from(self.reserved);
    let declared = length
      .saturating_add(u32::from(trailer.is_some()))
      .saturating_add(if self.inclusive { own } else { 0 });
    let start = out.len();
    if !self.prefix.write(self.width, declared, out) {
      out.truncate(start);
      return Err(too_long);
    }
    out.resize(out.len() + usize::from(self.reserved), 0);
    out.extend_from_slice(message);
    out.extend(trailer);
    Ok(())
  }
}
