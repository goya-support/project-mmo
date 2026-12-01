# Roadmap

The aim (the user's word, 2026-12-01): "ultra ambitious", close to No Man's Sky, with realistic
gravity (orbits around bodies) and realistic sizes.

## The one choice that shapes everything: no time warp

A single-player game can warp time to make a months-long transfer orbit take a minute. A shared
universe cannot: every player lives on the same clock. So, as in Elite Dangerous:

- **Near bodies, real Newtonian gravity.** The probe falls, orbits, escapes. An orbit is not an
  animation: once in it, nothing but gravity keeps it there.
- **Between bodies, a drive.** "Move to" engages a drive that is not Newtonian (faster than light
  at full stretch, slowing as the target nears), and drops the probe into orbit on arrival.
- **One clock.** The server gives the universe time; planets follow their Kepler orbits on it, so
  every client sees every planet at the same place.

## Phases

1. **Real scale and gravity in space** (v0.2.0, done). Stars, planets and orbits at real sizes and
   distances (astronomical units, kilometres), positions in 64-bit floats with a floating origin,
   Kepler orbits on the universe clock, the probe under the gravity of every body, the drive and
   orbit insertion, the predicted orbit drawn, stations on orbits of their own.
2. **Planets you can approach** (v0.3.0, done). Terrain generated from the seed on a cube-sphere
   with levels of detail, streamed in chunks as the probe nears; atmospheres seen from space;
   a low orbit just above the highest ground.
3. **Landing.** Flight through an atmosphere, the surface at walking scale, the probe set down.
4. **Moons, belts, more bodies**, and the server taking authority over movement.

## Since the pivot (v0.4.0)

The player is a person aboard Everlasting Encounter, in our real solar system. Phases 1 and 2 above
carry over (real scale, gravity, planets with ground and air). Next, in the user's order:

1. **The ship's control**: boarding the ship, leaving the spaceport, flying in real space (speeds
   cheated at first).
2. Then warp travel, landing, and a cosmos generated beyond the solar system.
