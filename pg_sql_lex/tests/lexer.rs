//! Lexical edge cases from PostgreSQL `scan.l` and error SQLSTATE mapping.

use pg_sql_lex::{
  Error, ErrorKind, KeywordCategory, Lexer, NumKind, SQLSTATE_INVALID_ESCAPE_SEQUENCE,
  SQLSTATE_STATEMENT_TOO_COMPLEX, SQLSTATE_SYNTAX_ERROR, Span, StrKind, Tag, Token, TokenKind,
  keyword_lookup, lookup, word,
};

fn lex(src: &str) -> Vec<Token<'_>> {
  let mut lexer = Lexer::new(src);
  let mut token_li = Vec::new();
  loop {
    let token = match lexer.next_token() {
      Ok(token) => token,
      Err(err) => panic!("unexpected lexer error on {src:?}: {err}"),
    };
    let end = matches!(token.kind, TokenKind::Eof);
    token_li.push(token);
    if end {
      return token_li;
    }
  }
}

fn lex_err(src: &str) -> Error {
  let mut lexer = Lexer::new(src);
  loop {
    match lexer.next_token() {
      Ok(token) if matches!(token.kind, TokenKind::Eof) => {
        panic!("expected lexer error on {src:?}, reached EOF")
      }
      Ok(_) => {}
      Err(err) => return err,
    }
  }
}

#[test]
fn keywords_and_identifiers_fold_ascii() {
  let token_li = lex("SeLeCt AbC \"AbC\"");
  assert!(matches!(
    &token_li[0].kind,
    TokenKind::Keyword {
      text: "select",
      info
    } if info.category == KeywordCategory::Reserved
  ));
  let TokenKind::Ident { name, quoted } = &token_li[1].kind else {
    panic!("expected folded identifier");
  };
  assert_eq!(name.as_str(), "abc");
  assert!(!quoted);
  let TokenKind::Ident { name, quoted } = &token_li[2].kind else {
    panic!("expected quoted identifier");
  };
  assert_eq!(name.as_str(), "AbC");
  assert!(quoted);
}

#[test]
fn numeric_forms_and_separators() {
  let token_li = lex("0xFF_FF 1_000_000 0o7_7 0b1010 1.5e-3 .5 1..2");
  assert!(matches!(
    &token_li[0].kind,
    TokenKind::Number {
      text: "0xFF_FF",
      kind: NumKind::Hex
    }
  ));
  assert!(matches!(
    &token_li[1].kind,
    TokenKind::Number {
      text: "1_000_000",
      kind: NumKind::Int
    }
  ));
  assert!(matches!(
    &token_li[2].kind,
    TokenKind::Number {
      kind: NumKind::Oct,
      ..
    }
  ));
  assert!(matches!(
    &token_li[3].kind,
    TokenKind::Number {
      kind: NumKind::Bin,
      ..
    }
  ));
  assert!(matches!(
    &token_li[4].kind,
    TokenKind::Number {
      kind: NumKind::Float,
      ..
    }
  ));
  assert!(matches!(
    &token_li[5].kind,
    TokenKind::Number {
      kind: NumKind::Float,
      ..
    }
  ));
  assert!(matches!(
    token_li[6].kind,
    TokenKind::Number { text: "1", .. }
  ));
  assert!(matches!(token_li[7].kind, TokenKind::DotDot));
  assert!(matches!(
    token_li[8].kind,
    TokenKind::Number { text: "2", .. }
  ));
}

#[test]
fn strings_and_escapes() {
  let token_li = lex(r#"'it''s' E'a\nb' $$raw $x$ text$$ $tag$body$tag$ U&'\0041'"#);
  assert!(matches!(
    &token_li[0].kind,
    TokenKind::String {
      value,
      kind: StrKind::Standard
    } if value.as_str() == "it's"
  ));
  assert!(matches!(
    &token_li[1].kind,
    TokenKind::String {
      value,
      kind: StrKind::Escape
    } if value.as_str() == "a\nb"
  ));
  assert!(matches!(
    &token_li[2].kind,
    TokenKind::String { value, .. } if value.as_str() == "raw $x$ text"
  ));
  assert!(matches!(
    &token_li[3].kind,
    TokenKind::String { value, .. } if value.as_str() == "body"
  ));
  assert!(matches!(
    &token_li[4].kind,
    TokenKind::String {
      value,
      kind: StrKind::Unicode
    } if value.as_str() == "A"
  ));
}

#[test]
fn named_parameters_avoid_casts_and_slices() {
  let token_li = lex(":name :: u64 a[lo:hi] :2");
  let tag_li: Vec<Tag> = token_li.iter().map(|token| token.tag()).collect();
  assert_eq!(
    tag_li,
    [
      Tag::NamedParam,
      Tag::Typecast,
      Tag::Ident,
      Tag::Ident,
      Tag::LBracket,
      Tag::Ident,
      Tag::Colon,
      Tag::Ident,
      Tag::RBracket,
      Tag::Colon,
      Tag::Number,
      Tag::Eof,
    ]
  );
  assert!(matches!(&token_li[0].kind, TokenKind::NamedParam(name) if name.as_str() == "name"));
}

#[test]
fn quoted_named_parameters_strip_the_delimiter() {
  let token_li = lex(r#":'name' :"other""#);
  assert!(matches!(&token_li[0].kind, TokenKind::NamedParam(name) if name.as_str() == "name"));
  assert!(matches!(&token_li[1].kind, TokenKind::NamedParam(name) if name.as_str() == "other"));
}

#[test]
fn comments_nest_and_operators_stop_before_them() {
  let token_li = lex("a /* x /* y */ z */ +-- rest\nb +/*c*/d");
  let tag_li: Vec<Tag> = token_li.iter().map(|token| token.tag()).collect();
  assert_eq!(
    tag_li,
    [
      Tag::Ident,
      Tag::Plus,
      Tag::Ident,
      Tag::Plus,
      Tag::Ident,
      Tag::Eof
    ]
  );
}

#[test]
fn unterminated_tokens_report_positions() {
  let error = lex_err("SELECT 'x");
  assert_eq!(error.kind, ErrorKind::Unterminated);
  assert_eq!((error.line, error.column), (1, 8));
  assert_eq!(error.sqlstate(), SQLSTATE_SYNTAX_ERROR);
  assert!(error.message.contains("unterminated quoted string"));

  let error = lex_err("SELECT 1 /*");
  assert_eq!(error.kind, ErrorKind::Unterminated);
  assert_eq!((error.line, error.column), (1, 10));
  assert_eq!(error.sqlstate(), SQLSTATE_SYNTAX_ERROR);
  assert!(error.message.contains("unterminated /* comment"));
}

#[test]
fn unicode_escapes_and_large_parameters() {
  let token_li = lex(r#"E'\uD83D\uDE00' U&'a\\b'"#);
  assert!(matches!(
    &token_li[0].kind,
    TokenKind::String { value, .. } if value.as_str() == "\u{1f600}"
  ));
  assert!(matches!(
    &token_li[1].kind,
    TokenKind::String { value, .. } if value.as_str() == "a\\b"
  ));

  let error = lex_err("$4294967296");
  assert!(error.message.contains("parameter number too large"));
}

#[test]
fn numeric_junk_is_rejected() {
  for (src, message) in [
    ("1abc", "trailing junk after numeric literal"),
    ("0x", "invalid hexadecimal integer"),
    ("$1a", "trailing junk after parameter"),
  ] {
    let error = lex_err(src);
    assert_eq!(error.kind, ErrorKind::BadNumber);
    assert_eq!(error.sqlstate(), SQLSTATE_SYNTAX_ERROR);
    assert!(error.message.contains(message), "{}", error.message);
  }
}

#[test]
fn for_is_a_keyword_inside_substring() {
  let token_li = lex("substring('a' for 3)");
  assert!(token_li.iter().any(|token| matches!(
    &token.kind,
    TokenKind::Keyword { text: "for", info } if info.category == KeywordCategory::Reserved
  )));
}

#[test]
fn rewind_state_and_sqlstate_codes() {
  let src = "a[:hi]";
  let mut lexer = Lexer::new(src);
  let Ok(first) = lexer.next_token() else {
    panic!("expected first token");
  };
  assert_eq!(first.span, Span::new(0, 1));
  let Ok(lbracket) = lexer.next_token() else {
    panic!("expected '['");
  };
  assert_eq!(lbracket.tag(), Tag::LBracket);
  let (named_ok, depth) = lexer.state();
  assert!(named_ok);
  assert_eq!(depth, 1);
  let pos = lexer.position();

  let mut rewound = Lexer::at(src, pos);
  rewound.restore_state(named_ok, depth);
  let Ok(colon) = rewound.next_token() else {
    panic!("expected ':' inside brackets");
  };
  assert_eq!(colon.tag(), Tag::Colon);
  let Ok(hi) = rewound.next_token() else {
    panic!("expected identifier after ':'");
  };
  assert_eq!(hi.tag(), Tag::Ident);

  assert_eq!(
    Error::depth(src, 0).sqlstate(),
    SQLSTATE_STATEMENT_TOO_COMPLEX
  );
  let bad_escape = lex_err(r#"E'\uD800'"#);
  assert_eq!(bad_escape.kind, ErrorKind::BadEscape);
  assert_eq!(bad_escape.sqlstate(), SQLSTATE_INVALID_ESCAPE_SEQUENCE);

  assert_eq!(lookup(word::SELECT), keyword_lookup("select"));
}
