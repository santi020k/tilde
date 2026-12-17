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
curl -fsSL https://raw.githubusercontent.com/santi020k/tilde/v0.5.0/install.sh | sh -s -- santi020k/tilde v0.5.0
```

With Rust 1.85 or later:

```sh
cargo install --git https://github.com/santi020k/tilde --tag v0.5.0 --locked
```

## Use

```sh
tilde check                # the whole project
tilde check README.md src  # some of it
tilde words                # each unknown word once, most frequent first
tilde add es               # check Spanish too
```

`check` exits with 0 when every word is known, 1 when it finds unknown words, and 2 when it
could not run.

## Configuration

`tilde.toml` is optional. File patterns use `.gitignore` syntax, files that Git ignores are
skipped, and unknown keys are errors.

```toml
languages = ["en", "en-gb"]          # default: ["en"]
require-accents = true               # in installed languages
min-word-length = 4
use-dictionaries = ["python"]        # in every file, whatever its extension
ignore-patterns = ['build-\w+']
words = ["frontmatter", "c2patool"]  # in any case

[files]
include = ["*.md", "/src/"]          # default: every file
exclude = ["packages/*/generated/"]
hidden = true                        # also check dotfiles

[[dictionaries]]                     # a word list, or a cspell trie
name = "team"
path = "words.txt"

[[overrides]]
files = ["docs/es/"]
languages = ["es"]                   # instead of the main list
words = ["quiubo"]
ignore-patterns = ['slug: \S+']      # also use-dictionaries
```

Built-in dictionaries: `en`, `en-gb`, `software`, `web`, `npm`, `rust`, `swift`, `kotlin`,
`python`, and `shell`. `software` always applies, and the others follow the file extension.

### Languages

To check another language, add it:

```sh
tilde add es      # installs Spanish and adds it to tilde.toml
tilde install     # installs what tilde.toml names, for CI and for your team
tilde languages   # lists every language, its license, and whether it is installed
```

| Name      | Language              | License           |
| --------- | --------------------- | ----------------- |
| `en`      | English (US)          | Built in          |
| `en-gb`   | English (UK)          | Built in          |
| `ca`      | Catalan               | MIT               |
| `cs`      | Czech                 | GPL-3.0-or-later  |
| `da`      | Danish                | LGPL-3.0          |
| `de`      | German (Germany)      | LGPL-3.0          |
| `de-at`   | German (Austria)      | GPL-3.0-or-later  |
| `de-ch`   | German (Switzerland)  | GPL-3.0-or-later  |
| `eo`      | Esperanto             | GPL-3.0-or-later  |
| `es`      | Spanish               | LGPL-3.0          |
| `et`      | Estonian              | LGPL-3.0-or-later |
| `eu`      | Basque                | MIT               |
| `fi`      | Finnish               | LGPL-3.0          |
| `fr`      | French                | MIT               |
| `gl`      | Galician              | MIT               |
| `hr`      | Croatian              | LGPL-3.0          |
| `hu`      | Hungarian             | GPL-3.0           |
| `id`      | Indonesian            | LGPL-3.0-only     |
| `it`      | Italian               | GPL-3.0-or-later  |
| `la`      | Latin                 | GPL-3.0-or-later  |
| `lt`      | Lithuanian            | BSD-3-Clause      |
| `lv`      | Latvian               | LGPL-3.0-or-later |
| `nb`      | Norwegian Bokmål      | GPL-3.0-or-later  |
| `nl`      | Dutch                 | MIT               |
| `nn`      | Norwegian Nynorsk     | GPL-3.0-or-later  |
| `pl`      | Polish                | LGPL-3.0-or-later |
| `pt`      | Portuguese (Portugal) | LGPL-3.0          |
| `pt-br`   | Portuguese (Brazil)   | GPL-3.0-or-later  |
| `ro`      | Romanian              | GPL-3.0           |
| `sk`      | Slovak                | MPL-2.0           |
| `sl`      | Slovenian             | LGPL-3.0-or-later |
| `sr-latn` | Serbian (Latin)       | GPL-3.0-only      |
| `sv`      | Swedish               | GPL-3.0-or-later  |
| `tr`      | Turkish               | MIT               |
| `vi`      | Vietnamese            | MIT               |

Each tilde release names one exact cspell package for each language. `tilde install` downloads it
from the npm registry, without Node, and checks its SHA-512 checksum. Languages are shared by all
your projects, in `~/.cache/tilde`, or `%LOCALAPPDATA%\tilde` on Windows. `tilde check` never
downloads: when a language is missing, it exits with 2. After an update of tilde, run
`tilde install` again.

A mistake in one language is often a word in another, so name a language only where it is used.
`languages` in an override replaces the main list in its files:

```toml
[[overrides]]
files = ["docs/es/"]
languages = ["es"]
```

With `require-accents = false` at the top of `tilde.toml`, `codigo` is accepted as well as
`código`.

`TILDE_CACHE_DIR` moves the directory for languages, and `TILDE_NPM_REGISTRY` downloads from a
mirror of the registry. For a language that is not listed, add a word list or a cspell dictionary
under `[[dictionaries]]`.

### Comments

In a file, `tilde: ignore <words>`, `tilde: disable-line`, `tilde: disable-next-line`,
`tilde: disable`, and `tilde: enable` work in any comment. The same directives written with
`cspell:` work too.

## Moving from cspell

`tilde import cspell.config.yaml` writes `tilde.toml` and lists what did not carry over. Languages
keep the accent policy that cspell applied. The files to check come from `files` in that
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
