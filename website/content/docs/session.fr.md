+++
title = "Verrouillage et session"
description = "Ce que fait atlaswm à son démarrage et à son arrêt, le verrouillage de l'écran par une touche ou après un temps d'inactivité, le passage à une console texte, et l'emplacement des journaux."
weight = 160

[extra]
family = "reference"
+++

Cette page traite d'atlaswm comme session de connexion, démarrée depuis un
gestionnaire d'affichage comme greetd ou GDM.
[Installation](@/docs/installation.fr.md) explique comment la mettre en place.

## Démarrage et arrêt

Au démarrage de la session, atlaswm :

- écrit son journal dans `~/.local/state/atlaswm/session.log`, en gardant celui
  de la session précédente sous `session.log.old` ;
- transmet `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP` et les variables associées à
  D-Bus et à systemd, pour que les services qu'ils démarrent trouvent la
  session ;
- démarre `atlaswm-session.target`, qui active `graphical-session.target`. Les
  services qui ont besoin d'une session graphique l'attendent ;
  xdg-desktop-portal, et donc le partage d'écran, en fait partie ;
- démarre XWayland, un terminal, et les programmes listés avec
  `spawn-at-startup`.

Le terminal est `$ATLASWM_TERM` si vous le définissez, sinon le premier de foot,
alacritty, kitty et weston-terminal trouvé dans votre `PATH`. `Mod+Return` ouvre
le même.

`Mod+Shift+e` (`session-quit`) met fin à la session sans confirmation. atlaswm
demande d'abord à chaque fenêtre de se fermer et leur laisse jusqu'à 5 secondes,
pour que les applications enregistrent leur état. S'il en reste d'ouvertes (une
application qui demande s'il faut enregistrer, par exemple), la sortie est
annulée et un bandeau les nomme ; quittez à nouveau tant qu'il est affiché pour
sortir quand même. Quitter à nouveau pendant l'attente sort aussi tout de suite.
Les programmes lancés par atlaswm reçoivent SIGTERM, puis SIGKILL une seconde
plus tard. En sortant, atlaswm arrête `atlaswm-session.target`, ce qui arrête
les services liés à la session graphique.

## Verrouiller l'écran

atlaswm n'inclut pas d'écran de verrouillage. Il en fait tourner un via le
protocole ext-session-lock, que prennent en charge swaylock et hyprlock.
Assignez-le à une touche comme n'importe quelle commande :

```kdl
binds {
    "Mod+Ctrl+Escape" "spawn:swaylock -f"
}
```

Pendant que l'écran est verrouillé :

- seul le verrouilleur reçoit les entrées, et aucune autre application ne peut
  déverrouiller la session ;
- `Ctrl+Alt+F1`…`F6` basculent toujours vers une console texte, qui demande sa
  propre connexion ;
- si le verrouilleur plante, l'écran reste verrouillé. Relancez un verrouilleur,
  par exemple depuis une console texte avec `WAYLAND_DISPLAY` pointant vers le
  socket d'atlaswm, et il prend le relais.

## Verrouillage automatique

Le bloc `idle` verrouille l'écran après une période sans activité :

```kdl
idle {
    timeout 300
    command "swaylock -f"
}
```

Après `timeout` secondes sans aucune entrée, atlaswm exécute `command`. Tant
qu'une application inhibe la détection d'inactivité (une vidéo en lecture, un
jeu), il attend ; le délai complet repart de zéro quand l'application cesse de
l'inhiber. Omettez le bloc, ou réglez `timeout 0`, pour le désactiver.

Les outils comme swayidle fonctionnent aussi, via ext-idle-notify. L'extinction
des moniteurs en cas d'inactivité n'est pas encore prise en charge.

## Consoles texte

`Ctrl+Alt+F1` à `Ctrl+Alt+F6` basculent vers un autre terminal virtuel. Revenez
de la même façon, avec la touche de la console sur laquelle tourne atlaswm.
atlaswm se met en pause pendant votre absence et redessine l'écran à votre
retour.

## Journaux

- `~/.local/state/atlaswm/session.log` est le journal de la session. Sa première
  ligne indique la version, le commit, le noyau et, sur NVIDIA, le pilote.
- `debug { trace #true }` écrit aussi `trace.log` à côté : une ligne par action,
  avec ce qu'elle a fait. C'est assez léger pour rester activé.
- Si atlaswm plante, les 256 dernières lignes de trace sont ajoutées à
  `session.log`, que `trace` soit activé ou non.

Voir [Dépannage](@/docs/troubleshooting.fr.md) pour savoir quoi y chercher.
