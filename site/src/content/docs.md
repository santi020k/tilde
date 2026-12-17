tilde is an early release, so its configuration and output may still change.

## Install

The installer downloads a binary for macOS, Linux, or Windows, checks its SHA-256 checksum, and puts it in `~/.local/bin`. On Windows, run it in Git Bash. Set `TILDE_INSTALL_DIR` to use another directory.

```sh
curl -fsSL https://raw.githubusercontent.com/santi020k/tilde/v0.5.0/install.sh | sh -s -- santi020k/tilde v0.5.0
```

With Rust 1.85 or later:

```sh
cargo install --git https://github.com/santi020k/tilde --tag v0.5.0 --locked
```

## Commands

```sh
tilde check                # the whole project
tilde check README.md src  # some of it
tilde words                # each unknown word once, most frequent first
tilde add es               # check Spanish too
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

To start the `words` list in an existing project, run `tilde words` and copy the ones that are right.

## Dictionaries

These are built in: `en`, `en-gb`, `software`, `web`, `npm`, `rust`, `swift`, `kotlin`, `python`, and `shell`. `software` always applies, and the others follow the file extension. `en-gb` applies only when `languages` lists it.

## Languages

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

Each tilde release names one exact cspell package for each language. `tilde install` downloads it from the npm registry, without Node, and checks its SHA-512 checksum. Languages are shared by all your projects, in `~/.cache/tilde`, or `%LOCALAPPDATA%\tilde` on Windows. `tilde check` never downloads: when a language is missing, it exits with 2. After an update of tilde, run `tilde install` again.

A mistake in one language is often a word in another, so name a language only where it is used. `languages` in an override replaces the main list in its files:

```toml
[[overrides]]
files = ["docs/es/"]
languages = ["es"]
```

With `require-accents = false` at the top of `tilde.toml`, `codigo` is accepted as well as `código`.

`TILDE_CACHE_DIR` moves the directory for languages, and `TILDE_NPM_REGISTRY` downloads from a mirror of the registry. For a language that is not listed, add a word list or a cspell dictionary under `[[dictionaries]]`.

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

This writes `tilde.toml` and lists what did not carry over. Languages keep the accent policy that cspell applied. The files to check come from `files` in that configuration, or else from the cspell script in the `package.json` beside it. The two use different word lists, so expect a few new findings the first time you run `tilde check`.
