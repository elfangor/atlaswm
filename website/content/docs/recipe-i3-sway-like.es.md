+++
title = "Receta: estilo i3 / sway"
description = "Planos como espacios de trabajo numerados, divisiones h/v recursivas, pestañas del propio WM y los atajos habituales de i3: el tilado manual sobre un lienzo infinito."
weight = 70

[extra]
family = "learn"
+++

i3 y sway son gestores de tilado manual: divides contenedores en horizontal o en
vertical, los anidas, agrupas pilas en pestañas y pasas de un espacio de trabajo
numerado a otro. atlaswm tiene todas esas piezas: divisiones recursivas, pestañas
del propio WM y un conjunto de [planos](@/docs/concepts.es.md#planos) que puedes
usar como espacios de trabajo. Por eso los hábitos de i3 se trasladan sin
problemas, con la diferencia de que bajo cada espacio de trabajo hay un plano
infinito en lugar de una pantalla fija.

## Cómo se siente

`Mod+1`…`Mod+9` saltan entre planos usados como espacios de trabajo. Dentro de un
plano divides la celda enfocada en horizontal o en vertical, y la ventana nueva
aparece *en el sitio*, como en i3; con divisiones anidadas obtienes el clásico
árbol de contenedores. Cuando una columna se llena, la agrupas en pestañas. Es el
mismo control manual y deliberado de la disposición que tanto se aprecia en i3,
pero cada espacio de trabajo es un atlas 2D, así que nunca «se queda sin sitio».

## Las primitivas de atlaswm que usa

- **Planos como espacios de trabajo** (`plane-switch:<n>`, contando desde 1; los
  planos se crean cuando hacen falta).
- **Divisiones recursivas en el sitio** (`terminal-spawn:split-h` / `terminal-spawn:split-v`).
- **Pestañas del propio WM** (`tabs-toggle`, `tab-next` / `tab-prev`).
- **Foco y movimiento direccionales** (`window-focus:*`, `window-move:*`).
- **Mover una ventana a otro espacio de trabajo** (`window-to-plane-next` /
  `-prev`).

## Config

```kdl
binds {
    // Espacios de trabajo = planos. plane-switch:N es base 1 y autocrea por el camino.
    "Mod+1" "plane-switch:1"
    "Mod+2" "plane-switch:2"
    "Mod+3" "plane-switch:3"
    "Mod+4" "plane-switch:4"

    // Divisiones, en el sitio (el split-h / split-v de i3 + la ventana nueva).
    "Mod+Ctrl+Return" "terminal-spawn:split-h"
    "Mod+Ctrl+Shift+Return" "terminal-spawn:split-v"
    "Mod+Return" "terminal-spawn"

    // Pestañas (disposición apilada/con pestañas de i3).
    "Mod+t" "tabs-toggle"
    "Mod+n" "tab-next"
    "Mod+Shift+n" "tab-prev"

    // Foco + movimiento direccionales, teclas vim.
    "Mod+h" "window-focus:left"
    "Mod+j" "window-focus:down"
    "Mod+k" "window-focus:up"
    "Mod+l" "window-focus:right"
    "Mod+Shift+h" "window-move:left"
    "Mod+Shift+j" "window-move:down"
    "Mod+Shift+k" "window-move:up"
    "Mod+Shift+l" "window-move:right"

    // Alternar flotante + pantalla completa, estilo i3.
    "Mod+space" "window-float-toggle"
    "Mod+f" "window-fullscreen-toggle"
}
```

> **Los números en azerty.** Los atajos siguen la tecla física: `Mod+1` es la
> tecla marcada con 1 en cualquier distribución. En azerty esa tecla escribe `&`
> sin Shift, y `Mod+1` funciona igual. Consulta
> [Una nota sobre azerty](@/docs/keybindings.es.md#una-nota-sobre-azerty).

{{ clip(name="recipe-i3", alt="Ventanas divididas lado a lado y apiladas, un cambio al plano 2 y vuelta, y luego una columna convertida en pestañas.") }}

## Cuándo usarla

- Vienes de i3 o sway y quieres conservar tus atajos y tus hábitos.
- Prefieres controlar la disposición de forma **manual y deliberada** antes que
  el tilado automático.
- Quieres espacios de trabajo numerados, pero con sitio para extenderte dentro de
  cada uno.

## Combínala

Añade [reglas de ventana](@/docs/concepts.es.md#reglas-de-ventana) para enviar
apps a un plano fijo (`plane 2` para el navegador), como hace `assign` en i3. Usa
[gather/summon](@/docs/concepts.es.md#blocs-ocultos-gather-y-summon) como un bloc
oculto de i3 ampliado. O, cuando un plano se llene, desplázate y haz zoom dentro
de ese espacio de trabajo en vez de abrir otro. Consulta también
[estilo niri](@/docs/recipe-niri-like.es.md),
[estilo driftwm](@/docs/recipe-driftwm-like.es.md) y
[centro espacial y satélites](@/docs/recipe-spatial-hub.es.md).
