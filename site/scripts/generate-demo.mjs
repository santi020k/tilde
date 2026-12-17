// Records what tilde really reports for the homepage sample: `cargo build --release && pnpm demo`.
import { spawnSync } from "node:child_process";
import { writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

const demo = new URL("../src/demo/", import.meta.url);
const tilde = fileURLToPath(new URL("../../target/release/tilde", import.meta.url));
// An explicit configuration, so the repository's own tilde.toml does not exclude the sample.
const { status, stdout, stderr } = spawnSync(
  tilde,
  ["check", "--config", "demo.toml", "--format", "json", "cache.rs"],
  { cwd: fileURLToPath(demo), encoding: "utf8" },
);
if (status !== 1) throw new Error(`tilde exited with ${status}: ${stderr}`);
const findings = stdout
  .trim()
  .split("\n")
  .map((line) => JSON.parse(line))
  .filter((record) => record.type === "finding");
await writeFile(new URL("findings.json", demo), `${JSON.stringify(findings, null, 2)}\n`);
