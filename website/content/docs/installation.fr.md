+++
title = "Installation"
description = "Lancez atlaswm imbriqué dans une fenêtre pour l'essayer, puis installez-le comme session de connexion : avec le flake sur NixOS, ou compilé avec cargo sur Debian et les autres distributions."
weight = 20
+++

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

Avec Nix, sans rien cloner (le premier lancement le compile) :

```sh
nix run github:elfangor/atlaswm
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
fonctionne sur votre matériel. `scripts/test-drm.sh` (il demande Nix) arrête
votre gestionnaire de connexion, lance atlaswm sur le GPU, puis relance le
gestionnaire de connexion quand atlaswm se termine :

```sh
scripts/test-drm.sh          # 120 s ; passez un nombre pour plus, p. ex. 300
```

Lancez-le depuis un **VT séparé** (`Ctrl+Alt+F3`), pas depuis votre bureau.
Sortez avec `Mod+Shift+e`, `Ctrl+C` ou un changement de VT. Le script arrête
aussi atlaswm à la fin du délai : vous ne pouvez pas rester bloqué.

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
inputs.atlaswm.url = "github:elfangor/atlaswm";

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

atlaswm tourne aussi comme session GDM sur un portable Intel sous Debian
(forky/sid), compilé avec cargo contre les bibliothèques de la distribution. Un
atlaswm compilé par Nix ne fonctionne pas comme session de connexion sur ce
système : il cherche le backend GBM du GPU sous `/run/opengl-driver`, qui
n'existe que sur NixOS, et l'écran de connexion revient aussitôt.

Les noms de paquets ci-dessous sont ceux de Debian ; ils viennent de la liste
des dépendances du flake. Installez les dépendances de compilation, un
terminal, et Xwayland pour les applications X11 :

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libinput-dev \
  libudev-dev libseat-dev libgbm-dev libegl-dev libgles-dev libdrm-dev \
  libwayland-dev libpixman-1-dev libdisplay-info-dev xwayland foot
```

Il faut aussi un Rust stable récent. Si le `rustc` de la distribution est trop
ancien pour les dépendances, installez la version courante avec
[rustup](https://rustup.rs). Compilez en dehors de `nix develop`, pour que le
binaire utilise les bibliothèques du système :

```sh
cargo build --release
sudo install -m755 target/release/atlaswm target/release/atlasctl /usr/local/bin/
```

Si `target/` contient une compilation Nix antérieure, lancez d'abord
`cargo clean` : mélanger les deux chaînes d'outils échoue avec
`E0460 found possibly newer crate`.

Installez ensuite le lanceur de session, l'entrée de session et la cible
systemd qui permet à xdg-desktop-portal de démarrer (nécessaire au partage
d'écran) :

```sh
sudo install -m755 contrib/session/start-atlaswm-debian /usr/local/bin/
sed 's|^Exec=.*|Exec=/usr/local/bin/start-atlaswm-debian|' \
  wayland-sessions/atlaswm.desktop \
  | sudo tee /usr/share/wayland-sessions/atlaswm.desktop > /dev/null
sudo install -Dm644 systemd/atlaswm-session.target \
  /usr/local/lib/systemd/user/atlaswm-session.target
```

Déconnectez-vous et choisissez **atlaswm** à l'écran de connexion.
`start-atlaswm-debian` définit la même identité de session et les mêmes
réglages de curseur que `start-atlaswm`, et ajoute `~/.nix-profile/bin` au
`PATH`. Sur le portable, Nix ne fournit que des programmes d'appoint (waybar,
mako, swaybg) que la config lance avec `spawn-at-startup` ; atlaswm lui-même
est la compilation cargo.

Pour le partage d'écran, installez aussi `xdg-desktop-portal-wlr` ; voir
[Dépannage](@/docs/troubleshooting.fr.md#partage-d-ecran).

## Ce que vous obtenez dans les deux cas

Le tuilage sur un ensemble de plans infinis (colonnes, rangées, onglets,
divisions récursives), les fenêtres flottantes et en plein écran, le
déplacement de la vue en X et en Y, le redimensionnement au clavier et à la
souris, des paliers de zoom jusqu'à une vue du plan entier, **wlr-layer-shell**
pour les barres et lanceurs (waybar, eww, fuzzel), XWayland et le partage
d'écran. Tout se configure et se recharge à chaud.

Ensuite : le [premier lancement](@/docs/first-run.fr.md), puis la
[configuration](@/docs/configuration.fr.md).
