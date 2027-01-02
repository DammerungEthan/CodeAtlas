# Cómo usar CodeAtlas y cómo leer lo que muestra

[Read in English](GUIDE.md)

CodeAtlas lee un archivo de código y dibuja cómo se relacionan sus funciones. Nunca ejecuta el código: todo sale de leerlo, así que muestra lo que **está escrito**, no lo que ocurre al ejecutarlo.

## 1. Primeros pasos

1. Pulsa **Abrir archivo…** o arrastra un archivo a la ventana (arrastrar no funciona en Wayland).
2. Lenguajes: JavaScript (`.js`, `.mjs`, `.cjs`), Python (`.py`) y C++ (`.cpp`, `.cc`, `.cxx`, `.hpp`, `.h` y similares). Cualquier otra extensión se lee como JavaScript.
3. A la izquierda está el código, a la derecha el grafo y abajo el inspector.

Si guardas el archivo en otro programa, CodeAtlas avisa y puedes recargarlo.

## 2. Cómo leer el grafo

Cada **bloque** es una función y cada **línea** es una relación. La flecha indica la dirección. En el grafo 2D, quien llama queda a la izquierda y lo llamado a la derecha.

![Una función seleccionada con sus vecinos resaltados](images/inspector.png)

### Colores de los bloques

| Color | Significa |
| --- | --- |
| Azul | Función |
| Morado | Método (de una clase u objeto) |
| Verde | `(nivel superior)`: código fuera de cualquier función |
| Ocre | Macro de C++ |
| Gris | Externa: no se pudo asociar a una función del archivo (una biblioteca, un global, algo dinámico) |

Un mismo nombre puede aparecer en varios bloques grises cuando no hay forma de saber si son la misma cosa.

### Colores de las líneas

| Línea | La flecha va | Significa |
| --- | --- | --- |
| Azul: llamada | De quien llama a la llamada | `a` llama a `b` |
| Naranja: datos | De donde sale el valor a quien lo recibe | El resultado de `b`, o un parámetro de `a`, se pasa como argumento a `c` |
| Verde: retorno | De la función llamada a quien la llamó | `b` devuelve un valor y `a` lo usa |

Ejemplo:

```js
function principal() {
  const datos = obtener();   // llamada principal → obtener; retorno obtener → principal
  mostrar(datos);            // llamada principal → mostrar; datos obtener → mostrar
}
```

Varias llamadas entre las mismas dos funciones se dibujan como una sola línea. Una línea que vuelve al mismo bloque es recursión.

### Línea continua o discontinua

- **Continua:** al menos una de las relaciones que agrupa está **resuelta**.
- **Discontinua:** ninguna es segura. No es un error del programa; es que leyendo el código no basta.

El inspector detalla cada relación con su nivel:

| Nivel | Significa | Ejemplo |
| --- | --- | --- |
| resuelta | Hay evidencia directa en el código | Llamar a una función definida una sola vez |
| parcial | Es el destino probable, pero al ejecutar podría ser otro | Un método virtual, una función reasignada, un valor que depende de un `if` |
| sin resolver | No se sabe a qué apunta | Una función de una biblioteca o `objeto[nombre]()` |

Que **no haya línea** tampoco demuestra que no exista relación: hay casos que el análisis no ve (ver el apartado 7).

### Al seleccionar un bloque

Con un clic:

- El bloque elegido tiene borde blanco (oscuro en el tema claro).
- Borde **morado**: bloques que llegan hasta él.
- Borde **turquesa**: bloques a los que él llega.
- Si un vecino va en los dos sentidos, se muestra en morado.
- Todo lo demás se atenúa, y el código marca sus líneas.

## 3. Moverse por las vistas

| Vista | Acciones |
| --- | --- |
| Grafo 2D | Arrastrar el fondo para desplazar, la rueda para acercar, arrastrar un bloque para moverlo |
| Grafo 3D | Arrastrar para girar; botón derecho o Mayús + arrastrar para desplazar; rueda para acercar |
| Funciones | Lista y tarjetas de todas las funciones; cada una tiene su página |

Con doble clic en un bloque se abre su página.

En **3D** la profundidad de las llamadas avanza a lo largo de un eje y lo lejano se ve más tenue. La posición no añade información nueva: sirve para separar los cruces. **Ángulo**, **Frente** y **Arriba** fijan la vista.

![El grafo en perspectiva](images/graph3d.png)

La **página de una función** muestra a la izquierda quién llega a ella («Viene de»), a la derecha adónde va («Va a»), sus datos y solo su código.

![La página de una función](images/function.png)

### Barra superior

- **Ajustar grafo** encuadra todo; **Restablecer vista** devuelve los bloques a su sitio.
- **Centrar selección** (tecla F) va al bloque elegido y sus vecinos.
- **Buscar nodo** (Ctrl+F) encuentra una función por nombre.
- **Llamadas, Datos, Retornos, Externos** muestran u ocultan cada cosa. Con archivos grandes, deja solo las llamadas para entender la estructura.
- **Recargar** (F5) vuelve a leer el archivo.

## 4. El inspector

Al seleccionar un bloque muestra:

- **Parámetros**, y en qué líneas se usa cada uno.
- **Devuelve**: la expresión de cada `return` tal como está escrita, no su valor al ejecutar.
- **Llamadas y datos** entrantes y salientes, y los retornos.

Una relación que no está resuelta explica debajo **por qué**, con un botón a la línea que lo demuestra cuando la hay.

El botón **Impacto** sustituye las listas por todo lo que puede llegar al nodo seleccionado mediante llamadas, directa o indirectamente, ordenado por distancia. Quienes solo llegan por una llamada parcial o sin resolver aparecen aparte, y en el grafo tienen borde ámbar.

**Camino desde aquí**: púlsalo y haz clic en otra función para ver, llamada a llamada, la cadena más corta entre las dos. Se prefieren las llamadas resueltas. Si solo existe el camino inverso, lo dice.

**seguir**, junto a un parámetro o a Devuelve, ilumina por dónde viaja ese valor: a qué parámetros entra y a quién vuelve. Cuando no se puede saber qué parámetro lo recibe (función externa, argumento con `...`, desestructuración) indica que no se sigue más allá.

**Orden de lectura** recorre las funciones del archivo con Anterior y Siguiente: primero las hojas o primero quien llama.

Los botones `L12` llevan a la línea 12. Los nombres en azul seleccionan esa función.

## 5. Avisos

- **Errores de sintaxis:** se listan sobre el grafo. El resto se analiza, pero ninguna llamada se marca como resuelta, porque un error puede ocultar algo.
- **parcial: errores de sintaxis:** esa función está afectada y sus datos pueden estar incompletos.
- **cabeceras: N** (C++): cuántos `#include "..."` locales se leyeron.
- **cabeceras no encontradas:** esos archivos faltan; algunas llamadas quedarán sin resolver.

## 6. Ajustes

La ventana (**Ajustes** o `Ctrl` + `,`) tiene cinco secciones:

- **Apariencia:** idioma, tema (oscuro, claro o el del sistema), color de acento, tamaño de la interfaz y colores aptos para daltonismo.
- **Grafo:** espacio entre nodos, grosor y forma de las líneas, cuánto se ve lo no relacionado, velocidad de la rueda, leyenda, cuadrícula 3D y con qué vista y relaciones se abre un archivo.
- **Código:** números de línea.
- **Archivos:** aviso de cambios, archivos recientes, reabrir el último al iniciar y tamaño máximo (8 MB de entrada).
- **Atajos:** la lista de teclas y gestos.

## 7. Qué no ve el análisis

- Muestra un archivo a la vez. No sigue los `import`. En C++ lee solo las declaraciones de las cabeceras locales.
- No sabe qué ocurre al ejecutar: valores, condiciones, cuántas veces se repite algo.
- No sigue valores transformados (`a() + 1`, `datos.items`) ni el contenido de listas u objetos.
- En C++ no hay un preprocesador completo.

La lista completa está en [Known limitations](../README.md#known-limitations).

## 8. Cómo funciona por dentro

```text
archivo → lectura → árbol sintáctico (Tree-sitter) → funciones, llamadas y datos → grafo (petgraph) → dibujo (egui)
```

El archivo se analiza una sola vez, al abrirlo. La descripción de cada módulo está en [OVERVIEW.es.md](OVERVIEW.es.md).
