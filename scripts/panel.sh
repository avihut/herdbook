#!/bin/sh
# Copies the panel into the Herdr app: panel.sh <name> <command> [<folder of its list>]
# Any other name than herdbook is a copy to try things in. It opens in a pane as
# the real one does: in a window, dragging a task would drag the window.
# HERDBOOK_ON and HERDBOOK_NAMES say that the list is on another computer, and
# what that one calls the others: see mods/herdbook/config.js.
set -eu
name=$1 bin=$2 dir=${3:-}
from=$(cd "$(dirname "$0")/../mods" && pwd)
mods="${HERDR_APP_HOME:-$HOME/.config/herdr-app}/mods"
[ -d "$mods" ] || { echo "No Herdr app here: $mods is missing" >&2; exit 1; }

quote() { node -p 'JSON.stringify(process.argv[1]) ' -- "$1"; }
to="$mods/$name"
mkdir -p "$to" "$to-read" "$to-look" "$to-focus" "$to-toggle"
# First, so Herdr never sees the mod without knowing where it goes.
if [ "$name" = herdbook ]; then
  cp "$from/herdbook/mod.json" "$to/"
  cp "$from/herdbook-toggle/mod.json" "$to-toggle/"
else
  mkdir -p "$dir"
  cat > "$to/mod.json" <<JSON
{
  "place": "none",
  "title": "Tasks, development",
  "focusable": true
}
JSON
  cat > "$to-toggle/mod.json" <<JSON
{
  "place": "none",
  "title": "Tasks, development",
  "palette": [{ "title": "Herdbook: try the development build", "command": "mod.open", "args": { "name": "$name-toggle" }, "words": "tasks" }]
}
JSON
fi
cp "$from"/herdbook/*.svg "$from/herdbook/LICENSE-lucide.txt" "$from/herdbook/lib.js" "$from/herdbook/history.js" "$from/herdbook/text.js" "$from/herdbook/whole.js" "$from/herdbook/away.js" "$from/../src/paste.js" "$to/"
printf 'export const BIN = %s;\nexport const DIR = %s;\nexport const ON = %s;\nexport const NAMES = %s;\n' "$(quote "$bin")" "$([ -n "$dir" ] && quote "$dir" || echo null)" \
  "$([ -n "${HERDBOOK_ON:-}" ] && quote "$HERDBOOK_ON" || echo null)" "$(node -p 'JSON.stringify(JSON.parse(process.argv[1]))' -- "${HERDBOOK_NAMES:-"{}"}")" > "$to/config.js"
for file in main host; do sed "s|\"mods/herdbook\"|\"mods/$name\"|" "$from/herdbook/$file.js" > "$to/$file.js"; done
herdr-app check "$to"
# The pane works as the list does, and a mod can't import another one's files.
cp "$from/herdbook-read/mod.json" "$to/lib.js" "$to/history.js" "$to/text.js" "$to/whole.js" "$to/away.js" "$to/host.js" "$to/config.js" "$to-read/"
cp "$to/main.js" "$to-read/panel.js"
cp "$from/herdbook-read/main.js" "$to-read/main.js"
herdr-app check "$to-read"
cp "$from"/herdbook-look/* "$to/lib.js" "$to/host.js" "$to/config.js" "$to-look/"
herdr-app check "$to-look"
cp "$from/herdbook-focus/mod.json" "$from/herdbook-toggle/place.js" "$to/config.js" "$to-focus/"
sed "s|\"herdbook\"|\"$name\"|" "$from/herdbook-focus/main.js" > "$to-focus/main.js"
herdr-app check "$to-focus"
cp "$from/herdbook-toggle/place.js" "$to-toggle/"
sed "s|\"herdbook|\"$name|g" "$from/herdbook-toggle/main.js" > "$to-toggle/main.js"
herdr-app check "$to-toggle"
