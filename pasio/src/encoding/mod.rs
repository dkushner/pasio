/// Strategies for encoding and decoding various message elements.
///
/// The modules are broken down by encoding. Each module is expected to
/// provide a series of sub-modules containing encoding functions for the
/// various element components it understands how to interact with.

pub trait Encoder: Sized {
    // Error type that will be raised when some issue occurs during encoding.
    type Error: Error;
}
