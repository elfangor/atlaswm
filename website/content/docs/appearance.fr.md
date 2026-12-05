+++
title = "Apparence et animations"
description = "Espacements, bordures et couleurs, la bande d'onglets, le fond d'écran, et les animations du panoramique, du zoom, du déplacement et de l'ouverture des fenêtres."
weight = 140

[extra]
family = "reference"
+++

atlaswm ne dessine pas de barre de titre : une fenêtre, c'est son contenu plus
une bordure. L'apparence vient d'une poignée de réglages dans le bloc
`appearance`, de `gaps` et du bloc `animations`.

## Espacements et bordures

```kdl
gaps 8

appearance {
    border-width 2
    border-focus "#7aa1f7"
    border-unfocused "#33354a"
    border-float "#545c75"
    border-urgent "#f7768e"
}
```

- `gaps` est l'espace entre les fenêtres tuilées, en pixels. La valeur par
  défaut, 0, les tuile bord à bord ; avec des espacements, la bordure se place
  dans l'espace.
- `border-width 0` désactive les bordures.
- La fenêtre ciblée reçoit `border-focus`. Une fenêtre flottante non ciblée
  reçoit `border-float`, et toute autre fenêtre non ciblée `border-unfocused`.
- `border-urgent` signale une fenêtre qui demande votre attention, par exemple
  en faisant sonner la cloche, jusqu'à ce que vous lui donniez le focus.
  `window-focus-urgent` saute à la plus ancienne. Voir
  [Applications et jeux](@/docs/apps-and-games.fr.md#focus-et-attention).

Les couleurs s'écrivent `"#rrggbb"`.

## Onglets, surlignage et badges

```kdl
appearance {
    tab-active "#7aa1f7"
    tab-inactive "#545c75"
    resize-highlight "#e0af68"
    resize-highlight-width 4
    label-size 24
    label-fg "#1a1b26"
    label-bg "#7aa1f7"
}
```

- `tab-active` et `tab-inactive` colorent la bande d'onglets d'une colonne à
  onglets.
- Dans le sous-mode resize (`Mod+r`), la partie de la disposition qu'un
  redimensionnement va changer est encadrée de la couleur `resize-highlight`.
  Réglez `resize-highlight-width 0` pour masquer ce cadre.
- Les lettres que `window-jump` et les fenêtres récentes (`Mod+Tab`) affichent
  par-dessus les fenêtres utilisent `label-size`, `label-fg` et `label-bg`.
  `font` prend le chemin d'un fichier TTF ou OTF (vide signifie la police
  fournie), et `label-keys` est l'alphabet dans lequel les lettres sont prises,
  dans l'ordre.

## Fond d'écran

atlaswm ne dessine pas lui-même de fond d'écran. Lancez un outil de fond d'écran
avec la session : il s'affiche derrière vos fenêtres et derrière les plans dans
l'aperçu :

```kdl
spawn-at-startup "swaybg" "-i" "/path/to/wallpaper.png"
```

Tout outil qui dessine sur la couche d'arrière-plan de layer-shell fonctionne,
comme swaybg ou swww.

## Animations

```kdl
animations {
    enable #true
    duration-ms 150
    curve "ease-out-cubic"
}
```

Ces changements glissent au lieu de sauter :

- le déplacement et le zoom de la vue, y compris quand elle suit le focus ;
- les fenêtres qui se déplacent vers un nouvel endroit et changent de taille ;
- l'apparition d'une nouvelle fenêtre, avec un bref fondu et un effet d'échelle.

`curve` vaut `"linear"`, `"ease-out-cubic"` (départ rapide, arrêt en douceur, la
valeur par défaut) ou `"ease-in-out-cubic"`. `enable #false`, ou
`duration-ms 0`, rend tout instantané. La fermeture des fenêtres n'est pas
encore animée.

## Curseur

Le thème du curseur provient des variables d'environnement habituelles
`XCURSOR_THEME` et `XCURSOR_SIZE`. Si le curseur ressemble à une simple flèche
X, voir
[Dépannage](@/docs/troubleshooting.fr.md#le-curseur-ressemble-a-une-simple-fleche-x).
