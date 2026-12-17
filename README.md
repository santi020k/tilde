<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/hero-dark.svg">
    <img src="docs/assets/readme/hero-light.svg" alt="tilde: a spell checker that reads code" width="1200">
  </picture>
</h1>

A fast spell checker for source code and documentation. It reads identifiers the way they are
written, knows the words of software, and checks thousands of files in under a second. Run it on
its own, in CI, before a commit, or inside [Quality](https://quality.santi020k.com). It reads
cspell configurations and comments, so a project can move from cspell with one command. Its
configuration, comments, commands, and JSON report are stable: see [Stability](#stability).

## Install

In a JavaScript project, add it to the development dependencies, so that everyone on the project
and CI run the same version, and run it from a script, like `"spell": "tilde check"`:

```sh
pnpm add -D @santi020k/tilde
```

npm installs only the binary for your platform, from an optional dependency, and runs no install
script. There are binaries for macOS and Linux on arm64 and x64, and for Windows on x64.

Anywhere else, the installer downloads the binary for macOS, Linux, or Windows, checks its SHA-256
checksum, and puts it in `~/.local/bin`:

```sh
curl -fsSL https://tilde.santi020k.com/install.sh | sh
```

In PowerShell on Windows, it puts it in `%LOCALAPPDATA%\Programs\tilde` and adds that to your
`PATH`:

```powershell
irm https://tilde.santi020k.com/install.ps1 | iex
```

Both install the latest release. To install a version, pass it to the script, like
`sh -s -- v0.6.0`, or set `$env:TILDE_VERSION = "v0.6.0"` before PowerShell runs it. Set
`TILDE_INSTALL_DIR` to use another directory.

With Rust 1.85 or later, install it from crates.io, where it is `tilde-cli`, because another crate
has the name `tilde`. It installs the `tilde` command:

```sh
cargo install tilde-cli --locked
```

[cargo-binstall](https://github.com/cargo-bins/cargo-binstall) downloads the binary from the GitHub
release instead of building it, with `cargo binstall tilde-cli`. Both take a version, like
`tilde-cli@0.6.0`.

## Use

```sh
tilde check                # the whole project
tilde check README.md src  # some of it
tilde words                # each unknown word once, most frequent first
tilde ignore Kubernetes    # accept a word that this project uses
tilde add es               # check Spanish too
```

`check` exits with 0 when every word is known, 1 when it finds unknown or forbidden words, and 2
when it could not run.

## Configuration

`tilde.toml` is optional. File patterns use `.gitignore` syntax, files that Git ignores are
skipped, and unknown keys are errors.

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

### Dictionaries

English and the words of software always apply: `en`, or the languages that `languages` lists,
and `software`, `aws`, and `cryptocurrencies`. A file also gets the dictionaries of its kind, by
its extension in any case, or by its name, like `Makefile` or `Gemfile`:

| Dictionary   | Files                                                                  |
| ------------ | ---------------------------------------------------------------------- |
| `web`, `npm` | JavaScript, TypeScript, JSON, YAML, Markdown, HTML, Astro, Vue, Svelte |
| `web`        | CSS, Sass, Less, SVG, XML                                              |
| `rust`       | Rust, TOML                                                             |
| `swift`      | Swift, Objective-C                                                     |
| `kotlin`     | Kotlin, Java, Gradle, Groovy                                           |
| `python`     | Python, Jupyter notebooks                                              |
| `shell`      | Shell scripts, `.bashrc`, `.zshrc`, `.envrc`                           |
| `go`         | Go, `go.mod`                                                           |
| `cpp`        | C, C++, CUDA, Arduino, Objective-C, `CMakeLists.txt`                   |
| `dotnet`     | C#, F#, Visual Basic, Razor, project files                             |
| `php`        | PHP, with `web` and `npm`                                              |
| `ruby`       | Ruby, ERB, `Gemfile`, `Rakefile`, `Podfile`, fastlane files            |
| `sql`        | SQL                                                                    |
| `lua`        | Lua                                                                    |
| `dart`       | Dart, Flutter                                                          |
| `powershell` | PowerShell                                                             |
| `latex`      | LaTeX, BibTeX                                                          |
| `terraform`  | Terraform, HCL                                                         |
| `haskell`    | Haskell                                                                |
| `scala`      | Scala, sbt                                                             |
| `elixir`     | Elixir, HEEx                                                           |
| `r`          | R, R Markdown                                                          |
| `julia`      | Julia                                                                  |
| `zig`        | Zig                                                                    |
| `makefile`   | Makefiles                                                              |

`use-dictionaries` applies any of them to every file, or in an override, to some. In
`package.json`, npm hooks like `prelint` are accepted.

### Project words

Every project uses words that no dictionary has, like product names and people. Accept them in
one of three ways:

- `tilde ignore <words>` adds them to `words` in `tilde.toml`, and starts one when there is none.
  They match in any case.
- A word list, one word per line, under `[[dictionaries]]`. A cspell project dictionary works as it
  is.
- A comment, `tilde: ignore <words>`, accepts them in its file only.

On a first run, review what `tilde words` lists. When every word in it is right, accept them all:

```sh
tilde ignore $(tilde words --plain)
```

`flag-words` does the opposite: it reports a word even when a dictionary has it, with what to use
instead after `->`. A finding of it has the rule `forbidden-word`.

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
| `bg`      | Bulgarian             | MIT               |
| `ca`      | Catalan               | MIT               |
| `cs`      | Czech                 | GPL-3.0-or-later  |
| `da`      | Danish                | LGPL-3.0          |
| `de`      | German (Germany)      | LGPL-3.0          |
| `de-at`   | German (Austria)      | GPL-3.0-or-later  |
| `el`      | Greek                 | GPL-3.0-or-later  |
| `en-au`   | English (Australia)   | LGPL-3.0          |
| `en-ca`   | English (Canada)      | LGPL-3.0          |
| `eo`      | Esperanto             | GPL-3.0-or-later  |
| `es`      | Spanish               | LGPL-3.0          |
| `fi`      | Finnish               | LGPL-3.0          |
| `fr`      | French                | MIT               |
| `fr-90`   | French (1990 reform)  | MIT               |
| `gl`      | Galician              | MIT               |
| `hr`      | Croatian              | LGPL-3.0          |
| `id`      | Indonesian            | LGPL-3.0-only     |
| `it`      | Italian               | GPL-3.0-or-later  |
| `lt`      | Lithuanian            | BSD-3-Clause      |
| `lv`      | Latvian               | LGPL-3.0-or-later |
| `mk`      | Macedonian            | LGPL-3.0          |
| `nb`      | Norwegian Bokmål      | GPL-3.0-or-later  |
| `nl`      | Dutch                 | MIT               |
| `nn`      | Norwegian Nynorsk     | GPL-3.0-or-later  |
| `pl`      | Polish                | LGPL-3.0-or-later |
| `pt`      | Portuguese (Portugal) | LGPL-3.0          |
| `pt-br`   | Portuguese (Brazil)   | GPL-3.0-or-later  |
| `ro`      | Romanian              | GPL-3.0           |
| `ru`      | Russian               | GPL-3.0-or-later  |
| `sk`      | Slovak                | MPL-2.0           |
| `sl`      | Slovenian             | LGPL-3.0-or-later |
| `sr-cyrl` | Serbian (Cyrillic)    | GPL-3.0-only      |
| `sr-latn` | Serbian (Latin)       | GPL-3.0-only      |
| `sv`      | Swedish               | GPL-3.0-or-later  |
| `tr`      | Turkish               | MIT               |
| `uk`      | Ukrainian             | GPL-3.0           |

Each tilde release names one exact cspell package for each language. `tilde install` downloads it
from the npm registry, without Node, and checks its SHA-512 checksum. Languages are shared by all
your projects, in `~/.cache/tilde`, or `%LOCALAPPDATA%\tilde` on Windows. `tilde check` never
downloads: when a language is missing, it exits with 2. When an update of tilde moves a language to
a newer package, `tilde check` says so, and `tilde install` gets it.

A language that marks the parts of its compound words, like German, Dutch, and the Nordic
languages, also accepts the words they join, like `Spracheinstellungen`.

Words in Cyrillic or Greek are checked only in files whose languages include one written in that
script, like `ru`, `uk`, `bg`, `mk`, `sr-cyrl`, or `el`. Elsewhere tilde skips them, as it skips any
script that none of its languages uses. Stress marks over Cyrillic vowels are ignored, and Greek
words in capitals may leave out their accents, as Greek spelling does. `fr-90` is French in the
spelling of the 1990 reform.

A mistake in one language is often a word in another, so name a language only where it is used.
`languages` in an override replaces the main list in its files:

```toml
[[overrides]]
files = ["docs/es/"]
languages = ["es"]
```

With `require-accents = false` at the top of `tilde.toml`, accents are optional everywhere: `codigo`
is accepted as well as `código`, and `cesky` as well as `český`, in installed languages and in
`words`, and `Pérez` matches `Perez` in English. A list, like `require-accents = ["fr"]`, requires
accents only in those languages and leaves them optional everywhere else. `tilde import` sets it
when cspell ignored accents.

`TILDE_CACHE_DIR` moves the directory for languages, and `TILDE_NPM_REGISTRY` downloads from a
mirror of the registry. For a language that is not listed, add a word list or a cspell dictionary
under `[[dictionaries]]`.

### Comments

In a file, `tilde: ignore <words>`, `tilde: disable-line`, `tilde: disable-next-line`,
`tilde: disable`, and `tilde: enable` work in any comment. The same directives written with
`cspell:` work too.

## In CI

In GitHub Actions, the tilde action installs a release, checks its SHA-256 checksum, installs the
languages that `tilde.toml` names, keeps them in the Actions cache, and annotates the lines it
finds words on:

```yaml
- uses: actions/checkout@v7
- uses: santi020k/tilde@v0.6.0
```

| Input               | Default                 | What it does                                            |
| ------------------- | ----------------------- | ------------------------------------------------------- |
| `version`           | the release of the ref  | The release to install, like `1.0.0`, or `latest`       |
| `args`              | `check --format github` | What to run after `tilde`; empty only installs          |
| `working-directory` | `.`                     | Where to run tilde                                      |
| `languages`         | `true`                  | Install and cache the languages that `tilde.toml` names |

Its output `version` is the version it installed. `santi020k/tilde@v1` follows the latest 1.x
release instead of one version. Elsewhere, install tilde and run the same commands:

```sh
curl -fsSL https://tilde.santi020k.com/install.sh | sh -s -- v0.6.0
tilde install    # does nothing when tilde.toml names only built-in languages
tilde check
```

When tilde is in the project's development dependencies, install those instead, then run
`pnpm exec tilde install` and `pnpm exec tilde check`.

## Before a commit

Files named on the command line follow `tilde.toml` too, so a hook can pass every staged file. With
[lint-staged](https://github.com/lint-staged/lint-staged):

```json
{
  "lint-staged": {
    "*": "tilde check"
  }
}
```

With [pre-commit](https://pre-commit.com), the `tilde` hook builds tilde with Cargo the first time,
and `tilde-system` runs the one already installed:

```yaml
repos:
  - repo: https://github.com/santi020k/tilde
    rev: v0.6.0
    hooks:
      - id: tilde
```

## Moving from cspell

```sh
tilde import cspell.config.yaml   # writes tilde.toml and lists what did not carry over
tilde install                     # downloads the languages it names
tilde check
```

The import carries over the languages and the accent policy that cspell applied, `words`,
`ignoreWords`, `flagWords`, `dictionaries`, `dictionaryDefinitions`, `ignorePaths`,
`ignoreRegExpList`, `overrides`, `files`, `minWordLength`, and `enableGlobDot`. A cspell dictionary
like `golang` or `typescript` becomes the built-in one that has its words. Without `files`, it
takes the files to check from the cspell script in the `package.json` beside the configuration.
`cspell:` comments keep working, so no file needs to change.

When `tilde check` agrees, remove cspell: its configuration and `.cspellcache`, the package and its
scripts, and any recommendation of its editor extension, which would underline the project's words
without its configuration. In a JavaScript project, `@santi020k/tilde` takes the place of the
package, and `tilde check` the place of its scripts.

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

The task declares no `inputs`, so Quality runs it every time instead of reusing a cached pass. A
whole project takes tilde well under a second, and an update of tilde then never meets a result
from the version before.

In GitHub Actions, the tilde action with empty `args` installs tilde and its languages before
Quality runs:

```yaml
- uses: santi020k/tilde@v0.6.0
  with:
    args: ""
```

## From another tool

Editors, hooks, and tools like Quality can rely on this:

- Run `tilde check --format json` from the directory that paths in the report should start from,
  with files or directories after it, or nothing to check everything. tilde reads the nearest
  `tilde.toml` at or above that directory.
- Named files follow `files` in `tilde.toml`, and binary files are skipped. Naming `tilde.toml` or
  one of its word lists checks every file, because a change there can turn a word unknown anywhere,
  so a tool can pass the files that changed and nothing more.
- It exits with 0 when every word is known, 1 when it finds words, and 2 when it cannot run. With 2
  there is no report, and standard error says why, like a language to install.

Each line of the report is a JSON object. A finding:

```jsonl
{"type":"finding","path":"docs/a.md","line":3,"column":4,"rule":"unknown-word","word":"recieve","message":"Unknown word `recieve`","suggestions":["receive","relieve"]}
```

`path` uses `/` on every system and starts from the directory tilde ran in. `line` and `column`
count from 1, and `column` counts characters. `rule` is `unknown-word` or `forbidden-word`, and for
a forbidden word `suggestions` are the replacements in `flag-words`. `message` leaves the
suggestions out, so it stays the same when dictionaries change: use it to match findings across
versions, as a baseline does.

The summary comes last:

```jsonl
{"type":"summary","version":1,"files":12,"findings":1}
```

`files` counts the files checked. A report that has no summary, or whose summary counts other
findings, was cut short.

Later versions may add fields and rules, so ignore the ones you do not know. `version` changes only
when a field changes meaning or goes away.

`tilde install` downloads the languages that `tilde.toml` names and does nothing when there are
none, so CI can always run it. It keeps them in `TILDE_CACHE_DIR`, by default `~/.cache/tilde` or
`%LOCALAPPDATA%\tilde` on Windows, which CI can cache between runs. `tilde --version` prints the
version, like `tilde 0.6.0`.

To accept a word that a finding names, run `tilde ignore <word>`.

## Stability

tilde follows [semantic versioning](https://semver.org). Within a major version:

- A `tilde.toml` that one release reads, every later release reads the same way. New keys may
  appear.
- `tilde:` and `cspell:` comments keep working.
- Commands and their options keep their names and meanings, and `check` keeps its exit codes.
- The JSON report keeps `version` 1 and every field above. New fields may appear.
- A project that passes keeps passing, unless it has a misspelling that a release learns to find.
  Dictionaries and languages update in minor releases, and the changelog says when one drops
  words. A new rule that reports words in projects that pass comes behind a setting.

The wording of the `human` and `github` formats, suggestions, and notes from `tilde import` may
change in any release.

## Building the dictionaries

`dictionaries/build.sh` rebuilds the embedded dictionaries from installed cspell packages, or only
those it names. Add words that the upstream lists lack to `dictionaries/extra.txt`. See
[THIRD_PARTY.md](THIRD_PARTY.md) for licenses.

Before a release, `scripts/parity.sh <projects>` runs tilde beside cspell on projects that use
cspell, without changing them, and exits with 1 when tilde finds words in a project that cspell
passes.

## Releasing

A pull request that changes what users get adds a change file with `pnpm changeset`, as
[.changeset/README.md](.changeset/README.md) describes. Once it merges, the Release PR workflow
opens or updates a pull request named `chore: release tilde`, which raises the version from the
pending change files and writes their entries into [CHANGELOG.md](CHANGELOG.md). Merging that pull
request builds and tests tilde for every platform, and installs it from its npm packages. Then it
publishes `@santi020k/tilde` and a package for each binary to npm, `tilde-cli` to crates.io, and
the GitHub release with the version's changelog section as its notes. npm and crates.io come first,
so a run that stops there publishes no release. Fix a failed run with "Re-run failed jobs": npm and
crates.io get only what they do not have yet. A pull request that changes the installers or the npm
packages runs the same tests without publishing, and CI builds the crate from its packaged files on
every pull request.

`pnpm version-packages` prepares the same version locally. It sets the version in `package.json`,
`Cargo.toml`, `Cargo.lock`, and the install commands in this README, the installers, and on the
site. `pnpm check:versions` checks that they agree, and CI runs it on every pull request.

### Setting up npm

npm publishes through trusted publishing, so no npm token is stored. It cannot create a package,
so before the first release on npm each package gets a `0.0.0` placeholder by hand, and
`release.yml` as its trusted publisher, in the `npm` environment, which deploys from `main` only.
Do it right before the release pull request merges, because npm drops a trusted publisher that has
not published within 2 days:

```sh
for package in tilde tilde-darwin-arm64 tilde-darwin-x64 tilde-linux-arm64-gnu tilde-linux-x64-gnu tilde-win32-x64; do
  directory=$(mktemp -d)
  printf '{"name":"@santi020k/%s","version":"0.0.0","repository":{"type":"git","url":"git+https://github.com/santi020k/tilde.git"}}\n' "$package" > "$directory/package.json"
  printf '# @santi020k/%s\n\nA placeholder. Install a later version of @santi020k/tilde.\n' "$package" > "$directory/README.md"
  (cd "$directory" && npm publish --access public)
  npx npm@12 trust github "@santi020k/$package" --repo santi020k/tilde --file release.yml --env npm --allow-publish
done
```

After the release, deprecate each placeholder with
`npm deprecate @santi020k/<package>@0.0.0 "Placeholder. Install a later version."`

### Setting up crates.io

crates.io publishes through trusted publishing too, so no crates.io token is stored. It cannot
create a crate either, so before the first release on crates.io, `tilde-cli` gets a `0.0.0`
placeholder by hand, with a token from `cargo login`:

```sh
directory=$(mktemp -d)
mkdir "$directory/src"
touch "$directory/src/lib.rs"
cat > "$directory/Cargo.toml" <<'TOML'
[package]
name = "tilde-cli"
version = "0.0.0"
edition = "2024"
description = "A placeholder. Install a later version of tilde-cli."
license = "MIT"
repository = "https://github.com/santi020k/tilde"
TOML
(cd "$directory" && cargo publish)
```

Then, in the crate's settings on crates.io, add a trusted publisher for GitHub with the repository
`santi020k/tilde`, the workflow `release.yml`, and the environment `crates-io`. Add that
environment to the repository, deploying from `main` only, like `npm`. After the release, yank the
placeholder with `cargo yank --version 0.0.0 tilde-cli`.
