+++
title = "Receta: centro espacial y satélites"
description = "Un centro con satélites repartidos por un plano grande, entre los que saltas por el nombre de un ancla o con una marca de ventana. Un flujo que solo es posible con un plano infinito."
weight = 50

[extra]
family = "learn"
+++

Esta receta no es posible con una tira. Colocas un **centro** de ventanas en
medio de un plano, repartes a su alrededor conjuntos de trabajo satélite (el
correo a la derecha, una pila de referencia debajo, el chat en una esquina) y vas
de uno a otro por su nombre, sin pasar páginas. Las
[anclas](@/docs/concepts.es.md#anclas) señalan posiciones de la vista, y las
[marcas](@/docs/concepts.es.md#marcas) señalan ventanas. Juntas convierten el
lienzo en un mapa en el que te orientas por la posición de cada cosa.

## Cómo se siente

En vez de cambiar de espacio de trabajo, *vas a un sitio*. `Mod+a` devuelve la
vista al centro y `Mod+i` la lleva al satélite del correo. Una marca de ventana
salta directamente a una terminal concreta, esté donde esté. El plano tiene una
geografía estable, con cada cosa siempre en el mismo lugar, así que la memoria
muscular se asocia a *lugares*, como las habitaciones de una casa, y no a
pestañas numeradas.

## Las primitivas de atlaswm que usa

- **Anclas**: posiciones de vista con nombre, definidas en la configuración, a
  las que saltas con un atajo (`anchor-set` / `anchor-jump`).
- **Marcas**: marcadores al estilo de vim sobre ventanas. En minúscula son por
  plano; en MAYÚSCULA, globales a todos los planos.
- **Un plano grande** (o unos pocos) como geografía estable.
- **Desplazamiento y zoom** para moverte entre ellos y ver la disposición de un
  vistazo.

## Config

Define el centro y sus satélites como anclas del plano 1 y asigna los saltos:

```kdl
anchors {
    "hub"  x=0    y=0
    "mail" x=4000 y=0
    "ref"  x=0    y=2500
    "chat" x=-3500 y=0
}

binds {
    // Vuela a un lugar por nombre.
    "Mod+a" "anchor-jump:hub"
    "Mod+i" "anchor-jump:mail"
    "Mod+x" "anchor-jump:ref"
    "Mod+c" "anchor-jump:chat"

    // Mueve el ancla del centro a la vista actual.
    "Mod+Shift+a" "anchor-set:hub"

    // Aleja el zoom para otear el mapa entero, acércalo para aterrizar.
    "Mod+z" "view-zoom:out"
    "Mod+Shift+z" "view-zoom:in"
}
```

`Mod+a`/`Mod+i`/`Mod+x`/`Mod+c` centran la vista en cada ancla. Las anclas
guardan una coordenada del plano, así que el salto no depende del zoom.
Las marcas de ventana usan los atajos por defecto: `Mod+m h` marca la ventana
enfocada como `h`, y más tarde `Mod+Shift+m h` vuelve a ella. Con `Shift+h` en
lugar de `h`, la marca es global (`H`) y el salto sigue a la ventana aunque
cambie de plano.

> **Todavía no:** no se puede indicar que una app *se abra* siempre en el ancla Y
> (spawn-at-anchor está aplazado). Por ahora, lo más parecido es una
> [regla de ventana](@/docs/concepts.es.md#reglas-de-ventana) que envíe la app a
> un plano fijo, junto con un atajo `anchor-jump` para llegar a ella.

{{ clip(name="recipe-spatial", alt="La vista salta entre tres zonas con ancla, se aleja para mostrarlas todas y vuelve al centro.") }}

## Cuándo usarla

- Tienes un conjunto fijo de contextos a los que vuelves constantemente y los
  quieres en *lugares* fijos.
- Piensas en términos de geografía y no de listas: «el correo está a la derecha
  del centro».
- Quieres justo el flujo que una tira desplazable 1D no puede ofrecer.

## Combínala

Combina las anclas con [grupos](@/docs/concepts.es.md#grupos) para que cada
satélite sea su propio clúster de ventanas. Pon una
[etiqueta](@/docs/concepts.es.md#etiquetas) a los satélites para reunir o invocar
un conjunto de trabajo en el centro cuando lo necesites. Si un lienzo no basta,
reparte los satélites entre unos pocos [planos](@/docs/concepts.es.md#planos).
Consulta también [estilo niri](@/docs/recipe-niri-like.es.md),
[estilo driftwm](@/docs/recipe-driftwm-like.es.md) y
[estilo i3/sway](@/docs/recipe-i3-sway-like.es.md).
