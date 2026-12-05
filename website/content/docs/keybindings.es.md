+++
title = "Atajos de teclado"
description = "Los atajos por defecto, cómo reasignarlos, los submodos resize y planes, y cómo mod \"auto\" elige Alt o Super."
weight = 100

[extra]
family = "reference"
+++

Cada atajo es una línea del bloque `binds`: `"<key pattern>" "<action>"`. Todos
los atajos de esta página se pueden reasignar. Lo único fijo es que **Escape
siempre sale de un submodo**, y no se puede reasignar para que te quedes
atrapado.

## La tecla mod

```kdl
mod "auto"
```

`Mod` es el modificador que usan todos los atajos. `auto` (el valor por defecto)
equivale a **Alt en modo anidado**, porque el compositor anfitrión se queda con
Super, y a **Super en una sesión real** (el backend DRM). Así no necesitas una
configuración distinta para cada caso. Puedes fijarlo con `mod "alt"` o
`mod "super"`; un valor explícito siempre tiene prioridad. En toda la
documentación, `Mod` es la tecla que resulte de este ajuste.

Los patrones de tecla unen con `+` los modificadores (`Mod`, `Shift`, `Ctrl`,
`Alt`, `Super`) y la tecla (`Return`, `space`, `Tab`, `period`, una letra…). Los
atajos siguen la **tecla física que lleva el símbolo**, en cualquier nivel de tu
distribución: en azerty, `Mod+q` es la tecla que escribe `q`, y `Mod+1` es la
tecla `&`/`1`, sin Shift. Una letra mayúscula sola implica Shift (`"Mod+L"`
equivale a `Mod+Shift+l`).

## Atajos por defecto

Los atajos se organizan en tres capas: `Mod` navega, `Mod+Shift` mueve el objeto
y `Mod+Ctrl` mueve la cámara. Los verbos estructurales menos frecuentes están en
submodos. Dentro de un submodo, `F1` muestra sus teclas en la parte inferior de la
pantalla, y al pulsarla otra vez se ocultan. `Mod+F1` muestra todos los atajos,
y `atlasctl query binds` los devuelve en JSON.

{{ shot(name="cheatsheet", alt="La chuleta: cada atajo y su acción, en columnas sobre el escritorio.", caption="`Mod+F1` lista todos los atajos. Escape cierra la lista.") }}

| Teclas | Acción |
|---|---|
| `Mod+Return` / `Mod+Shift+Return` | nueva terminal en una columna nueva / apilada debajo |
| `Mod+h/j/k/l` | mover el foco |
| `Mod+1` … `Mod+0` | ir al plano 1 … 10 |
| `Mod+semicolon` / `Mod+comma` | plano siguiente / anterior |
| `Mod+Tab` | ventanas recientes: la letra mostrada salta allí |
| `Mod+n` / `Mod+Shift+n` | pestaña siguiente / anterior |
| `Mod+o` | vista general (todos los planos) |
| `Mod+m` / `Mod+Shift+m` | poner / ir a una marca (la siguiente tecla la nombra; Shift+letra = global) |
| `Mod+F1` | chuleta con todos los atajos |
| `Mod+Shift+h/j/k/l` | mover la ventana (crea una fila nueva en el borde superior/inferior) |
| `Mod+Shift+1` … `Mod+Shift+0` | enviar la ventana al plano 1 … 10 |
| `Mod+Ctrl+h/j/k/l` | desplazar la vista |
| `Mod+Ctrl+plus` / `minus` / `0` | acercar / alejar / restablecer el zoom |
| `Mod+Ctrl+f` | ajustar todo el plano a la pantalla (alterna) |
| `Mod+z` / `Mod+Shift+z` | alejar / acercar a lo largo de la escalera |
| `Mod+scroll` | la misma escalera con la rueda (abajo = alejar, arriba = acercar); la app bajo el puntero no recibe el desplazamiento |
| `Mod+s` / `Mod+Shift+s` | recorrer los anchos de columna predefinidos |
| `Mod+t` | poner / quitar la columna en pestañas |
| `Mod+space` | hacer flotante / volver a mosaico |
| `Mod+f` | pantalla completa |
| `Mod+q` | cerrar la ventana |
| `Mod+Shift+e` | salir |
| `Mod+w` / `Mod+r` / `Mod+p` | submodo desplazamiento / redimensionado / planos |
| `Mod+e` | submodo estructura: expulsar (`h/j/k/l`), dividir (`s`/`v`), apilar debajo (`b`), pestañas, flotante, maximizar |
| `Mod+g` | submodo grupos: grupo nuevo (`n`), siguiente / anterior (`l`/`h`), enviar el grupo a un plano (`Shift+l/h`) |
| `Mod+LeftClick` arrastrar | mover una ventana flotante (solo botón izquierdo) |
| `Mod+RightClick` arrastrar | redimensionar: uniones en mosaico, o la esquina de una flotante |

## Reasignar

Añade a tu bloque `binds` las líneas que quieras. Un patrón igual al de un atajo
por defecto lo sobrescribe, y un patrón nuevo se añade. No hace falta repetir los
demás.

```kdl
binds {
    // sobrescribe un valor por defecto: que Mod+Return lance tu lanzador
    "Mod+Return" "spawn:wofi --show drun"
    // añade atajos para acciones que no tienen uno por defecto
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"
    "Mod+slash" "window-jump"
}
```

La cadena de acción usa el mismo vocabulario que `atlasctl action`, así que todo
lo que se puede asignar a una tecla también se puede invocar desde un script. Las
acciones con argumento lo separan con dos puntos: `spawn:<cmd>`,
`window-tag-toggle:<name>`, `plane-switch:<n>`, `column-width-set:<ratio>`,
`mark-jump:<name>`. La lista completa está en
[Configuración](@/docs/configuration.es.md) y en la referencia de configuración.

Los verbos de zoom: `view-zoom:out` / `view-zoom:in` recorren la escalera,
`view-zoom:reset` vuelve al 100 % (`Mod+Ctrl+0`), `view-zoom:fit` salta
directamente al ajuste al plano (sin atajo por defecto) y `view-fit-toggle`
(`Mod+Ctrl+f`) alterna entre el ajuste al plano y el 100 %.

## Submodos

Un submodo es una tabla de atajos modal, como los submaps de Hyprland o los modes
de i3. Un atajo con la acción `"submap-enter:<name>"` entra en el submodo.
Mientras está activo, **su tabla reemplaza a los atajos normales** (suelen ser
teclas sueltas, sin combinaciones), las teclas sin asignar no llegan a la app
enfocada, y Escape siempre sale. Además de Escape, el atajo que *abrió* el
submodo también lo cierra, como un interruptor.

Para probarlo, usa el submodo `pan` por defecto: pulsa `Mod+w`, desplaza la vista
con `h/j/k/l` sin modificadores y sal con `Escape`.

> Dentro de un submodo, `F1` muestra sus teclas en pantalla. Para un indicador
> siempre visible, el módulo de waybar `atlas-submap` (consulta
> [Integración](@/docs/integration.es.md)) muestra el submodo activo en tu
> barra.

### El submodo resize (`Mod+r`)

Los verbos de redimensionado buscan su objetivo **de dentro hacia fuera**:
redimensionan el elemento más cercano a la ventana enfocada que pueda ajustarse en
ese eje, y si no hay ninguno, pasan al siguiente nivel hacia fuera.

{{ shot(name="submap-help", alt="En el submodo resize, F1 muestra sus teclas en la parte inferior de la pantalla.", caption="En un submodo, `F1` lista sus teclas. Aquí, el submodo resize.") }}

| Tecla (en el submodo) | Acción |
|---|---|
| `h` / `l` | encoge / agranda horizontalmente (la proporción de división más cercana, si no el ancho de columna; las columnas siguientes se desplazan) |
| `j` / `k` | encoge / agranda verticalmente (la proporción de división más cercana, si no la de la celda, si no el alto de fila) |
| `Shift+j` / `Shift+k` | encoge / agranda toda la fila (las filas de abajo se desplazan) |
| `s` | recorre los presets de ancho de columna |
| `Escape` / `Return` | sale del submodo |

Mientras el submodo resize está activo, la zona que va a cambiar de tamaño
aparece **remarcada en pantalla** (con el color `resize-highlight`), así que
siempre sabes qué objetivo se ha elegido. Las ventanas flotantes se
redimensionan con las mismas teclas, en pasos de píxeles. El tamaño de cada paso
se define en `resize { step-px step-share }`.

Los tamaños de celdas y divisiones son **pesos** relativos, así que sobreviven a
los cambios de estructura. Una ventana que se abre en una columna redimensionada
recibe una proporción igual y las demás conservan sus proporciones. Al cerrar un
hijo de una división, los demás mantienen su tamaño en pantalla.

Con el ratón, arrastrar con `Mod+RightClick` sobre una ventana en mosaico agarra
las dos uniones más cercanas al punto donde pulsas, una por eje (el cuadrante de
la ventana donde pulsas las elige), así que un arrastre en diagonal redimensiona
las dos a la vez. Donde no hay unión, en el borde izquierdo exterior de la
columna 0 o en el borde superior de la fila 0, el arrastre redimensiona la propia
columna o fila. En una ventana flotante, redimensiona desde la esquina más
cercana al puntero, y los tiradores de redimensionado de la propia app (bordes y
esquinas CSD) también funcionan.

### El submodo planes (`Mod+p`)

| Tecla (en el submodo) | Acción |
|---|---|
| `l` / `h` | cambia al plano siguiente / anterior |
| `n` | crea un plano nuevo y cambia a él |
| `q` | cierra el plano activo (solo si está vacío) |
| `Shift+l` / `Shift+h` | mueve la ventana enfocada al plano siguiente / anterior (y la sigue) |
| `Escape` / `Return` | sale del submodo |

### Tus propios submodos

Declara un submodo y un atajo para entrar en él. Con `oneshot=#true`, el submodo
se cierra tras su primera acción, algo útil para un modo de «haz una cosa y
apártate». Por defecto el submodo es persistente (sticky).

```kdl
binds {
    "Mod+g" "submap-enter:groups"
}

submaps {
    groups oneshot=#true {
        "n" "terminal-spawn:group"
        "l" "group-next"
        "h" "group-prev"
        "Escape" "submap-exit"
    }
}
```

## Una nota sobre azerty

Los atajos se asocian a la tecla física que lleva un símbolo, así que los atajos
por defecto funcionan con cualquier distribución: en azerty, `Mod+1` es la tecla
`&`/`1`, sin Shift, y los atajos de puntuación siguen a la tecla que escribe el
carácter. No hay nada que reasignar, siempre que atlaswm use tu distribución:
`input { xkb-layout "es" }` en la configuración o, en modo anidado sin
configuración, arrancarlo con `XKB_DEFAULT_LAYOUT=es`. Sin ninguna de las dos,
atlaswm lee las teclas como qwerty estadounidense.
