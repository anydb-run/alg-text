//! IAM wildcard pattern compilation and evaluation backed by `byte_wild`.

use byte_wild::{Fold, like_match_with};

/// Compiled IAM wildcard pattern supporting `*` (0+ chars) and `?` (1 char).
///
/// Escapes SQL `LIKE` metacharacters (`%`, `_`, `\`) at compile time so
/// runtime matching delegates directly to `byte_wild::like_match_with` with
/// zero heap allocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WildPattern {
  /// Pattern without `*` or `?`; compared directly as a literal string.
  Exact(String),
  /// Pattern translated to `byte_wild` SQL `LIKE` syntax with `\` escape.
  Like(String),
}

impl WildPattern {
  /// Compiles a raw IAM wildcard pattern into an exact or `LIKE`-encoded matcher.
  pub(crate) fn compile(pattern: &str) -> Self {
    if !pattern.bytes().any(|b| matches!(b, b'*' | b'?')) {
      return Self::Exact(pattern.to_owned());
    }
    let mut encoded = String::with_capacity(pattern.len() + 4);
    for ch in pattern.chars() {
      match ch {
        '*' => encoded.push('%'),
        '?' => encoded.push('_'),
        '\\' | '%' | '_' => {
          encoded.push('\\');
          encoded.push(ch);
        }
        _ => encoded.push(ch),
      }
    }
    Self::Like(encoded)
  }

  /// Matches `text` against the compiled pattern under `fold`.
  pub(crate) fn matches(&self, text: &str, fold: Fold) -> bool {
    match self {
      Self::Exact(lit) => match fold {
        Fold::None => lit == text,
        Fold::Ascii => lit.eq_ignore_ascii_case(text),
      },
      Self::Like(like_pat) => matches!(like_match_with(like_pat, text, Some('\\'), fold), Ok(true)),
    }
  }
}
