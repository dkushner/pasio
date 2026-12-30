use pasio::{
  Dialect, Encoding, Error, ErrorKind, Framing, LengthUnit, Mti, Pad, Prefix, Spec, Tertiary,
};

const REQUEST: Mti = Mti::new(0x0200);

fn ascii() -> Spec {
  Spec::iso87(Dialect::ASCII)
}

#[track_caller]
fn rejects(spec: &Spec, bytes: &[u8], kind: ErrorKind, field: u8) {
  let error = spec.parse(bytes).unwrap_err();
  assert_eq!((error.kind(), error.field()), (kind, field));
}

#[test]
fn malformed_structure_is_rejected() {
  let spec = ascii();
  rejects(&spec, b"", ErrorKind::Truncated, 0);
  rejects(&spec, b"02x04000000000000000", ErrorKind::InvalidMti, 0);
  rejects(&spec, b"0200400000000000000G", ErrorKind::InvalidBitmap, 0);
  rejects(
    &spec,
    b"02004000000000000000 24",
    ErrorKind::InvalidLength,
    2,
  );
  rejects(
    &spec,
    b"02004000000000000000-14",
    ErrorKind::InvalidLength,
    2,
  );
  rejects(
    &spec,
    b"0200400000000000000020",
    ErrorKind::TooLong {
      length: 20,
      max: 19,
    },
    2,
  );
  rejects(
    &spec,
    b"0200400000000000000002424",
    ErrorKind::TrailingData,
    0,
  );
  rejects(
    &Spec::iso87(Dialect::BCD),
    b"\x0a\x00",
    ErrorKind::InvalidMti,
    0,
  );
}

#[test]
fn a_field_without_a_definition_is_rejected_because_its_end_is_unknown() {
  let spec = Spec::empty(Dialect::ASCII);
  rejects(
    &spec,
    b"020040000000000000000142",
    ErrorKind::UndefinedField,
    2,
  );
}

#[test]
fn data_after_the_message_is_tolerated_on_request() -> Result<(), Error> {
  let spec = ascii();
  let bytes = b"02004000000000000000024242\n";
  let message = spec.parse_prefix(bytes)?;
  assert_eq!(message.wire_len(), 24);
  assert_eq!(message.wire(), &bytes[..24]);
  Ok(())
}

#[test]
fn lowercase_bitmaps_are_accepted() -> Result<(), Error> {
  let upper = ascii()
    .parse(b"0200000000000000A000840978")?
    .fields()
    .count();
  let lower = ascii()
    .parse(b"0200000000000000a000840978")?
    .fields()
    .count();
  assert_eq!((upper, lower), (2, 2));
  Ok(())
}

#[test]
fn a_message_may_have_no_fields() -> Result<(), Error> {
  let spec = ascii();
  let message = spec.parse(b"08000000000000000000")?;
  assert_eq!(message.fields().count(), 0);
  assert_eq!(message.edit().to_vec(), b"08000000000000000000");
  Ok(())
}

#[test]
fn an_empty_variable_field_is_present() -> Result<(), Error> {
  let spec = ascii();
  let message = spec.parse(b"0200400000000000000000")?;
  let field = message.require(2)?;
  assert!(field.is_empty());
  assert_eq!(field.text()?, "");
  assert!(field.as_u64().is_err());
  assert_eq!(field.leading_digits(6), None);
  Ok(())
}

#[test]
fn bitmaps_are_never_reported_as_fields() -> Result<(), Error> {
  let spec = ascii();
  let mut draft = spec.draft(REQUEST);
  let bytes = draft.set(70, "301")?.to_vec();
  let message = spec.parse(&bytes)?;
  assert!(!message.contains(1));
  assert!(
    [0, 1, 193, 255]
      .iter()
      .all(|number| message.get(*number).is_none())
  );
  assert_eq!(
    message
      .fields()
      .map(|field| field.number())
      .collect::<Vec<_>>(),
    [70]
  );
  Ok(())
}

#[test]
fn odd_packed_values_drop_the_filler_on_the_right_side() -> Result<(), Error> {
  let dialect = Dialect::BCD;
  let left = Spec::empty(dialect).with(2, dialect.field("n..19")?)?;
  let right = Spec::empty(dialect).with(2, dialect.field("n..19")?.pad(Pad::Right))?;
  let head = [0x02, 0x00, 0x40, 0, 0, 0, 0, 0, 0, 0, 0x03];
  let left_bytes = [&head[..], &[0x01, 0x23]].concat();
  let right_bytes = [&head[..], &[0x12, 0x30]].concat();
  assert_eq!(left.parse(&left_bytes)?.require(2)?.text()?, "123");
  assert_eq!(right.parse(&right_bytes)?.require(2)?.text()?, "123");
  assert_eq!(left.parse(&left_bytes)?.require(2)?.len(), 3);
  assert_eq!(left.parse(&left_bytes)?.require(2)?.as_u64()?, 123);
  assert_eq!(right.draft(REQUEST).set(2, "123")?.to_vec(), right_bytes);
  Ok(())
}

#[test]
fn a_length_may_count_bytes_instead_of_digits() -> Result<(), Error> {
  let dialect = Dialect {
    prefix: Prefix::Binary,
    ..Dialect::BCD
  };
  let field = dialect.field("n..19")?.unit(LengthUnit::WireBytes);
  let spec = Spec::empty(dialect).with(2, field)?;
  let bytes = [0x02, 0x00, 0x40, 0, 0, 0, 0, 0, 0, 0, 0x02, 0x12, 0x34];
  assert_eq!(spec.parse(&bytes)?.require(2)?.text()?, "1234");
  assert_eq!(spec.draft(REQUEST).set(2, "1234")?.to_vec(), bytes);
  assert!(spec.draft(REQUEST).set(2, "123").is_err());
  Ok(())
}

#[test]
fn signed_amounts_keep_their_sign_in_every_dialect() -> Result<(), Error> {
  for dialect in [Dialect::ASCII, Dialect::BCD, Dialect::EBCDIC] {
    let spec = Spec::iso87(dialect);
    let bytes = spec
      .draft(REQUEST)
      .set(28, "D1500")?
      .set(29, "C00000007")?
      .to_vec();
    let message = spec.parse(&bytes)?;
    assert_eq!(message.require(28)?.text()?, "D00001500");
    assert_eq!(message.require(28)?.as_signed()?, -1500);
    assert_eq!(message.require(29)?.as_signed()?, 7);
    assert_eq!(message.require(28)?.len(), 9);
    message.validate()?;
  }
  Ok(())
}

#[test]
fn a_signed_amount_is_one_sign_and_then_digits() {
  for dialect in [Dialect::ASCII, Dialect::BCD, Dialect::EBCDIC] {
    let spec = Spec::iso87(dialect);
    for value in ["", "D", "150", "+150", "D0000C150", "DD0000150", "D150D"] {
      let mut draft = spec.draft(REQUEST);
      let error = draft.set(28, value).unwrap_err();
      assert_eq!(
        error.kind(),
        ErrorKind::InvalidContent,
        "accepted {value:?}"
      );
    }
  }
}

#[test]
fn numbers_that_do_not_fit_are_an_error() -> Result<(), Error> {
  let spec = ascii();
  let bytes = spec.draft(REQUEST).set(90, &"9".repeat(42))?.to_vec();
  let error = spec.parse(&bytes)?.require(90)?.as_u64().unwrap_err();
  assert_eq!(error.kind(), ErrorKind::Overflow);
  Ok(())
}

#[test]
fn leading_digits_stop_at_a_separator() -> Result<(), Error> {
  for dialect in [Dialect::ASCII, Dialect::BCD, Dialect::EBCDIC] {
    let spec = Spec::iso87(dialect);
    let bytes = spec.draft(REQUEST).set(35, "4242424=2912")?.to_vec();
    let message = spec.parse(&bytes)?;
    let track = message.require(35)?;
    assert_eq!(track.leading_digits(6), Some(424_242));
    assert_eq!(track.leading_digits(8), None);
    assert_eq!(track.leading_digits(20), None);
    assert_eq!(track.text()?, "4242424=2912");
  }
  Ok(())
}

#[test]
fn tertiary_bitmaps_work_in_both_positions() -> Result<(), Error> {
  let dialect = Dialect::ASCII;
  for tertiary in [Tertiary::Contiguous, Tertiary::InField65] {
    let spec = Spec::iso87(dialect)
      .tertiary(tertiary)
      .with(130, dialect.field("n 4")?)?;
    let mut draft = spec.draft(REQUEST);
    draft.set(3, "000000")?.set(70, "301")?.set(130, "1234")?;
    let bytes = draft.to_vec();
    let expected: &[u8] = match tertiary {
      Tertiary::Contiguous => {
        b"0200A0000000000000008400000000000000400000000000000000000030\
          11234"
      }
      _ => {
        b"0200A0000000000000008400000000000000000000400000000000000030\
             11234"
      }
    };
    assert_eq!(
      String::from_utf8_lossy(&bytes),
      String::from_utf8_lossy(expected)
    );
    let message = spec.parse(&bytes)?;
    assert_eq!(message.require(130)?.as_u64()?, 1234);
    assert_eq!(message.edit().to_vec(), bytes);
    assert_eq!(message.edit().remove(130).to_vec(), {
      let mut smaller = spec.draft(REQUEST);
      smaller.set(3, "000000")?.set(70, "301")?.to_vec()
    });
  }
  Ok(())
}

#[test]
fn debug_output_and_errors_never_show_content() -> Result<(), Error> {
  let spec = ascii();
  let mut draft = spec.draft(REQUEST);
  draft
    .set(2, "4242424242424242")?
    .set(52, "0123456789ABCDEF")?;
  let bytes = draft.to_vec();
  let message = spec.parse(&bytes)?;
  let framed = [b"\x00\x04", &b"4242"[..]].concat();
  let shown = format!(
    "{message:?} {:?} {draft:?} {:?} {:?}",
    message.require(2)?,
    message.require(52)?.as_u64().unwrap_err(),
    Framing::BINARY_2.split(&framed)?,
  );
  assert!(
    !shown.contains("4242") && !shown.contains("ABCDEF"),
    "{shown}"
  );
  assert!(shown.contains("Field(2, len 16)"), "{shown}");
  Ok(())
}

#[test]
fn validation_finds_characters_the_type_forbids() -> Result<(), Error> {
  let spec = ascii();
  let message = spec.parse(b"0200200000000000000012A456")?;
  let error = message.validate().unwrap_err();
  assert_eq!(
    (error.kind(), error.field()),
    (ErrorKind::InvalidContent, 3)
  );
  Ok(())
}

#[test]
fn text_beyond_ascii_is_reported_or_passed_through() -> Result<(), Error> {
  let spec = ascii();
  let mut bytes = b"02000000000000800000".to_vec();
  bytes.extend([0xd6, 0xd0, b' ', b' ', b' ', b' ', b' ', b' ']);
  let message = spec.parse(&bytes)?;
  assert!(message.require(41)?.text().is_err());
  assert_eq!(message.require(41)?.raw()[..2], [0xd6, 0xd0]);
  assert_eq!(message.edit().to_vec(), bytes);
  Ok(())
}

#[test]
fn a_failed_change_leaves_the_draft_as_it_was() -> Result<(), Error> {
  let spec = ascii();
  let mut draft = spec.draft(REQUEST);
  draft.set(3, "1")?;
  let before = draft.to_vec();
  assert_eq!(
    draft.set(3, "x").unwrap_err().kind(),
    ErrorKind::InvalidContent
  );
  assert!(matches!(
    draft.set(3, "1234567").unwrap_err().kind(),
    ErrorKind::TooLong { .. }
  ));
  assert!(matches!(
    draft.set(2, &"1".repeat(20)).unwrap_err().kind(),
    ErrorKind::TooLong { .. }
  ));
  assert_eq!(
    draft.set(1, "1").unwrap_err().kind(),
    ErrorKind::UndefinedField
  );
  assert_eq!(
    draft.set(200, "1").unwrap_err().kind(),
    ErrorKind::UndefinedField
  );
  assert!(draft.set(52, "0123").is_err());
  assert!(draft.set(52, "012").is_err());
  assert!(draft.set_bytes(52, &[0; 7]).is_err());
  assert!(draft.set_bytes(3, b"000001").is_err());
  assert_eq!(draft.to_vec(), before);
  assert_eq!(draft.remove(0).remove(255).to_vec(), before);
  Ok(())
}

#[test]
fn dropping_the_last_high_field_drops_the_secondary_bitmap() -> Result<(), Error> {
  let spec = ascii();
  let bytes = spec.draft(REQUEST).set(3, "1")?.set(70, "301")?.to_vec();
  let message = spec.parse(&bytes)?;
  assert_eq!(
    message.edit().remove(70).to_vec(),
    b"02002000000000000000000001"
  );
  Ok(())
}

#[test]
fn definitions_are_checked() -> Result<(), Error> {
  let dialect = Dialect::ASCII;
  for format in ["", "n", "n x", "q 6", "n 0", "n.......9", "x+n..9", "6 n"] {
    assert!(dialect.field(format).is_err(), "{format}");
  }
  let field = dialect.field("n.9")?;
  assert!(Spec::empty(dialect).with(1, field).is_err());
  assert!(Spec::empty(dialect).with(193, field).is_err());
  assert!(Spec::empty(dialect).with(192, field).is_ok());
  Ok(())
}

#[test]
fn framing_variants_round_trip() -> Result<(), Error> {
  let inclusive = Framing {
    inclusive: true,
    ..Framing::BINARY_2_RESERVED_2
  };
  let ebcdic = Framing {
    prefix: Prefix::Ebcdic,
    ..Framing::ASCII_4
  };
  let little_endian = Framing {
    prefix: Prefix::BinaryLittleEndian,
    ..Framing::BINARY_4
  };
  let trailer = Framing {
    trailer: Some(3),
    ..Framing::BINARY_2
  };
  let inclusive_trailer = Framing {
    trailer: Some(3),
    ..inclusive
  };
  let cases: [(Framing, &[u8]); 11] = [
    (Framing::BINARY_2, b"\x00\x0b"),
    (Framing::BINARY_4, b"\x00\x00\x00\x0b"),
    (Framing::BINARY_2_RESERVED_2, b"\x00\x0b\x00\x00"),
    (Framing::ASCII_4, b"0011"),
    (Framing::HEX_4, b"000B"),
    (Framing::BCD_2, b"\x00\x11"),
    (inclusive, b"\x00\x0f\x00\x00"),
    (ebcdic, b"\xf0\xf0\xf1\xf1"),
    (little_endian, b"\x0b\x00\x00\x00"),
    (trailer, b"\x00\x0c"),
    (inclusive_trailer, b"\x00\x10\x00\x00"),
  ];
  for (framing, prefix) in cases {
    let mut stream = Vec::new();
    framing.write(b"hello world", &mut stream)?;
    assert_eq!(framing.trailer.is_some(), stream.ends_with(b"\x03"));
    framing.write(b"", &mut stream)?;
    assert!(stream.starts_with(prefix), "{framing:?}");
    for length in 0..stream.len() - prefix.len() {
      assert_eq!(framing.split(&stream[..length])?, None);
    }
    let first = framing.split(&stream)?.unwrap();
    assert_eq!(first.message, b"hello world");
    let keepalive = framing.split(first.rest)?.unwrap();
    assert!(keepalive.message.is_empty() && keepalive.rest.is_empty());
  }
  Ok(())
}

#[test]
fn framing_rejects_lengths_that_cannot_be_right() {
  let small = Framing {
    max: 100,
    ..Framing::BINARY_2
  };
  let inclusive = Framing {
    inclusive: true,
    ..Framing::BINARY_2
  };
  assert!(matches!(
    small.split(b"\x00\x65").unwrap_err().kind(),
    ErrorKind::TooLong { .. }
  ));
  assert_eq!(
    inclusive.split(b"\x00\x01").unwrap_err().kind(),
    ErrorKind::InvalidLength
  );
  assert_eq!(
    Framing::ASCII_4.split(b"00a1").unwrap_err().kind(),
    ErrorKind::InvalidLength
  );
  let trailer = Framing {
    trailer: Some(3),
    ..small
  };
  assert_eq!(
    trailer.split(b"\x00\x03abc").unwrap_err().kind(),
    ErrorKind::InvalidLength
  );
  assert!(trailer.write(&[0; 100], &mut Vec::new()).is_ok());
  assert!(small.write(&[0; 101], &mut Vec::new()).is_err());
  assert!(Framing::BCD_2.write(&[0; 10_000], &mut Vec::new()).is_err());
}

#[test]
fn a_mixed_network_can_be_described_field_by_field() -> Result<(), Error> {
  let dialect = Dialect {
    mti: Encoding::Ascii,
    ..Dialect::BCD
  };
  let spec = Spec::empty(dialect)
    .with(2, dialect.field("n..19")?.prefix(Prefix::Binary))?
    .with(41, dialect.field("ans 8")?.encoding(Encoding::Ebcdic037))?;
  let bytes = spec
    .draft(REQUEST)
    .set(2, "4242424242424242")?
    .set(41, "AB")?
    .to_vec();
  assert_eq!(bytes[12..14], [16, 0x42]);
  assert_eq!(bytes[21..24], [0xc1, 0xc2, 0x40]);
  assert_eq!(spec.parse(&bytes)?.require(41)?.text()?, "AB      ");
  Ok(())
}

#[test]
fn removing_a_tertiary_bitmap_field_does_not_lose_later_changes() -> Result<(), Error> {
  let dialect = Dialect::ASCII;
  let spec = Spec::iso87(dialect)
    .tertiary(Tertiary::InField65)
    .with(130, dialect.field("n 4")?)?;
  let mut draft = spec.draft(REQUEST);
  let bytes = draft.remove(65).set(70, "301")?.set(130, "1234")?.to_vec();
  let message = spec.parse(&bytes)?;
  assert_eq!(message.require(70)?.as_u64()?, 301);
  assert_eq!(message.require(130)?.as_u64()?, 1234);
  Ok(())
}

#[test]
fn copied_fields_keep_their_value_in_every_dialect() -> Result<(), Error> {
  let dialects = [
    Dialect::ASCII,
    Dialect::ASCII_BINARY,
    Dialect::BCD,
    Dialect::EBCDIC,
  ];
  let specs = dialects.map(Spec::iso87);
  let mut messages = Vec::new();
  for spec in &specs {
    let mut draft = spec.draft(REQUEST);
    draft.set(2, "4111111111111111111")?.set(4, "1000")?;
    draft.set(28, "D00000100")?.set(41, "TERM 1")?.set(42, "")?;
    draft.set(35, "4111111111111111=30121010000000000")?;
    draft.set(43, "Café Athens")?.set(48, "Café")?;
    draft.set(52, "0123456789ABCDEF")?;
    messages.push(draft.to_vec());
  }
  for (from, bytes) in specs.iter().zip(&messages) {
    for (to, expected) in specs.iter().zip(&messages) {
      let message = from.parse(bytes)?;
      let mut draft = to.draft(message.mti());
      for field in message.fields() {
        draft.copy(&field)?;
      }
      assert_eq!(draft.to_vec(), *expected);
    }
  }
  Ok(())
}

#[test]
fn a_field_is_copied_only_if_its_value_fits() -> Result<(), Error> {
  let dialect = Dialect::ASCII;
  let source = Spec::empty(dialect)
    .with(41, dialect.field("ans 8")?)?
    .with(48, dialect.field("ans...999")?)?
    .with(55, dialect.field("b...255")?)?
    .with(60, dialect.field("n 3")?)?;
  let mut draft = source.draft(REQUEST);
  draft.set(41, "TERM 1")?.set(48, "12AB")?;
  let bytes = draft.set(55, "9F26")?.set(60, "012")?.to_vec();
  let message = source.parse(&bytes)?;

  let target = Spec::empty(dialect)
    .with(41, dialect.field("ans..15")?)?
    .with(48, dialect.field("b...255")?)?
    .with(55, dialect.field("ans...255")?)?;
  let mut copy = target.draft(REQUEST);
  let mut kind = |number| {
    let copied = copy.copy(&message.require(number).unwrap());
    copied.map(|_| ()).map_err(|error| error.kind())
  };
  assert_eq!(kind(41), Ok(()));
  assert_eq!(kind(48), Err(ErrorKind::InvalidContent));
  assert_eq!(kind(55), Err(ErrorKind::InvalidContent));
  assert_eq!(kind(60), Err(ErrorKind::UndefinedField));
  let copied = copy.to_vec();
  let copied = target.parse(&copied)?;
  assert_eq!(copied.require(41)?.text()?, "TERM 1");
  assert_eq!(copied.fields().count(), 1);
  Ok(())
}

#[test]
fn a_copied_number_is_not_filled_up_with_zeros() -> Result<(), Error> {
  let (old, new) = (Spec::iso87(Dialect::ASCII), Spec::iso93(Dialect::ASCII));
  for code in ["51", "  "] {
    let bytes = old.draft(REQUEST).set(39, code)?.to_vec();
    let message = old.parse(&bytes)?;
    let mut draft = new.draft(REQUEST);
    let error = draft.copy(&message.require(39)?).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidContent);
    assert_eq!(draft.to_vec(), new.draft(REQUEST).to_vec());
  }
  Ok(())
}

#[test]
fn a_tertiary_bitmap_is_not_a_field() -> Result<(), Error> {
  let dialect = Dialect::ASCII;
  for tertiary in [Tertiary::Contiguous, Tertiary::InField65] {
    let spec = Spec::iso87(dialect)
      .tertiary(tertiary)
      .with(130, dialect.field("n 4")?)?;
    let bytes = spec
      .draft(REQUEST)
      .set(70, "301")?
      .set(130, "1234")?
      .to_vec();
    let message = spec.parse(&bytes)?;
    assert!(!message.contains(65) && message.get(65).is_none());
    let numbers: Vec<_> = message.fields().map(|field| field.number()).collect();
    assert_eq!(numbers, [70, 130]);
  }
  Ok(())
}
