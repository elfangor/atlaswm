+++
title = "Premier lancement"
description = "Lancer, cibler, déplacer, parcourir et zoomer : les quelques touches qui suffisent pour prendre en main le plan dès les premières minutes."
weight = 30
+++

Au départ, l'écran est vide : vous regardez le plan, une toile sans limites
dont votre écran est une vue. Cette page présente les touches de base dans
l'ordre où vous les apprendrez. (`Mod` vaut **Alt** en imbriqué et **Super** sur
une vraie session ; cette page écrit `Mod`.)

Si les termes *plan*, *colonne* et *cellule* ne vous sont pas encore familiers,
lisez d'abord le [modèle mental](@/docs/mental-model.fr.md). La page est courte
et explique la logique de chaque touche.

## 1. Lancer une fenêtre

```text
Mod+Return            nouveau terminal dans une nouvelle colonne
Mod+Shift+Return      nouveau terminal empilé en dessous dans la même colonne
```

Appuyez plusieurs fois sur `Mod+Return` : les terminaux se placent en colonnes,
de gauche à droite. `Mod+Shift+Return` empile le suivant **en dessous** de la
fenêtre focalisée, dans la même colonne. Tout le tuilage repose sur ce
principe : les colonnes à l'horizontale, les cellules à la verticale.

## 2. Déplacer le focus

```text
Mod+h / Mod+j / Mod+k / Mod+l     focus gauche / bas / haut / droite
```

Les directions sont celles de vim. Le focus porte sur une seule fenêtre,
signalée par une bordure vive. Déplacer le focus vers une fenêtre située au-delà
du bord de l'écran **déplace la vue pour la ramener à l'écran** : la fenêtre
focalisée ne reste jamais cachée derrière le bord de l'écran.

## 3. Déplacer la fenêtre

```text
Mod+Shift+h/j/k/l     déplace la fenêtre focalisée gauche / bas / haut / droite
```

Avec Shift en plus, les mêmes touches déplacent la *fenêtre* au lieu du focus.
Une fenêtre poussée au-delà du bord **haut ou bas** de la feuille démarre une
**nouvelle rangée** : c'est la seconde dimension. Les rangées s'empilent à la
verticale, et dans une rangée les colonnes se suivent à l'horizontale.

## 4. Déplacer la vue

```text
Mod+Ctrl+h/j/k/l      déplace la vue gauche / bas / haut / droite
```

La vue suit le focus d'elle-même, mais vous pouvez aussi la piloter
directement : déplacez-la dans l'une des quatre directions pour regarder une
autre partie du plan sans bouger aucune fenêtre. (Le sous-mode `pan`, sur
`Mod+w`, permet aussi de se déplacer avec `h/j/k/l` seuls ; `Escape` le quitte.)

## 5. Dézoomer pour tout voir

```text
Mod+z                 dézoome d'un cran sur l'échelle
Mod+Shift+z           re-zoome
Mod+scroll            parcourt la même échelle à la molette
```

La vue zoome aussi, le long d'une échelle fixe :
`100% → 50% → fit-plane → (aperçu)`. Le cran **fit-plane** montre toutes les
fenêtres du plan à la fois, centrées. C'est l'aperçu du plan, mais il s'agit
d'un simple niveau de zoom : vous continuez à travailler dézoomé (cliquer pour
focaliser, lancer, redimensionner, faire glisser). Chaque cran garde fixe le
centre de l'écran, donc ce que vous regardiez reste en place.

Un cran au-delà de fit-plane ouvre l'**aperçu global**, qui montre chaque plan
du réservoir comme une mini-toile en direct. Les détails se trouvent dans
[Concepts](@/docs/concepts.fr.md#apercu).

## 6. Le reste de l'essentiel

```text
Mod+t                 onglet / dégroupe la colonne focalisée
Mod+Tab               fenêtres récentes (une lettre)
Mod+space             flotter / re-tuiler la fenêtre focalisée
Mod+f                 bascule plein écran
Mod+s / Mod+Shift+s   parcourt les préréglages de largeur de colonne
Mod+q                 ferme la fenêtre focalisée
Mod+Shift+e           quitte atlaswm
```

`Mod`+clic gauche fait glisser une fenêtre flottante ; `Mod`+clic droit
redimensionne une jointure entre tuiles (ou une fenêtre flottante par son coin).

## Où aller ensuite

- **[Raccourcis](@/docs/keybindings.fr.md)** : la table complète des raccourcis
  par défaut, leur réassignation, et les sous-modes de redimensionnement et de
  plans.
- **[Configuration](@/docs/configuration.fr.md)** : le fichier KDL rechargé à
  chaud, son emplacement et le rôle de chaque bloc.
- **[Concepts](@/docs/concepts.fr.md)** : plans, étiquettes, ardoises, ancres,
  marques et groupes, les primitives à combiner en flux de travail.
- **[Recettes de flux de travail](@/docs/recipe-niri-like.fr.md)** : des
  configurations à copier-coller pour faire d'atlaswm un environnement façon
  niri, driftwm, i3/sway ou spatial.
