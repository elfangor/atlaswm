+++
title = "Raccourcis clavier"
description = "Les raccourcis par défaut, comment les réassigner, les sous-modes resize / planes, et comment mod \"auto\" choisit Alt ou Super."
weight = 50
+++

Chaque raccourci est une ligne du bloc `binds` : `"<motif de touche>" "<action>"`.
Tous les raccourcis ci-dessous sont réassignables ; rien ici n'est figé sauf que
**Escape quitte toujours un sous-mode** (impossible de le réassigner pour en faire
un piège).

## La touche mod

```kdl
mod "auto"
```

`Mod` est le modificateur que chaque raccourci référence. `auto` (la valeur par
défaut) se résout en **Alt en exécution imbriquée** (le compositor hôte possède
Super) et en **Super sur une vraie session** (le backend DRM) — vous n'avez donc
pas besoin d'une configuration différente selon que vous êtes imbriqué ou en
session. Redéfinissez-le explicitement avec `mod "alt"` ou `mod "super"` ; une
valeur explicite l'emporte toujours. Dans toute la documentation, `Mod` désigne ce
en quoi il se résout.

Les motifs de touche combinent des modificateurs avec `+` : `Mod`, `Shift`,
`Ctrl`, `Alt`, `Super`, puis la touche (`Return`, `space`, `Tab`, `period`, une
lettre, …). Les raccourcis suivent la **touche physique qui porte le
symbole** (à n'importe quel niveau de votre disposition) — `Mod+q` sur azerty
est la touche qui tape `q`, et `Mod+1` est la touche `&`/`1`, sans Shift. Une
seule lettre majuscule signifie Shift (`"Mod+L"` = `Mod+Shift+l`).

## Raccourcis par défaut

Trois couches : `Mod` navigue, `Mod+Shift` déplace l'objet, `Mod+Ctrl` déplace
la caméra. Les verbes structurels plus rares sont dans des sous-modes ; dans l'un d'eux,
`F1` affiche ses touches en bas de l'écran (une seconde fois pour les masquer).
`Mod+F1` affiche tous les raccourcis.

| Touches | Action |
|---|---|
| `Mod+Return` / `Mod+Shift+Return` | nouveau terminal dans une nouvelle colonne / empilé dessous |
| `Mod+h/j/k/l` | déplacer le focus |
| `Mod+1` … `Mod+0` | aller au plan 1 … 10 |
| `Mod+semicolon` / `Mod+comma` | plan suivant / précédent |
| `Mod+Tab` | fenêtres récentes : la lettre affichée y saute |
| `Mod+n` / `Mod+Shift+n` | onglet suivant / précédent |
| `Mod+o` | vue d'ensemble (tous les plans) |
| `Mod+m` / `Mod+Shift+m` | poser / rejoindre une marque (la touche suivante la nomme ; Shift+lettre = globale) |
| `Mod+F1` | aide-mémoire de tous les raccourcis |
| `Mod+Shift+h/j/k/l` | déplacer la fenêtre (crée une nouvelle rangée au bord haut/bas) |
| `Mod+Shift+1` … `Mod+Shift+0` | envoyer la fenêtre au plan 1 … 10 |
| `Mod+Ctrl+h/j/k/l` | faire défiler la vue |
| `Mod+Ctrl+plus` / `minus` / `0` | zoomer / dézoomer / réinitialiser |
| `Mod+Ctrl+f` | ajuster tout le plan à l'écran (bascule) |
| `Mod+z` / `Mod+Shift+z` | dézoomer / zoomer le long de l'échelle |
| `Mod+scroll` | la même échelle à la molette (bas = dézoom, haut = zoom) |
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

Déposez les lignes que vous voulez dans votre bloc `binds`. Même motif qu'un
raccourci par défaut = remplacement ; nouveau motif = ajout. Vous ne ré-énumérez
pas le reste.

```kdl
binds {
    // remplacer un raccourci par défaut : faire que Mod+Return lance votre lanceur
    "Mod+Return" "spawn:wofi --show drun"
    // en ajouter de nouveaux (sans valeur par défaut — l'action existe, pas le raccourci)
    "Mod+Print" "spawn:grim -g \"$(slurp)\" ~/shot.png"
    "Mod+slash" "window-jump"
    "Mod+1" "plane-switch:1"
    "Mod+2" "plane-switch:2"
}
```

La chaîne d'action est le même vocabulaire qu'accepte `atlasctl action` — tout ce
qui est assignable à un raccourci est aussi invocable depuis un script. Les actions
qui prennent un argument utilisent un deux-points : `spawn:<cmd>`,
`window-tag-toggle:<name>`, `plane-switch:<n>`, `column-width-set:<ratio>`, `mark-jump:<name>`.
Voir [Configuration](@/docs/configuration.md) et la référence de configuration pour
la liste complète.

## Sous-modes

Un sous-mode est une table de raccourcis modale (sous-modes Hyprland / modes i3).
Un raccourci avec l'action `"submap-enter:<name>"` entre dans le mode ; tant qu'il est
actif **sa table remplace les raccourcis normaux** (typiquement des touches simples
— pas d'accords), les touches non assignées sont absorbées au lieu d'atteindre
l'application ciblée, et **Escape quitte toujours**. Le raccourci qui a *fait
entrer* dans un sous-mode le quitte aussi (bascule), en plus d'Escape.

Essayez le sous-mode `pan` par défaut : `Mod+w`, puis déplacez-vous avec les
touches simples `h/j/k/l`, `Escape` pour quitter.

> Aucun indicateur à l'écran n'est fourni par le compositor, mais le module waybar
> `atlas-submap` (voir [Intégration](@/docs/integration.md)) affiche le sous-mode
> actif pour que vous ne restiez jamais coincé dans l'un d'eux sans le savoir.

### Le sous-mode resize (`Mod+r`)

Les verbes de redimensionnement ciblent **du plus interne vers l'extérieur** : ils
redimensionnent l'élément le plus proche autour de la fenêtre ciblée qui peut
fléchir sur cet axe, en s'élargissant vers l'extérieur quand il n'y en a aucun.

| Touche (dans le sous-mode) | Action |
|---|---|
| `h` / `l` | rétrécir / agrandir horizontalement (la part de division la plus proche, sinon la largeur de colonne) |
| `j` / `k` | rétrécir / agrandir verticalement (la part de division la plus proche, sinon la part de cellule, sinon la hauteur de rangée) |
| `Shift+j` / `Shift+k` | rétrécir / agrandir toute la rangée |
| `s` | faire défiler les préréglages de largeur de colonne |
| `Escape` / `Return` | quitter le sous-mode |

Tant que le sous-mode resize est actif, la région qu'un redimensionnement
affectera est **surlignée à l'écran** (la couleur `resize-highlight`), pour que la
cible « du plus interne vers l'extérieur » ne soit jamais une surprise. Les pas
proviennent de `resize { step-px step-share }`.

### Le sous-mode planes (`Mod+p`)

| Touche (dans le sous-mode) | Action |
|---|---|
| `l` / `h` | passer au plan suivant / précédent |
| `n` | créer un plan vierge et y passer |
| `q` | fermer le plan actif (seulement s'il est vide) |
| `Shift+l` / `Shift+h` | déplacer la fenêtre ciblée vers le plan suivant / précédent (et la suivre) |
| `Escape` / `Return` | quitter le sous-mode |

### Vos propres sous-modes

Déclarez un sous-mode et un raccourci d'entrée pour lui. Ajoutez `oneshot=#true`
pour qu'il quitte après sa première action (pratique pour un mode « faire une chose
puis dégager ») ; par défaut, un sous-mode est persistant.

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
les valeurs par défaut fonctionnent sur toute disposition : `Mod+1` est la
touche `&`/`1` en azerty, sans Shift, et les raccourcis de ponctuation suivent
la touche qui tape le caractère. Rien à réassigner.
