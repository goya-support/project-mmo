# Deployment

The game is online at **https://goya.support/project-mmo/**: the browser build (wasm, WebGL2) and
its galaxy server, on the same machine as star-racer, set up the same way (see
`../star-racer/docs/deploy.md`). Asked for by the user on 2026-12-02: "deploy sur le modèle de
../star-racer [...] vers goya.support, on accède au wasm sur goya.support/project-mmo".

## On the machine

Set up once by `deploy/setup.sh` (run as root; idempotent, `--dry-run` says what it would do):

```text
project-mmo user, /home/project-mmo            the server's home; the galaxy's save in data/
/home/project-mmo/mmo-server                   the server (a static musl binary)
/etc/systemd/system/project-mmo.service        on 127.0.0.1:8082 only (star-racer has 8081)
/var/www/html/project-mmo/                     the page, the bindings, the module
/etc/apache2/project-mmo.conf                  /project-mmo/ws carried to 8082, the files served
000-default-le-ssl.conf                        one Include line, after star-racer's and before
                                               the site's own proxy (whose ProxyPass / would
                                               otherwise take /project-mmo)
```

The virtual host was backed up beside itself before the Include was added
(`000-default-le-ssl.conf.before-project-mmo.<date>`), and Apache's configuration tested before
the reload.

### On another machine (primo-ideas.xyz)

`deploy/deploy.sh` takes any host: the address it checks is `https://<host>/project-mmo/`. Only
`setup.sh` knew goya.support's virtual host; it now takes `VHOST=` (the TLS virtual host to add
the Include to) and `PORT=` (8082 by default), and when goya.support's file is missing it uses the
one enabled site listening on 443. It refuses a port already taken.

```bash
scp deploy/setup.sh root@primo-ideas.xyz:/tmp/
ssh root@primo-ideas.xyz 'sh /tmp/setup.sh --dry-run'   # read what it would do
ssh root@primo-ideas.xyz 'sh /tmp/setup.sh'
./deploy/deploy.sh --server root@primo-ideas.xyz
```

### From GitHub (no machine needed)

`.github/workflows/deploy.yml` builds everything on GitHub's runners and deploys with
`deploy/deploy.sh --skip-build --setup`: the machine is set up on the first run (setup.sh is
idempotent), then the build installed and checked. It runs on every push to `main`, or by hand
(Actions, Deploy, Run workflow). It needs:

- the secret `DEPLOY_SSH_KEY` (Settings, Secrets and variables, Actions): a private SSH key whose
  public half is in `/root/.ssh/authorized_keys` on the machine;
- optionally the variable `DEPLOY_SERVER` (same page, Variables tab), `root@primo-ideas.xyz` when
  unset.

## Deploying

```bash
./deploy/deploy.sh --server root@goya.support
```

It builds the server for `x86_64-unknown-linux-musl` (linked by rust-lld, `.cargo/config.toml`) and
the client for `wasm32-unknown-unknown` with the `web` profile (size first: one codegen unit, fat
LTO, about 13 minutes from cold), makes the JavaScript bindings with `wasm-bindgen` (the version of
`Cargo.lock`), shrinks the module with `wasm-opt` (35 MB down to 29 MB), uploads, and runs
`deploy/install.sh` as root on the machine. That replaces the server binary and the web directory
and restarts the service, nothing else: the galaxy's save is kept. Then it fetches the page, the
module (it must be served as `application/wasm`) and `/project-mmo/ws` back.

`--skip-build` uploads what was built last time; `--build-only` builds and packs without uploading.

## The network

The server speaks WebSocket only (one JSON message per text frame), to the browser and the native
game alike. Deployed, it listens on the loopback, and Apache carries
`wss://goya.support/project-mmo/ws` to it. A page finds its server beside itself
(`wss://<host>/<its directory>/ws`); served from `localhost` it uses `ws://127.0.0.1:7777/ws`, and
`?server=` in its address overrides both. The native game speaks plain `ws://` only for now, so it
plays on a local server.

## Day to day

```sh
systemctl status project-mmo
journalctl -u project-mmo -f
```
