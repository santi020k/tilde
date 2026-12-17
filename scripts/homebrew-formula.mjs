// Writes the Homebrew formula of tilde, for santi020k/homebrew-tap, from the release archives that
// release.yml builds:
//   node scripts/homebrew-formula.mjs <archives directory> [base URL] > tilde.rb
// The archives are downloaded from the base URL, by default the GitHub release of the version in
// package.json, where Homebrew reads the version from the URL. A test passes the archives directory as a
// file:// URL to install them without a release, and the formula then names the version.
import { readFile } from "node:fs/promises";
import { join } from "node:path";

const platforms = [
  { system: "macos", machine: "arm", target: "aarch64-apple-darwin" },
  { system: "macos", machine: "intel", target: "x86_64-apple-darwin" },
  { system: "linux", machine: "arm", target: "aarch64-unknown-linux-gnu" },
  { system: "linux", machine: "intel", target: "x86_64-unknown-linux-gnu" },
];

const [archives, baseUrl] = process.argv.slice(2);

if (!archives) {
  console.error("Usage: node scripts/homebrew-formula.mjs <archives directory> [base URL]");
  process.exit(2);
}

const { version } = JSON.parse(await readFile("package.json", "utf8"));
const base = baseUrl ?? `https://github.com/santi020k/tilde/releases/download/v${version}`;

// The checksum file names the archive after its digest, as sha256sum and shasum write it.
async function digest(asset) {
  const listed = (await readFile(join(archives, `${asset}.sha256`), "utf8")).split(/\s+/u)[0].toLowerCase();

  if (!/^[0-9a-f]{64}$/u.test(listed)) throw new Error(`${asset}.sha256 has no SHA-256 digest.`);

  return listed;
}

async function block(system) {
  const machines = await Promise.all(
    platforms
      .filter((platform) => platform.system === system)
      .map(async (platform) => {
        const asset = `tilde-${platform.target}.tar.gz`;

        return [
          `    on_${platform.machine} do`,
          `      url "${base}/${asset}"`,
          `      sha256 "${await digest(asset)}"`,
          "    end",
        ];
      }),
  );

  return [`  on_${system} do`, ...machines.flat(), "  end"].join("\n");
}

process.stdout.write(`# typed: strict
# frozen_string_literal: true

# Formula for tilde, written by scripts/homebrew-formula.mjs in santi020k/tilde for each release.
class Tilde < Formula
  desc "Fast spell checker for source code and documentation"
  homepage "https://tilde.santi020k.com"
${baseUrl ? `  version "${version}"\n` : ""}  license "MIT"

${await block("macos")}

${await block("linux")}

  def install
    bin.install "tilde"
  end

  test do
    assert_equal "tilde #{version}", shell_output("#{bin}/tilde --version").strip
    (testpath/"notes.md").write "A sentense with a typo.\\n"
    assert_match "sentense", shell_output("#{bin}/tilde check notes.md", 1)
  end
end
`);
