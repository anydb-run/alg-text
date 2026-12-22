# mcut_bench

Herramienta de evaluación de referencia independiente que compara [mcut](https://atomgit.com/anydb/alg-text/tree/main/mcut) con las principales bibliotecas de segmentación de tokens en Rust ([jieba-rs](https://docs.rs/jieba-rs), [charabia](https://docs.rs/charabia), [unicode-segmentation](https://docs.rs/unicode-segmentation)) en throughput, memoria en pila en arranque en frío y ocupación RSS del proceso, bajo condiciones idénticas de corpus y optimización de compilación.

Esta herramienta está destinada únicamente a la evaluación local y la recopilación de datos; no se publica externamente.

## Modo de ejecución

```bash
# Ejecuta la evaluación de memoria y throughput en subprocesos independientes para todos los motores
cargo run --profile bench -p mcut_bench

# Genera resultados JSON para su consumo por los gráficos SVG y los generadores de documentación
cargo run --profile bench -p mcut_bench -- --json data/local.json

# Genera gráficos SVG comparativos y los escribe en la documentación de evaluación en chino e inglés
./bench/bench.js --local

# Imprime los resultados de segmentación Precise / Search para oraciones de prueba en chino simplificado, chino tradicional y mezclas
cargo run --profile bench -p mcut_bench -- --sample
```

## Diseño de la evaluación

- Aislamiento de procesos: el modo de control predeterminado deriva un subproceso independiente `--worker <engine>` para cada motor, evitando que las cachés estáticas internas o los diccionarios ya cargados de las distintas bibliotecas se contaminen entre sí en cuanto a memoria en pila y `Max RSS`.
- Estadísticas de memoria: mediante un contador atómico en `#[global_allocator]` personalizado se registra en tiempo real los bytes vivos en pila, el pico de pila y el número de asignaciones, y se recopila el conjunto residente de alta marca real del sistema (`Max RSS`) a través de `libc::getrusage`.
- Cobertura de escenarios: compara simultáneamente `mcut-stream` (glosario grande predeterminado), `mcut-sm` (glosario pequeño), `mcut-zh` y las líneas de base principales, cubriendo frases cortas en chino simplificado (`zh_short`), textos largos en chino simplificado (`zh_doc`), textos largos en chino tradicional (`zht_doc`), modo de búsqueda en chino (`zh_search`), textos largos en japonés (`ja_doc`), textos largos en tailandés (`th_doc`) y textos largos mezclados de siete idiomas (`mixed_doc`).
- Ámbito de comparación: `charabia` habilita `chinese,thai,hebrew,greek,vietnamese,khmer,german-segmentation,turkish,swedish-recomposition` dentro del rango disponible en modo sin conexión (no incluye las funciones `japanese` y `korean`, que requieren descargar diccionarios de gran tamaño durante la compilación).
