use core::ops::Range;

use crate::{
  cut::{Cut, LangCut},
  format::{Model, UserDict, fst::WordFst, header::DICT_WEIGHT_LEN, trie::FusedTrie},
  i18n::Lang,
  mode::{CutMode, CutOption},
  plc::{
    feature::{CharType, MAX_WORD_CHAR, char_type, char_type_non_ascii, dict_slot, pack_type4},
    simd::{
      LOCK_FORBID, LOCK_FORCE, add_const_64, fill_bias, split_mask_64, split_mask_prefix_unlocked,
    },
    tcc::next_tcc_end,
  },
  script,
  token::Token,
};

const HISTORY: usize = 24;
const STEP: usize = 64;
const AHEAD: usize = 40;
const BUF_LEN: usize = HISTORY + STEP + AHEAD;
const HAN_BASE: usize = 1;
const HAN_BUF_LEN: usize = HAN_BASE + STEP + AHEAD;
const MAX_OOV_SEARCH_LEN: usize = 24;
const LOOKAHEAD: usize = 4;

const HAN4_IDX: usize = pack_type4(CharType::Han, CharType::Han, CharType::Han, CharType::Han);
const HAN_START_IDX: usize =
  pack_type4(CharType::Other, CharType::Han, CharType::Han, CharType::Han);
const HAN_END_IDX: usize = pack_type4(CharType::Han, CharType::Han, CharType::Han, CharType::Other);
const HAN_PAIR_IDX: usize = pack_type4(
  CharType::Other,
  CharType::Han,
  CharType::Han,
  CharType::Other,
);

// Keep AHEAD past max FusedTrie/UserDict lookahead and HISTORY >= OOV Search window.
const _: () = assert!(AHEAD > MAX_WORD_CHAR + 1);
const _: () = assert!(HISTORY >= MAX_OOV_SEARCH_LEN);

struct BlockBuf {
  score: [i16; BUF_LEN],
  lock: [u8; BUF_LEN],
  byte_off: [usize; BUF_LEN],
  char_id: [u16; BUF_LEN],
  ch: [char; BUF_LEN],
  kind: [CharType; BUF_LEN],
  dict2_mask: u128,
  dict3_mask: u128,
}

impl BlockBuf {
  fn new(bias: i16) -> Self {
    let mut score = [0i16; BUF_LEN];
    fill_bias(&mut score[HISTORY..BUF_LEN], bias);
    Self {
      score,
      lock: [0; BUF_LEN],
      byte_off: [0; BUF_LEN],
      char_id: [0; BUF_LEN],
      ch: ['\0'; BUF_LEN],
      kind: [CharType::Other; BUF_LEN],
      dict2_mask: 0,
      dict3_mask: 0,
    }
  }

  /// Shifts unconsumed tail at `step` back to index `0` and refills fresh horizon with `bias`.
  fn shift(&mut self, step: usize, bias: i16) {
    let keep = BUF_LEN - step;
    self.score.copy_within(step..BUF_LEN, 0);
    self.lock.copy_within(step..BUF_LEN, 0);
    self.byte_off.copy_within(step..BUF_LEN, 0);
    self.char_id.copy_within(step..BUF_LEN, 0);
    self.ch.copy_within(step..BUF_LEN, 0);
    self.kind.copy_within(step..BUF_LEN, 0);
    self.dict2_mask >>= step;
    self.dict3_mask >>= step;

    fill_bias(&mut self.score[keep..BUF_LEN], bias);
    self.lock[keep..BUF_LEN].fill(0);
    self.char_id[keep..BUF_LEN].fill(0);
    self.kind[keep..BUF_LEN].fill(CharType::Other);
  }
}

#[derive(Clone, Copy)]
struct Span {
  start_byte: usize,
  end_byte: usize,
  start_char: usize,
  end_char: usize,
  end_buf_idx: usize,
}

#[derive(Clone, Copy)]
struct CutState {
  start_char: usize,
  start_byte: usize,
  search: bool,
}

/// Pointwise Linear Classification (PLC) segmenter operating in O(1) stack space
/// with `fearless_simd` block evaluation, pure-Han fast path, and SWAR SwissTable trie.
#[derive(Clone, Copy, Debug)]
pub struct PlcSegmenter<'a> {
  model: Model<'a>,
  user_dict: Option<UserDict<'a>>,
}

impl<'a> PlcSegmenter<'a> {
  /// Creates a segmenter backed by `model` and an optional [`UserDict`].
  pub const fn new(model: Model<'a>, user_dict: Option<UserDict<'a>>) -> Self {
    Self { model, user_dict }
  }

  /// Borrowed zero-copy model.
  pub const fn model(&self) -> Model<'a> {
    self.model
  }

  /// Cuts `text` with streaming callback emission.
  pub fn cut_stream<'t, F: FnMut(Token<'t>)>(&self, text: &'t str, mode: CutMode, mut emit: F) {
    if text.is_empty() {
      return;
    }
    match mode {
      CutMode::Precise => self.cut_plc(text, false, &mut emit),
      CutMode::Search => self.cut_plc(text, true, &mut emit),
      CutMode::Full => self.cut_full(text, &mut emit),
    }
  }

  /// Ultra-lean path for runs already verified to be pure 3-byte BMP Han (`U+4E00..=U+9FFF`).
  pub(crate) fn cut_han_stream<'t, F: FnMut(Token<'t>)>(
    &self,
    text: &'t str,
    search: bool,
    emit: &mut F,
  ) {
    let byte_li = text.as_bytes();
    if byte_li.is_empty() {
      return;
    }
    if self.user_dict.is_some()
      || self.model.use_tcc()
      || self.model.is_empty()
      || !self.model.trie().has_direct_han_lut()
      || !byte_li.len().is_multiple_of(3)
    {
      self.cut_plc(text, search, emit);
      return;
    }

    let char_count = byte_li.len() / 3;
    if char_count <= 1 {
      emit(Token::word(text, 0, byte_li.len()));
      return;
    }

    if char_count <= STEP {
      if search {
        self.cut_han_short::<true, F>(text, char_count, emit);
      } else {
        self.cut_han_short::<false, F>(text, char_count, emit);
      }
    } else if search {
      self.cut_han_search_long(text, char_count, emit);
    } else {
      self.cut_han_stream_long(text, char_count, emit);
    }
  }

  /// Stack-minimal single-block path for pure-Han clauses `<= 64` chars (~95% of Chinese runs).
  fn cut_han_short<'t, const SEARCH: bool, F: FnMut(Token<'t>)>(
    &self,
    text: &'t str,
    char_count: usize,
    emit: &mut F,
  ) {
    let bias = self.model.bias();
    let max_word_char = self.model.max_word_char();
    let dict_weight = self.model.dict_weight();
    let search_threshold = self.model.search_threshold();
    let trie = self.model.trie();
    let type_lut = self.model.type_lut();

    let mut char_id = [0u16; STEP + LOOKAHEAD + 4];
    let mut score = [0i16; HAN_BASE + STEP + 2];

    let (tri_li, _) = text.as_bytes().as_chunks::<3>();
    for (slot, &tri) in char_id[HAN_BASE..HAN_BASE + char_count]
      .iter_mut()
      .zip(tri_li)
    {
      *slot = trie.char_id_han(decode_utf8_3(tri));
    }

    let init_max = if char_count == 2 {
      let v = bias.saturating_add(type_lut.get(HAN_PAIR_IDX));
      score[HAN_BASE + 1] = v;
      u32::from(v.unsigned_abs())
    } else {
      let han4_bias = bias.saturating_add(type_lut.get(HAN4_IDX));
      let start_bias = bias.saturating_add(type_lut.get(HAN_START_IDX));
      let end_bias = bias.saturating_add(type_lut.get(HAN_END_IDX));
      score[HAN_BASE + 1] = start_bias;
      score[(HAN_BASE + 2)..(HAN_BASE + char_count - 1)].fill(han4_bias);
      score[HAN_BASE + char_count - 1] = end_bias;
      max_abs3(han4_bias, start_bias, end_bias)
    };

    let mut dict2_mask = 0u64;
    let mut dict3_mask = 0u64;
    let safe_wrap = is_wrap_safe(init_max, max_word_char, dict_weight);
    score_han_window::<SEARCH>(
      safe_wrap,
      self.model,
      &char_id,
      &mut score,
      HAN_BASE..(HAN_BASE + char_count),
      HAN_BASE,
      |p, hit| {
        let rel = p - HAN_BASE;
        dict2_mask |= u64::from(hit & 1) << rel;
        dict3_mask |= u64::from(hit >> 1) << rel;
      },
    );

    let score_win: &[i16; STEP] = (&score[HAN_BASE..HAN_BASE + STEP])
      .try_into()
      .expect("64-slot score window");
    let mut split_mask = split_mask_prefix_unlocked(score_win, 1, char_count);
    let mut start_char = 0usize;
    let ctx = HanSearchCtx {
      dict2_mask: u128::from(dict2_mask),
      dict3_mask: u128::from(dict3_mask),
      score: &score,
      score_base: HAN_BASE,
      search_threshold,
      trie,
    };
    while split_mask != 0 {
      let rel = split_mask.trailing_zeros() as usize;
      split_mask &= split_mask - 1;
      if SEARCH {
        emit_han_search_u64(text, start_char, rel, &ctx, emit);
      } else {
        emit(Token::word(text, start_char * 3, rel * 3));
      }
      start_char = rel;
    }
    if SEARCH {
      emit_han_search_u64(text, start_char, char_count, &ctx, emit);
    } else {
      emit(Token::word(text, start_char * 3, text.len()));
    }
  }

  /// Streaming pure-Han path for long punctuation-free Han runs `> 64` chars (~420B stack).
  fn cut_han_stream_long<'t, F: FnMut(Token<'t>)>(
    &self,
    text: &'t str,
    total_char: usize,
    emit: &mut F,
  ) {
    let trie = self.model.trie();
    let (han4_bias, start_bias, end_bias, safe_wrap) = han_long_setup(self.model);
    let last_boundary = total_char - 1;

    let mut score = [0i16; HAN_BUF_LEN];
    fill_bias(&mut score[HAN_BASE..HAN_BUF_LEN], han4_bias);
    score[HAN_BASE + 1] = start_bias;
    if last_boundary < HAN_BUF_LEN - HAN_BASE {
      score[HAN_BASE + last_boundary] = end_bias;
    }
    let mut char_id = [0u16; HAN_BUF_LEN];

    let (tri_li, _) = text.as_bytes().as_chunks::<3>();
    let mut loaded_char = 0usize;
    let mut valid_end = HAN_BASE;
    let mut scored_end = HAN_BASE;
    let mut block_global_base = 0usize;
    let mut start_byte = 0usize;
    let mut first_block = true;

    loop {
      fill_han_char_id(trie, tri_li, &mut char_id, &mut valid_end, &mut loaded_char);

      let at_eof = loaded_char >= total_char;
      if at_eof && valid_end < HAN_BUF_LEN {
        char_id[valid_end..HAN_BUF_LEN].fill(0);
      }

      let score_limit = (HAN_BASE + STEP + 1).min(valid_end);
      score_han_window::<false>(
        safe_wrap,
        self.model,
        &char_id,
        &mut score,
        scored_end..score_limit,
        if block_global_base == 0 { HAN_BASE } else { 0 },
        |_, _| {},
      );
      scored_end = score_limit;

      let eval_start = if first_block { HAN_BASE + 1 } else { HAN_BASE };
      let eval_end = (HAN_BASE + STEP).min(valid_end);
      let is_done = at_eof && eval_end == valid_end;

      if eval_start < eval_end {
        let score_win: &[i16; STEP] = (&score[HAN_BASE..HAN_BASE + STEP])
          .try_into()
          .expect("64-slot score window");
        let mut split_mask =
          split_mask_prefix_unlocked(score_win, eval_start - HAN_BASE, eval_end - HAN_BASE);
        while split_mask != 0 {
          let rel = split_mask.trailing_zeros() as usize;
          split_mask &= split_mask - 1;
          let tok_end = (block_global_base + rel) * 3;
          emit(Token::word(text, start_byte, tok_end));
          start_byte = tok_end;
        }
      }

      if is_done {
        emit(Token::word(text, start_byte, text.len()));
        break;
      }

      let keep = HAN_BUF_LEN - STEP;
      score.copy_within(STEP..HAN_BUF_LEN, 0);
      char_id.copy_within(STEP..HAN_BUF_LEN, 0);
      fill_bias(&mut score[keep..HAN_BUF_LEN], han4_bias);
      char_id[keep..HAN_BUF_LEN].fill(0);

      valid_end -= STEP;
      scored_end -= STEP;
      block_global_base += STEP;
      first_block = false;

      let fresh_global_start = block_global_base + (keep - HAN_BASE);
      let fresh_global_end = block_global_base + (HAN_BUF_LEN - HAN_BASE);
      if last_boundary >= fresh_global_start && last_boundary < fresh_global_end {
        score[HAN_BASE + (last_boundary - block_global_base)] = end_bias;
      }
    }
  }

  /// Streaming pure-Han `Search` path for runs `> 64` chars, reusing depth-2/3 trie hits in bitmasks.
  fn cut_han_search_long<'t, F: FnMut(Token<'t>)>(
    &self,
    text: &'t str,
    total_char: usize,
    emit: &mut F,
  ) {
    let search_threshold = self.model.search_threshold();
    let trie = self.model.trie();
    let (han4_bias, start_bias, end_bias, safe_wrap) = han_long_setup(self.model);
    let last_boundary = total_char - 1;

    let mut score = [0i16; BUF_LEN];
    fill_bias(&mut score[HISTORY..BUF_LEN], han4_bias);
    score[HISTORY + 1] = start_bias;
    if last_boundary < BUF_LEN - HISTORY {
      score[HISTORY + last_boundary] = end_bias;
    }
    let mut char_id = [0u16; BUF_LEN];

    let (tri_li, _) = text.as_bytes().as_chunks::<3>();
    let mut loaded_char = 0usize;
    let mut valid_end = HISTORY;
    let mut scored_end = HISTORY;
    let mut block_global_base = 0usize;
    let mut start_char = 0usize;
    let mut dict2_mask = 0u128;
    let mut dict3_mask = 0u128;
    let mut first_block = true;

    loop {
      fill_han_char_id(trie, tri_li, &mut char_id, &mut valid_end, &mut loaded_char);

      let at_eof = loaded_char >= total_char;
      if at_eof && valid_end < BUF_LEN {
        char_id[valid_end..BUF_LEN].fill(0);
      }

      let score_limit = (HISTORY + STEP + 1).min(valid_end);
      score_han_window::<true>(
        safe_wrap,
        self.model,
        &char_id,
        &mut score,
        scored_end..score_limit,
        if block_global_base == 0 { HISTORY } else { 0 },
        |p, hit| {
          dict2_mask |= u128::from(hit & 1) << p;
          dict3_mask |= u128::from(hit >> 1) << p;
        },
      );
      scored_end = score_limit;

      let eval_start = if first_block { HISTORY + 1 } else { HISTORY };
      let eval_end = (HISTORY + STEP).min(valid_end);
      let is_done = at_eof && eval_end == valid_end;

      if eval_start < eval_end {
        let score_win: &[i16; STEP] = (&score[HISTORY..HISTORY + STEP])
          .try_into()
          .expect("64-slot score window");
        let mut split_mask =
          split_mask_prefix_unlocked(score_win, eval_start - HISTORY, eval_end - HISTORY);
        let ctx = HanSearchCtx {
          dict2_mask,
          dict3_mask,
          score: &score,
          score_base: 0,
          search_threshold,
          trie,
        };
        while split_mask != 0 {
          let rel = split_mask.trailing_zeros() as usize;
          split_mask &= split_mask - 1;
          let b = HISTORY + rel;
          let b_global = block_global_base + rel;
          emit_han_search_u128(text, start_char, b_global, b, &ctx, emit);
          start_char = b_global;
        }
      }

      if is_done {
        let ctx = HanSearchCtx {
          dict2_mask,
          dict3_mask,
          score: &score,
          score_base: 0,
          search_threshold,
          trie,
        };
        emit_han_search_u128(text, start_char, total_char, valid_end, &ctx, emit);
        break;
      }

      let keep = BUF_LEN - STEP;
      score.copy_within(STEP..BUF_LEN, 0);
      char_id.copy_within(STEP..BUF_LEN, 0);
      dict2_mask >>= STEP;
      dict3_mask >>= STEP;
      fill_bias(&mut score[keep..BUF_LEN], han4_bias);
      char_id[keep..BUF_LEN].fill(0);

      valid_end -= STEP;
      scored_end -= STEP;
      block_global_base += STEP;
      first_block = false;

      let fresh_global_start = block_global_base + (keep - HISTORY);
      let fresh_global_end = block_global_base + (BUF_LEN - HISTORY);
      if last_boundary >= fresh_global_start && last_boundary < fresh_global_end {
        score[HISTORY + (last_boundary - block_global_base)] = end_bias;
      }
    }
  }

  fn cut_plc<'t, F: FnMut(Token<'t>)>(&self, text: &'t str, search: bool, emit: &mut F) {
    let model_empty = self.model.is_empty();
    let bias = self.model.bias();
    let max_word_char = self.model.max_word_char();
    let dict_weight = self.model.dict_weight();
    let trie = self.model.trie();
    let type_lut = self.model.type_lut();
    let use_tcc = self.model.use_tcc();
    let active_ud = self.user_dict.filter(|ud| !ud.is_empty());
    let unlocked = !use_tcc && active_ud.is_none();
    let need_ch = active_ud.is_some() || model_empty;
    let byte_li = text.as_bytes();
    let mut byte_pos = 0usize;

    let mut buf = BlockBuf::new(bias);
    let mut state = CutState {
      start_char: 0,
      start_byte: 0,
      search,
    };
    let mut tcc_end_byte = 0usize;
    let mut user_end_char = 0usize;
    let mut block_global_base = 0usize;
    let mut valid_end = HISTORY;
    let mut scored_end = HISTORY;
    let mut first_block = true;
    let mut char_count = 0usize;

    loop {
      while valid_end < BUF_LEN && byte_pos < byte_li.len() {
        let b0 = byte_li[byte_pos];
        buf.byte_off[valid_end] = byte_pos;
        if b0 < 0x80 {
          let ch = b0 as char;
          if need_ch {
            buf.ch[valid_end] = ch;
          }
          buf.kind[valid_end] = char_type(ch);
          buf.char_id[valid_end] = trie.char_id_bmp(u32::from(b0));
          byte_pos += 1;
        } else if (0xE0..=0xEF).contains(&b0) && byte_pos + 3 <= byte_li.len() {
          let b1 = byte_li[byte_pos + 1];
          let b2 = byte_li[byte_pos + 2];
          let u = decode_utf8_3([b0, b1, b2]);
          buf.char_id[valid_end] = trie.char_id_bmp(u);
          let is_han_range = (0xE5..=0xE9).contains(&b0) || (b0 == 0xE4 && b1 >= 0xB8);
          if is_han_range {
            buf.kind[valid_end] = CharType::Han;
            if need_ch {
              buf.ch[valid_end] = char::from_u32(u).unwrap_or('\0');
            }
          } else {
            let ch = char::from_u32(u).unwrap_or('\0');
            if need_ch {
              buf.ch[valid_end] = ch;
            }
            buf.kind[valid_end] = char_type_non_ascii(ch, u);
          }
          byte_pos += 3;
        } else {
          let ch = text[byte_pos..].chars().next().expect("valid utf8");
          if need_ch {
            buf.ch[valid_end] = ch;
          }
          buf.kind[valid_end] = char_type(ch);
          buf.char_id[valid_end] = trie.char_id(ch);
          byte_pos += ch.len_utf8();
        }
        valid_end += 1;
        char_count += 1;
      }

      if first_block && valid_end == HISTORY {
        return;
      }

      let at_eof = byte_pos >= byte_li.len();
      if at_eof && valid_end < BUF_LEN {
        buf.char_id[valid_end..BUF_LEN].fill(0);
        buf.kind[valid_end..BUF_LEN].fill(CharType::Other);
      }

      let score_limit = (HISTORY + STEP + 1).min(valid_end);
      for p in scored_end..score_limit {
        let p_global = block_global_base + (p - HISTORY);
        let char_byte = buf.byte_off[p];

        if use_tcc {
          if char_byte < tcc_end_byte {
            buf.lock[p] |= LOCK_FORBID;
          } else {
            tcc_end_byte = next_tcc_end(text, char_byte);
          }
        }

        if !model_empty {
          if search {
            let hit = score_position::<false, true>(
              trie,
              &buf.char_id,
              &mut buf.score,
              p,
              p_global > 0,
              max_word_char,
              dict_weight,
            );
            buf.dict2_mask |= u128::from(hit & 1) << p;
            buf.dict3_mask |= u128::from(hit >> 1) << p;
          } else {
            score_position::<false, false>(
              trie,
              &buf.char_id,
              &mut buf.score,
              p,
              p_global > 0,
              max_word_char,
              dict_weight,
            );
          }
        }

        if let Some(ud) = active_ud
          && p_global >= user_end_char
        {
          let mut best_len = 0usize;
          ud.fst()
            .for_each_prefix_char(text, char_byte, buf.ch[p], |_, len| {
              if len <= MAX_WORD_CHAR && len > best_len {
                best_len = len;
              }
            });
          if best_len > 0 {
            if p_global > 0 {
              buf.lock[p] |= LOCK_FORCE;
            }
            buf.lock[p + best_len] |= LOCK_FORCE;
            for slot in &mut buf.lock[(p + 1)..(p + best_len)] {
              *slot |= LOCK_FORBID;
            }
            user_end_char = p_global + best_len;
          }
        }
      }
      scored_end = score_limit;

      let eval_start = if first_block { HISTORY + 1 } else { HISTORY };
      let eval_end = (HISTORY + STEP).min(valid_end);
      let is_done = at_eof && eval_end == valid_end;

      if eval_start < eval_end {
        if !model_empty {
          let all_han = buf.kind[(eval_start - 2)..=eval_end]
            .iter()
            .all(|&k| k == CharType::Han);
          if all_han {
            let win: &mut [i16; STEP] = (&mut buf.score[HISTORY..HISTORY + STEP])
              .try_into()
              .expect("64-slot score slice");
            add_const_64(win, type_lut.get(HAN4_IDX));
          } else {
            for b in eval_start..eval_end {
              let t0 = buf.kind[b - 2];
              let t1 = buf.kind[b - 1];
              let t2 = buf.kind[b];
              let t3 = buf.kind[b + 1];
              add_score(&mut buf.score, b, type_lut.get(pack_type4(t0, t1, t2, t3)));
            }
          }

          let score_win: &[i16; STEP] = (&buf.score[HISTORY..HISTORY + STEP])
            .try_into()
            .expect("64-slot score slice");
          let mut split_mask = if unlocked {
            split_mask_prefix_unlocked(score_win, eval_start - HISTORY, eval_end - HISTORY)
          } else {
            let lock_win: &[u8; STEP] = (&buf.lock[HISTORY..HISTORY + STEP])
              .try_into()
              .expect("64-slot lock slice");
            split_mask_64(
              score_win,
              lock_win,
              eval_start - HISTORY,
              eval_end - HISTORY,
            )
          };
          if unlocked && !search {
            while split_mask != 0 {
              let rel = split_mask.trailing_zeros() as usize;
              split_mask &= split_mask - 1;
              let b = HISTORY + rel;
              let tok_end_byte = buf.byte_off[b];
              emit(Token::word(text, state.start_byte, tok_end_byte));
              state.start_char = block_global_base + rel;
              state.start_byte = tok_end_byte;
            }
          } else {
            while split_mask != 0 {
              let rel = split_mask.trailing_zeros() as usize;
              split_mask &= split_mask - 1;
              let b = HISTORY + rel;
              let b_global = block_global_base + rel;
              self.emit_boundary(text, b, b_global, &mut state, &buf, emit);
            }
          }
        } else {
          for b in eval_start..eval_end {
            if self.should_split_empty(buf.lock[b], buf.ch[b - 1], buf.ch[b]) {
              let b_global = block_global_base + (b - HISTORY);
              self.emit_boundary(text, b, b_global, &mut state, &buf, emit);
            }
          }
        }
      }

      if is_done {
        let span = Span {
          start_byte: state.start_byte,
          end_byte: text.len(),
          start_char: state.start_char,
          end_char: char_count,
          end_buf_idx: valid_end,
        };
        self.emit_token(text, span, state.search, &buf, emit);
        break;
      }

      buf.shift(STEP, bias);
      valid_end -= STEP;
      scored_end -= STEP;
      block_global_base += STEP;
      first_block = false;
    }
  }

  #[inline]
  fn emit_boundary<'t, F: FnMut(Token<'t>)>(
    &self,
    text: &'t str,
    b: usize,
    b_global: usize,
    state: &mut CutState,
    buf: &BlockBuf,
    emit: &mut F,
  ) {
    let tok_end_byte = buf.byte_off[b];
    let span = Span {
      start_byte: state.start_byte,
      end_byte: tok_end_byte,
      start_char: state.start_char,
      end_char: b_global,
      end_buf_idx: b,
    };
    self.emit_token(text, span, state.search, buf, emit);
    state.start_char = b_global;
    state.start_byte = tok_end_byte;
  }

  #[inline]
  fn should_split_empty(&self, lock: u8, prev_ch: char, curr_ch: char) -> bool {
    if (lock & LOCK_FORBID) != 0 {
      return false;
    }
    if (lock & LOCK_FORCE) != 0 {
      return true;
    }
    if self.model.use_tcc() {
      return true;
    }
    if self.model.lang() == Lang::Ja {
      return script::is_fine_boundary(prev_ch, curr_ch);
    }
    true
  }

  fn emit_token<'t, F: FnMut(Token<'t>)>(
    &self,
    text: &'t str,
    span: Span,
    search: bool,
    buf: &BlockBuf,
    emit: &mut F,
  ) {
    let char_len = span.end_char - span.start_char;
    if !search || char_len <= 2 {
      emit(Token::word(text, span.start_byte, span.end_byte));
      return;
    }

    let trie = self.model.trie();
    let user_fst = self
      .user_dict
      .filter(|ud| !ud.is_empty())
      .map(|ud| ud.fst());
    let mut emitted_sub = 0usize;

    if !self.model.is_empty() && char_len <= span.end_buf_idx && user_fst.is_none() {
      let start_buf = span.end_buf_idx - char_len;
      let m2 = (buf.dict2_mask >> start_buf) & low_mask_u128(char_len - 1);
      let m3 = if char_len >= 4 {
        (buf.dict3_mask >> start_buf) & low_mask_u128(char_len - 2)
      } else {
        0
      };
      if (m2 | m3) != 0 {
        emitted_sub = 1;
        emit_mask_subword(text, start_buf, 2, m2, &span, buf, emit);
        emit_mask_subword(text, start_buf, 3, m3, &span, buf, emit);
      }
    } else {
      emitted_sub = emit_trie_subword(
        text,
        span.start_byte,
        span.end_byte,
        char_len,
        trie,
        user_fst,
        emit,
      );
    }

    if emitted_sub == 0 && char_len <= MAX_OOV_SEARCH_LEN && !self.model.is_empty() {
      let threshold = self.model.search_threshold();
      let mut sub_start_byte = span.start_byte;
      let start_buf_idx = span.end_buf_idx - char_len;
      for slot in (start_buf_idx + 1)..span.end_buf_idx {
        if (buf.lock[slot] & LOCK_FORBID) == 0 && buf.score[slot] > threshold {
          let split_byte = buf.byte_off[slot];
          emit(Token::word(text, sub_start_byte, split_byte));
          sub_start_byte = split_byte;
        }
      }
      if sub_start_byte > span.start_byte {
        emit(Token::word(text, sub_start_byte, span.end_byte));
      }
    }

    emit(Token::word(text, span.start_byte, span.end_byte));
  }

  fn cut_full<'t, F: FnMut(Token<'t>)>(&self, text: &'t str, emit: &mut F) {
    let trie = self.model.trie();
    let user_fst = self.user_dict.map(|ud| ud.fst());
    let use_tcc = self.model.use_tcc();
    let is_ja = self.model.lang() == Lang::Ja;
    let mut pos = 0usize;
    let mut oov_start: Option<usize> = None;
    let mut oov_prev_ch = '\0';

    while pos < text.len() {
      let mut any = false;
      let prev_oov = oov_start;

      trie.for_each_word_prefix(text, pos, |end, _| {
        if let Some(os) = oov_start.take() {
          emit(Token::word(text, os, pos));
        }
        emit(Token::word(text, pos, end));
        any = true;
      });
      if let Some(ufst) = user_fst {
        ufst.for_each_prefix(text, pos, |end, _| {
          if let Some(os) = oov_start.take() {
            emit(Token::word(text, os, pos));
          }
          if !trie.contains(&text[pos..end]) {
            emit(Token::word(text, pos, end));
          }
          any = true;
        });
      }

      if !any {
        if use_tcc {
          let end = next_tcc_end(text, pos);
          emit(Token::word(text, pos, end));
          pos = end;
          continue;
        }
        if is_ja {
          let curr_ch = text[pos..].chars().next().expect("pos < text.len()");
          if let Some(os) = prev_oov {
            if script::is_fine_boundary(oov_prev_ch, curr_ch) {
              emit(Token::word(text, os, pos));
              oov_start = Some(pos);
            }
          } else {
            oov_start = Some(pos);
          }
          oov_prev_ch = curr_ch;
        } else {
          let end = script::next_char(text, pos);
          emit(Token::word(text, pos, end));
          pos = end;
          continue;
        }
      }
      pos = script::next_char(text, pos);
    }

    if let Some(os) = oov_start {
      emit(Token::word(text, os, text.len()));
    }
  }
}

/// Proves that no partial sum at any boundary can overflow `i16` when using wrapping adds:
/// sums exact worst-case magnitude of initial bias+type, uni/bi/tri (`9 * 128`), and every
/// overlapping dictionary match across `2..=max_word_char`.
#[inline]
const fn is_wrap_safe(
  init_max: u32,
  max_word_char: usize,
  dict_weight: &[i8; DICT_WEIGHT_LEN],
) -> bool {
  let mut bound = init_max + 9 * 128;
  let mut len = 2usize;
  while len <= max_word_char {
    let b1 = dict_slot(1, len) * 3;
    let b2 = dict_slot(2, len) * 3;
    let max_l = max_u8(
      dict_weight[b1].unsigned_abs(),
      dict_weight[b2].unsigned_abs(),
    ) as u32;
    let max_r = max_u8(
      dict_weight[b1 + 1].unsigned_abs(),
      dict_weight[b2 + 1].unsigned_abs(),
    ) as u32;
    let max_m = max_u8(
      dict_weight[b1 + 2].unsigned_abs(),
      dict_weight[b2 + 2].unsigned_abs(),
    ) as u32;
    bound += max_l + max_r + ((len as u32) - 1) * max_m;
    len += 1;
  }
  bound <= i16::MAX as u32
}

#[inline(always)]
const fn max_u8(a: u8, b: u8) -> u8 {
  if a > b { a } else { b }
}

#[inline(always)]
fn add_delta<const WRAP: bool>(val: i16, delta: i16) -> i16 {
  if WRAP {
    val.wrapping_add(delta)
  } else {
    val.saturating_add(delta)
  }
}

#[inline(always)]
fn add_score(score: &mut [i16], pos: usize, delta: i16) {
  score[pos] = score[pos].saturating_add(delta);
}

#[inline(always)]
const fn decode_utf8_3([b0, b1, b2]: [u8; 3]) -> u32 {
  (((b0 & 0x0F) as u32) << 12) | (((b1 & 0x3F) as u32) << 6) | ((b2 & 0x3F) as u32)
}

#[inline(always)]
fn max_abs3(a: i16, b: i16, c: i16) -> u32 {
  u32::from(a.unsigned_abs().max(b.unsigned_abs()).max(c.unsigned_abs()))
}

#[inline(always)]
fn han_long_setup(model: Model<'_>) -> (i16, i16, i16, bool) {
  let bias = model.bias();
  let type_lut = model.type_lut();
  let han4_bias = bias.saturating_add(type_lut.get(HAN4_IDX));
  let start_bias = bias.saturating_add(type_lut.get(HAN_START_IDX));
  let end_bias = bias.saturating_add(type_lut.get(HAN_END_IDX));
  let init_max = max_abs3(han4_bias, start_bias, end_bias);
  let safe_wrap = is_wrap_safe(init_max, model.max_word_char(), model.dict_weight());
  (han4_bias, start_bias, end_bias, safe_wrap)
}

#[inline(always)]
fn fill_han_char_id<const N: usize>(
  trie: &FusedTrie<'_>,
  tri_li: &[[u8; 3]],
  char_id: &mut [u16; N],
  valid_end: &mut usize,
  loaded_char: &mut usize,
) {
  while *valid_end < N && *loaded_char < tri_li.len() {
    char_id[*valid_end] = trie.char_id_han(decode_utf8_3(tri_li[*loaded_char]));
    *valid_end += 1;
    *loaded_char += 1;
  }
}

#[inline(always)]
fn score_han_window<const TRACK_SUB: bool>(
  safe_wrap: bool,
  model: Model<'_>,
  char_id: &[u16],
  score: &mut [i16],
  range: Range<usize>,
  zero_pos: usize,
  on_hit: impl FnMut(usize, u8),
) {
  #[inline(always)]
  fn run<const WRAP: bool, const TRACK_SUB: bool>(
    model: Model<'_>,
    char_id: &[u16],
    score: &mut [i16],
    range: Range<usize>,
    zero_pos: usize,
    mut on_hit: impl FnMut(usize, u8),
  ) {
    let trie = model.trie();
    let max_word_char = model.max_word_char();
    let dict_weight = model.dict_weight();
    for p in range {
      let hit = score_position::<WRAP, TRACK_SUB>(
        trie,
        char_id,
        score,
        p,
        p != zero_pos,
        max_word_char,
        dict_weight,
      );
      if TRACK_SUB {
        on_hit(p, hit);
      }
    }
  }

  if safe_wrap {
    run::<true, TRACK_SUB>(model, char_id, score, range, zero_pos, on_hit);
  } else {
    run::<false, TRACK_SUB>(model, char_id, score, range, zero_pos, on_hit);
  }
}

#[inline(always)]
fn emit_mask_subword<'t, F: FnMut(Token<'t>)>(
  text: &'t str,
  start_buf: usize,
  width: usize,
  mut mask: u128,
  span: &Span,
  buf: &BlockBuf,
  emit: &mut F,
) {
  while mask != 0 {
    let rel = mask.trailing_zeros() as usize;
    mask &= mask - 1;
    let s_slot = start_buf + rel;
    let e_slot = s_slot + width;
    let sub_end = if e_slot == span.end_buf_idx {
      span.end_byte
    } else {
      buf.byte_off[e_slot]
    };
    emit(Token::word(text, buf.byte_off[s_slot], sub_end));
  }
}

#[inline(always)]
const fn low_mask_u64(bits: usize) -> u64 {
  if bits >= 64 {
    u64::MAX
  } else {
    (1u64 << bits) - 1
  }
}

#[inline(always)]
const fn low_mask_u128(bits: usize) -> u128 {
  if bits >= 128 {
    u128::MAX
  } else {
    (1u128 << bits) - 1
  }
}

fn emit_trie_subword<'t, F: FnMut(Token<'t>)>(
  text: &'t str,
  start_byte: usize,
  end_byte: usize,
  char_len: usize,
  trie: &FusedTrie<'_>,
  user_fst: Option<WordFst<'_>>,
  emit: &mut F,
) -> usize {
  let tok_slice = &text[start_byte..end_byte];
  let mut emitted_sub = 0usize;
  let max_width = 3usize.min(char_len - 1);
  for width in 2..=max_width {
    let mut pos_ring = [0usize; 4];
    for (idx, (off, ch)) in tok_slice.char_indices().enumerate() {
      pos_ring[idx & 3] = off;
      if idx + 1 >= width {
        let sub_start = pos_ring[(idx + 1 - width) & 3];
        let sub_end = off + ch.len_utf8();
        let sub = &tok_slice[sub_start..sub_end];
        if trie.contains(sub) || user_fst.is_some_and(|fst| fst.contains(sub)) {
          emit(Token::word(
            text,
            start_byte + sub_start,
            start_byte + sub_end,
          ));
          emitted_sub += 1;
        }
      }
    }
  }
  emitted_sub
}

#[inline(always)]
fn emit_oov_weak_han<'t, F: FnMut(Token<'t>)>(
  text: &'t str,
  start_char: usize,
  end_char: usize,
  score: &[i16],
  score_start: usize,
  search_threshold: i16,
  emit: &mut F,
) {
  let char_len = end_char - start_char;
  let mut sub_start = start_char;
  for rel in 1..char_len {
    if score[score_start + rel] > search_threshold {
      let split_char = start_char + rel;
      emit(Token::word(text, sub_start * 3, split_char * 3));
      sub_start = split_char;
    }
  }
  if sub_start > start_char {
    emit(Token::word(text, sub_start * 3, end_char * 3));
  }
}

trait HanMask: Copy {
  fn is_nonzero(self) -> bool;
  fn pop_tz(&mut self) -> usize;
}

impl HanMask for u64 {
  #[inline(always)]
  fn is_nonzero(self) -> bool {
    self != 0
  }

  #[inline(always)]
  fn pop_tz(&mut self) -> usize {
    let rel = self.trailing_zeros() as usize;
    *self &= *self - 1;
    rel
  }
}

impl HanMask for u128 {
  #[inline(always)]
  fn is_nonzero(self) -> bool {
    self != 0
  }

  #[inline(always)]
  fn pop_tz(&mut self) -> usize {
    let rel = self.trailing_zeros() as usize;
    *self &= *self - 1;
    rel
  }
}

#[inline(always)]
fn emit_han_mask_sub<'t, M: HanMask, F: FnMut(Token<'t>)>(
  text: &'t str,
  char_range: Range<usize>,
  mut m2: M,
  mut m3: M,
  score_start: usize,
  ctx: &HanSearchCtx<'_>,
  emit: &mut F,
) {
  let start_char = char_range.start;
  let end_char = char_range.end;
  let char_len = end_char - start_char;
  if m2.is_nonzero() || m3.is_nonzero() {
    while m2.is_nonzero() {
      let s = (start_char + m2.pop_tz()) * 3;
      emit(Token::word(text, s, s + 6));
    }
    while m3.is_nonzero() {
      let s = (start_char + m3.pop_tz()) * 3;
      emit(Token::word(text, s, s + 9));
    }
  } else if char_len <= MAX_OOV_SEARCH_LEN {
    emit_oov_weak_han(
      text,
      start_char,
      end_char,
      ctx.score,
      score_start,
      ctx.search_threshold,
      emit,
    );
  }
}

struct HanSearchCtx<'a> {
  dict2_mask: u128,
  dict3_mask: u128,
  score: &'a [i16],
  score_base: usize,
  search_threshold: i16,
  trie: &'a FusedTrie<'a>,
}

#[inline(always)]
fn emit_han_search_u64<'t, F: FnMut(Token<'t>)>(
  text: &'t str,
  start_char: usize,
  end_char: usize,
  ctx: &HanSearchCtx<'_>,
  emit: &mut F,
) {
  let char_len = end_char - start_char;
  if char_len <= 2 {
    emit(Token::word(text, start_char * 3, end_char * 3));
    return;
  }
  let d2 = ctx.dict2_mask as u64;
  let d3 = ctx.dict3_mask as u64;
  let m2 = (d2 >> start_char) & low_mask_u64(char_len - 1);
  let m3 = if char_len >= 4 {
    (d3 >> start_char) & low_mask_u64(char_len - 2)
  } else {
    0
  };
  emit_han_mask_sub(
    text,
    start_char..end_char,
    m2,
    m3,
    ctx.score_base + start_char,
    ctx,
    emit,
  );
  emit(Token::word(text, start_char * 3, end_char * 3));
}

#[inline(always)]
fn emit_han_search_u128<'t, F: FnMut(Token<'t>)>(
  text: &'t str,
  start_char: usize,
  end_char: usize,
  end_buf: usize,
  ctx: &HanSearchCtx<'_>,
  emit: &mut F,
) {
  let char_len = end_char - start_char;
  if char_len <= 2 {
    emit(Token::word(text, start_char * 3, end_char * 3));
    return;
  }
  if char_len <= end_buf {
    let start_buf = end_buf - char_len;
    let m2 = (ctx.dict2_mask >> start_buf) & low_mask_u128(char_len - 1);
    let m3 = if char_len >= 4 {
      (ctx.dict3_mask >> start_buf) & low_mask_u128(char_len - 2)
    } else {
      0
    };
    emit_han_mask_sub(text, start_char..end_char, m2, m3, start_buf, ctx, emit);
  } else {
    emit_trie_subword(
      text,
      start_char * 3,
      end_char * 3,
      char_len,
      ctx.trie,
      None,
      emit,
    );
  }
  emit(Token::word(text, start_char * 3, end_char * 3));
}

#[inline(always)]
fn score_position<const WRAP: bool, const TRACK_SUB: bool>(
  trie: &FusedTrie<'_>,
  char_id: &[u16],
  score: &mut [i16],
  p: usize,
  has_prev: bool,
  max_word_char: usize,
  dict_weight: &[i8; DICT_WEIGHT_LEN],
) -> u8 {
  trie.prefetch_depth2(char_id[p + LOOKAHEAD], char_id[p + LOOKAHEAD + 1]);
  let id0 = char_id[p];
  if id0 == 0 {
    return 0;
  }

  let uni_w = trie.root_weight(id0);
  let Some(win) = score.get_mut((p - 1)..(p + 3)) else {
    return 0;
  };
  win[0] = add_delta::<WRAP>(win[0], i16::from(uni_w[0]));
  win[1] = add_delta::<WRAP>(win[1], i16::from(uni_w[1]));
  win[2] = add_delta::<WRAP>(win[2], i16::from(uni_w[2]));
  win[3] = add_delta::<WRAP>(win[3], i16::from(uni_w[3]));

  let id1 = char_id[p + 1];
  if id1 == 0 {
    return 0;
  }
  let Some(mut slot) = trie.probe_slot(u32::from(id0), id1) else {
    return 0;
  };
  win[1] = add_delta::<WRAP>(win[1], i16::from(slot.weight[0]));
  win[2] = add_delta::<WRAP>(win[2], i16::from(slot.weight[1]));
  win[3] = add_delta::<WRAP>(win[3], i16::from(slot.weight[2]));

  let mut sub_hit = 0u8;
  if slot.word_tier != 0 {
    if TRACK_SUB {
      sub_hit |= 1;
    }
    if max_word_char >= 2 {
      let base = dict_slot(slot.word_tier, 2) * 3;
      if has_prev {
        win[1] = add_delta::<WRAP>(win[1], i16::from(dict_weight[base]));
      }
      win[3] = add_delta::<WRAP>(win[3], i16::from(dict_weight[base + 1]));
      win[2] = add_delta::<WRAP>(win[2], i16::from(dict_weight[base + 2]));
    }
  }
  if slot.child_id == 0 {
    return sub_hit;
  }

  let id2 = char_id[p + 2];
  if id2 == 0 || !FusedTrie::child_may_have_child(slot.bloom12, slot.bloom8, id2) {
    return sub_hit;
  }
  let Some(next_slot) = trie.probe_slot(slot.child_id, id2) else {
    return sub_hit;
  };
  slot = next_slot;
  win[2] = add_delta::<WRAP>(win[2], i16::from(slot.weight[0]));
  win[3] = add_delta::<WRAP>(win[3], i16::from(slot.weight[1]));
  if slot.word_tier != 0 {
    if TRACK_SUB {
      sub_hit |= 2;
    }
    if max_word_char >= 3 {
      apply_dict_score::<WRAP>(score, p, has_prev, 3, slot.word_tier, dict_weight);
    }
  }

  let mut len = 3usize;
  while slot.child_id != 0 && len < max_word_char {
    let next_id = char_id[p + len];
    if next_id == 0 || !FusedTrie::child_may_have_child(slot.bloom12, slot.bloom8, next_id) {
      break;
    }
    let Some(deep_slot) = trie.probe_slot(slot.child_id, next_id) else {
      break;
    };
    slot = deep_slot;
    len += 1;
    if slot.word_tier != 0 {
      apply_dict_score::<WRAP>(score, p, has_prev, len, slot.word_tier, dict_weight);
    }
  }
  sub_hit
}

#[inline(always)]
fn apply_dict_score<const WRAP: bool>(
  score: &mut [i16],
  p: usize,
  has_prev: bool,
  len: usize,
  word_tier: u8,
  dict_weight: &[i8; DICT_WEIGHT_LEN],
) {
  let base = dict_slot(word_tier, len) * 3;
  if has_prev {
    score[p] = add_delta::<WRAP>(score[p], i16::from(dict_weight[base]));
  }
  score[p + len] = add_delta::<WRAP>(score[p + len], i16::from(dict_weight[base + 1]));
  let mid = i16::from(dict_weight[base + 2]);
  for item in &mut score[(p + 1)..(p + len)] {
    *item = add_delta::<WRAP>(*item, mid);
  }
}

impl Cut for PlcSegmenter<'_> {
  fn cut_opt<'a, F: FnMut(Token<'a>)>(&self, text: &'a str, opt: CutOption, emit: F) {
    self.cut_stream(text, opt.mode, emit);
  }
}

impl LangCut for PlcSegmenter<'_> {
  #[inline]
  fn matches(&self, _ch: char) -> bool {
    true
  }

  fn cut_run<'t, F: FnMut(Token<'t>)>(&self, run: &'t str, mode: CutMode, emit: F) {
    let seg = Self::new(self.model, self.user_dict);
    seg.cut_stream(run, mode, emit);
  }
}
