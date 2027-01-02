# CodeAtlas: el proyecto y sus archivos

[English version](OVERVIEW.md)

## Qué es

CodeAtlas es una aplicación de escritorio escrita en Rust que ayuda a entender un archivo JavaScript, Python o C++. Lo lee y dibuja un grafo: cada función es un nodo, y las líneas muestran quién llama a quién, qué valores pasan de una función a otra y qué devuelve cada una.

El análisis es **estático**: se lee el código, pero nunca se ejecuta.

## Cómo funciona

```text
archivo .js, .py o .cpp
   │  services/file_loader   lee el texto
   ▼
analyzer/                    construye el árbol sintáctico y extrae
   │                         funciones, llamadas y flujo de datos
   ▼
graph/builder                convierte los resultados en un grafo
   ▼
graph/layout + renderer      coloca los nodos y los dibuja
   ▼
app.rs + ui/ + editor/       ventana, código fuente e inspector
```

El archivo se analiza una sola vez, al abrirlo. En cada fotograma solo se dibuja.

Ejemplo:

```js
const data = getData();
const result = calculate(data);
display(result);
```

CodeAtlas ve tres llamadas, que el resultado de `getData` llega a `calculate` mediante `data`, y que el de `calculate` llega a `display` mediante `result`.

## Conceptos

| Concepto | Significado |
| --- | --- |
| Nodo | Una función, un método, el código de nivel superior o una llamada externa |
| Llamada (azul) | Una función llama a otra |
| Flujo de datos (naranja) | Un valor pasa de una función a otra |
| Retorno (verde) | El resultado vuelve a quien llamó y se usa |
| `resolved` | Hay evidencia directa en el código |
| `partial` | Es probable, pero podría cambiar al ejecutarse |
| `unresolved` | Es externo o no se puede saber |

La regla principal es no inventar conexiones: ante la duda, la relación se marca como parcial o sin resolver.

## Archivos

### Raíz

| Archivo | Función |
| --- | --- |
| `Cargo.toml` | Nombre del proyecto, versión y dependencias |
| `Cargo.lock` | Versiones exactas de las dependencias, para compilar siempre igual |
| `README.md` | Presentación, instalación y límites |
| `LICENSE` | Licencia Apache 2.0 |
| `NOTICE` | Créditos que deben conservar las redistribuciones |
| `CLAUDE.md` | Especificación del proyecto |
| `AGENTS.md` | Guía breve para agentes de código |
| `CONTRIBUTING.md`, `docs/CONTRIBUTING.es.md` | Guía para quien contribuye, con o sin IA |
| `PROJECT_STATUS.md` | Estado actual, limitaciones y verificaciones |
| `.gitignore` | Archivos que git no guarda |
| `.gitattributes` | Fuerza finales de línea iguales en Linux y Windows |
| `.github/workflows/ci.yml` | Compila y prueba en Linux y Windows con GitHub Actions |
| `.github/workflows/release.yml` | Al subir una etiqueta `v*`, genera los ejecutables y publica el release |
| `packaging/linux/build-appimage.sh` | Empaqueta el ejecutable como AppImage |
| `packaging/linux/codeatlas.desktop` | Entrada del menú de aplicaciones |
| `packaging/linux/codeatlas.svg` | Icono |

### `src/`: arranque y estado

| Archivo | Función |
| --- | --- |
| `main.rs` | Punto de entrada: crea la ventana |
| `lib.rs` | Expone el analizador, el grafo, los modelos y los servicios |
| `i18n.rs` | Idioma de la interfaz (inglés y español) |
| `app.rs` | Estado de la aplicación, reparto de paneles, apertura de archivos y navegación |

### `src/analyzer/`: análisis del código

| Archivo | Función |
| --- | --- |
| `mod.rs` | Define lo que el módulo ofrece |
| `parser.rs` | Usa Tree-sitter, recorre el árbol y registra errores de sintaxis |
| `frontend.rs` | Lo que cada lenguaje debe aportar al análisis común |
| `functions.rs` | Reconoce funciones y métodos; obtiene nombre y parámetros |
| `calls.rs` | Lleva la cuenta de los ámbitos y decide a qué función apunta cada llamada |
| `calls/follow.rs` | Variables con funciones, objetos creados y herencia |
| `calls/javascript.rs` | Ámbitos y llamadas de JavaScript |
| `python.rs` | Funciones y parámetros de Python |
| `calls/python.rs` | Ámbitos y llamadas de Python |
| `cpp.rs` | Funciones, declaradores y parámetros de C++ |
| `calls/cpp.rs` | Ámbitos, declaraciones y llamadas de C++ |
| `data_flow.rs` | Sigue valores por variables y parámetros; resume los `return` |
| `source_location.rs` | Posición (línea y columna) de un elemento |

### `src/models/`: tipos de datos

| Archivo | Función |
| --- | --- |
| `mod.rs` | Reúne los tipos |
| `function_info.rs` | Datos de una función: tipo, parámetros, retornos |
| `relationship.rs` | Llamadas, flujos de valores y nivel de confianza |

### `src/graph/`: el grafo

| Archivo | Función |
| --- | --- |
| `mod.rs` | Define lo que el módulo ofrece |
| `model.rs` | Tipos de nodo y de conexión, sobre `petgraph` |
| `builder.rs` | Construye el grafo a partir del análisis |
| `layout.rs` | Coloca los nodos en columnas, de quien llama a quien es llamado |
| `renderer.rs` | Dibuja el grafo y gestiona zoom, arrastre y selección |
| `renderer/space.rs` | Dibuja el grafo en perspectiva |
| `space.rs` | Disposición 3D y cámara |
| `neighborhood.rs` | Vecinos directos de un nodo |
| `impact.rs` | Todo lo que puede llegar a un nodo mediante llamadas |
| `path.rs` | Cadena de llamadas más corta entre dos funciones |
| `value.rs` | Por dónde viaja un parámetro o un resultado |
| `order.rs` | Orden de lectura de las funciones |
| `trail.rs` | Lo que el grafo ilumina como respuesta |

### `src/services/`: acceso al sistema

| Archivo | Función |
| --- | --- |
| `mod.rs` | Declara los servicios |
| `file_loader.rs` | Lee el archivo y explica los errores (no existe, no es UTF-8, etc.) |
| `recent.rs` | Lista de archivos recientes |
| `background.rs` | Ejecuta el análisis en otro hilo |
| `settings.rs` | Guarda y lee los ajustes |

### `src/editor/`: vista del código

| Archivo | Función |
| --- | --- |
| `mod.rs` | Declara el módulo |
| `syntax.rs` | Resaltado de sintaxis con `syntect` |
| `source_view.rs` | Lista el código, marca líneas y se desplaza hasta ellas |

### `src/ui/`: interfaz

| Archivo | Función |
| --- | --- |
| `mod.rs` | Declara los paneles |
| `toolbar.rs` | Barra superior: abrir, recargar, modo de vista, controles del grafo, búsqueda y filtros |
| `zoom.rs` | Botones - y + de cada panel |
| `sidebar.rs` | Panel izquierdo con el código |
| `graph_panel.rs` | Panel central: grafo y avisos de sintaxis |
| `inspector.rs` | Panel inferior con los detalles del nodo seleccionado |
| `ask.rs` | Paneles de camino, valor seguido y orden de lectura |
| `function_view.rs` | Lista, galería y página de cada función |
| `theme.rs` | Tema oscuro |
| `about.rs` | Ventana «Acerca de» |
| `welcome.rs` | Pantalla de bienvenida |
| `settings.rs` | Ventana de ajustes |

### `tests/`: pruebas

| Archivo | Función |
| --- | --- |
| `python_tests.rs` | Análisis de Python |
| `cpp_tests.rs` | Análisis de C++ |
| `fixtures/example.cpp` | Ejemplo de C++ |
| `parser_tests.rs` | Funciones, parámetros, posiciones y carga de archivos |
| `ask_tests.rs` | Por qué un enlace no está resuelto, impacto, caminos, valores seguidos y orden de lectura |
| `follow_tests.rs` | Cuándo seguir una variable o una clase base, y cuándo no |
| `graph_tests.rs` | Llamadas, ámbitos y disposición del grafo |
| `data_flow_tests.rs` | Flujo de datos y retornos |
| `accuracy_tests.rs` | Precisión y cobertura sobre los programas anotados de `corpus/` |
| `robustness_tests.rs` | Entradas dañadas: nada debe fallar |
| `fixtures/example.py` | Ejemplo de Python |
| `fixtures/functions.js` | Todas las formas de declarar funciones |
| `fixtures/calls.js` | Ejemplo pequeño de llamadas y datos |
| `fixtures/demo.js` | Ejemplo más completo para probar la interfaz |
| `fixtures/invalid.js` | Código con un error de sintaxis |
| `fixtures/empty.js` | Archivo vacío |
| `fixtures/bom.js` | Archivo con marca de orden de bytes |
| `fixtures/invalid_utf8.js` | Archivo que no es UTF-8 |

### `examples/`

| Archivo | Función |
| --- | --- |
| `library.js` | Programa de ejemplo para probar la aplicación |

### `docs/`

| Archivo | Función |
| --- | --- |
| `GUIDE.es.md`, `GUIDE.md` | Cómo usar la app e interpretar lo que muestra |
| `OVERVIEW.es.md` | Este documento |
| `VISUALIZATION.md`, `VISUALIZATION.es.md` | Análisis y diseño de las vistas |
| `OVERVIEW.md` | El mismo, en inglés |
| `images/*.png` | Capturas usadas en el README |
| `releases/v0.1.0.md` | Notas de la versión 0.1.0 |
| `releases/v0.1.1.md` | Notas de la versión 0.1.1 |
| `releases/v0.2.0.md` | Notas de la versión 0.2.0 |
| `releases/v0.2.1.md` | Notas de la versión 0.2.1 |
| `releases/v0.2.2.md` | Notas de la versión 0.2.2 |
| `releases/v0.3.0.md` | Notas de la versión 0.3.0 |

## Tecnologías

| Biblioteca | Para qué |
| --- | --- |
| `eframe` / `egui` | Ventana e interfaz |
| `tree-sitter` y sus gramáticas de JavaScript, Python y C++ | Analizar la sintaxis |
| `petgraph` | Estructura del grafo |
| `syntect` | Resaltado de sintaxis |
| `rfd` | Diálogo para abrir archivos |

Las limitaciones están en el [README](../README.md#known-limitations).
