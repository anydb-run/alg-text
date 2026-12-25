//! Binary codec and bounds-checked slice reader for [`TsVector`].

use core::str::from_utf8;

use hipstr::LocalHipStr;
use smallvec::SmallVec;

use crate::{
  error::TsError,
  query::WeightMask,
  vector::{TsLexeme, TsVector, WEIGHT_A, WEIGHT_D, WEIGHT_DEFAULT, unpack_pos, unpack_weight},
};

/// Wire format version encoding per-position weights cleanly.
const TS_VECTOR_VERSION: u8 = 2;

/// Bounds-checked big-endian cursor over an immutable byte slice.
#[derive(Debug, Clone, Copy)]
struct SliceReader<'a> {
  data: &'a [u8],
  pos: usize,
}

impl<'a> SliceReader<'a> {
  /// Creates a reader positioned at the start of `data`.
  #[inline]
  const fn new(data: &'a [u8]) -> Self {
    Self { data, pos: 0 }
  }

  /// Bytes remaining after the current cursor position.
  #[inline]
  const fn remaining(&self) -> usize {
    self.data.len().saturating_sub(self.pos)
  }

  /// Reads the next `len` bytes, rejecting overflow or truncation.
  #[inline]
  fn take(&mut self, len: usize, err: &'static str) -> Result<&'a [u8], TsError> {
    let end = self.pos.checked_add(len).ok_or(TsError::Corrupt(err))?;
    let raw = self.data.get(self.pos..end).ok_or(TsError::Corrupt(err))?;
    self.pos = end;
    Ok(raw)
  }

  /// Reads one byte.
  #[inline]
  fn u8(&mut self, err: &'static str) -> Result<u8, TsError> {
    self
      .take(1, err)?
      .first()
      .copied()
      .ok_or(TsError::Corrupt(err))
  }

  /// Reads one big-endian `u16`.
  #[inline]
  fn u16(&mut self, err: &'static str) -> Result<u16, TsError> {
    let raw = self.take(2, err)?;
    let buf: [u8; 2] = raw.try_into().map_err(|_| TsError::Corrupt(err))?;
    Ok(u16::from_be_bytes(buf))
  }

  /// Reads one big-endian `u32`.
  #[inline]
  fn u32(&mut self, err: &'static str) -> Result<u32, TsError> {
    let raw = self.take(4, err)?;
    let buf: [u8; 4] = raw.try_into().map_err(|_| TsError::Corrupt(err))?;
    Ok(u32::from_be_bytes(buf))
  }
}

/// Encodes `vector` into its compact stored representation.
pub(crate) fn encode_vector(vector: &TsVector) -> Result<Vec<u8>, TsError> {
  let lexeme_li = vector.lexeme_li();
  let lexeme_cnt = u32::try_from(lexeme_li.len()).map_err(|_| TsError::Overflow("lexeme count"))?;
  let mut out = Vec::with_capacity(1 + 4 + lexeme_li.len() * 8);
  out.push(TS_VECTOR_VERSION);
  out.extend_from_slice(&lexeme_cnt.to_be_bytes());
  for lexeme in lexeme_li {
    let text = lexeme.text();
    if text.is_empty() {
      return Err(TsError::Corrupt("empty tsvector lexeme"));
    }
    let text_len = u32::try_from(text.len()).map_err(|_| TsError::Overflow("lexeme length"))?;
    out.extend_from_slice(&text_len.to_be_bytes());
    out.extend_from_slice(text.as_bytes());
    out.push(lexeme.weight());
    let position_cnt =
      u16::try_from(lexeme.position_cnt()).map_err(|_| TsError::Overflow("position count"))?;
    out.extend_from_slice(&position_cnt.to_be_bytes());
    for &word in lexeme.pos_word_raw_li() {
      out.extend_from_slice(&word.to_be_bytes());
    }
  }
  Ok(out)
}

/// Decodes a [`TsVector`] from its compact stored representation.
pub(crate) fn decode_vector(raw: &[u8]) -> Result<TsVector, TsError> {
  let mut reader = SliceReader::new(raw);
  let version = reader.u8("empty tsvector")?;
  if version != TS_VECTOR_VERSION {
    return Err(TsError::Corrupt("unsupported tsvector version"));
  }
  let lexeme_cnt = reader.u32("tsvector count")? as usize;
  let mut lexeme_li: Vec<TsLexeme> = Vec::with_capacity(lexeme_cnt.min(reader.remaining() / 7));
  let mut sorted = true;
  for _ in 0..lexeme_cnt {
    let text_len = reader.u32("tsvector lexeme length")? as usize;
    let text_raw = reader.take(text_len, "tsvector lexeme body")?;
    let text = from_utf8(text_raw).map_err(|_| TsError::Corrupt("tsvector text"))?;
    if text.is_empty() {
      return Err(TsError::Corrupt("empty tsvector lexeme"));
    }
    let weight = reader.u8("tsvector weight")?;
    if !matches!(weight, WEIGHT_A..=WEIGHT_D) {
      return Err(TsError::Corrupt("invalid tsvector weight"));
    }
    let position_cnt = usize::from(reader.u16("tsvector position count")?);
    let pos_byte_len = position_cnt
      .checked_mul(2)
      .ok_or(TsError::Corrupt("tsvector positions"))?;
    let position_raw = reader.take(pos_byte_len, "tsvector positions")?;
    let lexeme = if position_cnt == 0 {
      TsLexeme::new(LocalHipStr::from(text), SmallVec::new(), weight)
    } else {
      let mut pos_word_li: SmallVec<[u16; 8]> = SmallVec::with_capacity(position_cnt);
      let mut ordered = true;
      let mut prev = 0_u16;
      let mut best_weight = WEIGHT_DEFAULT;
      let mut weight_mask = WeightMask::NONE;
      for chunk in position_raw.as_chunks::<2>().0 {
        let word = u16::from_be_bytes(*chunk);
        let position = unpack_pos(word);
        if position == 0 {
          return Err(TsError::Corrupt("tsvector position out of range"));
        }
        ordered &= position > prev;
        prev = position;
        let weight = unpack_weight(word);
        best_weight = best_weight.min(weight);
        weight_mask = weight_mask | WeightMask::from_weight(weight);
        pos_word_li.push(word);
      }
      if ordered {
        // The encoder stores sorted, deduplicated packed positions, so the
        // words can be kept verbatim without a second sort.
        TsLexeme::from_decoded(
          LocalHipStr::from(text),
          pos_word_li,
          best_weight,
          weight_mask,
        )
      } else {
        TsLexeme::with_pos_weight_li(
          LocalHipStr::from(text),
          pos_word_li
            .iter()
            .map(|&word| (unpack_pos(word), unpack_weight(word))),
        )
      }
    };
    if sorted && let Some(prev) = lexeme_li.last() {
      sorted = prev.text() < lexeme.text();
    }
    lexeme_li.push(lexeme);
  }
  if reader.remaining() != 0 {
    return Err(TsError::Corrupt("trailing tsvector bytes"));
  }
  Ok(TsVector::from_decoded(lexeme_li, sorted))
}
