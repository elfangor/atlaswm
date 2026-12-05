+++
title = "Apps y juegos"
description = "Apps y juegos X11 con XWayland, el bloqueo del puntero para mover la cámara con el ratón, los diálogos, qué app recibe el foco cuando otra lo pide, compartir pantalla y el portapapeles."
weight = 150

[extra]
family = "reference"
+++

## Apps X11

Las apps X11 como Steam, Discord y muchos juegos se ejecutan a través de
XWayland, que atlaswm arranca por sí mismo. Los programas que lanza atlaswm
reciben `DISPLAY`, así que `echo $DISPLAY` en una terminal imprime algo como
`:1`.

Las ventanas X11 se tilan como cualquier otra. Una ventana tilada no puede
moverse ni redimensionarse por sí misma, porque su tamaño lo decide la
disposición. Si una app lo necesita, hazla flotante (`Mod+space` o una regla
`float #true`). Si una app X11 da problemas, consulta
[Solución de problemas](@/docs/troubleshooting.es.md#problemas-con-apps-de-xwayland).

## Juegos

- **Pantalla completa.** `Mod+f` la activa y la desactiva. Con `vrr="on-demand"`
  en el monitor, la frecuencia de actualización variable se activa mientras un
  juego está a pantalla completa (consulta
  [Varios monitores](@/docs/multi-monitor.es.md#modo-de-pantalla-y-frecuencia-de-actualizacion)).
- **Cámara con el ratón.** Los juegos pueden bloquear el puntero y leer el
  movimiento relativo, que es lo que esperan. El bloqueo se libera cuando el foco
  pasa a otra ventana. Para recuperar el puntero de un juego que no lo suelta,
  asigna `pointer-unlock`:

  ```kdl
  binds {
      "Mod+Escape" "pointer-unlock"
  }
  ```

- **Pantalla activa.** Un juego o un reproductor de vídeo que inhibe la
  inactividad impide que salte el bloqueo automático.
- **Entrada del ratón sin procesar.** `accel-profile "flat"` desactiva la
  aceleración del puntero; consulta
  [Dispositivos de entrada](@/docs/input.es.md#raton-y-touchpad).
- **Aún no:** tearing (presentación inmediata) para reducir la latencia.

## Diálogos y ventanas pequeñas

Los diálogos, los selectores de archivos, las pantallas de inicio y las ventanas
de tamaño fijo flotan centrados y con el tamaño que piden, en lugar de reorganizar
tus ventanas tiladas. Para mantener uno tilado, añade una regla con
`float #false`:

```kdl
rules {
    rule {
        match app-id="^org.gnome.Calculator$"
        float #false
    }
}
```

## Foco y atención

Las apps piden el foco en dos situaciones, y atlaswm las distingue:

- **Traspaso.** Haces clic en un enlace en Discord y el navegador debería pasar
  al frente. Si la petición llega de la app que estabas usando en los diez
  segundos siguientes a tu clic, atlaswm enfoca la ventana de destino y, si hace
  falta, cambia de plano o de monitor.
- **Todo lo demás.** Una app en segundo plano que pide el foco, o que hace sonar
  la campana, no lo obtiene. Su ventana recibe el color `border-urgent` hasta que
  la visitas.

`window-focus-urgent` salta a la ventana que lleva más tiempo esperando
atención, en cualquier plano o monitor:

```kdl
binds {
    "Mod+u" "window-focus-urgent"
}
```

Las barras también pueden mostrar las ventanas urgentes: `atlasctl subscribe`
emite un evento cuando una ventana pasa a ser urgente y cuando deja de serlo.
Consulta [Integración](@/docs/integration.es.md).

## Compartir pantalla y capturas

Los navegadores, OBS y las apps de videollamada pueden compartir un monitor
completo mediante xdg-desktop-portal-wlr. Cuando lo piden, un selector te permite
elegir el monitor. Todavía no se puede compartir una sola ventana: para compartir
una app, ponla a pantalla completa y comparte su monitor. La configuración y las
soluciones están en
[Solución de problemas](@/docs/troubleshooting.es.md#compartir-pantalla).

Las herramientas de captura y grabación que usan wlr-screencopy funcionan sin
configuración: por ejemplo `grim`, `grim -g "$(slurp)"` para una región y
`wf-recorder`. Para asignar una a una tecla, usa `spawn:`:

```kdl
binds {
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/screenshot.png"
}
```

## Portapapeles

Copiar y pegar funciona entre apps Wayland y X11. Seleccionar texto y pegarlo
con el botón central también funciona (selección primaria). Los gestores de
portapapeles y `wl-copy`/`wl-paste` funcionan a través de wlr-data-control.
