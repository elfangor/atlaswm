+++
title = "Intégration"
description = "Barres et panneaux via wlr-layer-shell, les modules waybar atlas-submap / atlas-plane, et le scriptage d'atlaswm par IPC avec atlasctl."
weight = 170

[extra]
family = "reference"
+++

atlaswm fonctionne avec les outils Wayland standard. Les barres, panneaux et
lanceurs s'ancrent via wlr-layer-shell. Tout l'état du compositeur peut être
interrogé et suivi en flux sur un socket IPC JSON : une barre ou un script sait
donc à tout moment ce que fait le compositeur.

## Barres et panneaux (wlr-layer-shell)

atlaswm implémente **wlr-layer-shell** (`zwlr_layer_shell_v1`). Les barres,
panneaux et lanceurs (waybar, eww, fuzzel, wofi…) peuvent donc s'ancrer à un
bord de l'écran, réserver de l'espace (les zones exclusives réduisent la zone
de tuilage pour que les fenêtres ne passent pas sous la barre), se dessiner dans
le bon ordre de profondeur (z-order) et recevoir les entrées du pointeur et du
clavier. Les surfaces de couche appartiennent à la *sortie* et non au plan : une
barre ne suit donc jamais le panoramique ni le zoom du canevas.

Lancez votre barre et votre fond d'écran au démarrage de la session avec
`spawn-at-startup` :

```kdl
spawn-at-startup "waybar"
spawn-at-startup "swaybg" "-i" "/path/to/wallpaper.png"
```

> **Fond d'écran :** utilisez `swaybg` (ou tout outil de fond d'écran
> layer-shell). `hyprpaper` a besoin de l'IPC de Hyprland et ne fonctionne pas
> ici.

## waybar

Les modules intégrés de waybar (horloge, réseau, pulseaudio, zone de
notification, batterie, …) fonctionnent tels quels. Les modules **spécifiques à
Hyprland** (`hyprland/workspaces`, `hyprland/submap`, `hyprland/window`) ne
fonctionnent pas, car ils dépendent de l'IPC de Hyprland. Le dépôt fournit dans
[`contrib/waybar/`](https://github.com/elfangor/atlaswm/tree/master/contrib/waybar)
des remplacements qui utilisent l'IPC d'atlaswm.

### Indicateur de sous-mode actif (`atlas-submap`)

Ce module affiche le sous-mode modal actif (resize / planes / pan / …), pour que
vous ne restiez jamais bloqué dans l'un d'eux sans le savoir. Il remplace
`hyprland/submap`, qui ne fonctionne pas ici. Il reste vide quand aucun
sous-mode n'est actif. Il est **piloté par événements** via
`atlasctl subscribe` : pas d'interrogation périodique, et il se reconnecte si
atlaswm redémarre.

Prérequis : `atlasctl` dans le `PATH`, et `jq`. Copiez le script à un
emplacement exécutable et ajoutez un module personnalisé continu, **sans
`interval`**, puisque le script écrit en flux :

```jsonc
"custom/atlas-submap": {
    "exec": "/home/you/.config/waybar/atlas-submap",
    "return-type": "json"
}
```

Placez `"custom/atlas-submap"` dans une liste `modules-*` (p. ex.
`modules-left`, là où se trouvait `hyprland/submap`). Un style facultatif, dans
`style.css` :

```css
#custom-atlas-submap.active { color: @peach; font-weight: bold; }
```

### Indicateur de plan (`atlas-plane`)

Ce module affiche tout le pool de plans (p. ex. `0 1 2 3`) et met en évidence le
plan que le moniteur affiche, à la manière d'un indicateur d'espaces de
travail. Il est lui aussi piloté par événements. Sans argument, il suit le plan
du moniteur actif, ce qui convient à une seule barre partagée. Pour un
indicateur par moniteur, passez un nom de connecteur (`atlas-plane DP-1`) et
lancez une barre par sortie.

Les nombres sont des identifiants de plan. Ils partent de 0 et ne changent pas
quand un autre plan se ferme : ils peuvent donc différer de la position, comptée
à partir de 1, qu'utilisent `plane-switch:<n>` et `Mod+1`…`Mod+0`.

```jsonc
"custom/atlas-plane": {
    "exec": "/home/you/.config/waybar/atlas-plane",
    "return-type": "json"
}
```

Les notes de configuration complètes des deux scripts se trouvent dans
[`contrib/waybar/README.md`](https://github.com/elfangor/atlaswm/blob/master/contrib/waybar/README.md).

## IPC : `atlasctl`

Le compositeur écoute sur un socket Unix,
`$XDG_RUNTIME_DIR/atlaswm/<wayland-socket>.sock` (JSON délimité par des sauts de
ligne, un objet par ligne), et transmet son chemin complet dans **`ATLASWM_SOCKET`** à
tous les programmes qu'il lance. `atlasctl` utilise cette variable si elle est
définie, et sinon le seul socket présent dans `$XDG_RUNTIME_DIR/atlaswm/`. Il
fonctionne donc depuis n'importe quel terminal de la session, et depuis
l'extérieur tant qu'un seul atlaswm tourne. S'il y en a deux (un atlaswm
imbriqué à côté de votre session, ou le socket laissé par un atlaswm qui a
planté), il s'arrête avec `multiple atlaswm sockets in …` : mettez alors le bon
chemin dans `ATLASWM_SOCKET`. Il a trois verbes :

```sh
atlasctl action submap-enter:resize   # déclenche n'importe quelle chaîne d'action assignable
atlasctl query windows | jq     # interrogation ponctuelle
atlasctl subscribe              # diffuse les événements, un objet JSON par ligne
```

### `action`

`action` accepte le même vocabulaire que les raccourcis de la configuration :
**toute action assignable à une touche peut être invoquée**, par exemple
`atlasctl action window-tag-toggle:work`, `atlasctl action plane-switch:3` ou
`atlasctl action overview-toggle`. C'est ainsi que vous scriptez le compositeur
ou que vous le reliez à des outils externes.

### `query`

`query` renvoie l'état à un instant donné. Interrogations disponibles :

```text
windows  focused  viewport  submap  mod  planes  tags
gather   summon   overview  anchors marks binds  version
```

`atlasctl query windows | jq` liste chaque fenêtre avec son `id`, son `app_id`,
son `title`, son `plane`, ses `tags` et ses indicateurs de flottant et de plein
écran, de quoi regrouper, compter ou cibler des fenêtres depuis un script.
D'autres formes de résultat :

- `planes` : le pool dans l'ordre, chaque plan avec son `id`, son `name` (ou
  null), `active`, `windows` (un nombre) et `focused` (un identifiant de fenêtre
  ou null).
- `tags` : des lignes `{name, windows}` triées par nom. Une étiquette n'existe
  que tant qu'une fenêtre la porte.
- `viewport` : `x`, `y`, `w`, `h` et le facteur de `zoom` courant.
- `overview` renvoie `true` ou `false` ; `gather` et `summon` renvoient
  l'étiquette active, ou `null`.
- `binds` : la table des raccourcis résolue (`mod`, `binds`, `submaps`) en JSON.

### `subscribe`

`subscribe` diffuse les événements en direct. Sa **première ligne est toujours
un instantané** de l'état courant
(`{"event":"snapshot","submap":null,"mod":"super","focused":3,"active_plane":0,…}`) :
une barre affiche donc un état correct dès son démarrage, sans devoir d'abord
interroger puis s'abonner. L'instantané porte aussi `gather`, `summon` et
`overview` (les mêmes valeurs que les interrogations), `planes` (les
identifiants du pool) et `outputs` (le plan de chaque écran). Les événements
suivent ensuite, au fur et à mesure :

| événement | charge utile | valeurs de `change` |
|---|---|---|
| `submap` | `{"state":"enter","name":"resize"}` / `{"state":"exit"}` | |
| `focus` | `{"id":3}` / `{"id":null}` | |
| `window` | `{"id":3,"change":…}` | `mapped`, `closed`, `float-on`/`-off`, `fullscreen-on`/`-off`, `urgent-on`/`-off` |
| `plane` | `{"change":…,"id":N}` | `switch`, `created`, `closed` |
| `output-plane` | `{"output":"DP-1","plane":N}` | |
| `tag` | `{"id":N,"tag":"work","change":…}` | `added`, `removed` |
| `gather` | `{"tag":"work","change":…}` | `enter`, `dismiss` |
| `summon` | `{"tag":"comms","change":…}` | `enter`, `dismiss` |
| `overview` | `{"change":…}` | `enter`, `exit` |
| `anchor` | `{"change":…,"plane":N,"name":"hub","x":0,"y":0}` | `set`, `cleared` |
| `mark` | `{"change":…,"scope":"local","name":"a"}` | `set`, `cleared` |
| `config` | `{"change":"reloaded"}` / `{"change":"error","message":"…"}` | `reloaded`, `error` |

`window-tag-clear` émet un événement `removed` par étiquette retirée. Fermer une
fenêtre n'émet aucun événement `tag` : son événement `window` `closed` suffit.

Un client ne peut pas perturber la session : un abonné qui cesse de lire est
déconnecté, une ligne mal formée reçoit une réponse `{"error":…}` et la
connexion reste ouverte, et le compositeur ne se bloque jamais sur l'IPC. Codes
de sortie : `0` succès, `1` erreur renvoyée par le compositeur, `2` erreur
d'usage ou de connexion, ou pas de réponse en 5 s (`subscribe` attend aussi
longtemps qu'il faut).

Une action que la session refuse reçoit une erreur, pas un succès : quand la
session est verrouillée, quand aucun écran n'est branché, ou quand la vue
d'ensemble ne l'exécute pas (elle n'exécute que la navigation). Un script peut
vérifier le code de sortie.

`atlasctl default-config` affiche la configuration par défaut annotée ;
redirigez sa sortie vers `~/.config/atlaswm/config.kdl` pour partir d'une base
documentée. La commande interroge la session en cours ; avant votre première
session, copiez plutôt le texte depuis la [référence de
configuration](https://github.com/elfangor/atlaswm/blob/master/docs/config-reference.md).

## Diagnostic : la trace d'actions

Quand un comportement vous semble anormal, activez la trace et reproduisez le
problème :

```kdl
debug { trace #true }
```

Chaque raccourci (avec son contexte de sous-mode), résultat de
redimensionnement, saisie (grab), entrée ou sortie de sous-mode, mappage ou
fermeture de fenêtre et rechargement de configuration est ajouté à
`~/.local/state/atlaswm/trace.log`, recréé à chaque session. C'est le moyen le
plus rapide de voir *quelle action une touche a réellement déclenchée et ce
qu'elle a ciblé*. Joignez ce fichier quand vous signalez un bug.
