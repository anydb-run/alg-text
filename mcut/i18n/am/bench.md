![mcut እና ዋና ዋና የRust ቃላት ከፋፋይ ቤተ-መጻሕፍት የማህደረ-ትውስታ አጠቃቀም እና የብዙ ቋንቋ የውጤት መጠን ንጽጽር](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

የሙከራ መዋቅር፡ **Apple M2 Max** (`darwin · arm64 · የቤት ሙከራ · bench profile (LTO=fat)`)፣ እያንዳንዱ ሞተር በየተናገረ ትንሽ ሂደት ውስጥ በተናጠል ተቀብሯል ([mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench))፦

| ሞተር | ረጅም ጅምር (ms) | የቀጣይነት Live ሸዋ (KB) | ከፍተኛ RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | የሽብር በጊዜ ግባ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 ጊዜ / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 ጊዜ / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 ጊዜ / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 ጊዜ / 662424 B |

- **ዜሮ የቀጣይነት ሸዋ እና ጉልብ ዝቅተኛ RSS**፡ `mcut-stream` / `mcut-sm` በ`&'static [u8]` የማንቀባለል ወረቀት ማጣመር ብቻ፣ `Init Heap = 0.0 KB`፣ ከ`jieba-rs` (32.5 MB ሸዋ) እና `charabia` (44.7 MB ሸዋ) ጋር ሲነጻጸሩ በግምት አስቋሪ ሁሉም ፊዚካዊ ሳንባ ተቆጣጠረ።
- **የትኩስ መንገድ ዜሮ ሸዋ ግባ**፡ የ`cut_each` ፍሰት መተግበሪያ በየጊዜው የሰነድ ማከፋፋት ውስጥ `0` ጊዜ ሸዋ ግባ ይፈጥራል፤ `jieba-rs` እና `charabia` እያንዳንዱ በተለይ `1` ጊዜ እና በሺቶች ጊዜ ሸዋ ግባ ይፈጥራሉ።
- **የቀላል እና የተለመደ እና ብዙ ቋንቋ ሙሉ ክፍተት**፡ `mcut-stream` እና `mcut-sm` በተፈጥሯዊነት ቀላል ቡራ፣ የተለመደ ቡራ፣ ጃፓን፣ ጣይ እና ሰው-ቋንቋ ተዋሃደ መጻጻፍ ይደግፋሉ፤ `charabia` በአፍቋራሒ ጥገኝ ትዕግስት ጃፓን አይጨምርም፣ ዝርዝርን በ[ሙሉ ፍተንት ማወዳጁኝ ዝርዝር](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md) ይመልከቱ።
