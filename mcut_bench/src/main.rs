//! Throughput and memory benchmark comparing `mcut` against mainstream Rust tokenizers.
//!
//! Run: `cargo run --profile bench -p mcut_bench`

mod alloc;
mod corpus;
mod engine;

use alloc::{CountAlloc, max_rss_kb, reset_peak, snapshot};
use std::{
  env::{
    args,
    consts::{ARCH, OS},
    current_exe,
  },
  fmt::Write as _,
  fs::{create_dir_all, rename, write},
  hint::black_box,
  path::Path,
  process::{Command, ExitCode},
  time::{Duration, Instant},
};

use corpus::SAMPLE_SENTENCE_LI;
use engine::{
  BenchEngine, CaseKind, CharabiaEngine, JiebaEngine, McutSm, McutStream, McutVec, McutZh,
  UnicodeSegEngine,
};
use ihash::hash64;
use mcut::{Cut, CutMode, MCUT};

#[global_allocator]
static GLOBAL: CountAlloc = CountAlloc;

const TARGET_BENCH_TIME: Duration = Duration::from_millis(350);

struct EngineResult {
  name: &'static str,
  init_ms: f64,
  live_kb: f64,
  peak_kb: f64,
  init_alloc_count: usize,
  rss_kb: usize,
  case_li: Vec<CaseResult>,
}

struct CaseResult {
  case: &'static str,
  mb_per_sec: f64,
  call_alloc_count: usize,
  call_alloc_byte: usize,
}

struct ParityItem {
  case: &'static str,
  token_count: usize,
  stream_hash: String,
  vec_hash: String,
  matched: bool,
}

fn main() -> ExitCode {
  let arg_li: Vec<String> = args().skip(1).collect();
  match arg_li.first().map(String::as_str) {
    Some("--worker") => {
      let Some(name) = arg_li.get(1).map(String::as_str) else {
        eprintln!("missing worker engine name");
        return ExitCode::FAILURE;
      };
      run_worker(name);
      ExitCode::SUCCESS
    }
    Some("--sample") => {
      print_sample_li();
      ExitCode::SUCCESS
    }
    Some("--json") => {
      let Some(out_path) = arg_li.get(1).map(String::as_str) else {
        eprintln!("missing json output path");
        return ExitCode::FAILURE;
      };
      let res_li = collect_all();
      let parity_li = collect_parity_li();
      write_json(Path::new(out_path), &res_li, &parity_li);
      ExitCode::SUCCESS
    }
    None => {
      let res_li = collect_all();
      print_report(&res_li);
      ExitCode::SUCCESS
    }
    Some(other) => {
      eprintln!("unknown argument: {other}");
      ExitCode::FAILURE
    }
  }
}

fn run_worker(name: &str) {
  match name {
    McutStream::NAME => exec_worker::<McutStream>(),
    McutSm::NAME => exec_worker::<McutSm>(),
    McutVec::NAME => exec_worker::<McutVec>(),
    McutZh::NAME => exec_worker::<McutZh>(),
    JiebaEngine::NAME => exec_worker::<JiebaEngine>(),
    CharabiaEngine::NAME => exec_worker::<CharabiaEngine>(),
    UnicodeSegEngine::NAME => exec_worker::<UnicodeSegEngine>(),
    other => panic!("unknown worker: {other}"),
  }
}

fn exec_worker<E: BenchEngine>() {
  reset_peak();
  let before = snapshot();
  let t0 = Instant::now();
  let engine = E::init();
  let init_ms = t0.elapsed().as_secs_f64() * 1000.0;
  let after = snapshot();
  let rss_kb = max_rss_kb();

  let live_kb = after.live_byte.saturating_sub(before.live_byte) as f64 / 1024.0;
  let peak_kb = after.peak_byte.saturating_sub(before.live_byte) as f64 / 1024.0;
  let init_alloc_count = after.alloc_count.saturating_sub(before.alloc_count);

  println!(
    "INIT|{}|{init_ms:.3}|{live_kb:.1}|{peak_kb:.1}|{init_alloc_count}|{rss_kb}",
    E::NAME
  );

  for &case in CaseKind::ALL {
    let Some(_) = engine.run_case(case) else {
      continue;
    };
    let res = measure_case(&engine, case);
    println!(
      "CASE|{}|{}|{:.2}|{}|{}",
      E::NAME,
      res.case,
      res.mb_per_sec,
      res.call_alloc_count,
      res.call_alloc_byte
    );
  }
}

fn measure_case<E: BenchEngine>(engine: &E, case: CaseKind) -> CaseResult {
  for _ in 0..8 {
    let _ = black_box(engine.run_case(case));
  }

  let mut batch = 1usize;
  loop {
    let t0 = Instant::now();
    for _ in 0..batch {
      let _ = black_box(engine.run_case(case));
    }
    let dt = t0.elapsed();
    if dt >= Duration::from_millis(60) || batch >= 1_000_000 {
      let scale = (TARGET_BENCH_TIME.as_secs_f64() / dt.as_secs_f64().max(1e-9)).max(1.0);
      batch = ((batch as f64) * scale).ceil() as usize;
      break;
    }
    batch *= 4;
  }

  let s0 = snapshot();
  for _ in 0..10 {
    let _ = black_box(engine.run_case(case));
  }
  let s1 = snapshot();
  let call_alloc_count = s1.alloc_count.saturating_sub(s0.alloc_count) / 10;
  let call_alloc_byte = s1.alloc_byte.saturating_sub(s0.alloc_byte) / 10;

  let mut best_mb_s = 0.0f64;
  let total_byte = (case.input().len() * batch) as f64;
  for _ in 0..3 {
    let t0 = Instant::now();
    for _ in 0..batch {
      let _ = black_box(engine.run_case(case));
    }
    let sec = t0.elapsed().as_secs_f64().max(1e-9);
    let mb_s = (total_byte / (1024.0 * 1024.0)) / sec;
    if mb_s > best_mb_s {
      best_mb_s = mb_s;
    }
  }

  CaseResult {
    case: case.id(),
    mb_per_sec: best_mb_s,
    call_alloc_count,
    call_alloc_byte,
  }
}

fn collect_all() -> Vec<EngineResult> {
  let exe = current_exe().expect("current_exe");
  let engine_li = [
    McutStream::NAME,
    McutSm::NAME,
    McutVec::NAME,
    McutZh::NAME,
    JiebaEngine::NAME,
    CharabiaEngine::NAME,
    UnicodeSegEngine::NAME,
  ];

  let mut res_li = Vec::new();
  for name in engine_li {
    let out = Command::new(&exe)
      .args(["--worker", name])
      .output()
      .expect("spawn worker");
    if !out.status.success() {
      panic!(
        "worker {name} failed: {}",
        String::from_utf8_lossy(&out.stderr)
      );
    }
    let text = String::from_utf8_lossy(&out.stdout);
    res_li.push(parse_worker_output(name, &text));
  }
  res_li
}

fn collect_parity_li() -> Vec<ParityItem> {
  let mut out = Vec::with_capacity(CaseKind::ALL.len());
  for &case in CaseKind::ALL {
    let mode = if case == CaseKind::ZhSearch {
      CutMode::Search
    } else {
      CutMode::Precise
    };
    let text = case.input();
    let mut stream_byte = Vec::with_capacity(text.len());
    let mut stream_count = 0usize;
    MCUT.cut_each(text, mode, |tok| {
      stream_byte.extend_from_slice(&(tok.start as u32).to_le_bytes());
      stream_byte.extend_from_slice(&(tok.end as u32).to_le_bytes());
      stream_count += 1;
    });

    let vec_tok = MCUT.cut(text, mode);
    let mut vec_byte = Vec::with_capacity(text.len());
    for tok in &vec_tok {
      vec_byte.extend_from_slice(&(tok.start as u32).to_le_bytes());
      vec_byte.extend_from_slice(&(tok.end as u32).to_le_bytes());
    }

    let sh = hash64(&stream_byte);
    let vh = hash64(&vec_byte);
    let matched = sh == vh && stream_count == vec_tok.len();
    assert!(matched, "parity mismatch in {}", case.id());
    out.push(ParityItem {
      case: case.id(),
      token_count: stream_count,
      stream_hash: format!("{sh:016x}"),
      vec_hash: format!("{vh:016x}"),
      matched,
    });
  }
  out
}

fn write_json(out_path: &Path, res_li: &[EngineResult], parity_li: &[ParityItem]) {
  let mut json = String::with_capacity(4096);
  json.push_str("{\n  \"meta\": {\n");
  let _ = writeln!(json, "    \"os\": \"{OS}\",");
  let _ = writeln!(json, "    \"arch\": \"{ARCH}\",");
  let _ = writeln!(
    json,
    "    \"target_bench_ms\": {}",
    TARGET_BENCH_TIME.as_millis()
  );
  json.push_str("  },\n  \"case_li\": [");
  for (i, &c) in CaseKind::ALL.iter().enumerate() {
    if i > 0 {
      json.push_str(", ");
    }
    let _ = write!(
      json,
      "{{\"id\":\"{}\",\"byte\":{}}}",
      c.id(),
      c.input().len()
    );
  }
  json.push_str("],\n  \"parity_li\": [\n");
  for (i, p) in parity_li.iter().enumerate() {
    let comma = if i + 1 < parity_li.len() { "," } else { "" };
    let _ = writeln!(
      json,
      "    {{\"case\":\"{}\",\"token_count\":{},\"stream_hash\":\"{}\",\"vec_hash\":\"{}\",\"matched\":{}}}{}",
      p.case, p.token_count, p.stream_hash, p.vec_hash, p.matched, comma
    );
  }
  json.push_str("  ],\n  \"engine_li\": [\n");
  for (ei, r) in res_li.iter().enumerate() {
    let ecomma = if ei + 1 < res_li.len() { "," } else { "" };
    json.push_str("    {\n");
    let _ = writeln!(json, "      \"name\": \"{}\",", r.name);
    let _ = writeln!(json, "      \"init_ms\": {:.3},", r.init_ms);
    let _ = writeln!(json, "      \"live_kb\": {:.1},", r.live_kb);
    let _ = writeln!(json, "      \"peak_kb\": {:.1},", r.peak_kb);
    let _ = writeln!(json, "      \"init_alloc_count\": {},", r.init_alloc_count);
    let _ = writeln!(json, "      \"rss_kb\": {},", r.rss_kb);
    json.push_str("      \"case_li\": [\n");
    for (ci, c) in r.case_li.iter().enumerate() {
      let ccomma = if ci + 1 < r.case_li.len() { "," } else { "" };
      let _ = writeln!(
        json,
        "        {{\"case\":\"{}\",\"mb_per_sec\":{:.2},\"call_alloc_count\":{},\"call_alloc_byte\":{}}}{}",
        c.case, c.mb_per_sec, c.call_alloc_count, c.call_alloc_byte, ccomma
      );
    }
    json.push_str("      ]\n");
    let _ = writeln!(json, "    }}{ecomma}");
  }
  json.push_str("  ]\n}\n");

  if let Some(parent) = out_path.parent()
    && !parent.as_os_str().is_empty()
  {
    create_dir_all(parent).expect("create json parent dir");
  }
  let tmp = out_path.with_extension("json.tmp");
  write(&tmp, json.as_bytes()).expect("write tmp json");
  rename(&tmp, out_path).expect("rename json");
}

fn parse_worker_output(expected_name: &'static str, text: &str) -> EngineResult {
  let mut res = EngineResult {
    name: expected_name,
    init_ms: 0.0,
    live_kb: 0.0,
    peak_kb: 0.0,
    init_alloc_count: 0,
    rss_kb: 0,
    case_li: Vec::new(),
  };

  for line in text.lines() {
    let part_li: Vec<&str> = line.split('|').collect();
    match part_li.as_slice() {
      ["INIT", _, init_ms, live_kb, peak_kb, alloc_cnt, rss_kb] => {
        res.init_ms = init_ms.parse().expect("init_ms");
        res.live_kb = live_kb.parse().expect("live_kb");
        res.peak_kb = peak_kb.parse().expect("peak_kb");
        res.init_alloc_count = alloc_cnt.parse().expect("init_alloc_count");
        res.rss_kb = rss_kb.parse().expect("rss_kb");
      }
      ["CASE", _, case_name, mb_s, call_cnt, call_byte] => {
        res.case_li.push(CaseResult {
          case: match *case_name {
            "zh_short" => "zh_short",
            "zh_doc" => "zh_doc",
            "zht_doc" => "zht_doc",
            "zh_search" => "zh_search",
            "ja_doc" => "ja_doc",
            "th_doc" => "th_doc",
            "mixed_doc" => "mixed_doc",
            other => panic!("unexpected case: {other}"),
          },
          mb_per_sec: mb_s.parse().expect("mb_s"),
          call_alloc_count: call_cnt.parse().expect("call_cnt"),
          call_alloc_byte: call_byte.parse().expect("call_byte"),
        });
      }
      _ => {}
    }
  }
  res
}

fn print_report(res_li: &[EngineResult]) {
  println!("=== Memory & Init Comparison ===");
  println!(
    "| {:<12} | {:>10} | {:>13} | {:>13} | {:>11} | {:>10} |",
    "Engine", "Init (ms)", "Heap Live (KB)", "Heap Peak (KB)", "Init Allocs", "Max RSS (KB)"
  );
  println!(
    "|{:-<14}|{:-<12}|{:-<15}|{:-<15}|{:-<13}|{:-<12}|",
    "", "", "", "", "", ""
  );
  for r in res_li {
    println!(
      "| {:<12} | {:>10.2} | {:>13.1} | {:>13.1} | {:>11} | {:>10} |",
      r.name, r.init_ms, r.live_kb, r.peak_kb, r.init_alloc_count, r.rss_kb
    );
  }

  println!("\n=== Throughput Comparison (MB/s, higher is better) ===");
  println!(
    "| {:<12} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} |",
    "Engine", "zh_short", "zh_doc", "zht_doc", "zh_search", "ja_doc", "th_doc", "mixed_doc"
  );
  println!(
    "|{:-<14}|{:-<11}|{:-<11}|{:-<11}|{:-<11}|{:-<11}|{:-<11}|{:-<11}|",
    "", "", "", "", "", "", "", ""
  );
  for r in res_li {
    let val = |k: &str| -> String {
      r.case_li
        .iter()
        .find(|c| c.case == k)
        .map_or_else(|| "-".to_owned(), |c| format!("{:.2}", c.mb_per_sec))
    };
    println!(
      "| {:<12} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} | {:>9} |",
      r.name,
      val("zh_short"),
      val("zh_doc"),
      val("zht_doc"),
      val("zh_search"),
      val("ja_doc"),
      val("th_doc"),
      val("mixed_doc")
    );
  }

  println!("\n=== Steady-State Heap Allocations on zh_doc (per call) ===");
  println!(
    "| {:<12} | {:>14} | {:>14} |",
    "Engine", "Allocs / call", "Bytes / call"
  );
  println!("|{:-<14}|{:-<16}|{:-<16}|", "", "", "");
  for r in res_li {
    if let Some(c) = r.case_li.iter().find(|c| c.case == "zh_doc") {
      println!(
        "| {:<12} | {:>14} | {:>14} |",
        r.name, c.call_alloc_count, c.call_alloc_byte
      );
    }
  }
}

fn print_sample_li() {
  println!("| 原文 | Precise 模式 | Search 模式 |");
  println!("|---|---|---|");
  for &s in SAMPLE_SENTENCE_LI {
    let precise: Vec<&str> = MCUT
      .cut(s, CutMode::Precise)
      .into_iter()
      .map(|t| t.text)
      .collect();
    let search: Vec<&str> = MCUT
      .cut(s, CutMode::Search)
      .into_iter()
      .map(|t| t.text)
      .collect();
    println!(
      "| {} | {} | {} |",
      s,
      precise.join(" / "),
      search.join(" / ")
    );
  }
}
