+++
title = "Concepts"
description = "Plans, étiquettes, ardoises gather/summon, aperçu, ancres, marques, règles de fenêtre et groupes : les primitives à combiner pour construire un flux de travail."
weight = 60
+++

Le [modèle mental](@/docs/mental-model.fr.md) décrit un seul plan : rangées,
colonnes, cellules, divisions, onglets, fenêtres flottantes. Cette page décrit
ce qui se construit *par-dessus*. Ces primitives font d'atlaswm une boîte à
outils plutôt qu'un simple tuileur. Aucune ne vous enferme dans un mode, et
elles se combinent entre elles.

## Plans

Un **plan** est un canevas indépendant et complet, avec ses propres fenêtres, sa
propre position de panoramique et son propre zoom. Un seul plan infini suffit
rarement, et atlaswm en gère donc un **pool**. Il n'en affiche qu'un à la fois :
le plan **actif** remplit la vue, les autres restent inactifs en arrière-plan.
Le changement de plan est instantané et ne perd rien : chaque plan garde l'état
où vous l'avez laissé, avec les mêmes fenêtres, le même panoramique et le même
zoom. C'est l'équivalent des espaces de travail d'i3/sway ou des espaces nommés
de niri, à ceci près que chaque plan est un atlas 2D complet et non un seul
écran.

Au quotidien, `Mod+1`…`Mod+0` vont au plan 1…10, `Mod+Shift+1`…`0` y envoient
la fenêtre ciblée, et `Mod+semicolon` / `Mod+comma` passent au plan suivant /
précédent. Le **sous-mode `planes`** (`Mod+p`) regroupe le reste : `l`/`h`
changent de plan, `n` en crée un, `q` ferme un plan vide, et
`Shift+l`/`Shift+h` déplacent la fenêtre ciblée vers le plan suivant/précédent
puis la suivent.

Deux autres actions sont disponibles, pour un raccourci ou pour
`atlasctl action` :

- `plane-switch:<n>` : va au n-ième plan (**indexé à partir de 1**) et crée au
  passage les plans qui manquent, comme les espaces de travail dynamiques de
  niri ou de sway. Depuis un seul plan, `plane-switch:3` crée sans bruit les
  plans 2 et 3 et vous amène au plan 3.
- `plane-close` : supprime le plan actif, **seulement s'il est vide**. Sur un
  plan non vide, l'action est sans effet : un plan qui contient des fenêtres
  n'est jamais supprimé en silence.

Les identifiants de fenêtre sont uniques sur l'ensemble des plans. Une fenêtre
déplacée vers un autre plan garde son identifiant : c'est le même client, avec
le même contenu, et seul son plan change. Côté IPC, `atlasctl query planes`
liste le pool, et chaque fenêtre porte un champ `plane` qui indique son plan.

## Étiquettes

Une **étiquette** est un libellé libre que vous posez sur une fenêtre pour
nommer un ensemble de travail : `work`, `chat`, `mail`… Les étiquettes sont
**indépendantes des plans** et de la géométrie de la disposition. Étiqueter une
fenêtre ne la déplace jamais, et des fenêtres réparties sur plusieurs plans
peuvent porter le même nom. Une fenêtre peut porter autant d'étiquettes que vous
voulez. Elles sont liées à son identifiant : la déplacer, la rendre flottante ou
la passer en plein écran ne les modifie pas. Elles disparaissent quand la
fenêtre se ferme.

Quatre verbes agissent sur la fenêtre **ciblée** :

- `window-tag-toggle:<name>` : ajoute l'étiquette si elle est absente, la retire
  si elle est présente.
- `window-tag-add:<name>` / `window-tag-remove:<name>` : ajoute / retire
  explicitement.
- `window-tag-clear` : retire toutes les étiquettes d'un coup.

**Aucun raccourci d'étiquette n'est défini par défaut**, puisque la
configuration ne peut pas deviner vos noms d'étiquettes. Définissez les vôtres
(`"Mod+F2" "window-tag-toggle:work"`) ou passez par `atlasctl`. Les étiquettes
sont aussi ce sur quoi agissent `gather`/`summon`, et les règles de fenêtre
peuvent en poser à l'ouverture d'une fenêtre.

## Ardoises : gather et summon

Une étiquette nomme un ensemble de travail. **gather** (rassembler) et
**summon** (invoquer) affichent cet ensemble d'un coup, temporairement et sans
rien déplacer. Les deux fonctionnent comme un *emprunt vivant* : aucune fenêtre
ne quitte son plan d'origine, et la fermeture remet tout exactement en l'état.

### Gather

`gather-toggle:<tag>` rassemble toutes les fenêtres portant `<tag>`, quel que
soit leur plan, dans une vue tuilée temporaire qui **remplace** votre vue
actuelle. Cette vue est **entièrement interactive** : focus,
redimensionnement, déplacement, onglets et plein écran y fonctionnent. Pour la
fermer, basculez de nouveau la même étiquette ou utilisez `gather-dismiss` :
chaque plan est restauré et chaque fenêtre retrouve sa place. Une application
lancée pendant un gather s'ouvre sur le vrai plan actif, si bien qu'un terminal
ouvert à ce moment n'est pas perdu à la fermeture. Fermer une fenêtre
rassemblée la ferme partout, et tout changement de plan ferme d'abord le
gather.

### Summon

Gather *remplace* votre vue ; `summon-toggle:<tag>` se **superpose** à elle. Il
fait flotter au-dessus du plan actuel toutes les fenêtres portant `<tag>` qui se
trouvent **sur un autre plan**, ce qui permet de consulter l'ensemble de travail
sans quitter l'endroit où vous êtes. Une fenêtre étiquetée déjà présente sur le
plan actuel reste tuilée, et summon y ajoute les autres. Les fenêtres invoquées
sont des fenêtres flottantes ordinaires, entièrement interactives. Basculez de
nouveau la même étiquette (ou utilisez `summon-dismiss`) pour les masquer.

{{ clip(name="recipe-scratchpad", alt="Un terminal étiqueté scratch, rangé sur un autre plan, apparaît en flottant par-dessus la vue, repart, puis revient depuis une autre colonne.") }}

Gather et summon sont **mutuellement exclusifs** : une seule ardoise peut être
affichée à la fois. Aucun des deux n'a de raccourci par défaut ; définissez les
vôtres ou utilisez `atlasctl`.

## Aperçu

Un plan remplit la vue ; l'**aperçu** affiche *tous* les plans à la fois.
Basculez-le avec `overview-toggle`, ou continuez à dézoomer : un cran après le
fit-plane (`Mod+z` une fois de plus au dernier échelon) l'ouvre aussi. L'échelle
parcourt donc `100% → 50% → fit → overview`. Dans une grille, chaque plan
devient un **mini-canevas en direct, à l'échelle** : les fenêtres continuent de
s'afficher (un `watch date` continue de tourner), et le plan actif est entouré
d'un cadre de couleur d'accent.

{{ shot(name="overview", alt="L'aperçu : trois plans affichés en miniatures vivantes.", caption="L'aperçu avec trois plans. Le plan actif porte le cadre d'accent. Un clic sur une fenêtre y mène.") }}

L'aperçu sert uniquement à naviguer. **Cliquez sur une fenêtre** pour aller sur
son plan avec le focus sur elle, ou **cliquez sur un plan vide** pour y aller :
l'aperçu se ferme et vous arrivez sur un vrai plan. Tant qu'il est ouvert, les
raccourcis normaux sont inactifs ; seules les actions de sortie agissent
(Escape, zoom, ou `overview-toggle` de nouveau). Vous pouvez aussi **glisser une
fenêtre de la cellule d'un plan vers celle d'un autre plan** pour l'y déplacer.
La cellule de destination est surlignée pendant le glissement, et un simple
clic continue de sauter vers le plan.

`Mod+o` bascule l'aperçu, et dézoomer au-delà du fit-plane l'ouvre aussi.

## Ancres

Une **ancre** est un signet de vue nommé sur un plan : un endroit où vous
revenez d'un saut.

- `anchor-set:<name>` enregistre le centre de la vue actuelle du plan actif.
- `anchor-jump:<name>` recentre la vue dessus, indépendamment du zoom, car la
  valeur enregistrée est une coordonnée du plan.
- `anchor-clear:<name>` la supprime.

Les ancres sont propres à chaque plan : le même nom désigne un endroit
différent sur le plan 1 et sur le plan 2. La configuration peut définir à
l'avance des ancres sur le plan 1, ce qui sert pour une disposition fixe à
laquelle vous revenez toujours :

```kdl
anchors {
    "hub"  x=0    y=0
    "mail" x=4000 y=0
}

binds {
    "Mod+a" "anchor-jump:hub"
    "Mod+i" "anchor-jump:mail"
}
```

Les ancres sont la base du [flux de travail en moyeu et
satellites](@/docs/recipe-spatial-hub.fr.md) : des ensembles de travail répartis
sur un grand plan, entre lesquels vous sautez par leur nom.

## Marques

Les **marques** fonctionnent comme celles de vim : vous posez une marque sur une
fenêtre pour y revenir plus tard d'un saut. La casse du nom détermine la
portée :

- **minuscules** : marque locale (par plan) ; le même nom désigne une fenêtre
  différente sur chaque plan.
- **MAJUSCULES** : marque globale, dans une seule table pour toute la session ;
  le saut suit la fenêtre d'un plan à l'autre.

```text
mark-set:<name>     marquer la fenêtre ciblée
mark-jump:<name>    cibler la fenêtre marquée (change de plan si besoin)
mark-clear:<name>   supprimer la marque
```

Par défaut, `Mod+m` suivi d'une lettre pose une marque sur la fenêtre
focalisée, et `Mod+Shift+m` suivi de la même lettre y ramène. Shift avec la
lettre donne une marque en MAJUSCULE (globale), et Échap annule. Une ligne
d'aide s'affiche pendant qu'atlaswm attend la lettre. Les marques n'existent que pendant
l'exécution : l'identité d'une fenêtre n'est pas conservée d'un redémarrage à
l'autre, la configuration ne peut donc pas en définir. Une marque s'efface
d'elle-même quand sa fenêtre se ferme.

Dans le même esprit, **jump-to-window** (`window-jump`) affiche un badge avec
une lettre sur chaque fenêtre visible à l'écran ; appuyez sur la lettre pour
cibler la fenêtre correspondante. Cela permet de cibler une fenêtre rapidement
sans avoir à retenir de marque.

{{ shot(name="window-jump", alt="Le mode saut : une lettre sur chaque fenêtre visible.", caption="`window-jump` affiche une lettre sur chaque fenêtre à l'écran. La touche correspondante donne le focus à cette fenêtre.") }}

## Règles de fenêtre

Une règle reconnaît une fenêtre à son ouverture, par app-id et/ou par titre
(regex), et décide où et comment elle s'ouvre. Quand plusieurs règles
correspondent, elles se **cumulent** dans l'ordre du fichier : pour une valeur
simple, la dernière l'emporte, et les étiquettes de toutes les règles
correspondantes s'additionnent. Les règles s'appliquent aux fenêtres ouvertes
*après* un chargement ou un rechargement.

```kdl
rules {
    rule {
        match app-id="^(firefox|chromium)$"
        plane 2
        tag "web"
    }
    rule {
        match title=".*Picture-in-Picture.*"
        float #true
        size 480 270
    }
    rule {
        match app-id="Slack"
        open-as-tab #true
        tag "comms"
    }
}
```

Réglages disponibles : `plane <n>` (plan cible, indexé à partir de 1 ; la
fenêtre s'y ouvre en arrière-plan et vous restez où vous êtes), `tag "<name>"`
(répétable, les étiquettes s'additionnent), `float #true`, `size <w> <h>` (pour
les fenêtres flottantes), `open-as-tab #true` (rejoindre le conteneur ciblé sous
forme d'onglet). Une regex invalide est une erreur de configuration : la
dernière configuration valide continue de s'exécuter, et le rechargement à
chaud applique votre correction. Les règles s'appliquent aussi aux fenêtres
XWayland (X11), d'après leur WM_CLASS et leur titre.

> **Pas encore :** l'étiquetage automatique passe par les verbes manuels
> `window-tag-*` et par ces règles. Il n'existe pas encore de règle « toujours
> ouvrir à l'ancre Y » par application (le spawn-at-anchor est reporté). Pour
> s'en approcher aujourd'hui, combinez une règle `plane <n>` et un raccourci
> `anchor-jump`.

## Groupes

Un **groupe** est un amas connexe de fenêtres tuilées. Un plan peut contenir
plusieurs groupes déconnectés, posés à l'écart les uns des autres sur le
canevas : c'est le modèle d'ensembles de travail de driftwm.

- `terminal-spawn:group` démarre un nouvel amas en haut à gauche de la vue.
- `group-next` / `group-prev` passent d'un amas à l'autre sur le plan, en
  restaurant le focus propre à chaque groupe.
- `group-to-plane-next` / `group-to-plane-prev` / `group-to-plane:<n>`
  déplacent **tout le groupe ciblé** vers un autre plan, sans le modifier, et le
  suivent. Les identifiants de fenêtre ne changent pas, donc les étiquettes
  suivent.
- `group-tag-toggle:<name>` (et `-add` / `-remove` / `group-tag-clear`)
  étiquettent **toutes les fenêtres du groupe d'un coup**. Ces verbes utilisent
  les mêmes étiquettes que les fenêtres : un `gather`/`summon` sur cette
  étiquette affiche donc temporairement tout le groupe, sans autre réglage.

Ces verbes se prêtent bien à un sous-mode `groups` à action unique :

```kdl
binds {
    "Mod+g" "submap-enter:groups"
}

submaps {
    groups oneshot=#true {
        "n" "terminal-spawn:group"
        "l" "group-next"
        "h" "group-prev"
        "L" "group-to-plane-next"
        "t" "group-tag-toggle:work"
        "Escape" "submap-exit"
    }
}
```

> **Pas encore :** déplacer une fenêtre d'un groupe *à un autre*, repositionner
> un groupe et le focus géométrique entre groupes ne sont pas implémentés. Les
> groupes se déplacent et s'étiquettent en bloc, mais une fenêtre ne peut pas
> encore passer d'un groupe à l'autre.

## Et ensuite

Ces primitives sont volontairement petites, pour pouvoir être combinées. Les
[recettes de flux de travail](@/docs/recipe-niri-like.fr.md) en montrent quatre
combinaisons, chacune avec une configuration à copier-coller.
