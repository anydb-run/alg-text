//! Strict bounded JSON parser rejecting duplicate keys and control characters.

use core::str::from_utf8;

use ihash::{HashSet, HashSetExt};

use crate::error::PolicyErr;

/// Resource limits enforced while parsing a policy JSON document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyLimits {
  /// Maximum allowed policy document length in bytes.
  pub max_bytes: usize,
  /// Maximum allowed JSON object or array nesting depth.
  pub max_depth: usize,
}

impl Default for PolicyLimits {
  fn default() -> Self {
    Self {
      max_bytes: 20 * 1024,
      max_depth: 32,
    }
  }
}

/// Parsed JSON value tree produced by the strict bounded JSON parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonVal {
  /// JSON `null` literal.
  Null,
  /// JSON boolean literal.
  Bool(bool),
  /// Unparsed JSON number lexeme.
  Num(String),
  /// Decoded UTF-8 JSON string value.
  Str(String),
  /// Ordered JSON array elements.
  Arr(Vec<JsonVal>),
  /// Ordered JSON object key-value pairs with duplicate keys rejected.
  Obj(Vec<(String, JsonVal)>),
}

struct JsonParser<'a> {
  raw: &'a str,
  bytes: &'a [u8],
  pos: usize,
  max_depth: usize,
}

impl<'a> JsonParser<'a> {
  fn new(raw: &'a str, max_depth: usize) -> Self {
    Self {
      raw,
      bytes: raw.as_bytes(),
      pos: 0,
      max_depth,
    }
  }

  fn skip_ws(&mut self) {
    while let Some(&b) = self.bytes.get(self.pos) {
      if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
        self.pos += 1;
      } else {
        break;
      }
    }
  }

  fn expect_byte(&mut self, expected: u8) -> Result<(), PolicyErr> {
    self.skip_ws();
    match self.bytes.get(self.pos).copied() {
      Some(b) if b == expected => {
        self.pos += 1;
        Ok(())
      }
      _ => Err(PolicyErr::JsonSyntax("unexpected token")),
    }
  }

  fn read_u16_hex(&mut self) -> Result<u16, PolicyErr> {
    let end = self
      .pos
      .checked_add(4)
      .ok_or(PolicyErr::JsonSyntax("invalid \\u escape"))?;
    let hex = self
      .bytes
      .get(self.pos..end)
      .and_then(|s| from_utf8(s).ok())
      .ok_or(PolicyErr::JsonSyntax("truncated \\u escape"))?;
    let code =
      u16::from_str_radix(hex, 16).map_err(|_| PolicyErr::JsonSyntax("invalid \\u hex escape"))?;
    self.pos = end;
    Ok(code)
  }

  fn parse_unicode_escape(&mut self) -> Result<char, PolicyErr> {
    let code = self.read_u16_hex()?;
    if (0xD800..=0xDBFF).contains(&code) {
      if !self
        .bytes
        .get(self.pos..)
        .is_some_and(|rest| rest.starts_with(b"\\u"))
      {
        return Err(PolicyErr::JsonSyntax("unpaired high UTF-16 surrogate"));
      }
      self.pos += 2;
      let low = self.read_u16_hex()?;
      if !(0xDC00..=0xDFFF).contains(&low) {
        return Err(PolicyErr::JsonSyntax("invalid low UTF-16 surrogate"));
      }
      let combined = 0x10000 + ((u32::from(code) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
      return char::from_u32(combined).ok_or(PolicyErr::JsonSyntax("invalid Unicode scalar value"));
    }
    if (0xDC00..=0xDFFF).contains(&code) {
      return Err(PolicyErr::JsonSyntax("unpaired low UTF-16 surrogate"));
    }
    char::from_u32(u32::from(code)).ok_or(PolicyErr::JsonSyntax("invalid Unicode scalar value"))
  }

  fn parse_string(&mut self) -> Result<String, PolicyErr> {
    self.expect_byte(b'"')?;
    let mut out = String::new();
    loop {
      let seg_start = self.pos;
      while let Some(&b) = self.bytes.get(self.pos) {
        if b == b'"' || b == b'\\' || b < 0x20 {
          break;
        }
        self.pos += 1;
      }
      if self.pos > seg_start {
        out.push_str(&self.raw[seg_start..self.pos]);
      }
      let Some(&b) = self.bytes.get(self.pos) else {
        return Err(PolicyErr::JsonSyntax("unterminated JSON string"));
      };
      if b == b'"' {
        self.pos += 1;
        return Ok(out);
      }
      if b < 0x20 {
        return Err(PolicyErr::JsonSyntax(
          "unescaped control character in string",
        ));
      }
      self.pos += 1;
      let esc = self
        .bytes
        .get(self.pos)
        .copied()
        .ok_or(PolicyErr::JsonSyntax("unterminated string escape"))?;
      self.pos += 1;
      match esc {
        b'"' => out.push('"'),
        b'\\' => out.push('\\'),
        b'/' => out.push('/'),
        b'b' => out.push('\u{0008}'),
        b'f' => out.push('\u{000c}'),
        b'n' => out.push('\n'),
        b'r' => out.push('\r'),
        b't' => out.push('\t'),
        b'u' => out.push(self.parse_unicode_escape()?),
        _ => return Err(PolicyErr::JsonSyntax("invalid escape sequence")),
      }
    }
  }

  fn parse_value(&mut self, depth: usize) -> Result<JsonVal, PolicyErr> {
    self.skip_ws();
    let b = self
      .bytes
      .get(self.pos)
      .copied()
      .ok_or(PolicyErr::JsonSyntax("unexpected end of policy JSON"))?;
    match b {
      b'{' => self.parse_object(depth + 1),
      b'[' => self.parse_array(depth + 1),
      b'"' => Ok(JsonVal::Str(self.parse_string()?)),
      b't' if self.bytes[self.pos..].starts_with(b"true") => {
        self.pos += 4;
        Ok(JsonVal::Bool(true))
      }
      b'f' if self.bytes[self.pos..].starts_with(b"false") => {
        self.pos += 5;
        Ok(JsonVal::Bool(false))
      }
      b'n' if self.bytes[self.pos..].starts_with(b"null") => {
        self.pos += 4;
        Ok(JsonVal::Null)
      }
      b'-' | b'0'..=b'9' => self.parse_number(),
      _ => Err(PolicyErr::JsonSyntax("unexpected token in policy JSON")),
    }
  }

  fn parse_number(&mut self) -> Result<JsonVal, PolicyErr> {
    let start = self.pos;
    if self.bytes.get(self.pos) == Some(&b'-') {
      self.pos += 1;
    }
    match self.bytes.get(self.pos).copied() {
      Some(b'0') => self.pos += 1,
      Some(b'1'..=b'9') => {
        self.pos += 1;
        while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
          self.pos += 1;
        }
      }
      _ => return Err(PolicyErr::JsonSyntax("invalid JSON number")),
    }
    if self.bytes.get(self.pos) == Some(&b'.') {
      self.pos += 1;
      if !self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
        return Err(PolicyErr::JsonSyntax("invalid fractional JSON number"));
      }
      while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
        self.pos += 1;
      }
    }
    if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
      self.pos += 1;
      if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
        self.pos += 1;
      }
      if !self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
        return Err(PolicyErr::JsonSyntax("invalid exponent JSON number"));
      }
      while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
        self.pos += 1;
      }
    }
    Ok(JsonVal::Num(self.raw[start..self.pos].to_owned()))
  }

  fn parse_array(&mut self, depth: usize) -> Result<JsonVal, PolicyErr> {
    if depth > self.max_depth {
      return Err(PolicyErr::DepthExceeded {
        max_depth: self.max_depth,
      });
    }
    self.expect_byte(b'[')?;
    let mut items = Vec::new();
    self.skip_ws();
    if self.bytes.get(self.pos) == Some(&b']') {
      self.pos += 1;
      return Ok(JsonVal::Arr(items));
    }
    loop {
      items.push(self.parse_value(depth)?);
      self.skip_ws();
      match self.bytes.get(self.pos).copied() {
        Some(b',') => self.pos += 1,
        Some(b']') => {
          self.pos += 1;
          return Ok(JsonVal::Arr(items));
        }
        _ => return Err(PolicyErr::JsonSyntax("expected ',' or ']' in array")),
      }
    }
  }

  fn parse_object(&mut self, depth: usize) -> Result<JsonVal, PolicyErr> {
    if depth > self.max_depth {
      return Err(PolicyErr::DepthExceeded {
        max_depth: self.max_depth,
      });
    }
    self.expect_byte(b'{')?;
    let mut fields = Vec::new();
    let mut seen = HashSet::new();
    self.skip_ws();
    if self.bytes.get(self.pos) == Some(&b'}') {
      self.pos += 1;
      return Ok(JsonVal::Obj(fields));
    }
    loop {
      let key = self.parse_string()?;
      if !seen.insert(key.clone()) {
        return Err(PolicyErr::DuplicateKey(key));
      }
      self.expect_byte(b':')?;
      let val = self.parse_value(depth)?;
      fields.push((key, val));
      self.skip_ws();
      match self.bytes.get(self.pos).copied() {
        Some(b',') => self.pos += 1,
        Some(b'}') => {
          self.pos += 1;
          return Ok(JsonVal::Obj(fields));
        }
        _ => return Err(PolicyErr::JsonSyntax("expected ',' or '}' in object")),
      }
    }
  }
}

/// Parses a JSON string within `limits`, rejecting duplicate keys, control characters, unpaired surrogates, and trailing data.
pub fn parse_json(text: &str, limits: PolicyLimits) -> Result<JsonVal, PolicyErr> {
  if text.len() > limits.max_bytes {
    return Err(PolicyErr::TooLarge {
      len: text.len(),
      max_bytes: limits.max_bytes,
    });
  }
  let mut parser = JsonParser::new(text, limits.max_depth);
  let root = parser.parse_value(0)?;
  parser.skip_ws();
  if parser.pos != parser.bytes.len() {
    return Err(PolicyErr::JsonSyntax("trailing data after policy JSON"));
  }
  Ok(root)
}

pub(crate) use self::parse_json as parse_policy_json;
