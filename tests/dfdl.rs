//! Checks against the messages published at <https://github.com/DFDLSchemas/ISO8583>.
//! `tests/samples/README.md` explains how to run this.

use std::path::PathBuf;
use std::{env, fs};

use pasio::{Dialect, Encoding, Error, Spec};

fn spec(edition: &str, unpacked: bool) -> Result<Spec, Error> {
  let bitmap = if unpacked {
    Encoding::HexAscii
  } else {
    Encoding::Binary
  };
  let dialect = Dialect {
    bitmap,
    ..Dialect::ASCII_BINARY
  };
  if edition == "1993" {
    return Ok(Spec::iso93(dialect));
  }
  let mut spec = Spec::iso87(dialect);
  for (number, format) in [
    (28, "an 8"),
    (29, "an 8"),
    (30, "an 8"),
    (31, "an 8"),
    (97, "n 16"),
  ] {
    spec = spec.with(number, dialect.field(format)?)?;
  }
  Ok(spec)
}

/// Reads elements named like `ProcessingCode_003` with their declared type.
fn expected(infoset: &str) -> Vec<(u8, String, String)> {
  let mut fields = Vec::new();
  for element in infoset.split("\n") {
    let Some((name, rest)) = element
      .trim()
      .strip_prefix('<')
      .and_then(|e| e.split_once(' '))
    else {
      continue;
    };
    let digits = name.len().saturating_sub(3);
    let Some(number) = name.get(digits..).and_then(|n| n.parse().ok()) else {
      continue;
    };
    if name.starts_with("Bit") {
      continue;
    }
    let kind = rest.split("xs:").last().unwrap().split('"').next().unwrap();
    let value = rest.split_once('>').unwrap().1.split('<').next().unwrap();
    fields.push((number, kind.to_owned(), value.to_owned()));
  }
  fields
}

/// Undoes the calendar and number conversions of the infoset.
fn matches(kind: &str, expected: &str, actual: &str) -> bool {
  let digits = |text: &str| {
    text
      .chars()
      .filter(char::is_ascii_digit)
      .collect::<String>()
  };
  match kind {
    "decimal" => actual.parse::<u64>().ok() == expected.parse().ok(),
    "time" => digits(&expected[..8]) == actual,
    "date" => digits(&expected[2..10]) == actual,
    "dateTime" => digits(&expected[2..19]) == actual,
    "hexBinary" => expected.eq_ignore_ascii_case(actual),
    _ => expected == actual,
  }
}

#[test]
#[ignore = "needs a local copy of the DFDL test data"]
fn fields_match_the_dfdl_infosets() {
  let root = PathBuf::from(env::var("PASIO_DFDL").expect("PASIO_DFDL points at the repository"));
  let mut compared = 0;
  for (edition, count) in [("1987", 3), ("1993", 2)] {
    for number in 1..=count {
      for suffix in ["", "_Unpacked"] {
        let name = format!("ISO8583_{edition}_Test_Data_{number}{suffix}");
        let data = root.join(format!("{edition}/TestData_{edition}/{name}.txt"));
        let infoset = root.join(format!("{edition}/TestInfosets_{edition}/{name}.xml"));
        let bytes = fs::read(data).unwrap();
        let expected = expected(&fs::read_to_string(infoset).unwrap());

        let spec = spec(edition, !suffix.is_empty()).unwrap();
        let message = spec.parse(&bytes).expect(&name);
        assert_eq!(message.fields().count(), expected.len(), "{name}");
        for (field, (number, kind, value)) in message.fields().zip(&expected) {
          assert_eq!(field.number(), *number, "{name}");
          let actual = field.text().unwrap();
          assert!(
            matches(kind, value, &actual),
            "{name} {number}: {actual} is not {value}"
          );
          compared += 1;
        }
      }
    }
  }
  println!("compared {compared} fields");
}
