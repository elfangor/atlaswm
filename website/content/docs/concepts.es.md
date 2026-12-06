+++
title = "Conceptos"
description = "Planos, etiquetas, blocs ocultos gather y summon, vista general, anclas, marcas, reglas de ventana y grupos: las primitivas con las que armas un flujo de trabajo."
weight = 180

[extra]
family = "reference"
+++

El [modelo mental](@/docs/mental-model.es.md) describe un solo plano: filas,
columnas, celdas, divisiones, pestañas y ventanas flotantes. Esta página trata de
las primitivas que se construyen *encima*. Ninguna es un modo del que tengas que
salir, y todas se pueden combinar.

## Planos

Un **plano** es un lienzo completo e independiente, con sus propias ventanas.
Como un solo plano infinito rara vez basta, atlaswm mantiene un **pool** de
planos y muestra exactamente uno a la vez: el plano **activo** ocupa la vista y
los demás quedan inactivos en segundo plano. El cambio es instantáneo y no
pierde nada. El paneo y el zoom pertenecen a la pantalla, no al plano: al cambiar
de plano se conservan el paneo y el zoom de la pantalla, y luego la vista se
desplaza hasta la ventana enfocada del nuevo plano. Se parecen a los workspaces
de i3/sway o a los workspaces con nombre de niri, pero cada uno es un atlas 2D
completo y no una sola pantalla. El pool siempre tiene al menos un plano, y
cerrar la última ventana de un plano lo deja vacío, sin eliminarlo.

Para el día a día, `Mod+1`…`Mod+0` llevan a los planos 1…10, `Mod+Shift+1`…`0`
envían allí la ventana enfocada, y `Mod+semicolon` / `Mod+comma` pasan al plano
siguiente / anterior. El resto está en el **submodo `planes`** (`Mod+p`): `l`/`h`
cambian de plano, `n` crea uno, `q` cierra un plano vacío, y `Shift+l`/`Shift+h`
mueven la ventana enfocada al plano siguiente/anterior y la siguen. Con un solo
plano, `Shift+l`/`Shift+h` crean antes el plano vecino.

Hay dos acciones más, para usar en atajos o con `atlasctl action`:

- `plane-switch:<n>` salta al plano n (**contando desde 1**) y crea por el camino
  los planos intermedios. Así se comportan los workspaces dinámicos de niri/sway:
  con un solo plano, `plane-switch:3` crea el 2 y el 3 sin avisar y te lleva al 3.
- `plane-close` destruye el plano activo, pero **solo si está vacío**. Si tiene
  ventanas no hace nada, así que un plano con ventanas nunca desaparece sin aviso.
  Antes cambia a un plano vecino, y nunca vacía el pool. Lanzado con `atlasctl`
  desde una terminal de ese plano, no hace nada, porque esa misma terminal hace
  que el plano no esté vacío: cambia al plano vacío y pulsa `q` en el submodo
  `planes`.

Los ids de ventana son únicos en todos los planos, y una ventana conserva su id al
cambiar de plano: sigue siendo el mismo cliente con el mismo contenido. Por IPC,
`atlasctl query planes` lista el pool, y el campo `plane` de cada ventana indica en
qué plano está.

## Etiquetas

Una **etiqueta** es un nombre libre que le pones a una ventana para identificar un
conjunto de trabajo: `work`, `chat`, `mail`… Las etiquetas son **independientes de
los planos** y de la disposición. Etiquetar una ventana nunca la mueve, y ventanas
de planos distintos pueden llevar el mismo nombre. Una ventana puede llevar
cualquier número de etiquetas, ordenadas y sin duplicados. Van ligadas a su id,
así que moverla, hacerla flotante o ponerla a pantalla completa no las cambia, y
desaparecen cuando la ventana se cierra.

Cuatro verbos actúan sobre la ventana **enfocada**:

- `window-tag-toggle:<name>`: añade la etiqueta si falta y la quita si ya está.
- `window-tag-add:<name>` / `window-tag-remove:<name>`: la añaden o la quitan de
  forma explícita, y no hacen nada si la etiqueta ya está en ese estado.
- `window-tag-clear`: quita todas las etiquetas de una vez.

El nombre de la etiqueta es todo lo que va después del primer `:`, sin los
espacios de alrededor. Un nombre vacío se rechaza.

**No hay atajos de etiqueta por defecto**: los nombres los eliges tú y la
configuración no puede adivinarlos. Define tus propios atajos
(`"Mod+F4" "window-tag-toggle:work"`) o usa `atlasctl`. Las etiquetas son también
aquello sobre lo que actúan `gather`/`summon`, y lo que las reglas de ventana
pueden asignar cuando se abre una ventana.

## Blocs ocultos: gather y summon

Una etiqueta da nombre a un conjunto de trabajo. Con **gather** (reunir) y
**summon** (invocar) ves ese conjunto entero a la vez, de forma temporal y sin
mover nada. Los dos funcionan como un *préstamo en vivo*: ninguna ventana abandona
su plano de origen, y al descartar la vista todo vuelve exactamente a como estaba.

### Gather

`gather-toggle:<tag>` reúne todas las ventanas que llevan `<tag>`, estén donde
estén, en una vista tilada temporal que **reemplaza** tu vista actual. Si ninguna
ventana lleva la etiqueta, no hace nada (la traza lo registra). Esa vista es
totalmente interactiva: puedes enfocar, redimensionar, mover, agrupar en pestañas y
poner a pantalla completa. Para descartarla, repite la misma etiqueta o usa
`gather-dismiss`: cada plano se restaura y cada ventana vuelve a su sitio. Lo que
lances durante un gather se abre en el plano activo real, así que un terminal
abierto a mitad de gather no se pierde al descartar. Cerrar una ventana reunida la
cierra en todas partes, y cualquier cambio de plano descarta antes el gather. Si
activas otra etiqueta durante un gather, se reúne el nuevo conjunto en su lugar.

### Summon

Gather *reemplaza* tu vista; `summon-toggle:<tag>`, en cambio, se **superpone** a
ella. Toma cada ventana que lleva `<tag>` y está en otro plano, y la hace flotar
sobre tu plano actual, de modo que ves el conjunto de trabajo sin moverte de donde
estás. Las ventanas etiquetadas que ya están en el plano actual siguen tiladas, y
summon añade las demás. Si no hay ninguna, no hace nada (la traza lo registra).
Las ventanas invocadas son flotantes normales y totalmente interactivas, y
aparecen en cascada desde el centro de la zona visible. Para ocultarlas, repite
la misma etiqueta o usa `summon-dismiss`. Cerrar una ventana invocada la cierra
en todas partes, cerrar la última descarta el summon, y cualquier cambio de
plano también lo descarta.

{{ clip(name="recipe-scratchpad", alt="Una terminal con la etiqueta scratch, que vive en otro plano, aparece flotando sobre la vista, se oculta y vuelve a aparecer desde otra columna.") }}

Gather y summon son **mutuamente excluyentes**: solo puede haber una vista de bloc
oculto a la vez, así que invocar descarta un gather activo, y reunir descarta un
summon activo. Ninguno de los dos tiene atajos por defecto; define los tuyos o
usa `atlasctl`.

## Zoom

La vista hace zoom a lo largo de una **escalera** fija: `Mod+z` aleja un peldaño
(`100% → 50% → ajuste`) y `Mod+Shift+z` vuelve a acercar. Los peldaños salen de
la clave de configuración `zoom-steps`. Cada peldaño mantiene fijo el centro de
la vista y, si hace falta, la desplaza para que la ventana enfocada siga
visible. El último peldaño, el **ajuste al plano**, encuadra todas las ventanas
del plano, flotantes incluidas, con un pequeño margen y centrado en ellas. Un
peldaño que alejaría más que el ajuste se salta: cuando unas pocas ventanas
caben al 90 %, `Mod+z` pasa directamente del 100% al ajuste. Un peldaño más
abre la vista general.

El zoom es un simple nivel, no un modo. Con el zoom alejado sigues trabajando
(enfocar, abrir, cerrar, redimensionar, arrastrar flotantes y uniones), y nada de
eso devuelve el zoom al 100 %. Solo los verbos que saltan a una ventana concreta
(marcas, `window-jump`, ventanas recientes, `window-focus-back`) vuelven al
100 %, centrados en esa ventana. El ajuste nunca *acerca*: un plano que ya cabe
en pantalla se queda al 100 %. Además es una instantánea: las ventanas que se
añaden después no se reencuadran hasta que vuelves a ajustar. El compositor
escala la imagen por su cuenta: los clientes siguen dibujando a su tamaño
nativo, así que un peldaño de zoom no les exige ningún intercambio.

## Vista general

Un plano ocupa toda la vista; la **vista general** muestra *todos* los planos a la
vez. Se abre y se cierra con `overview-toggle`. También se abre alejando el zoom un
paso más allá del ajuste al plano (`Mod+z` otra vez en el último peldaño), así que
la escalera de zoom queda `100% → 50% → ajuste → vista general`. Cada plano aparece
como un **minilienzo escalado y en vivo** dentro de una cuadrícula. Las ventanas
siguen renderizando (un `watch date` sigue avanzando), y el plano activo lleva un
marco con el color de acento.

{{ shot(name="overview", alt="La vista general: tres planos en miniaturas en vivo.", caption="La vista general con tres planos. El plano activo lleva el marco de acento. Un clic en una ventana te lleva a ella.") }}

Solo sirve para navegar. **Haz clic en una ventana** para saltar a su plano con
ella enfocada, o en un plano vacío para ir a él. En los dos casos la vista general
se cierra y llegas a un plano real. Un clic fuera de todas las celdas no hace
nada. Mientras está abierta, los atajos normales no hacen nada; solo funcionan
las salidas: Escape, `overview-toggle` otra vez o acercar el zoom. Acercar el
zoom sale de la vista general al plano activo, con el zoom que tenías antes: el
ajuste al plano si llegaste por la escalera. También puedes arrastrar una
ventana desde la celda de un plano hasta la de otro plano para moverla allí. La
ventana no sigue al cursor: la celda de destino resaltada es la única pista. Un
clic sin arrastrar sigue saltando.

`Mod+o` abre y cierra la vista general, y alejar el zoom más allá del ajuste al
plano también lleva a ella.

## Anclas

Un **ancla** es un marcador de vista con nombre dentro de un plano: un punto al que
puedes volver de un salto.

- `anchor-set:<name>` registra el centro de la vista actual del plano activo.
- `anchor-jump:<name>` vuelve a centrar la vista en ese punto. No depende del
  zoom, porque lo que se guarda es una coordenada del plano.
- `anchor-clear:<name>` borra el ancla.

Cada plano tiene sus propias anclas: el mismo nombre designa un punto distinto en
el plano 2 y en el plano 1. Puedes definir anclas del plano 1 en la configuración,
algo útil para una disposición fija a la que siempre vuelves:

```kdl
anchors {
    "hub"  x=0    y=0
    "mail" x=4000 y=0
}

binds {
    "Mod+a" "anchor-jump:hub"
    "Mod+i" "anchor-jump:mail"
}
```

Las anclas son la base de un [flujo de trabajo
hub-and-satellite](@/docs/recipe-spatial-hub.es.md): repartes los conjuntos de
trabajo por un plano grande y saltas entre ellos por nombre.

## Marcas

Las **marcas** funcionan como en vim: pones una marca en una ventana y más tarde
vuelves a ella de un salto. Que el nombre esté en mayúsculas o en minúsculas
decide el alcance:

- **minúsculas**: local, por plano. El mismo nombre apunta a una ventana distinta
  en cada plano.
- **MAYÚSCULAS**: global. Hay una sola tabla para toda la sesión, y el salto sigue
  a la ventana aunque esté en otro plano.

```text
mark-set:<name>     marca la ventana enfocada
mark-jump:<name>    enfoca la ventana marcada (cambia de plano si hace falta)
mark-clear:<name>   elimina la marca
```

Por defecto, `Mod+m` seguido de una letra marca la ventana enfocada, y
`Mod+Shift+m` seguido de la misma letra salta a ella. Shift con la letra da una
marca en MAYÚSCULA (global), y Escape cancela. Mientras atlaswm espera la
letra, se muestra una línea de ayuda. Las marcas solo existen en tiempo de ejecución: las ventanas no conservan su
identidad entre reinicios, así que las marcas no se pueden definir en la
configuración. Una marca se borra sola cuando su ventana se cierra.

Una función cercana es **jump-to-window** (`window-jump`): pone una insignia con
una letra en cada ventana que está en pantalla, y al pulsar la letra se enfoca esa
ventana. Sirve para ir rápido a una ventana visible sin tener que recordar una
marca.

{{ shot(name="window-jump", alt="El modo de salto: una letra sobre cada ventana visible.", caption="`window-jump` pone una letra sobre cada ventana en pantalla. Al pulsar la letra, esa ventana recibe el foco.") }}

## Reglas de ventana

Una regla reconoce una ventana cuando se abre, por app-id, por título o por ambos
(con regex), y cambia dónde y cómo aparece. Si coinciden varias reglas, se
**encadenan** en el orden del archivo: para un valor simple gana la última, y las
etiquetas de todas las reglas coincidentes se suman. Las reglas se aplican a las
ventanas que se abren *después* de cargar o recargar la configuración.

```kdl
rules {
    rule {
        match app-id="^(firefox|chromium)$"
        plane 2
        tag "web"
    }
    rule {
        match title=".*Picture-in-Picture.*"
        float #true
        size 480 270
    }
    rule {
        match app-id="Slack"
        open-as-tab #true
        tag "comms"
    }
}
```

Las opciones disponibles son `plane <n>` (plano de destino, contando desde 1; la
ventana se abre allí en segundo plano y tú te quedas donde estás),
`tag "<name>"` (repetible; las etiquetas se suman), `float #true`, `size <w> <h>`
(para flotantes) y `open-as-tab #true` (la ventana se une como pestaña al
contenedor enfocado). Una regex inválida es un error de configuración: la última
configuración válida sigue activa, y la corrección se aplica con la recarga en
vivo. Las reglas también reconocen ventanas de XWayland (X11), por su WM_CLASS o
su título.

> **Aún no:** el etiquetado automático se limita a estas reglas y a los verbos
> manuales `window-tag-*`. Todavía no hay una regla por aplicación del tipo «ábrela
> siempre en el ancla Y» (spawn-at-anchor está aplazado). Por ahora, lo más
> parecido es una regla `plane <n>` combinada con un atajo `anchor-jump`.

## Grupos

Un **grupo** es un clúster de ventanas tiladas conectadas entre sí. Un plano puede
contener varios grupos separados, repartidos por el lienzo: es el modelo de
conjuntos de trabajo de driftwm.

- `terminal-spawn:group` inicia un clúster nuevo en la esquina superior izquierda
  de la vista.
- `group-next` / `group-prev` pasan de un clúster a otro dentro del plano y
  restauran el foco que tenía cada grupo.
- `group-to-plane-next` / `group-to-plane-prev` / `group-to-plane:<n>` mueven el
  **grupo enfocado completo**, intacto, a otro plano, y lo siguen. Los ids de
  ventana no cambian, así que las etiquetas se conservan.
- `group-tag-toggle:<name>` (y `-add` / `-remove` / `group-tag-clear`) etiquetan
  **todas las ventanas del grupo a la vez**. Como usan el mismo almacén de
  etiquetas, un `gather`/`summon` sobre esa etiqueta muestra temporalmente el
  grupo entero sin configurar nada más.

Estos verbos encajan bien en un submodo `groups` de un solo disparo:

```kdl
binds {
    "Mod+g" "submap-enter:groups"
}

submaps {
    groups oneshot=#true {
        "n" "terminal-spawn:group"
        "l" "group-next"
        "h" "group-prev"
        "L" "group-to-plane-next"
        "t" "group-tag-toggle:work"
        "Escape" "submap-exit"
    }
}
```

> **Aún no:** no están implementados mover ventanas sueltas *entre* grupos,
> reposicionar un grupo ni el foco geométrico entre grupos. Los grupos se mueven y
> se etiquetan como una unidad, pero de momento no se pueden pasar ventanas de un
> grupo a otro.

## A dónde ir después

Estas primitivas son pequeñas a propósito, para que puedas combinarlas. Las
[recetas de flujo de trabajo](@/docs/recipe-niri-like.es.md) muestran cuatro
combinaciones, cada una con una configuración lista para copiar y pegar.
