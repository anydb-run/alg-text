//! Integration tests for `iam_policy` JSON limits, compilation, and evaluation.

use iam_policy::{Decision, EvalContext, PolicyErr, PolicyLimits, compile, evaluate};

struct TestCtx<'a> {
  principals: &'a [&'a str],
  conds: &'a [(&'a str, &'a str)],
}

impl EvalContext for TestCtx<'_> {
  fn principal_candidates(&self) -> &[&str] {
    self.principals
  }

  fn condition_value(&self, key: &str) -> Option<&str> {
    self.conds.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
  }
}

fn empty_ctx() -> TestCtx<'static> {
  TestCtx {
    principals: &[],
    conds: &[],
  }
}

#[test]
fn enforces_size_and_depth_limits() -> Result<(), PolicyErr> {
  let doc = r#"{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:GetObject","Resource":"arn:aws:s3:::b/*"}]}"#;
  let small_limit = PolicyLimits {
    max_bytes: doc.len() - 1,
    max_depth: 32,
  };
  assert!(matches!(
    compile(doc, small_limit),
    Err(PolicyErr::TooLarge { .. })
  ));

  let ok = compile(
    doc,
    PolicyLimits {
      max_bytes: doc.len(),
      max_depth: 5,
    },
  )?;
  assert!(ok.is_public());

  let deep = r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:GetObject","Condition":{"StringEquals":{"a":["1"]}}}]}"#;
  assert_eq!(
    compile(
      deep,
      PolicyLimits {
        max_bytes: 4096,
        max_depth: 5,
      }
    ),
    Err(PolicyErr::DepthExceeded { max_depth: 5 })
  );

  // Nested empty containers must still be bounded by max_depth.
  let nested_empty = r#"{"a":[[[]]]}"#;
  assert_eq!(
    compile(
      nested_empty,
      PolicyLimits {
        max_bytes: 1024,
        max_depth: 3,
      }
    ),
    Err(PolicyErr::DepthExceeded { max_depth: 3 })
  );
  Ok(())
}

#[test]
fn rejects_duplicate_keys_and_malformed_json() -> Result<(), PolicyErr> {
  let dup_root = r#"{"Statement":[],"Statement":[]}"#;
  assert_eq!(
    compile(dup_root, PolicyLimits::default()),
    Err(PolicyErr::DuplicateKey(String::from("Statement")))
  );

  let dup_cond = r#"{"Statement":[{"Effect":"Deny","Principal":"*","Action":"s3:GetObject","Condition":{"StringEquals":{"k0":"1","k1":"2","k0":"3"}}}]}"#;
  assert_eq!(
    compile(dup_cond, PolicyLimits::default()),
    Err(PolicyErr::DuplicateKey(String::from("k0")))
  );

  // Many distinct keys remain accepted under 20 KiB limit.
  let mut many = String::from(
    r#"{"Statement":[{"Effect":"Deny","Principal":"*","Action":"s3:GetObject","Condition":{"StringEquals":{"#,
  );
  for idx in 0..1200 {
    if idx > 0 {
      many.push(',');
    }
    many.push_str(&format!(r#""k{idx}":1"#));
  }
  many.push_str(r#"}}}]}"#);
  assert!(many.len() <= 20 * 1024);
  let compiled = compile(&many, PolicyLimits::default())?;
  assert!(!compiled.is_public());

  for bad in [
    "{\"Statement\":[\"\x01\"]}",
    r#"{"Statement":[]} trailing"#,
    r#"{"Statement":"unterminated"#,
    r#"{"Statement":{"Effect":"Allow","Principal":"\u12"}}"#,
    r#"{"Statement":01}"#,
    r#"{"Statement":1.}"#,
    r#"{"Statement":1e+}"#,
  ] {
    assert!(
      matches!(
        compile(bad, PolicyLimits::default()),
        Err(PolicyErr::JsonSyntax(_))
      ),
      "expected JsonSyntax for {bad:?}"
    );
  }

  // Valid UTF-16 surrogate pair escape compiles cleanly.
  let surrogate = r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:GetObject","Resource":"arn:aws:s3:::b/\uD83D\uDE00"}]}"#;
  let pol = compile(surrogate, PolicyLimits::default())?;
  assert_eq!(
    evaluate(
      &pol,
      "s3:GetObject",
      "arn:aws:s3:::b/😀",
      false,
      &empty_ctx(),
    ),
    Decision::ExplicitAllow
  );
  Ok(())
}

#[test]
fn rejects_invalid_schema_and_unsupported_condition_fail_closed() {
  for bad_schema in [
    r#"[]"#,
    r#"{"Version":"2012-10-17"}"#,
    r#"{"Statement":"not-obj"}"#,
    r#"{"Statement":[{"Principal":"*","Action":"s3:*"}]}"#,
    r#"{"Statement":[{"Effect":"Maybe","Principal":"*","Action":"s3:*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Action":"s3:*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","NotPrincipal":"123","Action":"s3:*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","NotAction":"s3:GetObject"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","Resource":"*","NotResource":"a"}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","Condition":{"StringEquals":{"k":[]}}}]}"#,
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","Condition":{"StringEquals":{"k":{"nested":1}}}}]}"#,
  ] {
    assert!(
      matches!(
        compile(bad_schema, PolicyLimits::default()),
        Err(PolicyErr::InvalidSchema(_))
      ),
      "expected InvalidSchema for {bad_schema:?}"
    );
  }

  for (op, doc) in [
    (
      "IpAddress",
      r#"{"Statement":[{"Effect":"Deny","Principal":"*","Action":"s3:GetObject","Condition":{"IpAddress":{"aws:SourceIp":"10.0.0.0/8"}}}]}"#,
    ),
    (
      "Bool",
      r#"{"Statement":[{"Effect":"Deny","Principal":"*","Action":"s3:GetObject","Condition":{"Bool":{"aws:SecureTransport":false}}}]}"#,
    ),
    (
      "NumericLessThan",
      r#"{"Statement":[{"Effect":"Deny","Principal":"*","Action":"s3:ListBucket","Condition":{"NumericLessThan":{"s3:max-keys":10}}}]}"#,
    ),
    (
      "ArnLike",
      r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:*","Condition":{"ArnLike":{"aws:SourceArn":"arn:*"}}}]}"#,
    ),
  ] {
    assert_eq!(
      compile(doc, PolicyLimits::default()),
      Err(PolicyErr::UnsupportedCondition(String::from(op)))
    );
  }
}

#[test]
fn explicit_deny_overrides_allow_and_restrict_public_blocks_public_allow() -> Result<(), PolicyErr>
{
  let doc = r#"{
    "Version": "2012-10-17",
    "Statement": [
      {
        "Effect": "Allow",
        "Principal": "*",
        "Action": "s3:GetObject",
        "Resource": "arn:aws:s3:::pub/*"
      },
      {
        "Effect": "Allow",
        "Principal": { "AWS": "arn:aws:iam::7:user/bob" },
        "Action": "s3:PutObject",
        "Resource": "arn:aws:s3:::pub/work/*"
      },
      {
        "Effect": "Deny",
        "Principal": "*",
        "Action": "s3:GetObject",
        "Resource": "arn:aws:s3:::pub/private/*"
      }
    ]
  }"#;
  let pol = compile(doc, PolicyLimits::default())?;
  assert!(pol.is_public());
  assert!(pol.needs_principal_detail());

  let bob = TestCtx {
    principals: &["arn:aws:iam::7:user/bob", "bob"],
    conds: &[],
  };

  assert_eq!(
    evaluate(&pol, "s3:GetObject", "arn:aws:s3:::pub/a.txt", false, &bob),
    Decision::ExplicitAllow
  );
  // restrict_public suppresses public Allow while keeping targeted Allow active.
  assert_eq!(
    evaluate(&pol, "s3:GetObject", "arn:aws:s3:::pub/a.txt", true, &bob),
    Decision::Default
  );
  assert_eq!(
    evaluate(
      &pol,
      "s3:PutObject",
      "arn:aws:s3:::pub/work/b.txt",
      true,
      &bob
    ),
    Decision::ExplicitAllow
  );
  // Explicit Deny still overrides everything even when restrict_public is true.
  assert_eq!(
    evaluate(
      &pol,
      "s3:GetObject",
      "arn:aws:s3:::pub/private/sec.txt",
      true,
      &bob
    ),
    Decision::ExplicitDeny
  );
  Ok(())
}

#[test]
fn not_rules_and_metadata_flags_work_as_expected() -> Result<(), PolicyErr> {
  let doc = r#"{
    "Statement": {
      "Effect": "Allow",
      "NotPrincipal": { "AWS": "arn:aws:iam::1:user/blocked" },
      "NotAction": ["s3:Delete*"],
      "NotResource": ["arn:aws:s3:::b/admin/*"]
    }
  }"#;
  let pol = compile(doc, PolicyLimits::default())?;
  assert!(pol.is_public());
  assert!(pol.needs_principal_detail());

  let alice = TestCtx {
    principals: &["arn:aws:iam::1:user/alice"],
    conds: &[],
  };
  let blocked = TestCtx {
    principals: &["arn:aws:iam::1:user/blocked"],
    conds: &[],
  };

  assert_eq!(
    evaluate(
      &pol,
      "s3:GetObject",
      "arn:aws:s3:::b/data.txt",
      false,
      &alice
    ),
    Decision::ExplicitAllow
  );
  // Excluded by NotPrincipal.
  assert_eq!(
    evaluate(
      &pol,
      "s3:GetObject",
      "arn:aws:s3:::b/data.txt",
      false,
      &blocked
    ),
    Decision::Default
  );
  // Excluded by NotAction (ASCII case-insensitive).
  assert_eq!(
    evaluate(
      &pol,
      "s3:deleteobject",
      "arn:aws:s3:::b/data.txt",
      false,
      &alice
    ),
    Decision::Default
  );
  // Excluded by NotResource.
  assert_eq!(
    evaluate(
      &pol,
      "s3:GetObject",
      "arn:aws:s3:::b/admin/cfg",
      false,
      &alice
    ),
    Decision::Default
  );
  // NotPrincipal is treated as public when restrict_public is true.
  assert_eq!(
    evaluate(
      &pol,
      "s3:GetObject",
      "arn:aws:s3:::b/data.txt",
      true,
      &alice
    ),
    Decision::Default
  );

  // Deny-only public policy is not marked is_public and needs no principal detail.
  let deny_only = compile(
    r#"{"Statement":[{"Effect":"Deny","Principal":"*","Action":"s3:*","Resource":"*"}]}"#,
    PolicyLimits::default(),
  )?;
  assert!(!deny_only.is_public());
  assert!(!deny_only.needs_principal_detail());
  Ok(())
}

#[test]
fn wildcards_and_condition_operators_preserve_exact_semantics() -> Result<(), PolicyErr> {
  // Literal %, _, \, [ and ] in patterns must not act as LIKE or glob-class metacharacters.
  let wild_doc = r#"{
    "Statement": [
      {
        "Effect": "Allow",
        "Principal": "*",
        "Action": "s3:Get?bject",
        "Resource": "arn:aws:s3:::b/dir_1/100%/a[b]\\c/*"
      }
    ]
  }"#;
  let wild_pol = compile(wild_doc, PolicyLimits::default())?;

  assert_eq!(
    evaluate(
      &wild_pol,
      "S3:getObject",
      "arn:aws:s3:::b/dir_1/100%/a[b]\\c/file.txt",
      false,
      &empty_ctx(),
    ),
    Decision::ExplicitAllow
  );
  assert_eq!(
    evaluate(
      &wild_pol,
      "s3:GetObject",
      "arn:aws:s3:::b/dirX1/100%/a[b]\\c/file.txt",
      false,
      &empty_ctx(),
    ),
    Decision::Default
  );
  assert_eq!(
    evaluate(
      &wild_pol,
      "s3:GetObject",
      "arn:aws:s3:::b/dir_1/100abc/a[b]\\c/file.txt",
      false,
      &empty_ctx(),
    ),
    Decision::Default
  );
  assert_eq!(
    evaluate(
      &wild_pol,
      "s3:GetObject",
      "arn:aws:s3:::b/dir_1/100%/ac/file.txt",
      false,
      &empty_ctx(),
    ),
    Decision::Default
  );

  // All six Condition operators, multi-value OR/NOR, and missing key fail-closed.
  let cond_doc = r#"{
    "Statement": [
      {
        "Effect": "Allow",
        "Principal": "*",
        "Action": "s3:ListBucket",
        "Resource": "arn:aws:s3:::b",
        "Condition": {
          "StringEquals": { "aws:PrincipalAccount": ["10", "20"], "flag": true, "num": 42 },
          "StringNotEquals": { "role": ["guest", "anon"] },
          "StringEqualsIgnoreCase": { "env": "Prod" },
          "StringNotEqualsIgnoreCase": { "tier": ["Test", "Dev"] },
          "StringLike": { "s3:prefix": "logs/202?/*" },
          "StringNotLike": { "s3:prefix": ["logs/*/secret/*", "*.tmp"] }
        }
      }
    ]
  }"#;
  let cond_pol = compile(cond_doc, PolicyLimits::default())?;

  let good = TestCtx {
    principals: &[],
    conds: &[
      ("aws:PrincipalAccount", "20"),
      ("flag", "true"),
      ("num", "42"),
      ("role", "member"),
      ("env", "PROD"),
      ("tier", "live"),
      ("s3:prefix", "logs/2026/app.log"),
    ],
  };
  assert_eq!(
    evaluate(&cond_pol, "s3:ListBucket", "arn:aws:s3:::b", false, &good),
    Decision::ExplicitAllow
  );

  let denied_by_not_like = TestCtx {
    principals: &[],
    conds: &[
      ("aws:PrincipalAccount", "20"),
      ("flag", "true"),
      ("num", "42"),
      ("role", "member"),
      ("env", "PROD"),
      ("tier", "live"),
      ("s3:prefix", "logs/2026/secret/a.log"),
    ],
  };
  assert_eq!(
    evaluate(
      &cond_pol,
      "s3:ListBucket",
      "arn:aws:s3:::b",
      false,
      &denied_by_not_like
    ),
    Decision::Default
  );

  let missing_key = TestCtx {
    principals: &[],
    conds: &[("aws:PrincipalAccount", "20")],
  };
  assert_eq!(
    evaluate(
      &cond_pol,
      "s3:ListBucket",
      "arn:aws:s3:::b",
      false,
      &missing_key
    ),
    Decision::Default
  );

  // StringEquals must not treat * as a wildcard.
  let exact_pol = compile(
    r#"{"Statement":[{"Effect":"Allow","Principal":"*","Action":"s3:GetObject","Resource":"*","Condition":{"StringEquals":{"tag":"a*b"}}}]}"#,
    PolicyLimits::default(),
  )?;
  assert_eq!(
    evaluate(
      &exact_pol,
      "s3:GetObject",
      "arn:aws:s3:::b/k",
      false,
      &TestCtx {
        principals: &[],
        conds: &[("tag", "axxxb")],
      }
    ),
    Decision::Default
  );
  assert_eq!(
    evaluate(
      &exact_pol,
      "s3:GetObject",
      "arn:aws:s3:::b/k",
      false,
      &TestCtx {
        principals: &[],
        conds: &[("tag", "a*b")],
      }
    ),
    Decision::ExplicitAllow
  );
  Ok(())
}
