+++
title = "Compatibilidad"
description = "Lo que se comprobó a mano, anidado en una ventana y como sesión de inicio, y en qué máquinas."
weight = 15

[extra]
family = "start"
+++

Esta página recoge lo que se comprobó a mano, anidado en una ventana de otro
escritorio y como sesión de inicio en DRM/KMS, y en qué máquinas. Una función
que nadie ha comprobado todavía no aparece.

## Lo que se comprobó

Un guion significa que la fila no se aplica en modo anidado: ahí tu escritorio
gestiona los monitores y el hardware.

| Función | Anidado | DRM/KMS | Requisitos / límites |
|---|---|---|---|
| Tilado, desplazamiento, zoom, planos, vista general | sí | sí | |
| Varios monitores, modos de pantalla (144 Hz), rotación | una ventana, un monitor | sí | [Varios monitores](@/docs/multi-monitor.es.md) |
| Conexión de monitores en caliente | — | sí | Desconectar uno nunca mueve la vista de los demás ([detalles](@/docs/multi-monitor.es.md#conectar-y-desconectar)) |
| Frecuencia de actualización variable | — | sí | `vrr=` en el monitor ([modo de pantalla](@/docs/multi-monitor.es.md#modo-de-pantalla-y-frecuencia-de-actualizacion)) |
| Suspensión y reanudación | — | sí | |
| Apps y juegos X11 (XWayland) | sí | sí | [Apps y juegos](@/docs/apps-and-games.es.md#apps-x11) |
| Capturar un monitor (grim, wf-recorder) | no | sí | Herramientas wlr-screencopy ([Apps y juegos](@/docs/apps-and-games.es.md#compartir-pantalla-y-capturas)) |
| Compartir una pantalla mediante el portal (navegador, videollamadas) | no | sí | xdg-desktop-portal-wlr ([configuración](@/docs/troubleshooting.es.md#compartir-pantalla)) |
| Compartir una sola ventana | no | no | Todavía no es compatible |
| Bloqueo de pantalla, bloqueo automático | sí | sí | Un bloqueador ext-session-lock como swaylock ([Bloqueo](@/docs/session.es.md#bloquear-la-pantalla)) |
| Scan-out directo (apps y juegos a pantalla completa) | — | sí | |

## Probado en

| Máquina | Versión | Sistema | Gráficos | Sesión | Comprobado |
|---|---|---|---|---|---|
| Sobremesa | v0.2.1 | NixOS | NVIDIA RTX 3080, módulo de kernel abierto | DRM a diario, dos monitores; anidado bajo Hyprland | Todas las filas de arriba |
| Portátil | v0.2.1 | Debian (forky/sid) | Intel integrada (Mesa) | DRM, iniciada desde GDM | Uso diario, compartir pantalla, suspensión y reanudación, bloqueo |

## Límites conocidos

- **Compartir una sola ventana:** todavía no es compatible. Pon la app a
  pantalla completa y comparte su monitor
  ([Apps y juegos](@/docs/apps-and-games.es.md#compartir-pantalla-y-capturas)).
- **Tearing para juegos:** todavía no es compatible, así que un juego a pantalla
  completa no puede aceptar tearing a cambio de menos latencia
  ([Apps y juegos](@/docs/apps-and-games.es.md#juegos)).
- **El modo anidado es un solo monitor:** la ventana es una única salida. Varios
  monitores, la conexión en caliente y la frecuencia variable necesitan la
  sesión de inicio ([Instalación](@/docs/installation.es.md)).
- **Nix fuera de NixOS:** `nix run` busca el driver gráfico donde lo instala
  NixOS. En otra distribución, compila desde el código fuente
  ([Debian y otras distribuciones](@/docs/installation.es.md#debian-y-otras-distribuciones)).
