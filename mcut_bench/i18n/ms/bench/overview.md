![Perbandingan penggunaan memori dan daya pemprosesan pelbagai bahasa antara mcut dengan pustaka tokenizer Rust arus perdana](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Platform pengujian: **Apple M2 Max**（`darwin · arm64 · uji mesin tempatan · profil bench (LTO=fat)`），setiap enjin dikumpul secara berasingan dalam proses anak（[mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)）：

| Enjin | Permulaan sejuk (ms) | Heap live sentiasa (KB) | Maks RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | Alokasi setiap pusingan (keadaan mantap) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 kali / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 kali / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 kali / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 kali / 662424 B |

- **Heap sifar sentiasa dan RSS sangat rendah**: `mcut-stream` / `mcut-sm` hanya menggunakan peta halaman hanya-baca `&'static [u8]`, `Init Heap = 0.0 KB`, menjimatkan kira-kira satu orde magnitud memori fizik berbanding `jieba-rs`（heap 32.5 MB）dan `charabia`（heap 44.7 MB）.
- **Laluan panas alokasi heap sifar**: antara muka strim `cut_each` melakukan `0` kali alokasi heap dalam setiap pembahagian dokumen; `jieba-rs` dan `charabia` masing-masing menghasilkan `1` kali dan beribu kali alokasi heap.
- **Pengepuan penuh Cina ringkas/tradisionil dan multibahasa**: `mcut-stream` dan `mcut-sm` menyokong secara asal bahasa Cina ringkas, Cina tradisionil, Jepun, Thai dan teks campuran tujuh bahasa; `charabia` dalam ciri lalai luar talakal tidak termasuk bahasa Jepun, lihat [butiran pengujian lengkap](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md).
