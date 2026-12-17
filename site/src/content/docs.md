tilde is an early release, so its configuration and output may still change.

## Install

The installer downloads a binary for macOS, Linux, or Windows, checks its SHA-256 checksum, and puts it in `~/.local/bin`. On Windows, run it in Git Bash. Set `TILDE_INSTALL_DIR` to use another directory.

```sh
curl -fsSL https://raw.githubusercontent.com/santi020k/tilde/v0.2.0/install.sh | sh -s -- santi020k/tilde v0.2.0
```

With Rust 1.85 or later:

```sh
cargo install --git https://github.com/santi020k/tilde --tag v0.2.0 --locked
```

## Commands

```sh
tilde check                # the whole project
tilde check README.md src  # some of it
tilde words                # each unknown word once, most frequent first
```

`check` skips files that Git ignores. Its exit code tells a script what happened:

| Exit code | Meaning                    |
| --------- | -------------------------- |
| 0         | Every word is known        |
| 1         | It found unknown words     |
| 2         | It could not run           |

## Output formats

`--format` takes one of three values:

- `human`, the default, prints one line per finding with suggestions.
- `github` prints GitHub workflow annotations.
- `json` prints one object per finding and ends with a summary that counts them, so a reader can refuse a report that was cut short.

```json
{"type":"finding","path":"src/cache.rs","line":3,"column":31,"rule":"unknown-word","word":"recieved","suggestions":["received","relieved"]}
{"type":"summary","version":1,"files":1,"findings":1}
```

## Configuration

`tilde.toml` is optional. File patterns use `.gitignore` syntax, and unknown keys are errors.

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

To start the `words` list in an existing project, run `tilde words` and copy the ones that are right.

## Dictionaries

These are built in: `en`, `en-gb`, `software`, `web`, `npm`, `rust`, `swift`, `kotlin`, `python`, and `shell`. `software` always applies, and the others follow the file extension. `en-gb` applies only when `languages` lists it.

### Spanish

Spanish is not built in, because its dictionary is LGPL licensed. Add its package, then name it in `tilde.toml`:

```sh
npm install --save-dev @cspell/dict-es-es
```

```toml
[[dictionaries]]
name = "es"
path = "node_modules/@cspell/dict-es-es/Spanish.trie.gz"
require-accents = false              # default: true
```

With `require-accents = false`, `codigo` is accepted as well as `código`.

## Comments

These work in any comment, and so do the same directives written with `cspell:`.

| Comment                      | Effect                               |
| ---------------------------- | ------------------------------------ |
| `tilde: ignore <words>`      | Accepts these words in the file      |
| `tilde: disable-line`        | Skips this line                      |
| `tilde: disable-next-line`   | Skips the next line                  |
| `tilde: disable`             | Skips everything that follows        |
| `tilde: enable`              | Starts checking again                |

## Quality

[Quality](https://quality.santi020k.com) 4 detects `tilde.toml` and runs tilde on its own. In Quality 3, add it as a task in `quality.yml`:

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

## Moving from cspell

```sh
tilde import cspell.config.yaml
```

This writes `tilde.toml` and lists what did not carry over. Spanish keeps the accent policy that cspell applied. The files to check come from `files` in that configuration, or else from the cspell script in the `package.json` beside it. The two use different word lists, so expect a few new findings the first time you run `tilde check`.
