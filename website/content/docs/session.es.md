+++
title = "Bloqueo y sesión"
description = "Qué hace atlaswm al arrancar y al terminar, bloquear la pantalla con una tecla o tras un tiempo de inactividad, cambiar a una consola de texto, y dónde están los registros."
weight = 68
+++

Esta página trata de atlaswm como la sesión en la que entras al iniciar sesión,
arrancada desde un display manager como greetd o GDM.
[Instalación](@/docs/installation.es.md) explica cómo configurarlo.

## Arranque y cierre

Cuando la sesión arranca, atlaswm:

- escribe su registro en `~/.local/state/atlaswm/session.log`, y guarda el
  registro de la sesión anterior como `session.log.old`;
- pasa `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP` y variables relacionadas a D-Bus
  y a systemd, para que los servicios que estos arrancan encuentren la sesión;
- arranca `atlaswm-session.target`, que levanta `graphical-session.target`. Los
  servicios que necesitan una sesión gráfica lo esperan; xdg-desktop-portal, y
  con él compartir pantalla, es uno de ellos;
- arranca XWayland, una terminal y los programas listados con
  `spawn-at-startup`.

La terminal es `$ATLASWM_TERM` si la defines; si no, la primera de foot,
alacritty, kitty y weston-terminal que encuentre en tu `PATH`. `Mod+Return` abre
esa misma.

`Mod+Shift+e` (`session-quit`) termina la sesión al instante, sin preguntar.
atlaswm detiene `atlaswm-session.target` al salir, lo que detiene los servicios
ligados a la sesión gráfica.

## Bloquear la pantalla

atlaswm no incluye una pantalla de bloqueo. Ejecuta una a través del protocolo
ext-session-lock, que hablan swaylock y hyprlock. Asígnala como cualquier
comando:

```kdl
binds {
    "Mod+Ctrl+Escape" "spawn:swaylock -f"
}
```

Mientras la pantalla está bloqueada:

- solo el bloqueador recibe entrada, y ninguna otra app puede desbloquear la
  sesión;
- `Ctrl+Alt+F1`…`F6` siguen cambiando a una consola de texto, que pide su
  propio inicio de sesión;
- si el bloqueador se cae, la pantalla sigue bloqueada. Arranca otra vez un
  bloqueador, por ejemplo desde una consola de texto con `WAYLAND_DISPLAY`
  apuntando al socket de atlaswm, y toma el relevo.

## Bloqueo automático

El bloque `idle` bloquea la pantalla tras un tiempo sin actividad:

```kdl
idle {
    timeout 300
    command "swaylock -f"
}
```

Tras `timeout` segundos sin ninguna entrada, atlaswm ejecuta `command`. Mientras
una app inhibe la inactividad (un vídeo en reproducción, un juego), espera; la
cuenta completa vuelve a empezar cuando la app deja de inhibirla. Omite el
bloque, o pon `timeout 0`, para desactivarlo.

Herramientas como swayidle también funcionan, a través de ext-idle-notify.
Apagar los monitores por inactividad todavía no se admite.

## Consolas de texto

`Ctrl+Alt+F1` a `Ctrl+Alt+F6` cambian a otra terminal virtual. Se vuelve de la
misma forma, con la tecla de la consola en la que se ejecuta atlaswm. atlaswm se
pausa mientras no estás y vuelve a dibujar la pantalla cuando regresas.

## Registros

- `~/.local/state/atlaswm/session.log` es el registro de la sesión. Su primera
  línea indica la versión, el commit, el kernel y, en NVIDIA, el driver.
- `debug { trace #true }` además escribe `trace.log` a su lado: una línea por
  acción, con lo que hizo. Es lo bastante ligero para dejarlo activado.
- Si atlaswm se cae, las últimas 256 líneas de traza se añaden a `session.log`,
  esté `trace` activado o no.

Consulta [Solución de problemas](@/docs/troubleshooting.es.md) para saber qué
buscar.
