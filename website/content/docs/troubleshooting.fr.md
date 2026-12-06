+++
title = "Dépannage"
description = "Partir de ce que vous voyez : pas de fenêtre hors de NixOS, des touches sans effet en imbriqué, un curseur basique, le partage d'écran, NVIDIA, une config qui ne s'applique pas, les applications X11. Puis où sont les journaux, et comment signaler un problème."
weight = 200

[extra]
family = "resolve"
+++

Chaque section part de ce que vous voyez, dit ce qui se passe et quoi faire,
puis ce que vous devez voir une fois le problème réglé. Si ça ne se produit pas,
la dernière section dit où sont les journaux et comment signaler le problème.

## `nix run` échoue hors de NixOS {#nix-run-outside-nixos}

**Ce qui se passe.** Le paquet Nix trouve le pilote graphique là où NixOS
l'installe. Sur une autre distribution, il ne trouve en général pas le vôtre :
atlaswm s'arrête avec une erreur dans le terminal d'où vous l'avez lancé, et
aucune fenêtre ne s'ouvre.

**Solution.** Compilez plutôt atlaswm depuis les sources
([Debian et autres distributions](@/docs/installation.fr.md#debian-et-autres-distributions)),
jusqu'à la ligne `cargo build`, puis lancez `target/release/atlaswm` depuis
votre bureau.

**Une fois réglé :** une fenêtre s'ouvre sur le plan vide, comme dans le
[premier lancement](@/docs/first-run.fr.md).

## Alt ne fait rien dans la fenêtre imbriquée {#alt-does-nothing-nested}

**Ce qui se passe.** En imbriqué, `Mod` vaut Alt (avec le `mod "auto"` par
défaut). La fenêtre d'atlaswm ne reçoit votre clavier qu'une fois que vous avez
cliqué dedans, et votre bureau voit chaque touche en premier : un raccourci
qu'il garde pour lui (KDE ouvre son lanceur sur Alt+F1, par exemple) ne parvient
jamais à atlaswm.

**Solution.** Cliquez dans la fenêtre d'atlaswm. Pour une touche que votre
bureau garde, associez l'action à une autre touche, ou essayez-la en session
([Installation](@/docs/installation.fr.md)). La page
[Raccourcis clavier](@/docs/keybindings.fr.md) liste chaque touche et son
action.

**Une fois réglé :** `Mod+Return` ouvre un terminal.

## Les touches font autre chose en imbriqué {#keys-do-something-else-nested}

**Ce qui se passe.** En imbriqué, atlaswm ne suit pas la disposition clavier de
votre bureau. Il prend celle que nomme `XKB_DEFAULT_LAYOUT`, ou le qwerty
américain, tant que la configuration ne définit pas `input { xkb-layout "…" }`.
En azerty, par exemple, `Mod+z` tombe alors sur une autre touche, et peut ouvrir
un sous-mode qui garde vos touches jusqu'à `Escape`.

**Solution.** Mettez votre disposition devant la commande qui lance atlaswm,
par exemple `XKB_DEFAULT_LAYOUT=fr` devant `nix run`, ou définissez
`input { xkb-layout "fr" }` dans votre configuration.

**Une fois réglé :** `Mod+z` fait reculer la vue, comme dans le
[premier lancement](@/docs/first-run.fr.md).

## Le curseur ressemble à une simple flèche X, ou à un carré blanc {#le-curseur-ressemble-a-une-simple-fleche-x}

**Ce qui se passe.** En session, atlaswm dessine lui-même le curseur et charge
le thème XCursor que nomment `XCURSOR_THEME` et `XCURSOR_SIZE`. Sans elles, vous
avez la flèche par défaut. S'il ne trouve aucun thème de curseur, il dessine un
carré blanc, et `session.log` indique `no xcursor theme found`. (En imbriqué,
c'est votre bureau qui dessine le curseur : le problème ne concerne donc que la
session.)

**Solution.** Réglez ces deux variables sur un thème installé (un curseur
catppuccin, par exemple) dans l'environnement de votre session.

**Une fois réglé :** après une nouvelle connexion, le curseur suit votre
thème.

## Le partage d'écran ne montre rien, ou le portail ne démarre pas {#partage-d-ecran}

**Ce qui se passe.** Les navigateurs et les applications de visio (Google Meet,
Discord, la capture PipeWire d'OBS) partagent l'écran via
xdg-desktop-portal-wlr (xdpw), qui fournit le portail, le sélecteur et le flux
PipeWire. atlaswm lui capture l'écran via wlr-screencopy. Un partage échoue
quand xdpw n'est pas installé, n'est pas choisi pour atlaswm, ou quand le
portail a démarré sans le bon environnement.

**Installer et router xdpw (NixOS) :**

```nix
xdg.portal.wlr.enable = true;
xdg.portal.config.atlaswm."org.freedesktop.impl.portal.ScreenCast" = [ "wlr" ];
```

**Installer et router xdpw (Debian et autres distributions) :**

```sh
sudo apt install xdg-desktop-portal-wlr xdg-desktop-portal-gtk slurp
mkdir -p ~/.config/xdg-desktop-portal
cat > ~/.config/xdg-desktop-portal/atlaswm-portals.conf <<'EOF'
[preferred]
default=gtk
org.freedesktop.impl.portal.ScreenCast=wlr
EOF
```

Le nom du fichier correspond à `XDG_CURRENT_DESKTOP=atlaswm`, que définit le
lanceur de session. C'est le même routage que les lignes NixOS ci-dessus, mais
il n'a pas encore été testé sous Debian.

**« must be authorized to share your screen », alors que vous l'avez
autorisé.** D-Bus ou systemd démarre le portail avec son propre environnement,
et le portail n'achemine ScreenCast vers xdpw que si cet environnement contient
`XDG_CURRENT_DESKTOP=atlaswm`. atlaswm l'y ajoute en session
(`dbus-update-activation-environment`), comme sway et Hyprland. Le coupable
habituel est un compositeur qui tourne encore depuis avant une reconstruction :
redémarrez après la reconstruction, car avec greetd, se déconnecter puis se
reconnecter relance l'ancienne version.

**Le portail ne démarre pas du tout.** Vérifiez que la cible de session est
active : `systemctl --user status atlaswm-session.target`. Les versions
récentes de xdg-desktop-portal ne démarrent que si un `graphical-session.target`
est actif, et atlaswm l'active via `atlaswm-session.target`. Cette unité est
livrée avec le paquet atlaswm, qui doit donc être installé là où systemd la
trouve. Sur NixOS, ajoutez-le à `environment.systemPackages` (voir
[Installation](@/docs/installation.fr.md)), puis redémarrez.

**xdpw ne démarre pas et affiche `Compositor supports neither
ext_image_copy_capture or wlr_screencopy!`.** Il lui faut à la fois
`zwlr_screencopy_manager_v1` et `zwp_linux_dmabuf_v1`. atlaswm annonce les
deux, ce message indique donc un ancien binaire. Effacez l'échec systemd avec
`systemctl --user reset-failed xdg-desktop-portal-wlr` et reconnectez-vous sur
la version actuelle.

**Une fois réglé :** quand une application demande à partager, un sélecteur
vous laisse choisir le moniteur, et le partage le montre. Pour vérifier la
capture sans le portail, `grim` (l'écran entier, ou une région avec
`-g "x,y wxh"`), `grim -o DP-1` (un seul moniteur) et `wf-recorder` capturent
directement. Le partage d'une seule fenêtre n'est pas encore pris en charge
([Compatibilité](@/docs/compatibility.fr.md)).

## Sur NVIDIA : les applications GL ne démarrent pas, ou la session gèle {#nvidia}

Le backend DRM d'atlaswm est développé et utilisé au quotidien sur une GeForce
RTX 3080 (Ampere) avec les modules noyau ouverts (`nvidia-open`).

**Les applications GL ne démarrent pas, avec `EGL_BAD_ALLOC` dans
`session.log`.** Sur NVIDIA, dmabuf et explicit sync vont de pair :
l'egl-wayland de NVIDIA lit son périphérique de rendu dans le global
`zwp_linux_dmabuf_v1`, puis passe par le chemin dmabuf + explicit sync
(`wp_linux_drm_syncobj_manager_v1`). Si dmabuf est annoncé sans explicit sync,
l'initialisation EGL des clients NVIDIA échoue avec `EGL_BAD_ALLOC` / "failed
to allocate resources", et les clients GL (kitty, …) ne démarrent pas. atlaswm
annonce les deux : ces erreurs dans `session.log` sont donc un bug à signaler.

**EGL vient du pilote système.** L'EGL de NVIDIA est chargé depuis
`/run/opengl-driver` (le chemin du pilote NixOS) via GLVND ; la session n'a
besoin d'aucun enveloppeur `nixGL`. `nvidia-drm.modeset=1` doit être activé.
C'est déjà le cas si vous utilisez aujourd'hui un compositeur Wayland, quel
qu'il soit.

**L'écran a gelé, puis vous êtes revenu à l'écran de connexion.** Si le rendu
échoue de façon prolongée, atlaswm quitte proprement en ~5 s, avec une erreur
explicite dans `session.log`, au lieu de garder une session gelée. Il ne peut
pas débloquer le GPU lui-même : il faut redémarrer. Sur la machine de
développement, ces gels s'accompagnaient d'erreurs NVIDIA Xid dans le journal
du noyau (`journalctl -k`), et des tests ont écarté la version du pilote, le
module noyau ouvert et le firmware GSP ; restent les réglages de la plateforme
(IOMMU, gestion d'énergie PCIe, états C du processeur).

**Avertissements à ignorer.** Les avertissements `MESA-LOADER` /
`libEGL … fd -1` viennent du chargeur de Mesa, dont la sonde échoue avant que
l'EGL de NVIDIA ne réussisse. L'avertissement `Unable to become drm master`
sous logind est lui aussi sans gravité : il ne concerne que le transfert du GPU
lors d'un changement de VT, et un noyau récent accorde le modeset.

**Une fois réglé :** les applications GL s'ouvrent, et `session.log` ne
contient aucune erreur d'allocation EGL.

## Les nouvelles fenêtres mettent un moment à s'ouvrir, sur NVIDIA {#les-clients-gl-sont-lents-a-demarrer}

**Ce qui se passe.** Chaque client GL (un terminal, un navigateur) attend
environ 300 ms, le temps que la sonde EGL de Mesa échoue avant que l'EGL de
NVIDIA ne réussisse. Le client démarre bien. (Un épinglage glvnd qui évite la
sonde Mesa a été essayé, puis annulé parce qu'il cassait l'EGL après une
reconstruction groupée.)

**Solution.** Aucune dans la configuration : c'est un compromis connu.

## Un changement de configuration ne s'est pas appliqué {#un-changement-de-configuration-ne-s-est-pas-applique}

**Ce qui se passe.** La configuration est rechargée à chaud dans la seconde qui
suit l'enregistrement, *si son analyse réussit*. Une coquille, un verbe
inconnu, une regex cassée ou une disposition de clavier qui n'existe pas fait
échouer tout le rechargement : l'erreur s'affiche pendant dix secondes dans un
bandeau rouge en haut de l'écran et s'inscrit dans `session.log`, et la
**configuration précédente continue de s'exécuter**.

**Solution.** Corrigez le fichier et enregistrez-le de nouveau. Pour vérifier
un fichier avant qu'il ne s'applique, ou depuis un script ou un hook
d'éditeur :

```sh
atlaswm --check-config ~/.config/atlaswm/config.kdl
```

La commande affiche `ok`, ou l'erreur, et se termine avec un code non nul en
cas d'erreur. `atlasctl default-config` affiche la configuration par défaut
complète, où copier la syntaxe exacte.

**Une fois réglé :** plus de bandeau rouge, et le changement s'applique dans la
seconde qui suit l'enregistrement.

## Une application X11 ne se déplace pas, ne se redimensionne pas, ou un menu est mal placé {#problemes-d-applications-xwayland}

**Ce qui se passe.** Les applications X11 (Steam, Discord, anciens toolkits)
passent par XWayland, qu'atlaswm démarre lui-même ; `echo $DISPLAY` dans un
terminal affiche `:N`. Une fenêtre X11 tuilée ignore les déplacements et
redimensionnements qu'elle demande, car c'est la disposition qui décide de sa
taille, comme pour une fenêtre Wayland. Les surfaces override-redirect
(certains menus et infobulles) sont placées au mieux quand le plan est déplacé
ou zoomé.

**Solution.** Rendez la fenêtre flottante (`Mod+space`, ou une règle
`float #true`) pour la déplacer et la redimensionner librement. Si un menu
reste mal placé, signalez-le avec le nom de l'application.

**Une fois réglé :** la fenêtre flottante se déplace et se redimensionne comme
toute fenêtre flottante.

## Journaux et signalement {#logs-and-reporting}

- **En imbriqué :** les messages s'affichent dans le terminal d'où vous avez
  lancé atlaswm.
- **En session :** stderr va dans `$XDG_STATE_HOME/atlaswm/session.log`
  (`~/.local/state/atlaswm/session.log`), et celui de l'exécution précédente
  dans `session.log.old`. Sa ligne `atlaswm starting` nomme la version (`rev=`)
  et, sur NVIDIA, celle du pilote.
- **Quand une touche se comporte mal :** `debug { trace #true }` dans la
  configuration écrit une trace des actions dans `trace.log`, à côté de
  `session.log`. On peut la laisser activée.
- **Quand atlaswm s'arrête sur une erreur interne** (une panique, ou le
  watchdog du GPU) : il écrit d'abord ses 256 dernières lignes de trace dans
  `session.log`, même trace désactivée.

Pour signaler un problème, ouvrez un ticket sur
[GitHub](https://github.com/elfangor/atlaswm/issues) avec ce que vous avez
fait, ce que vous avez vu, la ligne `atlaswm starting` et la fin de
`session.log` (ou la sortie du terminal, en imbriqué).
