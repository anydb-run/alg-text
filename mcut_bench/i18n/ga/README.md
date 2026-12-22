# mcut_bench

Uirlis bhianmharc neamhspleách a dhéanann comparáid thrasach idir [mcut](https://atomgit.com/anydb/alg-text/tree/main/mcut) agus léibhrlanna ghearrtha foci Rust is coitianta ([jieba-rs](https://docs.rs/jieba-rs), [charabia](https://docs.rs/charabia), [unicode-segmentation](https://docs.rs/unicode-segmentation)) i gcoirpe agus i n-airíonna optamaithe compailéadaithe chomhionanna: torthúlacht, cuimhne stoic ar thosú fuar, agus líonraí RSS próisis.

Níl an uirlis seo le haghaidh bíanmharcáil agus bailiú sonraí áitiúla ach amháin; ní chuirtear ar fáil í go poiblí.

## Modh rith

```bash
# Rith bíanmharc cuimhne agus torthúlachta gach inneoil i bpróisis áirithe ar leith
cargo run --profile bench -p mcut_bench

# Aschur torann bailíochta JSON le haghaidh léaráidí SVG agus gnéithe cruthaithe doiciméid a chaitheamh
cargo run --profile bench -p mcut_bench -- --json data/local.json

# Cruthaigh léaráidí SVG comparáideacha agus scríobh isteach i ndoiciméad bíanmharcáil Siniúsach/Béarla
./bench/bench.js --local

# Priontaigh toranna ghearrtha foci Precise / Search do sheantais tástála coitianta Siniús shimplí, Siniús casta agus meascáin
cargo run --profile bench -p mcut_bench -- --sample
```

## Dearadh bíanmharcáil

- Scagadh próisis: I gcomhcheangal réamhshocraithe an riaróir, foirmítear próis áirithe ar leith do gach inneall (`--worker <engine>`), chun anailís dhinimiciúil idir cachaithe statacha inmharthanna nó focalra lódáilte agus cuimhne stoic agus `Max RSS` a sheachaint.
- Stadach cuimhne: Tríd an gcomhaireamh atomach ar an `#[global_allocator]` dílse, tascann sé go fíor-am bithéid stoic beo, barr stoic agus líon adhmánna; agus tríd `libc::getrusage` bailíonn sé ardleibhéal an charraigh chónaithe an chórais (`Max RSS`).
- Clúdach sainseachtaí: Ag an am céanna, déanann sé comparáid idir `mcut-stream` (focalra mór réamhshocraithe), `mcut-sm` (focalra beag), `mcut-zh` agus bunlíneanna is coitianta; clúdaíonn sé frásaí gairide Siniús shimplí (`zh_short`), téacsanna fada Siniús shimplí (`zh_doc`), téacsanna fada Siniús casta (`zht_doc`), modh cuardaigh Siniús (`zh_search`), téacsanna fada Siopa (`ja_doc`), téacsanna fada Tai (`th_doc`) agus téacs fada meascán seacht theanga (`mixed_doc`).
- Raon comparáide: Cuirtear `chinese,thai,hebrew,greek,vietnamese,khmer,german-segmentation,turkish,swedish-recomposition` i bhfeidhm do `charabia` laistigh den raon inláimhsithe (gan na feidhmeacha `japanese` agus `korean` a chur isteach, atá ag teastáil aon nasc chun focalra mór a íoslódáil ag am compailéadaithe).
