// Copies the version in package.json, which `changeset version` raises, to every file that names it.
// With --check, it changes nothing and exits with 1 when a file names another version.
import { readFile, writeFile } from "node:fs/promises";

const VERSION = String.raw`(\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?)`;
// The commands that install a version. The ones that install the latest release name none.
const install = ["sh -s -- v{version}", 'TILDE_VERSION = "v{version}"', "tilde-cli@{version}"];
// The action and the pre-commit hook, by their tags.
const action = ["santi020k/tilde@v{version}", "rev: v{version}"];

// Each pattern must match at least once, so a file that stops naming the version is noticed.
const files = [
  { file: "Cargo.toml", patterns: ['^version = "{version}"$'] },
  { file: "Cargo.lock", patterns: ['^name = "tilde-cli"\nversion = "{version}"$'] },
  { file: "README.md", patterns: [...install, ...action, "like `tilde {version}`"] },
  { file: "install.sh", patterns: ["install.sh v{version}", "sh -s -- v{version}"] },
  { file: "install.ps1", patterns: ['TILDE_VERSION = "v{version}"'] },
  { file: "site/src/content/docs.md", patterns: [...install, ...action, "like `tilde {version}`"] },
  { file: "site/src/pages/index.astro", patterns: [action[0]] },
];

const check = process.argv.includes("--check");
const { version } = JSON.parse(await readFile("package.json", "utf8"));

if (!new RegExp(`^${VERSION}$`, "u").test(version ?? "")) {
  throw new Error(`package.json has no valid version: ${version}`);
}

// Turns `^text {version}$` into a regular expression whose only group is the version.
function pattern(text) {
  const start = text.startsWith("^") ? "^" : "";
  const end = text.endsWith("$") ? "$" : "";
  const body = text.slice(start.length, text.length - end.length);
  const source = body
    .split("{version}")
    .map((part) => part.replace(/[.*+?^${}()|[\]\\]/gu, String.raw`\$&`))
    .join(VERSION);

  return new RegExp(start + source + end, "gmu");
}

const missing = [];
const results = await Promise.all(
  files.map(async ({ file, patterns }) => {
    const current = (await readFile(file, "utf8")).replace(/\r\n/gu, "\n");
    let updated = current;

    for (const text of patterns) {
      let found = false;

      updated = updated.replace(pattern(text), (match, named) => {
        found = true;

        return match.replace(named, version);
      });

      if (!found) missing.push(`${file}: ${text}`);
    }

    return { file, current, updated };
  }),
);
const changed = results.filter(({ current, updated }) => current !== updated);
const stale = changed.map(({ file }) => file);

if (!check) await Promise.all(changed.map(({ file, updated }) => writeFile(file, updated)));

if (missing.length > 0) {
  console.error(`These files no longer name the version where expected:\n  ${missing.join("\n  ")}`);
  process.exit(1);
}

const changelog = await readFile("CHANGELOG.md", "utf8");

if (!changelog.split(/\r?\n/u).includes(`## ${version}`)) {
  console.error(`CHANGELOG.md has no section for ${version}.`);
  process.exit(1);
}

if (check && stale.length > 0) {
  console.error(`These files name another version than ${version}:\n  ${stale.join("\n  ")}`);
  console.error("Run `pnpm version-packages`, or `node scripts/sync-version.mjs` after changing package.json.");
  process.exit(1);
}

console.log(
  stale.length > 0 ? `Set version ${version} in ${stale.join(", ")}.` : `Every file names version ${version}.`,
);
