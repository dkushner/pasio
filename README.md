# pasio

Zero-copy ISO 8583 parsing for high-throughput message routers.

A parsed message is an index of field positions over the buffer you received. Nothing is copied or
decoded until you read it. The library has no required dependencies, uses no unsafe code and works
without the standard library.

## Reading a message

```rust
use pasio::{Class, Dialect, Spec};

// Build a spec once at startup and share it.
let spec = Spec::iso87(Dialect::ASCII);

let bytes = b"01007000000000000000164242424242424242123456000000000100";
let message = spec.parse(bytes)?;

assert_eq!(message.mti().class(), Class::Authorization);
assert_eq!(message.require(2)?.as_str()?, "4242424242424242");
assert_eq!(message.require(4)?.as_u64()?, 100);
assert!(message.get(39).is_none());
# Ok::<(), pasio::Error>(())
```

`as_str` never copies and works on ASCII fields. `text`, `bytes`, `as_u64` and `leading_digits`
work for every encoding.

## Routing

```rust
# use pasio::{Dialect, Spec};
# let spec = Spec::iso87(Dialect::ASCII);
# let bytes = b"01007000000000000000164242424242424242123456000000000100";
let message = spec.parse(bytes)?;
let account = message.get(2).or_else(|| message.get(35));
let bin = account.and_then(|field| field.leading_digits(8));
assert_eq!(bin, Some(42424242));
# Ok::<(), pasio::Error>(())
```

An account number is often absent from field 2 on card-present traffic, so this falls back to the
track in field 35. `examples/route.rs` shows a complete loop.

## Forwarding with changes

Fields you leave alone are copied byte for byte.

```rust
# use pasio::{Dialect, Spec};
# let spec = Spec::iso87(Dialect::ASCII);
# let bytes = b"01007000000000000000164242424242424242123456000000000100";
let message = spec.parse(bytes)?;
let mut forwarded = message.edit();
forwarded.set(11, "000349")?.set(32, "12345678901")?.remove(4);
let bytes = forwarded.to_vec();
# assert!(spec.parse(&bytes).is_ok());
# Ok::<(), pasio::Error>(())
```

If a message carries a MAC in field 64 or 128, changing it invalidates the MAC. Computing a new one
is up to you.

## Describing your network

No two networks agree on the details, so everything can be overridden. Field formats use the
notation of the standard.

```rust
use pasio::{Dialect, Encoding, Pad, Prefix, Spec};

let dialect = Dialect { prefix: Prefix::Binary, ..Dialect::BCD };
let spec = Spec::iso87(dialect)
  .header(5)
  .with(22, dialect.field("n 3")?.pad(Pad::Right))?
  .with(41, dialect.field("ans 8")?.encoding(Encoding::Ebcdic1047))?
  .with(55, dialect.field("b...255")?)?;
# Ok::<(), pasio::Error>(())
```

| Concern | Options |
| --- | --- |
| Content | ASCII, EBCDIC 037 and 1047, packed decimal, raw bytes, hexadecimal |
| Length prefixes | ASCII, EBCDIC, packed, binary, hexadecimal, from one to six digits |
| Odd packed values | Filler digit first or last |
| What a length counts | Digits or bytes |
| Bitmaps | Raw or hexadecimal, always-present secondary, tertiary after the secondary or in field 65 |
| Framing | Binary, ASCII, hexadecimal and packed lengths, inclusive or not, with reserved bytes |

Where published 1987 tables disagree, the built in one uses `x+n 8` for fields 28 to 31, `x+n 16`
for field 97 and eight bytes for field 65.

## Loading a spec from TOML

With the `toml` feature, a spec can come from a file, so changing a format needs no rebuild.

```rust
# #[cfg(feature = "toml")] {
use pasio::Spec;

let spec = Spec::from_toml(r#"
  standard = "iso87"
  dialect = { base = "bcd", prefix = "binary" }
  header = 5

  [fields]
  22 = { format = "n 3", pad = "right" }
  41 = { format = "ans 8", encoding = "ebcdic1047" }
  55 = "b...255"
"#)?;
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

| Key | Values |
| --- | --- |
| `standard` | `iso87`, `iso93`, or `none` to define every field yourself. Required |
| `dialect` | `ascii`, `ascii-binary`, `bcd` or `ebcdic`. Required |
| `header` | Bytes before the message type |
| `tertiary` | `absent`, `contiguous` or `in-field-65` |
| `fixed-secondary` | `true` if the secondary bitmap is always sent |
| `[fields]` | A format for each field number, added to the standard or replacing part of it |

To change parts of a dialect, write it as a table with a `base` and any of `mti`, `bitmap`,
`numeric`, `text`, `track`, `binary` and `prefix`. A field written as a table takes a `format` and
any of `encoding`, `prefix`, `pad` (`left` or `right`) and `unit` (`value` or `wire-bytes`).

Encodings are `ascii`, `ebcdic037`, `ebcdic1047`, `bcd`, `binary`, `hex-ascii` and `hex-ebcdic`.
Prefixes are `ascii`, `ebcdic`, `bcd`, `binary` and `hex-ascii`.

Unknown keys and values are errors that name the line. `examples/terminal.toml` is a complete file.

## What is checked

`parse` checks the structure: type, bitmaps, lengths, limits, undefined fields and trailing data. It
does not check content, since a router usually should not reject what it only passes on. Call
`validate` for that. Debug output and errors never include field content.

Not included: BER-TLV inside field 55, subfields, the composite fields of the 2003 edition, and MAC
or PIN cryptography.

## Performance

Medians for a 21 field purchase on one core of an i9-14900K under WSL 2, from `cargo bench`:

| Operation | ASCII | Packed | EBCDIC |
| --- | --- | --- | --- |
| Locate every field | 56 ns | 44 ns | 43 ns |
| Locate every field and get the BIN | 69 ns | 69 ns | 63 ns |
| Parse, change one field and write | 103 ns | 97 ns | 92 ns |
| Copy every field into a map of strings | 560 ns | 777 ns | 873 ns |

The last row is what eager decoding into owned values costs with this same parser. It is not a
measurement of any other library.

## Tests

`cargo test` covers published sample messages, edge cases and randomised input. See
[tests/samples](tests/samples/README.md) for where the samples come from.
