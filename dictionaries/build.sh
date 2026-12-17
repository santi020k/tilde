#!/bin/sh
# Rebuilds the embedded dictionaries from the MIT-licensed @cspell/dict-* packages.
# Usage: dictionaries/build.sh <path to a node_modules/.pnpm that has cspell installed>
set -eu
packages=$1
here=$(cd "$(dirname "$0")" && pwd)
tilde=${TILDE:-"$here/../target/release/tilde"}

# Prints a package's dictionary files.
files() {
  for name in "$@"; do
    find "$packages"/@cspell+dict-"$name"@*/node_modules/@cspell/dict-"$name" -type f \
      \( -name '*.txt' -o -name '*.txt.gz' -o -name '*.trie' -o -name '*.trie.gz' \) \
      ! -name 'README*' ! -path '*/src/*'
  done
}

build() {
  output=$1
  shift
  # shellcheck disable=SC2046 # the package paths contain no spaces
  "$tilde" compile-dictionary --output "$here/$output.fst" --unaccented $(files "$@") ${extra:-}
}

build en en_us
build en-gb en-gb-mit
extra=$here/extra.txt
build software software-terms companies filetypes public-licenses fullstack git docker k8s markdown
extra=
build aws aws
build cryptocurrencies cryptocurrencies
"$tilde" compile-dictionary --compounds --output "$here/compounds.fst" $(files software-terms)
build web html css fonts typescript node html-symbol-entities
build npm npm
extra=$here/extra-rust.txt
build rust rust
extra=
build swift swift
build kotlin kotlin java
build python python
build shell shell
