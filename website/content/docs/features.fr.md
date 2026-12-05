+++
title = "Tour d'horizon des fonctionnalités"
description = "Un tour de tout ce que fait atlaswm, regroupé par usage, avec des liens vers les détails."
weight = 190

[extra]
family = "reference"
+++

Avant d'installer, la page [Compatibilité](@/docs/compatibility.fr.md) dit ce
qui a été vérifié, en imbriqué et en session de connexion, et sur quelles
machines.

atlaswm est un compositeur Wayland en tuiles dont le bureau est un seul plan 2D
infini. Les fenêtres s'y tuilent en rangées et en colonnes, n'importe où, et
chaque moniteur est une vue que vous déplacez et zoomez sur ce plan. Cette page
passe en revue toutes les fonctionnalités, regroupées par usage, et renvoie à
la page qui donne les détails.

## Le tuilage sur un plan

- **Rangées, colonnes et cellules.** Les nouvelles fenêtres s'ouvrent en
  colonnes le long d'une rangée. Une colonne empile des cellules, et une cellule
  peut à son tour se diviser, horizontalement ou verticalement, ou contenir des
  onglets. Déplacer une fenêtre au-delà du haut ou du bas du plan crée une
  nouvelle rangée. Voir [Modèle mental](@/docs/mental-model.fr.md).
- **Flottant, plein écran, maximisé.** Toute fenêtre peut flotter au-dessus des
  tuiles (`Mod+space`), passer en plein écran (`Mod+f`) ou être maximisée : sa
  colonne et sa rangée occupent tout l'écran, et elle reste tuilée.
  Les boîtes de dialogue, les écrans de démarrage et les fenêtres de taille fixe
  flottent d'elles-mêmes.
- **Groupes.** Des amas de fenêtres distincts sur le même plan, chacun tuilé de
  son côté, avec des touches pour passer de l'un à l'autre. Voir
  [Concepts](@/docs/concepts.fr.md#groupes).
- **Dimensionnement.** Parcourez des largeurs de colonne prédéfinies (`Mod+s`),
  réglez une colonne ou une rangée à une fraction de l'écran, redimensionnez pas
  à pas dans le sous-mode resize (`Mod+r`), ou faites glisser une jointure avec
  `Mod` et le bouton droit de la souris. Une taille minimale garde les fenêtres
  utilisables.

## Se déplacer

- **Le focus suit les touches.** `Mod+h/j/k/l` déplacent le focus, et la vue
  glisse pour garder la fenêtre ciblée à l'écran.
- **Panoramique et zoom.** Déplacez librement la vue (`Mod+Ctrl+h/j/k/l`, ou un
  balayage à trois doigts), et dézoomez le long d'une échelle (`Mod+z`) qui se
  termine par le plan entier à l'écran.
- **Plans.** Comme des espaces de travail, mais chacun est un plan complet :
  `Mod+1`…`Mod+0` changent de plan, `Mod+Shift+1`… y envoient la fenêtre ciblée,
  et l'aperçu (`Mod+o`) montre tous les plans à la fois. Voir
  [Concepts](@/docs/concepts.fr.md#plans).
- **Sauts.** `Mod+Tab` liste les fenêtres récentes, chacune avec une lettre à
  presser. `window-jump` appose un badge sur chaque fenêtre à l'écran. Les
  marques nomment une fenêtre (`Mod+m`), les ancres nomment un endroit du plan,
  et `window-focus-back` vous ramène à la fenêtre d'où vous venez.

## Organiser les fenêtres

- **Étiquettes.** Des libellés libres sur les fenêtres, posés par une touche,
  une règle de fenêtre ou `atlasctl`.
- **Ardoises.** Gather tuile toutes les fenêtres portant une étiquette dans une
  vue temporaire ; summon les fait flotter au-dessus de ce que vous êtes en train
  de faire. L'un comme l'autre se referme par la même bascule. Voir
  [Concepts](@/docs/concepts.fr.md#ardoises-gather-et-summon).
- **Règles de fenêtre.** Faites correspondre une fenêtre par app-id ou par titre
  et choisissez son plan, ses étiquettes, sa taille, si elle flotte ou si elle
  s'ouvre en onglet. Voir [Concepts](@/docs/concepts.fr.md#regles-de-fenetre).

## Plusieurs moniteurs

Chaque moniteur a sa propre vue et peut afficher n'importe quel plan. Placez-les par nom de connecteur,
faites-les pivoter, choisissez un mode d'affichage comme 144 Hz, et activez la
fréquence de rafraîchissement variable. Des touches déplacent le focus ou une
fenêtre vers un autre moniteur. Débrancher un moniteur ne dérange jamais
l'autre, et le rebrancher restaure sa vue. Voir
[Plusieurs moniteurs](@/docs/multi-monitor.fr.md).

## Périphériques d'entrée

Les raccourcis correspondent à la touche physique, donc ceux par défaut
fonctionnent avec n'importe quelle disposition de clavier. Les réglages des
souris et des pavés tactiles couvrent l'accélération, le clic par tapotement et
le défilement naturel, entre autres. Les gestes du pavé tactile déplacent la vue, zooment, changent de
plan et ouvrent l'aperçu. Les tablettes graphiques transmettent la pression et
l'inclinaison. Voir [Périphériques d'entrée](@/docs/input.fr.md).

## Apparence et ressenti

Le panoramique, le zoom, les déplacements et redimensionnements de fenêtres, et
les nouvelles fenêtres sont animés, avec un choix de courbes de lissage, ou
aucune. Les espacements, les bordures et leurs couleurs se règlent à votre
guise, et une fenêtre qui réclame votre attention reçoit une bordure d'urgence.
Voir [Apparence et animations](@/docs/appearance.fr.md).

## Applications et jeux

Les applications et les jeux X11 tournent via XWayland, avec le verrouillage du
pointeur et le mouvement relatif pour la visée à la souris. La fréquence de
rafraîchissement variable peut suivre les jeux en plein écran. Cliquer sur un
lien dans une application amène votre navigateur au premier plan, tandis que les
autres applications ne peuvent que demander votre attention. Le partage d'écran
fonctionne pour des moniteurs entiers. Voir
[Applications et jeux](@/docs/apps-and-games.fr.md).

## Verrouillage et session

Verrouillez l'écran avec n'importe quel verrouilleur ext-session-lock (swaylock,
hyprlock), par une touche ou automatiquement après une période sans activité.
Une vidéo en lecture garde l'écran éveillé. atlaswm démarre les cibles systemd
qu'attendent les services de bureau. Voir
[Verrouillage et session](@/docs/session.fr.md).

## Configuration et outils

- **Un seul fichier.** `~/.config/atlaswm/config.kdl` ne contient que ce que vous
  changez, et se recharge dès que vous enregistrez. Une erreur laisse tourner la
  dernière configuration valide et affiche l'erreur à l'écran. Voir
  [Configuration](@/docs/configuration.fr.md).
- **Aide à l'écran.** Dans un sous-mode, `F1` liste ses touches ; `Mod+F1` liste
  tous les raccourcis. Voir [Raccourcis clavier](@/docs/keybindings.fr.md).
- **Scripts.** `atlasctl` exécute n'importe quelle action, interroge l'état et
  diffuse les événements, et s'accompagne de modules waybar pour le plan et le
  sous-mode courants. Voir [Intégration](@/docs/integration.fr.md).

## Protocoles pris en charge

atlaswm implémente les protocoles Wayland suivants, utiles aux barres, aux
lanceurs et aux autres outils :

- **Fenêtres :** xdg-shell, xdg-decoration (les bordures sont dessinées par
  atlaswm), xdg-activation, wlr-layer-shell, XWayland.
- **Entrée :** pointer-constraints, relative-pointer, pointer-gestures,
  tablet-v2, keyboard-shortcuts-inhibit.
- **Session :** ext-session-lock, ext-idle-notify, idle-inhibit,
  xdg-system-bell.
- **Graphismes :** linux-dmabuf, linux-drm-syncobj (explicit sync), viewporter,
  xdg-output.
- **Presse-papiers et capture :** data-device, primary-selection,
  wlr-data-control, wlr-screencopy.

Pas encore pris en charge : le partage d'une seule fenêtre
(ext-image-copy-capture), les listes de fenêtres façon barre des tâches
(ext-foreign-toplevel-list), le tearing pour les jeux (tearing-control) et la
mise à l'échelle fractionnaire.
