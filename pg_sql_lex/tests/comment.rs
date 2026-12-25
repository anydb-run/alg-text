//! Comment stripping shared across wire front ends and SQL executors.

use std::borrow::Cow;

use pg_sql_lex::strip_sql_comments;

#[test]
fn without_comments_borrows_the_input() {
  let sql = "SELECT 1";
  assert!(matches!(strip_sql_comments(sql), Cow::Borrowed(_)));
}

#[test]
fn line_and_nested_block_comments_are_removed() {
  assert_eq!(strip_sql_comments("a -- x\nb").as_ref(), "a \nb");
  assert_eq!(
    strip_sql_comments("a /* x /* y */ z */ b").as_ref(),
    "a   b"
  );
}

#[test]
fn quoted_and_dollar_bodies_are_preserved() {
  assert_eq!(strip_sql_comments("a '-- x' b").as_ref(), "a '-- x' b");
  assert_eq!(
    strip_sql_comments(r#"a "/* x */" b"#).as_ref(),
    r#"a "/* x */" b"#
  );
  assert_eq!(
    strip_sql_comments("$tag$ -- x /* y */ $tag$").as_ref(),
    "$tag$ -- x /* y */ $tag$"
  );
  assert_eq!(
    strip_sql_comments(r#"E'a\' -- kept' -- cut"#).as_ref(),
    r#"E'a\' -- kept' "#
  );
}

#[test]
fn non_ascii_comment_text_is_skipped_safely() {
  assert_eq!(strip_sql_comments("a -- 注释\nb").as_ref(), "a \nb");
  assert_eq!(strip_sql_comments("a /* 注释 */ b").as_ref(), "a   b");
}
