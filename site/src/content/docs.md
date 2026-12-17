tilde checks source code and documentation on its own, in CI, before a commit, or inside [Quality](https://quality.santi020k.com). It reads cspell configurations and comments, so a project can move from cspell with one command. It is an early release, so its configuration and output may still change before 1.0.

## Install

In a JavaScript project, add it to the development dependencies, so that everyone on the project and CI run the same version, and run it from a script, like `"spell": "tilde check"`:

```sh
pnpm add -D @santi020k/tilde
```

npm installs only the binary for your platform, from an optional dependency, and runs no install script. There are binaries for macOS and Linux on arm64 and x64, and for Windows on x64.

Anywhere else, the installer downloads the binary for macOS, Linux, or Windows, checks its SHA-256 checksum, and puts it in `~/.local/bin`:

```sh
curl -fsSL https://tilde.santi020k.com/install.sh | sh
```

In PowerShell on Windows, it puts it in `%LOCALAPPDATA%\Programs\tilde` and adds that to your `PATH`:

```powershell
irm https://tilde.santi020k.com/install.ps1 | iex
```

Both install the latest release. To install a version, pass it to the script, like `sh -s -- v0.5.0`, or set `$env:TILDE_VERSION = "v0.5.0"` before PowerShell runs it. Set `TILDE_INSTALL_DIR` to use another directory.

With Rust 1.85 or later, install it from crates.io, where it is `tilde-cli`, because another crate has the name `tilde`. It installs the `tilde` command:

```sh
cargo install tilde-cli --locked
```

[cargo-binstall](https://github.com/cargo-bins/cargo-binstall) downloads the binary from the GitHub release instead of building it, with `cargo binstall tilde-cli`. Both take a version, like `tilde-cli@0.5.0`.

## Commands

```sh
tilde check                # the whole project
tilde check README.md src  # some of it
tilde words                # each unknown word once, most frequent first
tilde ignore Kubernetes    # accept a word that this project uses
tilde add es               # check Spanish too
```

`check` skips files that Git ignores. Its exit code tells a script what happened:

| Exit code | Meaning                    |
| --------- | -------------------------- |
| 0         | Every word is known        |
| 1         | It found words to fix      |
| 2         | It could not run           |

## Output formats

`--format` takes one of three values:

- `human`, the default, prints one line per finding with suggestions.
- `github` prints GitHub workflow annotations.
- `json` prints one object per finding and ends with a summary that counts them, so a reader can refuse a report that was cut short. Its fields are under "From another tool".

```jsonl
{"type":"finding","path":"src/cache.rs","line":3,"column":31,"rule":"unknown-word","word":"recieved","message":"Unknown word `recieved`","suggestions":["received","relieved"]}
{"type":"summary","version":1,"files":1,"findings":1}
```

## Configuration

`tilde.toml` is optional. File patterns use `.gitignore` syntax, and unknown keys are errors.

```toml
languages = ["en", "en-gb"]          # default: ["en"]
require-accents = true               # false also accepts codigo, or a list like ["fr"]
min-word-length = 4
use-dictionaries = ["python"]        # in every file, whatever its extension
ignore-patterns = ['build-\w+']
words = ["frontmatter", "c2patool"]  # in any case
flag-words = ["hte->the"]            # reported even when a dictionary has them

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
ignore-patterns = ['slug: \S+']      # also flag-words and use-dictionaries
```

## Project words

Every project uses words that no dictionary has, like product names and people. Accept them in one of three ways:

- `tilde ignore <words>` adds them to `words` in `tilde.toml`, and starts one when there is none. They match in any case.
- A word list, one word per line, under `[[dictionaries]]`. A cspell project dictionary works as it is.
- A comment, `tilde: ignore <words>`, accepts them in its file only.

On a first run, review what `tilde words` lists. When every word in it is right, accept them all:

```sh
tilde ignore $(tilde words --plain)
```

`flag-words` does the opposite: it reports a word even when a dictionary has it, with what to use instead after `->`. A finding of it has the rule `forbidden-word`.

## Dictionaries

These are built in: `en`, `en-gb`, `software`, `aws`, `cryptocurrencies`, `web`, `npm`, `rust`, `swift`, `kotlin`, `python`, and `shell`. `software`, `aws`, and `cryptocurrencies` always apply, and the others follow the file extension. `en-gb` applies only when `languages` lists it. In `package.json`, npm hooks like `prelint` are accepted.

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
| `eo`      | Esperanto             | GPL-3.0-or-later  |
| `es`      | Spanish               | LGPL-3.0          |
| `fi`      | Finnish               | LGPL-3.0          |
| `fr`      | French                | MIT               |
| `gl`      | Galician              | MIT               |
| `hr`      | Croatian              | LGPL-3.0          |
| `id`      | Indonesian            | LGPL-3.0-only     |
| `it`      | Italian               | GPL-3.0-or-later  |
| `lv`      | Latvian               | LGPL-3.0-or-later |
| `nb`      | Norwegian Bokmål      | GPL-3.0-or-later  |
| `nl`      | Dutch                 | MIT               |
| `pl`      | Polish                | LGPL-3.0-or-later |
| `pt`      | Portuguese (Portugal) | LGPL-3.0          |
| `pt-br`   | Portuguese (Brazil)   | GPL-3.0-or-later  |
| `ro`      | Romanian              | GPL-3.0           |
| `sk`      | Slovak                | MPL-2.0           |
| `sl`      | Slovenian             | LGPL-3.0-or-later |
| `sr-latn` | Serbian (Latin)       | GPL-3.0-only      |
| `sv`      | Swedish               | GPL-3.0-or-later  |
| `tr`      | Turkish               | MIT               |

Each tilde release names one exact cspell package for each language. `tilde install` downloads it from the npm registry, without Node, and checks its SHA-512 checksum. Languages are shared by all your projects, in `~/.cache/tilde`, or `%LOCALAPPDATA%\tilde` on Windows. `tilde check` never downloads: when a language is missing, it exits with 2. When an update of tilde moves a language to a newer package, `tilde check` says so, and `tilde install` gets it.

A language that marks the parts of its compound words, like German, Dutch, and the Nordic languages, also accepts the words they join, like `Spracheinstellungen`.

A mistake in one language is often a word in another, so name a language only where it is used. `languages` in an override replaces the main list in its files:

```toml
[[overrides]]
files = ["docs/es/"]
languages = ["es"]
```

With `require-accents = false` at the top of `tilde.toml`, accents are optional everywhere: `codigo` is accepted as well as `código`, and `cesky` as well as `český`, in installed languages and in `words`, and `Pérez` matches `Perez` in English. A list, like `require-accents = ["fr"]`, requires accents only in those languages and leaves them optional everywhere else. `tilde import` sets it when cspell ignored accents.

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

## In CI

In GitHub Actions, without Quality:

```yaml
- name: Install tilde
  run: |
    curl -fsSL https://tilde.santi020k.com/install.sh | sh -s -- v0.5.0
    echo "$HOME/.local/bin" >> "$GITHUB_PATH"
- run: tilde install
- run: tilde check --format github
```

When tilde is in the project's development dependencies, install those instead, then run `pnpm exec tilde install` and `pnpm exec tilde check --format github`.

`tilde install` does nothing when `tilde.toml` names only built-in languages.

## Before a commit

Files named on the command line follow `tilde.toml` too, so a hook can pass every staged file. With [lint-staged](https://github.com/lint-staged/lint-staged):

```json
{
  "lint-staged": {
    "*": "tilde check"
  }
}
```

## Quality

[Quality](https://quality.santi020k.com) runs tilde as a task in `quality.yml`:

```yaml
tasks:
  spelling:
    name: Tilde
    command: tilde
    args: [check, --format, github]
    parser: github-annotations
    required: true
```

The task declares no `inputs`, so Quality runs it every time instead of reusing a cached pass. A whole project takes tilde well under a second, and an update of tilde then never meets a result from the version before. When `tilde.toml` names a language that is not built in, run `tilde install` before Quality in CI.

## From another tool

Editors, hooks, and tools like Quality can rely on this:

- Run `tilde check --format json` from the directory that paths in the report should start from, with files or directories after it, or nothing to check everything. tilde reads the nearest `tilde.toml` at or above that directory.
- Named files follow `files` in `tilde.toml`, and binary files are skipped. Naming `tilde.toml` or one of its word lists checks every file, because a change there can turn a word unknown anywhere, so a tool can pass the files that changed and nothing more.
- It exits with 0 when every word is known, 1 when it finds words, and 2 when it cannot run. With 2 there is no report, and standard error says why, like a language to install.

Each line of the report is a JSON object. A finding:

```jsonl
{"type":"finding","path":"docs/a.md","line":3,"column":4,"rule":"unknown-word","word":"recieve","message":"Unknown word `recieve`","suggestions":["receive","relieve"]}
```

`path` uses `/` on every system and starts from the directory tilde ran in. `line` and `column` count from 1, and `column` counts characters. `rule` is `unknown-word` or `forbidden-word`, and for a forbidden word `suggestions` are the replacements in `flag-words`. `message` leaves the suggestions out, so it stays the same when dictionaries change: use it to match findings across versions, as a baseline does.

The summary comes last:

```jsonl
{"type":"summary","version":1,"files":12,"findings":1}
```

`files` counts the files checked. A report that has no summary, or whose summary counts other findings, was cut short.

Later versions may add fields and rules, so ignore the ones you do not know. `version` changes only when a field changes meaning or goes away.

`tilde install` downloads the languages that `tilde.toml` names and does nothing when there are none, so CI can always run it. It keeps them in `TILDE_CACHE_DIR`, by default `~/.cache/tilde` or `%LOCALAPPDATA%\tilde` on Windows, which CI can cache between runs. `tilde --version` prints the version, like `tilde 0.5.0`.

To accept a word that a finding names, run `tilde ignore <word>`.

## Moving from cspell

```sh
tilde import cspell.config.yaml   # writes tilde.toml and lists what did not carry over
tilde install                     # downloads the languages it names
tilde check
```

The import carries over the languages and the accent policy that cspell applied, `words`, `ignoreWords`, `flagWords`, `dictionaryDefinitions`, `ignorePaths`, `ignoreRegExpList`, `overrides`, `files`, `minWordLength`, and `enableGlobDot`. Without `files`, it takes the files to check from the cspell script in the `package.json` beside the configuration. `cspell:` comments keep working, so no file needs to change. The two use different word lists, so a few findings may differ the first time you run `tilde check`.

When `tilde check` agrees, remove cspell: its configuration and `.cspellcache`, the package and its scripts, and any recommendation of its editor extension, which would underline the project's words without its configuration. In a JavaScript project, `@santi020k/tilde` takes the place of the package, and `tilde check` the place of its scripts.
