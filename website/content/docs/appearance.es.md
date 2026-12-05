+++
title = "Aspecto y animaciones"
description = "Espacios, bordes y colores, la barra de pestañas, el fondo de pantalla, y las animaciones al desplazar, hacer zoom, mover y abrir ventanas."
weight = 140

[extra]
family = "reference"
+++

atlaswm no dibuja barras de título: una ventana es su contenido y un borde. El
aspecto depende de unos pocos ajustes del bloque `appearance`, de `gaps` y del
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

- `gaps` es el espacio entre ventanas tiladas, en píxeles. Con el valor por
  defecto, 0, las ventanas quedan pegadas; con espacios, el borde se dibuja
  dentro del espacio.
- `border-width 0` desactiva los bordes.
- La ventana enfocada lleva `border-focus`. Una ventana flotante sin foco lleva
  `border-float`, y cualquier otra ventana sin foco, `border-unfocused`.
- `border-urgent` marca una ventana que pide tu atención, por ejemplo haciendo
  sonar la campana, hasta que la enfocas. `window-focus-urgent` salta a la más
  antigua. Consulta [Apps y juegos](@/docs/apps-and-games.es.md#foco-y-atencion).

Los colores se escriben en formato `"#rrggbb"`.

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
- En el submodo resize (`Mod+r`), la parte de la disposición que va a cambiar de
  tamaño se remarca con el color `resize-highlight`. Con
  `resize-highlight-width 0` el remarcado no se muestra.
- Las letras que `window-jump` y las ventanas recientes (`Mod+Tab`) muestran
  sobre las ventanas usan `label-size`, `label-fg` y `label-bg`. `font` acepta la
  ruta de un archivo TTF u OTF (si está vacío, se usa la fuente incluida), y
  `label-keys` es el alfabeto del que se toman las letras, en orden.

## Fondo de pantalla

atlaswm no dibuja ningún fondo de pantalla. Lanza una herramienta de fondos al
iniciar la sesión, y el fondo se verá detrás de tus ventanas y detrás de los
planos en la vista general:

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

Con las animaciones activadas, estos cambios son suaves en lugar de bruscos:

- desplazar la vista y hacer zoom, también cuando la vista sigue al foco;
- las ventanas que se mueven a otro sitio o cambian de tamaño;
- la aparición de una ventana nueva, con un breve fundido y escalado.

`curve` admite `"linear"`, `"ease-out-cubic"` (arranque rápido y parada suave; es
el valor por defecto) o `"ease-in-out-cubic"`. Con `enable #false` o
`duration-ms 0`, todo es instantáneo. El cierre de ventanas todavía no tiene
animación.

## Cursor

El tema del cursor se toma de las variables de entorno habituales
`XCURSOR_THEME` y `XCURSOR_SIZE`. Si el cursor parece una simple flecha de X,
consulta
[Solución de problemas](@/docs/troubleshooting.es.md#el-cursor-parece-una-simple-flecha-de-x).
