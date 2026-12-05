+++
title = "Dépannage"
description = "NVIDIA EGL/dmabuf, thème du curseur, particularités en imbriqué sous Hyprland, partage d'écran et environnement du portail, lenteur au lancement : les problèmes que l'on rencontre en premier."
weight = 200

[extra]
family = "resolve"
+++

Cette page rassemble des solutions aux problèmes rencontrés en pratique. En cas
de doute, commencez par le journal de session : une vraie session redirige
stderr vers `$XDG_STATE_HOME/atlaswm/session.log`
(`~/.local/state/atlaswm/session.log`, plus `.old` pour l'exécution
précédente). Quand un raccourci se comporte mal, activez
`debug { trace #true }` pour obtenir une trace des actions.

## NVIDIA

Le backend DRM d'atlaswm est développé et utilisé au quotidien sur une GeForce
RTX 3080 (Ampere) avec les modules noyau ouverts `nvidia-open` ; ce chemin
fonctionne donc sur cette carte précise. Quelques points à connaître :

**EGL est fourni par le pilote système.** L'EGL de NVIDIA provient de
`/run/opengl-driver` (le chemin du pilote NixOS) via GLVND ; la session n'a
besoin d'aucun enveloppeur `nixGL`. `nvidia-drm.modeset=1` doit être activé.
C'est déjà le cas si vous utilisez aujourd'hui un compositeur Wayland, quel
qu'il soit.

**dmabuf et explicit sync vont de pair.** atlaswm annonce
`zwp_linux_dmabuf_v1` *avec* `wp_linux_drm_syncobj_manager_v1` (explicit sync).
Sur NVIDIA, les deux sont liés : l'egl-wayland de NVIDIA lit son périphérique
de rendu dans le global dmabuf, puis passe par le chemin dmabuf + explicit sync.
Si dmabuf est annoncé *sans* explicit sync, l'initialisation EGL des clients
NVIDIA échoue avec `EGL_BAD_ALLOC` / "failed to allocate resources", et les
clients GL (kitty, …) ne démarrent pas. atlaswm annonce les deux, ce cas est
donc couvert. Il figure ici parce que, si ces erreurs d'allocation EGL
apparaissent un jour dans `session.log`, c'est de ce côté qu'il faut chercher.

**Avertissements sans gravité.** Les avertissements `MESA-LOADER` /
`libEGL … fd -1` viennent du chargeur de Mesa, dont la sonde échoue avant que
l'EGL de NVIDIA ne réussisse. Ils ne signalent aucun échec. L'avertissement
`Unable to become drm master` sous logind est lui aussi sans gravité : il ne
concerne que le transfert du rôle de master lors d'un changement de VT, et un
noyau récent accorde le modeset.

**Un gel complet du GPU ne vient en général pas d'atlaswm.** Sur la machine de
développement (une NVIDIA RTX 3080), les gels qui demandaient un redémarrage
s'accompagnaient d'erreurs NVIDIA Xid dans le journal du noyau
(`journalctl -k`). Des tests ont écarté la version du pilote, le module noyau
ouvert et le firmware GSP ; restent les réglages de la plateforme (IOMMU,
gestion d'énergie PCIe, états C du processeur). atlaswm sait réagir à un blocage du GPU : si le rendu échoue de
façon prolongée, il vous ramène proprement à votre greeter en ~5 s, avec une
erreur explicite dans `session.log`, au lieu de laisser tourner une session
gelée sans rien signaler. Il ne peut pas *débloquer* le GPU, ce qui demande un
redémarrage, mais vous ne restez pas devant un écran noir sans explication.

## Le curseur ressemble à une simple flèche X

Le backend DRM dessine son propre curseur et charge le thème XCursor depuis
`XCURSOR_THEME` / `XCURSOR_SIZE`. Si vous voyez la flèche par défaut, réglez
ces variables sur votre thème (p. ex. un curseur catppuccin) dans
l'environnement de votre session. (En imbriqué, c'est l'hôte qui dessine
le curseur : le problème ne concerne donc que la vraie session.)

## En imbriqué sous Hyprland (et autres hôtes)

L'exécution en imbriqué sert au développement et présente quelques
particularités :

- **`Mod` est Alt en imbriqué.** `mod "auto"` vaut Alt en imbriqué, pour ne
  jamais entrer en conflit avec les raccourcis Super de l'hôte. Si un raccourci
  semble sans effet, vérifiez que le compositeur hôte n'a pas intercepté cet
  accord avant lui.
- **Certains raccourcis de l'hôte l'emportent.** Un accord que le compositeur
  hôte a assigné globalement peut ne jamais parvenir à atlaswm. Choisissez des
  raccourcis que l'hôte n'utilise pas, ou testez ceux en conflit dans une vraie
  session.
- **Disposition clavier.** En imbriqué, la disposition suit
  `XKB_DEFAULT_LAYOUT` tant que la configuration ne définit pas
  `input { xkb-layout "fr" }`. Ne testez pas des raccourcis azerty en supposant
  une disposition qwerty.

## Partage d'écran

atlaswm capture l'écran via **wlr-screencopy** (chemins shm et dmabuf
zéro-copie, l'exclusion du curseur étant respectée). Pour le flux du portail de
bureau (Google Meet, Discord, capture PipeWire d'OBS), il s'appuie sur
**xdg-desktop-portal-wlr (xdpw)**, qui fournit le portail D-Bus, le sélecteur
et le flux PipeWire.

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

**L'environnement d'activation.** D-Bus/systemd démarre xdg-desktop-portal avec
son propre environnement. Pour que le portail achemine ScreenCast vers le
backend wlr, cet environnement doit contenir `XDG_CURRENT_DESKTOP=atlaswm`. Sur
une vraie session, atlaswm l'y ajoute (`dbus-update-activation-environment`),
comme le font les sessions sway et Hyprland. Si un partage échoue encore avec
**« must be authorized to share your screen »** alors que vous l'avez autorisé,
l'interface ScreenCast n'a probablement pas été exposée parce que cette
variable manquait. Vérifiez que vous êtes sur une session démarrée après la
dernière reconstruction : un compositeur qui tourne encore depuis avant la
reconstruction est le coupable habituel. Redémarrez après la reconstruction :
avec greetd, se déconnecter puis se reconnecter relance l'ancienne version.

**Si le portail ne démarre pas du tout**, vérifiez que la cible de session est
active : `systemctl --user status atlaswm-session.target`. Les versions
récentes de xdg-desktop-portal ne démarrent que si un `graphical-session.target`
est actif, et atlaswm l'active via `atlaswm-session.target`. Cette unité est
livrée avec le paquet atlaswm, qui doit donc être installé là où systemd la
trouve. Sur NixOS, ajoutez le paquet à `environment.systemPackages` (voir
[Installation](@/docs/installation.fr.md)). Après une mise à jour d'atlaswm,
redémarrez au lieu de vous déconnecter puis reconnecter : greetd continue de
lancer l'ancienne version jusqu'au redémarrage.

**Deux moniteurs.** La capture d'un moniteur entier fonctionne ; le sélecteur du
portail (un sélecteur `slurp`/dmenu fourni par xdpw) permet de choisir le
moniteur.

**Si xdpw ne démarre pas** et affiche `Compositor supports neither
ext_image_copy_capture or wlr_screencopy!`, c'est qu'il lui faut à la fois
`zwlr_screencopy_manager_v1` *et* `zwp_linux_dmabuf_v1`. atlaswm annonce les
deux, ce message indique donc un ancien binaire. Effacez l'échec systemd avec
`systemctl --user reset-failed xdg-desktop-portal-wlr` et reconnectez-vous sur
la version actuelle.

Des outils lancés à la main confirment le fonctionnement de la capture sans
passer par le portail : `grim` (écran entier et région `-g "x,y wxh"`),
`grim -o DP-1` (un seul moniteur) et `wf-recorder` produisent tous des images
correctement orientées.

## Les clients GL sont lents à démarrer

Sur NVIDIA, le délai visible à l'ouverture de chaque client GL (un terminal, un
navigateur) vient de la sonde EGL de Mesa, qui échoue avant que l'EGL de NVIDIA
ne réussisse (~300 ms par client). Ce délai est cosmétique : le client démarre
bien. (Un épinglage glvnd qui évite la sonde Mesa a été essayé, puis annulé
parce qu'il cassait l'EGL après une reconstruction groupée. C'est un compromis
connu, et non un bug que la configuration pourrait corriger.)

## Un changement de configuration ne s'est pas appliqué

La configuration est rechargée à chaud dans la seconde qui suit
l'enregistrement, *si son analyse réussit*. Une coquille, un verbe inconnu, une
regex cassée ou une disposition de clavier qui n'existe pas fait échouer tout le
rechargement : l'erreur s'affiche pendant dix secondes dans un bandeau rouge en
haut de l'écran et s'inscrit dans `session.log`, et la **configuration
précédente continue de s'exécuter**. Corrigez et enregistrez pour l'appliquer.

Pour vérifier un fichier avant qu'il ne s'applique, ou depuis un script ou un
hook d'éditeur :

```sh
atlaswm --check-config ~/.config/atlaswm/config.kdl
```

La commande affiche `ok`, ou l'erreur, et se termine avec un code non nul en
cas d'erreur. `atlasctl default-config` affiche la configuration par défaut
complète, où copier la syntaxe exacte.

## Problèmes d'applications XWayland

atlaswm exécute les applications X11 (Steam, Discord, anciens toolkits) via
XWayland, sans configuration supplémentaire. `echo $DISPLAY` dans un terminal
doit afficher `:N`. Les fenêtres X11 tuilées ignorent les déplacements et
redimensionnements demandés par le client, car c'est la disposition qui décide
de la géométrie des tuiles, comme pour Wayland. Rendez-les flottantes
(`Mod+space` ou une règle `float #true`) pour les déplacer et les
redimensionner librement. Les surfaces override-redirect (certains menus et
infobulles) sont placées au mieux quand le plan est déplacé ou zoomé.
