#!/bin/sh
# Sets a machine up for Project MMO, once, as root, beside whatever else it serves (on goya.support:
# star-racer and the site itself). Idempotent: run it again and it changes nothing that is
# already right. `--dry-run` says what it would do and does nothing.
#
# It makes, if missing:
#   the project-mmo system user and its home       /home/project-mmo (the galaxy's save in data/)
#   the web directory                               /var/www/html/project-mmo
#   the systemd unit, on the loopback, port 8082    /etc/systemd/system/project-mmo.service
#   the Apache configuration                        /etc/apache2/project-mmo.conf
#   one Include line in the TLS virtual host, right after star-racer's (or before the site's own
#   proxy), so the site's `ProxyPass /` does not take /project-mmo
#
# The virtual host is backed up beside itself first, Apache's configuration is tested before it is
# reloaded, and put back as it was if the test fails: a broken configuration there would take
# down every site on the machine. It never touches TLS, never installs or upgrades anything; it
# enables Apache's proxy modules when they are off (a2enmod), as the WebSocket needs them.
set -eu

NAME=project-mmo
PORT=${PORT:-8082}
HOME_DIR=/home/$NAME
WEB_DIR=/var/www/html/$NAME
UNIT=/etc/systemd/system/$NAME.service
CONF=/etc/apache2/$NAME.conf
DRY=false
[ "${1:-}" = "--dry-run" ] && DRY=true
# The TLS virtual host: VHOST=... when given, else goya.support's, else the one enabled site that
# listens on 443 (as certbot leaves it: <domain>-le-ssl.conf).
if [ -z "${VHOST:-}" ]; then
    VHOST=/etc/apache2/sites-available/000-default-le-ssl.conf
    if [ ! -f "$VHOST" ]; then
        found=$(grep -l "<VirtualHost[^>]*:443" /etc/apache2/sites-enabled/* 2>/dev/null || true)
        [ "$(echo "$found" | grep -c .)" = 1 ] || {
            echo "error: cannot tell which virtual host serves HTTPS; give it as VHOST=/etc/apache2/sites-available/<file>" >&2
            echo "candidates: ${found:-none}" >&2; exit 1; }
        VHOST=$(readlink -f "$found")
    fi
fi
[ -f "$VHOST" ] || { echo "error: $VHOST does not exist" >&2; exit 1; }
if [ ! -f "/etc/systemd/system/$NAME.service" ] && command -v ss >/dev/null && ss -ltn | grep -q "127.0.0.1:$PORT \|\*:$PORT \|0.0.0.0:$PORT "; then
    echo "error: port $PORT is taken on this machine; run again with PORT=<a free port>" >&2; exit 1
fi

say() { echo "==> $1"; }
run() { if $DRY; then echo "    would: $*"; else "$@"; fi; }

if ! id "$NAME" >/dev/null 2>&1; then
    say "creating the $NAME user"
    run useradd --system --create-home --home-dir "$HOME_DIR" --shell /usr/sbin/nologin "$NAME"
fi
if [ ! -d "$HOME_DIR/data" ]; then
    say "creating $HOME_DIR/data"
    run install -d -o "$NAME" -g "$NAME" -m 750 "$HOME_DIR/data"
fi
if [ ! -d "$WEB_DIR" ]; then
    say "creating $WEB_DIR"
    run install -d -m 755 "$WEB_DIR"
fi

unit_text="[Unit]
Description=Project MMO galaxy server
After=network.target

[Service]
User=$NAME
Group=$NAME
WorkingDirectory=$HOME_DIR
ExecStart=$HOME_DIR/mmo-server --host 127.0.0.1 --port $PORT --data $HOME_DIR/data --galaxy-id galaxy-0
Restart=on-failure
RestartSec=2
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ReadWritePaths=$HOME_DIR

[Install]
WantedBy=multi-user.target
"
if [ ! -f "$UNIT" ] || [ "$(cat "$UNIT")" != "$(printf '%s' "$unit_text")" ]; then
    say "writing $UNIT"
    if $DRY; then echo "    would write the unit"; else
        printf '%s' "$unit_text" > "$UNIT"
        systemctl daemon-reload
        # Enabled to start with the machine; started by the first deployment, which brings the binary.
        systemctl enable "$NAME.service"
    fi
fi

conf_text="# Project MMO, at /project-mmo/: its page and module served from $WEB_DIR, its server's
# WebSocket at /project-mmo/ws. Included from the :443 virtual host BEFORE the site's own proxy,
# whose \`ProxyPass /\` would otherwise take it (deploy/setup.sh).
ProxyPass /$NAME/ws http://127.0.0.1:$PORT/ws upgrade=websocket
ProxyPass /$NAME !
Alias /$NAME $WEB_DIR
<Directory \"$WEB_DIR\">
	Options -Indexes
	AllowOverride None
	Require all granted
	AddType application/wasm .wasm
</Directory>
"
if [ ! -f "$CONF" ] || [ "$(cat "$CONF")" != "$(printf '%s' "$conf_text")" ]; then
    say "writing $CONF"
    if $DRY; then echo "    would write the Apache configuration"; else printf '%s' "$conf_text" > "$CONF"; fi
fi

# The WebSocket is carried by mod_proxy and mod_proxy_http (upgrade=websocket): a site serving
# only files may have them off, and then Apache refuses `ProxyPass` (primo-ideas.xyz, 2026-12-02).
modules_added=false
for module in proxy proxy_http; do
    if [ ! -e "/etc/apache2/mods-enabled/$module.load" ]; then
        say "enabling Apache's $module module"
        run a2enmod -q "$module"
        modules_added=true
    fi
done

include="Include $CONF"
if ! grep -qF "$include" "$VHOST"; then
    say "adding the Include to $VHOST"
    # After star-racer's line when there is one, else before the site's proxy, else before the end
    # of the virtual host.
    if grep -q "Include /etc/apache2/star-racer.conf" "$VHOST"; then
        anchor="Include /etc/apache2/star-racer.conf"; where=after
    elif grep -q "goya-support-proxy.conf" "$VHOST"; then
        anchor="goya-support-proxy.conf"; where=before
    else
        anchor="</VirtualHost>"; where=before
    fi
    if $DRY; then echo "    would add '$include' $where the line with '$anchor'"; else
        backup="$VHOST.before-$NAME.$(date +%Y%m%d-%H%M%S)"
        cp -p "$VHOST" "$backup"
        if [ "$where" = after ]; then
            sed -i "\|$anchor|a $include" "$VHOST"
        else
            sed -i "\|$anchor|i $include" "$VHOST"
        fi
        if test_output=$(apache2ctl configtest 2>&1); then
            systemctl reload apache2
            modules_added=false
            say "Apache reloaded (the virtual host before is kept as $backup)"
        else
            cp -p "$backup" "$VHOST"
            echo "$test_output" >&2
            echo "error: Apache refused the configuration; the virtual host is back as it was" >&2
            exit 1
        fi
    fi
fi
# Modules enabled on a machine whose Include was already there: a reload loads them.
if $modules_added && ! $DRY; then
    if apache2ctl configtest >/dev/null 2>&1; then systemctl reload apache2; say "Apache reloaded"; fi
fi
say "set up"
