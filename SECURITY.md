# Security policy

## Supported versions

Security fixes go into the latest release of the current major version.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting for this repository, and do not open a public issue
with the details. Include the version, the impact, steps to reproduce it, and any fix you suggest.
Expect an answer within seven days.

## What tilde trusts

- `tilde check` reads files and never uses the network.
- `tilde install` and `tilde add` download only the exact language packages that the release names,
  from the npm registry or `TILDE_NPM_REGISTRY`, and refuse any whose SHA-512 checksum differs. A
  download stops at 64 MiB.
- `install.sh` and the GitHub Action check the SHA-256 checksum that the release publishes beside
  each binary. A checksum protects the download, not the origin: it comes from the same release.
