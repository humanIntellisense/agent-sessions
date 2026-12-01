#!/usr/bin/env bash
# Regenerate the README screenshots in docs/images/ from the real app, with demo sessions.
# Needs: tmux, python3, google-chrome (or chromium), ImageMagick. Touches nothing outside a
# temporary folder and two private tmux sockets.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
out="$repo/docs/images"
bin="$repo/target/release/sessions"
chrome=$(command -v google-chrome || command -v chromium || command -v chromium-browser)
[ -x "$bin" ] || (cd "$repo" && cargo build --release -q)
mkdir -p "$out"

tmp=$(mktemp -d)
real_home=$HOME
sock=sessions-demo-$$
view=sessions-demo-view-$$
cleanup() { tmux -L "$view" kill-server 2>/dev/null || true; tmux -L "$sock" kill-server 2>/dev/null || true; rm -rf "$tmp"; }
trap cleanup EXIT

export HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_STATE_HOME="$tmp/state"
export SESSIONS_TMUX_SOCKET="$sock" SESSIONS_CLAUDE_BIN="$repo/scripts/demo/demo-agent.sh"
export SESSIONS_START_GRACE_MS=400 DEMO_DIR="$tmp" SESSIONS_BIN="$bin"
printf '#!/bin/sh\nDEMO_AGENT=codex exec "%s" "$@"\n' "$repo/scripts/demo/demo-agent.sh" > "$tmp/codex"
chmod +x "$tmp/codex"
export SESSIONS_CODEX_BIN="$tmp/codex" SHELL=/bin/bash
for d in infra dev/api scripts www/blog notes; do mkdir -p "$HOME/$d"; done
printf 'PS1="dev@devbox:\\w$ "\n' > "$HOME/.bash_profile"
mkdir -p "$HOME/infra/log" && printf '%s\n' "GET /health 200 2ms" "GET /api/orders 200 41ms" "POST /api/orders 201 87ms" > "$HOME/infra/log/access.log"

# codex and shell first, so the new-session screen preselects Claude (the kind used last)
"$bin" new logs   --kind shell --dir "$HOME/infra"  >/dev/null
"$bin" new review --kind codex --dir "$HOME/dev/api" --prompt "go" >/dev/null
"$bin" new notes          --dir "$HOME/notes"    --prompt "hello" >/dev/null
"$bin" new blog           --dir "$HOME/www/blog" --prompt "draft" >/dev/null
"$bin" new backup-scripts --dir "$HOME/scripts"  --prompt "go"    >/dev/null
"$bin" new api-refactor   --dir "$HOME/dev/api"  --prompt "go"    >/dev/null
"$bin" new server-admin   --dir "$HOME/infra"    --prompt "go"    >/dev/null
sleep 1
"$bin" sleep notes >/dev/null
tmux -L "$sock" send-keys -t logs 'clear; tail -f log/access.log' Enter

# Spread the "last change" times so the list looks lived-in.
python3 - "$XDG_CONFIG_HOME/sessions/sessions.json" "$XDG_STATE_HOME/sessions/status" <<'EOF'
import json, sys, datetime as dt
store, status_dir = sys.argv[1], sys.argv[2]
ago = {"server-admin": 2, "backup-scripts": 14, "blog": 63, "api-refactor": 0, "notes": 190, "review": 6, "logs": 31}
now = dt.datetime.now(dt.timezone.utc)
for s in json.load(open(store))["sessions"]:
    p = f"{status_dir}/{s['id']}.json"
    try:
        st = json.load(open(p))
    except FileNotFoundError:  # shell sessions have no status file
        continue
    st["updated_at"] = (now - dt.timedelta(minutes=ago[s["name"]])).isoformat().replace("+00:00", "Z")
    json.dump(st, open(p, "w"))
EOF

shot() { # shot <name> <cols> <frame> <scale> [title]
  local name=$1 cols=$2 frame=$3 scale=$4 title=${5:-}
  tmux -L "$view" capture-pane -e -p -t v > "$tmp/$name.ansi"
  python3 "$repo/scripts/demo/ansi2html.py" "$tmp/$name.ansi" "$tmp/$name.html" "$cols" "$frame" "$title"
  env -u TMPDIR HOME="$real_home" "$chrome" --headless=new --disable-gpu --hide-scrollbars --user-data-dir="$tmp/chrome" \
    --default-background-color=00000000 --force-device-scale-factor="$scale" \
    --window-size=1500,1100 --screenshot="$tmp/$name.raw.png" "file://$tmp/$name.html" 2>/dev/null
  magick "$tmp/$name.raw.png" -trim +repage -bordercolor none -border $((14 * ${scale%.*})) "$tmp/$name.png"
}

tmux -L "$view" -f /dev/null new-session -d -x 45 -y 34 -s v \
  "env TERM=xterm-256color COLORTERM=truecolor $bin"
tmux -L "$view" set -g status off
sleep 2.5

# Phone (portrait SSH session)
shot phone 45 phone 2
cp "$tmp/phone.png" "$out/phone.png"

# Animated tour at phone size
frames=()
f() { sleep "${2:-1.2}"; shot "gif$1" 45 phone 1; frames+=("$tmp/gif$1.png"); }
f 01 0.2
tmux -L "$view" send-keys -t v j; f 02
tmux -L "$view" send-keys -t v j; f 03
tmux -L "$view" send-keys -t v j; f 04 1.0; f 05 0.3; f 06 0.3
tmux -L "$view" send-keys -t v j; f 07
tmux -L "$view" send-keys -t v '?'; f 08
tmux -L "$view" send-keys -t v Escape; f 09 0.6
tmux -L "$view" send-keys -t v C-s; f 10
tmux -L "$view" send-keys -t v Escape; tmux -L "$view" send-keys -t v k k k k; f 11
magick -delay 130 -loop 0 -dispose background "${frames[@]}" -layers Optimize "$out/demo.gif"

# Help
tmux -L "$view" send-keys -t v '?'; sleep 0.6
shot help 45 phone 2; cp "$tmp/help.png" "$out/help.png"
tmux -L "$view" send-keys -t v Escape

# Laptop (wide)
tmux -L "$view" resize-window -t v -x 118 -y 26; sleep 2
shot wide 118 window 2 "ssh devbox — sessions"
cp "$tmp/wide.png" "$out/wide.png"

# New-session screen, at the folder step
tmux -L "$view" send-keys -t v n; sleep 0.5; tmux -L "$view" send-keys -t v Enter; sleep 0.8
shot new 118 window 2 "ssh devbox — sessions"
cp "$tmp/new.png" "$out/new-session.png"
tmux -L "$view" send-keys -t v Escape Escape Escape; sleep 0.5

# Settings
tmux -L "$view" send-keys -t v C-s; sleep 0.5
tmux -L "$view" send-keys -t v Right Right Right Right Right; sleep 0.3   # the sleep section
tmux -L "$view" send-keys -t v Down Down Down Down Down; sleep 0.8       # its hand-off prompt
shot settings 118 window 2 "ssh devbox — sessions"
cp "$tmp/settings.png" "$out/settings.png"
tmux -L "$view" send-keys -t v Escape

ls -la "$out"
