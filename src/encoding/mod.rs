/// Strategies for encoding and decoding various message elements.
/// 
/// The modules are broken down by encoding. Each module is expected to 
/// provide a series of sub-modules containing encoding functions for the 
/// various element components it understands how to interact with.

pub mod ebcdic;

#[derive(Clone, Debug)]
#[cfg_attr(feature= "no-recursion-limit", derive(Default))]
pub struct DecodeContext {
  #[cfg(not(feature = "no-recursion-limit"))]
  recurse_count: u32,
}

#[cfg(not(feature = "no-recursion-limit"))]
impl Default for DecodeContext {
  #[inline]
  fn default() -> DecodeContext {
    DecodeContext { 
      recurse_count: crate::RECURSION_LIMIT,
    }
  }
}