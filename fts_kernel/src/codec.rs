//! Binary codec and bounds-checked slice reader for [`TsVector`].

use core::str::from_utf8;

use hipstr::LocalHipStr;
use smallvec::SmallVec;

use crate::{
  error::TsError,
  query::WeightMask,
  vector::{
    POSITION_MAX, TsLexeme, TsVector, WEIGHT_A, WEIGHT_D, pack_pos_tag, unpack_pos,
    unpack_weight_from_tag, unpack_weight_tag,
  },
};

/// Maximum byte length of an unsigned 64-bit LEB128 varint.
const MAX_VARINT_LEN: usize = 10;
/// Largest length stored inline in a 4-bit header nibble.
const NIBBLE_MAX: u8 = 14;
/// Nibble value marking a length whose remainder follows as a varint.
const NIBBLE_ESCAPE: u8 = 15;
/// Mask extracting the lower 4-bit nibble of a header byte.
const NIBBLE_MASK: u8 = 0x0f;

/// Bounds-checked cursor over an immutable byte slice.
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

  /// Reads one canonical unsigned LEB128 varint.
  #[inline]
  fn var_u64(&mut self, err: &'static str) -> Result<u64, TsError> {
    let mut value = 0_u64;
    let mut shift = 0_u32;
    for _ in 0..MAX_VARINT_LEN {
      let byte = self.u8(err)?;
      if shift != 0 && byte == 0 {
        return Err(TsError::Corrupt(err));
      }
      if shift == 63 && byte > 1 {
        return Err(TsError::Corrupt(err));
      }
      value |= u64::from(byte & 0x7f) << shift;
      if byte & 0x80 == 0 {
        return Ok(value);
      }
      shift += 7;
    }
    Err(TsError::Corrupt(err))
  }

  /// Reads one canonical unsigned LEB128 varint that must fit `usize`.
  #[inline]
  fn var_usize(&mut self, err: &'static str) -> Result<usize, TsError> {
    usize::try_from(self.var_u64(err)?).map_err(|_| TsError::Corrupt(err))
  }
}

/// Appends `value` as a canonical unsigned LEB128 varint.
#[inline]
fn push_var_u64(out: &mut Vec<u8>, mut value: u64) {
  while value > 0x7f {
    out.push(((value as u8) & 0x7f) | 0x80);
    value >>= 7;
  }
  out.push(value as u8);
}

/// Maps a length to its 4-bit header nibble, using [`NIBBLE_ESCAPE`] on overflow.
#[inline]
const fn length_nibble(len: usize) -> u8 {
  if len <= NIBBLE_MAX as usize {
    len as u8
  } else {
    NIBBLE_ESCAPE
  }
}

/// Converts an escaped nibble length to its varint payload `len - 15`.
#[inline]
fn escaped_len(len: usize) -> Result<u64, TsError> {
  let len = u64::try_from(len).map_err(|_| TsError::Overflow("lexeme length"))?;
  Ok(len.saturating_sub(u64::from(NIBBLE_ESCAPE)))
}

/// Reads a nibble-coded length, consuming a trailing varint when escaped.
#[inline]
fn read_nibble_len(
  reader: &mut SliceReader<'_>,
  nibble: u8,
  err: &'static str,
) -> Result<usize, TsError> {
  if nibble != NIBBLE_ESCAPE {
    return Ok(usize::from(nibble));
  }
  let tail = reader.var_usize(err)?;
  tail
    .checked_add(usize::from(NIBBLE_ESCAPE))
    .ok_or(TsError::Corrupt(err))
}

/// Encodes `vector` into its compact stored representation.
pub(crate) fn encode_vector(vector: &TsVector) -> Result<Vec<u8>, TsError> {
  let lexeme_li = vector.lexeme_li();
  let lexeme_cnt = u64::try_from(lexeme_li.len()).map_err(|_| TsError::Overflow("lexeme count"))?;
  let mut out = Vec::with_capacity(MAX_VARINT_LEN + lexeme_li.len() * 8);
  push_var_u64(&mut out, lexeme_cnt);
  let mut prev_bytes: &[u8] = &[];
  for lexeme in lexeme_li {
    let text = lexeme.text();
    if text.is_empty() {
      return Err(TsError::Corrupt("empty tsvector lexeme"));
    }
    let text_bytes = text.as_bytes();
    if prev_bytes >= text_bytes {
      return Err(TsError::Corrupt("unsorted tsvector lexeme"));
    }
    let shared_prefix_len = prev_bytes
      .iter()
      .zip(text_bytes)
      .take_while(|(left, right)| left == right)
      .count();
    let suffix_raw = &text_bytes[shared_prefix_len..];
    let shared_nibble = length_nibble(shared_prefix_len);
    let suffix_nibble = length_nibble(suffix_raw.len());
    out.push((shared_nibble << 4) | suffix_nibble);
    if shared_nibble == NIBBLE_ESCAPE {
      push_var_u64(&mut out, escaped_len(shared_prefix_len)?);
    }
    if suffix_nibble == NIBBLE_ESCAPE {
      push_var_u64(&mut out, escaped_len(suffix_raw.len())?);
    }
    out.extend_from_slice(suffix_raw);
    let pos_cnt =
      u64::try_from(lexeme.position_cnt()).map_err(|_| TsError::Overflow("position count"))?;
    push_var_u64(&mut out, pos_cnt);
    if pos_cnt == 0 {
      let weight = lexeme.weight();
      if !matches!(weight, WEIGHT_A..=WEIGHT_D) {
        return Err(TsError::Corrupt("invalid tsvector weight"));
      }
      out.push(weight);
    } else {
      let mut prev_pos = 0_u16;
      for &word in lexeme.pos_word_raw_li() {
        let position = unpack_pos(word);
        if position == 0 || position > POSITION_MAX || position <= prev_pos {
          return Err(TsError::Corrupt("tsvector position out of range"));
        }
        let delta = u64::from(position - prev_pos);
        let tag = u64::from(unpack_weight_tag(word));
        push_var_u64(&mut out, (delta << 2) | tag);
        prev_pos = position;
      }
    }
    prev_bytes = text_bytes;
  }
  Ok(out)
}

/// Decodes a [`TsVector`] from its compact stored representation.
pub(crate) fn decode_vector(raw: &[u8]) -> Result<TsVector, TsError> {
  if raw.is_empty() {
    return Err(TsError::Corrupt("empty tsvector"));
  }
  let mut reader = SliceReader::new(raw);
  let lexeme_cnt = reader.var_usize("tsvector count")?;
  let mut lexeme_li: Vec<TsLexeme> = Vec::with_capacity(lexeme_cnt.min(reader.remaining() / 4));
  let mut text_buf: Vec<u8> = Vec::new();
  for idx in 0..lexeme_cnt {
    let header = reader.u8("tsvector lexeme length")?;
    let shared_prefix_len = read_nibble_len(&mut reader, header >> 4, "tsvector shared prefix")?;
    let suffix_len = read_nibble_len(&mut reader, header & NIBBLE_MASK, "tsvector suffix length")?;
    if shared_prefix_len > text_buf.len() {
      return Err(TsError::Corrupt("tsvector shared prefix"));
    }
    if shared_prefix_len == 0 && suffix_len == 0 {
      return Err(TsError::Corrupt("empty tsvector lexeme"));
    }
    let suffix_raw = reader.take(suffix_len, "tsvector lexeme body")?;
    if idx != 0 && &text_buf[shared_prefix_len..] >= suffix_raw {
      return Err(TsError::Corrupt("unsorted tsvector lexeme"));
    }
    text_buf.truncate(shared_prefix_len);
    text_buf.extend_from_slice(suffix_raw);
    let text = from_utf8(&text_buf).map_err(|_| TsError::Corrupt("tsvector text"))?;
    let pos_cnt = reader.var_usize("tsvector position count")?;
    if pos_cnt > usize::from(POSITION_MAX) || pos_cnt > reader.remaining() {
      return Err(TsError::Corrupt("tsvector positions"));
    }
    let lexeme = if pos_cnt == 0 {
      let weight = reader.u8("tsvector weight")?;
      if !matches!(weight, WEIGHT_A..=WEIGHT_D) {
        return Err(TsError::Corrupt("invalid tsvector weight"));
      }
      TsLexeme::from_decoded(
        LocalHipStr::from(text),
        SmallVec::new(),
        weight,
        WeightMask::from_weight(weight),
      )
    } else {
      let mut pos_word_li: SmallVec<[u16; 8]> = SmallVec::with_capacity(pos_cnt);
      let mut prev_pos = 0_u16;
      let mut best_weight = WEIGHT_D;
      let mut weight_mask = WeightMask::NONE;
      for _ in 0..pos_cnt {
        let encoded = reader.var_u64("tsvector position")?;
        let delta = encoded >> 2;
        let tag = (encoded & 0b11) as u8;
        if delta == 0 {
          return Err(TsError::Corrupt("tsvector position out of range"));
        }
        let next = u64::from(prev_pos)
          .checked_add(delta)
          .ok_or(TsError::Corrupt("tsvector position out of range"))?;
        if next > u64::from(POSITION_MAX) {
          return Err(TsError::Corrupt("tsvector position out of range"));
        }
        let position = next as u16;
        let weight = unpack_weight_from_tag(tag);
        best_weight = best_weight.min(weight);
        weight_mask = weight_mask | WeightMask::from_weight(weight);
        pos_word_li.push(pack_pos_tag(position, tag));
        prev_pos = position;
      }
      TsLexeme::from_decoded(
        LocalHipStr::from(text),
        pos_word_li,
        best_weight,
        weight_mask,
      )
    };
    lexeme_li.push(lexeme);
  }
  if reader.remaining() != 0 {
    return Err(TsError::Corrupt("trailing tsvector bytes"));
  }
  Ok(TsVector::from_decoded(lexeme_li))
}
