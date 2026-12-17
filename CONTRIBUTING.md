# Contributing

Install Rust 1.85 or later, Node.js 22.23.4 or later (CI uses 24), and pnpm through Corepack. Then:

```sh
corepack enable
pnpm install --frozen-lockfile
cargo test
cargo run -- check   # tilde checks its own spelling
pnpm lint            # pawl, for the scripts, the site, and Markdown
```

[Quality](https://quality.santi020k.com) runs all of these, and the site checks, as `quality.yml`
describes: `pnpm quality`. CI also runs `cargo test --release -- --ignored`, which installs every
language from the npm registry, and `cargo package`, which builds the crate from the files that
crates.io gets.

Add tests for a change in behavior. A pull request that changes what users get adds a change file,
as [.changeset/README.md](.changeset/README.md) describes. It becomes the pull request's entry in
[CHANGELOG.md](CHANGELOG.md), so write it for the people who use tilde.

## Building the dictionaries

`dictionaries/build.sh` rebuilds the embedded dictionaries from installed cspell packages, or only
those it names. Add words that the upstream lists lack to `dictionaries/extra.txt`. See
[THIRD_PARTY.md](THIRD_PARTY.md) for licenses.

## Comparing with cspell

Before a release, `scripts/parity.sh <projects>` runs tilde beside cspell on projects that use
cspell, without changing them, and exits with 1 when tilde finds words in a project that cspell
passes. It uses `target/release/tilde`, so run `cargo build --release` first.

## Releasing

Once a pull request with a change file merges, the Release PR workflow opens or updates a pull
request named `chore: release tilde`, which raises the version from the pending change files and
writes their entries into [CHANGELOG.md](CHANGELOG.md). Merging that pull request builds and tests
tilde for every platform, and installs it from its npm packages. Then it publishes
`@santi020k/tilde` and a package for each binary to npm, `tilde-cli` to crates.io, and the GitHub
release with the version's changelog section as its notes. npm and crates.io come first, so a run
that stops there publishes no release. Last, it moves the major tag of the action, like `v1`, to the
release. Fix a failed run with "Re-run failed jobs": npm and crates.io get only what they do not
have yet. A pull request that changes the installers or the npm packages runs the same tests without
publishing, and CI builds the crate from its packaged files on every pull request.

`pnpm version-packages` prepares the same version locally. It sets the version in `package.json`,
`Cargo.toml`, `Cargo.lock`, and the install commands in the README, the installers, and on the
site. `pnpm check:versions` checks that they agree, and CI runs it on every pull request.

### A new npm package

npm publishes through trusted publishing, so no npm token is stored. It cannot create a package, so
each package was created by hand before its first release, with a `0.0.0` placeholder and
`release.yml` as its trusted publisher, in the `npm` environment, which deploys from `main` only. A
new package, like a binary for another platform, needs the same steps. Take them right before the
release pull request merges, because npm drops a trusted publisher that has not published within 2
days:

```sh
for package in tilde-<platform>; do
  directory=$(mktemp -d)
  printf '{"name":"@santi020k/%s","version":"0.0.0","repository":{"type":"git","url":"git+https://github.com/santi020k/tilde.git"}}\n' "$package" > "$directory/package.json"
  printf '# @santi020k/%s\n\nA placeholder. Install a later version of @santi020k/tilde.\n' "$package" > "$directory/README.md"
  (cd "$directory" && npm publish --access public)
  npx npm@12 trust github "@santi020k/$package" --repo santi020k/tilde --file release.yml --env npm --allow-publish
done
```

After the release, deprecate each placeholder with
`npm deprecate @santi020k/<package>@0.0.0 "Placeholder. Install a later version."`

### crates.io

crates.io publishes through trusted publishing too, so no crates.io token is stored. Its trusted
publisher for `tilde-cli` is the repository `santi020k/tilde`, the workflow `release.yml`, and the
environment `crates-io`, which deploys from `main` only, like `npm`. crates.io cannot create a crate
through trusted publishing, so `tilde-cli` started as a `0.0.0` placeholder, published by hand and
then yanked. A new crate would need the same.
