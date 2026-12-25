//! Tests for static Unicode accent lookup and `Cow` string normalization.

#[cfg(feature = "alloc")]
use std::borrow::Cow;

use unaccent_rule::lookup;
#[cfg(feature = "alloc")]
use unaccent_rule::strip_accent;

#[test]
fn ascii_lookup_returns_none() {
  for code in 0_u8..=0x7f {
    let ch = char::from(code);
    assert_eq!(lookup(ch), None, "ASCII code {code:#x} should map to None");
  }
}

#[cfg(feature = "alloc")]
#[test]
fn ascii_input_borrows_without_allocation() {
  let empty = "";
  let out_empty = strip_accent(empty);
  assert!(matches!(out_empty, Cow::Borrowed("")));
  assert_eq!(out_empty.as_ptr(), empty.as_ptr());

  let ascii = "The quick brown fox jumps over 123 lazy dogs!";
  let out = strip_accent(ascii);
  assert!(matches!(out, Cow::Borrowed(_)));
  assert_eq!(out.as_ptr(), ascii.as_ptr());
  assert_eq!(out.len(), ascii.len());
}

#[cfg(feature = "alloc")]
#[test]
fn unmapped_scripts_borrow_without_allocation() {
  let untouched_li = [
    "한글 테스트",
    "대한민국",
    "がっこう カタカナ",
    "й Привет мир",
    "नमस्ते दुनिया",
    "中文测试",
    "🚀🦀🎉",
  ];
  for input in untouched_li {
    let out = strip_accent(input);
    assert!(
      matches!(out, Cow::Borrowed(_)),
      "{input:?} should stay borrowed"
    );
    assert_eq!(out.as_ptr(), input.as_ptr());
    assert_eq!(out.as_ref(), input);
  }
}

#[cfg(feature = "alloc")]
#[test]
fn latin_and_special_characters_are_replaced() {
  let case_li = [
    ("Éléphant", "Elephant"),
    ("crème brûlée", "creme brulee"),
    ("Straße", "Strasse"),
    ("Æther œuf", "AEther oeuf"),
    ("℃", "°C"),
    ("1½", "1 1/2"),
    ("ħ ŧ ı", "h t i"),
    ("ﬁancée", "fiancee"),
    ("ＡＢＣ１２３", "ABC123"),
    ("𝐇𝐞𝐥𝐥𝐨", "Hello"),
    ("⑴ ⒜ 🄐", "(1) (a) (A)"),
    ("Ёжик", "Ежик"),
    ("中文É", "中文E"),
    ("한글é가", "한글e가"),
  ];
  for (input, expected) in case_li {
    let out = strip_accent(input);
    assert!(
      matches!(out, Cow::Owned(_)),
      "{input:?} should allocate only when replaced"
    );
    assert_eq!(out.as_ref(), expected, "{input:?}");
  }
}

#[test]
fn four_block_boundaries_match_exact() {
  let hit_li = [
    ('\u{a1}', "!"),
    ('\u{1e49}', "n"),
    ('\u{1e4a}', "N"),
    ('\u{2c6c}', "z"),
    ('\u{2c6e}', "M"),
    ('\u{1d537}', "z"),
    ('\u{1d538}', "A"),
    ('\u{1f129}', "(Z)"),
  ];
  for (ch, expected) in hit_li {
    assert_eq!(lookup(ch), Some(expected), "{ch:?}");
  }

  let miss_li = ['\u{a0}', '\u{2c6d}', '\u{1f12a}', char::MAX];
  for ch in miss_li {
    assert_eq!(lookup(ch), None, "{ch:?}");
  }
}

#[test]
fn all_unicode_scalar_lookups_match_table_count() {
  let mut mapped_count = 0_usize;
  for ch in '\0'..=char::MAX {
    if let Some(repl) = lookup(ch) {
      assert!(!repl.is_empty(), "replacement for {ch:?} must be non-empty");
      mapped_count += 1;
    }
  }
  assert_eq!(mapped_count, 2556);
}
