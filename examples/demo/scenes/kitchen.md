---
title: La cocina
image: kitchen.jpg
exits:
  up:
    to: start
    aliases: [escalera, escaleras]
  north: hallway
  east:
    to: cellar
    when: cellar_open
    otherwise: La puerta del sótano está cerrada con llave.
objects: [cellar-door, rusty-key]
---

Hace frío. Los platos llevan años apilados en el fregadero.

Al este hay una puerta de madera hinchada. Al norte sigue el pasillo, y una
escalera sube al dormitorio.
