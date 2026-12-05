+++
title = "Atajos de teclado"
description = "Los atajos por defecto, cómo reasignarlos, los submodos resize / planes, y cómo mod \"auto\" elige Alt o Super."
weight = 50
+++

Cada atajo es una línea en el bloque `binds`: `"<key pattern>" "<action>"`. Cada
atajo de abajo es reasignable; nada aquí está cableado de forma fija salvo que
**Escape siempre sale de un submodo** (no se puede reasignar para caer en una
trampa).

## La tecla mod

```kdl
mod "auto"
```

`Mod` es el modificador al que hace referencia cada atajo. `auto` (el valor por
defecto) se resuelve como **Alt cuando se ejecuta anidado** (el compositor
anfitrión se queda con Super) y **Super en una sesión real** (el backend DRM) —
así no necesitas una configuración distinta para anidado y sesión. Sobrescríbelo
explícitamente con `mod "alt"` o `mod "super"`; un valor explícito siempre gana.
A lo largo de la documentación, `Mod` significa lo que esto resuelva.

Los patrones de tecla combinan modificadores con `+`: `Mod`, `Shift`, `Ctrl`,
`Alt`, `Super`, y luego la tecla (`Return`, `space`, `Tab`, `period`, una letra,
…). Los atajos siguen la **tecla física que lleva el
símbolo** (en cualquier nivel de tu distribución) — `Mod+q` en azerty es la
tecla que escribe `q`, y `Mod+1` es la tecla `&`/`1`, sin Shift. Una sola letra
mayúscula significa Shift (`"Mod+L"` = `Mod+Shift+l`).

## Atajos por defecto

Tres capas: `Mod` navega, `Mod+Shift` mueve el objeto, `Mod+Ctrl` mueve la
cámara. Los verbos estructurales menos frecuentes viven en submodos; dentro de uno,
`F1` muestra sus teclas en la parte inferior de la pantalla (otra vez para
ocultarlas). `Mod+F1` muestra todos los atajos.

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
| `Mod+z` / `Mod+Shift+z` | alejar / acercar a lo largo de la escala |
| `Mod+scroll` | la misma escala con la rueda (abajo = alejar, arriba = acercar) |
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

Mete las líneas que quieras en tu bloque `binds`. El mismo patrón que un valor
por defecto = lo sobrescribe; un patrón nuevo = se añade. No vuelves a listar el
resto.

```kdl
binds {
    // sobrescribe un valor por defecto: que Mod+Return lance tu lanzador
    "Mod+Return" "spawn:wofi --show drun"
    // añade nuevos (estos no tienen valor por defecto — la acción existe, el atajo no)
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"
    "Mod+slash" "window-jump"
    "Mod+1" "plane-switch:1"
    "Mod+2" "plane-switch:2"
}
```

La cadena de acción es el mismo vocabulario que acepta `atlasctl action` —
cualquier cosa asignable es también invocable desde un script. Las acciones que
toman un argumento usan dos puntos: `spawn:<cmd>`, `window-tag-toggle:<name>`,
`plane-switch:<n>`, `column-width-set:<ratio>`, `mark-jump:<name>`. Consulta
[Configuración](@/docs/configuration.es.md) y la referencia de configuración para la
lista completa.

## Submodos

Un submodo es una tabla de atajos modal (submaps de Hyprland / modes de i3). Un
atajo con la acción `"submap-enter:<name>"` entra en el modo; mientras está activo **su
tabla reemplaza a los atajos normales** (normalmente teclas sueltas — sin
combinaciones), las teclas sin asignar se absorben en lugar de llegar a la app
enfocada, y **Escape siempre sale**. El atajo que *entró* en un submodo también
lo sale (alternar), además de Escape.

Prueba el submodo `pan` por defecto: `Mod+w`, luego panea con `h/j/k/l` sueltas,
`Escape` para salir.

> El compositor no incluye ningún indicador en pantalla, pero el módulo de waybar
> `atlas-submap` (consulta [Integración](@/docs/integration.es.md)) muestra el
> submodo activo para que nunca te quedes atrapado en uno sin saberlo.

### El submodo resize (`Mod+r`)

Los verbos de redimensionado apuntan **de dentro hacia fuera**: redimensionan lo
más cercano a la ventana enfocada que flexiona en ese eje, retrocediendo hacia
fuera cuando no hay nada.

| Tecla (en el submodo) | Acción |
|---|---|
| `h` / `l` | encoge / agranda horizontalmente (la proporción de división más cercana, si no el ancho de columna) |
| `j` / `k` | encoge / agranda verticalmente (la proporción de división más cercana, si no la de la celda, si no el alto de fila) |
| `Shift+j` / `Shift+k` | encoge / agranda toda la fila |
| `s` | recorre los presets de ancho de columna |
| `Escape` / `Return` | sale del submodo |

Mientras el submodo resize está activo, la región que afectará el redimensionado
queda **delineada en pantalla** (el color `resize-highlight`), de modo que el
objetivo de-dentro-hacia-fuera nunca es una sorpresa. Los pasos provienen de
`resize { step-px step-share }`.

### El submodo planes (`Mod+p`)

| Tecla (en el submodo) | Acción |
|---|---|
| `l` / `h` | cambia al plano siguiente / anterior |
| `n` | crea un plano nuevo y cambia a él |
| `q` | cierra el plano activo (solo si está vacío) |
| `Shift+l` / `Shift+h` | mueve la ventana enfocada al plano siguiente / anterior (y la sigue) |
| `Escape` / `Return` | sale del submodo |

### Tus propios submodos

Declara un submodo y un atajo para entrar en él. Añade `oneshot=#true` para que
salga tras su primera acción (útil para un modo de "haz una cosa y quítate de en
medio"); el valor por defecto es pegajoso (sticky).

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

Los atajos coinciden con la tecla física que lleva un símbolo, así que los
valores por defecto funcionan en cualquier distribución: `Mod+1` es la tecla
`&`/`1` en azerty, sin Shift, y los atajos de puntuación siguen a la tecla que
escribe el carácter. Nada que reasignar.
