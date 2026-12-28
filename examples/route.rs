//! Routes purchases by BIN over a local connection and reports where the time goes.
//!
//! Run with `cargo run --release --example route`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use pasio::{Dialect, Framing, Message, Mti, Spec};

const MESSAGES: u32 = 200_000;

#[derive(Debug, PartialEq)]
enum Destination {
  OnUs,
  Network,
}

/// The account number is in field 2, or in the track when the card was swiped or inserted.
fn destination(message: &Message) -> Option<Destination> {
  let account = message.get(2).or_else(|| message.get(35))?;
  Some(match account.leading_digits(8)? {
    42_424_200..=42_424_299 => Destination::OnUs,
    _ => Destination::Network,
  })
}

fn request(spec: &Spec) -> Result<Vec<u8>, pasio::Error> {
  let mut draft = spec.draft(Mti::new(0x0200));
  draft
    .set(3, "000000")?
    .set(4, "12345")?
    .set(11, "349")?
    .set(35, "4242424242424242=29121011234567890")?
    .set(41, "TERM0001")?
    .set(55, &"9F26081122334455667788".repeat(10))?
    .set(64, "0123456789ABCDEF")?;
  Ok(draft.to_vec())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
  let spec = Spec::iso87(Dialect::BCD);
  let request = request(&spec)?;
  let listener = TcpListener::bind("127.0.0.1:0")?;
  let mut sender = TcpStream::connect(listener.local_addr()?)?;
  sender.set_nodelay(true)?;
  let (mut receiver, _) = listener.accept()?;

  let mut framed = Vec::new();
  Framing::BINARY_2.write(&request, &mut framed)?;
  let size = framed.len();
  let writer = thread::spawn(move || {
    let mut acknowledgement = [0];
    for _ in 0..MESSAGES {
      sender.write_all(&framed)?;
      sender.read_exact(&mut acknowledgement)?;
    }
    std::io::Result::Ok(())
  });

  let mut buffer = [0; 4096];
  let mut output = Vec::with_capacity(4096);
  let (mut parsing, mut deciding, mut rewriting) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
  let mut reads = 0;
  let started = Instant::now();
  for trace in 0..MESSAGES {
    let mut filled = 0;
    let frame = loop {
      filled += receiver.read(&mut buffer[filled..])?;
      reads += 1;
      if let Some(frame) = Framing::BINARY_2.split(&buffer[..filled])? {
        break frame;
      }
    };

    let start = Instant::now();
    let message = spec.parse(frame.message)?;
    let parsed = Instant::now();
    assert_eq!(destination(&message), Some(Destination::OnUs));
    let decided = Instant::now();
    output.clear();
    let mut forwarded = message.edit();
    forwarded
      .set(11, &format!("{:06}", trace % 1_000_000))?
      .set(32, "12345678901")?;
    forwarded.write_to(&mut output);
    rewriting += decided.elapsed();
    deciding += decided - parsed;
    parsing += parsed - start;

    receiver.write_all(&[0])?;
  }
  let total = started.elapsed();
  writer.join().unwrap()?;

  println!("{MESSAGES} messages of {size} bytes, {reads} reads");
  println!("whole exchange   {:?} per message", total / MESSAGES);
  println!("parse            {:?}", parsing / MESSAGES);
  println!("choose by BIN    {:?}", deciding / MESSAGES);
  println!("rewrite          {:?}", rewriting / MESSAGES);
  Ok(())
}
