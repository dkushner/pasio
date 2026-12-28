# Does a router gain from deciding before the whole message is decoded?

The idea behind this project was that a router could choose a destination from early fields
without waiting for the rest. That contains two separate claims. Neither is worth a
separate API, so the library parses complete messages only.

## Decoding less than the whole message: too little to matter

An earlier version could locate fields on demand. Getting the BIN that way took 24 to 36 ns, against
59 to 68 ns after locating every field. In `examples/route.rs` a message exchange over a local socket
took about 27 µs, so the saving was near 0.1 percent of it. A router that checks a message before
forwarding it has to locate the remaining fields anyway.

The gain that matters is from not converting fields into owned values, which takes 560 to 870 ns.
`parse` gives that without asking for anything special.

- jPOS decodes every present field into an object before application code sees the message
  ([ISOBasePackager](https://github.com/jpos/jPOS/blob/main/jpos/src/main/java/org/jpos/iso/ISOBasePackager.java)).
- moov-io/iso8583 added a forward-only `MessageScanner` for proxies and routers that need a few fields
  ([scanner.go](https://github.com/moov-io/iso8583/blob/master/scanner.go)).

## Acting before the whole message has arrived: no

- **There is rarely anything to wait for.** The purchase in the benchmark is around 500 bytes. A
  usual Ethernet segment carries about 1460, so a message normally arrives in one piece.
- **The routing field may come late.** The account number is field 2, but the published terminal
  sample in `tests/samples` has none and needs the track in field 35. The receiving institution is
  field 100. jPOS also falls back to the track when it
  [selects a destination](https://github.com/jpos/jPOS/blob/main/jpos/src/main/java/org/jpos/transaction/participant/SelectDestination.java).
- **Forwarding early ties up the outgoing connection.** Messages on a TCP connection cannot be
  interleaved. Once the first half is sent, every other message on that link waits for a slow sender,
  and a sender that disappears leaves the link out of step.
- **The outgoing length comes first.** It has to be known before the first byte is sent, and it
  changes when the router adds or edits a field.
- **The MAC comes last.** It is field 64 or 128, so an early forward passes on a message that nobody
  has verified.

jPOS reads the full length-prefixed message before unpacking it
([BaseChannel](https://github.com/jpos/jPOS/blob/main/jpos/src/main/java/org/jpos/iso/BaseChannel.java)).

## What this means for the design

- Wait for a complete frame, `parse` it, choose a destination, then forward.
- Parsing records positions instead of decoding values, since that is where the time goes.
- Unchanged fields are copied as they arrived when a message is edited.

These numbers come from one machine and a local socket. Measure again with real traffic before
relying on them.
