use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use core::marker::PhantomData;

use serde::Deserialize;
use serde::de::value::MapAccessDeserializer;
use serde::de::{DeserializeSeed, Deserializer, Error, IntoDeserializer, MapAccess, Visitor};

use crate::{
  Content, Dialect, Encoding, FieldSpec, Framing, LengthUnit, MAX_FIELD, Pad, Prefix, Spec,
  Tertiary,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct SpecFile {
  standard: Standard,
  #[serde(deserialize_with = "dialect")]
  dialect: Dialect,
  #[serde(default)]
  header: u16,
  #[serde(default)]
  tertiary: Tertiary,
  #[serde(default)]
  fixed_secondary: bool,
  #[serde(default, deserialize_with = "fields")]
  fields: BTreeMap<u8, Entry<String, FieldTable>>,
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

fn dialect<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Dialect, D::Error> {
  let entry = Entry::<Preset, DialectTable>::deserialize(deserializer)?;
  entry.resolve().map_err(D::Error::custom)
}

fn fields<'de, D: Deserializer<'de>>(
  deserializer: D,
) -> Result<BTreeMap<u8, Entry<String, FieldTable>>, D::Error> {
  struct FieldsVisitor;

  impl<'de> Visitor<'de> for FieldsVisitor {
    type Value = BTreeMap<u8, Entry<String, FieldTable>>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
      f.write_str("a table of fields")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
      let mut fields = BTreeMap::new();
      while let Some(FieldNumber(number)) = map.next_key()? {
        let field = map.next_value_seed(FieldNumber(number))?;
        if fields.insert(number, field).is_some() {
          return Err(A::Error::custom(format!("field {number} is defined twice")));
        }
      }
      Ok(fields)
    }
  }

  deserializer.deserialize_map(FieldsVisitor)
}

struct FieldNumber(u8);

impl<'de> Deserialize<'de> for FieldNumber {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    let key = String::deserialize(deserializer)?;
    let number = key.parse().ok();
    let number = number.filter(|number: &u8| number.to_string() == key);
    let number = number.filter(|number| (2..=MAX_FIELD).contains(number));
    number.map(FieldNumber).ok_or_else(|| {
      D::Error::custom(format!(
        "field {key}: the key must be a number from 2 to {MAX_FIELD}"
      ))
    })
  }
}

/// Reads the definition of the field with this number, so that errors can name it.
impl<'de> DeserializeSeed<'de> for FieldNumber {
  type Value = Entry<String, FieldTable>;

  fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
    let entry = Entry::<String, FieldTable>::deserialize(deserializer)?;
    // Whether a definition is valid does not depend on the dialect, which may come later.
    let checked = entry.resolve(&Dialect::ASCII);
    let checked =
      checked.map_err(|message| D::Error::custom(format!("field {}: {message}", self.0)));
    checked.map(|_| entry)
  }
}

/// Reads a spec as part of a larger configuration, with the same keys and values as
/// [`Spec::from_toml`](https://docs.rs/pasio/latest/pasio/struct.Spec.html#method.from_toml).
///
/// Requires the `serde` feature.
impl<'de> Deserialize<'de> for Spec {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    let file = SpecFile::deserialize(deserializer)?;
    let base = match file.standard {
      Standard::None => Spec::empty(file.dialect),
      Standard::Iso87 => Spec::iso87(file.dialect),
      Standard::Iso93 => Spec::iso93(file.dialect),
    };
    let mut spec = base
      .header(file.header.into())
      .tertiary(file.tertiary)
      .fixed_secondary(file.fixed_secondary);
    for (number, entry) in &file.fields {
      let field = entry.resolve(&file.dialect).map_err(D::Error::custom)?;
      spec = spec.with(*number, field).map_err(D::Error::custom)?;
    }
    Ok(spec)
  }
}

#[derive(Deserialize)]
enum FramingName {
  #[serde(rename = "binary-2")]
  Binary2,
  #[serde(rename = "binary-4")]
  Binary4,
  #[serde(rename = "binary-2-reserved-2")]
  Binary2Reserved2,
  #[serde(rename = "ascii-4")]
  Ascii4,
  #[serde(rename = "hex-4")]
  Hex4,
  #[serde(rename = "bcd-2")]
  Bcd2,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FramingTable {
  prefix: Prefix,
  width: u8,
  #[serde(default)]
  reserved: u8,
  #[serde(default)]
  inclusive: bool,
  trailer: Option<u8>,
  #[serde(default = "default_max")]
  max: u32,
}

fn default_max() -> u32 {
  Framing::BINARY_2.max
}

/// Reads the name of a constant, such as `binary-2-reserved-2`, or a table with a `prefix`, a `width`
/// and any of `reserved`, `inclusive`, `trailer` and `max`.
///
/// Requires the `serde` feature.
impl<'de> Deserialize<'de> for Framing {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    let framing = match Entry::<FramingName, FramingTable>::deserialize(deserializer)? {
      Entry::Short(FramingName::Binary2) => Framing::BINARY_2,
      Entry::Short(FramingName::Binary4) => Framing::BINARY_4,
      Entry::Short(FramingName::Binary2Reserved2) => Framing::BINARY_2_RESERVED_2,
      Entry::Short(FramingName::Ascii4) => Framing::ASCII_4,
      Entry::Short(FramingName::Hex4) => Framing::HEX_4,
      Entry::Short(FramingName::Bcd2) => Framing::BCD_2,
      Entry::Table(table) => Framing {
        prefix: table.prefix,
        width: table.width,
        reserved: table.reserved,
        inclusive: table.inclusive,
        trailer: table.trailer,
        max: table.max,
      },
    };
    if !(1..=framing.widest()).contains(&framing.width) {
      return Err(D::Error::custom(format!(
        "the width must be from 1 to {} bytes with this prefix",
        framing.widest()
      )));
    }
    if framing.write(&[0], &mut Vec::new()).is_err() {
      return Err(D::Error::custom(
        "this framing has no room for a message, so raise `width` or `max`",
      ));
    }
    Ok(framing)
  }
}
