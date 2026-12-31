---
title: El pasillo
image: hallway.jpg
exits:
  south: kitchen
  north:
    to: street
    aliases: [puerta]
    when: clock_running
    otherwise: La puerta de la calle no se mueve. Donde debería estar la cerradura hay un engranaje parado.
objects:
  clock: [look, use, wind]
  street-door: [look, open, use]
---

Un pasillo largo, con papel pintado de flores. Al norte, al fondo, está la
puerta de la calle. Al sur queda la cocina.

## look clock

Es tan alto como tú. En la caja, junto al péndulo, hay un hueco cuadrado.

## look street-door

En lugar de cerradura tiene un engranaje, y de él sale un cable que recorre la
pared hasta el reloj.
