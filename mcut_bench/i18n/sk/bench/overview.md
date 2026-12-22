![Porovnanie využitia pamäte a viacjazyčnej priepustnosti mcut a popredných tokenizačných knižníc jazyka Rust](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Meraná platforma: **Apple M2 Max** (`darwin · arm64 · meranie na lokálnom zariadení · bench profile (LTO=fat)`), každý engine sa meria v izolovanom podprocesu ([mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)):

| Engine | Studený štart (ms) | Rezidentný live kopy (KB) | Max RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | Prídel v ustálenom stave za volanie |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0-krát / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0-krát / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1-krát / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525-krát / 662424 B |

- **Nullová rezidentná kopy a extrémne nízke RSS**: `mcut-stream` / `mcut-sm` používajú iba read-only mapovanie chýbajúcich stránok cez `&'static [u8]`, `Init Heap = 0.0 KB`, čo šetrí približne o rádzovú väčšinu fyzickej pamäte oproti `jieba-rs` (32,5 MB kopy) a `charabia` (44,7 MB kopy).
- **Nullové pridelovanie na kope v horúcej ceste**: streamové rozhranie `cut_each` pri každom reze dokumentu vykoná `0` pridelovaní na kope; `jieba-rs` a `charabia` pri každom volaní vyvolajú resp. `1` a tisíce pridelovaní na kope.
- **Celkový pokrytie zjednodušenej aj tradičnej čínčiny a viacjazyčnosť**: `mcut-stream` a `mcut-sm` natívne podporujú zjednodúšenú čínčinu, tradičnú čínčinu, japončinu, thajčinu a texty zmiešané zo siedmich jazykov; `charabia` v predvolených offline funkcionalitách neobsahuje japončinu, pozri [kompletné detaily merania](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md).
