# tilde

A fast spell checker for source code and documentation. It reads identifiers the way they are
written, knows the words of software, and checks thousands of files in under a second. It reads
cspell configurations and comments, so a project can move from cspell with one command. The
documentation is at [tilde.santi020k.com](https://tilde.santi020k.com/docs/).

## Install

Add it next to your other development tools, so that everyone on the project and CI run the same
version:

```sh
pnpm add -D @santi020k/tilde
```

npm installs the binary for your platform from an optional dependency, like
`@santi020k/tilde-darwin-arm64`, and runs no install script. There are binaries for macOS and for
Linux with glibc, on arm64 and x64, and for Windows on x64.

## Use

Run it from a script in `package.json`:

```json
{
  "scripts": {
    "spell": "tilde check"
  }
}
```

To move from cspell, run `pnpm exec tilde import cspell.config.yaml`, which writes `tilde.toml` and
lists what did not carry over. To try tilde without adding it, run `npx @santi020k/tilde check`.

## License

MIT. The dictionaries built into tilde keep their own licenses, which `THIRD_PARTY.md` in each
binary package lists.
