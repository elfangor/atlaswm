+++
title = "Bloqueo y sesión"
description = "Qué hace atlaswm al arrancar y al terminar, cómo bloquear la pantalla con una tecla o tras un tiempo de inactividad, cómo cambiar a una consola de texto y dónde están los registros."
weight = 160

[extra]
family = "reference"
+++

Esta página trata de atlaswm como sesión de escritorio, la que se abre al iniciar
sesión desde un display manager como greetd o GDM.
[Instalación](@/docs/installation.es.md) explica cómo configurarlo.

## Arranque y cierre

Cuando la sesión arranca, atlaswm:

- escribe su registro en `~/.local/state/atlaswm/session.log` y guarda el
  registro de la sesión anterior como `session.log.old`;
- pasa `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP` y otras variables relacionadas a
  D-Bus y a systemd, para que los servicios que estos arrancan encuentren la
  sesión;
- arranca `atlaswm-session.target`, que activa `graphical-session.target`. Los
  servicios que necesitan una sesión gráfica esperan a ese target; uno de ellos
  es xdg-desktop-portal, del que depende compartir pantalla;
- arranca XWayland, una terminal y los programas indicados con
  `spawn-at-startup`.

La terminal es `$ATLASWM_TERM` si la defines; si no, la primera que encuentre en
tu `PATH` entre foot, alacritty, kitty y weston-terminal. `Mod+Return` abre esa
misma terminal.

`Mod+Shift+e` (`session-quit`) termina la sesión sin preguntar. Antes, atlaswm
pide a cada ventana que se cierre y les da hasta 5 segundos, para que las
aplicaciones guarden su estado. Si alguna sigue abierta (una aplicación que
pregunta si guardar, por ejemplo), la salida se cancela y un aviso las nombra;
vuelve a salir mientras se muestra para terminar igualmente. Volver a salir
durante la espera también termina al instante. Los programas que lanzó atlaswm
reciben SIGTERM y, un segundo después, SIGKILL. Al salir, atlaswm detiene
`atlaswm-session.target`, y con él los servicios ligados a la sesión gráfica.

## Bloquear la pantalla

atlaswm no incluye pantalla de bloqueo. Usa un bloqueador que hable el protocolo
ext-session-lock, como swaylock o hyprlock, y asígnalo como cualquier otro
comando:

```kdl
binds {
    "Mod+Ctrl+Escape" "spawn:swaylock -f"
}
```

Mientras la pantalla está bloqueada:

- solo el bloqueador recibe la entrada, y ninguna otra app puede desbloquear la
  sesión;
- `Ctrl+Alt+F1`…`F6` siguen cambiando a una consola de texto, que pide su
  propio inicio de sesión;
- si el bloqueador se cae, la pantalla sigue bloqueada. Si arrancas otro
  bloqueador (por ejemplo, desde una consola de texto con `WAYLAND_DISPLAY`
  apuntando al socket de atlaswm), este toma el relevo.

## Bloqueo automático

El bloque `idle` bloquea la pantalla tras un tiempo sin actividad:

```kdl
idle {
    timeout 300
    command "swaylock -f"
}
```

Tras `timeout` segundos sin ninguna entrada, atlaswm ejecuta `command`. Mientras
una app inhibe la inactividad (un vídeo en reproducción, un juego), atlaswm
espera, y la cuenta vuelve a empezar desde cero cuando la app deja de inhibirla.
Para desactivar el bloqueo automático, omite el bloque o pon `timeout 0`.

Herramientas como swayidle también funcionan, a través de ext-idle-notify.
Todavía no es posible apagar los monitores por inactividad.

## Consolas de texto

`Ctrl+Alt+F1` a `Ctrl+Alt+F6` cambian a otra terminal virtual. Para volver, usa
la misma combinación con la tecla de la consola en la que se ejecuta atlaswm.
atlaswm se pausa mientras estás fuera y vuelve a dibujar la pantalla cuando
regresas.

## Registros

- `~/.local/state/atlaswm/session.log` es el registro de la sesión. Su primera
  línea indica la versión, el commit, el kernel y, en NVIDIA, el driver.
- `debug { trace #true }` escribe además `trace.log` en el mismo directorio, con
  una línea por acción que describe lo que hizo. Es lo bastante ligero para
  dejarlo activado.
- Si atlaswm se cae, las últimas 256 líneas de traza se añaden a `session.log`,
  esté `trace` activado o no.

Consulta [Solución de problemas](@/docs/troubleshooting.es.md) para saber qué
buscar.
