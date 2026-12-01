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
from before v0.2.0 is set aside on its own (renamed `*.old-<time>.json`): the galaxy starts over.

## Controls

Flying the structure (there is no manual flight):

| Input | Action |
|---|---|
| Right click on a planet or the star | menu: **Go into orbit around** it (the drive carries the probe there and drops it on a circular orbit half a radius up), **Go into low orbit around** it (15 km above its highest ground, where its relief streams in), or **Stop here** |
| Left drag | turn the view, on its own axes: there is no fixed up |
| A / E on AZERTY (Q / E on QWERTY) | roll the view |
| Wheel | camera distance |
| Escape | close the menu |
| Tab | detach the core |

Right-click menu, flying the structure:

| On | Entries |
|---|---|
| a planet or the star | Go into orbit around it; a planet with ground: Go into low orbit around it |
| a station core | Move to, Build on this station |
| empty space | Build a station core here (ten seconds of construction) |
| anything, while travelling | Stop here |

Building mode (on a station):

| Input | Action |
|---|---|
| Left click | place a block on the face pointed at (the ghost shows where) |
| Right click | take the pointed block off (not the core) |
| Right drag | turn the view |
| Z, S, Q, D (W, S, A, D) | move the focus across the station's floor |
| Space or R / Ctrl, C or F | move the focus up / down the station's up |
| Wheel | camera distance |
| Escape or Tab | leave the building mode |

Flying the core (around the structure; an orange arrow on screen always points to the structure):

| Input | Action |
|---|---|
| Z, S, Q, D on AZERTY (W, S, A, D on QWERTY), or arrows | forward (where the view looks), back, left, right |
| Space or R / Ctrl, C or F | up / down, as the screen shows them |
| Shift | three times faster |
| Left drag | turn and tilt the view (no roll) |
| Wheel | camera distance |
| Tab | send the core back into the structure |

## Tests and checks

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

The same three run in CI on every push to `main` (`.github/workflows/ci.yml`).

## Testing without a keyboard

- `mmo-client --connect` presses WAKE UP at once, with the random name.
- `mmo-client --capture shot.png` connects, waits 9 seconds in the game, saves a screenshot and
  quits. That is how a change can be checked by eye without anyone at the controls.
- `--in-core` with `--capture`: the core is detached two seconds in, and the picture is the core's
  view.
- `--scenario lasers` with `--capture`: a station core is being built when the picture is taken.
- `--scenario build` with `--capture`: a station with a few blocks, seen in the building mode.
- `--scenario grow` with `--capture`: the probe moves to a station, which then grows by 32
  blocks; the distance between them is printed before and after, and must not change.
- A capture opens its window off every screen and without the focus, so it never shows up over
  what you are doing.
- `--scenario orbit` with `--capture`: the probe is put on a circular orbit around the viable
  world, half a radius up; its altitude is printed at 2 s and near 9 s, and must hold.
- `--scenario low-orbit` with `--capture`: the same, 15 km above the viable world's highest
  ground, looking ahead at the horizon; the altitude above the ground and the number of chunks
  of ground on screen are printed.
- `--travel` with `--capture`: the probe is sent to the nearest body two seconds in, as "Move to"
  would.
