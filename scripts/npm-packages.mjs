// Writes the npm packages of tilde from the release archives that release.yml builds:
//   node scripts/npm-packages.mjs <archives directory> <output directory>
// Each binary gets a package that only its platform installs, like `@santi020k/tilde-darwin-arm64`, and
// `@santi020k/tilde` lists them as optional dependencies and runs the right one with npm/tilde.js.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmod, copyFile, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";

// npm/tilde.js finds a binary by the same name: `@santi020k/tilde-${process.platform}-${process.arch}`, with
// `-gnu` on Linux with glibc.
const platforms = [
  { target: "aarch64-apple-darwin", os: "darwin", cpu: "arm64", label: "macOS on arm64" },
  { target: "x86_64-apple-darwin", os: "darwin", cpu: "x64", label: "macOS on x64" },
  { target: "aarch64-unknown-linux-gnu", os: "linux", cpu: "arm64", libc: "glibc", label: "Linux on arm64" },
  { target: "x86_64-unknown-linux-gnu", os: "linux", cpu: "x64", libc: "glibc", label: "Linux on x64" },
  { target: "x86_64-pc-windows-msvc", os: "win32", cpu: "x64", label: "Windows on x64" },
];

const [archives, output] = process.argv.slice(2);

if (!archives || !output) {
  console.error("Usage: node scripts/npm-packages.mjs <archives directory> <output directory>");
  process.exit(2);
}

const { version } = JSON.parse(await readFile("package.json", "utf8"));
const shared = {
  homepage: "https://tilde.santi020k.com",
  bugs: "https://github.com/santi020k/tilde/issues",
  repository: { type: "git", url: "git+https://github.com/santi020k/tilde.git" },
  license: "MIT",
  author: "santi020k",
  publishConfig: { access: "public" },
};
const packageName = ({ os, cpu, libc }) => `@santi020k/tilde-${os}-${cpu}${libc === "glibc" ? "-gnu" : ""}`;

async function writeJson(file, value) {
  await writeFile(file, `${JSON.stringify(value, null, 2)}\n`);
}

// Unpacks a release archive after checking it against the SHA-256 checksum published beside it.
async function unpack(asset, directory) {
  const archive = await readFile(join(archives, asset));
  const listed = (await readFile(join(archives, `${asset}.sha256`), "utf8")).split(/\s+/u)[0].toLowerCase();
  const digest = createHash("sha256").update(archive).digest("hex");

  if (digest !== listed) throw new Error(`${asset} does not match its checksum: expected ${listed}, got ${digest}.`);

  // GNU tar reads `C:` in an archive path as a host name, so the archive goes in on stdin.
  const result = spawnSync("tar", ["-xzf", "-", "-C", directory], { input: archive });

  if (result.status !== 0) throw new Error(`Could not unpack ${asset}: ${result.stderr}`);
}

async function platformPackage(platform) {
  const name = packageName(platform);
  const directory = join(output, name.slice("@santi020k/".length));
  const binary = platform.os === "win32" ? "tilde.exe" : "tilde";

  await mkdir(directory, { recursive: true });
  await unpack(`tilde-${platform.target}.tar.gz`, directory);
  await chmod(join(directory, binary), 0o755);
  // The archive's README describes the whole project; this package gets one of its own.
  await rm(join(directory, "README.md"), { force: true });
  await writeJson(join(directory, "package.json"), {
    name,
    version,
    description: `The tilde binary for ${platform.label}. Install @santi020k/tilde, which runs it.`,
    ...shared,
    os: [platform.os],
    cpu: [platform.cpu],
    ...(platform.libc ? { libc: [platform.libc] } : {}),
    files: [binary, "THIRD_PARTY.md"],
    preferUnplugged: true,
  });
  await writeFile(
    join(directory, "README.md"),
    `# ${name}\n\nThe binary of [tilde](https://tilde.santi020k.com), a fast spell checker for source code and ` +
      `documentation, for ${platform.label}. Install [\`@santi020k/tilde\`](https://www.npmjs.com/package/@santi020k/tilde) ` +
      "instead: it installs this package on this platform and runs it.\n",
  );

  return name;
}

await rm(output, { recursive: true, force: true });

const names = await Promise.all(platforms.map(platformPackage));

const main = join(output, "tilde");

await mkdir(join(main, "bin"), { recursive: true });
await copyFile("npm/tilde.js", join(main, "bin", "tilde.js"));
await chmod(join(main, "bin", "tilde.js"), 0o755);
await copyFile("npm/README.md", join(main, "README.md"));
await copyFile("LICENSE", join(main, "LICENSE"));
await writeJson(join(main, "package.json"), {
  name: "@santi020k/tilde",
  version,
  description: "A fast spell checker for source code and documentation",
  keywords: ["spelling", "spellcheck", "spell-checker", "cspell", "lint", "ci", "cli"],
  ...shared,
  type: "module",
  bin: { tilde: "bin/tilde.js" },
  files: ["bin"],
  engines: { node: ">=18" },
  optionalDependencies: Object.fromEntries(names.map((name) => [name, version])),
});

console.log(`Wrote @santi020k/tilde ${version} and ${names.length} binary packages to ${output}.`);
