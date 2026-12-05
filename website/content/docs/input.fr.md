+++
title = "Périphériques d'entrée"
description = "Disposition du clavier et raccourcis, réglages de la souris et du pavé tactile, gestes du pavé tactile, tablettes graphiques, écrans tactiles, et applications qui accaparent le clavier."
weight = 130

[extra]
family = "reference"
+++

Tout ce qui suit se trouve dans le bloc `input`, le bloc `gestures` ou vos
raccourcis. Les réglages du pointeur et du pavé tactile s'appliquent à la vraie
session ; quand atlaswm tourne en imbriqué, c'est le compositeur hôte qui gère
ces périphériques.

## Clavier

```kdl
input {
    xkb-layout "fr"
    xkb-variant ""
    xkb-options "caps:escape"
    repeat-delay 200
    repeat-rate 25
}
```

- `xkb-layout`, `xkb-variant` et `xkb-options` prennent les noms XKB habituels.
  Laissés vides, ils se rabattent sur les variables d'environnement
  `XKB_DEFAULT_*`. Un nom qui n'existe pas est signalé comme une erreur de
  configuration, et la dernière disposition valide reste en place.
- `repeat-delay` est le temps pendant lequel une touche est maintenue avant de se
  répéter, en millisecondes ; `repeat-rate` est le nombre de répétitions par
  seconde.
- Les voyants Verr. Maj, Verr. Num et Arrêt défil suivent leur état.

**Les raccourcis correspondent à la touche physique.** `Mod+1` est la touche qui
porte le 1, quelle que soit la disposition. En azerty, elle tape `&`, et vous
écrivez tout de même `Mod+1`. Les lettres fonctionnent de la même façon :
`Mod+q` est la touche qui tape `q` dans votre disposition. Verr. Maj et Verr. Num
ne changent jamais ce à quoi correspond un raccourci. Voir
[Raccourcis clavier](@/docs/keybindings.fr.md).

## Souris et pavé tactile

Souris et pavés tactiles se règlent séparément. Un pavé tactile est tout
périphérique de pointage capable du clic par tapotement ; tout le reste compte
comme une souris.

```kdl
input {
    mouse {
        accel-speed 0.0
        accel-profile "flat"
    }
    touchpad {
        tap #true
        natural-scroll #true
        dwt #true
        click-method "clickfinger"
    }
}
```

- `accel-speed` va de -1.0 (le plus lent) à 1.0 (le plus rapide) ; 0.0 est la
  valeur par défaut du périphérique.
- `accel-profile` vaut `"adaptive"` (les mouvements rapides vont plus loin, la
  valeur par défaut) ou `"flat"` (pas de courbe d'accélération, ce que
  préfèrent beaucoup de joueurs).
- `tap` active ou désactive le clic par tapotement.
- `natural-scroll` fait suivre vos doigts au contenu, comme sur un téléphone.
- `dwt` désactive le pavé tactile pendant que vous tapez.
- `click-method` vaut `"clickfinger"` (un, deux ou trois doigts font un clic
  gauche, droit ou du milieu) ou `"button-areas"` (les coins inférieurs servent
  de boutons).

Les réglages que vous omettez gardent la valeur par défaut du périphérique.

### À la souris

- Cliquer sur une fenêtre lui donne le focus.
- `Mod` + glisser avec le bouton gauche déplace une fenêtre flottante.
- `Mod` + glisser avec le bouton droit redimensionne une fenêtre flottante depuis
  le coin le plus proche du pointeur.
- `Mod` + glisser avec le bouton droit sur une fenêtre tuilée déplace les bords
  les plus proches du pointeur.
- `Mod` + molette zoome le long de l'échelle de zoom : vers le bas pour dézoomer,
  vers le haut pour zoomer.

## Gestes du pavé tactile

```kdl
gestures {
    pan-fingers 3
    switch-fingers 4
    zoom-fingers 3
}
```

- Un balayage à `pan-fingers` doigts fait défiler le plan ; le contenu suit vos
  doigts.
- Un balayage à `switch-fingers` doigts vers la gauche ou la droite change de
  plan ; vers le haut ou le bas, il ouvre ou ferme l'aperçu.
- Un pincement à `zoom-fingers` doigts zoome autour du pointeur.
- `Mod` + défilement à deux doigts zoome aussi.

Mettez un nombre à 0 pour désactiver le geste correspondant. Le défilement et le
pincement à deux doigts vont toujours à l'application sous le pointeur.

## Tablettes graphiques

Les tablettes graphiques fonctionnent dans les applications qui les prennent en
charge (Krita, GIMP, Xournal++), avec la pression et l'inclinaison. Le stylet
couvre le moniteur actif, et le pointeur le suit. Il n'y a rien à configurer.

## Écrans tactiles

Un toucher agit comme un pointeur sur la fenêtre sous votre doigt, sur le
moniteur actif. Un ou deux doigts vont à l'application : vous pouvez y faire
défiler et zoomer en pinçant. Avec plus de doigts, l'écran tactile reprend les
gestes du pavé tactile et les mêmes nombres de `gestures { }` : par défaut,
trois doigts font défiler le plan et zooment en pinçant ; quatre doigts
balayés vers la gauche ou la droite changent de plan, vers le haut ou le bas
ouvrent ou ferment l'aperçu.

## Applications qui accaparent le clavier

Les machines virtuelles, les bureaux à distance et certains jeux peuvent demander
à recevoir toutes les touches, y compris celles qu'atlaswm associe à des
raccourcis. Tant qu'une telle fenêtre a le focus, les raccourcis d'atlaswm lui
sont transmis. Seuls les changements de terminal virtuel (`Ctrl+Alt+F1`…`F6`)
agissent encore. Cliquez sur une autre fenêtre pour retrouver vos raccourcis.
