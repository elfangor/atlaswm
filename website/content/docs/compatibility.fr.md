+++
title = "Compatibilité"
description = "Ce qui a été vérifié à la main, en imbriqué dans une fenêtre et en session de connexion, et sur quelles machines."
weight = 15

[extra]
family = "start"
+++

Cette page liste ce qui a été vérifié à la main, en imbriqué dans une fenêtre
d'un autre bureau et en session de connexion sur DRM/KMS, et sur quelles
machines. Une fonction que personne n'a encore vérifiée n'y figure pas.

## Ce qui a été vérifié

Un tiret signifie que la ligne ne s'applique pas en imbriqué : votre bureau y
gère les écrans et le matériel.

| Fonction | Imbriqué | DRM/KMS | Besoins / limites |
|---|---|---|---|
| Tuilage, déplacement, zoom, plans, aperçu | oui | oui | |
| Plusieurs moniteurs, modes d'affichage (144 Hz), rotation | une fenêtre, un moniteur | oui | [Plusieurs moniteurs](@/docs/multi-monitor.fr.md) |
| Branchement de moniteurs à chaud | — | oui | En débrancher un ne déplace jamais la vue des autres ([détails](@/docs/multi-monitor.fr.md#brancher-et-debrancher)) |
| Fréquence de rafraîchissement variable | — | oui | `vrr=` sur le moniteur ([mode d'affichage](@/docs/multi-monitor.fr.md#mode-d-affichage-et-frequence-de-rafraichissement)) |
| Mise en veille et reprise | — | oui | |
| Applications et jeux X11 (XWayland) | oui | oui | [Applications et jeux](@/docs/apps-and-games.fr.md#applications-x11) |
| Capturer un moniteur (grim, wf-recorder) | non | oui | Outils wlr-screencopy ([Applications et jeux](@/docs/apps-and-games.fr.md#partage-d-ecran-et-captures-d-ecran)) |
| Partager un écran via le portail (navigateur, visio) | non | oui | xdg-desktop-portal-wlr ([mise en place](@/docs/troubleshooting.fr.md#partage-d-ecran)) |
| Partager une seule fenêtre | non | non | Pas encore pris en charge |
| Verrouillage de l'écran, verrouillage automatique | oui | oui | Un verrouilleur ext-session-lock comme swaylock ([Verrouillage](@/docs/session.fr.md#verrouiller-l-ecran)) |
| Scan-out direct (applications et jeux en plein écran) | — | oui | |

## Testé sur

| Machine | Version | Système | Graphique | Session | Vérifié |
|---|---|---|---|---|---|
| Ordinateur de bureau | v0.2.1 | NixOS | NVIDIA RTX 3080, module noyau ouvert | DRM au quotidien, deux moniteurs ; imbriqué sous Hyprland | Toutes les lignes ci-dessus |
| Portable | v0.2.1 | Debian (forky/sid) | Intel intégré (Mesa) | DRM, lancé depuis GDM | Usage quotidien, partage d'écran, mise en veille et reprise, verrouillage |

## Limites connues

- **Partager une seule fenêtre :** pas encore pris en charge. Passez
  l'application en plein écran et partagez son moniteur
  ([Applications et jeux](@/docs/apps-and-games.fr.md#partage-d-ecran-et-captures-d-ecran)).
- **Tearing pour les jeux :** pas encore pris en charge : un jeu en plein écran
  ne peut pas accepter du tearing en échange d'une latence plus faible
  ([Applications et jeux](@/docs/apps-and-games.fr.md#jeux)).
- **L'imbriqué n'a qu'un moniteur :** la fenêtre est une seule sortie. Plusieurs
  moniteurs, le branchement à chaud et la fréquence variable demandent la
  session de connexion ([Installation](@/docs/installation.fr.md)).
- **Nix hors de NixOS :** `nix run` trouve le pilote graphique là où NixOS
  l'installe. Sur une autre distribution, compilez depuis les sources
  ([Debian et autres distributions](@/docs/installation.fr.md#debian-et-autres-distributions)).
