#!/bin/sh
# Rebuilds the embedded dictionaries from the MIT-licensed @cspell/dict-* packages.
# Usage: dictionaries/build.sh <path to a node_modules/.pnpm that has cspell installed> [name...]
# With names, it rebuilds only those dictionaries, like `dictionaries/build.sh <path> go sql`.
set -eu
packages=$1
shift
only=" $* "
here=$(cd "$(dirname "$0")" && pwd)
tilde=${TILDE:-"$here/../target/release/tilde"}

# Whether to build a dictionary: every one without names, otherwise the ones named.
wanted() {
  [ "$only" = "  " ] || case "$only" in *" $1 "*) true ;; *) false ;; esac
}

# Prints a package's dictionary files, from its newest installed version.
files() {
  for name in "$@"; do
    package=$(find "$packages" -maxdepth 4 -type d -path "*/@cspell+dict-$name@*/node_modules/@cspell/dict-$name" |
      sort -V | tail -n 1)
    if [ -z "$package" ]; then
      echo "@cspell/dict-$name is not installed in $packages" >&2
      exit 1
    fi
    find "$package" -type f \
      \( -name '*.txt' -o -name '*.txt.gz' -o -name '*.trie' -o -name '*.trie.gz' \) \
      ! -name 'README*' ! -path '*/src/*'
  done
}

build() {
  output=$1
  shift
  wanted "$output" || return 0
  inputs=$(files "$@")
  # shellcheck disable=SC2086 # the package paths contain no spaces
  "$tilde" compile-dictionary --output "$here/$output.fst" --unaccented $inputs ${extra:-}
}

build en en_us
build en-gb en-gb-mit
extra=$here/extra.txt
build software software-terms companies filetypes public-licenses fullstack git docker k8s markdown
extra=
build aws aws
build cryptocurrencies cryptocurrencies
if wanted compounds; then
  # shellcheck disable=SC2046 # the package paths contain no spaces
  "$tilde" compile-dictionary --compounds --output "$here/compounds.fst" $(files software-terms)
fi
build web html css fonts typescript node html-symbol-entities svelte
build npm npm
extra=$here/extra-rust.txt
build rust rust
extra=
build swift swift
build kotlin kotlin java
build python python data-science
build shell shell
build go golang
build cpp cpp
build dotnet csharp fsharp dotnet
build php php
build ruby ruby
build sql sql
build lua lua
build dart dart flutter
build powershell powershell
build latex latex
build terraform terraform
build haskell haskell
build scala scala
build elixir elixir
build r r
build julia julia
build zig zig
build makefile makefile
