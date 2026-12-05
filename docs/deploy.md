# Deployment

The game is online at **https://primo-ideas.xyz/project-mmo/**: the browser build (wasm, WebGL2)
and its galaxy server, on the machine that serves primo-ideas.xyz (a Scaleway instance, Ubuntu,
Apache). It is deployed by GitHub Actions on every push to `main`: the user has no other machine
than a phone (2026-12-03). The first plan, goya.support beside star-racer (2026-12-02), was never
installed; the scripts still know its layout.

## Branches

Work goes on `dev`; every push to `dev` runs CI (`.github/workflows/ci.yml`) and deploys nothing.
Once CI is green and the user approves, `dev` is merged into `main`, and that push deploys.

## From GitHub

`.github/workflows/deploy.yml` builds on GitHub's runners and runs
`deploy/deploy.sh --skip-build --setup` against `root@primo-ideas.xyz`. It starts on every push to
`main`, or by hand (Actions, Deploy, Run workflow); a deployment takes 10 to 15 minutes with the
build cache, about 25 from cold. It needs:

- the secret `DEPLOY_SSH_KEY` (Settings, Secrets and variables, Actions): a private SSH key, pasted
  whole, whose public half is in `/root/.ssh/authorized_keys` on the machine, and in
  `/root/.ssh/instance_keys` too: Scaleway rewrites `authorized_keys` at every boot from the
  project's keys and that file (`scw-fetch-ssh-keys`);
- optionally the variable `DEPLOY_SERVER`, `root@primo-ideas.xyz` when unset.

The job prints the key's fingerprint and checks the SSH connection before uploading; a refusal
shows the key offered (compare it with `ssh-keygen -lf /root/.ssh/authorized_keys` there). The
user has two Scaleway machines: the key belongs on the one that answers for primo-ideas.xyz
(151.115.84.170), whose public address is not on its network interface (`curl -4 ifconfig.me`).

## On the machine

Set up by `deploy/setup.sh` (as root, idempotent; `--dry-run` says what it would do), which the
workflow runs before every install:

```text
project-mmo user, /home/project-mmo            the server's home; the galaxy's save in data/
/home/project-mmo/mmo-server                   the server (a static musl binary)
/etc/systemd/system/project-mmo.service        on 127.0.0.1:8082 only (PORT= changes it)
/var/www/html/project-mmo/                     the page, the bindings, the module
/etc/apache2/project-mmo.conf                  /project-mmo/ws carried to 8082, the files served
mod_proxy, mod_proxy_http                      enabled if off (the site served files only)
000-default-le-ssl.conf                        one Include line (VHOST= names another file),
                                               before any `ProxyPass /` of the site
```

The virtual host is backed up beside itself before the Include is added
(`000-default-le-ssl.conf.before-project-mmo.<date>`; on primo-ideas.xyz, 20261203-213810), and
Apache's configuration is tested before the reload, put back if refused, the refusal shown.

## Deploying by hand

From a machine with the toolchain, the targets, `wasm-bindgen` and `wasm-opt`:

```bash
./deploy/deploy.sh --server root@primo-ideas.xyz --setup
```

It builds the server for `x86_64-unknown-linux-musl` (linked by rust-lld, `.cargo/config.toml`) and
the client for `wasm32-unknown-unknown` with the `web` profile (size first: one codegen unit, fat
LTO, about 13 minutes from cold), makes the JavaScript bindings with `wasm-bindgen` (the version of
`Cargo.lock`), shrinks the module with `wasm-opt` (35 MB down to 29 MB), uploads, and runs
`deploy/install.sh` as root on the machine. That replaces the server binary and the web directory
and restarts the service, nothing else: the galaxy's save is kept. Then it fetches the page, the
module (it must be served as `application/wasm`) and `/project-mmo/ws` back (a plain request
there gets 502 from Apache: only a WebSocket upgrade is carried; it answers 101).

`--skip-build` uploads what was built last time; `--build-only` builds and packs without uploading;
`--setup` runs `setup.sh` on the machine first.

## The network

The server speaks WebSocket only (one JSON message per text frame), to the browser and the native
game alike. Deployed, it listens on the loopback, and Apache carries
`wss://primo-ideas.xyz/project-mmo/ws` to it. A page finds its server beside itself
(`wss://<host>/<its directory>/ws`); served from `localhost` it uses `ws://127.0.0.1:7777/ws`, and
`?server=` in its address overrides both. The native game speaks plain `ws://` only for now, so it
plays on a local server.

## Day to day

```sh
systemctl status project-mmo
journalctl -u project-mmo -f
```
