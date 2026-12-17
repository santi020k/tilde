# Changelog

## 0.3.0

- `tilde import` reads the files to check from the cspell script in `package.json`, with its `--dot`
  and `--exclude` options. It says so when scripts disagree or cannot be read.

## 0.2.0

- Check only some files with `include` under `[files]`.
- Ignore patterns in some files with `ignore-patterns` in an override.
- `tilde import` carries over `files`, `minWordLength`, `enableGlobDot`, and the languages and ignored
  patterns of an override. It now lists every setting that it leaves out.
- Accept Spanish written without accents, like `codigo`, with `require-accents = false` on a
  dictionary. Accents are still required by default. `tilde import` keeps the policy that cspell
  applied.
- Add 113 common technical words, including `wordmark`, `lockfile`, `pipefail`, and `favicons`.
- Publish a Windows binary. The installer runs in Git Bash.
- Name the package to install when a cspell dictionary is missing.
- Count a file once when the paths passed to `check` overlap.

## 0.1.0

- First release.
