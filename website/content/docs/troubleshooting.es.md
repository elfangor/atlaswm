+++
title = "Solución de problemas"
description = "Parte de lo que ves: ninguna ventana fuera de NixOS, teclas que no hacen nada en modo anidado, un cursor básico, compartir pantalla, NVIDIA, una configuración que no se aplica, apps X11. Luego dónde están los registros y cómo informar de un problema."
weight = 200

[extra]
family = "resolve"
+++

Cada sección parte de lo que ves, explica qué pasa y qué hacer, y después qué
deberías ver una vez resuelto. Si no ocurre, la última sección dice dónde están
los registros y cómo informar del problema.

## `nix run` falla fuera de NixOS {#nix-run-outside-nixos}

**Qué pasa.** El paquete de Nix busca el driver gráfico donde lo instala NixOS.
En otra distribución normalmente no encuentra el tuyo: atlaswm se detiene con un
error en el terminal desde el que lo lanzaste, y no se abre ninguna ventana.

**Solución.** Compila atlaswm desde el código fuente
([Debian y otras distribuciones](@/docs/installation.es.md#debian-y-otras-distribuciones))
hasta la línea `cargo build`, y luego ejecuta `target/release/atlaswm` desde tu
escritorio.

**Una vez resuelto:** se abre una ventana con el plano vacío, como en el
[primer arranque](@/docs/first-run.es.md).

## Alt no hace nada en la ventana anidada {#alt-does-nothing-nested}

**Qué pasa.** En modo anidado, `Mod` es Alt (con el `mod "auto"` por defecto).
La ventana de atlaswm solo recibe tu teclado después de que hagas clic dentro, y
tu escritorio ve cada tecla primero: un atajo que se queda para sí (KDE abre su
lanzador con Alt+F1, por ejemplo) nunca llega a atlaswm.

**Solución.** Haz clic dentro de la ventana de atlaswm. Para una tecla que tu
escritorio se queda, asigna la acción a otra tecla, o pruébala en una sesión
([Instalación](@/docs/installation.es.md)).
[Atajos de teclado](@/docs/keybindings.es.md) lista cada tecla y su acción.

**Una vez resuelto:** `Mod+Return` abre un terminal.

## Las teclas hacen otra cosa en modo anidado {#keys-do-something-else-nested}

**Qué pasa.** En modo anidado, atlaswm no sigue la distribución de teclado de tu
escritorio. Usa la que indica `XKB_DEFAULT_LAYOUT`, o el qwerty estadounidense,
mientras la configuración no defina `input { xkb-layout "…" }`. Con azerty, por
ejemplo, `Mod+z` cae entonces en otra tecla, y puede abrir un submodo que se
queda con tus teclas hasta que pulses `Escape`.

**Solución.** Pon tu distribución delante del comando que arranca atlaswm, por
ejemplo `XKB_DEFAULT_LAYOUT=es` delante de `nix run`, o define
`input { xkb-layout "es" }` en tu configuración.

**Una vez resuelto:** `Mod+z` aleja la vista, como en el
[primer arranque](@/docs/first-run.es.md).

## El cursor parece una simple flecha de X, o un cuadrado blanco {#el-cursor-parece-una-simple-flecha-de-x}

**Qué pasa.** En una sesión, atlaswm dibuja el cursor él mismo y carga el tema
XCursor indicado en `XCURSOR_THEME` y `XCURSOR_SIZE`. Sin ellas, ves la flecha
por defecto. Si no encuentra ningún tema de cursor, dibuja un cuadrado blanco,
y `session.log` dice `no xcursor theme found`. (En modo anidado, el cursor lo
dibuja tu escritorio, así que esto solo ocurre en una sesión.)

**Solución.** Define esas dos variables con un tema instalado (un cursor de
catppuccin, por ejemplo) en el entorno de la sesión.

**Una vez resuelto:** al volver a iniciar sesión, el cursor usa tu tema.

## Compartir pantalla no muestra nada, o el portal no arranca {#compartir-pantalla}

**Qué pasa.** Los navegadores y las apps de videollamada (Google Meet, Discord,
la captura PipeWire de OBS) comparten la pantalla mediante
xdg-desktop-portal-wlr (xdpw), que se encarga del portal, del selector y del
flujo de PipeWire. atlaswm le captura la pantalla con wlr-screencopy. Compartir
falla cuando xdpw no está instalado, no está elegido para atlaswm, o el portal
arrancó sin el entorno correcto.

**Instala xdpw y dirige el portal hacia él (NixOS):**

```nix
xdg.portal.wlr.enable = true;
xdg.portal.config.atlaswm."org.freedesktop.impl.portal.ScreenCast" = [ "wlr" ];
```

**Instala xdpw y dirige el portal hacia él (Debian y otras distribuciones):**

```sh
sudo apt install xdg-desktop-portal-wlr xdg-desktop-portal-gtk slurp
mkdir -p ~/.config/xdg-desktop-portal
cat > ~/.config/xdg-desktop-portal/atlaswm-portals.conf <<'EOF'
[preferred]
default=gtk
org.freedesktop.impl.portal.ScreenCast=wlr
EOF
```

El nombre del archivo corresponde a `XDG_CURRENT_DESKTOP=atlaswm`, que define el
lanzador de sesión. Es el mismo enrutamiento que las líneas de NixOS de arriba,
pero todavía no se ha probado en Debian.

**"must be authorized to share your screen", aunque lo hayas permitido.**
D-Bus o systemd arranca el portal con su propio entorno, y el portal solo dirige
ScreenCast a xdpw si ese entorno contiene `XDG_CURRENT_DESKTOP=atlaswm`. atlaswm
lo añade en una sesión (`dbus-update-activation-environment`), igual que sway o
Hyprland. La causa habitual es un compositor que sigue en ejecución desde antes
de una reconstrucción: reinicia el equipo después de reconstruir, porque con
greetd, cerrar sesión y volver a entrar arranca la build antigua.

**El portal no llega a arrancar.** Comprueba que el target de la sesión está
activo: `systemctl --user status atlaswm-session.target`. Las versiones
recientes de xdg-desktop-portal solo arrancan dentro de un
`graphical-session.target` activo, que atlaswm activa mediante
`atlaswm-session.target`. La unidad viene con el paquete de atlaswm, así que el
paquete tiene que estar instalado donde systemd pueda encontrarla. En NixOS,
añádelo a `environment.systemPackages` (consulta
[Instalación](@/docs/installation.es.md)) y reinicia.

**xdpw no arranca, con
`Compositor supports neither ext_image_copy_capture or wlr_screencopy!`.**
xdpw necesita tanto `zwlr_screencopy_manager_v1` como `zwp_linux_dmabuf_v1`, y
atlaswm anuncia ambos, así que el error apunta a un binario antiguo. Borra el
estado de fallo de systemd con
`systemctl --user reset-failed xdg-desktop-portal-wlr` y vuelve a iniciar
sesión con la build actual.

**Una vez resuelto:** cuando una app pide compartir, un selector te deja elegir
el monitor, y lo compartido lo muestra. Para comprobar la captura sin el
portal, `grim` (la salida completa, o una región con `-g "x,y wxh"`),
`grim -o DP-1` (un monitor) y `wf-recorder` capturan directamente. Compartir
una sola ventana todavía no es compatible
([Compatibilidad](@/docs/compatibility.es.md)).

## En NVIDIA: las apps GL no arrancan, o la sesión se congela {#nvidia}

El backend DRM de atlaswm se desarrolla y se usa a diario en una GeForce RTX 3080
(Ampere) con los módulos de kernel abiertos (`nvidia-open`).

**Las apps GL no arrancan, con `EGL_BAD_ALLOC` en `session.log`.** En NVIDIA,
dmabuf y explicit sync van juntos: el egl-wayland de NVIDIA toma su dispositivo
de renderizado del global `zwp_linux_dmabuf_v1` y después usa dmabuf con
explicit sync (`wp_linux_drm_syncobj_manager_v1`). Si se anuncia dmabuf sin
explicit sync, la inicialización de EGL de los clientes NVIDIA falla con
`EGL_BAD_ALLOC` / "failed to allocate resources", y los clientes GL (kitty…) no
arrancan. atlaswm anuncia ambos, así que estos errores en `session.log` son un
fallo del que informar.

**EGL lo proporciona el driver del sistema.** El EGL de NVIDIA se carga desde
`/run/opengl-driver` (la ruta del driver en NixOS) a través de GLVND, así que la
sesión no necesita envolverse con `nixGL`. `nvidia-drm.modeset=1` debe estar
activado; si ya usas algún compositor de Wayland, lo está.

**La pantalla se congeló y volviste a la pantalla de inicio de sesión.** Si el
renderizado falla de forma continuada, atlaswm sale limpiamente en unos 5 s, con
un error claro en `session.log`, en vez de dejarte en una sesión congelada. No
puede desbloquear la GPU él mismo: para eso hay que reiniciar. En la máquina de
desarrollo, estos bloqueos venían con errores NVIDIA Xid en el registro del
kernel (`journalctl -k`), y las pruebas descartaron la versión del driver, el
módulo de kernel abierto y el firmware GSP; quedan como sospechosos los ajustes
de la plataforma (IOMMU, gestión de energía de PCIe, estados C de la CPU).

**Advertencias que puedes ignorar.** Las advertencias `MESA-LOADER` /
`libEGL … fd -1` aparecen porque el cargador de Mesa sondea y falla antes de que
el EGL de NVIDIA se cargue bien. La advertencia `Unable to become drm master`
con logind también es inofensiva: solo afecta al traspaso de la GPU al cambiar
de VT, y un kernel moderno concede el modeset.

**Una vez resuelto:** las apps GL se abren, y `session.log` no tiene ningún
error de asignación de EGL.

## Las ventanas nuevas tardan un momento en abrirse, en NVIDIA {#los-clientes-gl-tardan-en-arrancar}

**Qué pasa.** Cada cliente GL (un terminal, un navegador) espera unos 300 ms
mientras el sondeo de EGL de Mesa falla antes de que el EGL de NVIDIA se cargue
bien. El cliente arranca. (Se probó a fijar glvnd para saltarse el sondeo de
Mesa, pero se revirtió porque rompía EGL tras una reconstrucción empaquetada.)

**Solución.** Ninguna en la configuración: es una compensación conocida.

## Un cambio de configuración no se aplicó {#un-cambio-de-configuracion-no-se-aplico}

**Qué pasa.** La configuración se recarga en vivo menos de un segundo después
de guardarla, *siempre que se pueda analizar*. Un error tipográfico, un verbo
desconocido, una regex rota o una distribución de teclado inexistente hacen
fallar toda la recarga: el error aparece durante diez segundos en un banner rojo
en la parte superior de la pantalla y se escribe en `session.log`, y la
**configuración anterior sigue activa**.

**Solución.** Corrige el archivo y vuelve a guardarlo. Para comprobar un
archivo antes de que entre en vigor, o desde un script o un hook del editor:

```sh
atlaswm --check-config ~/.config/atlaswm/config.kdl
```

Imprime `ok` o el error, y en caso de error sale con un código distinto de cero.
`atlasctl default-config` imprime la configuración por defecto completa, de donde
puedes copiar la sintaxis exacta.

**Una vez resuelto:** no aparece el banner rojo, y el cambio se aplica menos de
un segundo después de guardar.

## Una app X11 no se mueve ni cambia de tamaño, o un menú sale mal colocado {#problemas-con-apps-de-xwayland}

**Qué pasa.** Las apps X11 (Steam, Discord, toolkits antiguos) funcionan con
XWayland, que atlaswm arranca él mismo; `echo $DISPLAY` en un terminal imprime
`:N`. Una ventana X11 tilada ignora los movimientos y redimensionados que pide,
porque la disposición decide su tamaño, igual que con una ventana Wayland. Las
superficies override-redirect (algunos menús y tooltips) se colocan lo mejor
posible cuando el plano está desplazado o con zoom.

**Solución.** Haz flotante la ventana (`Mod+space`, o una regla `float #true`)
para moverla y redimensionarla libremente. Si un menú sigue saliendo mal
colocado, informa de ello con el nombre de la app.

**Una vez resuelto:** la ventana flotante se mueve y cambia de tamaño como
cualquier ventana flotante.

## Registros e informes {#logs-and-reporting}

- **En modo anidado:** los mensajes salen en el terminal desde el que lanzaste
  atlaswm.
- **En una sesión:** stderr va a `$XDG_STATE_HOME/atlaswm/session.log`
  (`~/.local/state/atlaswm/session.log`), y el de la ejecución anterior a
  `session.log.old`. Su línea `atlaswm starting` indica la build (`rev=`) y,
  con NVIDIA, la versión del driver.
- **Cuando una tecla no hace lo que esperas:** `debug { trace #true }` en la
  configuración escribe una traza de acciones en `trace.log`, junto a
  `session.log`. Puedes dejarla activada.
- **Cuando atlaswm se detiene por un error interno** (un pánico, o el
  watchdog de la GPU): antes escribe sus últimas 256 líneas de traza en
  `session.log`, aunque la traza esté desactivada.

Para informar de un problema, abre una incidencia en
[GitHub](https://github.com/elfangor/atlaswm/issues) con lo que hiciste, lo que
viste, la línea `atlaswm starting` y el final de `session.log` (o la salida del
terminal, en modo anidado).
