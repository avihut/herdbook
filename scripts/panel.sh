#!/bin/sh
# Copies the panel into the Herdr app: panel.sh <name> <command> [<folder of its list>]
# Any other name than herdbook is a copy to try things in: it opens in a window.
set -eu
name=$1 bin=$2 dir=${3:-}
from=$(cd "$(dirname "$0")/../mods" && pwd)
mods="${HERDR_APP_HOME:-$HOME/.config/herdr-app}/mods"
[ -d "$mods" ] || { echo "No Herdr app here: $mods is missing" >&2; exit 1; }

quote() { node -p 'JSON.stringify(process.argv[1]) ' -- "$1"; }
to="$mods/$name"
mkdir -p "$to"
# First, so Herdr never sees the mod without knowing where it goes.
if [ "$name" = herdbook ]; then
  cp "$from/herdbook/mod.json" "$to/"
else
  mkdir -p "$dir"
  cat > "$to/mod.json" <<JSON
{
  "place": "none",
  "title": "Tasks, development",
  "overlay": { "kind": "window", "width": 380, "height": 660, "key": "$name" },
  "palette": [{ "title": "Herdbook: try the development build", "command": "mod.open", "args": { "name": "$name" }, "words": "tasks" }]
}
JSON
fi
cp "$from"/herdbook/*.svg "$from/herdbook/LICENSE-lucide.txt" "$from/herdbook/lib.js" "$to/"
printf 'export const BIN = %s;\nexport const DIR = %s;\n' "$(quote "$bin")" "$([ -n "$dir" ] && quote "$dir" || echo null)" > "$to/config.js"
sed "s|\"mods/herdbook\"|\"mods/$name\"|" "$from/herdbook/main.js" > "$to/main.js"
herdr-app check "$to"
if [ "$name" = herdbook ]; then
  mkdir -p "$mods/herdbook-toggle"
  cp "$from/herdbook-toggle/mod.json" "$mods/herdbook-toggle/"
  cp "$from/herdbook-toggle/main.js" "$mods/herdbook-toggle/"
  herdr-app check "$mods/herdbook-toggle"
fi
