+++
title = "Resumen de funciones"
description = "Un recorrido por todo lo que hace atlaswm, agrupado según el uso, con enlaces a los detalles."
weight = 190

[extra]
family = "reference"
+++

Antes de instalar, [Compatibilidad](@/docs/compatibility.es.md) dice lo que se
comprobó, anidado y como sesión de inicio, y en qué máquinas.

atlaswm es un compositor Wayland de tilado cuyo escritorio es un único plano 2D
infinito. Las ventanas se tilan en filas y columnas en cualquier punto del plano,
y cada monitor es una vista que desplazas por él y en la que puedes hacer zoom.
Esta página recorre todas las funciones, agrupadas según el uso, y enlaza a la
página que da los detalles de cada una.

## Tilado en un plano

- **Filas, columnas y celdas.** Las ventanas nuevas se abren como columnas, una al
  lado de otra en una fila. Una columna apila celdas, y una celda puede dividirse
  otra vez, en horizontal o en vertical, o contener pestañas. Al mover una ventana
  más allá del borde superior o inferior del plano se crea una fila nueva.
  Consulta el [Modelo mental](@/docs/mental-model.es.md).
- **Flotante, pantalla completa, maximizada.** Cualquier ventana puede flotar por
  encima de las ventanas tiladas (`Mod+space`), pasar a pantalla completa
  (`Mod+f`) o maximizarse; en ese caso su columna y su fila ocupan toda la
  pantalla y la ventana sigue tilada.
  Los diálogos, las pantallas de inicio y las ventanas de tamaño fijo flotan de
  forma automática.
- **Grupos.** Varios clústeres de ventanas separados en el mismo plano, cada uno
  con su propio tilado, y teclas para saltar de uno a otro. Consulta
  [Conceptos](@/docs/concepts.es.md#grupos).
- **Tamaños.** Puedes recorrer los anchos de columna predefinidos (`Mod+s`), fijar
  una columna o una fila a una fracción de la pantalla, redimensionar paso a paso
  en el submodo resize (`Mod+r`) o arrastrar una unión con `Mod` y el botón
  derecho del ratón. Un tamaño mínimo evita que las ventanas queden tan pequeñas
  que no se puedan usar.

## Moverse

- **Foco con el teclado.** `Mod+h/j/k/l` mueven el foco, y la vista se desliza
  para que la ventana enfocada siga en pantalla.
- **Desplazamiento y zoom.** La vista se desplaza libremente
  (`Mod+Ctrl+h/j/k/l` o deslizando tres dedos), y el zoom se aleja por una
  escalera (`Mod+z`) cuyo último peldaño muestra el plano entero.
- **Planos.** Funcionan como espacios de trabajo, pero cada uno es un plano
  completo: `Mod+1`…`Mod+0` cambian de plano, `Mod+Shift+1`… envían allí la
  ventana enfocada, y la vista general (`Mod+o`) muestra todos los planos a la
  vez. Consulta [Conceptos](@/docs/concepts.es.md#planos).
- **Saltos.** `Mod+Tab` muestra las ventanas recientes, cada una con una letra
  para elegirla. `window-jump` pone una insignia en cada ventana visible. Las
  marcas ponen nombre a una ventana (`Mod+m`) y las anclas a un lugar del plano,
  y `window-focus-back` vuelve a la ventana de la que venías.

## Organizar las ventanas

- **Etiquetas.** Nombres libres que se asignan a las ventanas con una tecla, una
  regla de ventana o `atlasctl`.
- **Blocs ocultos.** Gather reúne en una vista tilada temporal todas las ventanas
  que llevan una etiqueta; summon las hace flotar sobre lo que estés haciendo. Los
  dos funcionan como interruptores: al repetirlos, vuelves a donde estabas.
  Consulta [Conceptos](@/docs/concepts.es.md#blocs-ocultos-gather-y-summon).
- **Reglas de ventana.** Reconocen una ventana por app-id o título y eligen su
  plano, sus etiquetas, su tamaño, si flota o si se abre como pestaña. Consulta
  [Conceptos](@/docs/concepts.es.md#reglas-de-ventana).

## Varios monitores

Cada monitor tiene su propia vista y puede mostrar cualquier plano. Puedes colocarlos según el nombre del
conector, girarlos, elegir un modo de pantalla como 144 Hz y activar la
frecuencia de actualización variable. Hay teclas para mover el foco o una ventana
a otro monitor. Desconectar un monitor nunca afecta al otro, y al volver a
conectarlo recupera su vista. Consulta [Varios monitores](@/docs/multi-monitor.es.md).

## Dispositivos de entrada

Los atajos se asocian a la tecla física, así que los atajos por defecto funcionan
con cualquier distribución de teclado. Ratones y touchpads admiten aceleración,
tocar para hacer clic, desplazamiento natural y otras opciones. Los gestos del
touchpad desplazan la vista, hacen zoom, cambian de plano y abren la vista
general. Las tabletas de dibujo transmiten la presión y la inclinación. Consulta
[Dispositivos de entrada](@/docs/input.es.md).

## Aspecto

Se animan el desplazamiento, el zoom, los movimientos y cambios de tamaño de las
ventanas, y la aparición de ventanas nuevas. Puedes elegir entre varias curvas de
suavizado o prescindir de las animaciones. Los espacios, los bordes y sus colores
son configurables, y una ventana que pide atención recibe un borde de urgencia.
Consulta [Aspecto y animaciones](@/docs/appearance.es.md).

## Apps y juegos

Las apps y los juegos X11 funcionan a través de XWayland, con bloqueo del puntero
y movimiento relativo para mover la cámara con el ratón. La frecuencia de
actualización variable puede adaptarse a los juegos a pantalla completa. Al hacer
clic en un enlace dentro de una app, el navegador pasa al frente; las demás apps
solo pueden pedir atención. Compartir pantalla funciona con monitores completos.
Consulta [Apps y juegos](@/docs/apps-and-games.es.md).

## Bloqueo y sesión

La pantalla se bloquea con cualquier bloqueador ext-session-lock (swaylock,
hyprlock), con una tecla o de forma automática tras un tiempo de inactividad. Un
vídeo en reproducción mantiene la pantalla encendida. atlaswm arranca los targets
de systemd que esperan los servicios de escritorio. Consulta
[Bloqueo y sesión](@/docs/session.es.md).

## Configuración y herramientas

- **Un solo archivo.** `~/.config/atlaswm/config.kdl` contiene solo lo que
  cambias y se recarga al guardarlo. Si tiene un error, sigue activa la última
  configuración válida y el error se muestra en pantalla. Consulta
  [Configuración](@/docs/configuration.es.md).
- **Ayuda en pantalla.** En un submodo, `F1` muestra sus teclas; `Mod+F1` muestra
  todos los atajos. Consulta [Atajos de teclado](@/docs/keybindings.es.md).
- **Scripting.** `atlasctl` ejecuta cualquier acción, consulta el estado y emite
  eventos, y hay módulos de waybar que muestran el plano y el submodo actuales.
  Consulta [Integración](@/docs/integration.es.md).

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
para juegos (tearing-control) ni el escalado fraccionario.
