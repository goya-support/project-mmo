#!/usr/bin/env bash
# Builds Project MMO and puts it online, in one run: the galaxy server for Linux (static, musl),
# the game for the browser (wasm), then the upload and the install, on the model of star-racer's.
# The machine must have been set up once with deploy/setup.sh (docs/deploy.md).
#
#   ./deploy/deploy.sh --server root@primo-ideas.xyz               build, upload, install, check
#   ./deploy/deploy.sh --server root@primo-ideas.xyz --skip-build  upload what was built last time
#   ./deploy/deploy.sh --build-only                                build and pack, upload nothing
#   --setup                                                        run deploy/setup.sh there first
#                                                                  (idempotent; what GitHub does)
#
# The machine is always named on the command line, never written here. The game is served at
# https://<host>/project-mmo/ (--web-path changes where it is checked).
set -euo pipefail
cd "$(dirname "$0")/.."

server=
key="$HOME/.ssh/id_ed25519"
web_path=/project-mmo
skip_build=false
build_only=false
setup=false
while (($#)); do
    case "$1" in
        --server) shift; server="$1" ;;
        --key) shift; key="$1" ;;
        --web-path) shift; web_path="$1" ;;
        --skip-build) skip_build=true ;;
        --build-only) build_only=true ;;
        --setup) setup=true ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
    shift
done
if [[ -z "$server" ]] && ! $build_only; then
    echo "the machine is needed: --server user@host" >&2
    exit 2
fi

stage=target/deploy
archive=target/project-mmo-deploy.tar.gz
say() { printf '\033[36m==> %s\033[0m\n' "$*"; }
warn() { printf '\033[33mwarning: %s\033[0m\n' "$*" >&2; }
die() { echo "error: $*" >&2; exit 1; }
have() { command -v "$1" >/dev/null; }

# The wasm-bindgen CLI must match the crate exactly: its version is read from the lock file.
bindgen_version=$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"$/\1/p')
[[ -n "$bindgen_version" ]] || die "no wasm-bindgen in Cargo.lock"
if ! $skip_build; then
    for target in x86_64-unknown-linux-musl wasm32-unknown-unknown; do
        rustup target list --installed | grep -qx "$target" || rustup target add "$target"
    done
fi
have wasm-bindgen || die "wasm-bindgen is missing: cargo install wasm-bindgen-cli --version $bindgen_version --locked"
[[ "$(wasm-bindgen --version | awk '{print $NF}')" == "$bindgen_version" ]] \
    || die "wasm-bindgen does not match the $bindgen_version of Cargo.lock: cargo install wasm-bindgen-cli --version $bindgen_version --locked"
if ! $build_only; then
    for tool in ssh scp curl; do have "$tool" || die "$tool is missing"; done
    [[ -f "$key" ]] || die "no SSH key at $key (pass --key)"
fi

if ! $skip_build; then
    say "building the galaxy server for Linux"
    cargo build --locked --release -p mmo-server --target x86_64-unknown-linux-musl
    say "building the game for the browser (long: one codegen unit, fat LTO)"
    cargo build --locked --profile web -p mmo-client --target wasm32-unknown-unknown
fi

say "staging"
rm -rf "$stage"
mkdir -p "$stage/web"
cp deploy/install.sh deploy/setup.sh "$stage/"
cp target/x86_64-unknown-linux-musl/release/mmo-server "$stage/"
cp -r crates/client/web/. "$stage/web/"
wasm-bindgen --target web --no-typescript --out-dir "$stage/web" --out-name mmo-client \
    target/wasm32-unknown-unknown/web/mmo-client.wasm
module="$stage/web/mmo-client_bg.wasm"
if have wasm-opt; then
    before=$(stat -c %s "$module")
    say "shrinking the module"
    # The profile strips the section naming the WebAssembly features in use: they are named here.
    wasm-opt -Oz --enable-bulk-memory --enable-sign-ext --enable-nontrapping-float-to-int \
        --enable-mutable-globals --enable-reference-types --enable-multivalue \
        "$module" -o "$module.opt"
    mv -f "$module.opt" "$module"
    awk -v a="$(stat -c %s "$module")" -v b="$before" \
        'BEGIN { printf "    %.1f MB, down from %.1f MB\n", a / 1048576, b / 1048576 }'
else
    warn "wasm-opt is missing: the module ships unshrunk"
fi
tar -czf "$archive" -C "$stage" .
if $build_only; then
    say "built and packed, nothing uploaded: $archive"
    exit 0
fi

say "uploading to $server"
scp -i "$key" -o BatchMode=yes "$archive" "$server:/tmp/project-mmo-deploy.tar.gz"
say "installing"
ssh -i "$key" -o BatchMode=yes "$server" 'set -e
rm -rf /tmp/project-mmo-deploy
mkdir -p /tmp/project-mmo-deploy
tar -xzf /tmp/project-mmo-deploy.tar.gz -C /tmp/project-mmo-deploy
cd /tmp/project-mmo-deploy
if [ '"$setup"' = true ]; then sh setup.sh; fi
sh install.sh
rm -rf /tmp/project-mmo-deploy /tmp/project-mmo-deploy.tar.gz'

# Fetched back, so a deployment that cannot be played does not pass for a good one.
host="${server##*@}"
url="https://$host$web_path/"
say "checking $url"
page=$(curl -s -o /dev/null -w '%{http_code}' "$url")
module_type=$(curl -sI "${url}mmo-client_bg.wasm" | tr -d '\r' | awk -F': ' 'tolower($1) == "content-type" { print $2 }')
# Apache answers 404 when nothing carries this path; the game server answers a plain request
# (not a WebSocket upgrade) with an error of its own.
ws=$(curl -s -o /dev/null -w '%{http_code}' "${url}ws")
echo "    page $page, module ${module_type:-?}, websocket $ws"
[[ "$page" == 200 ]] || die "the page did not answer 200"
[[ "$module_type" == application/wasm* ]] || warn "the module is not served as application/wasm"
[[ "$ws" != 404 ]] || die "$web_path/ws is not carried to the game server: run deploy/setup.sh on the machine"
printf '\033[32mProject MMO is live at %s\033[0m\n' "$url"
