# Cómo contribuir a CodeAtlas

Gracias por ayudar. Las reglas son las mismas tanto si escribes el código a mano como con una herramienta de IA. También disponible [en inglés](../CONTRIBUTING.md).

## Lo que más ayuda

- Un **archivo pequeño que CodeAtlas analice mal**: un enlace que falta, uno incorrecto o un cierre inesperado. Envía el archivo (o las pocas líneas que lo reproducen), qué esperabas y qué viste. Comparte solo código que tengas derecho a publicar.
- Correcciones con su prueba.
- Probarlo donde no se ha probado: Windows y distribuciones de Linux distintas de Debian 13.

Abre un issue antes de un cambio grande, como un lenguaje o una vista nueva, para no trabajar en balde.

## Preparación

Necesitas Rust estable ([rustup](https://rustup.rs)) y un compilador de C/C++ (ver [Build from source](../README.md#build-from-source)).

```sh
cargo run --release
cargo test --test graph_tests   # una sola batería, mientras trabajas
```

[`OVERVIEW.es.md`](OVERVIEW.es.md) explica qué hace cada archivo y [`PROJECT_STATUS.md`](../PROJECT_STATUS.md) recoge lo que se sabe que no funciona.

## Reglas

- **Nunca ejecutes el código analizado.**
- **Nunca inventes una relación.** Si la evidencia estática no la demuestra, márcala como parcial o sin resolver y di por qué (`Why` en `src/models/relationship.rs`).
- La aplicación es solo Rust; JavaScript, Python y C++ son datos de entrada.
- `analyzer`, `models`, `graph` y `services` no dependen de la interfaz.
- Recorre los árboles sintácticos de forma iterativa, para que una entrada muy anidada no desborde la pila.
- El texto que ve el usuario pasa por `tr` o `trf!`, en inglés y en español.
- Una dependencia nueva necesita una razón técnica clara.
- Haz cambios acotados. No mezcles una corrección con reformateos o refactorizaciones ajenas.

## Pruebas

Un cambio en el análisis necesita una prueba. Para la resolución de llamadas, añade un caso en [`tests/corpus`](../tests/corpus): un comentario `//>` (`#>` en Python) tras una línea nombra lo que ejecuta de verdad cada llamada, como explica el comienzo de [`tests/accuracy_tests.rs`](../tests/accuracy_tests.rs). Escribe la verdad, aunque el analizador no llegue. Un enlace incorrecto marcado como resuelto hace fallar la compilación.

En los cambios de interfaz, abre la aplicación y pruébalos. Que compile no basta.

## Antes de un pull request

```sh
cargo fmt
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

La integración continua ejecuta esto y una compilación de release en Linux y Windows.

En la descripción, di qué cambia, por qué, **cómo lo comprobaste** y, si usaste IA, **qué herramienta y para qué** (obligatorio). Indica lo que no pudiste probar. Añade una captura si el cambio se ve. Actualiza el README o `PROJECT_STATUS.md` si cambia el comportamiento o los límites. El código, los comentarios y el README van en inglés.

## Si usas una IA

La ayuda de una IA es bienvenida, pero **es obligatorio decir que la usaste**. Todo pull request o issue hecho total o parcialmente con IA, ya sea código, pruebas, documentación, traducciones o la propia descripción, tiene que declararlo, indicando la herramienta y qué hizo. Las contribuciones que lo oculten pueden cerrarse.

La contribución sigue siendo tuya:

- Lee y entiende cada línea antes de enviarla, y sé capaz de responder preguntas sobre ella.
- Ejecuta tú los comandos y la aplicación, o haz que la herramienta los ejecute y lee la salida real. Nunca informes de una prueba, plataforma o captura que no haya existido.
- Comprueba que las API, las bibliotecas y las reglas del lenguaje que menciona existen y funcionan como dice.
- Vigila los excesos habituales: funciones que nadie pidió, archivos reescritos enteros, dependencias nuevas, pruebas que solo repiten la implementación o una prueba debilitada para que pase.
- No pegues en la herramienta código privado, secretos ni datos personales, y aporta solo código que puedas licenciar como Apache 2.0.

Indica a tu herramienta que lea [`AGENTS.md`](../AGENTS.md), con los comandos, la estructura y las reglas en breve. [`CLAUDE.md`](../CLAUDE.md) es la especificación completa. La hoja de ruta de `AGENTS.md` son propuestas: acuerda una fase en un issue antes de trabajar en ella.

## Licencia

Las contribuciones se publican bajo la [licencia Apache 2.0](../LICENSE), con los créditos en [NOTICE](../NOTICE).
