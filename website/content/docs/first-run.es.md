+++
title = "Primer arranque"
description = "Lanzar, enfocar, mover, desplazar y hacer zoom: las pocas teclas que te permiten manejarte en el plano desde los primeros minutos."
weight = 30
+++

Al entrar, la pantalla está vacía. Eso es el plano, un lienzo ilimitado, y tu
monitor es una vista sobre él. Esta página presenta las teclas básicas en el orden
en que irás aprendiéndolas. (`Mod` es **Alt** en modo anidado y **Super** en una
sesión real; aquí se escribe siempre `Mod`.)

Si términos como *plano*, *columna* o *celda* todavía no te suenan, lee antes el
[modelo mental](@/docs/mental-model.es.md). Es corto y explica la lógica de cada
tecla.

## 1. Lanzar una ventana

```text
Mod+Return            nueva terminal en una nueva columna
Mod+Shift+Return      nueva terminal apilada debajo en la misma columna
```

Pulsa `Mod+Return` varias veces: las terminales se colocan en columnas, de
izquierda a derecha. `Mod+Shift+Return` apila la siguiente **debajo** de la
ventana enfocada, en la misma columna. Así funciona todo el tilado: columnas a lo
ancho y celdas hacia abajo.

## 2. Mover el foco

```text
Mod+h / Mod+j / Mod+k / Mod+l     foco izquierda / abajo / arriba / derecha
```

Son las direcciones de vim. El foco está en una sola ventana, que lleva un borde
brillante. Si mueves el foco a una ventana que queda fuera del monitor, **la vista
se desplaza hasta ella**, así que la ventana enfocada nunca queda oculta tras el
borde de la pantalla.

## 3. Mover la ventana

```text
Mod+Shift+h/j/k/l     mueve la ventana enfocada izquierda / abajo / arriba / derecha
```

Con Shift, las mismas teclas mueven la *ventana* en lugar del foco. Si empujas una
ventana más allá del borde **superior o inferior** de la hoja, empieza una fila
nueva: esa es la segunda dimensión. Las filas se apilan en vertical, y dentro de
cada fila las columnas van en horizontal.

## 4. Desplazar la vista

```text
Mod+Ctrl+h/j/k/l      desplaza la vista izquierda / abajo / arriba / derecha
```

La vista sigue al foco automáticamente, pero también puedes moverla tú.
Desplázala en cualquiera de las cuatro direcciones para ver otra parte del plano
sin mover ninguna ventana. (También hay un submodo `pan` en `Mod+w` para
desplazarte solo con `h/j/k/l`; se sale con `Escape`.)

## 5. Alejar el zoom para verlo todo

```text
Mod+z                 aleja el zoom un paso por la escalera
Mod+Shift+z           acerca el zoom de vuelta
Mod+scroll            recorre la misma escalera con la rueda del ratón
```

La vista también hace zoom, siguiendo una escalera fija:
`100% → 50% → plano ajustado → (vista general)`. El peldaño de **plano ajustado**
muestra todas las ventanas del plano a la vez, centradas. Hace de vista general
del plano, pero es un nivel de zoom normal, así que puedes seguir trabajando con
el zoom aplicado: hacer clic para enfocar, lanzar, redimensionar o arrastrar. Cada
paso mantiene fijo el centro visible, así que lo que estabas mirando no se mueve.

Un paso más allá del plano ajustado se abre la **vista general global**, que
muestra cada plano del conjunto como un minilienzo en vivo. Los detalles están en
[Conceptos](@/docs/concepts.es.md#vista-general).

## 6. El resto de lo esencial

```text
Mod+t                 pestaña / quitar pestaña de la columna enfocada
Mod+Tab               ventanas recientes (una letra)
Mod+space             flota / vuelve a tilar la ventana enfocada
Mod+f                 alternar pantalla completa
Mod+s / Mod+Shift+s   cicla los presets de ancho de columna
Mod+q                 cierra la ventana enfocada
Mod+Shift+e           sale de atlaswm
```

Una ventana flotante se arrastra con `Mod`+clic-izquierdo. Con
`Mod`+clic-derecho se redimensiona una junta del tilado o la esquina de una
ventana flotante.

## A dónde ir después

- **[Atajos](@/docs/keybindings.es.md)**: la tabla completa de atajos por defecto,
  cómo reasignarlos y los submodos de redimensionar y de planos.
- **[Configuración](@/docs/configuration.es.md)**: la configuración KDL que se
  recarga en vivo, dónde está y qué hace cada bloque.
- **[Conceptos](@/docs/concepts.es.md)**: planos, etiquetas, blocs ocultos, anclas,
  marcas y grupos, el resto del modelo, que combinas en un flujo de trabajo.
- **[Recetas de flujo de trabajo](@/docs/recipe-niri-like.es.md)**: configuraciones
  para copiar y pegar que convierten atlaswm en un montaje al estilo de niri,
  driftwm o i3/sway, o en uno espacial.
