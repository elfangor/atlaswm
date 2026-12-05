+++
title = "Dispositivos de entrada"
description = "Distribución de teclado y atajos, ajustes de ratón y touchpad, gestos del touchpad, tabletas de dibujo, pantallas táctiles y apps que se adueñan del teclado."
weight = 130

[extra]
family = "reference"
+++

Todo lo que describe esta página se configura en el bloque `input`, en el bloque
`gestures` o en tus atajos. Los ajustes de puntero y touchpad se aplican a la
sesión real; cuando atlaswm se ejecuta anidado, esos dispositivos los gestiona el
compositor anfitrión.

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
  habituales. Si se dejan vacíos, se usan las variables de entorno
  `XKB_DEFAULT_*`. Un nombre que no existe se notifica como error de
  configuración, y se mantiene la última distribución válida.
- `repeat-delay` es el tiempo, en milisegundos, que hay que mantener pulsada una
  tecla antes de que se repita; `repeat-rate` es el número de repeticiones por
  segundo.
- Los indicadores de Bloq Mayús, Bloq Num y Bloq Despl reflejan su estado.

**Los atajos se asocian a la tecla física.** `Mod+1` es la tecla con el 1 en
cualquier distribución. En azerty esa tecla escribe `&`, pero el atajo se sigue
escribiendo `Mod+1`. Con las letras ocurre lo mismo: `Mod+q` es la tecla que
escribe `q` en tu distribución. Bloq Mayús y Bloq Num nunca cambian a qué tecla
corresponde un atajo. Consulta [Atajos de teclado](@/docs/keybindings.es.md).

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
- `accel-profile` es `"adaptive"` (los movimientos rápidos llegan más lejos; es
  el valor por defecto) o `"flat"` (sin curva de aceleración, como prefieren
  muchos jugadores).
- `tap` activa o desactiva tocar para hacer clic.
- `natural-scroll` hace que el contenido siga a tus dedos, como en un teléfono.
- `dwt` desactiva el touchpad mientras escribes.
- `click-method` es `"clickfinger"` (uno, dos o tres dedos hacen clic izquierdo,
  derecho o central) o `"button-areas"` (las esquinas inferiores hacen de
  botones).

Los ajustes que omitas conservan el valor por defecto del propio dispositivo.

### Con el ratón

- Hacer clic en una ventana la enfoca.
- `Mod` + arrastrar con el botón izquierdo mueve una ventana flotante.
- `Mod` + arrastrar con el botón derecho redimensiona una ventana flotante desde
  la esquina más cercana al puntero.
- `Mod` + arrastrar con el botón derecho sobre una ventana tilada mueve los
  bordes más cercanos al puntero.
- `Mod` + rueda del ratón recorre la escalera de zoom: hacia abajo aleja y hacia
  arriba acerca.

## Gestos del touchpad

```kdl
gestures {
    pan-fingers 3
    switch-fingers 4
    zoom-fingers 3
}
```

- Deslizar `pan-fingers` dedos desplaza el plano; el contenido sigue a tus dedos.
- Deslizar `switch-fingers` dedos a izquierda o derecha cambia de plano; hacia
  arriba o hacia abajo, abre o cierra la vista general.
- Pellizcar con `zoom-fingers` dedos hace zoom alrededor del puntero.
- `Mod` + desplazamiento con dos dedos también hace zoom.

Para desactivar un gesto, pon su número de dedos a 0. El desplazamiento y el
pellizco con dos dedos siempre van a la app que está bajo el puntero.

## Tabletas de dibujo

Las tabletas gráficas funcionan en las apps que las admiten (Krita, GIMP,
Xournal++), con presión e inclinación. El área del lápiz corresponde al monitor
activo, y el puntero sigue al lápiz. No hay nada que configurar.

## Pantallas táctiles

Un toque actúa como un puntero sobre la ventana que está bajo tu dedo, en el
monitor activo. Uno o dos dedos van a la app, así que puedes desplazarte y
pellizcar para hacer zoom en ella. Con más dedos, la pantalla táctil usa los
gestos del touchpad y los mismos números de `gestures { }`: por defecto, tres
dedos desplazan el plano y pellizcan para hacer zoom; deslizar cuatro dedos a
izquierda o derecha cambia de plano, y hacia arriba o hacia abajo abre o cierra
la vista general.

## Apps que se adueñan del teclado

Las máquinas virtuales, los escritorios remotos y algunos juegos pueden pedir
recibir todas las teclas, incluidas las que atlaswm tiene asignadas. Mientras una
de esas ventanas tiene el foco, los atajos de atlaswm le llegan a ella. Solo los
cambios de terminal virtual (`Ctrl+Alt+F1`…`F6`) siguen funcionando. Haz clic en
otra ventana para recuperar tus atajos.
