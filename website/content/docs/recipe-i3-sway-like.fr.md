+++
title = "Recette : façon i3 / sway"
description = "Les plans comme espaces de travail numérotés, des divisions h/v récursives, des onglets gérés par le WM et des raccourcis i3 familiers : le tuilage manuel sur une toile infinie."
weight = 70

[extra]
family = "learn"
+++

i3 et sway sont des tuileurs manuels : vous divisez des conteneurs
horizontalement ou verticalement, vous les imbriquez, vous réduisez les piles
en onglets et vous passez d'un espace de travail numéroté à l'autre. atlaswm
dispose de tous ces éléments : divisions récursives, onglets gérés par le WM et
un réservoir de [plans](@/docs/concepts.fr.md#plans) que vous pilotez comme des
espaces de travail. Les habitudes prises sous i3 s'y transposent donc
directement, avec un plan infini sous chaque espace de travail au lieu d'un
écran fixe.

## La sensation

`Mod+1`…`Mod+9` passent d'un plan à l'autre, comme d'un espace de travail à
l'autre. Dans un plan, vous divisez la cellule focalisée horizontalement ou
verticalement, et la nouvelle fenêtre s'ouvre *sur place*, comme dans i3 ; les
divisions imbriquées forment l'arbre de conteneurs habituel. Une colonne
encombrée peut être réduite en onglets. Vous gardez le contrôle manuel et
délibéré de la disposition qui fait apprécier i3, à ceci près que chaque espace
de travail est un atlas 2D : il ne « manque jamais de place ».

## Les primitives atlaswm utilisées

- **Les plans comme espaces de travail** (`plane-switch:<n>`, indexé à partir
  de 1, créé automatiquement à la demande).
- **Les divisions récursives sur place** (`terminal-spawn:split-h` / `terminal-spawn:split-v`).
- **Les onglets gérés par le WM** (`tabs-toggle`, `tab-next` / `tab-prev`).
- **Le focus et le déplacement directionnels** (`window-focus:*`, `window-move:*`).
- **Le déplacement de fenêtre vers un espace de travail**
  (`window-to-plane-next` / `-prev`).

## Config

```kdl
binds {
    // Espaces de travail = plans. plane-switch:N est indexé à 1 et crée au passage.
    "Mod+1" "plane-switch:1"
    "Mod+2" "plane-switch:2"
    "Mod+3" "plane-switch:3"
    "Mod+4" "plane-switch:4"

    // Divisions, sur place (le split-h / split-v de i3 + la nouvelle fenêtre).
    "Mod+Ctrl+Return" "terminal-spawn:split-h"
    "Mod+Ctrl+Shift+Return" "terminal-spawn:split-v"
    "Mod+Return" "terminal-spawn"

    // Onglets (disposition empilée/à onglets de i3).
    "Mod+t" "tabs-toggle"
    "Mod+n" "tab-next"
    "Mod+Shift+n" "tab-prev"

    // Focus + déplacement directionnels, touches vim.
    "Mod+h" "window-focus:left"
    "Mod+j" "window-focus:down"
    "Mod+k" "window-focus:up"
    "Mod+l" "window-focus:right"
    "Mod+Shift+h" "window-move:left"
    "Mod+Shift+j" "window-move:down"
    "Mod+Shift+k" "window-move:up"
    "Mod+Shift+l" "window-move:right"

    // Bascule flottant + plein écran, façon i3.
    "Mod+space" "window-float-toggle"
    "Mod+f" "window-fullscreen-toggle"
}
```

> **Les chiffres en azerty.** Les raccourcis suivent la touche physique : `Mod+1`
> désigne la touche marquée 1, quelle que soit la disposition. En azerty, cette
> touche produit `&` sans Shift, et `Mod+1` fonctionne quand même. Voir
> [Une note sur azerty](@/docs/keybindings.fr.md#une-note-sur-azerty).

{{ clip(name="recipe-i3", alt="Des fenêtres divisées côte à côte puis empilées, un passage au plan 2 et retour, puis une colonne passée en onglets.") }}

## Quand l'utiliser

- Vous venez d'i3 ou de sway et vous voulez garder vos raccourcis et vos
  habitudes.
- Vous préférez le contrôle de disposition **manuel et délibéré** au tuilage
  automatique.
- Vous voulez des espaces de travail numérotés, avec de la place pour vous
  étaler dans chacun.

## Mélangez-les

Des [règles de fenêtre](@/docs/concepts.fr.md#regles-de-fenetre) envoient des
applications vers un plan fixe (`plane 2` pour le navigateur), comme l'`assign`
d'i3. [gather/summon](@/docs/concepts.fr.md#ardoises-gather-et-summon) joue le
rôle d'un scratchpad i3 aux possibilités étendues. Et quand un plan se remplit,
vous pouvez déplacer la vue ou zoomer dans cet espace de travail au lieu d'en
ouvrir un autre. Voir aussi
[façon niri](@/docs/recipe-niri-like.fr.md),
[façon driftwm](@/docs/recipe-driftwm-like.fr.md) et
[moyeu spatial](@/docs/recipe-spatial-hub.fr.md).
