# mcut_bench

Strumento di benchmarking autonomo: confronta in modo trasversale [mcut](https://atomgit.com/anydb/alg-text/tree/main/mcut) con le principali librerie di tokenizzazione Rust ([jieba-rs](https://docs.rs/jieba-rs), [charabia](https://docs.rs/charabia), [unicode-segmentation](https://docs.rs/unicode-segmentation)) per throughput, memoria heap al cold start e occupazione RSS del processo, a parità di corpus e criteri di ottimizzazione della compilazione.

Lo strumento è destinato esclusivamente alla valutazione locale e alla raccolta dati; non viene rilasciato pubblicamente.

## Modalità di esecuzione

```bash
# Esecuzione della valutazione di memoria e throughput in sottoprocessi isolati per tutti i motori
cargo run --profile bench -p mcut_bench

# Esportazione dei risultati in JSON per la generazione di grafici SVG e documentazione
cargo run --profile bench -p mcut_bench -- --json data/local.json

# Generazione di grafici SVG comparativi e scrittura della documentazione di valutazione in cinese e inglese
./bench/bench.js --local

# Stampa dei risultati di tokenizzazione Precise / Search per frasi di test comuni in cinese semplificato, tradizionale e misto
cargo run --profile bench -p mcut_bench -- --sample
```

## Design della valutazione

- Isolamento dei processi: la modalità principale predefinita deriva un sottoprocesso `--worker <engine>` indipendente per ogni motore, evitando che le cache statiche interne o i lessici già caricati delle diverse librerie si contaminino a vicenda nella memoria heap e nel `Max RSS`.
- Statistiche di memoria: mediante un contatore atomico su un `#[global_allocator]` personalizzato si tracciano in tempo reale i byte heap vivi, il picco heap e il numero di allocazioni; tramite `libc::getrusage` si rileva l'insieme residente effettivo ad alta quota del sistema (`Max RSS`).
- Copertura degli scenari: confronto simultaneo di `mcut-stream` (dizionario esteso predefinito), `mcut-sm` (dizionario ridotto), `mcut-zh` e delle baseline di riferimento, su frasi brevi in cinese semplificato (`zh_short`), testi lunghi in cinese semplificato (`zh_doc`), testi lunghi in cinese tradizionale (`zht_doc`), modalità di ricerca in cinese (`zh_search`), testi lunghi in giapponese (`ja_doc`), testi lunghi in tailandese (`th_doc`) e testo misto lungo in sette lingue (`mixed_doc`).
- Ambito del confronto: per `charabia` sono abilitati i moduli offline `chinese,thai,hebrew,greek,vietnamese,khmer,german-segmentation,turkish,swedish-recomposition` (esclusi i feature `japanese` e `korean`, che richiedono il download di dizionari estesi in fase di build).
