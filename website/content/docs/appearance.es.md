+++
title = "Aspecto y animaciones"
description = "Espacios, bordes y colores, la barra de pestañas, el fondo de pantalla, y las animaciones al desplazar, hacer zoom, mover y abrir ventanas."
weight = 66
+++

atlaswm no dibuja barras de título: una ventana es su contenido más un borde. El
aspecto sale de un puñado de ajustes del bloque `appearance`, de `gaps` y del
bloque `animations`.

## Espacios y bordes

```kdl
gaps 8

appearance {
    border-width 2
    border-focus "#7aa1f7"
    border-unfocused "#33354a"
    border-float "#545c75"
    border-urgent "#f7768e"
}
```

- `gaps` es el espacio entre ventanas tiladas, en píxeles. El valor por defecto,
  0, las tila borde con borde; con espacios, el borde queda dentro del espacio.
- `border-width 0` desactiva los bordes.
- La ventana enfocada recibe `border-focus`. Una ventana flotante sin foco
  recibe `border-float`, y cualquier otra ventana sin foco `border-unfocused`.
- `border-urgent` marca una ventana que pide tu atención, por ejemplo haciendo
  sonar la campana, hasta que la enfocas. `window-focus-urgent` salta a la más
  antigua. Consulta [Apps y juegos](@/docs/apps-and-games.es.md#foco-y-atencion).

Los colores se escriben `"#rrggbb"`.

## Pestañas, resaltados e insignias

```kdl
appearance {
    tab-active "#7aa1f7"
    tab-inactive "#545c75"
    resize-highlight "#e0af68"
    resize-highlight-width 4
    label-size 24
    label-fg "#1a1b26"
    label-bg "#7aa1f7"
}
```

- `tab-active` y `tab-inactive` colorean la barra de pestañas de una columna con
  pestañas.
- En el submodo resize (`Mod+r`), la parte del diseño que cambiará un
  redimensionado queda delineada en `resize-highlight`. Pon
  `resize-highlight-width 0` para ocultarla.
- Las letras que `window-jump` y las ventanas recientes (`Mod+Tab`) muestran
  sobre las ventanas usan `label-size`, `label-fg` y `label-bg`. `font` toma la
  ruta de un archivo TTF u OTF (vacío significa la fuente incluida), y
  `label-keys` es el alfabeto del que se toman las letras, en orden.

## Fondo de pantalla

atlaswm no dibuja un fondo de pantalla por sí mismo. Arranca una herramienta de
fondo de pantalla con la sesión, y se verá detrás de tus ventanas y detrás de
los planos en la vista general:

```kdl
spawn-at-startup "swaybg" "-i" "/path/to/wallpaper.png"
```

Funciona cualquier herramienta que dibuje en la capa de fondo (background) de
layer-shell, como swaybg o swww.

## Animaciones

```kdl
animations {
    enable #true
    duration-ms 150
    curve "ease-out-cubic"
}
```

Esto se desliza con suavidad en lugar de saltar:

- desplazar la vista y hacer zoom, incluido cuando sigue al foco;
- las ventanas que se mueven a un sitio nuevo y cambian de tamaño;
- una ventana nueva al aparecer, con un breve fundido y escalado.

`curve` es `"linear"`, `"ease-out-cubic"` (arranque rápido, parada suave, el
valor por defecto) o `"ease-in-out-cubic"`. `enable #false`, o `duration-ms 0`,
lo hace todo instantáneo. Cerrar ventanas todavía no tiene animación.

## Cursor

El tema del cursor viene de las variables de entorno habituales
`XCURSOR_THEME` y `XCURSOR_SIZE`. Si el cursor parece una simple flecha de X,
consulta
[Solución de problemas](@/docs/troubleshooting.es.md#el-cursor-parece-una-simple-flecha-de-x).
