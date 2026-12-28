use crate::encoding::{Encoding, bitmap_width, read_bitmap, to_latin1};
use crate::error::{Error, ErrorKind};
use crate::{MAX_FIELD, Mti, Spec, Tertiary};

const FIRST_BIT: u64 = 1 << 63;

/// How many field positions are kept. Messages with more fields are rare, and keeping the
/// index small makes it cheap to move. Later fields are found by walking on from the last one.
const KEPT: usize = 48;

/// The positions of the fields in a message.
#[derive(Clone)]
pub(crate) struct Index {
  pub(crate) mti: Mti,
  pub(crate) present: [u64; 3],
  end: u32,
  /// Where the first field starts, followed by where each field ends.
  edges: [u32; KEPT + 1],
}

/// The word and mask that represent a field number, which must be from 1 to 192.
#[inline]
pub(crate) fn bit(number: u8) -> (usize, u64) {
  let zero_based = usize::from(number) - 1;
  (zero_based / 64, FIRST_BIT >> (zero_based % 64))
}

/// Iterates over the field numbers in a set of bitmaps.
#[derive(Clone)]
pub(crate) struct Bits {
  words: [u64; 3],
  word: usize,
}

impl Bits {
  #[inline]
  pub(crate) fn new(words: [u64; 3]) -> Self {
    Bits { words, word: 0 }
  }
}

impl Iterator for Bits {
  type Item = u8;

  #[inline]
  fn next(&mut self) -> Option<u8> {
    while let Some(word) = self.words.get_mut(self.word) {
      if *word != 0 {
        let zeros = word.leading_zeros();
        *word &= !(FIRST_BIT >> zeros);
        return Some((self.word * 64) as u8 + zeros as u8 + 1);
      }
      self.word += 1;
    }
    None
  }
}

impl Index {
  /// Locates every field.
  #[inline]
  pub(crate) fn parse(spec: &Spec, buf: &[u8]) -> Result<Self, Error> {
    let mut index = Self::read_head(spec, buf)?;
    let mut position = index.end as usize;
    let mut count = 0;
    for word in 0..3 {
      let mut remaining = index.present[word];
      while remaining != 0 {
        let zeros = remaining.leading_zeros();
        remaining &= !(FIRST_BIT >> zeros);
        let number = (word * 64) as u8 + zeros as u8 + 1;
        let end = spec
          .layout(number)
          .end(buf, position)
          .map_err(|kind| Error::new(kind, number, position))?;
        if number == 65 && spec.tertiary == Tertiary::InField65 {
          index.present[2] = read_bitmap(spec.bitmap, &buf[position..end])
            .ok_or_else(|| Error::new(ErrorKind::InvalidBitmap, 65, position))?;
        }
        position = end;
        count += 1;
        if let Some(edge) = index.edges.get_mut(count) {
          *edge = end as u32;
        }
      }
    }
    index.end = position as u32;
    Ok(index)
  }

  #[inline]
  fn read_head(spec: &Spec, buf: &[u8]) -> Result<Self, Error> {
    if u32::try_from(buf.len()).is_err() {
      return Err(Error::new(ErrorKind::Overflow, 0, 0));
    }
    let start = spec.header;
    let packed = spec.mti == Encoding::Bcd;
    let bitmaps = start + if packed { 2 } else { 4 };
    let Some(mti) = buf.get(start..bitmaps) else {
      return Err(Error::new(ErrorKind::Truncated, 0, start));
    };
    let mti = match *mti {
      [a, b] => Mti::from_packed([a, b]),
      [a, b, c, d] => Mti::from_ascii([a, b, c, d].map(|byte| to_latin1(spec.mti, byte))),
      _ => None,
    };
    let mti = mti.ok_or_else(|| Error::new(ErrorKind::InvalidMti, 0, start))?;

    let width = bitmap_width(spec.bitmap);
    let read = |at: usize| {
      let bytes = buf
        .get(at..at + width)
        .ok_or_else(|| Error::new(ErrorKind::Truncated, 0, at))?;
      read_bitmap(spec.bitmap, bytes).ok_or_else(|| Error::new(ErrorKind::InvalidBitmap, 0, at))
    };
    let mut words = [read(bitmaps)?, 0, 0];
    let mut position = bitmaps + width;
    if words[0] & FIRST_BIT != 0 || spec.fixed_secondary {
      words[1] = read(position)?;
      position += width;
    }
    if words[1] & FIRST_BIT != 0 && spec.tertiary == Tertiary::Contiguous {
      words[2] = read(position)?;
      position += width;
      words[1] &= !FIRST_BIT;
    }
    words[0] &= !FIRST_BIT;

    let mut edges = [0; KEPT + 1];
    edges[0] = position as u32;
    Ok(Index {
      mti,
      present: words,
      end: position as u32,
      edges,
    })
  }

  /// Where the first field starts.
  pub(crate) fn data(&self) -> usize {
    self.edges[0] as usize
  }

  /// Where the last field ends.
  #[inline]
  pub(crate) fn end(&self) -> usize {
    self.end as usize
  }

  #[inline]
  pub(crate) fn contains(&self, number: u8) -> bool {
    if !(2..=MAX_FIELD).contains(&number) {
      return false;
    }
    let (word, mask) = bit(number);
    self.present[word] & mask != 0
  }

  /// The wire range of a field, if present.
  #[inline]
  pub(crate) fn range(&self, spec: &Spec, buf: &[u8], number: u8) -> Option<(usize, usize)> {
    if !self.contains(number) {
      return None;
    }
    Some(self.span(spec, buf, number))
  }

  /// The wire range of a field from 2 to 192, which is empty and placed where the field
  /// would go if it is absent.
  #[inline]
  pub(crate) fn span(&self, spec: &Spec, buf: &[u8], number: u8) -> (usize, usize) {
    let (word, mask) = bit(number);
    let above = !(mask | (mask - 1));
    let mut rank = (self.present[word] & above).count_ones() as usize;
    for earlier in &self.present[..word] {
      rank += earlier.count_ones() as usize;
    }
    let after = rank + usize::from(self.present[word] & mask != 0);
    if after > KEPT {
      return self.walk(spec, buf, number);
    }
    (self.edges[rank] as usize, self.edges[after] as usize)
  }

  #[cold]
  fn walk(&self, spec: &Spec, buf: &[u8], number: u8) -> (usize, usize) {
    let mut start = self.edges[KEPT] as usize;
    for passed in Bits::new(self.present).skip(KEPT) {
      if passed > number {
        break;
      }
      let Ok(end) = spec.layout(passed).end(buf, start) else {
        break;
      };
      if passed == number {
        return (start, end);
      }
      start = end;
    }
    (start, start)
  }
}
