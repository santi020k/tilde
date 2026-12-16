# tilde

A fast spell checker for source code and documentation, made to run inside
[quality](https://quality.santi020k.com). It is an early release, so its configuration and
output may still change.

## Install

The installer downloads a binary for macOS or Linux, checks its SHA-256 checksum, and puts it
in `~/.local/bin`. Set `TILDE_INSTALL_DIR` to use another directory.

```sh
curl -fsSL https://raw.githubusercontent.com/santi020k/tilde/v0.1.0/install.sh | sh -s -- santi020k/tilde v0.1.0
```

With Rust 1.85 or later:

```sh
cargo install --git https://github.com/santi020k/tilde --tag v0.1.0 --locked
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
exclude = ["packages/*/generated/"]
hidden = false                       # also check dotfiles

[[dictionaries]]                     # a word list, or a cspell trie
name = "es"
path = "node_modules/@cspell/dict-es-es/Spanish.trie.gz"

[[overrides]]
files = ["docs/es/"]
words = ["quiubo"]
```

Built-in dictionaries: `en`, `en-gb`, `software`, `web`, `npm`, `rust`, `swift`, `kotlin`,
`python`, and `shell`. `software` always applies, and the others follow the file extension.
Spanish is not built in, because its dictionary is LGPL licensed.

In a file, `tilde: ignore <words>`, `tilde: disable-line`, `tilde: disable-next-line`,
`tilde: disable`, and `tilde: enable` work in any comment. The same directives written with
`cspell:` work too.

## Moving from cspell

`tilde import cspell.config.yaml` writes `tilde.toml` and lists what did not carry over.

## Quality

Add tilde as a task in `quality.yml`:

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
