+++
title = "Varios monitores"
description = "Coloca los monitores, asigna un plano a cada uno, elige un modo de pantalla y una frecuencia de actualización, y muévete entre ellos. Conectar o desconectar un monitor en caliente nunca afecta a las demás pantallas."
weight = 120

[extra]
family = "reference"
+++

Cada monitor es una vista sobre un plano. Dos monitores pueden mostrar dos
planos distintos, uno al lado del otro, o el mismo plano dos veces. Los planos y
sus ventanas pertenecen a la sesión y no a un monitor, así que conectar y
desconectar pantallas nunca mueve una ventana.

La mayoría de los ajustes de esta página se aplican a la sesión real (el backend
DRM). Cuando atlaswm se ejecuta anidado en una ventana, esa ventana es su único
monitor.

## Colocar los monitores

El bloque `outputs` coloca cada monitor según el nombre de su conector. `x` crece
hacia la derecha e `y` hacia abajo, en píxeles lógicos:

```kdl
outputs {
    "DP-1"     x=0    y=0  plane=1
    "HDMI-A-1" x=1920 y=0  plane=2
}
```

- Un monitor que no aparece en la lista se coloca a la derecha de los demás.
- `plane=N` es el plano con el que arranca un monitor. Sin él, el monitor
  muestra el plano que está activo cuando se enciende.
- `transform="90"`, `"180"` o `"270"` gira un monitor, para una pantalla en
  vertical. Su tamaño lógico pasa a ser alto × ancho.
- `scale=2` (solo números enteros) hace que un monitor de alta densidad use el
  doble de píxeles por píxel lógico. Un monitor de 3840×2160 a escala 2 mide
  1920×1080 en la disposición, así que su vecino de la derecha se sitúa en
  `x=1920`. El escalado es nuevo y está poco probado.

Para encontrar los nombres de conector, busca en
`~/.local/state/atlaswm/session.log` las líneas `DRM: bringing up connector`.

## Modo de pantalla y frecuencia de actualización

Por defecto, un monitor usa su modo preferido, que a menudo es de 60 Hz aunque
el panel sea más rápido. Con `mode="WxH@Hz"` eliges otro:

```kdl
outputs {
    "DP-1" x=0 y=0 mode="2560x1440@144"
}
```

Si el monitor no ofrece ese modo, atlaswm anota en el registro los modos que sí
ofrece y mantiene el preferido. Un cambio de modo se aplica en cuanto guardas.

`vrr` activa la frecuencia de actualización variable (adaptive sync), de modo
que la pantalla se refresca cuando hay un fotograma nuevo listo en lugar de
seguir un reloj fijo:

- `vrr="on-demand"` la activa solo mientras haya una ventana a pantalla completa
  en ese monitor: la aprovechan los juegos y el vídeo, pero no el escritorio. Es
  una buena opción por defecto.
- `vrr="always"` la mantiene activa siempre que el monitor esté encendido.
- `vrr="off"` es el valor por defecto.

En las tarjetas NVIDIA, la frecuencia de actualización variable solo funciona
por DisplayPort.

## El monitor activo

Las acciones de teclado actúan sobre el monitor activo: el que está bajo el
puntero, o el último que elegiste con `output-focus`. Cambiar de plano, abrir una
terminal, desplazar la vista y hacer zoom ocurren en ese monitor.

Todos los monitores comparten los planos. `plane-switch:3` muestra el plano 3 en
el monitor activo. Si el plano 3 ya está en el otro monitor, los dos pasan a
mostrarlo, cada uno con su propia vista. Es deliberado: así un monitor puede
seguir una parte del plano mientras el otro muestra otra.

## Moverse entre monitores

No hay atajos por defecto para esto; añade los que quieras:

```kdl
binds {
    "Mod+Alt+l"       "output-focus:right"
    "Mod+Alt+h"       "output-focus:left"
    "Mod+Alt+Shift+l" "window-to-output:right"
    "Mod+Alt+Shift+h" "window-to-output:left"
}
```

- `output-focus` convierte otro monitor en el activo, sin mover el puntero.
- `window-to-output` envía la ventana enfocada al plano que muestra otro
  monitor, y el foco la sigue.

Los dos aceptan una dirección (`left`, `right`, `up`, `down`), un número o un
nombre de conector (`DP-1`). Los monitores se numeran de izquierda a derecha y
luego de arriba abajo, así que `output-focus:1` es siempre el de más a la
izquierda, sea cual sea el orden en que se conectaron.

## Conectar y desconectar

Puedes conectar y desconectar monitores sin cerrar la sesión:

- **Desconectar** un monitor quita su vista. Los demás monitores conservan
  exactamente lo que mostraban, y ninguna ventana se mueve.
- **Volver a conectarlo** restaura el plano, la posición y el zoom que tenía; el
  monitor se reconoce por el nombre de su conector.
- **Desconectar el último monitor** deja la sesión en marcha, sin pantalla.

El bloque `outputs` se aplica a un monitor cada vez que aparece, así que una
pantalla que conectes más tarde se coloca y se configura como las demás.
