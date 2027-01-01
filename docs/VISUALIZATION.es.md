# Visualización: análisis y diseño (0.2.0)

[English version](VISUALIZATION.md)

## Problema

La vista 2D por columnas muestra bien la jerarquía de llamadas, pero en archivos medianos las aristas se amontonan entre dos columnas vecinas, y para entender **una** función hay que buscarla y seguir líneas por toda la pantalla. De ahí dos añadidos: una vista 3D, que da una dimensión más para separar los nodos, y una vista por función, que muestra solo lo que la afecta.

## Modo 3D

### Opciones consideradas

| Opción | A favor | En contra |
| --- | --- | --- |
| Motor o biblioteca 3D | Iluminación, mallas | Dependencias grandes para dibujar cajas y líneas |
| `wgpu` con shaders propios | Aprovecha la GPU | Mucho código; el texto habría que resolverlo aparte |
| **Proyección en CPU con `egui::Painter`** | Sin dependencias nuevas, mismo estilo que la 2D, fácil de probar | Rinde menos con miles de aristas |

Se eligió la tercera: el grafo solo necesita rectángulos, líneas y texto.

### Cómo funciona

- **Disposición** (`graph/space.rs`): el eje x es la profundidad de llamada, como en 2D. Los nodos de cada profundidad se reparten en un disco (espiral del ángulo áureo) en el plano y–z. Es determinista.
- **Cámara**: orbita alrededor de un punto (giro, inclinación, distancia). La perspectiva es una división por la profundidad; lo que queda detrás de la cámara se descarta. "Fit graph" calcula la distancia exacta para que todo entre.
- **Dibujo** (`graph/renderer/space.rs`): de atrás hacia delante (algoritmo del pintor). Los nodos miran siempre al espectador, lo lejano se atenúa y un suelo cuadriculado da referencia de profundidad. Con un nodo seleccionado, él y sus vecinos se dibujan encima de todo.
- **Controles**: arrastrar gira; botón derecho o Shift desplaza; la rueda acerca; arrastrar un nodo lo mueve; doble clic abre su página. Sin animaciones automáticas.

## Vista por función

(`ui/function_view.rs`)

- Lista con buscador y galería de tarjetas con firma, líneas y cuántas funciones la llaman y cuántas llama.
- Página por función: diagrama de vecinos (de dónde viene y a dónde va), parámetros, retornos, relaciones y **solo su código**.
- Todo es navegable: clic en un vecino abre su página.
- El diagrama dibuja hasta 8 vecinos por lado; las tablas listan todos.

## Pruebas y resultados

- Pruebas unitarias de la cámara y la disposición (que "Fit" no deje nada fuera, que lo lejano se vea menor, que desplazar siga al puntero).
- Fotogramas sin ventana: clic y doble clic sobre nodos en 2D y 3D, grafo vacío o filtrado, y todas las páginas de función de varios archivos.
- Revisión visual en una pantalla virtual con `examples/library.js`.

Tiempo por fotograma en release (un equipo de desarrollo, sin contar la GPU) con un archivo sintético de funciones encadenadas:

| Vista | 200 funciones | 2000 funciones |
| --- | --- | --- |
| 2D | 3 ms | 11 ms |
| 3D | 12 ms | 75 ms |
| Galería | < 1 ms | 1 ms |
| Función con más conexiones | 5 ms | 48 ms |

Se repite con `cargo test --release --bin codeatlas timing -- --ignored --nocapture`.

La medición destapó un fallo anterior: la vista 2D tardaba 1,5 s con 2000 funciones porque cada arista discontinua muy larga generaba miles de guiones. Ahora el número de guiones por arista está limitado.

## Límites y mejoras posibles

- En 3D los nodos se tapan según el ángulo; se resuelve girando o seleccionando.
- La 3D va poco fluida con miles de funciones.
- Sin minimizar cruces de aristas en ninguna vista.
- Ideas para más adelante: agrupar por clase u objeto, ocultar lo que esté a más de N saltos de la selección y exportar el grafo como imagen.
