+++
title = "Resumen de funciones"
description = "Un recorrido por todo lo que hace atlaswm, agrupado según para qué lo usas, con enlaces a los detalles."
weight = 15
+++

atlaswm es un compositor Wayland de tilado cuyo escritorio es un único plano 2D
infinito. Las ventanas se tilan en filas y columnas en cualquier lugar de él, y
cada monitor es una vista que desplazas sobre él y con la que haces zoom. Esta
página recorre cada función, agrupada según para qué la usas, y enlaza a la
página con los detalles.

## Tilado en un plano

- **Filas, columnas y celdas.** Las ventanas nuevas se abren como columnas a lo
  largo de una fila. Una columna apila celdas, y una celda puede volver a
  dividirse, en horizontal o en vertical, o contener pestañas. Mover una ventana
  más allá del borde superior o inferior del plano empieza una fila nueva.
  Consulta el [Modelo mental](@/docs/mental-model.es.md).
- **Flotante, pantalla completa, maximizada.** Cualquier ventana puede flotar
  por encima de las ventanas tiladas (`Mod+space`), pasar a pantalla completa
  (`Mod+f`) o maximizarse: su columna y su fila ocupan toda la pantalla, y sigue
  tilada.
  Los diálogos, las pantallas de presentación y las ventanas de tamaño fijo
  flotan por sí solos.
- **Grupos.** Clústeres de ventanas separados en el mismo plano, cada uno tilado
  por su cuenta, con teclas para saltar de uno a otro. Consulta
  [Conceptos](@/docs/concepts.es.md#grupos).
- **Tamaños.** Recorre los anchos de columna predefinidos (`Mod+s`), fija una
  columna o una fila a una fracción de la pantalla, redimensiona paso a paso en
  el submodo resize (`Mod+r`), o arrastra una unión con `Mod` y el botón derecho
  del ratón. Un tamaño mínimo mantiene las ventanas utilizables.

## Moverse

- **El foco sigue a las teclas.** `Mod+h/j/k/l` mueven el foco, y la vista se
  desliza para mantener la ventana enfocada en pantalla.
- **Desplazamiento y zoom.** Desplaza la vista libremente (`Mod+Ctrl+h/j/k/l`, o
  un deslizamiento con tres dedos), y aleja el zoom por una escalera (`Mod+z`)
  que termina con el plano entero en pantalla.
- **Planos.** Como los espacios de trabajo, pero cada uno es un plano entero:
  `Mod+1`…`Mod+0` cambian de plano, `Mod+Shift+1`… envían allí la ventana
  enfocada, y la vista general (`Mod+o`) muestra todos los planos a la vez.
  Consulta [Conceptos](@/docs/concepts.es.md#planos).
- **Saltos.** `Mod+Tab` lista las ventanas recientes, cada una con una letra que
  pulsar. `window-jump` pone una insignia a cada ventana en pantalla. Las marcas
  dan nombre a una ventana (`Mod+m`), las anclas dan nombre a un lugar del
  plano, y `window-focus-back` vuelve a la ventana de la que venías.

## Organizar las ventanas

- **Etiquetas.** Rótulos libres en las ventanas, puestos con una tecla, una
  regla de ventana o `atlasctl`.
- **Blocs ocultos.** Gather tila en una vista temporal cada ventana que lleva
  una etiqueta; summon las hace flotar sobre lo que estés haciendo. Los dos se
  alternan: repetirlos vuelve atrás. Consulta
  [Conceptos](@/docs/concepts.es.md#blocs-ocultos-gather-y-summon).
- **Reglas de ventana.** Empareja una ventana por app-id o título y elige su
  plano, sus etiquetas, su tamaño, si flota o si se abre como pestaña. Consulta
  [Conceptos](@/docs/concepts.es.md#reglas-de-ventana).

## Varios monitores

Cada monitor muestra un plano propio. Colócalos por nombre de conector, gíralos,
elige un modo de pantalla como 144 Hz y activa la frecuencia de actualización
variable. Hay teclas para mover el foco o una ventana a otro monitor.
Desconectar uno nunca perturba al otro, y volver a conectarlo restaura su
vista. Consulta [Varios monitores](@/docs/multi-monitor.es.md).

## Dispositivos de entrada

Los atajos coinciden con la tecla física, así que los valores por defecto
funcionan con cualquier distribución de teclado. Ratones y touchpads admiten
aceleración, tocar para hacer clic, desplazamiento natural y más. Los gestos del
touchpad desplazan, hacen zoom, cambian de plano y abren la vista general. Las
tabletas de dibujo transmiten la presión y la inclinación. Consulta
[Dispositivos de entrada](@/docs/input.es.md).

## Aspecto

El desplazamiento, el zoom, los movimientos y cambios de tamaño de las ventanas
y las ventanas nuevas se animan, con varias curvas de suavizado a elegir, o sin
ninguna. Los espacios, los bordes y sus colores los decides tú, y una ventana
que pide tu atención recibe un borde de urgencia. Consulta
[Aspecto y animaciones](@/docs/appearance.es.md).

## Apps y juegos

Las apps y los juegos X11 se ejecutan a través de XWayland, con bloqueo del
puntero y movimiento relativo para mover la cámara con el ratón. La frecuencia
de actualización variable puede seguir a los juegos a pantalla completa. Hacer
clic en un enlace en una app trae tu navegador al frente, mientras que las demás
apps solo pueden pedir atención. Compartir pantalla funciona con monitores
completos. Consulta [Apps y juegos](@/docs/apps-and-games.es.md).

## Bloqueo y sesión

Bloquea la pantalla con cualquier bloqueador ext-session-lock (swaylock,
hyprlock), con una tecla o automáticamente tras un tiempo sin actividad. Un
vídeo en reproducción mantiene la pantalla activa. atlaswm arranca los targets
de systemd que esperan los servicios de escritorio. Consulta
[Bloqueo y sesión](@/docs/session.es.md).

## Configuración y herramientas

- **Un solo archivo.** `~/.config/atlaswm/config.kdl` contiene solo lo que
  cambias, y se recarga al guardar. Un error mantiene en marcha la última
  configuración válida y muestra el error en pantalla. Consulta
  [Configuración](@/docs/configuration.es.md).
- **Ayuda en pantalla.** En un submodo, `F1` lista sus teclas; `Mod+F1` lista
  todos los atajos. Consulta [Atajos de teclado](@/docs/keybindings.es.md).
- **Scripting.** `atlasctl` ejecuta cualquier acción, consulta el estado y
  transmite eventos, y viene con módulos de waybar para el plano y el submodo
  actuales. Consulta [Integración](@/docs/integration.es.md).

## Protocolos compatibles

Para barras, lanzadores y otras herramientas, estos son los protocolos Wayland
que implementa atlaswm:

- **Ventanas:** xdg-shell, xdg-decoration (los bordes los dibuja atlaswm),
  xdg-activation, wlr-layer-shell, XWayland.
- **Entrada:** pointer-constraints, relative-pointer, pointer-gestures,
  tablet-v2, keyboard-shortcuts-inhibit.
- **Sesión:** ext-session-lock, ext-idle-notify, idle-inhibit,
  xdg-system-bell.
- **Gráficos:** linux-dmabuf, linux-drm-syncobj (explicit sync), viewporter,
  xdg-output.
- **Portapapeles y captura:** data-device, primary-selection, wlr-data-control,
  wlr-screencopy.

Todavía no se admiten: compartir una sola ventana (ext-image-copy-capture), las
listas de ventanas tipo barra de tareas (ext-foreign-toplevel-list), el tearing
para juegos (tearing-control) y el escalado fraccionario.
