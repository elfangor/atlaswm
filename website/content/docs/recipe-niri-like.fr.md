+++
title = "Recette : façon niri"
description = "Une seule rangée, des colonnes qui défilent en X : atlaswm utilisé comme niri, sur un plan 2D. Le ruban défilant horizontal, avec la seconde dimension disponible au besoin."
weight = 60

[extra]
family = "learn"
+++

[niri](https://github.com/niri-wm/niri) a affranchi le tuileur de la grille
fixe d'espaces de travail : les fenêtres se placent sur un **ruban horizontal**
de colonnes sans fin, que vous faites défiler. Dans atlaswm, ce ruban n'est
qu'une rangée d'un plan 2D. Utilisez le plan comme le ruban de niri pour
retrouver la même sensation ; l'axe vertical reste disponible dès que vous en
avez besoin.

## La sensation

Les fenêtres s'ouvrent dans des colonnes qui s'ajoutent vers la droite.
Déplacer le focus à gauche ou à droite fait suivre la vue pour garder la colonne
focalisée visible, et aucun « bord d'écran » n'arrête la disposition. Chaque
nouvelle fenêtre allonge le ruban. Quand une colonne se remplit, vous y empilez
des fenêtres (l'axe vertical), mais le mouvement principal reste horizontal :
une longue suite de colonnes qui défile.

## Les primitives atlaswm utilisées

- **Un plan**, utilisé comme une seule rangée : les colonnes côte à côte, le
  déplacement le long de X.
- **Un focus qui déplace la vue** : déplacer le focus vers une colonne hors
  écran y amène la vue (comportement intégré, sans configuration).
- **Le déplacement en X** pour défiler librement sans bouger le focus.
- **Les préréglages de largeur de colonne** (`column-width-cycle`) pour
  retrouver le « réglage de la largeur de colonne » de niri.

## Config

À copier dans `~/.config/atlaswm/config.kdl`. Cette configuration garde toutes
les valeurs par défaut et renforce seulement le flux horizontal avec des
raccourcis explicites et pratiques :

```kdl
// Lance dans une nouvelle colonne à droite ; empile à la verticale seulement à la demande.
binds {
    "Mod+Return" "terminal-spawn"
    "Mod+Shift+Return" "terminal-spawn:below"

    // Déplace le focus le long du ruban (la vue défile pour suivre).
    "Mod+h" "window-focus:left"
    "Mod+l" "window-focus:right"
    "Mod+k" "window-focus:up"
    "Mod+j" "window-focus:down"

    // Emporte la fenêtre focalisée le long du ruban.
    "Mod+Shift+h" "window-move:left"
    "Mod+Shift+l" "window-move:right"

    // Défile librement le ruban sans bouger le focus.
    "Mod+Ctrl+h" "view-pan:left"
    "Mod+Ctrl+l" "view-pan:right"

    // Largeur de colonne façon niri : parcourt les préréglages.
    "Mod+s" "column-width-cycle"
    "Mod+Shift+s" "column-width-cycle-back"

    // Cale une colonne sur une fraction de l'écran.
    "Mod+u" "column-width-set:1/3"
    "Mod+i" "column-width-set:2/3"
    "Mod+Shift+f" "column-width-set:1"
}
```

{{ clip(name="recipe-niri", alt="Le focus avance vers la droite le long d'une rangée de colonnes, une colonne change de largeur, puis une fenêtre part à gauche.") }}

## Quand l'utiliser

- Vous raisonnez déjà avec le ruban défilant de niri et vous le voulez sur
  Wayland, avec un cœur Smithay.
- Vous préférez *un long espace de travail* à plusieurs petits : vous l'étendez
  vers la droite au lieu de changer d'espace.
- Vous voulez pouvoir utiliser la seconde dimension (pousser une fenêtre
  au-delà du bord haut ou bas pour démarrer une rangée) sans y être obligé.

## Mélangez-les

Vous pouvez rester sur une seule dimension ou aller plus loin : empiler les
fenêtres à la verticale quand une colonne se remplit, ajouter quelques
[plans](@/docs/concepts.fr.md#plans) comme espaces de travail occasionnels pour
un « contexte différent », ou dézoomer (`Mod+z`) jusqu'à un aperçu fit-plane de
tout le ruban. Voir aussi les autres recettes
([façon driftwm](@/docs/recipe-driftwm-like.fr.md),
[façon i3/sway](@/docs/recipe-i3-sway-like.fr.md),
[moyeu spatial](@/docs/recipe-spatial-hub.fr.md)), ou
[construisez la vôtre](@/docs/concepts.fr.md).
