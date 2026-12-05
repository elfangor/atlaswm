+++
title = "Modèle mental"
description = "Plan, vue, rangées, colonnes, cellules, onglets, divisions et fenêtres flottantes : le vocabulaire sur lequel reposent les raccourcis."
weight = 40

[extra]
family = "learn"
+++

atlaswm est un compositeur Wayland en tuiles construit autour d'un **plan 2D
infini**. Cette page en présente le vocabulaire. Une fois celui-ci acquis, les
raccourcis se comprennent d'eux-mêmes.

## Plan et vue

Un **plan** est une toile 2D sans limites. Les fenêtres y occupent des
coordonnées et peuvent s'étendre dans toutes les directions : aucun « bord
d'écran » n'arrête la disposition.

Votre écran est une **vue** : un rectangle qui montre une partie du plan. Vous
le **déplacez** en X *et* en Y, contrairement à un ruban défilant 1D, et vous
**dézoomez** pour en voir davantage. La vue appartient à l'*écran* et non au
plan : avec deux écrans, chacun peut montrer un endroit différent.

```text
        le plan (sans limites)
   ┌───────────────────────────────────────────┐
   │   ┌──────┐                                 │
   │   │ mail │     ┌─────────────────┐         │
   │   └──────┘     │                 │  ← votre vue (l'écran)
   │                │  [term][editor] │         │
   │   ┌────────┐   │                 │         │
   │   │ chat   │   └─────────────────┘         │
   │   └────────┘                ┌────────┐     │
   │                             │ browser│     │
   │                             └────────┘     │
   └───────────────────────────────────────────┘
```

Déplacez la vue avec `Mod+Ctrl+h/j/k/l`, dézoomez et zoomez avec `Mod+z` /
`Mod+Shift+z`. La vue suit le focus : déplacer le focus vers une fenêtre hors
écran la ramène dans la vue.

{{ shot(name="plane-fit", alt="Vue dézoomée jusqu'à faire tenir tout le plan : deux groupes de terminaux éloignés.", caption="Le plan entier tient à l'écran. Les deux groupes de fenêtres sont loin l'un de l'autre sur le même plan.") }}

## Rangées, colonnes, cellules

Dans un plan, les fenêtres tuilées sont organisées en hiérarchie :

- Un plan est une pile verticale de **rangées**.
- Une rangée est une suite horizontale de **colonnes**.
- Une colonne est une pile verticale de **cellules**.

```text
 rangée 0:  [ col0 ][ col1 ][ col2 ]
 rangée 1:  [ col0 ][ col1 ]
              │
              └ une colonne, ce sont des cellules empilées de haut en bas :
                   ┌──────┐
                   │ cell │
                   ├──────┤
                   │ cell │
                   └──────┘
```

`Mod+Return` ouvre une nouvelle fenêtre dans une nouvelle colonne,
`Mod+Shift+Return` l'empile en dessous dans la même colonne. `Mod+h/j/k/l`
déplace le focus et `Mod+Shift+h/j/k/l` déplace la *fenêtre* ; la pousser
au-delà du bord haut ou bas crée une nouvelle rangée.

## Cellules, divisions et onglets

Une cellule peut contenir davantage qu'une fenêtre, sous la forme d'un arbre
arbitraire :

- **Divisions** : une cellule peut se diviser horizontalement ou verticalement
  en d'autres panneaux, de façon récursive. C'est ici que se trouve
  l'imbrication façon i3/sway.
- **Onglets** : la pile d'une colonne peut se réduire en une seule cellule à
  onglets. Seule la fenêtre active est affichée, et vous passez d'un onglet à
  l'autre. Les onglets cachés sont démappés et ne coûtent donc rien.

## Flottantes et plein écran

- Une fenêtre **flottante** sort du tuilage et se place librement. Déplacez-la
  avec `Mod` + clic gauche, redimensionnez-la avec `Mod` + clic droit.
- Le **plein écran** étend une fenêtre à tout l'écran, au-dessus des barres et
  de tout le reste. Quand vous le désactivez, la fenêtre reprend sa place dans
  les tuiles.

## Au-delà d'un plan

atlaswm fournit d'autres primitives, à combiner pour construire votre flux de
travail :

- un **réservoir de plans**, comme des espaces de travail, chacun étant sa
  propre toile infinie ;
- des **étiquettes** libres sur les fenêtres ;
- les ardoises **gather/summon**, qui rassemblent temporairement les fenêtres
  étiquetées ;
- des **groupes** déconnectés, des grappes de tuiles que vous pouvez déplacer et
  étiqueter en bloc ;
- des **ancres**, des signets de vue nommés ;
- un **aperçu** global, qui montre chaque plan comme une mini-toile en direct.

Ensuite, [installez atlaswm](@/docs/installation.fr.md) et suivez le
[premier lancement](@/docs/first-run.fr.md). La page
[Concepts](@/docs/concepts.fr.md) détaille les plans, étiquettes, ardoises,
ancres, marques et groupes, et les
[recettes de flux de travail](@/docs/recipe-niri-like.fr.md) combinent ces
primitives en configurations prêtes à l'emploi.
