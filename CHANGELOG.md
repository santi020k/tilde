# Changelog

## 0.4.0

- Check 19 more languages: Croatian, Czech, Danish, Dutch, Esperanto, Finnish, Galician, German
  (Germany and Austria), Indonesian, Latvian, Norwegian Bokmål, Polish, Romanian, Serbian (Latin),
  Slovak, Slovenian, Swedish, and Turkish. `tilde languages` lists them.
- Accept compound words, like `Spracheinstellungen`, in the languages that mark the parts they join.
- Accept Turkish capitals, like `IŞIK` for `ışık`.
- `require-accents = false` covers the letters of every language, like `č` and `ł`, not only the
  accents of Western Europe.
- Find a language by its locale or its cspell name, like `de_DE`, `pl-PL`, or `no` for Norwegian
  Bokmål. `tilde import` sets these languages up, and keeps the accent policy of the cspell
  packages for German, Danish, Dutch, Norwegian, and Slovenian.
- Suggest words with the letters of every language.
- Installing a language takes far less memory, about 110 MB for Italian instead of 2.7 GB, and keeps
  one file for each language. Run `tilde install` again after updating, because tilde 0.4.0 does not
  read the languages that 0.3.0 installed.

## 0.3.0

- Check Catalan, French, Italian, Portuguese, and Spanish. `tilde add es` installs a language and adds
  it to `tilde.toml`, `tilde install` installs the languages that `tilde.toml` names, and
  `tilde languages` lists them. `tilde check` never uses the network.
- Set `languages` in an override to replace the main list in its files.
- Set `require-accents = false` to accept words of installed languages without their accents, or
  list the languages that need them, like `require-accents = ["fr"]`.
- `tilde import` sets up these languages, and the languages of each override, instead of pointing to
  packages in `node_modules`. Run `tilde install` after it.
- Suggest words with the accents of these languages, and read Catalan words like `col·lecció` whole.
- `tilde import` reads the files to check from the cspell script in `package.json`, with its `--dot`
  and `--exclude` options. It says so when scripts disagree or cannot be read.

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
