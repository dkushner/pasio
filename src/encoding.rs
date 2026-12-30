use alloc::vec::Vec;

/// How the content of a field is represented on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[cfg_attr(
  feature = "serde",
  derive(serde::Deserialize),
  serde(rename_all = "kebab-case")
)]
pub enum Encoding {
  /// One ASCII character per byte. Bytes above 127 pass through untouched.
  Ascii,
  /// EBCDIC with code page 037.
  Ebcdic037,
  /// EBCDIC with code page 1047, the variant jPOS uses.
  Ebcdic1047,
  /// Packed decimal, two digits per byte. In track data the nibble D is the separator.
  Bcd,
  /// Raw bytes.
  Binary,
  /// Bytes written as pairs of ASCII hexadecimal characters.
  HexAscii,
  /// Bytes written as pairs of EBCDIC hexadecimal characters.
  HexEbcdic,
}

/// How a length prefix is represented on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[cfg_attr(
  feature = "serde",
  derive(serde::Deserialize),
  serde(rename_all = "kebab-case")
)]
pub enum Prefix {
  /// One ASCII digit per byte.
  Ascii,
  /// One EBCDIC digit per byte.
  Ebcdic,
  /// Two digits per byte, with a leading zero when the digit count is odd.
  Bcd,
  /// Big-endian integer using one byte for every two digits.
  Binary,
  /// Little-endian integer using one byte for every two digits.
  BinaryLittleEndian,
  /// ASCII hexadecimal characters.
  HexAscii,
}

impl Prefix {
  pub(crate) const fn width(self, digits: u8) -> u8 {
    match self {
      Prefix::Ascii | Prefix::Ebcdic | Prefix::HexAscii => digits,
      Prefix::Bcd | Prefix::Binary | Prefix::BinaryLittleEndian => digits.div_ceil(2),
    }
  }

  #[inline]
  pub(crate) fn read(self, bytes: &[u8]) -> Option<u32> {
    match self {
      Prefix::Ascii => bytes
        .iter()
        .try_fold(0, |n, b| decimal(n, b.wrapping_sub(b'0'))),
      Prefix::Ebcdic => bytes
        .iter()
        .try_fold(0, |n, b| decimal(n, b.wrapping_sub(0xf0))),
      Prefix::Bcd => bytes
        .iter()
        .try_fold(0, |n, b| decimal(decimal(n, b >> 4)?, b & 15)),
      Prefix::Binary => Some(bytes.iter().fold(0, |n, b| n << 8 | u32::from(*b))),
      Prefix::BinaryLittleEndian => Some(bytes.iter().rev().fold(0, |n, b| n << 8 | u32::from(*b))),
      Prefix::HexAscii => bytes
        .iter()
        .try_fold(0, |n, b| Some(n << 4 | u32::from(hex_digit(*b)?))),
    }
  }

  pub(crate) fn write(self, width: u8, mut value: u32, out: &mut Vec<u8>) -> bool {
    let start = out.len();
    out.resize(start + usize::from(width), 0);
    for byte in out[start..].iter_mut().rev() {
      *byte = match self {
        Prefix::Ascii => b'0' + take(&mut value, 10),
        Prefix::Ebcdic => 0xf0 + take(&mut value, 10),
        Prefix::Bcd => take(&mut value, 10) | take(&mut value, 10) << 4,
        Prefix::Binary | Prefix::BinaryLittleEndian => take(&mut value, 256),
        Prefix::HexAscii => HEX[usize::from(take(&mut value, 16))],
      };
    }
    if self == Prefix::BinaryLittleEndian {
      out[start..].reverse();
    }
    value == 0
  }
}

#[inline]
fn decimal(total: u32, digit: u8) -> Option<u32> {
  (digit < 10).then(|| total * 10 + u32::from(digit))
}

fn take(value: &mut u32, base: u32) -> u8 {
  let digit = *value % base;
  *value /= base;
  digit as u8
}

pub(crate) const HEX: &[u8; 16] = b"0123456789ABCDEF";

#[inline]
pub(crate) fn hex_digit(byte: u8) -> Option<u8> {
  match byte {
    b'0'..=b'9' => Some(byte - b'0'),
    b'A'..=b'F' => Some(byte - b'A' + 10),
    b'a'..=b'f' => Some(byte - b'a' + 10),
    _ => None,
  }
}

const REPEAT: u64 = 0x0101_0101_0101_0101;

/// Decodes eight ASCII hexadecimal characters at once.
#[inline]
fn hex_word(bytes: [u8; 8]) -> Option<u32> {
  let word = u64::from_be_bytes(bytes);
  if word & (0x80 * REPEAT) != 0 {
    return None;
  }
  let above = |limit: u8, word: u64| word + u64::from(0x80 - limit) * REPEAT;
  let between =
    |low: u8, high: u8, word: u64| above(low, word) & !above(high + 1, word) & (0x80 * REPEAT);
  let digits = between(b'0', b'9', word);
  let letters = between(b'a', b'f', word | (0x20 * REPEAT));
  if digits | letters != 0x80 * REPEAT {
    return None;
  }
  let nibbles = (word & (0x0f * REPEAT)) + (letters >> 7) * 9;
  let pairs = (nibbles | nibbles >> 4) & 0x00ff_00ff_00ff_00ff;
  let quads = (pairs | pairs >> 8) & 0x0000_ffff_0000_ffff;
  Some((quads | quads >> 16) as u32)
}

/// Reads a 64 bit bitmap whose width is given by [`bitmap_width`].
#[inline]
pub(crate) fn read_bitmap(encoding: Encoding, bytes: &[u8]) -> Option<u64> {
  match encoding {
    Encoding::HexAscii => {
      let (high, low) = bytes.split_first_chunk::<8>()?;
      Some(u64::from(hex_word(*high)?) << 32 | u64::from(hex_word(*low.first_chunk()?)?))
    }
    Encoding::HexEbcdic => bytes.iter().try_fold(0, |n, b| {
      Some(n << 4 | u64::from(hex_digit(EBCDIC_037[usize::from(*b)])?))
    }),
    _ => Some(u64::from_be_bytes(*bytes.first_chunk()?)),
  }
}

pub(crate) const fn bitmap_width(encoding: Encoding) -> usize {
  match encoding {
    Encoding::HexAscii | Encoding::HexEbcdic => 16,
    _ => 8,
  }
}

/// Appends raw bytes in a byte oriented encoding.
pub(crate) fn write_bytes(encoding: Encoding, bytes: &[u8], out: &mut Vec<u8>) {
  match encoding {
    Encoding::HexAscii | Encoding::HexEbcdic => {
      for byte in bytes {
        for digit in [byte >> 4, byte & 15] {
          let ascii = HEX[usize::from(digit)];
          out.push(if encoding == Encoding::HexEbcdic {
            TO_EBCDIC_037[usize::from(ascii)]
          } else {
            ascii
          });
        }
      }
    }
    _ => out.extend_from_slice(bytes),
  }
}

/// Maps one wire byte of a character encoding to Latin-1.
#[inline]
pub(crate) fn to_latin1(encoding: Encoding, byte: u8) -> u8 {
  match encoding {
    Encoding::Ebcdic037 | Encoding::HexEbcdic => EBCDIC_037[usize::from(byte)],
    Encoding::Ebcdic1047 => EBCDIC_1047[usize::from(byte)],
    _ => byte,
  }
}

/// Maps one Latin-1 byte to a character encoding.
#[inline]
pub(crate) fn from_latin1(encoding: Encoding, byte: u8) -> u8 {
  match encoding {
    Encoding::Ebcdic037 | Encoding::HexEbcdic => TO_EBCDIC_037[usize::from(byte)],
    Encoding::Ebcdic1047 => TO_EBCDIC_1047[usize::from(byte)],
    _ => byte,
  }
}

const EBCDIC_037: [u8; 256] = [
  0x00, 0x01, 0x02, 0x03, 0x9c, 0x09, 0x86, 0x7f, 0x97, 0x8d, 0x8e, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
  0x10, 0x11, 0x12, 0x13, 0x9d, 0x85, 0x08, 0x87, 0x18, 0x19, 0x92, 0x8f, 0x1c, 0x1d, 0x1e, 0x1f,
  0x80, 0x81, 0x82, 0x83, 0x84, 0x0a, 0x17, 0x1b, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x05, 0x06, 0x07,
  0x90, 0x91, 0x16, 0x93, 0x94, 0x95, 0x96, 0x04, 0x98, 0x99, 0x9a, 0x9b, 0x14, 0x15, 0x9e, 0x1a,
  0x20, 0xa0, 0xe2, 0xe4, 0xe0, 0xe1, 0xe3, 0xe5, 0xe7, 0xf1, 0xa2, 0x2e, 0x3c, 0x28, 0x2b, 0x7c,
  0x26, 0xe9, 0xea, 0xeb, 0xe8, 0xed, 0xee, 0xef, 0xec, 0xdf, 0x21, 0x24, 0x2a, 0x29, 0x3b, 0xac,
  0x2d, 0x2f, 0xc2, 0xc4, 0xc0, 0xc1, 0xc3, 0xc5, 0xc7, 0xd1, 0xa6, 0x2c, 0x25, 0x5f, 0x3e, 0x3f,
  0xf8, 0xc9, 0xca, 0xcb, 0xc8, 0xcd, 0xce, 0xcf, 0xcc, 0x60, 0x3a, 0x23, 0x40, 0x27, 0x3d, 0x22,
  0xd8, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0xab, 0xbb, 0xf0, 0xfd, 0xfe, 0xb1,
  0xb0, 0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x6f, 0x70, 0x71, 0x72, 0xaa, 0xba, 0xe6, 0xb8, 0xc6, 0xa4,
  0xb5, 0x7e, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0xa1, 0xbf, 0xd0, 0xdd, 0xde, 0xae,
  0x5e, 0xa3, 0xa5, 0xb7, 0xa9, 0xa7, 0xb6, 0xbc, 0xbd, 0xbe, 0x5b, 0x5d, 0xaf, 0xa8, 0xb4, 0xd7,
  0x7b, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0xad, 0xf4, 0xf6, 0xf2, 0xf3, 0xf5,
  0x7d, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e, 0x4f, 0x50, 0x51, 0x52, 0xb9, 0xfb, 0xfc, 0xf9, 0xfa, 0xff,
  0x5c, 0xf7, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0xb2, 0xd4, 0xd6, 0xd2, 0xd3, 0xd5,
  0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0xb3, 0xdb, 0xdc, 0xd9, 0xda, 0x9f,
];

const EBCDIC_1047: [u8; 256] = {
  let mut table = EBCDIC_037;
  table[0x5f] = b'^';
  table[0xad] = b'[';
  table[0xb0] = 0xac;
  table[0xba] = 0xdd;
  table[0xbb] = 0xa8;
  table[0xbd] = b']';
  table
};

const TO_EBCDIC_037: [u8; 256] = invert(&EBCDIC_037);
const TO_EBCDIC_1047: [u8; 256] = invert(&EBCDIC_1047);

const fn invert(table: &[u8; 256]) -> [u8; 256] {
  let mut inverse = [0; 256];
  let mut index = 0;
  while index < 256 {
    inverse[table[index] as usize] = index as u8;
    index += 1;
  }
  inverse
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn hex_word_agrees_with_digit_lookup_for_every_byte() {
    for byte in 0..=255u8 {
      for position in 0..8 {
        let mut text = *b"01aF9b3C";
        text[position] = byte;
        let expected = text
          .iter()
          .try_fold(0u32, |n, b| Some(n << 4 | u32::from(hex_digit(*b)?)));
        assert_eq!(hex_word(text), expected, "byte {byte:#x} at {position}");
      }
    }
  }

  #[test]
  fn ebcdic_tables_are_permutations() {
    for encoding in [Encoding::Ebcdic037, Encoding::Ebcdic1047] {
      for byte in 0..=255 {
        assert_eq!(from_latin1(encoding, to_latin1(encoding, byte)), byte);
      }
    }
  }

  #[test]
  fn ebcdic_1047_moves_the_brackets() {
    assert_eq!(from_latin1(Encoding::Ebcdic1047, b'['), 0xad);
    assert_eq!(from_latin1(Encoding::Ebcdic1047, b']'), 0xbd);
    assert_eq!(from_latin1(Encoding::Ebcdic037, b'['), 0xba);
    assert_eq!(from_latin1(Encoding::Ebcdic037, b']'), 0xbb);
  }

  #[test]
  fn prefixes_round_trip() {
    for prefix in [
      Prefix::Ascii,
      Prefix::Ebcdic,
      Prefix::Bcd,
      Prefix::Binary,
      Prefix::BinaryLittleEndian,
      Prefix::HexAscii,
    ] {
      for value in [0, 7, 10, 99, 100, 255, 999] {
        let mut out = Vec::new();
        assert!(prefix.write(prefix.width(3), value, &mut out));
        assert_eq!(prefix.read(&out), Some(value), "{prefix:?}");
      }
    }
  }
}
