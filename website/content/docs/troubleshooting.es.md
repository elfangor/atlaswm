+++
title = "Solución de problemas"
description = "Los problemas más habituales al empezar: EGL y dmabuf en NVIDIA, el tema del cursor, el modo anidado bajo Hyprland, compartir pantalla y el entorno del portal, y la latencia al lanzar clientes."
weight = 200

[extra]
family = "resolve"
+++

Esta página reúne soluciones a los problemas que aparecen en la práctica. En caso
de duda, lee primero el registro de la sesión: una sesión real redirige stderr a
`$XDG_STATE_HOME/atlaswm/session.log` (`~/.local/state/atlaswm/session.log`, y
`.old` para la ejecución anterior). Si un atajo no hace lo que esperas, activa
`debug { trace #true }` para obtener una traza de acciones.

## NVIDIA

El backend DRM de atlaswm se desarrolla y se usa a diario en una GeForce RTX 3080
(Ampere) con los módulos de kernel abiertos `nvidia-open`, así que esa combinación
funciona en esa tarjeta concreta. Conviene saber lo siguiente.

**EGL lo proporciona el driver del sistema.** El EGL de NVIDIA se carga desde
`/run/opengl-driver` (la ruta del driver en NixOS) a través de GLVND, así que la
sesión no necesita envolverse con `nixGL`. `nvidia-drm.modeset=1` debe estar
activado; si ya usas algún compositor de Wayland, lo está.

**dmabuf y explicit sync van juntos.** atlaswm anuncia `zwp_linux_dmabuf_v1`
*junto con* `wp_linux_drm_syncobj_manager_v1` (explicit sync). En NVIDIA los dos
son inseparables: el egl-wayland de NVIDIA toma su dispositivo de renderizado del
global de dmabuf y después usa dmabuf con explicit sync. Si se anuncia dmabuf
*sin* explicit sync, la inicialización de EGL de los clientes NVIDIA falla con
`EGL_BAD_ALLOC` / "failed to allocate resources", y los clientes GL (kitty…) no
arrancan. atlaswm anuncia ambos, así que el problema está resuelto. Se menciona
aquí porque, si alguna vez ves esos errores de asignación de EGL en `session.log`,
es lo primero que hay que revisar.

**Advertencias inofensivas.** Las advertencias `MESA-LOADER` / `libEGL … fd -1`
aparecen porque el cargador de Mesa sondea y falla antes de que el EGL de NVIDIA
se cargue bien. Son ruido y no indican ningún fallo. La advertencia
`Unable to become drm master` con logind también es inofensiva: solo afecta al
traspaso de master al cambiar de VT, y un kernel moderno concede el modeset.

**Un bloqueo total de la GPU no suele deberse a atlaswm.** En la máquina de
desarrollo (una NVIDIA RTX 3080), los bloqueos que obligaban a reiniciar
venían con errores NVIDIA Xid en el registro del kernel (`journalctl -k`). Las
pruebas descartaron la versión del driver, el módulo de kernel abierto y el
firmware GSP; quedan como sospechosos los ajustes de la plataforma (IOMMU,
gestión de energía de PCIe, estados C de la CPU). atlaswm está preparado para los cuelgues de GPU: si el renderizado
falla de forma continuada, te devuelve limpiamente al greeter en unos 5 s, con un
error claro en `session.log`, en vez de dejarte en una sesión congelada sin
ninguna explicación. No puede *desbloquear* la GPU, porque para eso hay que
reiniciar, pero no te quedas delante de una pantalla negra sin saber qué pasa.

## El cursor parece una simple flecha de X

El backend DRM dibuja su propio cursor y carga el tema XCursor indicado en
`XCURSOR_THEME` / `XCURSOR_SIZE`. Si ves la flecha por defecto, define esas
variables con tu tema (por ejemplo, un cursor de catppuccin) en el entorno de la
sesión. (En el backend anidado el cursor lo dibuja el anfitrión, así que esto solo
afecta a la sesión real.)

## Anidado bajo Hyprland (y otros anfitriones)

El modo anidado es el que se usa para desarrollar, y tiene algunas
particularidades:

- **`Mod` es Alt en modo anidado.** En modo anidado, `mod "auto"` equivale a Alt,
  para no chocar nunca con los atajos de Super del anfitrión. Si un atajo no
  responde, comprueba si el compositor anfitrión se quedó antes con esa
  combinación.
- **Algunos atajos del anfitrión tienen prioridad.** Una combinación que el
  compositor anfitrión tiene asignada de forma global puede no llegar nunca a
  atlaswm. Elige atajos que el anfitrión no use, o prueba en una sesión real los
  que entran en conflicto.
- **Distribución de teclado.** En modo anidado se usa `XKB_DEFAULT_LAYOUT`
  mientras no pongas `input { xkb-layout "fr" }` en la configuración. Si pruebas
  atajos en azerty, no des por hecho una distribución qwerty.

## Compartir pantalla

atlaswm captura la pantalla con **wlr-screencopy**, tanto por shm como por dmabuf
sin copia, y respeta la exclusión del cursor. Para el flujo de desktop-portal
(Google Meet, Discord, la captura PipeWire de OBS) se apoya en
xdg-desktop-portal-wlr (xdpw), que se encarga del portal de D-Bus, del selector y
del flujo de PipeWire.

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

**El entorno de activación.** D-Bus/systemd arranca xdg-desktop-portal con su
propio entorno. Para que el portal dirija ScreenCast al backend wlr, ese entorno
debe contener `XDG_CURRENT_DESKTOP=atlaswm`. En una sesión real, atlaswm lo añade
con `dbus-update-activation-environment`, igual que las sesiones de sway o
Hyprland. Si compartir sigue fallando con "must be authorized to share your
screen" aunque lo hayas permitido, lo más probable es que la interfaz ScreenCast
no se expusiera porque faltaba esa variable. Comprueba que estás en una sesión
iniciada después de la última reconstrucción. La causa habitual es un compositor
antiguo que sigue en ejecución desde antes de reconstruir. Reinicia el equipo
después de reconstruir: con greetd, cerrar sesión y volver a entrar arranca la
build antigua.

**Si el portal no llega a arrancar**, comprueba que el target de la sesión está
activo: `systemctl --user status atlaswm-session.target`. Las versiones
recientes de xdg-desktop-portal solo arrancan dentro de un
`graphical-session.target` activo, que atlaswm activa mediante
`atlaswm-session.target`. La unidad viene con el paquete de atlaswm, así que el
paquete tiene que estar instalado donde systemd pueda encontrarla. En NixOS,
añade el paquete a `environment.systemPackages` (consulta
[Instalación](@/docs/installation.es.md)). Después de actualizar atlaswm,
reinicia el equipo en lugar de cerrar sesión y volver a entrar: greetd sigue
arrancando la build antigua hasta que reinicias.

**Dos monitores.** La captura de un monitor completo funciona. El monitor se elige
en el selector del portal, un selector `slurp`/dmenu que lanza xdpw.

**Si xdpw no arranca** con
`Compositor supports neither ext_image_copy_capture or wlr_screencopy!`, el error
apunta a un binario antiguo: xdpw necesita tanto `zwlr_screencopy_manager_v1`
*como* `zwp_linux_dmabuf_v1`, y atlaswm anuncia ambos. Borra el estado de
fallo de systemd con `systemctl --user reset-failed xdg-desktop-portal-wlr` y
vuelve a iniciar sesión con la build actual.

Puedes comprobar la captura por tu cuenta con herramientas que lanzas tú mismo:
`grim` (salida completa, o una región con `-g "x,y wxh"`), `grim -o DP-1` (un
monitor) y `wf-recorder` capturan fotogramas con la orientación correcta.

## Los clientes GL tardan en arrancar

En NVIDIA, el retraso que se nota al abrir cada cliente GL (un terminal, un
navegador) se debe al sondeo de EGL de Mesa, que falla antes de que el EGL de
NVIDIA se cargue bien (unos 300 ms por cliente). No tiene más consecuencias: el
cliente arranca. (Se probó a fijar glvnd para saltarse el sondeo de Mesa, pero se
revirtió porque rompía EGL tras una reconstrucción empaquetada. Es una
compensación conocida, no un error que se pueda corregir en la configuración.)

## Un cambio de configuración no se aplicó

La configuración se recarga en vivo menos de un segundo después de guardarla,
*siempre que se pueda analizar*. Un error tipográfico, un verbo desconocido, una
regex rota o una distribución de teclado inexistente hacen fallar toda la recarga:
el error aparece durante diez segundos en un banner rojo en la parte superior de
la pantalla y se escribe en `session.log`, y la **configuración anterior sigue
activa**. Corrige el archivo y guárdalo para volver a aplicarla.

Para comprobar un archivo antes de que entre en vigor, o desde un script o un
hook del editor:

```sh
atlaswm --check-config ~/.config/atlaswm/config.kdl
```

Imprime `ok` o el error, y en caso de error sale con un código distinto de cero.
`atlasctl default-config` imprime la configuración por defecto completa, de donde
puedes copiar la sintaxis exacta.

## Problemas con apps de XWayland

atlaswm ejecuta apps X11 (Steam, Discord, toolkits antiguos) mediante XWayland,
sin configuración adicional. `echo $DISPLAY` en un terminal debería imprimir `:N`.
Las ventanas X11 tiladas ignoran los movimientos y redimensionados que pide el
cliente, porque la disposición controla la geometría del tilado, igual que en
Wayland. Para moverlas o redimensionarlas libremente, hazlas flotantes
(`Mod+space` o una regla `float #true`). Las superficies override-redirect
(algunos menús y tooltips) se colocan lo mejor posible cuando el plano está
desplazado o con zoom.
