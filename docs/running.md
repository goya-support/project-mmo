# Building and running

Requires Rust (edition 2024). On Linux, Bevy also needs the system packages listed in the CI
workflow.

```bash
./scripts/run-release.sh       # Linux, macOS
```

```powershell
./scripts/run-release.ps1      # Windows
```

This builds the workspace in release, starts a galaxy server on port 7777 if none is listening
(its output goes to `target/server.log`), and opens the game. Closing the game stops the server
it started. `--skip-build` (`-SkipBuild` in PowerShell) plays the existing build; `--clients 2`
(`-Clients 2`) opens two windows on the same galaxy.

By hand:

```powershell
cargo run --release -p mmo-server -- --port 7777 --galaxy-id galaxy-0 --seed 1234
cargo run --release -p mmo-client -- --server 127.0.0.1:7777
```

The galaxy is saved in `data/<galaxy id>.json`. Delete that file to start the galaxy over. A file
from before v0.4.0 is set aside on its own (renamed `*.old-<time>.json`): the galaxy starts over.

## In the browser

The game also runs in the browser (WebGL2): online at https://primo-ideas.xyz/project-mmo/, or
locally from the deployment's build (`./deploy/deploy.sh --build-only`, then serve
`target/deploy/web` over HTTP with a server running on 7777; a page served from `localhost` plays
on `ws://127.0.0.1:7777/ws`). See [deploy.md](deploy.md).

## Controls

Aboard the station:

| Input | Action |
|---|---|
| Z, Q, S, D on AZERTY (W, A, S, D on QWERTY), or arrows | walk (relative to where the view looks) |
| Shift | run |
| Space | jump |
| Left click in the game | the mouse turns the view (the cursor is held) |
| Escape | give the cursor back |
| Right drag | turn the view without holding the cursor |
| Wheel | camera distance |
| J, or the Journal button | open or close the journal |

On a phone or a tablet, in the browser (landscape is the more comfortable):

| Touch | Action |
|---|---|
| A finger on the left half, slid | a stick where it lands: walk where it slides, run past its ring |
| A finger on the right half, slid | turn the view |
| The round Sauter button | jump |
| The Journal button | open or close the journal |
| Au hasard | another name (the name field cannot be typed into on a phone yet) |

The touch controls show at the first touch, or from the start on a device whose main pointer is a
finger (`pointer: coarse`). The page keeps the browser from zooming or scrolling under the fingers.

## Tests and checks

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

The same three run in CI on every push to `main` (`.github/workflows/ci.yml`).

## Testing without a keyboard

- `mmo-client --connect` presses EMBARQUER at once, with the random name.
- `mmo-client --capture shot.png` connects, waits 9 seconds in the game, saves a screenshot and
  quits. That is how a change can be checked by eye without anyone at the controls. A capture
  opens its window off every screen and without the focus, so it never shows up over what you are
  doing.
- `--scenario arrival` with `--capture`: the picture at 1.6 s, with the objective's message and
  the journal's notice.
- `--scenario port`: at the spaceport's entrance, looking at the ship.
- `--scenario sky`: the view tilted up at the night sky.
- `--scenario journal`: the journal open.
- `--scenario board`: the player runs the guided way from the arrival point to the ship; the time
  it took and the quest's completion are printed (about 18 s).
- `--scenario at:x,z,yaw,pitch,distance`: the player placed at `(x, z)` on the deck (metres),
  facing `yaw`, the view tilted by `pitch` at `distance` metres: any spot, for a picture.
