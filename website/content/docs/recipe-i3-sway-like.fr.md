+++
title = "Recette : façon i3 / sway"
description = "Les plans comme espaces de travail numérotés, divisions h/v récursives et onglets au niveau du WM, raccourcis i3 familiers — le tuilage manuel sur une toile infinie."
weight = 120
+++

i3 et sway sont des tuileurs manuels : vous divisez des conteneurs
horizontalement ou verticalement, les imbriquez, réduisez les piles en onglets,
et paginez entre des espaces de travail numérotés. atlaswm possède toutes ces
pièces — divisions récursives, onglets au niveau du WM, et un réservoir de
[plans](@/docs/concepts.fr.md#plans) que vous pilotez comme des espaces de travail
— de sorte qu'il correspond proprement à la mémoire musculaire i3, avec un plan
infini sous chaque espace de travail au lieu d'un écran fixe.

## La sensation

`Mod+1`…`Mod+9` sautent entre les plans-espaces-de-travail. Au sein d'un plan,
vous divisez la cellule focalisée horizontalement ou verticalement et la nouvelle
fenêtre atterrit *sur place*, façon i3 ; les divisions imbriquées vous donnent
l'arbre de conteneurs classique. Réduisez une colonne en onglets quand elle est
encombrée. C'est le contrôle de disposition délibéré et manuel pour lequel i3 est
apprécié — la différence est que chaque espace de travail est un atlas 2D, donc un
espace de travail ne « manque jamais de place ».

## Les primitives atlaswm utilisées

- **Les plans comme espaces de travail** (`plane-switch:<n>`, indexé à partir de
  1, créé automatiquement à la demande).
- **Les divisions récursives sur place** (`terminal-spawn:split-h` / `terminal-spawn:split-v`).
- **Les onglets au niveau du WM** (`tabs-toggle`, `tab-next` / `tab-prev`).
- **Le focus et le déplacement directionnels** (`focus-*`, `move-*`).
- **Le déplacement de fenêtre vers un espace de travail**
  (`window-to-plane-next` / `-prev`).

## Config

```kdl
mod "super"

binds {
    // Espaces de travail = plans. plane-switch:N est indexé à 1 et crée au passage.
    "Mod+ampersand"  "plane-switch:1"
    "Mod+eacute"     "plane-switch:2"
    "Mod+quotedbl"   "plane-switch:3"
    "Mod+apostrophe" "plane-switch:4"

    // Divisions, sur place (le split-h / split-v de i3 + la nouvelle fenêtre).
    "Mod+Ctrl+Return" "terminal-spawn:split-h"
    "Mod+Ctrl+Shift+Return" "terminal-spawn:split-v"
    "Mod+Return" "terminal-spawn"

    // Onglets (disposition empilée/à onglets de i3).
    "Mod+t" "tabs-toggle"
    "Mod+Tab" "tab-next"
    "Mod+Shift+Tab" "tab-prev"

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

> **La mise en garde de la rangée de chiffres.** i3 assigne `Mod+1`…`Mod+9`. Les
> raccourcis suivent la *lettre que la touche produit*, pas la position physique —
> donc sur **azerty/fr** les touches de la rangée du haut produisent `&`, `é`,
> `"`, `'`, … (les chiffres demandent Shift), ce qu'assigne justement l'exemple
> ci-dessus (`ampersand`, `eacute`, `quotedbl`, `apostrophe`). Sur une disposition
> **qwerty**, utilisez `"Mod+1" "plane-switch:1"` et ainsi de suite. Faites
> correspondre les keysyms que votre clavier produit réellement — lancez avec
> `debug { trace #true }` pour voir ce qu'une touche rapporte.

<figure class="viewport-frame" style="margin:1.5rem 0">
  <figcaption class="viewport-frame__tab">GIF</figcaption>
  <div class="viewport-frame__inner">
    <div class="media-slot" role="img" aria-label="Disposition façon i3/sway : division des cellules horizontalement et verticalement sur place, réduction d'une colonne en onglets, et basculement entre des plans utilisés comme espaces de travail numérotés.">
      <span><b>GIF</b>Façon i3/sway — divisions sur place, colonnes à onglets, et basculement plan-espace-de-travail.</span>
    </div>
  </div>
</figure>

## Quand l'utiliser

- Vous venez de i3 ou sway et vous voulez que vos raccourcis et habitudes
  s'appliquent.
- Vous préférez le contrôle de disposition **manuel et délibéré** au tuilage
  automatique.
- Vous voulez des espaces de travail numérotés — mais avec de la place pour vous
  étaler dans chacun.

## Mélangez-les

Ajoutez des [règles de fenêtre](@/docs/concepts.fr.md#regles-de-fenetre) pour envoyer des
applications vers un plan fixe (`plane 2` pour le navigateur) comme le fait
l'`assign` de i3 ; utilisez
[gather/summon](@/docs/concepts.fr.md#ardoises-gather-et-summon) comme un
scratchpad i3 sous stéroïdes ; ou déplacez/zoomez dans un espace de travail quand
un plan se remplit au lieu d'en ouvrir un autre. Voyez aussi
[façon niri](@/docs/recipe-niri-like.fr.md),
[façon driftwm](@/docs/recipe-driftwm-like.fr.md) et
[moyeu spatial](@/docs/recipe-spatial-hub.fr.md).
