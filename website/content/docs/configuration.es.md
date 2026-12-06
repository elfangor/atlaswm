+++
title = "Configuración"
description = "Un solo archivo KDL, recargado en vivo, controla la tecla mod, la entrada, los atajos, los submodos, la apariencia, las animaciones, las reglas y más."
weight = 110

[extra]
family = "reference"
+++

atlaswm lee un solo archivo: `$XDG_CONFIG_HOME/atlaswm/config.kdl` (es decir,
`~/.config/atlaswm/config.kdl`). Está escrito en [KDL](https://kdl.dev) y se
**recarga en vivo** menos de un segundo después de guardarlo. Un error nunca tumba
la sesión: la última configuración válida sigue activa, y el error se muestra
durante diez segundos en un banner rojo en la parte superior de la pantalla. El
archivo solo necesita las líneas que quieras cambiar; para todo lo demás se usan
los valores por defecto compilados.

{{ shot(name="config-error", alt="Una franja roja en la parte superior de la pantalla avisa de un error de configuración.", caption="Una errata en la config. La franja indica el problema y la config anterior sigue activa.") }}

Para partir de una base documentada:

```sh
atlasctl default-config > ~/.config/atlaswm/config.kdl
```

`atlasctl default-config` pide el texto a la sesión en marcha. Antes de tu
primera sesión, cópialo de la [referencia de
configuración](https://github.com/elfangor/atlaswm/blob/master/docs/config-reference.md).

## Cómo se fusiona

Un archivo ausente o vacío equivale a todos los valores por defecto.

- **Las secciones sobrescriben.** Con `appearance { border-width 0 }` solo cambia
  esa clave; el resto de `appearance` conserva sus valores por defecto.
- **Los atajos se fusionan.** Si usas el mismo patrón de tecla que un atajo por
  defecto, lo sobrescribes; un patrón nuevo se añade a los existentes. No hace
  falta repetir todos los atajos por defecto.
- **Una configuración inválida no se aplica.** Con un error tipográfico, un verbo
  desconocido, una expresión regular rota o una distribución de teclado que no
  existe, la recarga falla, el error aparece en pantalla y en el registro, y la
  configuración cargada antes sigue activa. Corrige el archivo y guárdalo para
  volver a aplicarlo. Para comprobar un archivo sin aplicarlo, ejecuta
  `atlaswm --check-config [path]`.

Dos detalles sobre las teclas:

- Los atajos se asocian a la **tecla física** que lleva el símbolo: `Mod+1` es la
  tecla con el 1, incluso en azerty, y `Mod+q` es la tecla que escribe `q` en tu
  distribución. Bloq Mayús y Bloq Num nunca afectan a los atajos.
- Para usar azerty sin las variables de entorno `XKB_DEFAULT_*`, pon
  `input { xkb-layout "fr" }`.

## Los bloques principales

Esta tabla resume qué controla cada bloque. Todos son opcionales; si omites uno,
se usan sus valores por defecto.

| Bloque | Qué controla |
|---|---|
| `mod "auto"` | El modificador que usan todos los atajos. `auto` es Alt en modo anidado y Super en una sesión real. Puedes fijarlo con `alt` o `super`. |
| `input { … }` | Distribución, variante y opciones de XKB, `repeat-delay` / `repeat-rate` del teclado, y los ajustes `mouse { }` / `touchpad { }`. Consulta [Dispositivos de entrada](@/docs/input.es.md). |
| `pan-step 200` | Píxeles que avanza cada acción de paneo. |
| `gaps 0` | Espacio (px) entre ventanas tiladas. Con `0` no hay espacio. |
| `zoom-steps 1.0 0.5` | La escalera de zoom: factores descendentes en `(0, 1]`, al menos uno. El ajuste al plano se añade siempre como último peldaño, y se salta un peldaño que alejaría más que él. |
| `resize { step-px step-share }` | Paso del redimensionado por teclado. `step-px`: en píxeles para los objetivos absolutos (ancho de columna, alto de fila, flotantes), mayor que 0. `step-share`: fracción de la proporción para los ponderados (divisiones, celdas), estrictamente entre 0 y 0,5. |
| `animations { enable duration-ms curve }` | Suavizado del paneo, el zoom y el movimiento de ventanas. Con `enable #false` (o `duration-ms 0`) los cambios son instantáneos. |
| `gestures { … }` | Cuántos dedos usan los gestos del touchpad y de la pantalla táctil para desplazar, cambiar de plano y hacer zoom. Consulta [Dispositivos de entrada](@/docs/input.es.md#gestos-del-touchpad). |
| `layout { min-size }` | El ancho mínimo de columna y el alto mínimo de fila (px) que permite un redimensionado. |
| `debug { trace #false }` | Si está activado, añade cada acción y su objetivo resuelto a `~/.local/state/atlaswm/trace.log`. |
| `appearance { … }` | Colores de la barra de pestañas, ancho y colores del borde de las ventanas, resaltado del objetivo de redimensionado, y fuente, tamaño, colores y teclas de las insignias de salto a ventana. Consulta [Aspecto y animaciones](@/docs/appearance.es.md). |
| `binds { … }` | La tabla de atajos, con un `"<pattern>" "<action>"` por línea. Consulta [Atajos](@/docs/keybindings.es.md). |
| `submaps { … }` | Tablas de atajos modales (resize / planes / pan / las tuyas). Consulta [Atajos](@/docs/keybindings.es.md#submodos). |
| `rules { … }` | Reglas de ventana: reconocen ventanas por app-id o título (regex) y fijan el plano de destino, las etiquetas, open-as-tab, el modo flotante o el tamaño. Consulta [Conceptos](@/docs/concepts.es.md#reglas-de-ventana). |
| `anchors { … }` | Marcadores de vista con nombre, definidos de antemano en el plano 1. Consulta [Conceptos](@/docs/concepts.es.md#anclas). |
| `spawn-at-startup "cmd" "args"…` | Lanza un programa una vez al iniciar la sesión (una barra, un fondo de pantalla…). Se puede repetir; no vuelve a ejecutarse con la recarga en vivo. |
| `outputs { … }` | Coloca los monitores según el nombre de su conector y fija para cada uno el plano inicial, la rotación, la escala, el modo de pantalla y la frecuencia de actualización variable. Consulta [Varios monitores](@/docs/multi-monitor.es.md). |
| `idle { timeout command }` | Bloqueo automático integrado: tras `timeout` segundos de inactividad, ejecuta `command` (tu bloqueador). Está desactivado por defecto. Consulta [Bloqueo y sesión](@/docs/session.es.md). |

## Una configuración mínima

Pocas veces hacen falta más de unas cuantas líneas. Un punto de partida habitual:

```kdl
mod "super"
gaps 8

input {
    xkb-layout "fr"
}

animations {
    enable #true
    duration-ms 150
    curve "ease-out-cubic"
}

spawn-at-startup "waybar"
spawn-at-startup "swaybg" "-i" "/path/to/wallpaper.png"

binds {
    "Mod+d" "spawn:wofi --show drun"
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"
}
```

Esta configuración conserva todos los atajos por defecto y añade dos propios, elige
Super como mod, activa espacios de 8 px y las animaciones, configura azerty y
lanza al inicio una barra y un fondo de pantalla.

## La referencia completa

La referencia de configuración recoge todas las claves, cada una con su valor por
defecto compilado y un comentario en línea. Es una copia literal de
`DEFAULT_CONFIG`, y un test unitario impide que se desincronice del código. Es la
lista oficial:

- En el repositorio: [`docs/config-reference.md`](https://github.com/elfangor/atlaswm/blob/master/docs/config-reference.md)
- O desde una sesión en marcha, con `atlasctl default-config`

Copia de la referencia la sintaxis exacta de `rules`, `anchors`, `outputs`,
`idle`, los verbos de proporción de ancho y alto, las marcas, los grupos y lo
demás. Todo aparece como ejemplos comentados que puedes descomentar y editar.
