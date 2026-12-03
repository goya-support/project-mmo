# Architecture

Everything is Rust, in one Cargo workspace:

| Crate | Path | Role |
|---|---|---|
| `mmo-protocol` | `crates/protocol` | Messages between client and server, the orbital mechanics (`orbit.rs`), the procedural generation (`procgen.rs`) and the planets' ground (`terrain.rs`) both sides share. Depends on neither Bevy nor tokio. |
| `mmo-server` | `crates/server` | The galaxy server, on **tokio**. One process is one galaxy. |
| `mmo-client` | `crates/client` | The game, on **Bevy 0.19**. |

## Protocol (v0.4, version 5)

WebSocket, one JSON object per text frame (`encode`/`decode` in `mmo-protocol`), for the browser
and the native game alike (see [deploy.md](deploy.md#the-network)). JSON was chosen so the
messages stay readable while they change every week; it will move to a binary encoding once they
settle.
`PROTOCOL_VERSION` is checked at the handshake.

1. Client → `Hello { protocol, name }`
2. Server → `Welcome { player_id, galaxy, system, universe_time, place, quests_done, players }` or
   `Rejected { reason }`. `system` is the solar system (`mmo_protocol::sol::sol()`); `place` is
   where the player last stood aboard (none on a first arrival).
3. Client → `Moved { place }` about once a second while the player moves (`Place`: metres in the
   station's frame, and a heading), `QuestDone { quest }` when a quest is done.
4. Server → `Transfer { address, galaxy_id, ticket }` is reserved for moving a player to another
   galaxy (not sent yet, see [galaxies.md](galaxies.md)).

The client is still trusted for its own movement, and the server only records places. The server
will take authority over movement once there is something worth cheating for.

## Real scale and gravity

See [roadmap.md](roadmap.md) for why. In short:

- **Units are SI**, everywhere: metres, seconds, kilograms.
- **Our solar system** (`sol.rs`): the Sun and the eight planets at their real sizes, masses and
  days, on their J2000 mean elements, carried to the start of the universe clock (2144). The game's
  frame is the ecliptic: x toward the vernal equinox, y toward the ecliptic's north pole.
- **One clock.** The server's `Galaxy` keeps an epoch; the universe time is the seconds since. The
  client reads it in the `Welcome` and runs on from there (`Session::universe_time`).
- **On rails, the same everywhere.** Planets follow Kepler orbits (`orbit::Elements`), propagated
  with universal variables (`orbit::propagate`, any conic). The station sits at the Sun–Earth L2
  point (the Earth's distance from the Sun times one plus the cube root of a third of their mass
  ratio), 700,000 km toward the ecliptic's north, going round the Sun with the Earth.
- **Floating origin.** True places are `WorldPos` (`f64`, metres from the Sun); each frame the
  thing the camera looks at (the station) is rendered at zero and everything else around it
  (`space::place_around_origin`). The camera's reversed-Z infinite projection keeps depth precise.
- The procedural home systems (`procgen.rs`) and the planets' ground (`terrain.rs`) stay, for the
  cosmos to generate.

## Server

- `main.rs`: options (`--port`, `--galaxy-id`, `--seed`, `--data`), the listener, one tokio task per
  connection, and a saver task (every 5 s when something changed, and on Ctrl+C).
- `galaxy.rs`: the galaxy's clock (its epoch) and its players, keyed by name: where each stands
  aboard the station (`Place`, in the station's frame) and the quests they have done. Saved to
  `data/<galaxy id>.json` (written to a side file, then renamed over the old one). The solar
  system is not saved: it is the same for everyone. The file carries a format number; a file of
  an older format is set aside (renamed) and the galaxy starts over.

## Client

- `main.rs`: the app, the `Screen` state (`Menu`, `Playing`), the `Session` resource, and the
  font (DejaVu Sans, for the accents French needs).
- `net.rs`: the WebSocket to the server. Natively, a thread holds it and trades messages with the
  game through channels; in the browser, the page's `WebSocket` calls back into a queue. No frame
  ever waits on the network.
- `menu.rs`: the name field (pre-filled at random), the button to come aboard, and the reading of
  server messages on every screen.
- `sky.rs` and `milkyway.wgsl`: the camera (HDR, bloom, no tone mapping) and the sky: NASA's map
  of the Milky Way and its stars (J2000 equatorial, plate carrée) on a sphere that follows the
  camera; the shader turns each view direction from the game's ecliptic frame into right
  ascension and declination, so the sky lies exactly as the real one.
- `space.rs`: real-scale space: `WorldPos`/`WorldVel`, the floating origin and its `Focus`, bodies
  on `Rails` (planets, and the station), `Gravity` sources, the frame's order (`Step`), and how
  distances, speeds and durations are written (kept for the ship's flight).
- `system.rs`: the Sun, the planets on their Kepler orbits, turning in their own day, and the
  Sun's light (a directional light aimed from it at what the camera looks at, casting shadows
  within 400 m: the station's hull keeps the Sun off its deck).
- `terrain.rs`: the planets' ground, streamed. Each planet is a cube blown up into a sphere, each
  face a quadtree of chunks (32 quads a side) that split near the camera and merge far from it,
  down to vertices about 12 m apart. Chunks are built on the async task pool from
  `mmo_protocol::terrain`, shown once built (a chunk stays until its four children are all
  ready, so there is never a hole), coloured per vertex, skirted against cracks, and placed in 64
  bits from the planet's turning frame.
- `atmosphere.rs` and `atmosphere.wgsl`: each planet's air, a material whose shader follows the
  view ray through a shell of exponentially thinning air (single scattering, 12 steps, measured
  from the ray's nearest point to the centre so it stays precise from AUs away). Two shells: the
  outer one drawn while the camera is outside the air, the inner one (inside out) while within.
- `station/`: Everlasting Encounter.
  - `deck.rs`: the walkable deck, a grid of 2 m cells. Rooms (`ROOMS`: cabin, corridor,
    promenade, boarding gallery, spaceport), each with its ceiling, its roof (solid or glass) and
    its style; the control tower carved out of the spaceport; the force field at its mouth; the
    props (`props()`) and the ships on their pads (`PADS`). `Deck::walkable` keeps a body on the
    deck and clear of what stands on it, `Deck::on_deck` and `Deck::room_at` keep the camera
    inside a room, `Deck::path` finds the way (breadth first, round obstacles) that the glowing
    chevrons mark.
  - `build.rs`: the insides as two meshes, one painted (lit, coloured per vertex), one glowing
    (unlit, for the bloom): floors in each room's style (planks, plates, tiles, the hangar's lanes
    and pads), panelled walls with a baseboard standing off them (no flicker) and a band of
    light, walls continued over doorways into lower rooms, ceilings with light panels, glass
    roofs in a lattice of beams, the props (planters with trees, benches, kiosks, the map's
    pillar, containers, the cabin's bed and desk).
  - `ship.rs`: ships lofted through rounded cross-sections (smooth normals), with wings, fins,
    nacelles, legs, a ramp, glowing engines: the player's explorer, haulers, a shuttle.
  - `outside.rs`: what is seen of the giant station from its deck: the hull the deck is set in,
    two habitat rings over a kilometre across (turning slowly), spires lit window by window,
    solar arrays.
  - `mod.rs`: the station on rails at the L2 point, turned each frame so its up points away from
    the Sun; its materials, its lights (spread over each room, off the roofs' beams), the guide
    chevrons, the boarding ring, the force field.
- `player.rs`: the player: a child of the station, in its frame; walking (2.6 m/s) and running
  (8 m/s) with ZQSD (physical keys, so WASD on QWERTY), jumping, gravity along the station's down,
  collisions axis by axis so walls slide; the third-person camera (mouse look while the cursor is
  held, pulled in so it stays inside a room, under its ceiling); the model (Quaternius' CC0 "Man", embedded in the
  binary) and its idle, walk, run and jump animations; where they stand, sent about once a second.
- `journal.rs`: the quests: the first, "Rejoindre votre vaisseau", done at the foot of the ship's
  ramp and told to the server.
- `hud.rs`: the fade from black, who and where, the objective's message, the journal (button,
  notice, panel), the quest's marker on screen with its distance, the controls.
- `touch.rs`: playing on a phone: a stick under the left thumb (walk, run past its ring), the
  right thumb turning the view, a jump button; the buttons of the interface keep their taps. It
  reads the fingers before `player.rs` walks and looks.
- `capture.rs`: `--capture` and its scenarios.

Assets (`crates/client/assets/`, embedded in the binary): the sky's map, the character, the font;
their sources and licences are in `CREDITS.md` there.

Everything spawned for a session carries `InGame` and is removed when the session ends.
