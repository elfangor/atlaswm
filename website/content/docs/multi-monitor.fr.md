+++
title = "Plusieurs moniteurs"
description = "Disposez les moniteurs, donnez un plan à chacun, choisissez un mode d'affichage et une fréquence de rafraîchissement, et passez de l'un à l'autre. Le branchement à chaud ne dérange jamais les autres écrans."
weight = 120

[extra]
family = "reference"
+++

Chaque moniteur est une vue sur un plan. Deux moniteurs peuvent afficher deux
plans différents, côte à côte, ou deux fois le même plan. Les plans et leurs
fenêtres appartiennent à la session, pas à un moniteur : brancher et débrancher
des écrans ne déplace donc jamais une fenêtre.

La plupart des réglages de cette page s'appliquent à la vraie session (le
backend DRM). Quand atlaswm tourne en imbriqué dans une fenêtre, cette fenêtre
est son seul moniteur.

## Disposer les moniteurs

Le bloc `outputs` place chaque moniteur par son nom de connecteur. `x` croît
vers la droite et `y` vers le bas, en pixels logiques :

```kdl
outputs {
    "DP-1"     x=0    y=0  plane=1
    "HDMI-A-1" x=1920 y=0  plane=2
}
```

- Un moniteur que vous ne listez pas est placé à droite des autres.
- `plane=N` est le plan sur lequel un moniteur démarre. Sans lui, le moniteur
  affiche le plan qui est actif au moment où il s'allume.
- `transform="90"`, `"180"` ou `"270"` fait pivoter un moniteur, pour un écran
  en mode portrait. Sa taille logique devient hauteur × largeur.
- Avec `scale=2` (nombres entiers uniquement), un moniteur haute densité utilise
  deux fois plus de pixels par pixel logique. Un moniteur 3840×2160 à
  l'échelle 2 occupe 1920×1080 dans la disposition, son voisin de droite se
  place donc à `x=1920`. La mise à l'échelle est récente et peu testée.

Pour trouver les noms de connecteur, cherchez les lignes
`DRM: bringing up connector` dans `~/.local/state/atlaswm/session.log`.

## Mode d'affichage et fréquence de rafraîchissement

Par défaut, un moniteur utilise le mode qu'il préfère, souvent 60 Hz même sur
une dalle plus rapide. `mode="WxH@Hz"` en choisit un autre :

```kdl
outputs {
    "DP-1" x=0 y=0 mode="2560x1440@144"
}
```

Si le moniteur ne propose pas ce mode, atlaswm consigne les modes qu'il propose
et garde le mode préféré. Un changement de mode s'applique dès l'enregistrement.

`vrr` active la fréquence de rafraîchissement variable (adaptive sync), pour que
l'écran se rafraîchisse quand une nouvelle image est prête plutôt qu'à cadence
fixe :

- `vrr="on-demand"` seulement quand une fenêtre plein écran est sur ce
  moniteur : les jeux et la vidéo en profitent, le bureau non. C'est un bon
  choix par défaut.
- `vrr="always"` dès que le moniteur est allumé.
- `vrr="off"` est la valeur par défaut.

Sur les cartes NVIDIA, la fréquence de rafraîchissement variable ne fonctionne
qu'en DisplayPort.

## Le moniteur actif

Les actions au clavier agissent sur le moniteur actif : celui sous le pointeur,
ou celui que vous avez choisi en dernier avec `output-focus`. Changer de plan,
ouvrir un terminal, déplacer la vue et zoomer, tout se passe là.

Les plans sont partagés par tous les moniteurs. `plane-switch:3` affiche le
plan 3 sur le moniteur actif. Si le plan 3 est déjà sur l'autre moniteur, les
deux l'affichent désormais, chacun avec sa propre vue. C'est voulu : un moniteur
peut suivre une partie du plan pendant que l'autre en montre une autre.

## Passer d'un moniteur à l'autre

Il n'y a pas de raccourci par défaut pour ces actions ; ajoutez ceux que vous
voulez :

```kdl
binds {
    "Mod+Alt+l"       "output-focus:right"
    "Mod+Alt+h"       "output-focus:left"
    "Mod+Alt+Shift+l" "window-to-output:right"
    "Mod+Alt+Shift+h" "window-to-output:left"
}
```

- `output-focus` fait d'un autre moniteur le moniteur actif, sans déplacer le
  pointeur.
- `window-to-output` envoie la fenêtre ciblée vers le plan qu'affiche un autre
  moniteur, et le focus la suit.

Les deux prennent une direction (`left`, `right`, `up`, `down`), un numéro ou un
nom de connecteur (`DP-1`). Les moniteurs sont numérotés de gauche à droite,
puis de haut en bas, donc `output-focus:1` est toujours celui le plus à gauche,
quel que soit l'ordre dans lequel ils ont été branchés.

## Brancher et débrancher

Les moniteurs vont et viennent pendant que la session tourne :

- **Débrancher** un moniteur retire sa vue. Les autres moniteurs gardent
  exactement ce qu'ils affichaient, et aucune fenêtre ne bouge.
- **Le rebrancher** restaure le plan, la position et le zoom qu'il avait,
  retrouvés par nom de connecteur.
- **Débrancher le dernier moniteur** laisse la session tourner, sans écran.

Le bloc `outputs` s'applique à un moniteur chaque fois qu'il apparaît : un écran
que vous connectez plus tard est donc placé et configuré comme les autres.
