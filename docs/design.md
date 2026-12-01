# Game design

## Pitch

You are a probe, sent from very far away a very long time ago. You wake up automatically when you
reach a young star system, carrying a payload: the seed of life, to be planted on a viable world.
That system is yours. It is both your tutorial and your home base.

## The probe

Deliberately not realistic. Three parts nested one inside the other, and the whole is not a
sphere: it is a drop pulled backwards, round at the nose and drawn out to a point at the tail.

1. **The structure**, outside: a hull, not a cage. Three petals run back from the round nose,
   each sweeping a little around the axis, with slits between them where the core glows through;
   behind them the tail closes into a cone around the main engine, a ring of light where they meet.
   Smaller thrusters are set in the petals and at the nose's tip. A thruster glows, and its flame
   grows, when it pushes.
2. **The core**, inside the structure: the probe's thinking heart, a smaller translucent drop that
   turns on its long axis.
3. **The payload**, at the center of the core: the seed of life, beating slowly.

## Two ways to fly

- **Structure** (the default): navigation in space, with no manual flight. The player
  right-clicks something in space (a planet, the star) and picks **Move to**: the probe flies
  itself there, as fast as it can still stop in time, and holds station near it, following it
  along its orbit. The distance it holds is fixed on arrival, so a station growing under the
  player's hands does not push the probe away. **Stop here** brings it to a halt. The view turns freely on every axis and
  rolls; the probe turns its nose where it pushes.
- **Core** (Tab): the core detaches and the player moves it by hand, locally, around the
  structure, with a simpler navigation, the one building will use. There is no inertia (it stops
  when nothing is pressed), the view turns and tilts without rolling, and the structure gives the
  reference for the view, which turns and tilts against its axes; the core moves along the view:
  forward where the camera looks, up and down as the screen shows them. It stays
  within 250 units of the structure. An orange arrow on screen always points to the structure,
  with the distance to it. Tab again, and the core flies itself back into place.

## Stations (a gameplay trial)

- **Building a station core.** Right-click empty space and pick **Build a station core here**.
  The probe stops, and for ten seconds it builds the core ahead of it and off to one side, in a
  stylized way: three lasers from around its nose flicker over a block that grows out of nothing,
  sparks where they touch, while three glowing scaffold rings turn around it and close in. Then the
  finished core is there: a pale block with two rings of light, fixed in the home system and kept
  by the server. One core is built at a time.
- **The building mode.** Right-click a station core and pick **Build on this station**. It is the
  one place with an up, the station's own: a grid of cells lies under the core, the view turns
  around a focus point without rolling. Blocks go on the faces of the blocks already there,
  a ghost showing where; a right click takes one off (never the core). Escape or Tab goes back to
  the structure.

## No up

Space has no up. Flying the structure, the view turns freely on every axis, rolls included, and
nothing on screen marks a vertical: the menu's sky rolls, the planet labels sit above the planets
as the camera sees them. The structure gives the core's view its reference, and the building
mode has the station's up, with a grid to show it.

## The false goal

Delivering the payload is the official end, reachable in about ten hours. Like the End in
Minecraft, it is optional: the real game is the sandbox around it. That means building ships block
by block, as in Avorion, and blocks with behavior (push, pull, signals, logic), as in early
StarMade.

## v0.1.0

The first slice: launch the game, pick a name (pre-filled at random) and connect to the local
galaxy server. You wake up as the probe, with a fade from black and the wake-up log, and fly
around your home system. There are no blocks, no mining and no payload delivery yet.
