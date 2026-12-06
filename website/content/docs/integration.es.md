+++
title = "Integración"
description = "Barras y paneles con wlr-layer-shell, los módulos de waybar atlas-submap y atlas-plane, y cómo controlar atlaswm desde scripts por IPC con atlasctl."
weight = 170

[extra]
family = "reference"
+++

atlaswm funciona con las herramientas habituales de Wayland. Las barras, los
paneles y los lanzadores se anclan mediante wlr-layer-shell. Todo el estado se
puede consultar, o recibir como flujo de eventos, por un socket IPC en JSON, así
que una barra o un script siempre sabe qué está haciendo el compositor.

## Barras y paneles (wlr-layer-shell)

atlaswm implementa **wlr-layer-shell** (`zwlr_layer_shell_v1`). Gracias a eso, las
barras, los paneles y los lanzadores (waybar, eww, fuzzel, wofi…) se anclan a un
borde del monitor, reservan espacio, se dibujan en el orden z correcto y reciben
la entrada del puntero y del teclado. Las zonas exclusivas reducen el área de
tilado para que las ventanas no queden debajo de la barra. Las superficies de
layer pertenecen a la *salida* y no al plano, así que una barra nunca se desplaza
ni hace zoom con el lienzo.

Lanza tu barra y tu fondo de pantalla al inicio de la sesión con
`spawn-at-startup`:

```kdl
spawn-at-startup "waybar"
spawn-at-startup "swaybg" "-i" "/path/to/wallpaper.png"
```

> **Fondo de pantalla:** usa `swaybg` o cualquier otra herramienta de fondos que
> funcione con layer-shell. `hyprpaper` necesita el IPC de Hyprland y aquí no
> funciona.

## waybar

Los módulos integrados de waybar (reloj, red, pulseaudio, bandeja, batería…)
funcionan sin cambios. Los módulos **específicos de Hyprland**
(`hyprland/workspaces`, `hyprland/submap`, `hyprland/window`) no funcionan, porque
necesitan el IPC de Hyprland. El repositorio incluye en
[`contrib/waybar/`](https://github.com/elfangor/atlaswm/tree/master/contrib/waybar)
reemplazos que usan el IPC propio de atlaswm.

### Indicador de submodo activo (`atlas-submap`)

Muestra qué submodo modal está activo (resize / planes / pan / …), para que nunca
te quedes en uno sin darte cuenta. Cubre el hueco que deja `hyprland/submap`, que
hay que desactivar. Cuando no hay ningún submodo activo, queda en blanco. Funciona
**por eventos** a través de `atlasctl subscribe`: no hace sondeo y se reconecta si
atlaswm se reinicia.

Necesita `atlasctl` en el `PATH` y `jq`. Copia el script en una ruta desde la que
se pueda ejecutar y añade un módulo personalizado continuo. El módulo no lleva
`interval`, porque el script emite un flujo continuo:

```jsonc
"custom/atlas-submap": {
    "exec": "/home/you/.config/waybar/atlas-submap",
    "return-type": "json"
}
```

Añade `"custom/atlas-submap"` a una lista `modules-*` (por ejemplo `modules-left`,
donde solía estar `hyprland/submap`). Opcionalmente, en `style.css`:

```css
#custom-atlas-submap.active { color: @peach; font-weight: bold; }
```

### Indicador de plano (`atlas-plane`)

Muestra todo el pool de planos (por ejemplo `0 1 2 3`) y resalta el que se ve en
ese momento en el monitor, igual que un indicador de workspaces pero para los
planos. También funciona por eventos. Sin argumentos sigue el plano del monitor
activo, lo que basta para una sola barra compartida. Para tener un indicador por
monitor, pásale un nombre de conector (`atlas-plane DP-1`) y ejecuta una barra por
salida.

Los números son identificadores de plano. Empiezan en 0 y no cambian cuando se
cierra otro plano, así que pueden no coincidir con la posición, contada desde 1,
que usan `plane-switch:<n>` y `Mod+1`…`Mod+0`.

```jsonc
"custom/atlas-plane": {
    "exec": "/home/you/.config/waybar/atlas-plane",
    "return-type": "json"
}
```

Las instrucciones completas de configuración de los dos scripts están en
[`contrib/waybar/README.md`](https://github.com/elfangor/atlaswm/blob/master/contrib/waybar/README.md).

## IPC: `atlasctl`

El compositor escucha en un socket Unix en
`$XDG_RUNTIME_DIR/atlaswm/<wayland-socket>.sock` (JSON delimitado por saltos de
línea, un objeto por línea) y exporta la ruta completa como **`ATLASWM_SOCKET`** a todos los
procesos que lanza. `atlasctl` usa esa variable si está definida y, si no, el
único socket que haya en `$XDG_RUNTIME_DIR/atlaswm/`. Por eso funciona desde
cualquier terminal de la sesión, y desde fuera mientras solo se ejecute un
atlaswm. Si hay dos (un atlaswm anidado junto a tu sesión, o el socket que dejó
uno que falló), se detiene con `multiple atlaswm sockets in …`: pon entonces la
ruta correcta en `ATLASWM_SOCKET`. Tiene tres verbos:

```sh
atlasctl action submap-enter:resize   # despacha cualquier cadena de acción asignable
atlasctl query windows | jq     # consulta de un disparo
atlasctl subscribe              # transmite eventos, un objeto JSON por línea
```

### `action`

Acepta el mismo vocabulario que los atajos de la configuración: **todo lo que se
puede asignar a una tecla se puede invocar**. Por ejemplo
`atlasctl action window-tag-toggle:work`, `atlasctl action plane-switch:3` o
`atlasctl action overview-toggle`. Así se controla el compositor desde scripts o
se conecta con herramientas externas.

### `query`

Consulta puntual del estado. Las consultas disponibles son:

```text
windows  focused  viewport  submap  mod  planes  tags
gather   summon   overview  anchors marks binds  version
```

`atlasctl query windows | jq` devuelve cada ventana con su `id`, `app_id`,
`title`, `plane` y `tags`, más los indicadores de flotante y de pantalla completa.
Con eso basta para agrupar, contar o seleccionar ventanas desde un script. Otras
formas de resultado:

- `planes`: el pool en orden, cada plano con su `id`, su `name` (o null),
  `active`, `windows` (un número) y `focused` (un id de ventana o null).
- `tags`: filas `{name, windows}` ordenadas por nombre. Una etiqueta solo existe
  mientras alguna ventana la lleva.
- `viewport`: `x`, `y`, `w`, `h` y el factor de `zoom` actual.
- `overview` devuelve `true` o `false`; `gather` y `summon` devuelven la etiqueta
  activa, o `null`.
- `binds`: la tabla de atajos resuelta (`mod`, `binds`, `submaps`) en JSON.

### `subscribe`

Abre un flujo de eventos en vivo. La **primera línea es siempre una instantánea**
del estado actual
(`{"event":"snapshot","submap":null,"mod":"super","focused":3,"active_plane":0,…}`),
así que una barra arranca con el estado correcto sin tener que consultar primero y
suscribirse después. La instantánea también incluye `gather`, `summon` y
`overview` (los mismos valores que las consultas), `planes` (los ids del pool) y
`outputs` (el plano de cada pantalla). A partir de ahí, los eventos llegan a
medida que ocurren:

| evento | carga útil | valores de `change` |
|---|---|---|
| `submap` | `{"state":"enter","name":"resize"}` / `{"state":"exit"}` | |
| `focus` | `{"id":3}` / `{"id":null}` | |
| `window` | `{"id":3,"change":…}` | `mapped`, `closed`, `float-on`/`-off`, `fullscreen-on`/`-off`, `urgent-on`/`-off` |
| `plane` | `{"change":…,"id":N}` | `switch`, `created`, `closed` |
| `output-plane` | `{"output":"DP-1","plane":N}` | |
| `tag` | `{"id":N,"tag":"work","change":…}` | `added`, `removed` |
| `gather` | `{"tag":"work","change":…}` | `enter`, `dismiss` |
| `summon` | `{"tag":"comms","change":…}` | `enter`, `dismiss` |
| `overview` | `{"change":…}` | `enter`, `exit` |
| `anchor` | `{"change":…,"plane":N,"name":"hub","x":0,"y":0}` | `set`, `cleared` |
| `mark` | `{"change":…,"scope":"local","name":"a"}` | `set`, `cleared` |
| `config` | `{"change":"reloaded"}` / `{"change":"error","message":"…"}` | `reloaded`, `error` |

`window-tag-clear` emite un evento `removed` por cada etiqueta que quita. Cerrar
una ventana no emite eventos `tag`: su evento `window` `closed` ya lo cubre.

Ningún cliente puede dañar la sesión. Un suscriptor que deja de leer se
desconecta, una línea mal formada recibe una respuesta `{"error":…}` sin que se
cierre la conexión, y el compositor nunca se bloquea por el IPC. Los códigos de
salida son `0` si todo va bien, `1` si el compositor responde con un error y `2`
si hay un error de uso o de conexión, o si no responde en 5 s (`subscribe`
espera lo que haga falta).

Una acción que la sesión rechaza recibe un error, no un éxito: con la sesión
bloqueada, sin ninguna pantalla conectada, o si la vista general no la ejecuta
(solo ejecuta la navegación). Un script puede comprobar el código de salida.

`atlasctl default-config` imprime la configuración por defecto con comentarios.
Redirígela a `~/.config/atlaswm/config.kdl` para partir de una base documentada.
El comando consulta la sesión en marcha; antes de tu primera sesión, copia el
texto de la [referencia de
configuración](https://github.com/elfangor/atlaswm/blob/master/docs/config-reference.md).

## Diagnóstico: la traza de acciones

Si algo se comporta de forma extraña, activa la traza y reproduce el problema:

```kdl
debug { trace #true }
```

Cada atajo (con su contexto de submodo), resultado de redimensionado, agarre,
entrada o salida de submodo, mapeo o cierre de ventana y recarga de configuración
se añade a `~/.local/state/atlaswm/trace.log`, que empieza de cero en cada sesión.
Es la forma más rápida de ver *qué acción disparó realmente una tecla y sobre qué
actuó*. Adjunta el archivo cuando informes de un error.
