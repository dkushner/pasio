# pasio

[![License](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/dkushner/pasio/blob/main/LICENSE)
[![Crates.io](https://img.shields.io/crates/v/pasio.svg)](https://crates.io/crates/pasio)
[![Docs.rs](https://img.shields.io/docsrs/pasio.svg)](https://docs.rs/pasio)
[![Downloads](https://img.shields.io/crates/d/pasio.svg)](https://crates.io/crates/pasio)

Zero-copy ISO 8583 parsing for high-throughput message routers.

Pasio finds every field in a message without copying the buffer, and decodes a field only when you
read it. You can route on a few fields, change some of them and forward the rest untouched.

- Supports ASCII, [EBCDIC] and [packed decimal] messages from the [1987] and [1993] editions.
- Lets you override any field to match your network, in Rust or in a TOML file.
- Keeps field content out of errors and debug output, so both are safe to log.
- Has no required dependencies, uses no unsafe code and works without the standard library.

If you are new to ISO 8583, this free [overview] explains message types, bitmaps and fields. The
standard itself is sold by ISO.

## Install

```sh
cargo add pasio
```

## Reading a Message

A `Spec` describes the message format. Build it once at startup and share it.

```rust
use pasio::{Class, Dialect, Error, Spec};

fn main() -> Result<(), Error> {
  let spec = Spec::iso87(Dialect::ASCII);

  let bytes = b"01007000000000000000164242424242424242123456000000000100";
  let message = spec.parse(bytes)?;

  assert_eq!(message.mti().class(), Class::Authorization);
  assert_eq!(message.require(2)?.as_str()?, "4242424242424242");
  assert_eq!(message.require(4)?.as_u64()?, 100);
  assert!(message.get(39).is_none());
  Ok(())
}
```

`get` returns an `Option` and `require` returns an error if the field is missing. Read the value
with the method that suits it:

| Method | Returns |
| --- | --- |
| `as_str` | Text borrowed from the buffer, for ASCII fields only |
| `text` | Text from any encoding, allocating only when it has to convert |
| `bytes` | Bytes, with hexadecimal fields decoded |
| `as_u64` | An unsigned number |
| `as_signed` | A signed amount, where `D` makes it negative |
| `leading_digits` | The number formed by the first digits, such as a BIN |

> [!IMPORTANT]
> `parse` checks the structure of a message, not the characters inside its fields. Call `validate`
> to check those too.

## Reading from a Connection

`Framing` splits a stream into messages. Constants cover the common length headers, and you can
define your own.

```rust
use pasio::{Error, Framing, Spec};

/// Handles each complete message and returns how many bytes were used.
fn receive(spec: &Spec, buffer: &[u8]) -> Result<usize, Error> {
  let mut rest = buffer;
  while let Some(frame) = Framing::BINARY_2.split(rest)? {
    if !frame.message.is_empty() {
      let message = spec.parse(frame.message)?;
      println!("received {}", message.mti());
    }
    rest = frame.rest;
  }
  Ok(buffer.len() - rest.len())
}
```

Many networks send an empty message as a keepalive, which this example skips.

## Routing

Routers often choose a destination from the [BIN], the first digits of the account number in field 2.

```rust
use pasio::Message;

fn bin(message: &Message) -> Option<u64> {
  message.get(2)?.leading_digits(8)
}
```

See [examples/route.rs](https://github.com/dkushner/pasio/blob/main/examples/route.rs) for a router
that receives, routes and forwards messages over TCP.

## Changing and Forwarding a Message

`edit` starts a modified copy. Fields you leave alone are copied byte for byte, and the bitmaps are
updated for you.

```rust
use pasio::{Error, Message};

fn forward(message: &Message) -> Result<Vec<u8>, Error> {
  let mut forwarded = message.edit();
  forwarded.set(11, "000349")?.set(32, "12345678901")?.remove(4);
  Ok(forwarded.to_vec())
}
```

To build a message from scratch, start with `Spec::draft` instead. `Draft::copy` fills it with fields
from a message in another format, such as one that came from another network:

```rust
use pasio::{Error, Message, Spec};

fn convert(message: &Message, spec: &Spec) -> Result<Vec<u8>, Error> {
  let mut converted = spec.draft(message.mti());
  for field in message.fields().filter(|field| ![64, 128].contains(&field.number())) {
    converted.copy(&field)?;
  }
  Ok(converted.to_vec())
}
```

Copy or set the header yourself if the format has one, because it is zero filled otherwise. A code can
have another length in another edition of the standard, such as a response code of two digits in 1987
and three in 1993. `copy` refuses such a field, so set it from your own mapping.

> [!WARNING]
> Changing a message invalidates any message authentication code ([MAC]) it carries in field 64 or
> 128. Pasio does not compute MACs, so set a new one or leave the field out before forwarding the
> message.

## Describing Your Network

Start from the dialect closest to your network, then override what differs.

| Dialect | Numbers and lengths | Text | Bitmaps and binary fields |
| --- | --- | --- | --- |
| `ASCII` | ASCII | ASCII | Hexadecimal |
| `ASCII_BINARY` | ASCII | ASCII | Raw bytes |
| `BCD` | Packed decimal | ASCII | Raw bytes |
| `EBCDIC` | EBCDIC | EBCDIC | Raw bytes |

Field formats use the [notation] of the standard. `n 6` is six digits, and `n..19` is up to 19 digits
after a two digit length, with one dot for each digit of the length.

```rust
use pasio::{Dialect, Encoding, Error, Pad, Prefix, Spec};

fn network() -> Result<Spec, Error> {
  let dialect = Dialect { prefix: Prefix::Binary, ..Dialect::BCD };
  Spec::iso87(dialect)
    .header(5)
    .with(22, dialect.field("n 3")?.pad(Pad::Right))?
    .with(41, dialect.field("ans 8")?.encoding(Encoding::Ebcdic1047))?
    .with(55, dialect.field("b...255")?)
}
```

This network sends binary lengths and a five byte header. It also pads field 22 on the right, sends
field 41 in EBCDIC and allows up to 255 bytes in field 55. The
[documentation](https://docs.rs/pasio) covers every option, including tertiary bitmaps.

> [!NOTE]
> Published tables for the 1987 edition disagree on field 65. It is one byte in [jPOS] and eight in
> [pyiso8583]. Pasio uses eight, so override it if your network differs.

### Loading a Spec from TOML

Keep the format in a [TOML] file to change it without rebuilding. Turn on the `toml` feature and pass the
text of the file to `Spec::from_toml`.

```sh
cargo add pasio --features toml
```

This file describes the same network:

```toml
standard = "iso87"
dialect = { base = "bcd", prefix = "binary" }
header = 5

[fields]
22 = { format = "n 3", pad = "right" }
41 = { format = "ans 8", encoding = "ebcdic1047" }
55 = "b...255"
```

| Key | Values |
| --- | --- |
| `standard` | Required. `iso87`, `iso93`, or `none` to define every field yourself |
| `dialect` | Required. `ascii`, `ascii-binary`, `bcd` or `ebcdic` |
| `header` | Number of bytes before the message type |
| `tertiary` | `absent`, `contiguous` or `in-field-65` |
| `fixed-secondary` | `true` if every message has a secondary bitmap |
| `[fields]` | A format for each field number to add or replace |

Write `dialect` as a table to change parts of it. It takes a `base` and any of `mti`, `bitmap`,
`numeric`, `text`, `track`, `binary` and `prefix`.

Write a field as a table to set more than its format:

| Key | Values |
| --- | --- |
| `format` | Required. The notation described above |
| `encoding` | `ascii`, `ebcdic037`, `ebcdic1047`, `bcd`, `binary`, `hex-ascii` or `hex-ebcdic` |
| `prefix` | `ascii`, `ebcdic`, `bcd`, `binary`, `binary-little-endian` or `hex-ascii` |
| `pad` | `left` or `right`, the side that holds the filler digit of an odd packed value |
| `unit` | What the length counts: `value` for digits or decoded bytes, `wire-bytes` for bytes sent |

### External Layouts

With the `serde` feature, `Spec` and `Framing` implement `Deserialize`, so your own configuration can
hold the layout and framing of a network. They work in every self-describing format, such as TOML, JSON
or YAML.

```rust,ignore
#[derive(serde::Deserialize)]
struct Connection {
  address: String,
  framing: pasio::Framing,
  spec: pasio::Spec,
}
```

A spec takes the same keys and values as in a file of its own. The framing is one of the names
`binary-2`, `binary-4`, `binary-2-reserved-2`, `ascii-4`, `hex-4` and `bcd-2`, or a table:

| Key | Values |
| --- | --- |
| `prefix` | Required. `ascii`, `ebcdic`, `bcd`, `binary`, `binary-little-endian` or `hex-ascii` |
| `width` | Required. The size of the length in bytes, at most 4 for a binary one and 8 otherwise |
| `reserved` | Number of bytes between the length and the message |
| `inclusive` | `true` if the length counts itself and the reserved bytes |
| `trailer` | The byte that ends each message, such as `3` for ETX. The length counts it |
| `max` | The size of the largest accepted message, 65535 unless you set it |

## Limitations

Pasio does not support:

- The composite fields of the [2003] edition
- Subfields, including the [BER-TLV] data in field 55
- [MAC] and [PIN] cryptography

## Performance

Median times for a purchase with 21 fields, on one core of an i9-14900K under WSL 2:

| Operation | ASCII | Packed | EBCDIC |
| --- | --- | --- | --- |
| Parse | 56 ns | 44 ns | 43 ns |
| Parse and read the BIN | 69 ns | 69 ns | 63 ns |
| Parse, change one field and write | 103 ns | 97 ns | 92 ns |
| Parse and copy every field into a map of strings | 560 ns | 777 ns | 873 ns |

Run `cargo bench` to measure your own hardware.

## Tests

`cargo test` checks published sample messages, edge cases and random input. The
[samples](https://github.com/dkushner/pasio/blob/main/tests/samples/README.md) list their sources.

## License

MIT

[1987]: https://www.iso.org/standard/15870.html
[1993]: https://www.iso.org/standard/15871.html
[2003]: https://www.iso.org/standard/31628.html
[BER-TLV]: https://www.itu.int/rec/T-REC-X.690
[BIN]: https://en.wikipedia.org/wiki/Payment_card_number
[EBCDIC]: https://en.wikipedia.org/wiki/EBCDIC
[jPOS]: https://github.com/jpos/jPOS/blob/a865ae4fbe91c25008fc0a7f7749f739d1bebc9a/jpos/src/main/java/org/jpos/iso/packager/ISO87APackager.java#L100
[MAC]: https://www.iso.org/standard/78305.html
[notation]: https://en.wikipedia.org/wiki/ISO_8583#Data_elements
[overview]: https://en.wikipedia.org/wiki/ISO_8583
[packed decimal]: https://en.wikipedia.org/wiki/Binary-coded_decimal#Packed_BCD
[PIN]: https://www.iso.org/standard/68669.html
[pyiso8583]: https://github.com/knovichikhin/pyiso8583/blob/c47271d9bd81261ef16f6f79758af1dcb90488a9/iso8583/specs.py#L265
[TOML]: https://toml.io/en/
