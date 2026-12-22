![Komparo inter mcut kaj la ĉefaj Rusta vortdivaj bibliotekoj: memuzo kaj multlingva traktokapacito](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Mezurita platformo: **Apple M2 Max**（`darwin · arm64 · surloka mezurado · bench profile (LTO=fat)`），ĉiu inĝeno izolate kolektita en aparta subproceso（[mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)）：

| Inĝeno | Kolda starto (ms) | Konstanta Live-ĝo (KB) | Max RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | Ĉiu aloko en stabila stato |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 fojoj / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 fojoj / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 fojo / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 fojoj / 662424 B |

- **Nula konstanta ĝo kaj tre malalta RSS**：`mcut-stream` / `mcut-sm` uzas nur nurlegajn pag-manko-mapegojn tra `&'static [u8]`, `Init Heap = 0.0 KB`, ŝparante ĉirkaŭ unu magnitudo de fizika memoro kompare al `jieba-rs`（32.5 MB ĝo）kaj `charabia`（44.7 MB ĝo）.
- **Nula ĝo-alojo sur la varmpado**: la flua interfaĝo de `cut_each` efektivigas `0` ĝo-alojojn por ĉiu dokumenta vortosendo; `jieba-rs` kaj `charabia` produktas respektive `1` kaj milojn da ĝo-alojoj por ĉiu fojo.
- **Kompleta kovro de simpla, tradicia kaj plurlingva**: `mcut-stream` kaj `mcut-sm` nature subtenas simplan ĉinan, tradicion ĉinan, japanan, tajlandan kaj sep-lingvan miksitan tekston; `charabia` kun la defaŭtaj fora-reta trajtoj ne enhavas japanan, vidu [detalan pruvejon](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md).
