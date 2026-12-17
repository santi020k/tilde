# Changelog

## 1.1.0

### Minor Changes

- `tilde check --cache` checks only the files that changed since its last run and reuses the results
  of the rest. On a project of 9,000 files, a run that finds nothing changed takes 0.03 seconds
  instead of 0.3, and a quarter of the work when the cache comes from another checkout, as in CI. A
  file is checked again when its text, `tilde.toml` or one of its word lists, or the release of tilde
  changes, and the report is the same as without the cache. The cache is kept in `TILDE_CACHE_DIR`, or
  where `--cache-location` says. The README's Quality task now runs `tilde check --cache`, and a new
  section shows how Turborepo can skip the packages whose files did not change. Binary files are also
  read only as far as it takes to tell that they are binary.

### Patch Changes

- `tilde check` is fast again on generated files that keep whole documents on one long line, with
  `cspell:` or `tilde:` comments inside them. One such 15 MB file took 19 seconds and now takes 2.
  Suggestions for unknown words are worked out on every core, so a project with many of them, as
  before its own words are added, is checked several times faster.

## 1.0.0

### Major Changes

- tilde 1.0. Within a major version, `tilde.toml`, `tilde:` and `cspell:` comments, commands, exit
  codes, and the JSON report keep working as they do now, and a project that passes keeps passing.
  [Stability](https://github.com/santi020k/tilde#stability) lists what may still change.

### Minor Changes

- Run tilde in GitHub Actions with `uses: santi020k/tilde@v1`, or a version like `@v1.0.0`. It
  installs tilde and the languages that `tilde.toml` names, keeps them in the Actions cache, and
  annotates the lines with words to fix. With pre-commit, the `tilde` hook builds tilde and
  `tilde-system` runs the one installed.
- Check Go, C and C++, C#, F#, PHP, Ruby, SQL, Lua, Dart, PowerShell, LaTeX, Terraform, Haskell,
  Scala, Elixir, R, Julia, Zig, and Makefiles with their own dictionaries, built in. A file gets them
  by its extension, in any case, or by its name, like `Makefile`, `Gemfile`, or `go.mod`. Svelte
  words apply with the rest of `web`, and Python files also know the words of data science.
- Check Russian, Ukrainian, Bulgarian, Macedonian, Serbian in Cyrillic, and Greek, and English as
  written in Australia and Canada, French in its 1990 spelling, Lithuanian, and Norwegian Nynorsk.
  Words in Cyrillic or Greek are checked only in files whose languages are written in that script,
  and skipped everywhere else, as before.
- `tilde import` turns cspell dictionaries like `golang`, `typescript`, and `csharp` into the built-in
  ones that have their words, and leaves out those that tilde uses in every file.
- Know more words of tools and files, like `vite`, `venv`, `pyproject`, `gpgsign`, `Podfile`, and
  `tfvars`, and more names from Rust's standard library in Rust files.

### Patch Changes

- A dictionary of the project's own may take the name of a built-in one, like `sql` or `php`, as in
  cspell. A project that named one that way, or imported one from cspell, keeps working now that tilde
  has built-in dictionaries by those names.
- `tilde import` keeps accents optional in a language that every file uses when an override also
  names it, as cspell does outside that override, and notes the override where cspell needed them.

## 0.6.0

### Minor Changes

- Add tilde to a JavaScript project with `pnpm add -D @santi020k/tilde`, which installs only the
  binary for its platform. The installer is shorter,
  `curl -fsSL https://tilde.santi020k.com/install.sh | sh`, installs the latest release when no
  version is given, and has a PowerShell version for Windows:
  `irm https://tilde.santi020k.com/install.ps1 | iex`. With Rust, install it from crates.io with
  `cargo install tilde-cli --locked`, or download the release binary with `cargo binstall tilde-cli`.
  Both install the `tilde` command.

## 0.5.0

- Check 25 more languages, from Catalan to Turkish, with the regional forms of German and
  Portuguese. `tilde add es` installs a language and adds it to `tilde.toml`, `tilde install`
  installs the languages that `tilde.toml` names, and `tilde languages` lists them. `tilde check`
  never uses the network.
- Name a language by its locale or its cspell dictionary, like `de_DE`, `pl-PL`, or `no` for
  Norwegian Bokmål.
- Accept compound words, like `Spracheinstellungen`, in the languages that mark the parts they join,
  and Turkish capitals, like `IŞIK` for `ışık`.
- Set `languages` in an override to replace the main list in its files.
- Set `require-accents = false` to accept words of installed languages without their accents, like
  `cesky` for `český`, or list the languages that need them, like `require-accents = ["fr"]`.
- `tilde import` sets up these languages, and the languages of each override, instead of pointing to
  packages in `node_modules`, and keeps the accent policy of the cspell packages for German, Danish,
  Dutch, Norwegian, and Slovenian. Run `tilde install` after it.
- Suggest words with the letters of these languages, and read Catalan words like `col·lecció` whole.
- `tilde import` reads the files to check from the cspell script in `package.json`, with its `--dot`
  and `--exclude` options. It says so when scripts disagree or cannot be read.
- Accept the words a project uses with `tilde ignore Kubernetes`, which adds them to `words` in
  `tilde.toml` and starts one when there is none. `tilde words --plain` lists unknown words without
  their counts, ready to review and pass to it.
- Report words that a project forbids, even where a dictionary has them, with `flag-words`, like
  `whitelist->allowlist`. Their findings have the rule `forbidden-word`. `tilde import` carries over
  cspell's `flagWords`.
- Agree with cspell on the projects it already passes:
  - With `require-accents = false`, accents are optional in `words`, in word lists, and in every
    dictionary, so `seleccion` matches `selección` and `Pérez` matches `Perez`. `tilde import` sets
    it whenever cspell ignored accents, also without other languages.
  - Read `FFprobe`, `JLkotlin`, and `WIDTHxHEIGHT` with their run of capitals kept whole when that
    makes them known words.
  - Skip alphabets like `ABC…xyz0123456789+/` and keys in URL-safe Base64.
  - Accept npm hooks like `prelint` in `package.json`.
  - Add the `aws` and `cryptocurrencies` dictionaries, which apply to every file.
  - Match accents typed as separate combining marks, like a decomposed `Ángela`.
- Prepare for tools that run tilde, like Quality:
  - Each JSON finding has a `message` that names its rule and word. It leaves the suggestions out,
    so it stays the same when dictionaries change, and a baseline can match on it.
  - Naming `tilde.toml` or one of its word lists checks every file, since taking a word out of a
    list can make it unknown anywhere. A tool that passes only the files that changed now catches
    that.
  - The README and the site describe what such a tool can rely on: arguments, exit codes, every
    JSON field, and when the report's `version` changes.

## 0.2.1

- Publish the binaries of 0.2.0, whose release stopped before it published any. All of the changes
  listed under [0.2.0](https://github.com/santi020k/tilde/blob/v0.2.1/CHANGELOG.md#020) are in this
  release.

## 0.2.0

- Check only some files with `include` under `[files]`.
- Ignore patterns in some files with `ignore-patterns` in an override.
- `tilde import` carries over `files`, `minWordLength`, `enableGlobDot`, and the languages and ignored
  patterns of an override. It now lists each setting it leaves out that can change the results.
- Accept Spanish written without accents, like `codigo`, with `require-accents = false` on a
  dictionary. Accents are still required by default. `tilde import` keeps the policy that cspell
  applied.
- Add 113 common technical words, including `wordmark`, `lockfile`, `pipefail`, and `favicons`.
- Publish a Windows binary. The installer runs in Git Bash.
- Name the package to install when a cspell dictionary is missing.
- Count a file once when the paths passed to `check` overlap.

## 0.1.0

- First release.
