+++
title = "Instalación"
description = "Ejecuta atlaswm anidado en una ventana para probarlo y luego instálalo como sesión de inicio: con el flake en NixOS, o compilado con cargo en Debian y otras distribuciones."
weight = 20
+++

atlaswm se ejecuta de dos formas. **Anidado**, se abre en una ventana bajo tu
compositor actual: es la forma más rápida de probarlo y la habitual para
desarrollarlo. Como **sesión de inicio**, funciona directamente sobre la GPU
(DRM/KMS) y lo eliges en la pantalla de inicio de sesión. El binario y la
config son los mismos; el backend se elige al arrancar.

## Anidado (vía de desarrollo)

atlaswm se abre en una ventana bajo tu compositor Wayland actual (Hyprland,
sway, GNOME, …) y ejecuta todo dentro de ella: tilado, planos, zoom y lo demás.
En modo anidado, `Mod` es **Alt**, porque el compositor anfitrión se queda con
Super; así los atajos de atlaswm no chocan con los del anfitrión.

Con Nix, sin clonar nada (la primera vez se compila desde el código fuente):

```sh
nix run github:elfangor/atlaswm
```

Desde un clon, con flakes de Nix:

```sh
nix develop -c cargo run -p atlaswm        # abre la ventana del compositor anidado
nix develop -c cargo test --workspace      # la batería de pruebas
```

`nix develop` proporciona la cadena de herramientas de Rust y las bibliotecas
del sistema que necesita Smithay (libinput, libxkbcommon, udev, EGL/GBM, …). La
vía de Nix está probada en NixOS. En otra distribución, compila con cargo (consulta
[Debian y otras distribuciones](#debian-y-otras-distribuciones)) y ejecuta
`target/release/atlaswm` desde tu escritorio.

La distribución de teclado sigue las variables de entorno XKB habituales hasta
que la config fije una:

```sh
XKB_DEFAULT_LAYOUT=fr nix develop -c cargo run -p atlaswm   # azerty
```

`Alt+Return` abre `$ATLASWM_TERM` o, si no está definida, el primer terminal
instalado entre foot, alacritty, kitty y weston-terminal.

> Prueba un cambio en modo anidado antes de usarlo como sesión. El renderizado,
> los clientes reales y la sensación de la entrada no se pueden probar con
> pruebas unitarias, y una ejecución anidada no puede romper tu sesión actual.

## Prueba rápida de sesión en TTY

Antes de instalarlo como sesión de inicio, comprueba que el backend DRM
funciona en tu hardware. `scripts/test-drm.sh` (necesita Nix) detiene tu gestor
de inicio de sesión, ejecuta atlaswm sobre la GPU y vuelve a arrancar el gestor
cuando atlaswm termina:

```sh
scripts/test-drm.sh          # 120 s; pasa un número para más, p. ej. 300
```

Ejecútalo desde un **VT aparte** (`Ctrl+Alt+F3`), no desde tu escritorio. Sal
con `Mod+Shift+e`, `Ctrl+C` o un cambio de VT. El script también detiene
atlaswm cuando se acaba el tiempo, así que no puedes quedarte atascado.

## Instalar como sesión de greeter (flake de NixOS)

El paquete del flake instala:

- `atlaswm`, envuelto para que encuentre las bibliotecas que Smithay carga en
  tiempo de ejecución;
- `start-atlaswm`, el lanzador de sesión: define la identidad de la sesión
  (`XDG_CURRENT_DESKTOP=atlaswm` y variables relacionadas) y un tema de cursor
  por defecto, y luego ejecuta `atlaswm --session`;
- `atlasctl`;
- `share/wayland-sessions/atlaswm.desktop`, cuyo `Exec` es `start-atlaswm`;
- `share/systemd/user/atlaswm-session.target`.

Añádelo como entrada del flake y ponlo en `sessionPackages`:

```nix
# entradas del flake:
inputs.atlaswm.url = "github:elfangor/atlaswm";

# en tu configuración de NixOS:
services.displayManager.sessionPackages = [
  inputs.atlaswm.packages.${pkgs.system}.default
];
# también necesario: pone atlasctl en el PATH y añade la unidad
# atlaswm-session.target del paquete a la ruta de unidades de usuario. Sin
# ella, xdg-desktop-portal no arranca y compartir pantalla falla.
environment.systemPackages = [
  inputs.atlaswm.packages.${pkgs.system}.default
];
```

Reconstruye y elige **atlaswm** en tu greeter. Para compilar el binario sin
instalar una sesión:

```sh
nix build .#atlaswm      # → ./result/bin/atlaswm
```

En una sesión de inicio, `mod "auto"` hace que `Mod` sea la tecla **Super**:
`Super+Return` abre una terminal, `Super+h/j/k/l` mueven el foco y
`Super+Shift+e` sale.

### El wrapper de sesión

La identidad de sesión que define `start-atlaswm` importa para los portales: es
la que dirige la compartición de pantalla al backend correcto (consulta
[Solución de problemas](@/docs/troubleshooting.es.md)). Con `--session`, atlaswm
también escribe sus errores en `$XDG_STATE_HOME/atlaswm/session.log` (el
registro de la sesión anterior se guarda como `session.log.old`), así que hay un
registro que leer cuando algo falla.

### Notas sobre NVIDIA

atlaswm se desarrolla y se usa a diario en una NVIDIA RTX 3080 (Ampere) con los
módulos de kernel `nvidia-open`, y el backend DRM funciona en esa tarjeta. En
NixOS, el EGL de NVIDIA lo aporta el driver del sistema a través de
`/run/opengl-driver`, así que la sesión no necesita `nixGL`.
`nvidia-drm.modeset=1` es necesario, como para cualquier compositor Wayland. Si
los clientes GL no arrancan por errores de asignación de EGL, consulta la
[sección NVIDIA de Solución de problemas](@/docs/troubleshooting.es.md#nvidia).

### Consejo sobre el tema de cursor

En una sesión de inicio, atlaswm dibuja el cursor él mismo (en modo anidado lo
dibuja el anfitrión) a partir del tema XCursor que indican `XCURSOR_THEME` y
`XCURSOR_SIZE`. `start-atlaswm` usa Adwaita en tamaño 24 por defecto. Si el
cursor parece una flecha simple de X, ajusta esas variables a tu tema (un
cursor catppuccin, por ejemplo) en el entorno de tu sesión.

## Debian y otras distribuciones

atlaswm también funciona como sesión de GDM en un portátil Intel con Debian
(forky/sid), compilado con cargo contra las bibliotecas de la distribución. Un
atlaswm compilado con Nix no funciona allí como sesión de inicio: busca el
backend GBM de la GPU en `/run/opengl-driver`, que solo existe en NixOS, y la
pantalla de inicio de sesión vuelve enseguida.

Los nombres de paquete de abajo son los de Debian; salen de la lista de
dependencias del flake. Instala las dependencias de compilación, una terminal y
Xwayland para las aplicaciones X11:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libinput-dev \
  libudev-dev libseat-dev libgbm-dev libegl-dev libgles-dev libdrm-dev \
  libwayland-dev libpixman-1-dev libdisplay-info-dev xwayland foot
```

También necesitas un Rust estable reciente. Si el `rustc` de la distribución es
demasiado antiguo para las dependencias, instala la versión actual con
[rustup](https://rustup.rs). Compila fuera de `nix develop`, para que el binario
use las bibliotecas del sistema:

```sh
cargo build --release
sudo install -m755 target/release/atlaswm target/release/atlasctl /usr/local/bin/
```

Si `target/` contiene una compilación anterior de Nix, ejecuta antes
`cargo clean`: mezclar las dos cadenas de herramientas falla con
`E0460 found possibly newer crate`.

Después instala el lanzador de sesión, la entrada de sesión y el target de
systemd que permite arrancar a xdg-desktop-portal (necesario para compartir
pantalla):

```sh
sudo install -m755 contrib/session/start-atlaswm-debian /usr/local/bin/
sed 's|^Exec=.*|Exec=/usr/local/bin/start-atlaswm-debian|' \
  wayland-sessions/atlaswm.desktop \
  | sudo tee /usr/share/wayland-sessions/atlaswm.desktop > /dev/null
sudo install -Dm644 systemd/atlaswm-session.target \
  /usr/local/lib/systemd/user/atlaswm-session.target
```

Cierra la sesión y elige **atlaswm** en la pantalla de inicio.
`start-atlaswm-debian` define la misma identidad de sesión y los mismos valores
de cursor que `start-atlaswm`, y añade `~/.nix-profile/bin` al `PATH`. En el
portátil, Nix solo aporta programas auxiliares (waybar, mako, swaybg) que la
config arranca con `spawn-at-startup`; atlaswm en sí es la compilación de cargo.

Para compartir pantalla, instala también `xdg-desktop-portal-wlr`; consulta
[Solución de problemas](@/docs/troubleshooting.es.md#compartir-pantalla).

## Lo que obtienes en cualquier caso

Tilado sobre un conjunto de planos infinitos (columnas, filas, pestañas,
divisiones recursivas), ventanas flotantes y a pantalla completa,
desplazamiento de la vista en X y en Y, cambio de tamaño con teclado y ratón,
pasos de zoom que terminan en una vista de todo el plano, **wlr-layer-shell**
para barras y lanzadores (waybar, eww, fuzzel), XWayland y compartir pantalla.
Todo se configura y se recarga en vivo.

Siguiente: la [primera ejecución](@/docs/first-run.es.md), luego la
[configuración](@/docs/configuration.es.md).
