---
"tilde": minor
---

Add tilde to a JavaScript project with `pnpm add -D @santi020k/tilde`, which installs only the
binary for its platform. The installer is shorter,
`curl -fsSL https://tilde.santi020k.com/install.sh | sh`, installs the latest release when no
version is given, and has a PowerShell version for Windows:
`irm https://tilde.santi020k.com/install.ps1 | iex`. With Rust, install it from crates.io with
`cargo install tilde-cli --locked`, or download the release binary with `cargo binstall tilde-cli`.
Both install the `tilde` command.
