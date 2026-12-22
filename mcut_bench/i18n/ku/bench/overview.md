![Berawirdkirina bikaranîna bîrînkariyê û herikîna pirzimanî ya mcut li hember bernameyên parçekirina peyvê yên Rust ên sereke](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Pêlata ceribandina rastîn: **Apple M2 Max** (`darwin · arm64 · ceribandina li ser amûra xwe · bench profile (LTO=fat)`), her motor di proseseke zarok a serbixwe de veqetandî hatiye komkirin ([mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)):

| Motor | Destpêkê sar (ms) | Pileya Live ya mayîndar (KB) | Max RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | Veqetandina pileyê ya her car di rewşa aram de |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 car / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 car / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 car / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 car / 662424 B |

- **Pileya mayîndarê sifir û RSS a pir kêm**: `mcut-stream` / `mcut-sm` tenê bi rêya wênekirina xwendbar a serlêdana pelê bi `&'static [u8]`, `Init Heap = 0.0 KB`, ji `jieba-rs` (pileya 32.5 MB) û `charabia` (pileya 44.7 MB) nêzîkî yek pileyê bîrama fîzîkî kêm dike.
- **Veqetandina pileya sifir di rêya germ de**: Rûpêşa herikî ya `cut_each` di her veqetandina belavokê de `0` car veqetandina pileyê dixe kar; `jieba-rs` û `charabia` her car bi giştî `1` car û zêdetirî hezar car veqetandina pileyê çêdikin.
- **Pakkirina temam a çîniya sade, çîniya traditional û pirzimanî**: `mcut-stream` û `mcut-sm` bi xweyî çîniya sade, çîniya traditional, japonî, taylandî û nivîsa têkiliya heft zimanan piştrast dikin; `charabia` di taybetmendiyên bingehîn ên off-line de japonî nîne, ji bo hûrgelên temam [detayên ceribandina temam](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md) binêrin.
