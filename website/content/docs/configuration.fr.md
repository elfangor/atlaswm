+++
title = "Configuration"
description = "Un seul fichier KDL, rechargé à chaud, règle la touche mod, l'entrée, les raccourcis, les sous-modes, l'apparence, les animations, les règles, etc."
weight = 110

[extra]
family = "reference"
+++

atlaswm lit un seul fichier : `$XDG_CONFIG_HOME/atlaswm/config.kdl`
(c'est-à-dire `~/.config/atlaswm/config.kdl`). Le format est
[KDL](https://kdl.dev). Le fichier est **rechargé à chaud** dans la seconde qui
suit l'enregistrement, et une erreur ne fait jamais tomber la session : la
dernière configuration valide continue de s'exécuter, et l'erreur s'affiche
pendant dix secondes dans un bandeau rouge en haut de l'écran. Votre fichier ne
contient que les lignes que vous voulez changer ; tout le reste prend les
valeurs par défaut compilées dans le binaire.

{{ shot(name="config-error", alt="Un bandeau rouge en haut de l'écran signale une erreur de configuration.", caption="Une faute de frappe dans la config. Le bandeau indique le problème, et la config précédente reste active.") }}

Pour partir d'une base documentée :

```sh
atlasctl default-config > ~/.config/atlaswm/config.kdl
```

`atlasctl default-config` demande le texte à la session en cours. Avant votre
première session, copiez-le plutôt depuis la [référence de
configuration](https://github.com/elfangor/atlaswm/blob/master/docs/config-reference.md).

## Comment la fusion s'opère

Un fichier absent ou vide donne toutes les valeurs par défaut.

- **Les sections remplacent.** Avec `appearance { border-width 0 }`, seule
  cette clé change ; le reste d'`appearance` garde ses valeurs par défaut.
- **Les raccourcis fusionnent.** Un raccourci qui reprend le motif de touche
  d'un raccourci par défaut le remplace ; un nouveau motif s'ajoute. Inutile de
  recopier tous les raccourcis par défaut.
- **Une configuration invalide n'a aucun effet.** En cas de coquille, de verbe
  inconnu, d'expression régulière cassée ou de disposition de clavier
  inexistante, le rechargement échoue, l'erreur s'affiche à l'écran et dans le
  journal, et la configuration chargée auparavant continue de s'exécuter.
  Corrigez le fichier et enregistrez pour l'appliquer. Pour vérifier un fichier
  sans l'appliquer, lancez `atlaswm --check-config [path]`.

Deux remarques sur les touches :

- Les raccourcis correspondent à la **touche physique** qui porte le symbole :
  `Mod+1` est la touche qui porte le 1, même en azerty, et `Mod+q` est la touche
  qui tape `q` dans votre disposition. Verr. Maj et Verr. Num n'affectent jamais
  les raccourcis.
- `input { xkb-layout "fr" }` active l'azerty sans passer par les variables
  d'environnement `XKB_DEFAULT_*`.

## Les blocs principaux

Le tableau suivant indique ce que règle chaque bloc. Tous sont facultatifs ; un
bloc omis garde ses valeurs par défaut.

| Bloc | Ce qu'il contrôle |
|---|---|
| `mod "auto"` | Le modificateur qu'utilisent tous les raccourcis. `auto` = Alt en imbriqué, Super sur une vraie session. À redéfinir avec `alt` ou `super`. |
| `input { … }` | Disposition / variante / options XKB, `repeat-delay` / `repeat-rate` des touches, et réglages `mouse { }` / `touchpad { }`. Voir [Périphériques d'entrée](@/docs/input.fr.md). |
| `pan-step 200` | Pixels parcourus par action de panoramique. |
| `gaps 0` | Espacement (px) entre les fenêtres tuilées. `0` = sans espace. |
| `zoom-steps 1.0 0.5` | L'échelle de zoom : facteurs décroissants dans `(0, 1]`, au moins un. Le « fit-plane » (ajustement au plan) est toujours ajouté comme dernier échelon, et un cran qui dézoomerait plus loin est sauté. |
| `resize { step-px step-share }` | Pas de redimensionnement au clavier. `step-px` : pixels pour les cibles absolues (largeur de colonne, hauteur de rangée, fenêtres flottantes), strictement positif. `step-share` : fraction de part pour les cibles pondérées (divisions, cellules), strictement entre 0 et 0,5. |
| `animations { enable duration-ms curve }` | Lissage du panoramique, du zoom et du déplacement des fenêtres. `enable #false` (ou `duration-ms 0`) = instantané. |
| `gestures { … }` | Nombre de doigts des gestes du pavé tactile et de l'écran tactile pour le panoramique, le changement de plan et le zoom. Voir [Périphériques d'entrée](@/docs/input.fr.md#gestes-du-pave-tactile). |
| `layout { min-size }` | La plus petite largeur de colonne ou hauteur de rangée (px) qu'un redimensionnement peut laisser. |
| `debug { trace #false }` | Une fois activé, ajoute chaque action et sa cible résolue à `~/.local/state/atlaswm/trace.log`. |
| `appearance { … }` | Couleurs des bandes d'onglets, largeur et couleurs des bordures de fenêtre, surlignage de la cible de redimensionnement, et police, taille, couleurs et touches des badges de saut vers une fenêtre. Voir [Apparence et animations](@/docs/appearance.fr.md). |
| `binds { … }` | La table des raccourcis, une ligne `"<pattern>" "<action>"` par raccourci. Voir [Raccourcis clavier](@/docs/keybindings.fr.md). |
| `submaps { … }` | Tables de raccourcis modales (resize / planes / pan / les vôtres). Voir [Raccourcis clavier](@/docs/keybindings.fr.md#sous-modes). |
| `rules { … }` | Règles de fenêtre : correspondance par app-id/titre (regex), choix du plan cible, des étiquettes, du flottant, de la taille, de l'ouverture en onglet. Voir [Concepts](@/docs/concepts.fr.md#regles-de-fenetre). |
| `anchors { … }` | Signets de vue nommés, définis sur le plan 1. Voir [Concepts](@/docs/concepts.fr.md#ancres). |
| `spawn-at-startup "cmd" "args"…` | Lance un programme une fois au démarrage de la session (une barre, un fond d'écran, …). Répétable ; pas relancé au rechargement à chaud. |
| `outputs { … }` | Place les moniteurs par nom de connecteur et définit pour chacun son plan de départ, sa rotation, son échelle, son mode d'affichage et sa fréquence de rafraîchissement variable. Voir [Plusieurs moniteurs](@/docs/multi-monitor.fr.md). |
| `idle { timeout command }` | Verrouillage automatique intégré : après `timeout` secondes d'inactivité, exécute `command` (votre verrouilleur). Désactivé par défaut. Voir [Verrouillage et session](@/docs/session.fr.md). |

## Une configuration minimale

Quelques lignes suffisent en général. Un point de départ courant :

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

Cette configuration garde tous les raccourcis par défaut et en ajoute deux,
choisit Super comme mod, active un espacement de 8 px et les animations, passe
le clavier en azerty, et lance une barre et un fond d'écran au démarrage.

## La référence complète

La référence de configuration liste chaque clé avec sa valeur par défaut
compilée et un commentaire. Elle reproduit mot pour mot `DEFAULT_CONFIG`, et un
test unitaire l'empêche de s'écarter du code. C'est elle qui fait foi :

- Dans le dépôt : [`docs/config-reference.md`](https://github.com/elfangor/atlaswm/blob/master/docs/config-reference.md)
- Ou affichez-la depuis une session en cours : `atlasctl default-config`

Copiez-y la syntaxe exacte de `rules`, `anchors`, `outputs`, `idle`, des verbes
de ratio largeur/hauteur, des marques, des groupes et du reste : tout y figure
sous forme d'exemples commentés, à décommenter et à modifier.
