# mcut_bench

Instrument de evaluare benchmark independent care, în aceleași condiții de corpus și optimizări de compilare, compară pe orizontală [mcut](https://atomgit.com/anydb/alg-text/tree/main/mcut) cu bibliotecile de tokenizare Rust mainstream ([jieba-rs](https://docs.rs/jieba-rs), [charabia](https://docs.rs/charabia), [unicode-segmentation](https://docs.rs/unicode-segmentation)) sub aspectul debiterului, al memoriei de heap la pornirea rece și al ocupării RSS a procesului.

Acest instrument este utilizat exclusiv pentru evaluarea locală și colectarea de date, ne fiind publicat extern.

## Mod de rulare

```bash
# Rulează evaluarea memoriei și a debiterului a subproceselor independente pentru toate motoarele
cargo run --profile bench -p mcut_bench

# Generează rezultatele colectate în format JSON pentru consumul de către diagramele SVG și generatorul de documente
cargo run --profile bench -p mcut_bench -- --json data/local.json

# Generează diagramele SVG comparative și le inserează în documentul de evaluare în chineză și engleză
./bench/bench.js --local

# Afișează rezultatele tokenizării Precise / Search pentru propoziții de test comune în chineză simplificată, tradițională și amestecată
cargo run --profile bench -p mcut_bench -- --sample
```

## Designul evaluării

- Izolarea proceselor: modul de control principal implicat derivă un subproces independent `--worker <engine>` pentru fiecare motor, pentru a evita contaminarea reciprocă a memoriei de heap și a `Max RSS` de către cache-urile statice interne sau dicționarele deja încărcate ale diferitelor biblioteci.
- Statisticile de memorie: printr-un `#[global_allocator]` personalizat cu numărătoare atomice se înregistrează în timp real octeții de heap activi, vârful heap-ului și numărul de alocări, iar prin `libc::getrusage` se colectează setul de rezidență efectiv la nivelul maxim al sistemului (`Max RSS`).
- Acoperirea scenariilor: se compară simultan `mcut-stream` (lexicon mare implicit), `mcut-sm` (lexicon mic), `mcut-zh` cu liniile de bază mainstream, acoperind propozițiile scurte în chineză simplificată (`zh_short`), documentele lungi în chineză simplificată (`zh_doc`), documentele lungi în chineză tradițională (`zht_doc`), modul de căutare în chineză (`zh_search`), documentele lungi în japoneză (`ja_doc`), documentele lungi în thailandeză (`th_doc`) și documentele lungi mixte în șapte limbi (`mixed_doc`).
- Intervalul de comparație: `charabia` are activate `chinese,thai,hebrew,greek,vietnamese,khmer,german-segmentation,turkish,swedish-recomposition` în cadrul limitărilor offline disponibile (fără a include funcțiile `japanese` și `korean`, care necesită descărcarea online a dicționarelor mari în timpul compilării).
