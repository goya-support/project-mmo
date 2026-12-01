# Architecture

Everything is Rust, in one Cargo workspace:

| Crate | Path | Role |
|---|---|---|
| `mmo-protocol` | `crates/protocol` | Messages between client and server, the orbital mechanics (`orbit.rs`), the procedural generation (`procgen.rs`) and the planets' ground (`terrain.rs`) both sides share. Depends on neither Bevy nor tokio. |
| `mmo-server` | `crates/server` | The galaxy server, on **tokio**. One process is one galaxy. |
| `mmo-client` | `crates/client` | The game, on **Bevy 0.19**. |

## Protocol (v0.2)

TCP, one JSON object per line (`encode`/`decode` in `mmo-protocol`). JSON was chosen so the messages
stay readable while they change every week; it will move to a binary encoding once they settle.
`PROTOCOL_VERSION` is checked at the handshake.

1. Client → `Hello { protocol, name }`
2. Server → `Welcome { player_id, galaxy, home, universe_time, probe_state, probe_time, probe_rotation, first_arrival, probes_in_galaxy, stations }` or `Rejected { reason }`
3. Client → `ProbeState { state, time, rotation }` ten times a second (position and velocity around
   the star, in metres and m/s, at universe time `time`), and `IntroSeen` once the wake-up log is over.
   `StationBuilt { id, orbit, rotation }` (a `StationOrbit`: parent body, state, epoch) when a station core is finished (the client picks the
   id), `PlaceBlock { station, cell }` and `RemoveBlock { station, cell }` while building.
   `Welcome` carries the player's stations back.
4. Server → `Transfer { address, galaxy_id, ticket }` is reserved for moving a player to another galaxy (not sent yet, see [galaxies.md](galaxies.md)).

In v0.2 the client is still trusted for its own movement, and the server only records positions. The
server will take authority over movement once there is something worth cheating for.

## Real scale and gravity (v0.2)

See [roadmap.md](roadmap.md) for why. In short:

- **Units are SI**, everywhere: metres, seconds, kilograms. Systems are generated at real scale
  (stars of 0.75 to 1.3 solar masses, planets of real sizes and densities, orbits in astronomical
  units, the viable world on the star's habitable distance).
- **One clock.** The server's `Galaxy` keeps an epoch; the universe time is the seconds since. The
  client reads it in the `Welcome` and runs on from there (`Session::universe_time`).
- **On rails, the same everywhere.** Planets follow Kepler orbits (`orbit::Elements`), propagated
  with universal variables (`orbit::propagate`, any conic). Stations are on orbits of their own
  around a planet or the star (`StationOrbit`), computed the same way.
- **The probe falls freely**: the client integrates the pull of every body (semi-implicit Euler
  each frame). Saved and sent as a state at a time, it is carried along its orbit with patched
  conics (`StarSystem::coast`) when the player comes back.
- **The drive** is not Newtonian: it covers a share of the distance left each second (faster than
  light at full stretch), and on arrival sets a circular orbit around the planet or the star.
- **Floating origin.** True places are `WorldPos` (`f64`, metres from the star); each frame the
  thing the camera looks at is rendered at zero and everything else around it
  (`space::place_around_origin`). The camera's reversed-Z infinite projection keeps depth precise.

## Server

- `main.rs`: options (`--port`, `--galaxy-id`, `--seed`, `--data`), the listener, one tokio task per
  connection, and a saver task (every 5 s when something changed, and on Ctrl+C).
- `galaxy.rs`: the galaxy's clock (its epoch) and its state, keyed by probe name: home system
  index, last orbital state and rotation, whether the wake-up log was seen, and the stations it built with their blocks. Saved to `data/<galaxy id>.json` (written to a side
  file, then renamed over the old one). Systems are not saved: the seed regenerates them. The file
  carries a format number; a file of an older format is set aside (renamed) and the galaxy starts
  over.

## Client

- `main.rs`: the app, the `Screen` state (`Menu`, `Playing`) and the `Session` resource.
- `net.rs`: the connection on two threads (one reads, one writes) that exchange with the game
  through channels, so no frame ever waits on the network.
- `menu.rs`: the name field (pre-filled at random), the connect button, and the reading of server
  messages on every screen.
- `sky.rs`: the camera (HDR, bloom, no tone mapping) and the star field that follows it.
- `space.rs`: real-scale space: `WorldPos`/`WorldVel`, the floating origin and its `Focus`, bodies
  on `Rails`, `Gravity` sources, the frame's order (`Step`), and how distances, speeds and
  durations are written.
- `system.rs`: the star, the planets on their Kepler orbits (traced), turning in their own day,
  and the star's light (a directional light aimed from the star at what the camera looks at).
- `terrain.rs`: the planets' ground, streamed. Each planet is a cube blown up into a sphere, each
  face a quadtree of chunks (32 quads a side) that split near the camera and merge far from it,
  down to vertices about 12 m apart. Chunks are built on the async task pool from
  `mmo_protocol::terrain`, shown once built (a chunk stays until its four children are all
  ready, so there is never a hole), coloured per vertex (seas, beaches, forests and steppes,
  rock, snow), skirted against cracks, and placed in 64 bits from the planet's turning frame.
  `Ground` on a planet is what the probe collides with and what the HUD's altitude is above.
- `atmosphere.rs` and `atmosphere.wgsl`: each planet's air, a material whose shader follows the
  view ray through a shell of exponentially thinning air (single scattering, 12 steps, measured
  from the ray's nearest point to the centre so it stays precise from AUs away). Two shells: the
  outer one drawn while the camera is outside the air, the inner one (inside out) while within.
- `trace.rs`: the probe's predicted orbit around the body whose gravity rules, drawn in orange
  (closed or escaping), hidden while the drive carries it.
- `probe.rs`: the probe (structure with thrusters, core, payload), its fall under gravity, the drive toward
  the `Destination` and the orbit insertion, the views (`Piloting::Structure`: free, no fixed up; `Piloting::Core`: the core
  detached and moved by hand, the structure as reference), collisions, and the position reports.
  The core is its own entity, carried by the structure while docked.
- `navigation.rs`: what can be clicked in space (`Clickable`), what is under the cursor
  (a ray against each body's sphere, widened for far ones), the right-click menu, and the
  `Destination` it sets.
- `station.rs`: station cores (the laser construction, the finished core, its blocks) and the
  building mode (its view, the grid, aiming at a face with a ray against each block's box, placing
  and removing blocks, all sent to the server).
- `shapes.rs`: faceted meshes the primitives lack: crystals (a ring of corners closed by two
  points), blades (a diamond section swept along a path), Bézier paths, each face flat-shaded.
- `hud.rs`: the fade from black, the wake-up log of a first arrival, readouts, planet labels.

Everything spawned for a session carries `InGame` and is removed when the session ends.
