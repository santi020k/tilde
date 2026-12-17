#!/bin/sh
# Compares tilde with cspell on projects that use cspell, without changing them.
# Usage: scripts/parity.sh <project directory>...
#
# For each project, it imports the cspell configuration into a temporary tilde.toml, installs the
# languages it names, and runs `tilde check` beside the project's own cspell script (`lint:spell`,
# `spellcheck`, or `spell` in package.json). A project that cspell passes should pass tilde too, so
# the script exits with 1 when tilde finds words there. Run it before a release.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
tilde=${TILDE:-"$here/target/release/tilde"}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

printf '%-24s %-20s %6s %7s\n' project configuration tilde cspell
status=0
for project in "$@"; do
  name=$(basename "$project")
  config=
  for candidate in cspell.config.yaml cspell.config.yml cspell.yaml .cspell.json cspell.json; do
    if [ -f "$project/$candidate" ]; then
      config=$candidate
      break
    fi
  done
  if [ -z "$config" ]; then
    printf '%-24s no cspell configuration\n' "$name"
    continue
  fi

  toml=$work/$name.toml
  (cd "$project" && "$tilde" import "$config" --stdout) >"$toml" 2>"$work/$name.notes"
  (cd "$project" && "$tilde" install --config "$toml") >/dev/null 2>&1
  found=$( (cd "$project" && "$tilde" check --config "$toml" --format json || true) |
    grep -c '"type":"finding"' || true)

  reported=-
  script=$(cd "$project" && node -e '
    const scripts = require("./package.json").scripts || {};
    console.log(["lint:spell", "spellcheck", "spell"].find((name) => scripts[name]) || "");
  ' 2>/dev/null || true)
  if [ -n "$script" ] && [ -x "$project/node_modules/.bin/cspell" ]; then
    # A cached run can miss files that changed since, so cspell reads every file again.
    reported=$( (cd "$project" && npm run --silent "$script" -- --no-cache 2>&1 || true) |
      grep -cE ':[0-9]+:[0-9]+ +- ' || true)
  fi

  printf '%-24s %-20s %6s %7s\n' "$name" "$config" "$found" "$reported"
  if [ "$reported" = 0 ] && [ "$found" != 0 ]; then
    status=1
  fi
done
exit "$status"
