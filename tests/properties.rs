use pasio::{Dialect, Encoding, ErrorKind, Length, Message, Mti, Pad, Spec, Tertiary};
use proptest::collection::{btree_map, vec};
use proptest::prelude::*;

fn specs() -> Vec<Spec> {
  let hex_ebcdic = Dialect {
    bitmap: Encoding::HexEbcdic,
    binary: Encoding::HexEbcdic,
    ..Dialect::EBCDIC
  };
  let extended = Dialect::BCD;
  let right = extended.field("n...999").unwrap().pad(Pad::Right);
  vec![
    Spec::iso87(Dialect::ASCII),
    Spec::iso93(Dialect::ASCII_BINARY),
    Spec::iso87(Dialect::BCD).header(5),
    Spec::iso93(Dialect::EBCDIC),
    Spec::iso87(hex_ebcdic).fixed_secondary(true),
    Spec::iso93(extended)
      .tertiary(Tertiary::Contiguous)
      .with(192, right)
      .unwrap(),
    Spec::iso93(extended)
      .tertiary(Tertiary::InField65)
      .with(130, right)
      .unwrap(),
  ]
}

fn exercise(message: &Message<'_>) {
  for field in message.fields() {
    let _ = (
      field.text(),
      field.bytes(),
      field.as_u64(),
      field.as_signed(),
    );
    let _ = (
      field.leading_digits(8),
      field.validate(),
      field.len(),
      field.as_str(),
    );
    assert_eq!(message.get(field.number()).unwrap().wire(), field.wire());
  }
}

/// Values that suit the field, derived from arbitrary digits.
fn value(spec: &Spec, number: u8, digits: &str) -> Option<String> {
  let field = spec.field(number)?;
  let hex = spec.draft(Mti::default()).set(number, "00").is_ok();
  match field.length {
    Length::Fixed(size) => {
      let size = size as usize;
      let text: String = digits.chars().cycle().take(size).collect();
      let mut draft = spec.draft(Mti::default());
      let signed = format!("C{text}");
      let pairs = text.repeat(2);
      [text, signed, pairs]
        .into_iter()
        .find(|text| draft.set(number, text).is_ok())
    }
    Length::Variable { max, .. } => {
      let size = digits.len().min(max as usize) & if hex { !1 } else { !0 };
      Some(digits[..size].to_owned())
        .filter(|text| spec.draft(Mti::default()).set(number, text).is_ok())
    }
  }
}

/// Copies every field into a message of another spec that defines all of them.
fn copied(message: &Message<'_>, spec: &Spec) -> Vec<u8> {
  let mut draft = spec.draft(message.mti());
  for field in message.fields() {
    draft.copy(&field).unwrap();
  }
  draft.to_vec()
}

proptest! {
  #![proptest_config(ProptestConfig::with_cases(2000))]

  #[test]
  fn arbitrary_bytes_never_panic(bytes in vec(any::<u8>(), 0..400), which in 0..7usize) {
    let spec = &specs()[which];
    if let Ok(message) = spec.parse_prefix(&bytes) {
      exercise(&message);
      let _ = message.edit().to_vec();
    }
  }

  #[test]
  fn damaged_messages_never_panic(
    fields in btree_map(2..=192u8, "[0-9]{1,40}", 0..20),
    damage in vec((any::<prop::sample::Index>(), any::<u8>()), 1..4),
    which in 0..7usize,
  ) {
    let spec = &specs()[which];
    let mut draft = spec.draft(Mti::new(0x0200));
    for (number, digits) in &fields {
      if let Some(value) = value(spec, *number, digits) {
        draft.set(*number, &value).unwrap();
      }
    }
    let mut bytes = draft.to_vec();
    for (position, byte) in damage {
      let position = position.index(bytes.len());
      bytes[position] = byte;
    }
    if let Ok(message) = spec.parse_prefix(&bytes) {
      exercise(&message);
      let rebuilt = message.edit().to_vec();
      let again = spec.parse(&rebuilt).unwrap();
      prop_assert!(message.fields().map(|f| f.wire()).eq(again.fields().map(|f| f.wire())));
    }
  }

  #[test]
  fn built_messages_read_back(
    fields in btree_map(2..=192u8, "[0-9]{1,40}", 0..60),
    cut in any::<prop::sample::Index>(),
    which in 0..7usize,
  ) {
    let spec = &specs()[which];
    let mut draft = spec.draft(Mti::new(0x0420));
    let mut expected = Vec::new();
    for (number, digits) in &fields {
      if *number == 65 {
        continue;
      }
      if let Some(value) = value(spec, *number, digits) {
        draft.set(*number, &value).unwrap();
        expected.push((*number, value));
      }
    }
    let bytes = draft.to_vec();
    let message = spec.parse(&bytes).unwrap();
    let actual: Vec<_> = message
      .fields()
      .map(|field| (field.number(), field.text().unwrap().into_owned()))
      .collect();
    prop_assert_eq!(&actual, &expected);
    prop_assert!(message.validate().is_ok());
    prop_assert_eq!(message.edit().to_vec(), &bytes[..]);
    prop_assert_eq!(copied(&message, spec), &bytes[..]);

    let cut = cut.index(bytes.len());
    prop_assert_eq!(spec.parse(&bytes[..cut]).unwrap_err().kind(), ErrorKind::Truncated);
  }
}
