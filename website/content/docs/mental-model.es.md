+++
title = "Modelo mental"
description = "Plano, vista, filas, columnas, celdas, pestañas, divisiones y ventanas flotantes: el vocabulario que explica los atajos."
weight = 40

[extra]
family = "learn"
+++

atlaswm es un compositor Wayland de tilado construido en torno a un **plano 2D
infinito**. Esta página presenta su vocabulario; una vez que lo conoces, el resto
de los atajos se deduce solo.

## Plano y vista

Un **plano** es un lienzo 2D sin límites. Las ventanas ocupan coordenadas en él y
se extienden en todas las direcciones: no hay un «borde de pantalla» en el que la
disposición se detenga.

Tu monitor es una **vista**: un rectángulo que muestra una parte del plano. La
vista se desplaza en X *y* en Y, a diferencia de una tira desplazable 1D, y puedes
alejar el zoom para ver más a la vez. La vista pertenece al *monitor* y no al
plano, así que con dos monitores cada uno puede mostrar un lugar distinto.

```text
        el plano (ilimitado)
   ┌───────────────────────────────────────────┐
   │   ┌──────┐                                 │
   │   │ mail │     ┌─────────────────┐         │
   │   └──────┘     │                 │  ← tu vista (el monitor)
   │                │  [term][editor] │         │
   │   ┌────────┐   │                 │         │
   │   │ chat   │   └─────────────────┘         │
   │   └────────┘                ┌────────┐     │
   │                             │browser │     │
   │                             └────────┘     │
   └───────────────────────────────────────────┘
```

La vista se desplaza con `Mod+Ctrl+h/j/k/l`, y el zoom se aleja y se acerca con
`Mod+z` / `Mod+Shift+z`. La vista sigue al foco: al mover el foco a una ventana
fuera de pantalla, esa ventana entra en la vista.

{{ shot(name="plane-fit", alt="Vista alejada hasta que cabe todo el plano: dos grupos de terminales separados.", caption="Todo el plano cabe en pantalla. Los dos grupos de ventanas están lejos uno del otro en el mismo plano.") }}

## Filas, columnas, celdas

Dentro de un plano, las ventanas tiladas se organizan en una jerarquía:

- Un plano es una pila vertical de **filas**.
- Una fila es una secuencia horizontal de **columnas**.
- Una columna es una pila vertical de **celdas**.

```text
 fila 0:  [ col0 ][ col1 ][ col2 ]
 fila 1:  [ col0 ][ col1 ]
            │
            └ una columna son celdas apiladas de arriba a abajo:
                 ┌──────┐
                 │celda │
                 ├──────┤
                 │celda │
                 └──────┘
```

`Mod+Return` abre una ventana en una columna nueva, y `Mod+Shift+Return` la apila
debajo, en la misma columna. `Mod+h/j/k/l` mueve el foco y `Mod+Shift+h/j/k/l`
mueve la *ventana*; si la empujas más allá del borde superior o inferior, se crea
una fila nueva.

## Celdas, divisiones y pestañas

Una celda puede contener un árbol arbitrario de ventanas:

- **Divisiones**: una celda puede dividirse en horizontal o en vertical en más
  paneles, de forma recursiva. Es el anidamiento al estilo de i3/sway.
- **Pestañas**: la pila de una columna puede agruparse en una sola celda con
  pestañas. Solo se muestra la activa, y pasas de una a otra en ciclo. Las
  pestañas ocultas se desmapean, así que no consumen nada.

## Flotantes y pantalla completa

- Una ventana **flotante** sale del tilado y se coloca libremente. Se arrastra con
  `Mod` + clic izquierdo y se redimensiona con `Mod` + clic derecho.
- La **pantalla completa** extiende una ventana a todo el monitor, por encima de
  las barras y de todo lo demás. Al desactivarla, la ventana vuelve a su hueco en
  el tilado.

## Más allá de un plano

Además del plano, atlaswm ofrece estas primitivas para armar tu flujo de trabajo:

- un **conjunto de planos**, parecidos a los espacios de trabajo, pero cada uno
  con su propio lienzo infinito;
- **etiquetas** libres en las ventanas;
- blocs ocultos **gather/summon**, que reúnen temporalmente las ventanas
  etiquetadas;
- **grupos** separados entre sí: clústeres de ventanas tiladas que se mueven y se
  etiquetan como una unidad;
- **anclas**, que son marcadores de vista con nombre;
- una **vista general** global, que muestra cada plano como un minilienzo en vivo.

Después, [instala atlaswm](@/docs/installation.es.md) y sigue la
[primera ejecución](@/docs/first-run.es.md). Los planos, etiquetas, blocs ocultos,
anclas, marcas y grupos se explican en detalle en
[Conceptos](@/docs/concepts.es.md), y las
[recetas de flujo de trabajo](@/docs/recipe-niri-like.es.md) combinan estas
primitivas en configuraciones listas para usar.
