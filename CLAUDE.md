# Project MMO

A "Minecraft in space": a block-building space sandbox inspired by Avorion and StarMade,
multiplayer, with one server per galaxy. Rust everywhere it fits: a Bevy 0.19 client, a tokio
server and a shared protocol crate. The details live in `docs/` (start at `docs/README.md`).

## Standing decisions (from the user)

- 2026-11-25: The player starts as a probe (a futuristic Voyager), sent from very far away, which
  wakes up in a home system of its own to plant its life payload on a viable world. That system is
  the tutorial and the base. The distance to other players is what protects new players.
- 2026-11-25: The goal is a "false goal". Delivering the payload (about 10 h) is the official end,
  but it is optional. The real game is the sandbox: ship building as in Avorion, and dynamic blocks
  as in StarMade (push, pull, signals, logic).
- 2026-11-25: The probe is not realistic. It is three nested parts: outside, the structure (frame
  and thrusters); inside it, the thinking core; at the core's center, the payload. The whole is not
  a sphere: it looks pulled backwards (a drop, round at the nose, drawn out to the tail).
- 2026-11-30: The structure must not look like a cage.
- 2026-12-01: The probe's design was redone from scratch, keeping the three components: a faceted,
  crystal-cut comet (prow, needle tail with drive halos, crescent wings, fins; a gem core with
  orbiting shards; the seed payload at its heart).
- 2026-11-30: Moving the core must be intuitive, up and down above all: it moves along the view.
- 2026-11-25: The player can switch to core mode: the core detaches and is flown alone, with a
  different, simpler navigation, used among other things for building.
- 2026-11-30: No manual flight in space: the player right-clicks something clickable (a body in
  space) and picks "Move to". Manual movement is only for the detached core, locally around the
  structure, and an arrow must always show where the structure is.
- 2026-11-30: Gameplay trial: the player can build a "station core", which takes a while, with
  stylized lasers. Interacting with it opens the station's building mode.
- 2026-11-30: Tests run discreetly: a capture's window opens off-screen and without the focus.
- 2026-11-25: The player must never be able to tell where up is, except in the building mode to come.
  Core mode takes the structure's up as its reference.
- 2026-12-01: "Ultra ambitious", close to No Man's Sky: realistic gravity (orbits around bodies)
  and realistic sizes. As the universe is shared there is no time warp: real Newtonian gravity
  near bodies, a non-Newtonian drive between them, one universe clock (see `docs/roadmap.md`).
- 2026-11-25: Whatever can sensibly be written in Rust is written in Rust.
- 2026-11-25: One server instance is one galaxy. Galaxies will be linked, so a player must be able
  to move from one server to another.
- 2026-11-25: The game must be playable with `./scripts/run-release.ps1`, or `./scripts/run-release.sh` on
  Linux (it builds, starts a local server and opens the game).

## Status

v0.1.0: a menu with a random name and a connect button; a local server; the probe wakes up (fade
from black, and the wake-up log on the first arrival); flight in a procedural home system; the
server saves the probe's position. v0.1.1: the probe redrawn as frame, core and payload; a free
view with roll and no fixed up. v0.1.2: the probe shaped as a drop pulled backwards; core mode (Tab). v0.1.3: navigation by
right-click "Move to" with an autopilot, no manual flight of the structure; the core moved by
hand around the structure, with an arrow on screen pointing to it. v0.1.4: the core moves along
the view (up and down as on screen); the structure is a hull of three petals, no longer a cage.
v0.1.5: station cores built with lasers, and a building mode on them (blocks placed and taken
off, kept by the server). v0.1.6: fix, the probe no longer backs away from a station it holds
near while blocks are placed. v0.1.7: the probe redesigned from scratch as a crystal-cut comet.
v0.2.0: real scale and gravity (roadmap phase 1): SI units, systems at real size, Kepler orbits on
a universe clock kept by the server, the probe falling freely under every body's gravity, the
drive and orbit insertion ("Go into orbit around"), its predicted orbit drawn, stations on
orbits, a floating origin. Old saves are set aside. v0.3.0: planets you can approach (roadmap
phase 2): ground from each planet's seed on a cube-sphere, streamed in chunks with levels of
detail, seas, biomes and snow on the viable world; atmospheres drawn by a shader; "Go into low
orbit around", 15 km above the highest ground; the probe collides with the relief.

Next: the user's pivot (character in a future ISS, the project renamed), after they test v0.3.0.
