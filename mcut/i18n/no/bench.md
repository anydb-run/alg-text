![Sammenligning av minnebruk og flerspråklig gjennomstrømning for mcut og ledende Rust-tokeniseringsbiblioteker](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Testplattform: **Apple M2 Max** (`darwin · arm64 · lokal testing · bench profile (LTO=fat)`), alle motorer samlet i isolerte underprosesser ([mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)):

| Motor | Kald start (ms) | Vedvarende Live-haug (KB) | Maks RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | Allokeringer per iterasjon (stabil) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 ganger / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 ganger / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 gang / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 ganger / 662424 B |

- **Null vedvarende haugsminne og svært lav RSS**: `mcut-stream` / `mcut-sm` bruker kun read-only sidesveving via `&'static [u8]`, `Init Heap = 0.0 KB`, noe som sparer omtrent én størrelsesklasse fysisk minne sammenlignet med `jieba-rs` (32,5 MB haug) og `charabia` (44,7 MB haug).
- **Null haugallokeringer i hett pass**: Strømgittelsen `cut_each` utfører `0` haugallokeringer per dokumentdeling; `jieba-rs` og `charabia` produserer henholdsvis `1` og over tusen haugallokeringer per gang.
- **Full dekning av forenklet og tradisjonell kinesisk samt flerspråklig**: `mcut-stream` og `mcut-sm` støtter innfødt forenklet kinesisk, tradisjonell kinesisk, japansk, thai og tekst med sju blandede språk; `charabia` inneholder ikke japansk i standard offline-tilleggsfunksjoner, se [full evalueringssjekkeliste](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md) for detaljer.
