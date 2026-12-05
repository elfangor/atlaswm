+++
title = "Receta: estilo niri"
description = "Una sola fila de columnas que se desplaza en X: atlaswm al estilo de niri, pero en 2D. La tira horizontal desplazable, con la segunda dimensión disponible cuando la necesites."
weight = 60

[extra]
family = "learn"
+++

[niri](https://github.com/niri-wm/niri) sacó el tilado de la rejilla fija de
espacios de trabajo: las ventanas están en una **tira horizontal** de columnas
sin fin, y te desplazas a lo largo de ella. atlaswm hace lo mismo, y además la
tira es una fila dentro de un plano 2D. Si usas el plano como la tira de niri, el
manejo es el de niri, y el eje vertical sigue ahí para cuando lo necesites.

## Cómo se siente

Las ventanas que lanzas se abren en columnas que avanzan hacia la derecha. Al
mover el foco a izquierda o derecha, la vista se desplaza para que la columna
enfocada siga visible; no hay ningún «borde de pantalla» en el que la disposición
se detenga. Cada trabajo nuevo alarga la tira. Cuando una columna se llena,
apilas ventanas en ella (el eje vertical), pero el movimiento habitual es
horizontal, a lo largo de una larga secuencia de columnas.

## Las primitivas de atlaswm que usa

- **Un plano** usado como una sola fila: columnas a lo ancho y desplazamiento en
  X.
- **El foco desplaza la vista**: al mover el foco a una columna fuera de
  pantalla, la vista se desplaza hasta ella. Viene integrado y no requiere
  configuración.
- **Desplazamiento en X** para moverte libremente sin mover el foco.
- **Presets de ancho de columna** (`column-width-cycle`) para fijar el ancho de
  columna como en niri.

## Config

Copia esto en `~/.config/atlaswm/config.kdl`. Conserva todos los valores por
defecto y solo refuerza el flujo horizontal con atajos explícitos y cómodos:

```kdl
// Lanza en una nueva columna a la derecha; apila en vertical solo cuando lo pidas.
binds {
    "Mod+Return" "terminal-spawn"
    "Mod+Shift+Return" "terminal-spawn:below"

    // Mueve el foco a lo largo de la tira (la vista se desplaza para seguirlo).
    "Mod+h" "window-focus:left"
    "Mod+l" "window-focus:right"
    "Mod+k" "window-focus:up"
    "Mod+j" "window-focus:down"

    // Lleva la ventana enfocada a lo largo de la tira.
    "Mod+Shift+h" "window-move:left"
    "Mod+Shift+l" "window-move:right"

    // Desplaza la tira libremente sin mover el foco.
    "Mod+Ctrl+h" "view-pan:left"
    "Mod+Ctrl+l" "view-pan:right"

    // Ancho de columna estilo niri: cicla por los presets.
    "Mod+s" "column-width-cycle"
    "Mod+Shift+s" "column-width-cycle-back"

    // Ajusta una columna a una fracción de la pantalla.
    "Mod+u" "column-width-set:1/3"
    "Mod+i" "column-width-set:2/3"
    "Mod+Shift+f" "column-width-set:1"
}
```

{{ clip(name="recipe-niri", alt="El foco avanza a la derecha por una fila de columnas, una columna cambia de ancho y una ventana se mueve a la izquierda.") }}

## Cuándo usarla

- Ya te organizas con la tira desplazable de niri y la quieres en un compositor
  Wayland basado en Smithay.
- Prefieres *un espacio de trabajo largo* a muchos pequeños: amplías hacia la
  derecha en lugar de cambiar de espacio.
- Quieres tener a mano la segunda dimensión (empujar una ventana más allá del
  borde superior o inferior crea una fila) sin tener que usarla.

## Combínala

Puedes quedarte en una dimensión o ir más allá: apilar ventanas en vertical
cuando una columna se llene, añadir algunos [planos](@/docs/concepts.es.md#planos)
para el espacio de trabajo ocasional de «otro contexto», o alejar el zoom
(`Mod+z`) hasta ver toda la tira con el plano ajustado. Consulta también las
otras recetas ([estilo driftwm](@/docs/recipe-driftwm-like.es.md),
[estilo i3/sway](@/docs/recipe-i3-sway-like.es.md),
[centro espacial y satélites](@/docs/recipe-spatial-hub.es.md)) o
[construye la tuya](@/docs/concepts.es.md).
