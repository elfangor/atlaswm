+++
title = "Receta: estilo driftwm"
description = "Clústeres separados repartidos por el lienzo, con desplazamiento, zoom y vista general para moverte entre ellos: el modelo de grupos de trabajo de driftwm en un plano 2D."
weight = 80

[extra]
family = "learn"
+++

[driftwm](https://github.com/malbiruk/driftwm) coloca las ventanas en un lienzo
infinito donde se reúnen en **grupos** implícitos: clústeres de trabajo
relacionado entre los que te mueves desplazando la vista y haciendo zoom. En
atlaswm, los [grupos](@/docs/concepts.es.md#grupos) son un concepto propio:
clústeres tilados separados dentro de un plano, con una escalera de zoom y una
vista general para ir de uno a otro.

## Cómo se siente

En lugar de cambiar de espacio de trabajo, **te mueves por el espacio**. Hay un
clúster de terminales aquí, otro de navegador y notas allá y otro de chat a un
lado, todos en el mismo lienzo. Vas hasta uno, alejas el zoom para verlos todos y
vuelves a acercarte a otro. El trabajo ocupa un *lugar* en el lienzo en vez de
repartirse en *páginas*. Cada clúster conserva su propio foco, así que al volver
lo encuentras como lo dejaste.

## Las primitivas de atlaswm que usa

- **Grupos separados**: varios clústeres tilados en un plano
  (`terminal-spawn:group`, `group-next` / `group-prev`).
- **Desplazamiento en X y en Y** para recorrer el lienzo.
- **La escalera de zoom** (`100% → 50% → plano ajustado`) para alejarte y ver
  todo el conjunto.
- **La vista general**, una rejilla a vista de pájaro (aquí, una rejilla de
  planos, si además usas varios).
- **Etiquetas de grupo**, para reunir o invocar un clúster como una unidad.

## Config

```kdl
binds {
    // Vaga por el lienzo.
    "Mod+Ctrl+h" "view-pan:left"
    "Mod+Ctrl+j" "view-pan:down"
    "Mod+Ctrl+k" "view-pan:up"
    "Mod+Ctrl+l" "view-pan:right"

    // Aléjate para verlo todo, luego vuelve a sumergirte.
    "Mod+z" "view-zoom:out"
    "Mod+Shift+z" "view-zoom:in"
    "Mod+o" "overview-toggle"

    // Un submodo de grupos de un solo uso: inicia un clúster, cambia entre
    // clústeres, etiqueta el clúster entero de una vez.
    "Mod+g" "submap-enter:groups"
}

submaps {
    groups oneshot=#true {
        "n" "terminal-spawn:group"
        "l" "group-next"
        "h" "group-prev"
        "t" "group-tag-toggle:work"
        "Escape" "submap-exit"
    }
}
```

`Mod+g n` inicia un clúster nuevo en la esquina superior izquierda de la vista, y
`Mod+g l` / `Mod+g h` pasan de un clúster a otro del plano. Pulsando `Mod+z`
varias veces llegas al plano ajustado (todos los clústeres a la vez), y un paso
más abre la vista general; `Mod+o` va directamente a la vista general.

> `Mod+o` es el atajo por defecto de la vista general, el gesto característico de
> driftwm; el submodo planes está en `Mod+p`.

{{ clip(name="recipe-driftwm", alt="La vista pasa de un grupo de ventanas a otro, se aleja hasta mostrarlos todos y vuelve a acercarse.") }}

## Cuándo usarla

- Piensas en el espacio: «lo del correo está *allá*, el código está *aquí*».
- Quieres grupos de trabajo sin la rigidez de los espacios de trabajo numerados.
- Te gusta navegar sobre todo alejando el zoom hasta la vista general, como en
  driftwm.

## Combínala

Si etiquetas un clúster (`group-tag-toggle:work`), puedes
[reunirlo o invocarlo](@/docs/concepts.es.md#blocs-ocultos-gather-y-summon) desde
cualquier sitio. Cuando un lienzo se llene, mueve un clúster entero a un plano
nuevo con `group-to-plane:<n>`. Deja [anclas](@/docs/concepts.es.md#anclas) en los
clústeres a los que vuelves a menudo para saltar a ellos por nombre (es la
[receta del centro espacial](@/docs/recipe-spatial-hub.es.md)). Consulta también
[estilo niri](@/docs/recipe-niri-like.es.md) y
[estilo i3/sway](@/docs/recipe-i3-sway-like.es.md).
