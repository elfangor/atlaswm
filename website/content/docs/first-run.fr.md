+++
title = "Premier lancement"
description = "Cinq minutes dans une fenêtre de votre bureau actuel : deux terminaux, une nouvelle rangée, un zoom arrière sur tout le plan puis retour, et on quitte. Aucune config à écrire."
weight = 10

[extra]
family = "start"
+++

Cette page lance atlaswm dans une fenêtre de votre bureau actuel : rien ne
remplace votre session. Chaque étape dit d'où vous partez, sur quoi appuyer, ce
que vous devez voir, et quoi faire si ça ne se produit pas.

`Mod` vaut **Alt** en imbriqué et **Super** en session (avec le `mod "auto"` par
défaut). Cette page écrit `Mod` : ici, en imbriqué, appuyez sur **Alt**.

## 1. Avant de commencer

Il vous faut une session graphique et l'un de ces terminaux : foot, alacritty,
kitty ou weston-terminal (ou réglez `$ATLASWM_TERM` sur le vôtre).

Sur NixOS, avec les flakes activés et un clavier azerty, lancez atlaswm ainsi :

```sh
XKB_DEFAULT_LAYOUT=fr nix run github:elfangor/atlaswm/v0.2.2
```

Le premier lancement le compile depuis les sources, ce qui prend un moment.
Puis une fenêtre s'ouvre, vide. Cet écran vide est normal : c'est le **plan**,
où vivent les fenêtres, et la fenêtre en montre une partie, la **vue**.

**Pourquoi `XKB_DEFAULT_LAYOUT=fr` ?** En imbriqué, atlaswm ne suit pas la
disposition de votre bureau : il prend celle que nomme `XKB_DEFAULT_LAYOUT`, ou
le qwerty américain. Mettez la vôtre devant la commande (`fr`, `be`, `ca`…, ou
rien sur un clavier qwerty US). Sans elle, `Mod+z` peut tomber sur une autre
touche.

Autres façons de commencer :

- **Déjà cloné, sur NixOS ?** Lancez `nix develop -c cargo run -p atlaswm` dans
  le dépôt.
- **Pas sur NixOS ?** Le paquet Nix trouve le pilote graphique là où NixOS
  l'installe : compilez plutôt depuis les sources
  ([Debian et autres distributions](@/docs/installation.fr.md#debian-et-autres-distributions))
  jusqu'à la ligne `cargo build` : un lancement imbriqué n'a besoin de rien
  d'autre. Lancez ensuite `XKB_DEFAULT_LAYOUT=fr target/release/atlaswm` depuis
  votre bureau.

Si aucune fenêtre ne s'ouvre, le terminal d'où vous l'avez lancé dit pourquoi ;
voir le [dépannage](@/docs/troubleshooting.fr.md).

## 2. Deux terminaux

- **Départ :** le plan vide. Cliquez dans la fenêtre d'atlaswm pour qu'elle
  reçoive votre clavier.
- **Appuyez sur `Mod+Return` :** un terminal s'ouvre dans une colonne, moitié
  moins large que la fenêtre.
- **Appuyez sur `Mod+Shift+Return` :** un second terminal s'ouvre **sous** le
  premier, dans la même colonne, et prend le focus (la bordure vive).
- **Si rien ne s'ouvre :** atlaswm n'a pas trouvé de terminal (il note
  `no terminal emulator found`) ; installez l'un des quatre ci-dessus ou réglez
  `$ATLASWM_TERM`. Si la touche ne fait rien du tout, voir l'étape 4.

## 3. Une nouvelle rangée, puis tout le plan

- **Départ :** les deux terminaux, celui du bas a le focus.
- **Appuyez sur `Mod+Shift+j` :** le terminal du bas quitte la colonne et ouvre
  une **nouvelle rangée** en dessous. La vue le suit : le premier terminal est
  maintenant au-dessus, hors de vue. Les colonnes se suivent dans une rangée, et
  les rangées s'empilent sur le plan : c'est la seconde dimension.
  (`Mod+Shift+k` le remonte dans la première rangée, en colonne à part.)
- **Appuyez deux fois sur `Mod+z` :** la vue recule à 50 %, puis montre tout le
  plan, avec les deux terminaux. Ils restent actifs : cliquez sur l'un pour lui
  donner le focus.
- **Appuyez deux fois sur `Mod+Shift+z` :** retour à 100 %, là où vous étiez.
- **Si `Mod+z` fait autre chose, ou rien :** la disposition du clavier n'est pas
  celle qu'utilise atlaswm (voir l'étape 1). En azerty sans le préfixe, par
  exemple, il ouvre le sous-mode `pan`, qui prend vos touches jusqu'à `Escape`.
  Un troisième `Mod+z` ouvre l'aperçu de tous les plans ; `Mod+Shift+z` le
  referme.

## 4. Vos repères

- **Appuyez sur `Mod+F1` :** la liste de tous les raccourcis. `Escape` la ferme.
- **Appuyez sur `Mod+Shift+e` :** atlaswm demande à chaque fenêtre de se fermer,
  puis quitte. Si une application garde sa fenêtre ouverte (pour proposer
  d'enregistrer, par exemple), un bandeau la nomme ; appuyez de nouveau sur
  `Mod+Shift+e` pour quitter quand même.
- **Si `Mod` ne fait rien :** cliquez d'abord dans la fenêtre d'atlaswm. Si une
  touche ne fait toujours rien, votre bureau garde peut-être ce raccourci pour
  lui (KDE ouvre son lanceur sur Alt+F1, par exemple) ; la page
  [Raccourcis clavier](@/docs/keybindings.fr.md) liste chaque touche et son
  action.

## 5. Et ensuite ?

- **Reconstruire le bureau spatial :** la
  [recette « moyeu spatial et satellites »](@/docs/recipe-spatial-hub.fr.md) donne à chaque
  zone de votre travail une place sur le plan et une touche pour y aller.
- **L'essayer comme session :** l'[installation](@/docs/installation.fr.md)
  explique comment garder votre session actuelle disponible pendant que vous
  testez atlaswm sur votre matériel.
