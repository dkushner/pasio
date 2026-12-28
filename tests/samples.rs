use std::fs;
use std::path::Path;

use pasio::{Dialect, Encoding, Error, ErrorKind, Mti, Pad, Prefix, Spec};

struct Sample {
  name: String,
  spec: Spec,
  bytes: Vec<u8>,
  mti: String,
  fields: Vec<(u8, String)>,
}

fn spec(name: &str) -> Result<Spec, Error> {
  let ascii = Dialect::ASCII;
  let mixed = Dialect::ASCII_BINARY;
  let bcd = Dialect::BCD;
  Ok(match name {
    "iso87 ascii" => Spec::iso87(ascii),
    "iso87 ascii-fixed-secondary" => Spec::iso87(ascii).fixed_secondary(true),
    "iso87 ebcdic-hex" => Spec::iso87(Dialect {
      bitmap: Encoding::HexEbcdic,
      binary: Encoding::HexEbcdic,
      ..Dialect::EBCDIC
    }),
    "moov-0100-mixed" => Spec::iso87(mixed)
      .with(19, mixed.field("n 3")?.encoding(Encoding::Bcd))?
      .with(
        49,
        mixed.field("n 3")?.encoding(Encoding::Bcd).pad(Pad::Right),
      )?
      .with(55, mixed.field("b...999")?)?,
    "moov-1234-bcd" => Spec::empty(bcd)
      .with(2, bcd.field("n 4")?)?
      .with(3, bcd.field("n....3")?)?,
    "unionpay-0200-bcd" => Spec::iso87(bcd)
      .header(11)
      .with(22, bcd.field("n 3")?.pad(Pad::Right))?
      .with(60, bcd.field("n...999")?.pad(Pad::Right))?,
    other => panic!("unknown spec {other}"),
  })
}

fn load() -> Vec<Sample> {
  let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples");
  let mut paths: Vec<_> = fs::read_dir(directory)
    .unwrap()
    .map(|entry| entry.unwrap().path())
    .filter(|path| path.extension().is_some_and(|extension| extension == "txt"))
    .collect();
  paths.sort();
  assert!(paths.len() >= 7);
  paths.iter().map(|path| read(path)).collect()
}

fn read(path: &Path) -> Sample {
  let (mut name, mut hex, mut mti, mut fields) = ("", String::new(), "", Vec::new());
  let text = fs::read_to_string(path).unwrap();
  for line in text.lines() {
    match line.split_once(' ').unwrap() {
      ("spec", value) => name = value,
      ("mti", value) => mti = value,
      ("hex", value) => hex.push_str(value),
      ("field", value) => {
        let (number, value) = value.split_once(' ').unwrap_or((value, ""));
        fields.push((number.parse().unwrap(), value.to_owned()));
      }
      _ => {}
    }
  }
  Sample {
    name: path.file_stem().unwrap().to_string_lossy().into_owned(),
    spec: spec(name).unwrap(),
    bytes: unhex(&hex),
    mti: mti.to_owned(),
    fields,
  }
}

fn unhex(text: &str) -> Vec<u8> {
  (0..text.len())
    .step_by(2)
    .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
    .collect()
}

#[test]
fn fields_match_the_published_values() {
  for sample in load() {
    let message = sample.spec.parse(&sample.bytes).expect(&sample.name);
    assert_eq!(message.mti().to_string(), sample.mti, "{}", sample.name);
    let actual: Vec<_> = message
      .fields()
      .map(|field| (field.number(), field.text().unwrap().into_owned()))
      .collect();
    assert_eq!(actual, sample.fields, "{}", sample.name);
    assert_eq!(message.validate(), Ok(()), "{}", sample.name);
  }
}

#[test]
fn rebuilding_from_the_values_gives_the_same_bytes() {
  for sample in load() {
    let mti = u16::from_str_radix(&sample.mti, 16).unwrap();
    let mut draft = sample.spec.draft(Mti::new(mti));
    let header = sample.spec.parse(&sample.bytes).unwrap().header();
    draft.header(header).unwrap();
    for (number, value) in sample.fields.iter().rev() {
      draft.set(*number, value).unwrap();
    }
    assert_eq!(draft.to_vec(), sample.bytes, "{}", sample.name);
  }
}

#[test]
fn an_untouched_edit_gives_the_same_bytes() {
  for sample in load() {
    let message = sample.spec.parse(&sample.bytes).unwrap();
    assert_eq!(message.edit().to_vec(), sample.bytes, "{}", sample.name);
  }
}

#[test]
fn every_truncation_is_reported() {
  for sample in load() {
    for length in 0..sample.bytes.len() {
      let error = sample.spec.parse(&sample.bytes[..length]).unwrap_err();
      assert_eq!(
        error.kind(),
        ErrorKind::Truncated,
        "{} at {length}",
        sample.name
      );
    }
  }
}

#[test]
fn length_prefixes_can_be_replaced() -> Result<(), Error> {
  let dialect = Dialect::ASCII;
  let spec = Spec::empty(dialect).with(2, dialect.field("n..19")?.prefix(Prefix::Binary))?;
  let message = spec.parse(b"01004000000000000000\x03424")?;
  assert_eq!(message.require(2)?.as_str()?, "424");
  Ok(())
}
