+++
title = "Receta: estilo niri"
description = "Una fila, desplazamiento de columnas en X — atlaswm como niri, en 2D. La tira desplazable horizontal, con la segunda dimensión lista cuando la quieras."
weight = 100
+++

[niri](https://github.com/niri-wm/niri) liberó al tilador de una rejilla fija de
espacios de trabajo: las ventanas viven en una **tira horizontal** sin fin de
columnas, y te desplazas a lo largo de ella. atlaswm es eso — y algo más, porque
la tira es una fila de un plano 2D. Usa el plano como la tira de niri y obtienes
la sensación de niri; el eje vertical está ahí en cuanto lo quieras.

## Cómo se siente

Lanzas ventanas a columnas que avanzan hacia la derecha. Enfocar a izquierda o
derecha desplaza la vista para mantener la columna enfocada visible; nunca hay un
«borde de pantalla» donde la disposición se detenga. El trabajo nuevo simplemente
extiende la tira. Cuando una columna se llena, apilas ventanas en ella (el eje
vertical), pero el movimiento por defecto es horizontal: una larga secuencia
desplazable de columnas.

## Las primitivas de atlaswm que usa

- **Un plano**, usado como una sola fila — columnas a lo ancho, desplazamiento en
  X.
- **Foco que desplaza la vista** — mover el foco a una columna fuera de pantalla
  hace que la vista se desplace hacia ella (integrado; sin configuración).
- **Desplazamiento en X** para moverte libremente sin mover el foco.
- **Presets de ancho de columna** (`column-width-cycle`) para la sensación de «fijar el
  ancho de columna» de niri.

## Config

Copia y pega en `~/.config/atlaswm/config.kdl`. Esto mantiene todos los valores
por defecto y solo refuerza el flujo horizontal con atajos explícitos y
ergonómicos:

```kdl
mod "super"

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
    "Mod+p" "column-width-set:1"
}
```

<figure class="viewport-frame" style="margin:1.5rem 0">
  <figcaption class="viewport-frame__tab">GIF</figcaption>
  <div class="viewport-frame__inner">
    <div class="media-slot" role="img" aria-label="Desplazamiento horizontal estilo niri: lanzando columnas hacia la derecha y desplazando la vista por foco a lo largo de una sola fila del plano.">
      <span><b>GIF</b>desplazamiento horizontal estilo niri — lanzando columnas y desplazando por foco a lo largo de una fila.</span>
    </div>
  </div>
</figure>

## Cuándo usarla

- Ya piensas en la tira desplazable de niri y la quieres en Wayland con un núcleo
  Smithay.
- Prefieres *un espacio de trabajo largo* en lugar de muchos pequeños — extiende a
  la derecha en vez de cambiar.
- Quieres la opción de la segunda dimensión (empuja una ventana más allá del borde
  superior o inferior para iniciar una fila) sin comprometerte con ella.

## Combínala

Quédate en una dimensión, o ve a por más: apila ventanas en vertical cuando una
columna se llene, añade unos pocos [planos](@/docs/concepts.es.md#planos) como ese
raro espacio de trabajo de «contexto distinto», o aleja el zoom (`Mod+z`) hasta
una vista general de plano ajustado de toda la tira. Mira las otras recetas —
[estilo driftwm](@/docs/recipe-driftwm-like.es.md),
[estilo i3/sway](@/docs/recipe-i3-sway-like.es.md),
[centro espacial y satélites](@/docs/recipe-spatial-hub.es.md) — o
[construye la tuya](@/docs/concepts.es.md).
</content>
