# Sample Messages

Every sample states where its bytes and its expected values come from. The expected values were
published by the source, not produced by this library.

| File | Exercises |
| --- | --- |
| `moov-0100-minimal` | ASCII with a hexadecimal bitmap |
| `moov-0100-mixed` | Raw bitmaps, packed fields with filler on either side, BER-TLV |
| `moov-0110-fixed-secondary` | A secondary bitmap that is sent without being announced |
| `moov-0400-ascii` | A long reversal with an empty variable field |
| `moov-0400-ebcdic` | The same reversal in EBCDIC |
| `moov-1234-bcd` | An odd packed value and a packed length |
| `unionpay-0200-bcd` | A terminal message with a TPDU, packed track data and both filler positions |

## IBM and BSI Test Data

[DFDLSchemas/ISO8583](https://github.com/DFDLSchemas/ISO8583) publishes messages in which all 128
fields are present, for the 1987 and 1993 editions, together with their expected contents. The
copyright notice limits use to DFDL processors, so they are not copied here. To check against them,
clone that repository and run:

```sh
PASIO_DFDL=/path/to/ISO8583 cargo test --test dfdl -- --ignored
```
