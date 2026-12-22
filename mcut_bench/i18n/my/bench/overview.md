![mcut နှင့် အဓိက Rust စကားလုံးခွဲ library များ၏ memory အသုံးပြုမှုနှင့် multilingual throughput ယှဉ်ပါးခြင်း](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

စမ်းသပ် platform: **Apple M2 Max**（`darwin · arm64 · မြင်သာစမ်းသပ် · bench profile (LTO=fat)`），engine တစ်ခုချင်းကို သီးခြေ child process တွင် သီးခြား မှတ်တမ်းတင်ထားသည်（[mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)）：

| အင်ဂျင် | အအေးစက်မှ စတင်မောင်းနှင်ခြင်း (ms) | အမြဲတမ်း Live heap (KB) | Max RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | တည်ငြိမ်အခြေအနေတွင် တစ်ကြိမ်စီ allocate လုပ်ခြင်း |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 ကြိမ် / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 ကြိမ် / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 ကြိမ် / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 ကြိမ် / 662424 B |

- **သုည Heap နိမ့်တည်နှင့် အလွန်နိမ့် RSS**：`mcut-stream` / `mcut-sm` သည် `&'static [u8]` read-only page-fault mapping မှတစ်ဆင့်သာ သုံးပြီး၊ `Init Heap = 0.0 KB` ဖြစ်ကာ `jieba-rs` (32.5 MB heap) နှင့် `charabia` (44.7 MB heap) နှိုင်းယှဉ်လျှင် ရုပ်ပိုင်း RAM အဆ ၁၀ ခန့် လျှော့ချနိုင်သည်။
- **Hot path သုည Heap allocation**：`cut_each` streaming API သည် စာတမ်းတစ်ခုချင်း tokenization တိုင်း Heap allocation `0` ကြိမ်သာ ပြုလုပ်သည်။ `jieba-rs` နှင့် `charabia` တစ်ကြိမ်လျှင် `1` ကြိမ်နှင့် ထောင်ပေါင်းများစွာ ကြိမ် Heap allocation ဖြစ်ပေါ်စေသည်။
- **Simplified/Traditional နှင့် multilingual အပြည့်အဝ လွှမ်းခြုံ**：`mcut-stream` နှင့် `mcut-sm` သည် Simplified Chinese, Traditional Chinese, ဂျပန်, ထိုရိုးမ နှင့် အစီအလမ် ၇ မျိုး ရောစပ် စာတမ်းများကို native ဖြင့် ထောက်ပံ့သည်။ `charabia` သည် offline default feature တွင် ဂျပန် မပါဝင်၊ အသေးစိတ်အပြည့်အစုံ [အပြည့်အစုံ စမ်းသပ်အသေးစိတ်](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md) ကို ကြည့်ပါ။
