---
"tilde": minor
---

Run tilde in GitHub Actions with `uses: santi020k/tilde@v1`, or a version like `@v1.0.0`. It
installs tilde and the languages that `tilde.toml` names, keeps them in the Actions cache, and
annotates the lines with words to fix. With pre-commit, the `tilde` hook builds tilde and
`tilde-system` runs the one installed.
