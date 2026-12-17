<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/hero-dark.svg">
    <img src="docs/assets/readme/hero-light.svg" alt="tilde: a spell checker that reads code" width="1200">
  </picture>
</h1>

A fast spell checker for source code and documentation, made to run inside
[quality](https://quality.santi020k.com). It is an early release, so its configuration and
output may still change.

## Install

The installer downloads a binary for macOS, Linux, or Windows, checks its SHA-256 checksum, and
puts it in `~/.local/bin`. On Windows, run it in Git Bash. Set `TILDE_INSTALL_DIR` to use another
directory.

```sh
curl -fsSL https://raw.githubusercontent.com/santi020k/tilde/v0.2.0/install.sh | sh -s -- santi020k/tilde v0.2.0
```

With Rust 1.85 or later:

```sh
cargo install --git https://github.com/santi020k/tilde --tag v0.2.0 --locked
```

## Use

```sh
tilde check                # the whole project
tilde check README.md src  # some of it
tilde words                # each unknown word once, most frequent first
```

`check` exits with 0 when every word is known, 1 when it finds unknown words, and 2 when it
could not run.

## Configuration

`tilde.toml` is optional. File patterns use `.gitignore` syntax, files that Git ignores are
skipped, and unknown keys are errors.

```toml
languages = ["en", "en-gb"]          # default: ["en"]
min-word-length = 4
use-dictionaries = ["python"]        # in every file, whatever its extension
ignore-patterns = ['build-\w+']
words = ["frontmatter", "c2patool"]  # in any case

[files]
include = ["*.md", "/src/"]          # default: every file
exclude = ["packages/*/generated/"]
hidden = false                       # also check dotfiles

[[dictionaries]]                     # a word list, or a cspell trie
name = "es"
path = "node_modules/@cspell/dict-es-es/Spanish.trie.gz"

[[overrides]]
files = ["docs/es/"]
words = ["quiubo"]
ignore-patterns = ['slug: \S+']      # also use-dictionaries
```

Built-in dictionaries: `en`, `en-gb`, `software`, `web`, `npm`, `rust`, `swift`, `kotlin`,
`python`, and `shell`. `software` always applies, and the others follow the file extension.

### Spanish

To check Spanish, add the dictionary package and name it in `tilde.toml`:

```sh
npm install --save-dev @cspell/dict-es-es
```

```toml
[[dictionaries]]
name = "es"
path = "node_modules/@cspell/dict-es-es/Spanish.trie.gz"
require-accents = false              # default: true
```

With `require-accents = false`, `codigo` is accepted as well as `código`. Spanish is not
built in, because its dictionary is LGPL licensed.

In a file, `tilde: ignore <words>`, `tilde: disable-line`, `tilde: disable-next-line`,
`tilde: disable`, and `tilde: enable` work in any comment. The same directives written with
`cspell:` work too.

## Moving from cspell

`tilde import cspell.config.yaml` writes `tilde.toml` and lists what did not carry over. Spanish
keeps the accent policy that cspell applied. The files to check come from `files` in that
configuration, or else from the cspell script in the `package.json` beside it.

## Quality

Quality 4 detects `tilde.toml` and runs tilde on its own. In Quality 3, add it as a task in
`quality.yml`:

```yaml
tasks:
  spelling:
    name: Tilde
    command: tilde
    args: [check, --format, github]
    parser: github-annotations
    required: true
    inputs: ["."]
```

`--format json` prints one object per finding and ends with a summary that counts them, so a
reader can refuse a report that was cut short.

## Dictionaries

`dictionaries/build.sh` rebuilds the embedded dictionaries from installed cspell packages. Add
words that the upstream lists lack to `dictionaries/extra.txt`. See
[THIRD_PARTY.md](THIRD_PARTY.md) for licenses.
