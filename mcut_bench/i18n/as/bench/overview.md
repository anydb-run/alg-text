![mcut আৰু প্ৰধান Rust টোকেনাইজাৰ লাইব্ৰেৰীসমূহৰ মেমৰি ব্যৱহাৰ আৰু বহুভাষিক থ্ৰুপুটৰ তুলনা](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

পৰীক্ষিত প্লেটফৰ্ম: **Apple M2 Max**（`darwin · arm64 · স্থানীয় পৰীক্ষা · bench profile (LTO=fat)`），প্ৰতিটো ইঞ্জিন স্বাধীন সাব-প্ৰ'চেছত পৃথকভাৱে সংগৃহীত（[mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)）:

| ইঞ্জিন | কল্ড স্টাৰ্ট (ms) | নিয়মিত Live হিচ (KB) | Max RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | স্থিৰ অৱস্থাত প্ৰতি বতৰ allocation |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 বাৰ / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 বাৰ / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 বাৰ / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 বাৰ / 662424 B |

- **শূন্য হিচ নিয়মিত আৰু অতি নিম্ন RSS**：`mcut-stream` / `mcut-sm` কেৱল `&'static [u8]` read-only page-fault mapping ৰ জৰিয়তে কাম কৰে, `Init Heap = 0.0 KB`, `jieba-rs`（32.5 MB হিচ）আৰু `charabia`（44.7 MB হিচ）তকৈ প্ৰায় এটা অৰ্ডাৰ অফ মেজাৰ পদাৰ্থিক মেমৰী সাংক্ৰিক।
- **গৰম পথত শূন্য হিচ allocation**：`cut_each` streaming ইন্টাৰফেছে প্ৰতিটো ড'কুমেণ্ট বিভাজনত `0` বতৰ হিচ allocation কৰে; `jieba-rs` আৰু `charabia` প্ৰতি বতৰে ক্ৰমে `1` বতৰ আৰু হজাৰৰো বেছি হিচ allocation উৎপন্ন কৰে।
- **সৰল, জটিল আৰু বহুভাষিক সম্পূৰ্ণ পৰিসৰ**：`mcut-stream` আৰু `mcut-sm` মূলতঃ সৰল চাইনিজ, জটিল চাইনিজ, জাপানী, থাই আৰু সাত-ভাষা সমীকৃত টেক্সট সমৰ্থন কৰে; `charabia` অফলাইন স্বাভাৱিক বৈশিষ্ট্যত জাপানী নাই, বিস্তাৰিত তথ্য [সম্পূৰ্ণ পৰীক্ষা বিৱৰণ](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md)।
