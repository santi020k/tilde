# Changelog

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
