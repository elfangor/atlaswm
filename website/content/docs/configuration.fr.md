+++
title = "Configuration"
description = "Un seul fichier KDL rechargé à chaud pilote tout : la touche mod, l'entrée, les raccourcis, les sous-modes, l'apparence, les animations, les règles et plus."
weight = 40
+++

atlaswm ne lit qu'un seul fichier : `$XDG_CONFIG_HOME/atlaswm/config.kdl` (c.-à-d.
`~/.config/atlaswm/config.kdl`). C'est du [KDL](https://kdl.dev), il est
**rechargé à chaud** dans la seconde qui suit l'enregistrement, et une erreur ne
fait jamais tomber la session : la dernière configuration valide continue de
s'exécuter, et l'erreur s'affiche dans un bandeau rouge en haut de l'écran pendant
dix secondes. Votre fichier n'a besoin que des lignes que vous voulez changer ;
tout le reste revient aux valeurs par défaut compilées dans le binaire.

Pour partir d'une base documentée :

```sh
atlasctl default-config > ~/.config/atlaswm/config.kdl
```

## Comment la fusion s'opère

- **Les sections remplacent.** Définissez `appearance { border-width 0 }` et seule
  cette clé change ; le reste de `appearance` conserve ses valeurs par défaut.
- **Les raccourcis fusionnent.** Même motif de touche qu'un raccourci par défaut =
  il est remplacé ; un nouveau motif = il s'ajoute. Vous n'avez pas à ré-énumérer
  tous les raccourcis par défaut.
- **Une mauvaise configuration est inerte.** Une coquille, un verbe inconnu, une
  expression régulière cassée ou une disposition de clavier qui n'existe pas → le
  rechargement échoue, l'erreur s'affiche à l'écran et dans le journal, et la
  configuration précédemment chargée continue de s'exécuter. Corrigez le fichier
  et enregistrez pour réappliquer. Pour vérifier un fichier sans l'appliquer,
  lancez `atlaswm --check-config [path]`.

Deux remarques sur les touches :

- Les raccourcis correspondent à la **touche physique** qui porte le symbole :
  `Mod+1` est la touche qui porte le 1, même en azerty, et `Mod+q` est la touche
  qui tape `q` dans votre disposition. Verr. Maj et Verr. Num n'affectent jamais
  les raccourcis.
- `input { xkb-layout "fr" }` est la façon dont azerty fonctionne sans les
  variables d'environnement `XKB_DEFAULT_*`.

## Les blocs principaux

Une carte rapide de ce qui se trouve où. Chacun est facultatif ; omettez un bloc
pour en prendre les valeurs par défaut.

| Bloc | Ce qu'il contrôle |
|---|---|
| `mod "auto"` | Le modificateur que tous les raccourcis référencent. `auto` = Alt en imbriqué, Super sur une vraie session. À redéfinir avec `alt` ou `super`. |
| `input { … }` | Disposition / variante / options XKB, `repeat-delay` / `repeat-rate` des touches, et réglages `mouse { }` / `touchpad { }`. Voir [Périphériques d'entrée](@/docs/input.fr.md). |
| `pan-step 200` | Pixels déplacés par action de panoramique. |
| `gaps 0` | Espacement (px) entre les fenêtres tuilées. `0` = sans espace. |
| `zoom-steps 1.0 0.5` | L'échelle de zoom : facteurs décroissants dans `(0, 1]`. Le « fit-plane » (ajustement au plan) est toujours ajouté comme dernier échelon. |
| `resize { step-px step-share }` | Pas de redimensionnement au clavier : pixels pour les cibles absolues, une fraction de part pour les cibles pondérées. |
| `animations { enable duration-ms curve }` | Lissage du panoramique/zoom/déplacement de fenêtre. `enable #false` (ou `duration-ms 0`) = instantané. |
| `gestures { … }` | Nombre de doigts des gestes du pavé tactile pour le panoramique, le changement de plan et le zoom. Voir [Périphériques d'entrée](@/docs/input.fr.md#gestes-du-pave-tactile). |
| `layout { min-size }` | La plus petite largeur de colonne / hauteur de rangée (px) qu'un redimensionnement laissera. |
| `debug { trace #false }` | Quand activé, ajoute chaque action et sa cible résolue à `~/.local/state/atlaswm/trace.log`. |
| `appearance { … }` | Couleurs des bandes d'onglets, largeur/couleurs des bordures de fenêtre, le surlignage de la cible de redimensionnement, et la police/taille/couleurs/touches des badges de saut vers une fenêtre. Voir [Apparence et animations](@/docs/appearance.fr.md). |
| `binds { … }` | La table des raccourcis — `"<pattern>" "<action>"` par ligne. Voir [Raccourcis clavier](@/docs/keybindings.fr.md). |
| `submaps { … }` | Tables de raccourcis modales (resize / planes / pan / les vôtres). Voir [Raccourcis clavier](@/docs/keybindings.fr.md#sous-modes). |
| `rules { … }` | Règles de fenêtre : correspondance par app-id/titre (regex), redéfinition du plan cible / des étiquettes / du flottant / de la taille / de l'ouverture en onglet. Voir [Concepts](@/docs/concepts.fr.md#regles-de-fenetre). |
| `anchors { … }` | Signets de vue nommés, ensemencés sur le plan 1. Voir [Concepts](@/docs/concepts.fr.md#ancres). |
| `spawn-at-startup "cmd" "args"…` | Lancer un programme une fois au démarrage de la session (une barre, un fond d'écran, …). Répétable ; non relancé au rechargement à chaud. |
| `outputs { … }` | Placer les moniteurs par nom de connecteur, et définir pour chacun son plan de départ, sa rotation, son échelle, son mode d'affichage et sa fréquence de rafraîchissement variable. Voir [Plusieurs moniteurs](@/docs/multi-monitor.fr.md). |
| `idle { timeout command }` | Verrouillage automatique intégré : après `timeout` secondes d'inactivité, exécute `command` (votre verrouilleur). Désactivé par défaut. Voir [Verrouillage et session](@/docs/session.fr.md). |

## Une configuration minimale

Vous avez rarement besoin de plus que quelques lignes. Un point de départ courant :

```kdl
mod "super"
gaps 8

input {
    xkb-layout "fr"
}

animations {
    enable #true
    duration-ms 150
    curve "ease-out-cubic"
}

spawn-at-startup "waybar"
spawn-at-startup "swaybg" "-i" "/path/to/wallpaper.png"

binds {
    "Mod+d" "spawn:wofi --show drun"
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"
}
```

Cela conserve tous les raccourcis par défaut, en ajoute deux à vous, choisit Super
comme mod, active 8 px d'espacement et les animations, règle azerty, et lance
automatiquement une barre et un fond d'écran.

## La référence complète

Chaque clé, avec sa valeur par défaut compilée et un commentaire en ligne, figure
dans la référence de configuration — reproduite mot pour mot depuis
`DEFAULT_CONFIG` (un test unitaire l'empêche de diverger du code). C'est la liste
qui fait autorité :

- Dans le dépôt : [`docs/config-reference.md`](https://github.com/elfangor/atlaswm/blob/master/docs/config-reference.md)
- Ou imprimez-la localement : `atlasctl default-config`

La référence est l'endroit où copier la syntaxe exacte de `rules`, `anchors`,
`outputs`, `idle`, des verbes de ratio largeur/hauteur, des marques, des groupes
et du reste — tout est présenté sous forme d'exemples commentés que vous pouvez
décommenter et modifier.
