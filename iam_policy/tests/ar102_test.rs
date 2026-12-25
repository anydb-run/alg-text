//! Regression tests for AR102_02 and AR102_03 security and complexity invariants.

use iam_policy::{Decision, EvalContext, PolicyErr, PolicyLimits, compile, evaluate};

struct EmptyCtx;

impl EvalContext for EmptyCtx {
  fn principal_candidates(&self) -> &[&str] {
    &[]
  }

  fn condition_value(&self, _key: &str) -> Option<&str> {
    None
  }
}

#[test]
fn rejects_case_folded_duplicate_condition_keys_while_allowing_cross_op_reuse()
-> Result<(), PolicyErr> {
  // Same key differing only in ASCII case within one operator must fail closed as DuplicateKey.
  let dup_deny = r#"{
    "Statement": [
      {
        "Effect": "Deny",
        "Principal": "*",
        "Action": "s3:*",
        "Resource": "*",
        "Condition": {
          "StringEquals": {
            "aws:PrincipalAccount": "1",
            "AWS:principalaccount": "2"
          }
        }
      }
    ]
  }"#;
  assert_eq!(
    compile(dup_deny, PolicyLimits::default()),
    Err(PolicyErr::DuplicateKey(String::from(
      "aws:principalaccount"
    )))
  );

  // Reusing the same key across distinct operators (e.g. StringLike + StringNotLike) remains valid.
  let cross_op = r#"{
    "Statement": [
      {
        "Sid": "CrossOpConditionReuse",
        "Effect": "Allow",
        "Principal": "*",
        "Action": "s3:ListBucket",
        "Resource": "arn:aws:s3:::b",
        "Condition": {
          "StringLike": { "S3:Prefix": "logs/*" },
          "StringNotLike": { "s3:prefix": "logs/secret/*" }
        }
      }
    ]
  }"#;
  let pol = compile(cross_op, PolicyLimits::default())?;
  assert!(pol.is_public());
  Ok(())
}

#[test]
fn rejects_unknown_statement_fields_empty_rules_and_whitespace_principals() -> Result<(), PolicyErr>
{
  for bad_doc in [
    // Unknown / misspelled statement fields must fail closed instead of stripping restrictions.
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","Resource":"*","Condtion":{"StringEquals":{"k":"1"}}}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","Resource":"*","NotCond":{"StringEquals":{"k":"1"}}}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principals":"*","Principal":"*","Action":"s3:*","Resource":"*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","Resources":"*"}]}"#,
    // Principal object only accepts "AWS", never "*".
    r#"{"Statement":[{"Effect":"Allow","Principal":{"*":"123"},"Action":"s3:*","Resource":"*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":{"*":"*"},"Action":"s3:*","Resource":"*"}]}"#,
    // Leading/trailing whitespace in Principal entries must be rejected instead of trimmed.
    r#"{"Statement":[{"Effect":"Allow","Principal":" * ","Action":"s3:*","Resource":"*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":" 10 ","Action":"s3:*","Resource":"*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":{"AWS":" 10 "},"Action":"s3:*","Resource":"*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":{"AWS":"\t*"},"Action":"s3:*","Resource":"*"}]}"#,
    // Empty Action / NotAction / Resource / NotResource arrays must be rejected.
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":[],"Resource":"*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","NotAction":[],"Resource":"*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","Resource":[]}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","NotResource":[]}]}"#,
    // Empty Condition object or operator body must be rejected.
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","Resource":"*","Condition":{}}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","Resource":"*","Condition":{"StringEquals":{}}}]}"#,
  ] {
    assert!(
      matches!(
        compile(bad_doc, PolicyLimits::default()),
        Err(PolicyErr::InvalidSchema(_))
      ),
      "expected InvalidSchema for {bad_doc:?}"
    );
  }

  // Optional "Sid" metadata remains accepted.
  let with_sid = r#"{"Version":"2012-10-17","Statement":[{"Sid":"AllowRead","Effect":"Allow","Principal":"*","Action":"s3:GetObject","Resource":"arn:aws:s3:::b/*"}]}"#;
  let pol = compile(with_sid, PolicyLimits::default())?;
  assert_eq!(
    evaluate(&pol, "s3:GetObject", "arn:aws:s3:::b/k", false, &EmptyCtx),
    Decision::ExplicitAllow
  );
  Ok(())
}

#[test]
fn collapses_consecutive_stars_bounds_wildcard_count_and_parses_long_strings_linearly()
-> Result<(), PolicyErr> {
  // Consecutive '*' runs collapse to one '*' and still count as a single wildcard segment.
  let many_stars = "*".repeat(100);
  let collapsed_doc = format!(
    r#"{{"Statement":[{{"Effect":"Allow","Principal":"*","Action":"s3:GetObject","Resource":"arn:aws:s3:::b/{many_stars}/a***b"}}]}}"#
  );
  let pol = compile(&collapsed_doc, PolicyLimits::default())?;
  assert_eq!(
    evaluate(
      &pol,
      "s3:GetObject",
      "arn:aws:s3:::b/dir/sub/axxxb",
      false,
      &EmptyCtx
    ),
    Decision::ExplicitAllow
  );
  assert_eq!(
    evaluate(
      &pol,
      "s3:GetObject",
      "arn:aws:s3:::b/dir/sub/axxxc",
      false,
      &EmptyCtx
    ),
    Decision::Default
  );

  // Over 32 distinct '*' segments must be rejected at compile time to bound backtracking.
  let too_many_segments = "*a".repeat(33);
  let bad_wild = format!(
    r#"{{"Statement":[{{"Effect":"Allow","Principal":"*","Action":"s3:GetObject","Resource":"{too_many_segments}"}}]}}"#
  );
  assert!(matches!(
    compile(&bad_wild, PolicyLimits::default()),
    Err(PolicyErr::InvalidSchema(_))
  ));

  // Large UTF-8 string near 20 KiB parses cleanly in linear time.
  let prefix = r#"{"Statement":[{"Sid":""#;
  let suffix = r#"","Effect":"Deny","Principal":"*","Action":"s3:*","Resource":"*"}]}"#;
  let fill_len = (20 * 1024 - prefix.len() - suffix.len()) / "中".len();
  let mut large_doc = String::with_capacity(20 * 1024);
  large_doc.push_str(prefix);
  for _ in 0..fill_len {
    large_doc.push('中');
  }
  large_doc.push_str(suffix);
  let large_pol = compile(&large_doc, PolicyLimits::default())?;
  assert_eq!(
    evaluate(
      &large_pol,
      "s3:GetObject",
      "arn:aws:s3:::b/k",
      false,
      &EmptyCtx
    ),
    Decision::ExplicitDeny
  );
  Ok(())
}
