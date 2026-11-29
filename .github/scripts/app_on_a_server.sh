#!/usr/bin/env bash
# The desktop app opens a memory on a server (issue #317), end to end, on Linux: a local
# `ipse serve` on its own port stands for the NAS. The app, built with its
# `remote-test` feature, prints the path of each page its window loads.
#
# 1. With the interface's code in the keychain, the app opens the server's interface
#    and logs in by itself: the login page, then the interface.
# 2. With the code replaced on the server (`ipse access-code` again), the app is
#    refused, forgets the code and goes back to its first screen to ask for it.
#
# Run from `app/`, in a session with D-Bus, a Secret Service and a display:
#   xvfb-run -a dbus-run-session -- bash ../.github/scripts/app_on_a_server.sh
# Needs `../target/debug/ipse` and `target/debug/ipse-app` (with `--features remote-test`).
set -euo pipefail

IPSE="$(cd .. && pwd)/target/debug/ipse"
APP=./target/debug/ipse-app
PORT=7431
ORIGIN="http://127.0.0.1:$PORT"
WORK="$(mktemp -d)"
export HOME="$WORK/home" XDG_CONFIG_HOME="$WORK/home/.config"
SETTINGS="$XDG_CONFIG_HOME/io.github.loren844.ipse"
mkdir -p "$SETTINGS"

# A keychain, unlocked, for this session only: its login keyring, made at once.
mkdir -p "$HOME/.local/share/keyrings"
printf 'test' | gnome-keyring-daemon --unlock --components=secrets >/dev/null

"$IPSE" init "$WORK/nas" --demo --language fr --time-zone Europe/Paris >/dev/null
code=$("$IPSE" access-code --vault "$WORK/nas" | grep -o 'ipse_ui_[A-Za-z0-9_-]*' | head -n 1)
IPSE_SECRETS_FILE="$WORK/secrets.json" "$IPSE" serve --vault "$WORK/nas" --listen "127.0.0.1:$PORT" >/dev/null &
served=$!
app=""
cleanup() {
  [ -n "$app" ] && kill "$app" 2>/dev/null || true
  kill "$served" 2>/dev/null || true
}
trap cleanup EXIT
for _ in $(seq 1 30); do (exec 3<>"/dev/tcp/127.0.0.1/$PORT") 2>/dev/null && break; sleep 1; done

printf '%s' "$code" | secret-tool store --label="Ipse $ORIGIN" service ipse-app username "$ORIGIN"
printf '{"server": "%s/", "on_server": true}' "$ORIGIN" > "$SETTINGS/memory.json"

# Whether the window loaded `then` after `first`, as `log` says.
loaded() {
  awk -v a="page $2" -v b="page $3" '$0 == a { seen = 1 } seen && $0 == b { found = 1 } END { exit !found }' "$1"
}

# Runs the app until its window loads `page` after the server's login page; fails
# after a minute.
until_page() {
  local page="$1" log="$WORK/app-$2.log"
  "$APP" > "$log" 2>&1 &
  app=$!
  for _ in $(seq 1 60); do
    if loaded "$log" /login "$page"; then
      kill "$app"; wait "$app" 2>/dev/null || true; app=""
      cat "$log"
      return 0
    fi
    sleep 1
  done
  echo "The app never loaded $page:"; cat "$log"; return 1
}

echo "== The app logs in with the code kept in the keychain"
until_page / login
if secret-tool lookup service ipse-app username "$ORIGIN" >/dev/null; then :; else
  echo "The code is no longer in the keychain."; exit 1
fi
if grep -rq "$code" "$SETTINGS"; then echo "The code is in a file of the app's settings."; exit 1; fi

echo "== A code replaced on the server is refused, forgotten and asked again"
"$IPSE" access-code --vault "$WORK/nas" >/dev/null
until_page /index.html refused
if secret-tool lookup service ipse-app username "$ORIGIN" >/dev/null 2>&1; then
  echo "The refused code is still in the keychain."; exit 1
fi
echo "The app opens a memory on a server."
