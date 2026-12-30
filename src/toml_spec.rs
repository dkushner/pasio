use alloc::string::{String, ToString};
use core::fmt;

use crate::Spec;

/// Why a TOML spec could not be loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TomlError {
  line: Option<usize>,
  message: String,
}

impl TomlError {
  /// The line the problem is on, counted from 1, if it can be tied to one.
  pub fn line(&self) -> Option<usize> {
    self.line
  }

  fn new(text: &str, error: &toml::de::Error) -> Self {
    let before = error.span().and_then(|span| text.get(..span.start));
    TomlError {
      line: before.map(|before| before.matches('\n').count() + 1),
      message: error.message().to_string(),
    }
  }
}

impl fmt::Display for TomlError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Some(line) = self.line {
      write!(f, "line {line}: ")?;
    }
    f.write_str(&self.message)
  }
}

impl core::error::Error for TomlError {}

impl Spec {
  /// Loads a spec from TOML. Requires the `toml` feature.
  ///
  /// `standard` and `dialect` are required and everything else is optional.
  ///
  /// ```
  /// use pasio::Spec;
  ///
  /// let spec = Spec::from_toml(r#"
  ///   standard = "iso87"
  ///   dialect = { base = "bcd", prefix = "binary" }
  ///   header = 5
  ///
  ///   [fields]
  ///   22 = { format = "n 3", pad = "right" }
  ///   55 = "b...255"
  /// "#)?;
  /// assert!(spec.field(55).is_some());
  ///
  /// let error = Spec::from_toml("standard = 'iso87'\ndialect = 'morse'").unwrap_err();
  /// assert_eq!(error.line(), Some(2));
  /// # Ok::<(), pasio::TomlError>(())
  /// ```
  ///
  /// # Errors
  ///
  /// Fails if the text is not valid TOML, has an unknown key or value, or defines a field
  /// that [`Spec::with`] would reject.
  pub fn from_toml(text: &str) -> Result<Self, TomlError> {
    toml::from_str(text).map_err(|error| TomlError::new(text, &error))
  }
}
