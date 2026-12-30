#![cfg(feature = "toml")]

use std::error::Error;

use pasio::{Dialect, Encoding, Framing, LengthUnit, Pad, Prefix, Spec, Tertiary};

const TERMINAL: &str = include_str!("../examples/terminal.toml");

#[track_caller]
fn same(text: &str, expected: &Spec) {
  let spec = Spec::from_toml(text).unwrap();
  assert_eq!(format!("{spec:?}"), format!("{expected:?}"));
}

#[test]
fn every_option_matches_the_spec_built_in_code() -> Result<(), Box<dyn Error>> {
  let dialect = Dialect {
    mti: Encoding::Ebcdic037,
    bitmap: Encoding::HexEbcdic,
    numeric: Encoding::Ascii,
    text: Encoding::Ebcdic1047,
    track: Encoding::Ascii,
    binary: Encoding::HexAscii,
    prefix: Prefix::HexAscii,
  };
  let field = dialect
    .field("n..11")?
    .encoding(Encoding::Bcd)
    .prefix(Prefix::Ebcdic)
    .pad(Pad::Right)
    .unit(LengthUnit::WireBytes);
  let expected = Spec::iso93(dialect)
    .header(5)
    .tertiary(Tertiary::InField65)
    .fixed_secondary(true)
    .with(32, field)?
    .with(130, dialect.field("b...255")?)?;
  let text = r#"
    standard = "iso93"
    header = 5
    tertiary = "in-field-65"
    fixed-secondary = true

    [dialect]
    base = "bcd"
    mti = "ebcdic037"
    bitmap = "hex-ebcdic"
    numeric = "ascii"
    text = "ebcdic1047"
    track = "ascii"
    binary = "hex-ascii"
    prefix = "hex-ascii"

    [fields]
    130 = "b...255"

    [fields.32]
    format = "n..11"
    encoding = "bcd"
    prefix = "ebcdic"
    pad = "right"
    unit = "wire-bytes"
  "#;
  same(text, &expected);
  Ok(())
}

#[test]
fn presets_match_the_dialects() {
  for (name, dialect) in [
    ("ascii", Dialect::ASCII),
    ("ascii-binary", Dialect::ASCII_BINARY),
    ("bcd", Dialect::BCD),
    ("ebcdic", Dialect::EBCDIC),
  ] {
    let text = |standard| format!("standard = '{standard}'\ndialect = '{name}'");
    same(&text("iso87"), &Spec::iso87(dialect));
    same(&text("iso93"), &Spec::iso93(dialect));
    same(&text("none"), &Spec::empty(dialect));
  }
}

#[test]
fn the_example_file_reads_a_published_message() -> Result<(), Box<dyn Error>> {
  let sample = include_str!("samples/unionpay-0200-bcd.txt");
  let hex: String = sample
    .lines()
    .filter_map(|line| line.strip_prefix("hex "))
    .collect();
  let bytes = (0..hex.len())
    .step_by(2)
    .map(|at| u8::from_str_radix(&hex[at..at + 2], 16))
    .collect::<Result<Vec<_>, _>>()?;
  let spec = Spec::from_toml(TERMINAL)?;
  let message = spec.parse(&bytes)?;
  assert_eq!(message.require(22)?.text()?, "021");
  assert_eq!(message.require(60)?.text()?, "2200000800050");
  Ok(())
}

#[test]
fn the_readme_file_matches_the_spec_built_in_code() -> Result<(), Box<dyn Error>> {
  let readme = include_str!("../README.md");
  let text: Vec<_> = readme
    .lines()
    .skip_while(|line| *line != "```toml")
    .skip(1)
    .take_while(|line| *line != "```")
    .collect();
  let dialect = Dialect {
    prefix: Prefix::Binary,
    ..Dialect::BCD
  };
  let expected = Spec::iso87(dialect)
    .header(5)
    .with(22, dialect.field("n 3")?.pad(Pad::Right))?
    .with(41, dialect.field("ans 8")?.encoding(Encoding::Ebcdic1047))?
    .with(55, dialect.field("b...255")?)?;
  same(&text.join("\n"), &expected);
  Ok(())
}

#[derive(Debug, serde::Deserialize)]
struct Connection {
  address: String,
  framing: Framing,
  spec: Spec,
}

#[test]
fn a_spec_can_be_part_of_a_larger_file() {
  let text = |format| {
    format!(
      "address = 'issuer'\nframing = 'bcd-2'\n[spec]\nstandard = 'iso87'\ndialect = 'bcd'\n[spec.fields]\n55 = '{format}'"
    )
  };
  let connection: Connection = toml::from_str(&text("b...255")).unwrap();
  let expected = Spec::iso87(Dialect::BCD)
    .with(55, Dialect::BCD.field("b...255").unwrap())
    .unwrap();
  assert_eq!(connection.address, "issuer");
  assert_eq!(connection.framing, Framing::BCD_2);
  assert_eq!(format!("{:?}", connection.spec), format!("{expected:?}"));

  let error = toml::from_str::<Connection>(&text("b-255")).unwrap_err();
  assert!(error.message().contains("field 55: `b-255`"), "{error}");
  assert!(error.to_string().contains("line 7"), "{error}");
}

#[derive(Debug, serde::Deserialize)]
struct Stream {
  framing: Framing,
}

#[test]
fn framing_is_a_name_or_a_table() {
  for (text, framing) in [
    ("'binary-2'", Framing::BINARY_2),
    ("'binary-4'", Framing::BINARY_4),
    ("'binary-2-reserved-2'", Framing::BINARY_2_RESERVED_2),
    ("'ascii-4'", Framing::ASCII_4),
    ("'hex-4'", Framing::HEX_4),
    ("'bcd-2'", Framing::BCD_2),
    ("{ prefix = 'binary', width = 2 }", Framing::BINARY_2),
    (
      "{ prefix = 'ebcdic', width = 8, reserved = 3, inclusive = true, trailer = 3, max = 900 }",
      Framing {
        prefix: Prefix::Ebcdic,
        width: 8,
        reserved: 3,
        inclusive: true,
        trailer: Some(3),
        max: 900,
      },
    ),
  ] {
    let stream: Stream = toml::from_str(&format!("framing = {text}")).unwrap();
    assert_eq!(stream.framing, framing, "{text}");
  }
  for (text, message) in [
    ("'binary-3'", "binary-3"),
    ("{ prefix = 'binary' }", "missing field `width`"),
    ("{ prefix = 'binary', width = 0 }", "from 1 to 4"),
    ("{ prefix = 'binary', width = 5 }", "from 1 to 4"),
    (
      "{ prefix = 'binary-little-endian', width = 5 }",
      "from 1 to 4",
    ),
    ("{ prefix = 'ascii', width = 9 }", "from 1 to 8"),
    ("{ prefix = 'ascii', width = 4, size = 4 }", "size"),
    ("{ prefix = 'ascii', width = 4, max = 0 }", "no room"),
    (
      "{ prefix = 'ascii', width = 1, reserved = 8, inclusive = true }",
      "no room",
    ),
  ] {
    let error = toml::from_str::<Stream>(&format!("framing = {text}")).unwrap_err();
    assert!(error.message().contains(message), "{text}\n{error}");
  }
}

#[test]
fn mistakes_are_reported_with_their_line() {
  let head = "standard = 'iso87'\ndialect = 'bcd'\n";
  for (text, line, message) in [
    ("dialect = 'bcd'", Some(1), "missing field `standard`"),
    ("standard = 'iso87'", Some(1), "missing field `dialect`"),
    ("standard = 'iso86'\ndialect = 'bcd'", Some(1), "iso86"),
    ("standard = 'iso87'\ndialect = 'morse'", Some(2), "morse"),
    (
      "standard = 'iso87'\ndialect = 7",
      Some(2),
      "a string or a table",
    ),
    (
      "standard = 'iso87'\ndialect = { base = 'bcd', bitmap = 'ascii' }",
      Some(2),
      "`bitmap` holds bytes",
    ),
    (
      "standard = 'iso87'\ndialect = { base = 'bcd', numeric = 'binary' }",
      Some(2),
      "`numeric` holds characters",
    ),
    (&format!("{head}heather = 5"), Some(3), "heather"),
    (&format!("{head}header = -1"), Some(3), "-1"),
    (&format!("{head}header = "), Some(3), ""),
    (
      &format!("{head}[fields]\n2 = 'n-19'"),
      Some(4),
      "field 2: `n-19`",
    ),
    (
      &format!("{head}[fields]\n2 = 'q 19'"),
      Some(4),
      "field 2: `q 19`",
    ),
    (&format!("{head}[fields]\n1 = 'n 6'"), Some(4), "2 to 192"),
    (&format!("{head}[fields]\n193 = 'n 6'"), Some(4), "2 to 192"),
    (&format!("{head}[fields]\n300 = 'n 6'"), Some(4), "2 to 192"),
    (&format!("{head}[fields]\n02 = 'n 6'"), Some(4), "2 to 192"),
    (&format!("{head}[fields]\npan = 'n 6'"), Some(4), "2 to 192"),
    (
      &format!("{head}[fields]\n2 = 'n 6'\n2 = 'n 7'"),
      Some(5),
      "duplicate",
    ),
    (
      &format!("{head}[fields]\n2 = {{ pad = 'left' }}"),
      Some(4),
      "format",
    ),
    (
      &format!("{head}[fields]\n2 = {{ format = 'n 6', pad = 'up' }}"),
      Some(4),
      "up",
    ),
    (
      &format!("{head}[fields]\n2 = {{ format = 'n 6', padding = 'left' }}"),
      Some(4),
      "padding",
    ),
    (
      &format!("{head}[fields]\n2 = {{ format = 'n 6', encoding = 'binary' }}"),
      Some(4),
      "field 2: `n 6` cannot use this encoding",
    ),
  ] {
    let error = Spec::from_toml(text).unwrap_err();
    assert!(error.to_string().contains(message), "{text}\n{error}");
    assert_eq!(error.line(), line, "{text}\n{error}");
    println!("{error}");
  }
}
