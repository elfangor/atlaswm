+++
title = "Primer arranque"
description = "Cinco minutos en una ventana de tu escritorio actual: dos terminales, una fila nueva, alejar el zoom hasta ver todo el plano y volver, y salir. Sin configuración que escribir."
weight = 10

[extra]
family = "start"
+++

Esta página ejecuta atlaswm en una ventana de tu escritorio actual: nada
sustituye a tu sesión. Cada paso dice desde dónde empiezas, qué pulsar, qué
deberías ver y qué hacer si no ocurre.

`Mod` es **Alt** en modo anidado y **Super** en una sesión (con el
`mod "auto"` por defecto). Esta página escribe `Mod`: aquí, anidado, pulsa
**Alt**.

## 1. Antes de empezar

Necesitas una sesión gráfica y uno de estos terminales: foot, alacritty, kitty o
weston-terminal (o define `$ATLASWM_TERM` con el tuyo).

En NixOS, con los flakes activados y un teclado español, arranca atlaswm así:

```sh
XKB_DEFAULT_LAYOUT=es nix run github:elfangor/atlaswm/v0.2.2
```

La primera vez se compila desde el código fuente, lo que lleva un rato. Después
se abre una ventana vacía. Esa pantalla vacía es normal: es el **plano**, donde
viven las ventanas, y la ventana muestra una parte de él, la **vista**.

**¿Por qué `XKB_DEFAULT_LAYOUT=es`?** En modo anidado, atlaswm no sigue la
distribución de tu escritorio: usa la que indica `XKB_DEFAULT_LAYOUT`, o el
qwerty estadounidense. Pon la tuya delante del comando (`es`, `latam`…, o nada
con un teclado qwerty de EE. UU.). Sin ella, `Mod+z` puede caer en otra tecla.

Otras formas de empezar:

- **¿Ya lo has clonado, en NixOS?** Ejecuta `nix develop -c cargo run -p atlaswm`
  en el repositorio.
- **¿No usas NixOS?** El paquete de Nix busca el driver gráfico donde lo instala
  NixOS, así que compila desde el código fuente
  ([Debian y otras distribuciones](@/docs/installation.es.md#debian-y-otras-distribuciones))
  hasta la línea `cargo build`: un arranque anidado no necesita nada más. Luego
  ejecuta `XKB_DEFAULT_LAYOUT=es target/release/atlaswm` desde tu escritorio.

Si no se abre ninguna ventana, el terminal desde el que lo lanzaste dice por
qué; consulta [Solución de problemas](@/docs/troubleshooting.es.md).

## 2. Dos terminales

- **Punto de partida:** el plano vacío. Haz clic dentro de la ventana de atlaswm
  para que reciba tu teclado.
- **Pulsa `Mod+Return`:** se abre un terminal en una columna, la mitad de ancha
  que la ventana.
- **Pulsa `Mod+Shift+Return`:** se abre un segundo terminal **debajo** del
  primero, en la misma columna, y recibe el foco (el borde brillante).
- **Si no se abre nada:** atlaswm no encontró un terminal (lo registra como
  `no terminal emulator found`); instala uno de los cuatro de arriba o define
  `$ATLASWM_TERM`. Si la tecla no hace nada en absoluto, consulta el paso 4.

## 3. Una fila nueva y luego todo el plano

- **Punto de partida:** los dos terminales, con el foco en el de abajo.
- **Pulsa `Mod+Shift+j`:** el terminal de abajo sale de la columna y empieza una
  **fila nueva** debajo. La vista lo sigue, así que el primer terminal queda
  arriba, fuera de la vista. Las columnas avanzan a lo ancho de una fila y las
  filas se apilan hacia abajo en el plano: esa es la segunda dimensión.
  (`Mod+Shift+k` lo devuelve arriba, a la primera fila, como columna propia.)
- **Pulsa `Mod+z` dos veces:** la vista se aleja al 50 % y luego muestra todo el
  plano, con los dos terminales a la vista. Siguen activos: haz clic en uno para
  darle el foco.
- **Pulsa `Mod+Shift+z` dos veces:** vuelves al 100 %, donde estabas.
- **Si `Mod+z` hace otra cosa, o nada:** tu distribución de teclado no es la
  que usa atlaswm (consulta el paso 1). Con otra distribución, una tecla puede
  abrir un submap (como `pan`), que se queda con tus teclas hasta que pulses
  `Escape`. Un tercer `Mod+z` abre la vista general de todos los planos;
  `Mod+Shift+z` la cierra.

## 4. Para orientarte

- **Pulsa `Mod+F1`:** la lista de todos los atajos. `Escape` la cierra.
- **Pulsa `Mod+Shift+e`:** atlaswm pide a cada ventana que se cierre y luego
  sale. Si una aplicación mantiene su ventana abierta (para preguntar si guardar,
  por ejemplo), un aviso la nombra; pulsa `Mod+Shift+e` otra vez para salir de
  todos modos.
- **Si `Mod` no hace nada:** haz clic primero dentro de la ventana de atlaswm.
  Si una tecla sigue sin hacer nada, puede que tu escritorio se quede ese atajo
  (KDE abre su lanzador con Alt+F1, por ejemplo);
  [Atajos de teclado](@/docs/keybindings.es.md) lista cada tecla y su acción.

## 5. ¿Y ahora?

- **Reconstruir el escritorio espacial:** la receta
  [centro espacial y satélites](@/docs/recipe-spatial-hub.es.md) da a cada zona
  de tu trabajo un lugar en el plano y una tecla para ir allí.
- **Probarlo como sesión:** [Instalación](@/docs/installation.es.md) explica cómo
  mantener disponible tu sesión actual mientras pruebas atlaswm en tu hardware.
