+++
title = "Dispositivos de entrada"
description = "Distribución de teclado y atajos, ajustes de ratón y touchpad, gestos del touchpad, tabletas de dibujo, pantallas táctiles y apps que se adueñan del teclado."
weight = 64
+++

Todo lo de esta página vive en el bloque `input`, en el bloque `gestures` o en
tus atajos. Los ajustes de puntero y touchpad se aplican a la sesión real;
cuando atlaswm se ejecuta anidado, el compositor anfitrión gestiona esos
dispositivos.

## Teclado

```kdl
input {
    xkb-layout "fr"
    xkb-variant ""
    xkb-options "caps:escape"
    repeat-delay 200
    repeat-rate 25
}
```

- `xkb-layout`, `xkb-variant` y `xkb-options` aceptan los nombres XKB
  habituales. Si se dejan vacíos, recurren a las variables de entorno
  `XKB_DEFAULT_*`. Un nombre que no existe se notifica como error de
  configuración, y se mantiene la última distribución válida.
- `repeat-delay` es cuánto tiempo hay que mantener pulsada una tecla antes de
  que se repita, en milisegundos; `repeat-rate` es cuántas repeticiones por
  segundo.
- Las luces de Bloq Mayús, Bloq Num y Bloq Despl siguen su estado.

**Los atajos coinciden con la tecla física.** `Mod+1` es la tecla con el 1, en
cualquier distribución. En azerty escribe `&`, y aun así escribes `Mod+1`. Las
letras funcionan igual: `Mod+q` es la tecla que escribe `q` en tu distribución.
Bloq Mayús y Bloq Num nunca cambian con qué coincide un atajo. Consulta
[Atajos de teclado](@/docs/keybindings.es.md).

## Ratón y touchpad

Los ratones y los touchpads se configuran por separado. Un touchpad es cualquier
dispositivo de puntero que admita tocar para hacer clic; todo lo demás cuenta
como ratón.

```kdl
input {
    mouse {
        accel-speed 0.0
        accel-profile "flat"
    }
    touchpad {
        tap #true
        natural-scroll #true
        dwt #true
        click-method "clickfinger"
    }
}
```

- `accel-speed` va de -1.0 (lo más lento) a 1.0 (lo más rápido); 0.0 es el
  valor por defecto del dispositivo.
- `accel-profile` es `"adaptive"` (los movimientos más rápidos llegan más
  lejos, el valor por defecto) o `"flat"` (sin curva de aceleración, lo que
  prefieren muchos jugadores).
- `tap` activa o desactiva tocar para hacer clic.
- `natural-scroll` hace que el contenido siga a tus dedos, como en un teléfono.
- `dwt` desactiva el touchpad mientras escribes.
- `click-method` es `"clickfinger"` (uno, dos o tres dedos hacen clic izquierdo,
  derecho o central) o `"button-areas"` (las esquinas inferiores son los
  botones).

Los ajustes que omitas conservan el valor por defecto del propio dispositivo.

### Con el ratón

- Hacer clic en una ventana la enfoca.
- `Mod` + arrastrar con el botón izquierdo mueve una ventana flotante.
- `Mod` + arrastrar con el botón derecho redimensiona una ventana flotante desde
  la esquina más cercana al puntero.
- `Mod` + arrastrar con el botón derecho sobre una ventana tilada mueve los
  bordes más cercanos al puntero.
- `Mod` + rueda del ratón hace zoom por la escalera de zoom: hacia abajo aleja,
  hacia arriba acerca.

## Gestos del touchpad

```kdl
gestures {
    pan-fingers 3
    switch-fingers 4
    zoom-fingers 3
}
```

- Deslizar con `pan-fingers` dedos desplaza el plano; el contenido sigue a tus
  dedos.
- Deslizar con `switch-fingers` dedos a izquierda o derecha cambia de plano;
  hacia arriba o hacia abajo abre o cierra la vista general.
- Pellizcar con `zoom-fingers` dedos hace zoom alrededor del puntero.
- `Mod` + desplazamiento con dos dedos también hace zoom.

Pon un número de dedos a 0 para desactivar ese gesto. El desplazamiento y el
pellizco con dos dedos siempre van a la app bajo el puntero.

## Tabletas de dibujo

Las tabletas gráficas funcionan en las apps que las admiten (Krita, GIMP,
Xournal++), con presión e inclinación. El lápiz cubre el monitor activo, y el
puntero lo sigue. No hay nada que configurar.

## Pantallas táctiles

Un toque actúa como un puntero sobre la ventana bajo tu dedo, en el monitor
activo. Los gestos táctiles como pellizcar para hacer zoom todavía no se
admiten.

## Apps que se adueñan del teclado

Las máquinas virtuales, los escritorios remotos y algunos juegos pueden pedir
recibir todas las teclas, incluidas las que atlaswm asigna. Mientras una ventana
así tiene el foco, los atajos de atlaswm le llegan a ella. Solo los cambios de
terminal virtual (`Ctrl+Alt+F1`…`F6`) siguen actuando. Haz clic en otra ventana
para recuperar tus atajos.
