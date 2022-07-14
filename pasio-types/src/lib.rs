#![doc(html_root_url = "https://docs.rs/pasio-types/0.1.0")]

#![cfg_attr(not(feature = "std"), no_std)]

use bitmaps::Bitmap;

pub type FieldBitmap = Bitmap<64>;

#[derive(Clone, PartialEq)]
pub struct MessageTypeIndicator {
  pub version: Version,
  pub class: Class,
  pub function: Function,
  pub origin: Origin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Version {
  Reserved(u8),
  ISO1987,
  ISO1993,
  ISO2003,
  National,
  Private,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
  Reserved(u8),
  Authorization,
  Financial,
  FileActions,
  Reversal,
  Reconciliation,
  Administrative,
  FeeCollection,
  NetworkManagement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Function {
  Reserved(u8),
  Request,
  RequestResponse,
  Advice,
  AdviceResponse,
  Notification,
  NotificationAck,
  Instruction,
  InstructionAck
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Origin {
  Reserved(u8),
  Acquirer,
  AcquirerRepeat,
  Issuer,
  IssuerRepeat,
  Other,
  OtherRepeat,
}

#[derive(Clone, PartialEq, Debug, ::pasio::Message)]
pub struct ProcessingCode {
  #[pasio(bit = 1, repr = "an 2")]
  pub transaction_type: ::pasio::alloc::string::String,
  #[pasio(bit = 2, repr = "an 2")]
  pub account_type_primary: ::pasio::alloc::string::String,
  #[pasio(bit = 3, repr = "an 2")]
  pub account_type_secondary: ::pasio::alloc::string::String
}

#[derive(Clone, PartialEq, Debug, ::pasio::Message)]
pub struct AmountTransaction {
  #[pasio(bit = 1, repr = "n 3")]
  pub currency_code: u32,
  #[pasio(bit = 2, repr = "n 1")]
  pub minor_unit: u8,
  #[pasio(bit = 3, repr = "n 12")]
  pub value: u32
}