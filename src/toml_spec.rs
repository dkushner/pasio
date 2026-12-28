use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use core::fmt;
use core::marker::PhantomData;

use serde::Deserialize;
use serde::de::value::MapAccessDeserializer;
use serde::de::{Deserializer, IntoDeserializer, MapAccess, Visitor};
use toml::Spanned;

use crate::{Content, Dialect, Encoding, FieldSpec, LengthUnit, Pad, Prefix, Spec, Tertiary};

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

  fn at(text: &str, offset: Option<usize>, message: String) -> Self {
    let before = offset.and_then(|offset| text.get(..offset));
    TomlError {
      line: before.map(|before| before.matches('\n').count() + 1),
      message,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct SpecFile {
  standard: Standard,
  dialect: Spanned<Entry<Preset, DialectTable>>,
  #[serde(default)]
  header: u16,
  #[serde(default)]
  tertiary: Tertiary,
  #[serde(default)]
  fixed_secondary: bool,
  #[serde(default)]
  fields: BTreeMap<String, Spanned<Entry<String, FieldTable>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Standard {
  None,
  Iso87,
  Iso93,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Preset {
  Ascii,
  AsciiBinary,
  Bcd,
  Ebcdic,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DialectTable {
  base: Preset,
  mti: Option<Encoding>,
  bitmap: Option<Encoding>,
  numeric: Option<Encoding>,
  text: Option<Encoding>,
  track: Option<Encoding>,
  binary: Option<Encoding>,
  prefix: Option<Prefix>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldTable {
  format: String,
  encoding: Option<Encoding>,
  prefix: Option<Prefix>,
  pad: Option<Pad>,
  unit: Option<LengthUnit>,
}

/// A value written as a string, or as a table when it needs more than the string can say.
enum Entry<S, T> {
  Short(S),
  Table(T),
}

impl<'de, S: Deserialize<'de>, T: Deserialize<'de>> Deserialize<'de> for Entry<S, T> {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    struct EntryVisitor<S, T>(PhantomData<(S, T)>);

    impl<'de, S: Deserialize<'de>, T: Deserialize<'de>> Visitor<'de> for EntryVisitor<S, T> {
      type Value = Entry<S, T>;

      fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a string or a table")
      }

      fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
        S::deserialize(value.into_deserializer()).map(Entry::Short)
      }

      fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        T::deserialize(MapAccessDeserializer::new(map)).map(Entry::Table)
      }
    }

    deserializer.deserialize_any(EntryVisitor(PhantomData))
  }
}

impl Preset {
  fn dialect(&self) -> Dialect {
    match self {
      Preset::Ascii => Dialect::ASCII,
      Preset::AsciiBinary => Dialect::ASCII_BINARY,
      Preset::Bcd => Dialect::BCD,
      Preset::Ebcdic => Dialect::EBCDIC,
    }
  }
}

impl Entry<Preset, DialectTable> {
  fn resolve(&self) -> Result<Dialect, String> {
    let table = match self {
      Entry::Short(preset) => return Ok(preset.dialect()),
      Entry::Table(table) => table,
    };
    let base = table.base.dialect();
    let dialect = Dialect {
      mti: table.mti.unwrap_or(base.mti),
      bitmap: table.bitmap.unwrap_or(base.bitmap),
      numeric: table.numeric.unwrap_or(base.numeric),
      text: table.text.unwrap_or(base.text),
      track: table.track.unwrap_or(base.track),
      binary: table.binary.unwrap_or(base.binary),
      prefix: table.prefix.unwrap_or(base.prefix),
    };
    let parts = [
      ("mti", dialect.mti, false),
      ("bitmap", dialect.bitmap, true),
      ("numeric", dialect.numeric, false),
      ("text", dialect.text, false),
      ("track", dialect.track, false),
      ("binary", dialect.binary, true),
    ];
    match parts
      .iter()
      .find(|(_, encoding, bytes)| holds_bytes(*encoding) != *bytes)
    {
      Some((name, _, true)) => Err(format!(
        "`{name}` holds bytes, so its encoding must be binary, hex-ascii or hex-ebcdic"
      )),
      Some((name, _, false)) => Err(format!(
        "`{name}` holds characters, so its encoding must be ascii, ebcdic037, ebcdic1047 or bcd"
      )),
      None => Ok(dialect),
    }
  }
}

impl Entry<String, FieldTable> {
  fn resolve(&self, dialect: &Dialect) -> Result<FieldSpec, String> {
    let format = match self {
      Entry::Short(format) => format,
      Entry::Table(table) => &table.format,
    };
    let mut field = dialect
      .field(format)
      .map_err(|_| format!("`{format}` is not a valid format"))?;
    if let Entry::Table(table) = self {
      field.encoding = table.encoding.unwrap_or(field.encoding);
      field.prefix = table.prefix.unwrap_or(field.prefix);
      field.pad = table.pad.unwrap_or(field.pad);
      field.unit = table.unit.unwrap_or(field.unit);
    }
    if holds_bytes(field.encoding) != (field.content == Content::Binary) {
      return Err(format!("`{format}` cannot use this encoding"));
    }
    Ok(field)
  }
}

fn holds_bytes(encoding: Encoding) -> bool {
  matches!(
    encoding,
    Encoding::Binary | Encoding::HexAscii | Encoding::HexEbcdic
  )
}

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
    let file: SpecFile = toml::from_str(text).map_err(|error| {
      let offset = error.span().map(|span| span.start);
      TomlError::at(text, offset, error.message().to_string())
    })?;
    let dialect = file.dialect.get_ref().resolve();
    let dialect =
      dialect.map_err(|message| TomlError::at(text, Some(file.dialect.span().start), message))?;
    let base = match file.standard {
      Standard::None => Spec::empty(dialect),
      Standard::Iso87 => Spec::iso87(dialect),
      Standard::Iso93 => Spec::iso93(dialect),
    };
    let mut spec = base
      .header(file.header.into())
      .tertiary(file.tertiary)
      .fixed_secondary(file.fixed_secondary);
    for (key, entry) in &file.fields {
      let fail = |message| {
        let message = format!("field {key}: {message}");
        TomlError::at(text, Some(entry.span().start), message)
      };
      let number = key
        .parse()
        .ok()
        .filter(|number: &u8| number.to_string() == *key)
        .ok_or_else(|| fail("the key must be a number from 2 to 192".to_string()))?;
      let field = entry.get_ref().resolve(&dialect).map_err(fail)?;
      spec = spec
        .with(number, field)
        .map_err(|_| fail("the key must be a number from 2 to 192".to_string()))?;
    }
    Ok(spec)
  }
}
