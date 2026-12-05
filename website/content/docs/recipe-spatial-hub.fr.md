+++
title = "Recette : moyeu spatial et satellites"
description = "Un moyeu central et des satellites dispersés sur un grand plan, entre lesquels vous sautez par ancre nommée ou par marque de fenêtre. Ce flux n'est possible qu'avec un plan infini."
weight = 50

[extra]
family = "learn"
+++

Cette recette est impossible avec un ruban défilant. Disposez un **moyeu
central** de fenêtres au milieu d'un plan, dispersez autour des groupes de
travail **satellites** (l'e-mail à droite, une pile de référence en dessous, la
discussion dans un coin), puis passez de l'un à l'autre par leur **nom**, sans
pagination. Les [ancres](@/docs/concepts.fr.md#ancres) sont des signets de
vue ; les [marques](@/docs/concepts.fr.md#marques) repèrent des fenêtres.
Ensemble, elles font de la toile une carte que vous parcourez dans l'espace.

## La sensation

Au lieu de changer d'espace de travail, vous *allez quelque part*. `Mod+a`
ramène la vue au moyeu, `Mod+i` l'envoie vers le satellite e-mail, et une
marque de fenêtre mène directement à un terminal précis, où qu'il se trouve. La
géographie du plan reste stable (les mêmes choses sont toujours au même
endroit), et la mémoire musculaire s'attache donc à des *lieux*, comme les
pièces d'une maison, plutôt qu'à des onglets numérotés.

## Les primitives atlaswm utilisées

- **Ancres** : positions de vue nommées, définies dans la configuration et
  atteintes par raccourci (`anchor-set` / `anchor-jump`).
- **Marques** : signets façon vim sur les fenêtres ; en minuscule, propres à un
  plan, en MAJUSCULE, globaux à tous les plans.
- **Un grand plan** (ou quelques-uns, au choix) comme géographie stable.
- **Déplacement et zoom** pour aller d'un endroit à l'autre et survoler la
  disposition.

## Config

Définissez le moyeu et ses satellites comme ancres sur le plan 1, puis assignez
les sauts :

```kdl
anchors {
    "hub"  x=0    y=0
    "mail" x=4000 y=0
    "ref"  x=0    y=2500
    "chat" x=-3500 y=0
}

binds {
    // File vers un lieu par nom.
    "Mod+a" "anchor-jump:hub"
    "Mod+i" "anchor-jump:mail"
    "Mod+x" "anchor-jump:ref"
    "Mod+c" "anchor-jump:chat"

    // Place l'ancre du moyeu sur la vue actuelle.
    "Mod+Shift+a" "anchor-set:hub"

    // Dézoome pour survoler toute la carte, re-zoome pour atterrir.
    "Mod+z" "view-zoom:out"
    "Mod+Shift+z" "view-zoom:in"
}
```

`Mod+a`/`Mod+i`/`Mod+x`/`Mod+c` recentrent la vue sur l'ancre correspondante ;
comme une ancre enregistre une coordonnée du plan, le saut ne dépend pas du
zoom. Les marques de fenêtre passent par les raccourcis par défaut : `Mod+m h` pose
la marque `h` sur la fenêtre focalisée, et `Mod+Shift+m h` y ramène plus tard.
Avec `Shift+h` au lieu de `h`, la marque est globale (`H`), et le saut suit la
fenêtre même sur un autre plan.

> **Pas encore :** impossible pour l'instant d'indiquer « cette application
> *s'ouvre* toujours à l'ancre Y » (le spawn-at-anchor est reporté). La solution
> la plus proche aujourd'hui combine une
> [règle de fenêtre](@/docs/concepts.fr.md#regles-de-fenetre) qui envoie
> l'application vers un plan fixe et un raccourci `anchor-jump` pour s'y rendre.

{{ clip(name="recipe-spatial", alt="La vue saute entre trois zones ancrées, dézoome pour les montrer toutes, puis revient au moyeu.") }}

## Quand l'utiliser

- Vous avez un ensemble fixe de contextes auxquels vous revenez constamment, et
  vous voulez les retrouver à des *lieux* fixes.
- Vous raisonnez en géographie plutôt qu'en listes : « l'e-mail est à droite du
  moyeu ».
- Vous voulez précisément le flux de travail qu'un ruban défilant 1D ne peut
  pas offrir.

## Mélangez-les

Associez les ancres aux [groupes](@/docs/concepts.fr.md#groupes) pour que
chaque satellite forme sa propre grappe de fenêtres.
[Étiquetez](@/docs/concepts.fr.md#etiquettes) les satellites pour amener un
groupe de travail dans le moyeu à la demande avec gather/summon. Répartissez les
satellites sur quelques [plans](@/docs/concepts.fr.md#plans) si une seule toile
ne suffit pas. Voir aussi
[façon niri](@/docs/recipe-niri-like.fr.md),
[façon driftwm](@/docs/recipe-driftwm-like.fr.md) et
[façon i3/sway](@/docs/recipe-i3-sway-like.fr.md).
