+++
title = "Recette : façon driftwm"
description = "Des grappes séparées, dispersées sur la toile, entre lesquelles vous circulez par déplacement, zoom et aperçu : le modèle de groupes de travail de driftwm sur un plan 2D."
weight = 80

[extra]
family = "learn"
+++

[driftwm](https://github.com/malbiruk/driftwm) place les fenêtres sur une toile
infinie où elles forment des **groupes** implicites : des grappes de travail
connexe entre lesquelles vous circulez en déplaçant la vue et en zoomant.
atlaswm gère les [groupes](@/docs/concepts.fr.md#groupes) nativement : des
grappes de tuiles déconnectées sur un même plan, avec une échelle de zoom et un
aperçu pour passer de l'une à l'autre.

## La sensation

Au lieu de changer d'espace de travail, vous **vous déplacez dans l'espace**.
Une grappe de terminaux ici, une grappe navigateur et notes plus loin, une
grappe de discussion sur le côté, toutes sur la même toile. Vous allez vers
l'une, dézoomez pour les voir toutes, puis zoomez sur une autre. Chaque grappe
garde son propre focus : y revenir vous ramène là où vous en étiez.

## Les primitives atlaswm utilisées

- **Groupes déconnectés** : plusieurs grappes de tuiles sur un même plan
  (`terminal-spawn:group`, `group-next` / `group-prev`).
- **Le déplacement en X et en Y** pour parcourir la toile.
- **L'échelle de zoom** (`100% → 50% → fit-plane`) pour reculer et voir
  l'ensemble.
- **L'aperçu** pour une vue d'ensemble en grille (une grille de plans, si vous
  en utilisez aussi plusieurs).
- **Les étiquettes de groupe**, pour appliquer gather ou summon à toute une
  grappe.

## Config

```kdl
binds {
    // Parcourt la toile.
    "Mod+Ctrl+h" "view-pan:left"
    "Mod+Ctrl+j" "view-pan:down"
    "Mod+Ctrl+k" "view-pan:up"
    "Mod+Ctrl+l" "view-pan:right"

    // Recule pour tout voir, puis replonge.
    "Mod+z" "view-zoom:out"
    "Mod+Shift+z" "view-zoom:in"
    "Mod+o" "overview-toggle"

    // Un sous-mode « groups » à usage unique : démarrer une grappe, basculer entre
    // les grappes, étiqueter toute la grappe d'un coup.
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

`Mod+g n` démarre une nouvelle grappe dans le coin supérieur gauche de la vue ;
`Mod+g l` / `Mod+g h` passent d'une grappe à l'autre sur le plan. Des appuis
répétés sur `Mod+z` dézooment jusqu'au fit-plane (toutes les grappes à la fois),
puis d'un cran de plus jusqu'à l'aperçu ; `Mod+o` ouvre directement l'aperçu.

> Par défaut, `Mod+o` ouvre l'aperçu, le geste typique de driftwm ; le
> sous-mode planes est sur `Mod+p`.

{{ clip(name="recipe-driftwm", alt="La vue passe d'un groupe de fenêtres à l'autre, dézoome jusqu'à les montrer tous, puis revient.") }}

## Quand l'utiliser

- Vous pensez dans l'espace : « l'e-mail est par *là*, le code est *ici*. »
- Vous voulez des groupes de travail sans la rigidité des espaces de travail
  numérotés.
- Vous aimez naviguer surtout en dézoomant jusqu'à l'aperçu, à la manière de
  driftwm.

## Mélangez-les

Une grappe étiquetée (`group-tag-toggle:work`) peut être appelée par
[gather ou summon](@/docs/concepts.fr.md#ardoises-gather-et-summon) depuis
n'importe où. Quand une toile devient encombrée, `group-to-plane:<n>` déplace
toute une grappe vers un plan vierge. Posez des
[ancres](@/docs/concepts.fr.md#ancres) sur les grappes que vous visitez souvent
pour y sauter par leur nom (c'est la
[recette du moyeu spatial](@/docs/recipe-spatial-hub.fr.md)). Voir aussi
[façon niri](@/docs/recipe-niri-like.fr.md) et
[façon i3/sway](@/docs/recipe-i3-sway-like.fr.md).
