![Comparación do uso de memoria e do rendemento multilingüe de mcut coas principais bibliotecas de tokenización de Rust](https://x-0.kdns.fr/cUu4kQ2cjTJAuT9r5OfB2h68jS6In2aFvkVw6sAVyUs)

Plataforma de proba: **Apple M2 Max** (`darwin · arm64 · proba local in situ · perfil de bench (LTO=fat)`), cada motor foi recollido de forma illada nun subproceso independente ([mcut_bench](https://atomgit.com/anydb/alg-text/tree/main/mcut_bench)):

| Motor | Arranque en frío (ms) | Pila en vivo residente (KB) | RSS máx. (KB) | zh_doc (MB/s) | zht_doc (MB/s) | mixed_doc (MB/s) | Asignacións por operación en estado estacionario |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `mcut-stream` | 15.22 | 0.0 | 10560 | 234.20 | 245.84 | 84.16 | 0 veces / 0 B |
| `mcut-sm` | 6.77 | 0.0 | 5760 | 255.18 | 265.73 | 82.80 | 0 veces / 0 B |
| `jieba-rs` | 52.59 | 33273.4 | 39376 | 206.29 | 171.57 | - | 1 vez / 142416 B |
| `charabia` | 106.58 | 45791.6 | 50704 | 24.75 | 26.87 | 33.12 | 2525 veces / 662424 B |

- **Cero pila residente e RSS extremadamente baixo**: `mcut-stream` / `mcut-sm` aceden só mediante un mapeo de memoria de só lectura con paxina sob demanda de `&'static [u8]`, cun `Init Heap = 0.0 KB`, aforando unha orde de magnitude de memoria física respecto a `jieba-rs` (32,5 MB de pila) e `charabia` (44,7 MB de pila).
- **Cero asignacións de pila na ruta quente**: a interface en fluxo `cut_each` realiza `0` asignacións de pila en cada segmentación de documento; `jieba-rs` e `charabia` xeran, respectivamente, `1` e máis dun mil asignacións de pila por operación.
- **Cobertura total de chin simplificado, tradicional e multilingüe**: `mcut-stream` e `mcut-sm` admiten nativamente chin simplificado, chin tradicional, xaponés, tailandés e texto mesturado en sete idiomas; `charabia`, coas características predeterminadas sen conexión, non inclúe xaponés; ver o [detalle completo da avaliación](https://atomgit.com/anydb/alg-text/blob/main/mcut/i18n/zh/bench/detail.md).
