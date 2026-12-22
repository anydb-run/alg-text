![mcut'i ja populaarsemate Rust tokeniseerimisteekide mälukasutuse ja mitmekeelse läbilaskevõime võrdlus](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Testplatvorm: **Apple M2 Max** (`darwin · arm64 · kohalik mõõtmistest · bench profile (LTO=fat)`), iga mootor tõsteti eraldi alamprotsessis ([mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)):

| Mootor | Külm käivitamine (ms) | Residentne elav heap (KB) | Maks RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | Stsionaarne jaotus oper. kohta |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 korda / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 korda / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 kord / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 korda / 662424 B |

- **Null residentne heap ja äärmiselt madal RSS**: `mcut-stream` / `mcut-sm` kasutavad ainult `&'static [u8]` loenud lekkuveetu määramist, `Init Heap = 0.0 KB`, mis säästab umbes korda füüsilist mälku võrreldes `jieba-rs` (32,5 MB heap) ja `charabia` (44,7 MB heap)ga.
- **Kuumas tees null heapi jaotusi**: `cut_each` voogudevahetugi interfeis teeb iga dokumendi lõikamisel `0` heapi jaotust; `jieba-rs` ja `charabia` teevad igaühes vastavalt `1` ja üle tuhande heapi jaotuse.
- **Lihtsustatud ja traditsiooniline hiina keel ning mitmekeeline katte**: `mcut-stream` ja `mcut-sm` toetavad algupäriselt lihtsustatud hiina keelt, traditsioonilist hiina keelt, jaapani keelt, tai keelt ja seitme keele segamisi tekste; `charabia` ei sisalda võrguvälisel vaikimisi režiimil jaapani keelt, vt [täielikud mõõtmistulemused](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md).
