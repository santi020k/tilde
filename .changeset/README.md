# Change files

A pull request that changes what users get adds a change file here. It becomes the pull request's
entry in the changelog. Create one with:

```sh
pnpm changeset
```

Choose patch, minor, or major, and describe the change for the people who use tilde, like the
entries in [CHANGELOG.md](../CHANGELOG.md). CI asks for a change file when a pull request changes
`src/`, `dictionaries/`, `Cargo.toml`, the installers, or the npm launcher in `npm/`. When such a
change needs no release, add an empty one with `pnpm changeset --empty`.

After the pull request merges, a pull request named `chore: release tilde` collects the change
files into the next version. See [Releasing](../CONTRIBUTING.md#releasing).
