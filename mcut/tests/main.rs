use aok::{OK, Void};
use ctor::ctor;
#[cfg(any(
  feature = "zh",
  feature = "ja",
  feature = "th",
  feature = "zh-sm",
  feature = "ja-sm",
  feature = "th-sm",
  feature = "build"
))]
use log::info;
use log_init::init;
#[cfg(feature = "global")]
use mcut::MCUT;
#[cfg(feature = "build")]
use mcut::PlcSegmenter;
#[cfg(feature = "build")]
use mcut::build_api::{ModelDraft, NgramKey, WordFst, build_fst_iter};
use mcut::{
  Cut, CutMode, CutOption, Cutter, Error, Lang, LangCut, Model, OwnedModel, OwnedUserDict, PlcLang,
  Token, TokenKind, UserDict, detect_lang,
};

#[ctor(unsafe)]
fn _log_init() {
  init();
}

fn default_cutter() -> Cutter<'static> {
  #[cfg(feature = "global")]
  {
    MCUT
  }
  #[cfg(not(feature = "global"))]
  {
    Cutter::default()
  }
}

fn assert_offset_invariant(text: &str, mode: CutMode, keep_separator: bool) {
  let tok_li = default_cutter().cut(
    text,
    CutOption {
      mode,
      keep_separator,
    },
  );
  for tok in tok_li {
    assert_eq!(&text[tok.start..tok.end], tok.text);
  }
}

#[test]
fn empty_whitespace_punct_and_offset() -> Void {
  for s in ["", "   \t\n ", "！？，。...", "Hello, 世界 12345!"] {
    for &mode in CutMode::ALL {
      assert_offset_invariant(s, mode, false);
      assert_offset_invariant(s, mode, true);
    }
  }
  let cutter = default_cutter();
  assert!(cutter.cut("", CutMode::Precise).is_empty());
  assert!(cutter.cut("   ", CutMode::Precise).is_empty());
  OK
}

#[cfg(feature = "global")]
#[test]
fn global_mcut_smoke() -> Void {
  let tok_li: Vec<&str> = MCUT
    .cut(
      "Hello, Rust-2026 世界!",
      CutOption::precise().with_separator(),
    )
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(tok_li.contains(&"Hello"));
  assert!(tok_li.contains(&"Rust-2026"));
  assert!(tok_li.contains(&","));
  assert!(tok_li.contains(&"!"));
  OK
}

#[test]
fn word_lang_and_number() -> Void {
  let cutter = default_cutter();

  let ko_li: Vec<&str> = cutter
    .cut("한국어 텍스트입니다", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(ko_li, vec!["한국어", "텍스트입니다"]);

  let en_precise: Vec<&str> = cutter
    .cut("don't state-of-the-art", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(en_precise, vec!["don't", "state-of-the-art"]);

  let en_full: Vec<&str> = cutter
    .cut("don't state-of-the-art", CutMode::Full)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(en_full, vec!["don", "t", "state", "of", "the", "art"]);

  let ru_li: Vec<&str> = cutter
    .cut("Привет мир 42", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(ru_li, vec!["Привет", "мир", "42"]);

  let ar_li: Vec<&str> = cutter
    .cut("مرحبا بالعالم 2026", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(ar_li, vec!["مرحبا", "بالعالم", "2026"]);

  let tok_li = cutter.cut("rust 2026!", CutOption::precise().with_separator());
  assert_eq!(tok_li.len(), 4);
  assert_eq!(tok_li[0].kind, TokenKind::Word);
  assert_eq!(tok_li[1].kind, TokenKind::Space);
  assert_eq!(tok_li[2].kind, TokenKind::Number);
  assert_eq!(tok_li[2].text, "2026");
  assert_eq!(tok_li[3].kind, TokenKind::Punct);
  OK
}

#[test]
fn detect_lang_smoke() -> Void {
  assert_eq!(detect_lang("南京市长江大桥"), Lang::Zh);
  assert_eq!(detect_lang("日本語のテキスト"), Lang::Ja);
  assert_eq!(detect_lang("한국어"), Lang::Ko);
  assert_eq!(detect_lang("ภาษาไทย"), Lang::Th);
  assert_eq!(detect_lang("Привет"), Lang::Ru);
  assert_eq!(detect_lang("مرحبا"), Lang::Ar);
  assert_eq!(detect_lang("hello"), Lang::En);
  assert_eq!(
    detect_lang("我们今天讨论一下在中文文档里出现ありがとう的情况，请确认这样是否依然识别为中文。"),
    Lang::Zh
  );
  OK
}

#[test]
fn mixed_alphanum_script_and_overlay() -> Void {
  let cutter = default_cutter();
  let tech = "Rust 1.85支持UTF-8、GPT-4o和i18n，v1.20.3性能提升3.5倍！1,000,000和2026年 foo_bar по-русски 32-bit";
  let search_text = "PostgreSQL parseJSONData my_CamelCase -3.14 1,000.50 state-of-the-art";
  let search_tok: Vec<&str> = cutter
    .cut(search_text, CutMode::Search)
    .into_iter()
    .map(|t| t.text)
    .collect();
  for expected in [
    "PostgreSQL",
    "Postgre",
    "SQL",
    "parseJSONData",
    "parse",
    "JSON",
    "Data",
    "my_CamelCase",
    "my",
    "CamelCase",
    "Camel",
    "Case",
    "3.14",
    "1,000.50",
    "state-of-the-art",
    "state",
    "art",
  ] {
    assert!(
      search_tok.contains(&expected),
      "missing {expected} in {search_tok:?}"
    );
  }
  let precise_tok = cutter.cut(tech, CutMode::Precise);
  let precise: Vec<&str> = precise_tok.iter().map(|t| t.text).collect();
  for win in [
    "Rust",
    "1.85",
    "UTF-8",
    "GPT-4o",
    "i18n",
    "v1.20.3",
    "3.5",
    "1,000,000",
    "2026",
    "年",
    "foo_bar",
    "по-русски",
    "32-bit",
  ] {
    assert!(precise.contains(&win), "missing {win} in {precise:?}");
  }
  assert!(
    precise_tok
      .iter()
      .any(|t| t.text == "1.85" && t.kind == TokenKind::Number)
  );
  assert!(
    precise_tok
      .iter()
      .any(|t| t.text == "1,000,000" && t.kind == TokenKind::Number)
  );
  assert!(
    precise_tok
      .iter()
      .any(|t| t.text == "UTF-8" && t.kind == TokenKind::Word)
  );
  assert!(
    precise_tok
      .iter()
      .any(|t| t.text == "v1.20.3" && t.kind == TokenKind::Word)
  );

  let full_li: Vec<&str> = cutter
    .cut("UTF-8 v1.20.3 foo_bar", CutMode::Full)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(full_li.contains(&"UTF"));
  assert!(full_li.contains(&"8"));
  assert!(full_li.contains(&"foo"));
  assert!(full_li.contains(&"bar"));

  let wide: Vec<&str> = cutter
    .cut("ＡＩ技術 ﾊﾟｿｺﾝ cafe\u{0301} αβγ שלום नमस्ते", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(wide.contains(&"ＡＩ"));
  assert!(wide.contains(&"ﾊﾟｿｺﾝ"));
  assert!(wide.contains(&"cafe\u{0301}"));
  assert!(wide.contains(&"αβγ"));
  assert!(wide.contains(&"שלום"));
  assert!(wide.contains(&"नमस्ते"));

  let seven = "中文123、日本語テスト、한국어、Rust-2026、มาทำงาน、по-русски、مرحبا 3.14!";
  for &mode in CutMode::ALL {
    assert_offset_invariant(seven, mode, false);
    assert_offset_invariant(seven, mode, true);
  }
  let seven_word_li: Vec<&str> = cutter
    .cut(seven, CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  for expected in ["한국어", "Rust-2026", "по-русски", "مرحبا", "3.14"] {
    assert!(
      seven_word_li.contains(&expected),
      "missing {expected} in {seven_word_li:?}"
    );
  }

  for s in ["\u{0301}abc", "\u{0301}", "   \u{0301}abc", "مَرْحَبًا"] {
    for &mode in CutMode::ALL {
      assert_offset_invariant(s, mode, false);
      assert_offset_invariant(s, mode, true);
    }
  }
  let lead_mark_li: Vec<&str> = cutter
    .cut("\u{0301}abc", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(lead_mark_li, vec!["abc"]);
  let ar_diacritic_li: Vec<&str> = cutter
    .cut("مَرْحَبًا", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(ar_diacritic_li, vec!["مَرْحَبًا"]);
  let cross_en_ru: Vec<&str> = cutter
    .cut("Hello世界 2026年 English-Русский", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  for expected in ["Hello", "2026", "English", "Русский"] {
    assert!(
      cross_en_ru.contains(&expected),
      "missing {expected} in {cross_en_ru:?}"
    );
  }

  let owned_ud = OwnedUserDict::from_word_li(["Rust语言", "GPT-4o模型", "C++"])?;
  let ud = UserDict::from_slice(owned_ud.as_slice())?;
  let auto_ud = Cutter::builder().with_user_dict(ud).build();
  let auto_p: Vec<&str> = auto_ud
    .cut("使用Rust语言和GPT-4o模型写C++程序", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(auto_p.contains(&"Rust语言"), "{auto_p:?}");
  assert!(auto_p.contains(&"GPT-4o模型"), "{auto_p:?}");
  assert!(auto_p.contains(&"C++"), "{auto_p:?}");

  for &mode in CutMode::ALL {
    let sep_tok_li = auto_ud.cut(
      "用C++、Rust语言!",
      CutOption {
        mode,
        keep_separator: true,
      },
    );
    for tok in &sep_tok_li {
      assert_eq!(&"用C++、Rust语言!"[tok.start..tok.end], tok.text);
    }
    let sep_text_li: Vec<&str> = sep_tok_li.iter().map(|t| t.text).collect();
    assert!(sep_text_li.contains(&"C++"), "{sep_text_li:?}");
    assert!(sep_text_li.contains(&"、"), "{sep_text_li:?}");
    assert!(sep_text_li.contains(&"!"), "{sep_text_li:?}");
    assert!(!sep_text_li.contains(&"++"), "{sep_text_li:?}");
  }

  #[cfg(all(
    any(feature = "zh", feature = "zh-sm"),
    any(feature = "ja", feature = "ja-sm")
  ))]
  {
    // Mixed UserDict overlay preserves per-sentence CJK hint without bleeding across sentence boundaries.
    let cross_ud_sent: Vec<&str> = auto_ud
      .cut("南京市长江大桥。東京都C++は日本語です", CutMode::Precise)
      .into_iter()
      .map(|t| t.text)
      .collect();
    assert!(cross_ud_sent.contains(&"南京市"), "{cross_ud_sent:?}");
    assert!(cross_ud_sent.contains(&"长江大桥"), "{cross_ud_sent:?}");
    assert!(cross_ud_sent.contains(&"東京"), "{cross_ud_sent:?}");
    assert!(cross_ud_sent.contains(&"C++"), "{cross_ud_sent:?}");
  }

  let auto_s: Vec<&str> = auto_ud
    .cut("使用Rust语言", CutMode::Search)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(auto_s.contains(&"Rust"), "{auto_s:?}");
  #[cfg(any(feature = "zh", feature = "zh-sm"))]
  assert!(auto_s.contains(&"语言"), "{auto_s:?}");
  assert!(auto_s.contains(&"Rust语言"), "{auto_s:?}");

  OK
}

struct LaoCut;

impl LangCut for LaoCut {
  fn matches(&self, ch: char) -> bool {
    matches!(ch as u32, 0x0E80..=0x0EFF)
  }

  fn cut_run<'a, F: FnMut(Token<'a>)>(&self, run: &'a str, mode: CutMode, mut emit: F) {
    if mode == CutMode::Full {
      for (pos, ch) in run.char_indices() {
        emit(Token::word(run, pos, pos + ch.len_utf8()));
      }
      return;
    }
    // Split every two Lao characters cleanly for test verification.
    let mut start = 0usize;
    let mut count = 0usize;
    for (pos, ch) in run.char_indices() {
      count += 1;
      if count == 2 {
        let end = pos + ch.len_utf8();
        emit(Token::word(run, start, end));
        start = end;
        count = 0;
      }
    }
    if start < run.len() {
      emit(Token::word(run, start, run.len()));
    }
  }
}

#[test]
fn pluggable_custom_lang_and_pack() -> Void {
  let mixed = "Hello ສະບາຍດີ 世界!";
  let ext = Cutter::builder().with_lang(LaoCut).build();
  let tok_li = ext.cut(mixed, CutOption::precise().with_separator());
  for tok in &tok_li {
    assert_eq!(&mixed[tok.start..tok.end], tok.text);
  }
  let text_li: Vec<&str> = tok_li.iter().map(|t| t.text).collect();
  assert!(text_li.contains(&"Hello"));
  assert!(text_li.contains(&"ສະ"));
  assert!(text_li.contains(&"ບາ"));
  assert!(text_li.contains(&"ຍດ"));
  assert!(text_li.contains(&"ີ"));
  assert!(text_li.contains(&"!"));

  // Slice/Vec LangPack and PlcLang helper integration.
  let pack = vec![PlcLang::new(Model::empty(Lang::En), None, |ch| {
    matches!(ch as u32, 0x1000..=0x109F)
  })];
  let my_cutter = Cutter::builder().with_lang_pack(pack).build();
  let mm = "Rust မြန်မာ 2026";
  let mm_tok = my_cutter.cut(mm, CutMode::Precise);
  for tok in &mm_tok {
    assert_eq!(&mm[tok.start..tok.end], tok.text);
  }
  assert!(mm_tok.iter().any(|t| t.text == "Rust"));
  assert!(mm_tok.iter().any(|t| t.text == "2026"));

  OK
}

#[test]
fn invalid_model_and_mdict_rejected_safely() -> Void {
  assert!(matches!(
    Model::from_slice(&[0u8; 10]),
    Err(Error::InvalidModel { .. })
  ));
  let mut bad = [0u8; 64];
  bad[0..4].copy_from_slice(b"NOPE");
  assert!(matches!(
    Model::from_slice(&bad),
    Err(Error::InvalidModel { .. })
  ));
  let owned_err = OwnedModel::from_vec(vec![1, 2, 3, 4]);
  assert!(matches!(owned_err, Err(Error::InvalidModel { .. })));

  // .mdict validation & empty roundtrip.
  let empty_dict = OwnedUserDict::from_text("")?;
  assert!(empty_dict.is_empty());
  assert_eq!(empty_dict.as_slice().len(), 32);
  let empty_view = UserDict::from_slice(empty_dict.as_slice())?;
  assert!(empty_view.is_empty());

  let mut corrupt_dict = empty_dict.into_vec();
  corrupt_dict[8] = 1; // tamper word_count without updating checksum
  assert!(matches!(
    UserDict::from_slice(&corrupt_dict),
    Err(Error::InvalidModel { .. })
  ));
  assert!(matches!(
    UserDict::from_slice(&[0u8; 8]),
    Err(Error::InvalidModel { .. })
  ));
  assert!(matches!(
    OwnedUserDict::from_vec(vec![0u8; 32]),
    Err(Error::InvalidModel { .. })
  ));
  OK
}

#[test]
fn mdict_hard_overlay_without_embed() -> Void {
  let owned = OwnedUserDict::from_text("# comment\n量子计算机\t100\nRust语言\n")?;
  let mdict_byte = owned.into_vec();
  let ud = UserDict::from_slice(&mdict_byte)?;
  assert_eq!(ud.word_count(), 2);

  let empty_zh = Model::empty(Lang::Zh);
  let cutter = Cutter::builder()
    .with_model(empty_zh)
    .with_user_dict(ud)
    .build();

  let word_li: Vec<&str> = cutter
    .cut("买量子计算机用Rust语言", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(word_li.contains(&"量子计算机"));
  assert!(word_li.contains(&"Rust语言"));
  OK
}

#[cfg(any(feature = "zh", feature = "zh-sm"))]
#[test]
fn zh_acceptance_and_budget() -> Void {
  let cutter = default_cutter();
  let precise: Vec<&str> = cutter
    .cut("南京市长江大桥", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(precise, vec!["南京市", "长江大桥"]);

  let full: Vec<&str> = cutter
    .cut("南京市长江大桥", CutMode::Full)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(full.contains(&"南京"));
  assert!(full.contains(&"南京市"));
  assert!(full.contains(&"市长"));
  assert!(full.contains(&"长江"));
  assert!(full.contains(&"长江大桥"));
  assert!(full.contains(&"大桥"));

  let search: Vec<&str> = cutter
    .cut("南京市长江大桥", CutMode::Search)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(search, vec!["南京", "南京市", "长江", "大桥", "长江大桥"]);

  // Traditional Chinese acceptance & Taiwan/HK vocabulary checks.
  let zht_tech: Vec<&str> = cutter
    .cut("繁體中文搜尋引擎與人工智慧資料庫系統", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  for expected in ["繁體", "中文", "與", "人工智慧", "資料庫", "系統"] {
    assert!(
      zht_tech.contains(&expected),
      "missing Traditional Chinese term {expected} in {zht_tech:?}"
    );
  }
  assert!(
    zht_tech.contains(&"搜尋引擎") || (zht_tech.contains(&"搜尋") && zht_tech.contains(&"引擎")),
    "missing search engine term in {zht_tech:?}"
  );

  let zht_civic: Vec<&str> = cutter
    .cut("臺北市政府推動高速鐵路與自然語言處理技術", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  for expected in ["推動", "高速鐵路", "自然語言", "處理", "技術"] {
    assert!(
      zht_civic.contains(&expected),
      "missing Traditional Chinese civic term {expected} in {zht_civic:?}"
    );
  }
  assert!(
    zht_civic.contains(&"臺北市政府")
      || zht_civic.contains(&"臺北市")
      || zht_civic.contains(&"臺北"),
    "missing Taipei term in {zht_civic:?}"
  );

  assert_eq!(detect_lang("繁體中文搜尋引擎"), Lang::Zh);

  // Modern Chinese & lexicalized compound checks (verified without manual word hardcoding).
  let moat_li: Vec<&str> = cutter
    .cut("企业的护城河是什么", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(
    moat_li.contains(&"护城河"),
    "unexpected moat cut: {moat_li:?}"
  );

  let moat_zht: Vec<&str> = cutter
    .cut("企業的護城河是什麼", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(
    moat_zht.contains(&"護城河"),
    "unexpected Traditional moat cut: {moat_zht:?}"
  );

  let modern_li: Vec<&str> = cutter
    .cut(
      "新能源汽车供应链、高性价比微服务、去中心化区块链与半导体光刻机",
      CutMode::Precise,
    )
    .into_iter()
    .map(|t| t.text)
    .collect();
  for expected in [
    "新能源汽车",
    "供应链",
    "高性价比",
    "微服务",
    "去中心化",
    "区块链",
    "半导体",
    "光刻机",
  ] {
    assert!(
      modern_li.contains(&expected),
      "missing modern term {expected} in {modern_li:?}"
    );
  }

  #[cfg(feature = "zh")]
  {
    let size = mcut_zh::MODEL.len();
    let model = Model::from_slice(mcut_zh::MODEL)?;
    info!("zh lg model: {}", model.stat());
    assert!(size <= 4_500_000, "zh.mcut exceeds 4.5 MB: {size}");

    let bsky_li: Vec<&str> = cutter
      .cut(
        "这一届网友都说嘉豪很有松弛感，打工人面对草台班子，需要情绪价值也被视频硬控，逛小红书看脆友聊大模型、智能体和豆包还有青鳥行动",
        CutMode::Precise,
      )
      .into_iter()
      .map(|t| t.text)
      .collect();
    for expected in [
      "嘉豪",
      "松弛感",
      "打工人",
      "草台班子",
      "情绪价值",
      "硬控",
      "小红书",
      "脆友",
      "大模型",
      "智能体",
      "豆包",
      "青鳥",
    ] {
      assert!(
        bsky_li.contains(&expected),
        "missing contemporary term {expected} in {bsky_li:?}"
      );
    }
  }
  #[cfg(feature = "zh-sm")]
  {
    let size = mcut_zh_sm::MODEL.len();
    let model = Model::from_slice(mcut_zh_sm::MODEL)?;
    info!("zh sm model: {}", model.stat());
    assert!(size <= 1_600_000, "zh_sm.mcut exceeds 1.6 MB: {size}");
  }

  let zh_mixed: Vec<&str> = cutter
    .cut("Hello, 南京市 2026!", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(zh_mixed, vec!["Hello", "南京市", "2026"]);
  OK
}

#[cfg(any(feature = "ja", feature = "ja-sm"))]
#[test]
fn ja_acceptance_and_budget() -> Void {
  let cutter = default_cutter();
  let precise: Vec<&str> = cutter
    .cut("日本語のテキストです", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(precise, vec!["日本語", "の", "テキスト", "です"]);

  // Unknown Katakana run in Full mode stays intact instead of splitting per char.
  let katakana_full: Vec<&str> = cutter
    .cut("ギョプバペポ", CutMode::Full)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(katakana_full, vec!["ギョプバペポ"]);

  // Known lexicon words following an OOV prefix in Full mode are never skipped.
  let oov_then_known: Vec<&str> = cutter
    .cut("ヴアイウエオテスト", CutMode::Full)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(
    oov_then_known.contains(&"テスト"),
    "skipped known word after OOV prefix: {oov_then_known:?}"
  );

  let auto_li: Vec<&str> = cutter
    .cut("Qdrantのコードで単体テスト", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert_eq!(
    auto_li,
    vec!["Qdrant", "の", "コード", "で", "単体", "テスト"]
  );

  // Pure Japanese sentence with common Kanji shared with Traditional Chinese must not trigger zh routing.
  let ja_kanji_sent = "東京都渋谷区の図書館で自然言語処理を研究する";
  assert_eq!(detect_lang(ja_kanji_sent), Lang::Ja);
  let ja_kanji_tok: Vec<&str> = cutter
    .cut(ja_kanji_sent, CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(ja_kanji_tok.contains(&"東京"), "{ja_kanji_tok:?}");
  assert!(ja_kanji_tok.contains(&"渋谷"), "{ja_kanji_tok:?}");
  assert!(ja_kanji_tok.contains(&"図書"), "{ja_kanji_tok:?}");
  assert!(ja_kanji_tok.contains(&"する"), "{ja_kanji_tok:?}");

  #[cfg(feature = "ja")]
  {
    let size = mcut_ja::MODEL.len();
    let model = Model::from_slice(mcut_ja::MODEL)?;
    info!("ja lg model: {}", model.stat());
    assert!(size <= 3_670_016, "ja.mcut exceeds 3.5 MiB: {size}");
  }
  #[cfg(feature = "ja-sm")]
  {
    let size = mcut_ja_sm::MODEL.len();
    let model = Model::from_slice(mcut_ja_sm::MODEL)?;
    info!("ja sm model: {}", model.stat());
    assert!(size <= 1_153_434, "ja_sm.mcut exceeds 1.1 MiB: {size}");
  }

  let ja_kanji: Vec<&str> = cutter
    .cut("東京、大阪、京都の旅行", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(ja_kanji.contains(&"東京"), "{ja_kanji:?}");
  assert!(ja_kanji.contains(&"大阪"), "{ja_kanji:?}");

  let multi_sent: Vec<&str> = cutter
    .cut(
      "今天去南京市长江大桥。明日は東京でテストします。",
      CutMode::Precise,
    )
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(multi_sent.contains(&"南京市"), "{multi_sent:?}");
  assert!(multi_sent.contains(&"长江大桥"), "{multi_sent:?}");
  assert!(multi_sent.contains(&"東京"), "{multi_sent:?}");
  assert!(multi_sent.contains(&"テスト"), "{multi_sent:?}");

  let zht_ja_en: Vec<&str> = cutter
    .cut(
      "繁體中文與日本語テスト及Rust 1.85混合搜尋引擎",
      CutMode::Precise,
    )
    .into_iter()
    .map(|t| t.text)
    .collect();
  for expected in ["繁體", "中文", "テスト", "Rust", "1.85", "混合"] {
    assert!(
      zht_ja_en.contains(&expected),
      "missing {expected} in {zht_ja_en:?}"
    );
  }
  assert!(
    zht_ja_en.contains(&"日本語") || zht_ja_en.contains(&"日本"),
    "missing Japanese term in {zht_ja_en:?}"
  );
  assert!(
    zht_ja_en.contains(&"搜尋引擎") || (zht_ja_en.contains(&"搜尋") && zht_ja_en.contains(&"引擎")),
    "missing search engine term in {zht_ja_en:?}"
  );

  let zh_ja_inline: Vec<&str> = cutter
    .cut("我喜欢看アニメ和漫画", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  assert!(zh_ja_inline.contains(&"喜欢"), "{zh_ja_inline:?}");
  assert!(zh_ja_inline.contains(&"アニメ"), "{zh_ja_inline:?}");
  OK
}

#[cfg(any(feature = "th", feature = "th-sm"))]
#[test]
fn th_acceptance_tcc_and_budget() -> Void {
  let cutter = default_cutter();
  let precise: Vec<&str> = cutter
    .cut("มาทำงานกันเถอะ", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  #[cfg(feature = "th")]
  assert_eq!(precise, vec!["มา", "ทำงาน", "กัน", "เถอะ"]);
  #[cfg(all(not(feature = "th"), feature = "th-sm"))]
  assert!(
    precise == ["มา", "ทำงาน", "กัน", "เถอะ"] || precise == ["มา", "ทำ", "งาน", "กัน", "เถอะ"],
    "unexpected th-sm segmentation: {precise:?}"
  );

  // Thai Character Cluster (TCC) prevents splitting inside combining marks/tone marks.
  let empty_th = Model::empty(Lang::Th);
  let tcc_cutter = Cutter::builder().with_model(empty_th).build();
  let tcc_li: Vec<&str> = tcc_cutter
    .cut("วันนี้ทดสอบที่นั่น", CutMode::Precise)
    .into_iter()
    .map(|t| t.text)
    .collect();
  for tok in &tcc_li {
    let first = tok.chars().next().expect("non-empty token");
    assert!(!matches!(
      first as u32,
      0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E
    ));
  }

  #[cfg(feature = "th")]
  {
    let size = mcut_th::MODEL.len();
    let model = Model::from_slice(mcut_th::MODEL)?;
    info!("th lg model: {}", model.stat());
    assert!(size <= 2_500_000, "th.mcut exceeds 2.5 MB: {size}");
  }
  #[cfg(feature = "th-sm")]
  {
    let size = mcut_th_sm::MODEL.len();
    let model = Model::from_slice(mcut_th_sm::MODEL)?;
    info!("th sm model: {}", model.stat());
    assert!(size <= 1_600_000, "th_sm.mcut exceeds 1.6 MB: {size}");
  }
  OK
}

#[cfg(feature = "build")]
#[test]
fn build_hybrid_fst_compactness_and_ring_equivalence() -> Void {
  use mcut::build_api::{
    CharType, DICT_WEIGHT_LEN, MAX_WORD_CHAR, ModelDraft, NgramKey, TYPE_LUT_COUNT, char_type,
    dict_bucket, dict_slot, encode_model, pack_type4,
  };

  // Verify Hybrid FST fast nodes (>= 8 edges) + BMP Root-Jump table + non-BMP fallback.
  let mut fst_word_li = Vec::new();
  for b in 0x30u8..=0x7Au8 {
    if b.is_ascii_alphanumeric() {
      let mut w = String::from("a");
      w.push(b as char);
      fst_word_li.push(w);
    }
  }
  for cp in 0x4E00u32..0x4E50u32 {
    if let Some(ch) = char::from_u32(cp) {
      let mut w = String::from("中");
      w.push(ch);
      fst_word_li.push(w);
    }
  }
  fst_word_li.push("🚀飛".to_owned());
  let fst_byte = build_fst_iter(fst_word_li.iter().map(String::as_bytes))?;
  let fst = WordFst::from_slice(&fst_byte)?;
  for w in &fst_word_li {
    assert!(fst.contains(w), "missing in hybrid fst: {w}");
  }
  assert!(!fst.contains("不存在"));
  assert!(!fst.contains("a!"));
  assert!(!fst.contains("🚀"));
  let mut prefix_li = Vec::new();
  fst.for_each_prefix("aB00", 0, |end, _| prefix_li.push(&"aB00"[..end]));
  assert_eq!(prefix_li, vec!["aB"]);
  let mut non_bmp_prefix = Vec::new();
  fst.for_each_prefix("🚀飛彈", 0, |end, _| {
    non_bmp_prefix.push(&"🚀飛彈"[..end])
  });
  assert_eq!(non_bmp_prefix, vec!["🚀飛"]);

  // Build a 50k-word (2-tier) + 30k-ngram synthetic model and verify compactness & roundtrip.
  let mut word_li = Vec::with_capacity(50_000);
  for i in 0..50_000u32 {
    let c0 = char::from_u32(0x4E00 + (i % 500)).expect("han");
    let c1 = char::from_u32(0x4E00 + ((i / 500) % 100)).expect("han");
    let c2 = char::from_u32(0x4E00 + ((i * 7) % 100)).expect("han");
    let mut s = String::with_capacity(9);
    s.push(c0);
    s.push(c1);
    s.push(c2);
    let tier = if i % 3 == 0 { 2 } else { 1 };
    word_li.push((s, tier));
  }

  let mut ngram_li = Vec::with_capacity(30_000);
  for i in 0..25_000u32 {
    let c0 = char::from_u32(0x4E00 + (i % 400)).expect("han");
    let c1 = char::from_u32(0x4E00 + ((i / 400) % 120)).expect("han");
    let w = [((i % 100) as i8) + 1, -(((i % 80) as i8) + 1), 5];
    ngram_li.push((NgramKey::Bi(c0, c1), w));
  }
  for i in 0..5_000u32 {
    let c0 = char::from_u32(0x4E00 + (i % 200)).expect("han");
    let c1 = char::from_u32(0x4E00 + ((i / 200) % 50)).expect("han");
    let c2 = char::from_u32(0x4E00 + ((i * 3) % 50)).expect("han");
    let w = [((i % 60) as i8) + 2, -(((i % 50) as i8) + 1), 0];
    ngram_li.push((NgramKey::Tri(c0, c1, c2), w));
  }

  let mut type_lut = [0i16; TYPE_LUT_COUNT];
  type_lut[pack_type4(CharType::Han, CharType::Han, CharType::Han, CharType::Han)] = -12;
  type_lut[pack_type4(CharType::Other, CharType::Han, CharType::Han, CharType::Han)] = -7;
  type_lut[pack_type4(CharType::Han, CharType::Han, CharType::Han, CharType::Other)] = -5;
  type_lut[pack_type4(
    CharType::Other,
    CharType::Han,
    CharType::Han,
    CharType::Other,
  )] = -3;

  let draft = ModelDraft {
    lang: Lang::Zh,
    use_tcc: false,
    max_word_char: MAX_WORD_CHAR as u8,
    bias: -10,
    search_threshold: -25,
    scale_x100: 1000,
    dict_weight: [
      8, 8, -10, 10, 10, -12, 12, 12, -14, 14, 14, -16, 16, 16, -18, 12, 12, -18, 15, 15, -24, 18,
      18, -30, 20, 20, -28, 22, 22, -32,
    ],
    type_lut,
    uni_li: vec![('\u{4E00}', [4, 12, -8, 2]), ('🚀', [2, 6, -4, 1])],
    ngram_li: ngram_li.clone(),
    word_li: word_li.clone(),
  };

  let blob = encode_model(&draft)?;
  let model = Model::from_slice(&blob)?;
  info!("50k-word + 30k-ngram synthetic model: {}", model.stat());
  assert!(
    blob.len() < 2_200_000,
    "50k+30k fused model exceeded 2.2 MB: {} bytes",
    blob.len()
  );

  // Verify both general PLC streaming and Cutter pure-Han fast path match naive scorer bit-for-bit.
  let seg = PlcSegmenter::new(model, None);
  let cutter = Cutter::builder().with_model(model).build();
  for len in [
    0usize, 1, 2, 3, 31, 32, 62, 63, 64, 65, 66, 103, 104, 105, 106, 126, 127, 128, 129, 130, 300,
  ] {
    let mut text = String::new();
    for k in 0..len {
      text.push(char::from_u32(0x4E00 + ((k as u32 * 13) % 450)).expect("han"));
    }
    let naive = naive_precise_cut(&text, &draft, &ngram_li, &word_li);
    let mut streamed = Vec::new();
    seg.cut_each(&text, CutMode::Precise, |t| {
      streamed.push(t.text.to_owned())
    });
    assert_eq!(streamed, naive, "block-simd mismatch at len={len}");

    let mut han_fast = Vec::new();
    cutter.cut_each(&text, CutMode::Precise, |t| {
      han_fast.push(t.text.to_owned())
    });
    assert_eq!(han_fast, naive, "han-fast mismatch at len={len}");

    let mut seg_search = Vec::new();
    seg.cut_each(&text, CutMode::Search, |t| {
      seg_search.push(t.text.to_owned())
    });
    let mut han_search = Vec::new();
    cutter.cut_each(&text, CutMode::Search, |t| {
      han_search.push(t.text.to_owned())
    });
    assert_eq!(
      han_search, seg_search,
      "han-search vs plc-search mismatch at len={len}"
    );
    let naive_search = naive_search_cut(&text, &draft, &ngram_li, &word_li);
    assert_eq!(
      han_search, naive_search,
      "han-search vs naive mismatch at len={len}"
    );
  }

  // Verify OOV weak-boundary fallback in Search mode (both PlcSegmenter and pure-Han Cutter).
  let oov_draft = ModelDraft {
    lang: Lang::Zh,
    use_tcc: false,
    max_word_char: MAX_WORD_CHAR as u8,
    bias: -40,
    search_threshold: -20,
    scale_x100: 1000,
    dict_weight: [0; DICT_WEIGHT_LEN],
    type_lut: [0; TYPE_LUT_COUNT],
    uni_li: vec![],
    ngram_li: vec![(NgramKey::Tri('量', '子', '计'), [25, 0, 0])],
    word_li: vec![],
  };
  let _ = dict_bucket(2);
  let _ = dict_slot(2, 3);
  let _ = char_type('量');
  let oov_blob = encode_model(&oov_draft)?;
  let oov_model = Model::from_slice(&oov_blob)?;
  let oov_seg = PlcSegmenter::new(oov_model, None);
  let mut search_out = Vec::new();
  oov_seg.cut_each("量子计X", CutMode::Search, |t| {
    search_out.push(t.text.to_owned())
  });
  assert_eq!(search_out, vec!["量子", "计X", "量子计X"]);

  let oov_cutter = Cutter::builder().with_model(oov_model).build();
  let mut han_oov_short = Vec::new();
  oov_cutter.cut_each("量子计算", CutMode::Search, |t| {
    han_oov_short.push(t.text.to_owned())
  });
  assert_eq!(han_oov_short, vec!["量子", "计算", "量子计算"]);
  let mut long_han = "中".repeat(70);
  long_han.push_str("量子计算");
  let mut long_seg = Vec::new();
  oov_seg.cut_each(&long_han, CutMode::Search, |t| {
    long_seg.push(t.text.to_owned())
  });
  let mut long_cutter = Vec::new();
  oov_cutter.cut_each(&long_han, CutMode::Search, |t| {
    long_cutter.push(t.text.to_owned())
  });
  assert_eq!(long_cutter, long_seg);

  OK
}

#[cfg(feature = "build")]
struct NaiveScore<'a> {
  char_li: Vec<(usize, char)>,
  score: Vec<i16>,
  word_map: ihash::HashMap<&'a str, u8>,
}

#[cfg(feature = "build")]
fn naive_score<'a>(
  text: &str,
  draft: &ModelDraft,
  ngram_li: &[(NgramKey, [i8; 3])],
  word_li: &'a [(String, u8)],
) -> NaiveScore<'a> {
  use ihash::{HashMap, HashMapExt};
  use mcut::build_api::{CharType, NgramKey, char_type, dict_slot, pack_type4};

  let char_li: Vec<(usize, char)> = text.char_indices().collect();
  let n = char_li.len();
  let mut score = vec![draft.bias; n + 1];

  let mut bi_map: HashMap<NgramKey, [i8; 3]> = HashMap::new();
  for (k, w) in ngram_li {
    bi_map.insert(*k, *w);
  }
  let mut word_map: HashMap<&'a str, u8> = HashMap::new();
  for (w, tier) in word_li {
    let t = (*tier).clamp(1, 2);
    word_map
      .entry(w.as_str())
      .and_modify(|v| *v = (*v).max(t))
      .or_insert(t);
  }

  for (p, &(_, ch)) in char_li.iter().enumerate() {
    for &(uc, w) in &draft.uni_li {
      if uc == ch {
        if p + 2 <= n {
          score[p + 2] = score[p + 2].saturating_add(i16::from(w[0]));
        }
        if p < n {
          score[p + 1] = score[p + 1].saturating_add(i16::from(w[1]));
        }
        score[p] = score[p].saturating_add(i16::from(w[2]));
        if p >= 1 {
          score[p - 1] = score[p - 1].saturating_add(i16::from(w[3]));
        }
      }
    }
    if p >= 1 {
      let key = NgramKey::Bi(char_li[p - 1].1, ch);
      if let Some(w) = bi_map.get(&key) {
        if p < n {
          score[p + 1] = score[p + 1].saturating_add(i16::from(w[0]));
        }
        score[p] = score[p].saturating_add(i16::from(w[1]));
        score[p - 1] = score[p - 1].saturating_add(i16::from(w[2]));
      }
    }
    if p >= 2 {
      let key = NgramKey::Tri(char_li[p - 2].1, char_li[p - 1].1, ch);
      if let Some(w) = bi_map.get(&key) {
        score[p] = score[p].saturating_add(i16::from(w[0]));
        score[p - 1] = score[p - 1].saturating_add(i16::from(w[1]));
      }
    }
    for len in 2..=draft.max_word_char as usize {
      if p + len > n {
        break;
      }
      let s_b = char_li[p].0;
      let e_b = if p + len < n {
        char_li[p + len].0
      } else {
        text.len()
      };
      if let Some(&tier) = word_map.get(&text[s_b..e_b]) {
        let base = dict_slot(tier, len) * 3;
        if p > 0 {
          score[p] = score[p].saturating_add(i16::from(draft.dict_weight[base]));
        }
        score[p + len] = score[p + len].saturating_add(i16::from(draft.dict_weight[base + 1]));
        for item in score.iter_mut().take(p + len).skip(p + 1) {
          *item = item.saturating_add(i16::from(draft.dict_weight[base + 2]));
        }
      }
    }
  }

  for (b, slot) in score.iter_mut().enumerate().take(n).skip(1) {
    let t0 = if b >= 2 {
      char_type(char_li[b - 2].1)
    } else {
      CharType::Other
    };
    let t1 = char_type(char_li[b - 1].1);
    let t2 = char_type(char_li[b].1);
    let t3 = if b + 1 < n {
      char_type(char_li[b + 1].1)
    } else {
      CharType::Other
    };
    *slot = slot.saturating_add(draft.type_lut[pack_type4(t0, t1, t2, t3)]);
  }

  NaiveScore {
    char_li,
    score,
    word_map,
  }
}

#[cfg(feature = "build")]
fn naive_precise_cut(
  text: &str,
  draft: &ModelDraft,
  ngram_li: &[(NgramKey, [i8; 3])],
  word_li: &[(String, u8)],
) -> Vec<String> {
  if text.is_empty() {
    return Vec::new();
  }
  let NaiveScore { char_li, score, .. } = naive_score(text, draft, ngram_li, word_li);
  let n = char_li.len();
  let mut out = Vec::new();
  let mut start = 0usize;
  for (b, &s) in score.iter().enumerate().take(n).skip(1) {
    if s > 0 {
      out.push(text[start..char_li[b].0].to_owned());
      start = char_li[b].0;
    }
  }
  out.push(text[start..].to_owned());
  out
}

#[cfg(feature = "build")]
fn naive_search_cut(
  text: &str,
  draft: &ModelDraft,
  ngram_li: &[(NgramKey, [i8; 3])],
  word_li: &[(String, u8)],
) -> Vec<String> {
  if text.is_empty() {
    return Vec::new();
  }
  let NaiveScore {
    char_li,
    score,
    word_map,
  } = naive_score(text, draft, ngram_li, word_li);
  let n = char_li.len();
  let mut out = Vec::new();
  let mut start_c = 0usize;
  let emit_tok = |s_c: usize, e_c: usize, out: &mut Vec<String>| {
    let char_len = e_c - s_c;
    let s_b = char_li[s_c].0;
    let e_b = if e_c < n { char_li[e_c].0 } else { text.len() };
    if char_len <= 2 {
      out.push(text[s_b..e_b].to_owned());
      return;
    }
    let mut sub_cnt = 0usize;
    for width in 2..=3usize.min(char_len - 1) {
      for pos in 0..=(char_len - width) {
        let ss = char_li[s_c + pos].0;
        let se = if s_c + pos + width < n {
          char_li[s_c + pos + width].0
        } else {
          text.len()
        };
        if word_map.contains_key(&text[ss..se]) {
          out.push(text[ss..se].to_owned());
          sub_cnt += 1;
        }
      }
    }
    if sub_cnt == 0 && char_len <= 24 {
      let mut sub_s = s_b;
      for (slot, &sc) in score.iter().enumerate().take(e_c).skip(s_c + 1) {
        if sc > draft.search_threshold {
          let sb = char_li[slot].0;
          out.push(text[sub_s..sb].to_owned());
          sub_s = sb;
        }
      }
      if sub_s > s_b {
        out.push(text[sub_s..e_b].to_owned());
      }
    }
    out.push(text[s_b..e_b].to_owned());
  };

  for (b, &s) in score.iter().enumerate().take(n).skip(1) {
    if s > 0 {
      emit_tok(start_c, b, &mut out);
      start_c = b;
    }
  }
  emit_tok(start_c, n, &mut out);
  out
}
