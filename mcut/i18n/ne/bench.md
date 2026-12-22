![mcut र प्रमुख Rust टोकनाइजेसन लाइब्रेरीहरूको मेमोरी उपयोग तथा बहुभाषिक थ्रुपुटको तुलना](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Benchmarking platform: **Apple M2 Max**（`darwin · arm64 · local benchmark · bench profile (LTO=fat)`），प्रत्येक engine isolated child process मा collect गरिएको छ（[mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)）：

| इन्जिन | कोल्ड स्टार्ट (ms) | स्थायी लाइभ हिप (KB) | अधिकतम RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | स्थिर अवस्थामा प्रत्येक आवंटन |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 पटक / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 पटक / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 पटक / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 पटक / 662424 B |

- **Zero resident heap र extremely low RSS**: `mcut-stream` / `mcut-sm` ले `&'static [u8]` read-only page-fault mapping मात्र through गर्छन्, `Init Heap = 0.0 KB`, `jieba-rs`（32.5 MB heap）र `charabia`（44.7 MB heap）भन्दा लगभग one order of magnitude physical memory बचत हुन्छ।
- **Hot path मा zero heap allocation**: `cut_each` streaming interface ले प्रत्येक document segmentation मा `0` heap allocation गर्छ; `jieba-rs` र `charabia` ले respectively `1` र thousands of heap allocation गर्छन्।
- **Simplified/Traditional Chinese र multilingual full coverage**: `mcut-stream` र `mcut-sm` ले natively Simplified Chinese, Traditional Chinese, Japanese, Thai र 7-language mixed text support गर्छन्; `charabia` offline default features मा Japanese include हुँदैन, full evaluation details [यहाँ](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md) देख्नुहोस्।
