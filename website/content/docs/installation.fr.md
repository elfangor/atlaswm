+++
title = "Installation"
description = "Lancez atlaswm imbriqué dans une fenêtre pour l'essayer, puis installez-le comme session de connexion : avec le flake sur NixOS, ou compilé avec cargo sur Debian et les autres distributions."
weight = 20

[extra]
family = "start"
+++

Gardez votre session actuelle disponible pendant que vous essayez atlaswm :
lancez-le d'abord en imbriqué, testez une fois la session de connexion depuis
une console texte, et gardez votre session précédente sur l'écran de connexion.
[Revenir à votre session précédente](#going-back) explique comment y revenir.

atlaswm se lance de deux façons. **Imbriqué**, il s'ouvre dans une fenêtre sous
votre compositeur actuel : c'est le moyen le plus rapide de l'essayer, et la
façon habituelle de le développer. En **session de connexion**, il tourne
directement sur le GPU (DRM/KMS), et vous le choisissez à l'écran de connexion.
Le binaire et la config sont les mêmes ; le backend est choisi au lancement.

## Imbriqué (voie de développement)

atlaswm s'ouvre dans une fenêtre sous votre compositeur Wayland actuel
(Hyprland, sway, GNOME, …) et y fait tout tourner : tuilage, plans, zoom et le
reste. En mode imbriqué, `Mod` est **Alt**, car le compositeur hôte garde
Super ; les raccourcis d'atlaswm n'entrent donc pas en conflit avec ceux de
l'hôte.

Sur NixOS, sans rien cloner (le premier lancement le compile ; sur une autre
distribution, voir la note plus bas) :

```sh
nix run github:elfangor/atlaswm/v0.2.2
```

Depuis un clone, avec les flakes Nix :

```sh
nix develop -c cargo run -p atlaswm        # ouvre la fenêtre du compositeur imbriqué
nix develop -c cargo test --workspace      # la batterie de tests
```

`nix develop` fournit la chaîne d'outils Rust et les bibliothèques système dont
Smithay a besoin (libinput, libxkbcommon, udev, EGL/GBM, …). La voie Nix est
testée sur NixOS. Sur une autre distribution, compilez plutôt avec cargo (voir
[Debian et autres distributions](#debian-et-autres-distributions)) et lancez
`target/release/atlaswm` depuis votre bureau.

La disposition du clavier suit les variables d'environnement XKB habituelles,
tant que la config n'en fixe pas une :

```sh
XKB_DEFAULT_LAYOUT=fr nix develop -c cargo run -p atlaswm   # azerty
```

`Alt+Return` ouvre `$ATLASWM_TERM`, ou à défaut le premier terminal installé
parmi foot, alacritty, kitty et weston-terminal.

> Essayez une modification en mode imbriqué avant de l'utiliser comme session.
> Le rendu, les vrais clients et le ressenti des entrées ne se testent pas
> unitairement, et un lancement imbriqué ne peut pas casser votre session
> actuelle.

## Test rapide de session TTY

Avant de l'installer comme session de connexion, vérifiez que le backend DRM
fonctionne sur votre matériel. Enregistrez d'abord votre travail :
`scripts/test-drm.sh` (sur NixOS, depuis un clone du dépôt, avec sudo) arrête votre gestionnaire de
connexion, ce qui ferme la session de bureau qu'il a lancée, lance atlaswm sur
le GPU, puis relance le gestionnaire de connexion quand atlaswm se termine. Son
journal va dans `/tmp/atlas-drm.log` :

```sh
scripts/test-drm.sh          # 120 s ; passez un nombre pour plus, p. ex. 300
```

Lancez-le depuis un **VT séparé** (`Ctrl+Alt+F3`), pas depuis votre bureau.
Sortez avec `Mod+Shift+e`, `Ctrl+C` ou un changement de VT. Le script arrête
aussi atlaswm à la fin du délai : vous ne pouvez pas rester bloqué. Sur une
autre distribution, ou pour le lancer à la main, connectez-vous sur un TTY nu et
lancez `atlaswm --session`.

Le matériel autre que les machines de la page
[Compatibilité](@/docs/compatibility.fr.md) n'est pas testé : gardez votre
session actuelle sur l'écran de connexion comme solution de repli
([revenir en arrière](#going-back)).

## Installer comme session de greeter (flake NixOS)

Le paquet du flake installe :

- `atlaswm`, enveloppé pour trouver les bibliothèques que Smithay charge à
  l'exécution ;
- `start-atlaswm`, le lanceur de session : il définit l'identité de session
  (`XDG_CURRENT_DESKTOP=atlaswm` et les variables associées) et un thème de
  curseur par défaut, puis lance `atlaswm --session` ;
- `atlasctl` ;
- `share/wayland-sessions/atlaswm.desktop`, dont l'`Exec` est `start-atlaswm` ;
- `share/systemd/user/atlaswm-session.target`.

Ajoutez-le comme entrée du flake et listez-le dans `sessionPackages` :

```nix
# entrées du flake :
inputs.atlaswm.url = "github:elfangor/atlaswm/v0.2.2"; # retirez l'étiquette de version pour suivre master

# dans votre configuration NixOS :
services.displayManager.sessionPackages = [
  inputs.atlaswm.packages.${pkgs.system}.default
];
# nécessaire aussi : met atlasctl dans le PATH et ajoute l'unité
# atlaswm-session.target du paquet au chemin des unités utilisateur. Sans
# elle, xdg-desktop-portal ne démarre pas et le partage d'écran échoue.
environment.systemPackages = [
  inputs.atlaswm.packages.${pkgs.system}.default
];
```

Reconstruisez, puis choisissez **atlaswm** dans votre greeter. Pour compiler le
binaire sans installer de session :

```sh
nix build .#atlaswm      # → ./result/bin/atlaswm
```

En session de connexion, `mod "auto"` fait de `Mod` la touche **Super** :
`Super+Return` ouvre un terminal, `Super+h/j/k/l` déplacent le focus, et
`Super+Shift+e` quitte.

### Le wrapper de session

L'identité de session que définit `start-atlaswm` compte pour les portails :
c'est elle qui dirige le partage d'écran vers le bon backend (voir
[Dépannage](@/docs/troubleshooting.fr.md)). Avec `--session`, atlaswm écrit
aussi ses erreurs dans `$XDG_STATE_HOME/atlaswm/session.log` (le journal de la
session précédente est gardé dans `session.log.old`) : vous avez un journal à
lire quand quelque chose se passe mal.

### Notes NVIDIA

atlaswm est développé et utilisé tous les jours sur une NVIDIA RTX 3080
(Ampere) avec les modules noyau `nvidia-open`, et le backend DRM fonctionne sur
cette carte. Sur NixOS, l'EGL de NVIDIA vient du pilote système via
`/run/opengl-driver` : la session n'a pas besoin de `nixGL`.
`nvidia-drm.modeset=1` est nécessaire, comme pour tout compositeur Wayland. Si
des clients GL refusent de démarrer avec des erreurs d'allocation EGL, voyez la
[section NVIDIA du Dépannage](@/docs/troubleshooting.fr.md#nvidia).

### Astuce thème de curseur

En session de connexion, atlaswm dessine lui-même le curseur (en mode
imbriqué, c'est l'hôte qui le dessine) à partir du thème XCursor indiqué par
`XCURSOR_THEME` et `XCURSOR_SIZE`. `start-atlaswm` choisit Adwaita en taille 24
par défaut. Si le curseur ressemble à une flèche X basique, réglez ces
variables sur votre thème (un curseur catppuccin, par exemple) dans
l'environnement de votre session.

## Debian et autres distributions

atlaswm tourne comme session GDM sur un portable Intel sous Debian testing
(forky/sid), compilé avec cargo contre les bibliothèques de la distribution.
Nix n'intervient pas. Sur cette machine, la version actuelle se compile avec le
`rustc` de Debian (1.98) et les paquets ci-dessous.

Installez la chaîne d'outils et les dépendances de compilation :

```sh
sudo apt install rustc cargo pkg-config git \
  libxkbcommon-dev libinput-dev libudev-dev libseat-dev libgbm-dev \
  libegl-dev libgles-dev libdrm-dev libwayland-dev libpixman-1-dev \
  libdisplay-info-dev
```

Sur une version plus ancienne dont le `rustc` est trop vieux pour les
dépendances, installez la chaîne d'outils actuelle avec
[rustup](https://rustup.rs) à la place des paquets `rustc` et `cargo`.

À l'exécution, atlaswm a besoin de Xwayland pour les applications X11 et d'un
terminal : il ouvre `$ATLASWM_TERM`, ou à défaut le premier terminal installé
parmi foot, alacritty, kitty et weston-terminal.

```sh
sudo apt install xwayland foot
```

Compilez et installez :

```sh
git clone https://github.com/elfangor/atlaswm && cd atlaswm
git checkout v0.2.2   # la version publiée ; sautez cette ligne pour compiler master
ATLASWM_GIT_REV=$(git rev-parse --short HEAD) cargo build --release
sudo install -m755 target/release/atlaswm target/release/atlasctl /usr/local/bin/
```

`ATLASWM_GIT_REV` inscrit le commit dans `atlaswm --version` et dans la
première ligne de `session.log` ; sans lui, les deux affichent `dev`. Si Nix est
aussi installé, compilez en dehors de `nix develop`, pour que le binaire utilise
les bibliothèques du système. Si `target/` contient une compilation Nix
antérieure, lancez d'abord `cargo clean` : mélanger les deux chaînes d'outils
échoue avec `E0460 found possibly newer crate`.

Installez ensuite le lanceur de session, l'entrée de session et la cible
systemd qui permet à xdg-desktop-portal de démarrer (nécessaire au partage
d'écran) :

```sh
sudo install -m755 contrib/session/start-atlaswm-debian /usr/local/bin/
sudo mkdir -p /usr/local/share/wayland-sessions
sed 's|^Exec=.*|Exec=/usr/local/bin/start-atlaswm-debian|' \
  wayland-sessions/atlaswm.desktop \
  | sudo tee /usr/local/share/wayland-sessions/atlaswm.desktop > /dev/null
sudo install -Dm644 systemd/atlaswm-session.target \
  /usr/local/lib/systemd/user/atlaswm-session.target
```

Déconnectez-vous et choisissez **atlaswm** à l'écran de connexion.
`start-atlaswm-debian` définit la même identité de session et les mêmes
réglages de curseur que `start-atlaswm`. Supprimez un éventuel ancien
`atlaswm.desktop` resté dans `/usr/share/wayland-sessions` : la nouvelle entrée
le masque, mais une copie périmée se modifie facilement par erreur. Une fois
connecté, `atlaswm --version` affiche le commit, et
`systemctl --user is-active atlaswm-session.target` répond `active`.

La config par défaut ne lance rien d'autre qu'atlaswm. Les compagnons habituels
sont tous empaquetés dans Debian : une barre, les notifications, un fond
d'écran, un lanceur, les captures d'écran et un verrouilleur d'écran.

```sh
sudo apt install waybar mako-notifier swaybg fuzzel grim slurp swaylock
```

Lancez-les avec `spawn-at-startup` ou associez-les à une touche avec `spawn:`
(voir [Configuration](@/docs/configuration.fr.md)). Pour le partage d'écran,
Debian a aussi besoin de `xdg-desktop-portal-wlr` et d'un petit fichier de
configuration du portail ; voir
[Dépannage](@/docs/troubleshooting.fr.md#partage-d-ecran).

Un atlaswm compilé par Nix ne fonctionne pas comme session de connexion en
dehors de NixOS : il cherche le backend GBM du GPU sous `/run/opengl-driver`,
qui n'existe que sur NixOS, et l'écran de connexion revient aussitôt.

## Revenir à votre session précédente {#going-back}

Installer atlaswm ne retire rien : votre session précédente reste installée.

- **À l'écran de connexion**, choisissez votre session précédente au lieu
  d'atlaswm.
- **Si la session atlaswm ne démarre pas**, l'écran de connexion revient :
  choisissez votre session précédente, puis lisez
  `~/.local/state/atlaswm/session.log` (voir le
  [dépannage](@/docs/troubleshooting.fr.md#logs-and-reporting)).
- **Si l'écran reste noir ou figé**, passez sur une console texte
  (`Ctrl+Alt+F3`), connectez-vous, et faites revenir l'écran de connexion avec
  `sudo systemctl restart display-manager`. Si rien ne répond (ce raccourci
  appartient à atlaswm), redémarrez : votre session précédente vous attend à
  l'écran de connexion.
- **Pour retirer l'entrée de session**, sur NixOS, retirez le paquet de
  `services.displayManager.sessionPackages` et de `environment.systemPackages`,
  puis reconstruisez. Sur Debian et les autres distributions, supprimez
  `/usr/local/share/wayland-sessions/atlaswm.desktop`.

## Ce que vous obtenez dans les deux cas

Le tuilage sur un ensemble de plans infinis (colonnes, rangées, onglets,
divisions récursives), les fenêtres flottantes et en plein écran, le
déplacement de la vue en X et en Y, le redimensionnement au clavier et à la
souris, des paliers de zoom jusqu'à une vue du plan entier, **wlr-layer-shell**
pour les barres et lanceurs (waybar, eww, fuzzel), XWayland et le partage
d'écran. Tout se configure et se recharge à chaud.

Ensuite : le [premier lancement](@/docs/first-run.fr.md), puis la
[configuration](@/docs/configuration.fr.md).
