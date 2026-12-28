use core::fmt;

/// A message type indicator, held as four packed decimal digits.
///
/// ```
/// use pasio::{Class, Function, Mti};
///
/// const PURCHASE: Mti = Mti::new(0x0200);
/// assert_eq!(PURCHASE.class(), Class::Financial);
/// assert_eq!(PURCHASE.function(), Function::Request);
/// assert_eq!(PURCHASE.response(), Some(Mti::new(0x0210)));
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Mti(u16);

/// The edition of the standard, from the first digit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Version {
  Iso1987,
  Iso1993,
  Iso2003,
  National,
  Private,
  Reserved(u8),
}

/// The purpose of the message, from the second digit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Class {
  Authorization,
  Financial,
  FileActions,
  Reversal,
  Reconciliation,
  Administrative,
  FeeCollection,
  NetworkManagement,
  Reserved(u8),
}

/// The role of the message in its exchange, from the third digit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Function {
  Request,
  RequestResponse,
  Advice,
  AdviceResponse,
  Notification,
  NotificationAck,
  Instruction,
  InstructionAck,
  Reserved(u8),
}

/// Who began the exchange, from the fourth digit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Origin {
  Acquirer,
  AcquirerRepeat,
  Issuer,
  IssuerRepeat,
  Other,
  OtherRepeat,
  Reserved(u8),
}

impl Mti {
  /// Creates an indicator from its digits written as a hexadecimal literal, such as `0x0200`.
  ///
  /// # Panics
  ///
  /// Panics if any digit is above nine. In a constant this is a compile error.
  pub const fn new(digits: u16) -> Self {
    match Self::from_packed(digits.to_be_bytes()) {
      Some(mti) => mti,
      None => panic!("message type indicator digits must be decimal"),
    }
  }

  #[inline]
  pub(crate) const fn from_packed(bytes: [u8; 2]) -> Option<Self> {
    let value = u16::from_be_bytes(bytes);
    let carries = (value as u32 + 0x6666) ^ value as u32 ^ 0x6666;
    if carries & 0x1_1110 == 0 {
      Some(Mti(value))
    } else {
      None
    }
  }

  #[inline]
  pub(crate) fn from_ascii(bytes: [u8; 4]) -> Option<Self> {
    let word = u32::from_be_bytes(bytes);
    if word & 0xf0f0_f0f0 != 0x3030_3030 {
      return None;
    }
    let pairs = (word & 0x0f0f_0f0f) | (word & 0x0f0f_0f0f) >> 4;
    Self::from_packed([(pairs >> 16) as u8, pairs as u8])
  }

  const fn digit(self, position: u32) -> u8 {
    (self.0 >> (12 - position * 4)) as u8 & 15
  }

  /// The indicator as packed digits, so that `0200` is `0x0200`.
  pub const fn packed(self) -> u16 {
    self.0
  }

  /// The indicator as ASCII digits.
  pub const fn to_ascii(self) -> [u8; 4] {
    [
      b'0' + self.digit(0),
      b'0' + self.digit(1),
      b'0' + self.digit(2),
      b'0' + self.digit(3),
    ]
  }

  /// The edition of the standard.
  pub const fn version(self) -> Version {
    match self.digit(0) {
      0 => Version::Iso1987,
      1 => Version::Iso1993,
      2 => Version::Iso2003,
      8 => Version::National,
      9 => Version::Private,
      other => Version::Reserved(other),
    }
  }

  /// The purpose of the message.
  pub const fn class(self) -> Class {
    match self.digit(1) {
      1 => Class::Authorization,
      2 => Class::Financial,
      3 => Class::FileActions,
      4 => Class::Reversal,
      5 => Class::Reconciliation,
      6 => Class::Administrative,
      7 => Class::FeeCollection,
      8 => Class::NetworkManagement,
      other => Class::Reserved(other),
    }
  }

  /// The role of the message in its exchange.
  pub const fn function(self) -> Function {
    match self.digit(2) {
      0 => Function::Request,
      1 => Function::RequestResponse,
      2 => Function::Advice,
      3 => Function::AdviceResponse,
      4 => Function::Notification,
      5 => Function::NotificationAck,
      6 => Function::Instruction,
      7 => Function::InstructionAck,
      other => Function::Reserved(other),
    }
  }

  /// Who began the exchange.
  pub const fn origin(self) -> Origin {
    match self.digit(3) {
      0 => Origin::Acquirer,
      1 => Origin::AcquirerRepeat,
      2 => Origin::Issuer,
      3 => Origin::IssuerRepeat,
      4 => Origin::Other,
      5 => Origin::OtherRepeat,
      other => Origin::Reserved(other),
    }
  }

  /// The indicator that answers this one, or `None` if this is already an answer.
  ///
  /// Repeats are answered like the original, so `0401` gives `0410`.
  pub const fn response(self) -> Option<Mti> {
    let function = self.digit(2);
    if function > 7 || function % 2 == 1 {
      return None;
    }
    let repeat = match self.digit(3) {
      1 | 3 | 5 => 1,
      _ => 0,
    };
    Some(Mti(self.0 + 0x10 - repeat))
  }
}

impl fmt::Display for Mti {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{:04x}", self.0)
  }
}

impl fmt::Debug for Mti {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "Mti({self})")
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use alloc::format;

  #[test]
  fn accepts_exactly_the_decimal_indicators() {
    for value in 0..=u16::MAX {
      let decimal = format!("{value:04x}").bytes().all(|b| b.is_ascii_digit());
      let mti = Mti::from_packed(value.to_be_bytes());
      assert_eq!(mti.is_some(), decimal, "{value:04x}");
      if let Some(mti) = mti {
        assert_eq!(Mti::from_ascii(mti.to_ascii()), Some(mti));
      }
    }
  }

  #[test]
  fn rejects_ascii_that_is_not_a_digit() {
    for byte in (0..=255u8).filter(|b| !b.is_ascii_digit()) {
      for position in 0..4 {
        let mut text = *b"0200";
        text[position] = byte;
        assert_eq!(Mti::from_ascii(text), None);
      }
    }
  }

  #[test]
  fn answers_requests_only() {
    assert_eq!(Mti::new(0x0401).response(), Some(Mti::new(0x0410)));
    assert_eq!(Mti::new(0x0420).response(), Some(Mti::new(0x0430)));
    assert_eq!(Mti::new(0x0210).response(), None);
    assert_eq!(Mti::new(0x0290).response(), None);
  }
}
