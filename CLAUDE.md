# Project MMO

A space MMO in our own universe, a "small Star Citizen" or "small EVE Online": real sizes, real
distances, real gravity, the cosmos to be generated as in No Man's Sky. The player is a person,
an explorer leaving Everlasting Encounter, humanity's first giant station, to look for a way out
of the Big Rip. Multiplayer, one server per galaxy. Rust everywhere it fits: a Bevy 0.19 client, a
tokio server and a shared protocol crate. The details live in `docs/` (start at `docs/README.md`).
The project will be renamed (probably "Big Rip").

## Standing decisions (from the user)

- 2026-12-05: Work on `dev`, push it (CI runs), ask the user once CI is green, then deploy by
  merging `dev` into `main` (the global `~/.claude/CLAUDE.md` cycle; docs/deploy.md#branches).

- 2026-12-01: The pivot. A "small Star Citizen" or "small EVE Online", a big game designed by the
  user and built by Claude. The probe and all its lore are dropped completely; the player is a
  person (third-person view). The probe-era decisions (probe, payload, home systems, core mode,
  no manual flight, no up) no longer hold; see git history before v0.4.0 for them.
- 2026-12-01: The lore. The Big Rip has been proven, beyond appeal, to be right, inevitable and
  near: everything will be torn apart. The year is 2144. The player is one of the explorers,
  investigators and scientists sent on open-ended missions to look anywhere in the cosmos, to the
  far end of everything if need be, for solutions nobody can find. The character was trained, but
  is above all extremely gifted; they joined the station three months ago and must now leave for
  good. "Big Rip" is probably the game's name.
- 2026-12-01: Every player first arrives at the same place: Everlasting Encounter (French:
  Éternelle Rencontre), humanity's first giant station, this far out, at the Sun–Earth L2 point
  where JWST flew; the arrival and departure point, for a long time to come, of every explorer.
  It has gravity: nobody floats at the start.
- 2026-12-01: Aboard, it is "night": the deck looks out at the Milky Way, from a real sky map
  (CC0 or free), always oriented as the real sky is.
- 2026-12-01: The player can move at once on arrival. A message, "Rejoignez votre vaisseau sur le
  spatioport", fades out quickly; a quest is added to the journal, with a very discreet "Une quête
  a été ajoutée" by the journal's button. Clear directions lead to the ship in under two minutes
  of walking or running.
- 2026-12-01: Classic controls (ZQSD etc.). The ship's control comes next.
- 2026-12-01: Graphics stay basic for now; making the game beautiful comes in later increments.
  Test assets are CC0 (or free, credited in `crates/client/assets/CREDITS.md`).
- 2026-12-01: "Ultra ambitious": real sizes, real distances, realistic gravity, procedural
  generation like No Man's Sky to come. Speeds are cheated (fast) in the first iterations; warp
  travel and the rest come later. As the universe is shared there is no time warp: one universe
  clock (see `docs/roadmap.md`).
- 2026-11-30: Tests run discreetly: a capture's window opens off-screen and without the focus.
- 2026-11-25: Whatever can sensibly be written in Rust is written in Rust.
- 2026-11-25: One server instance is one galaxy. Galaxies will be linked, so a player must be able
  to move from one server to another.
- 2026-11-25: The game must be playable with `./scripts/run-release.ps1`, or
  `./scripts/run-release.sh` on Linux (it builds, starts a local server and opens the game).
- 2026-12-03: Online at https://primo-ideas.xyz/project-mmo/ (the browser build, its server on the
  same machine behind Apache), deployed by GitHub Actions on every push to `main`: the user has
  only a phone, no other machine (docs/deploy.md). The goya.support plan of 2026-12-02 was dropped.
- 2026-12-04: The game is not offered on phones and tablets: the page says so and loads nothing
  more. (Touch controls were tried on 2026-12-03 and taken out; see git history.)
- The user writes in French; the game's texts are in French.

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
v0.4.0: the pivot. The probe and its lore are gone; the player is a person aboard Everlasting
Encounter (Éternelle Rencontre in French), the station at the Sun–Earth L2 point, in our real solar
system (the Sun and eight planets on their J2000 orbits, the universe clock starting in 2144). A
third-person character (a CC0 test model) walks and runs on the deck under artificial gravity,
ZQSD; the deck faces away from the Sun, under the real Milky Way (NASA's star map, oriented
exactly); on arrival a brief message and a journal quest lead along glowing chevrons to the
player's ship on the spaceport, about 100 m away; the server keeps where each player stands and
the quests they have done. v0.5.0: the station twice as large and better looking (a cabin with
bed and desk, the promenade with trees, benches and kiosks under a glass roof, the boarding
gallery, a 132 m spaceport with four ships, lofted hulls, and the giant station outside: habitat
rings, lit spires, solar arrays); glitches fixed (walls flickering at their foot, holes over
doorways, the Sun lighting the deck from beneath, the camera going through ceilings, the marker
over the HUD and the arrival message). Then the web: the server and the game speak WebSocket,
the client builds for wasm (WebGL2), and the game is online at https://primo-ideas.xyz/project-mmo/,
deployed by GitHub Actions on every push to `main`. The menu and the HUD fit narrow windows; on a
phone or a tablet the page says the game is played on a computer.

Next: the ship's control (the user's next step); the project's name (probably "Big Rip").
