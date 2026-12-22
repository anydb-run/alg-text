![mcut va yetakchi Rust tokenizatsiya kutubxonalarining xotira sarfi hamda ko‘p tilli o‘tkazuvchanligi taqqoslanishi](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Amaliy o'lchangan platforma: **Apple M2 Max** (`darwin · arm64 · lokal o'lchash · bench profile (LTO=fat)`), har bir dvigatel alohida qo'shimcha jaronda ajratib olingan ([mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)):

| Dvigatel | Sovuq quzilish (ms) | Doimiy Live to'plam (KB) | Maksimal RSS (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | Barqaror holatdagi har bir ajratish |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 marta / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 marta / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 marta / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 marta / 662424 B |

- **Nol doimiy to'plam va nihoyatda past RSS**: `mcut-stream` / `mcut-sm` faqat `&'static [u8]` o'qish uchun sahifa mapping orqali ishlaydi, `Init Heap = 0.0 KB`, `jieba-rs` (32.5 MB to'plam) va `charabia` (44.7 MB to'plam) ga nisbatan taxminan bir tartib fizik xotira tejaydi.
- **Isshil yo'lda nol to'plam ajratish**: `cut_each` oqimli interfeysi har hujjat bo'linishida `0` marta to'plam ajratishini bajaradi; `jieba-rs` va `charabia` mos ravishda har birida `1` marta va minglab marta to'plam ajratishlarini hosil qiladi.
- **Soddalashtirilgan, an'anaviy xitoycha hamda ko'p tilli to'liq qamrov**: `mcut-stream` va `mcut-sm` oddiy xitoycha, an'anaviy xitoycha, yapon, tay va yetti til aralash matnini aslida qo'llab-quvvatlaydi; `charabia` oflayn standart xususiyatida yapon tilini o'z ichiga olmaydi, batafsil ma'lumot uchun [to'liq baholash tafsiloti](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md) ga qarang.
