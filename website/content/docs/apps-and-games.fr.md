+++
title = "Applications et jeux"
description = "Les applications et jeux X11 via XWayland, le verrouillage du pointeur pour la visée à la souris, les boîtes de dialogue, quelle application reçoit le focus quand une autre le demande, le partage d'écran et le presse-papiers."
weight = 150

[extra]
family = "reference"
+++

## Applications X11

Les applications X11 comme Steam, Discord et beaucoup de jeux tournent via
XWayland, qu'atlaswm démarre de lui-même. Les programmes lancés par atlaswm
reçoivent `DISPLAY`, donc `echo $DISPLAY` dans un terminal affiche quelque chose
comme `:1`.

Les fenêtres X11 se tuilent comme les autres. Une fenêtre tuilée ne peut pas se
déplacer ni se redimensionner elle-même, car c'est la disposition qui décide de
sa taille ; rendez-la flottante (`Mod+space`, ou une règle `float #true`) quand
une application en a besoin. Voir
[Dépannage](@/docs/troubleshooting.fr.md#problemes-d-applications-xwayland) si
une application X11 se comporte mal.

## Jeux

- **Plein écran.** `Mod+f` le bascule. Avec `vrr="on-demand"` sur le moniteur,
  la fréquence de rafraîchissement variable s'active tant qu'un jeu est en plein
  écran (voir
  [Plusieurs moniteurs](@/docs/multi-monitor.fr.md#mode-d-affichage-et-frequence-de-rafraichissement)).
- **Visée à la souris.** Les jeux peuvent verrouiller le pointeur et lire le
  mouvement relatif, comme ils s'y attendent. Le verrou est relâché quand le
  focus passe à une autre fenêtre. Pour libérer le pointeur d'un jeu qui ne le
  lâche pas, assignez `pointer-unlock` :

  ```kdl
  binds {
      "Mod+Escape" "pointer-unlock"
  }
  ```

- **Rester éveillé.** Un jeu ou un lecteur vidéo qui inhibe la détection
  d'inactivité empêche le verrouillage automatique de se déclencher.
- **Entrée souris brute.** `accel-profile "flat"` désactive l'accélération du
  pointeur ; voir
  [Périphériques d'entrée](@/docs/input.fr.md#souris-et-pave-tactile).
- **Pas encore :** le tearing (présentation immédiate) pour une latence plus
  faible.

## Boîtes de dialogue et petites fenêtres

Les boîtes de dialogue, les sélecteurs de fichiers, les écrans de démarrage et
les fenêtres de taille fixe flottent, centrés, à la taille qu'ils demandent, au
lieu de réorganiser vos tuiles. Pour qu'une de ces fenêtres reste tuilée, ajoutez
une règle avec `float #false` :

```kdl
rules {
    rule {
        match app-id="^org.gnome.Calculator$"
        float #false
    }
}
```

## Focus et attention

Les applications demandent le focus dans deux situations, qu'atlaswm distingue :

- **Passage de relais.** Vous cliquez sur un lien dans Discord, et le navigateur
  doit passer au premier plan. Quand la demande vient de l'application que vous
  utilisiez, dans les dix secondes qui suivent votre clic, atlaswm donne le focus
  à la fenêtre cible, en changeant de plan ou de moniteur si besoin.
- **Tout le reste.** Une application en arrière-plan qui demande le focus, ou qui
  fait sonner la cloche, ne l'obtient pas. Sa fenêtre prend la couleur
  `border-urgent` jusqu'à ce que vous y passiez.

`window-focus-urgent` saute à la plus ancienne fenêtre en attente d'attention,
sur n'importe quel plan ou moniteur :

```kdl
binds {
    "Mod+u" "window-focus-urgent"
}
```

Les barres peuvent aussi afficher les fenêtres urgentes : `atlasctl subscribe`
émet un événement quand une fenêtre devient urgente et quand elle cesse de
l'être. Voir [Intégration](@/docs/integration.fr.md).

## Partage d'écran et captures d'écran

Les navigateurs, OBS et les applications de visioconférence peuvent partager un
moniteur entier, via xdg-desktop-portal-wlr. Quand ils le demandent, un
sélecteur vous laisse choisir le moniteur. Le partage d'une seule fenêtre n'est
pas encore pris en charge : pour partager une application, mettez-la en plein
écran et partagez son moniteur. L'installation et les correctifs se trouvent dans
[Dépannage](@/docs/troubleshooting.fr.md#partage-d-ecran).

Les outils de capture d'écran et d'enregistrement qui utilisent wlr-screencopy
fonctionnent directement, comme `grim`, `grim -g "$(slurp)"` pour une région et
`wf-recorder`. Assignez-en un à une touche avec `spawn:` :

```kdl
binds {
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/screenshot.png"
}
```

## Presse-papiers

Le copier-coller fonctionne entre applications Wayland et X11. Sélectionner du
texte et le coller avec le bouton du milieu fonctionne aussi (sélection
primaire). Les gestionnaires de presse-papiers et `wl-copy`/`wl-paste`
fonctionnent via wlr-data-control.
