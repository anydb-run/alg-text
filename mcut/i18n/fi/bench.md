![mcutin ja valtavirran Rust-tokenisointikirjastojen muistinkäytön ja monikielisen läpäisykyvyn vertailu](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Testialusta: **Apple M2 Max** (`darwin · arm64 · paikallinen mittaus · bench-profiili (LTO=fat)`), jokainen moottori kerättiin erillisessä aliprosessissa eristettynä ([mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)):

| Moottori | Kylmäkäynnistys (ms) | Vakio Live-kertymä (KB) | Maksimi RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | Vakiojakson allokoinnit/kutsu |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 kertaa / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 kertaa / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 kerta / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 kertaa / 662424 B |

- **Nolla-kertymävakiosta ja erittäin matala RSS**: `mcut-stream` / `mcut-sm` käyttää vain `&'static [u8]` luku-ainoan sivutettua kartoitusta, `Init Heap = 0,0 KB`, säästäen noin yhden kertaluokan fyysistä muistia verrattuna `jieba-rs` (32,5 MB kertymä) ja `charabia` (44,7 MB kertymä).
- **Nolla kertymäallokointia kuuman polun varrella**: `cut_each` virkkyliittymä tekee `0` kertymäallokointia jokaisessa dokumentin tokenisoinnissa; `jieba-rs` ja `charabia` tuottavat vastaavasti `1` ja yli tuhannen kertymäallokoinnin per kutsu.
- **Yksinkertaisen ja perinteisen kiina sekä monikielisyyden kattava tuki**: `mcut-stream` ja `mcut-sm` tukevat natiivisesti yksinkertaista kiinaa, perinteistä kiinaa, japania, thaimaata ja seitsemän kielen sekaustekstiä; `charabia` ei sisällä japania offline-oletusvaihtoehdoissaan, ks. [tarkat testitulokset](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md).
