//! Binary codec boundary, truncation, and out-of-bounds tests for `SliceReader`.

use fts_kernel::{TsConfig, TsError, TsVector, to_tsvector};

#[test]
fn empty_vector_round_trips() -> Result<(), TsError> {
  let empty = TsVector::default();
  let encoded = empty.encode()?;
  assert_eq!(encoded, [2, 0, 0, 0, 0]);
  assert_eq!(TsVector::decode(&encoded)?, empty);
  Ok(())
}

#[test]
fn decode_rejects_empty_and_unsupported_versions() {
  assert_eq!(
    TsVector::decode(&[]),
    Err(TsError::Corrupt("empty tsvector"))
  );
  for version in [0_u8, 1, 3, 255] {
    let raw = [version, 0, 0, 0, 0];
    assert_eq!(
      TsVector::decode(&raw),
      Err(TsError::Corrupt("unsupported tsvector version"))
    );
  }
}

#[test]
fn decode_rejects_every_truncated_prefix() -> Result<(), TsError> {
  let vec = to_tsvector("alpha beta", TsConfig::Simple)
    .setweight(b'B')?
    .concat(TsVector::parse("'gamma':1A,16383D")?);
  let encoded = vec.encode()?;

  for len in 0..encoded.len() {
    assert!(
      matches!(TsVector::decode(&encoded[..len]), Err(TsError::Corrupt(_))),
      "prefix length {len} unexpectedly succeeded"
    );
  }
  assert_eq!(TsVector::decode(&encoded)?, vec);
  Ok(())
}

#[test]
fn decode_rejects_trailing_bytes_and_invalid_utf8() -> Result<(), TsError> {
  let vec = TsVector::parse("'cat':1A")?;
  let mut trailing = vec.encode()?;
  trailing.push(0x00);
  assert_eq!(
    TsVector::decode(&trailing),
    Err(TsError::Corrupt("trailing tsvector bytes"))
  );

  // Version 2, 1 lexeme, text length 2, invalid UTF-8 [0xFF, 0xFE], weight D, 0 positions.
  let bad_utf8 = [2_u8, 0, 0, 0, 1, 0, 0, 0, 2, 0xFF, 0xFE, b'D', 0, 0];
  assert_eq!(
    TsVector::decode(&bad_utf8),
    Err(TsError::Corrupt("tsvector text"))
  );
  Ok(())
}

#[test]
fn decode_rejects_oversized_counts_without_overflow_or_oom() {
  // Huge lexeme_cnt with no body bytes.
  let huge_cnt = [2_u8, 0xFF, 0xFF, 0xFF, 0xFF];
  assert_eq!(
    TsVector::decode(&huge_cnt),
    Err(TsError::Corrupt("tsvector lexeme length"))
  );

  // Huge text_len (`u32::MAX`) exceeding remaining slice.
  let huge_text = [2_u8, 0, 0, 0, 1, 0xFF, 0xFF, 0xFF, 0xFF];
  assert_eq!(
    TsVector::decode(&huge_text),
    Err(TsError::Corrupt("tsvector lexeme body"))
  );

  // Huge position_cnt (`u16::MAX`) with only 2 trailing bytes.
  let huge_pos = [
    2_u8, 0, 0, 0, 1, 0, 0, 0, 1, b'a', b'D', 0xFF, 0xFF, 0x00, 0x01,
  ];
  assert_eq!(
    TsVector::decode(&huge_pos),
    Err(TsError::Corrupt("tsvector positions"))
  );
}

#[test]
fn decode_normalizes_unsorted_and_duplicate_lexemes() -> Result<(), TsError> {
  // Two entries in reverse order: `'z':2B` followed by `'a':1C` and duplicate `'a':1A`.
  let mut raw = Vec::new();
  raw.push(2);
  raw.extend_from_slice(&3_u32.to_be_bytes());
  // 'z':2B -> pack(2, B): tag=2 (0b10), pos=2 => 0x8002
  raw.extend_from_slice(&1_u32.to_be_bytes());
  raw.push(b'z');
  raw.push(b'B');
  raw.extend_from_slice(&1_u16.to_be_bytes());
  raw.extend_from_slice(&0x8002_u16.to_be_bytes());
  // 'a':1C -> pack(1, C): tag=1 (0b01), pos=1 => 0x4001
  raw.extend_from_slice(&1_u32.to_be_bytes());
  raw.push(b'a');
  raw.push(b'C');
  raw.extend_from_slice(&1_u16.to_be_bytes());
  raw.extend_from_slice(&0x4001_u16.to_be_bytes());
  // 'a':1A -> pack(1, A): tag=3 (0b11), pos=1 => 0xC001
  raw.extend_from_slice(&1_u32.to_be_bytes());
  raw.push(b'a');
  raw.push(b'A');
  raw.extend_from_slice(&1_u16.to_be_bytes());
  raw.extend_from_slice(&0xC001_u16.to_be_bytes());

  let decoded = TsVector::decode(&raw)?;
  assert_eq!(decoded.to_string(), "'a':1A 'z':2B");
  Ok(())
}

#[test]
fn stripped_and_max_position_weights_round_trip() -> Result<(), TsError> {
  let vec = TsVector::parse("'a':1A,2B,3C,16383D")?
    .concat(TsVector::parse("'stripped':5")?.strip().setweight(b'A')?);
  let encoded = vec.encode()?;
  let decoded = TsVector::decode(&encoded)?;
  assert_eq!(decoded, vec);
  let stripped = decoded
    .find("stripped")
    .ok_or(TsError::Internal("missing stripped lexeme"))?;
  assert_eq!(stripped.position_cnt(), 0);
  assert_eq!(stripped.weight(), b'A');
  Ok(())
}
