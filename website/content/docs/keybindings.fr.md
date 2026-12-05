+++
title = "Raccourcis clavier"
description = "Les raccourcis par défaut, comment les réassigner, les sous-modes resize / planes, et comment mod \"auto\" choisit Alt ou Super."
weight = 100

[extra]
family = "reference"
+++

Chaque raccourci est une ligne du bloc `binds` : `"<motif de touche>" "<action>"`.
Tous les raccourcis ci-dessous sont réassignables. Une seule règle est figée :
**Escape quitte toujours un sous-mode**, et ne peut pas être réassigné pour vous
y enfermer.

## La touche mod

```kdl
mod "auto"
```

`Mod` est le modificateur qu'utilisent tous les raccourcis. `auto` (la valeur
par défaut) vaut **Alt en exécution imbriquée**, puisque le compositeur hôte se
réserve Super, et **Super sur une vraie session** (le backend DRM). La même
configuration sert donc en imbriqué comme en session. Pour imposer une valeur,
écrivez `mod "alt"` ou `mod "super"` ; une valeur explicite l'emporte toujours.
Dans toute la documentation, `Mod` désigne la touche ainsi choisie.

Les motifs de touche combinent des modificateurs avec `+` : `Mod`, `Shift`,
`Ctrl`, `Alt`, `Super`, puis la touche (`Return`, `space`, `Tab`, `period`, une
lettre, …). Les raccourcis suivent la **touche physique qui porte le
symbole**, à n'importe quel niveau de votre disposition : en azerty, `Mod+q`
est la touche qui tape `q`, et `Mod+1` est la touche `&`/`1`, sans Shift. Une
lettre majuscule seule implique Shift (`"Mod+L"` = `Mod+Shift+l`).

## Raccourcis par défaut

Les raccourcis forment trois couches : `Mod` navigue, `Mod+Shift` déplace
l'objet, `Mod+Ctrl` déplace la caméra. Les verbes structurels moins fréquents
sont rangés dans des sous-modes. Dans un sous-mode, `F1` affiche ses touches en
bas de l'écran, et un second appui les masque. `Mod+F1` affiche tous les
raccourcis, et `atlasctl query binds` les donne en JSON.

{{ shot(name="cheatsheet", alt="L'aide-mémoire : chaque raccourci et son action, en colonnes par-dessus le bureau.", caption="`Mod+F1` liste tous les raccourcis. Échap ferme la liste.") }}

| Touches | Action |
|---|---|
| `Mod+Return` / `Mod+Shift+Return` | nouveau terminal dans une nouvelle colonne / empilé dessous |
| `Mod+h/j/k/l` | déplacer le focus |
| `Mod+1` … `Mod+0` | aller au plan 1 … 10 |
| `Mod+semicolon` / `Mod+comma` | plan suivant / précédent |
| `Mod+Tab` | fenêtres récentes : la lettre affichée y saute |
| `Mod+n` / `Mod+Shift+n` | onglet suivant / précédent |
| `Mod+o` | aperçu (tous les plans) |
| `Mod+m` / `Mod+Shift+m` | poser / rejoindre une marque (la touche suivante la nomme ; Shift+lettre = globale) |
| `Mod+F1` | aide-mémoire de tous les raccourcis |
| `Mod+Shift+h/j/k/l` | déplacer la fenêtre (crée une nouvelle rangée au bord haut/bas) |
| `Mod+Shift+1` … `Mod+Shift+0` | envoyer la fenêtre au plan 1 … 10 |
| `Mod+Ctrl+h/j/k/l` | faire défiler la vue |
| `Mod+Ctrl+plus` / `minus` / `0` | zoomer / dézoomer / réinitialiser |
| `Mod+Ctrl+f` | ajuster tout le plan à l'écran (bascule) |
| `Mod+z` / `Mod+Shift+z` | dézoomer / zoomer le long de l'échelle |
| `Mod+scroll` | la même échelle à la molette (bas = dézoom, haut = zoom) ; l'application sous le pointeur ne reçoit pas le défilement |
| `Mod+s` / `Mod+Shift+s` | parcourir les largeurs de colonne prédéfinies |
| `Mod+t` | mettre / retirer la colonne en onglets |
| `Mod+space` | rendre flottante / réintégrer la fenêtre |
| `Mod+f` | plein écran |
| `Mod+q` | fermer la fenêtre |
| `Mod+Shift+e` | quitter |
| `Mod+w` / `Mod+r` / `Mod+p` | sous-mode défilement / redimensionnement / plans |
| `Mod+e` | sous-mode structure : éjecter (`h/j/k/l`), scinder (`s`/`v`), empiler dessous (`b`), onglets, flottant, maximiser |
| `Mod+g` | sous-mode groupes : nouveau groupe (`n`), suivant / précédent (`l`/`h`), envoyer le groupe vers un plan (`Shift+l/h`) |
| `Mod+LeftClick` glisser | déplacer une fenêtre flottante (bouton gauche seulement) |
| `Mod+RightClick` glisser | redimensionner : jointures en mosaïque, ou coin d'une flottante |

## Réassignation

Ajoutez les lignes voulues dans votre bloc `binds`. Un motif identique à celui
d'un raccourci par défaut le remplace ; un nouveau motif s'ajoute. Les autres
raccourcis restent en place sans que vous ayez à les recopier.

```kdl
binds {
    // remplacer un raccourci par défaut : faire que Mod+Return lance votre lanceur
    "Mod+Return" "spawn:wofi --show drun"
    // ajouter des raccourcis pour des actions qui n'en ont pas par défaut
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"
    "Mod+slash" "window-jump"
}
```

Les chaînes d'action sont celles qu'accepte `atlasctl action` : tout ce qui
s'assigne à un raccourci peut aussi s'invoquer depuis un script. Les actions qui
prennent un argument l'introduisent par un deux-points : `spawn:<cmd>`,
`window-tag-toggle:<name>`, `plane-switch:<n>`, `column-width-set:<ratio>`,
`mark-jump:<name>`. La liste complète se trouve dans
[Configuration](@/docs/configuration.fr.md) et dans la référence de
configuration.

Les verbes de zoom : `view-zoom:out` / `view-zoom:in` parcourent l'échelle,
`view-zoom:reset` revient à 100 % (`Mod+Ctrl+0`), `view-zoom:fit` passe
directement au fit-plane (sans raccourci par défaut), et `view-fit-toggle`
(`Mod+Ctrl+f`) bascule entre le fit-plane et 100 %.

## Sous-modes

Un sous-mode est une table de raccourcis modale, l'équivalent des sous-modes de
Hyprland ou des modes d'i3. Un raccourci dont l'action est
`"submap-enter:<name>"` y fait entrer. Tant que le sous-mode est actif, **sa
table remplace les raccourcis normaux** (en général des touches simples, sans
accords), les touches non assignées sont absorbées au lieu d'atteindre
l'application ciblée, et **Escape quitte toujours**. Le raccourci qui a *fait
entrer* dans le sous-mode permet aussi d'en sortir, comme une bascule.

Pour essayer, utilisez le sous-mode `pan` fourni par défaut : `Mod+w`, puis
`h/j/k/l` seuls pour vous déplacer, et `Escape` pour quitter.

> Dans un sous-mode, `F1` affiche ses touches à l'écran. Pour un indicateur
> toujours visible, le module waybar `atlas-submap` (voir
> [Intégration](@/docs/integration.fr.md)) affiche le sous-mode actif dans
> votre barre.

### Le sous-mode resize (`Mod+r`)

Les verbes de redimensionnement ciblent **du plus interne vers l'extérieur** :
ils redimensionnent l'élément le plus proche de la fenêtre ciblée qui peut
changer de taille sur cet axe, et remontent vers l'extérieur quand il n'y en a
aucun.

{{ shot(name="submap-help", alt="Dans le sous-mode resize, F1 affiche ses touches en bas de l'écran.", caption="Dans un sous-mode, `F1` liste ses touches. Ici, le sous-mode resize.") }}

| Touche (dans le sous-mode) | Action |
|---|---|
| `h` / `l` | rétrécir / agrandir horizontalement (la part de division la plus proche, sinon la largeur de colonne ; les colonnes suivantes se décalent) |
| `j` / `k` | rétrécir / agrandir verticalement (la part de division la plus proche, sinon la part de cellule, sinon la hauteur de rangée) |
| `Shift+j` / `Shift+k` | rétrécir / agrandir toute la rangée (les rangées du dessous se décalent) |
| `s` | faire défiler les préréglages de largeur de colonne |
| `Escape` / `Return` | quitter le sous-mode |

Tant que le sous-mode resize est actif, la région que le redimensionnement va
modifier est **surlignée à l'écran** (couleur `resize-highlight`) : vous voyez à
l'avance quelle cible la règle « du plus interne vers l'extérieur » a choisie.
Les fenêtres flottantes se redimensionnent avec les mêmes touches, par pas en
pixels. Les pas sont définis par `resize { step-px step-share }`.

Les tailles des cellules et des divisions sont des **poids** relatifs, si bien
qu'elles survivent aux changements de structure. Une fenêtre ouverte dans une
colonne redimensionnée reçoit une part égale, et les autres gardent leurs
proportions. Fermer un enfant d'une division laisse les autres à leur taille à
l'écran.

À la souris, `Mod+RightClick` glissé sur une fenêtre en mosaïque saisit les deux
jointures les plus proches du point de clic, une par axe (le quart de la
fenêtre où vous cliquez les choisit) : un glissement en diagonale
redimensionne donc les deux à la fois. Là où il n'y a pas de jointure, au bord
gauche extérieur de la colonne 0 ou au bord haut de la rangée 0, le glissement
redimensionne la colonne ou la rangée elle-même. Sur une fenêtre flottante, il
redimensionne depuis le coin le plus proche du pointeur, et les poignées de
redimensionnement de l'application elle-même (bords et coins CSD) fonctionnent
aussi.

### Le sous-mode planes (`Mod+p`)

| Touche (dans le sous-mode) | Action |
|---|---|
| `l` / `h` | passer au plan suivant / précédent |
| `n` | créer un plan vierge et y passer |
| `q` | fermer le plan actif (seulement s'il est vide) |
| `Shift+l` / `Shift+h` | déplacer la fenêtre ciblée vers le plan suivant / précédent (et la suivre) |
| `Escape` / `Return` | quitter le sous-mode |

### Vos propres sous-modes

Déclarez le sous-mode, puis un raccourci pour y entrer. Avec `oneshot=#true`, le
sous-mode se ferme après sa première action, ce qui convient à un mode « une
action, puis sortie » ; par défaut, un sous-mode reste actif.

```kdl
binds {
    "Mod+g" "submap-enter:groups"
}

submaps {
    groups oneshot=#true {
        "n" "terminal-spawn:group"
        "l" "group-next"
        "h" "group-prev"
        "Escape" "submap-exit"
    }
}
```

## Une note sur azerty

Les raccourcis correspondent à la touche physique qui porte un symbole, donc
les valeurs par défaut fonctionnent avec toutes les dispositions : `Mod+1` est
la touche `&`/`1` en azerty, sans Shift, et les raccourcis de ponctuation
suivent la touche qui tape le caractère. Vous n'avez rien à réassigner, dès
qu'atlaswm utilise votre disposition : `input { xkb-layout "fr" }` dans la
config ou, en imbriqué sans config, un lancement avec `XKB_DEFAULT_LAYOUT=fr`.
Sans l'un ou l'autre, atlaswm lit les touches en qwerty américain.
