![mcut un populārākās Rust tokenizācijas bibliotēkas: atmiņas izmantojums un daudzvalodu caurplūdes salīdzinājums](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Testēšanas platforma: **Apple M2 Max** (`darwin · arm64 · mērījumi lokāli · bench profile (LTO=fat)`), katra dzinēja dati izolēti un apkopoti neatkarīgā apakšprocesā ([mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)):

| Dzinējs | Auksta palaišana (ms) | Pastāvīgā Live kaudze (KB) | Maks. RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | Stabilajā stāvoklī piešķirumi |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 reizes / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 reizes / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 reize / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 reizes / 662424 B |

- **Nulle pastāvīgas kaudzes un ļoti zems RSS**: `mcut-stream` / `mcut-sm` izmanto tikai `&'static [u8]` lasāmā lapu kartējumu, `Init Heap = 0.0 KB`, ietaupot aptuvi vienu kārtu lielāku fiziskās atmiņas apjomu pret `jieba-rs` (32,5 MB kaudze) un `charabia` (44,7 MB kaudze).
- **Karajā ceļā nulles kaudzes piešķirumi**: `cut_each` plūsmas interfeiss katrā dokumenta segmentācijā veic `0` kaudzes piešķirumus; `jieba-rs` un `charabia` katru reizi veic attiecīgi `1` un tūkstošiem kaudzes piešķirumu.
- **Vilkārtota un tradicionālā ķīniešu valoda un daudzspračīgs pārklājums**: `mcut-stream` un `mcut-sm` natīvi atbalsta vienkāršo ķīniešu, tradicionālo ķīniešu, japāņu, tailaņu un septiņu valodu sajauktu tekstu; `charabia` offline noklusējuma funkcijās nesatur japāņu valodu, skatīt [pilnu novērtējuma sīkstādienu](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md).
