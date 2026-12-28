use std::collections::BTreeMap;
use std::fs;
use std::hint::black_box;
use std::path::Path;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use pasio::{Dialect, Mti, Spec};

fn sample(name: &str) -> Vec<u8> {
  let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/samples/{name}.txt"));
  let text = fs::read_to_string(path).unwrap();
  let hex: String = text
    .lines()
    .filter_map(|line| line.strip_prefix("hex "))
    .collect();
  (0..hex.len())
    .step_by(2)
    .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
    .collect()
}

/// A purchase with an account number, a track, chip data and a trailing MAC.
fn purchase(spec: &Spec) -> Vec<u8> {
  let mut draft = spec.draft(Mti::new(0x0200));
  for (number, value) in [
    (2, "4242424242424242"),
    (3, "000000"),
    (4, "000000012345"),
    (7, "1228170830"),
    (11, "000349"),
    (12, "170830"),
    (13, "1228"),
    (14, "2912"),
    (18, "5411"),
    (22, "051"),
    (25, "00"),
    (32, "12345678901"),
    (35, "4242424242424242=29121011234567890"),
    (37, "836317000349"),
    (41, "TERM0001"),
    (42, "MERCHANT0000001"),
    (43, "CORNER SHOP            AUSTIN       TXUS"),
    (49, "840"),
    (55, &"9F26081122334455667788".repeat(10)),
    (100, "98765432101"),
    (128, "0123456789ABCDEF"),
  ] {
    draft.set(number, value).unwrap();
  }
  draft.to_vec()
}

fn dialects(criterion: &mut Criterion) {
  for (name, dialect) in [
    ("ascii", Dialect::ASCII),
    ("bcd", Dialect::BCD),
    ("ebcdic", Dialect::EBCDIC),
  ] {
    let spec = Spec::iso87(dialect);
    let bytes = purchase(&spec);
    let mut group = criterion.benchmark_group(name);
    group.throughput(Throughput::Bytes(bytes.len() as u64));
    group.bench_function("parse", |b| {
      b.iter(|| spec.parse(black_box(&bytes)).unwrap().wire_len());
    });
    group.bench_function("parse_and_bin", |b| {
      b.iter(|| {
        spec
          .parse(black_box(&bytes))
          .unwrap()
          .get(2)
          .unwrap()
          .leading_digits(8)
      });
    });
    group.bench_function("parse_and_validate", |b| {
      b.iter(|| spec.parse(black_box(&bytes)).unwrap().validate().unwrap());
    });
    group.bench_function("parse_into_owned_map", |b| {
      b.iter(|| {
        let message = spec.parse(black_box(&bytes)).unwrap();
        let fields = message.fields();
        fields
          .map(|field| (field.number(), field.text().unwrap().into_owned()))
          .collect::<BTreeMap<_, _>>()
      });
    });
    let mut out = Vec::with_capacity(1024);
    group.bench_function("parse_edit_write", |b| {
      b.iter(|| {
        let message = spec.parse(black_box(&bytes)).unwrap();
        let mut draft = message.edit();
        draft.set(11, "000350").unwrap();
        out.clear();
        draft.write_to(&mut out);
        out.len()
      });
    });
    group.finish();
  }
}

fn samples(criterion: &mut Criterion) {
  let mut group = criterion.benchmark_group("samples");
  let ascii = Spec::iso87(Dialect::ASCII);
  for name in ["moov-0100-minimal", "moov-0400-ascii"] {
    let bytes = sample(name);
    group.throughput(Throughput::Bytes(bytes.len() as u64));
    group.bench_function(name, |b| {
      b.iter(|| ascii.parse(black_box(&bytes)).unwrap().wire_len());
    });
  }
  group.finish();
}

criterion_group!(benches, dialects, samples);
criterion_main!(benches);
