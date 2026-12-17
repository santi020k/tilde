#!/usr/bin/env node
// Runs the tilde binary from the package that npm installed for this platform, like
// `@santi020k/tilde-darwin-arm64`. scripts/npm-packages.mjs names the packages the same way.
import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);

// glibc reports its version and musl does not. Only glibc builds are published for Linux.
function libc() {
  if (process.platform !== "linux") return "";

  process.report.excludeNetwork = true;

  return process.report.getReport().header.glibcVersionRuntime ? "-gnu" : "-musl";
}

const name = `@santi020k/tilde-${process.platform}-${process.arch}${libc()}`;
const file = process.platform === "win32" ? "tilde.exe" : "tilde";
let binary;

try {
  binary = require.resolve(`${name}/${file}`);
} catch {
  process.stderr.write(
    `${name} is not installed, so there is no tilde binary to run. tilde has binaries for macOS and for ` +
      "Linux with glibc, on arm64 and x64, and for Windows on x64. On one of these, install optional " +
      "dependencies too. Other ways to install tilde: https://tilde.santi020k.com/docs/#install\n",
  );
  process.exit(2);
}

const result = spawnSync(binary, process.argv.slice(2), { stdio: "inherit", windowsHide: true });

if (result.error) {
  process.stderr.write(`Could not run ${binary}: ${result.error.message}\n`);
  process.exit(2);
}

// Ends the same way as tilde: with its exit code, or with the signal that stopped it.
if (result.signal) process.kill(process.pid, result.signal);

process.exit(result.status ?? 2);
