// Writes each change file as one changelog entry, in the words of the change file. Lines after the
// first stay part of the entry, so a long description can wrap.
export function getReleaseLine(changeset, type) {
  if (!["major", "minor", "patch"].includes(type)) throw new Error(`Unknown release type: ${type}`);

  const summary = typeof changeset.summary === "string" ? changeset.summary.trim() : "";

  if (!summary) throw new Error(`Change file ${changeset.id} does not describe the change`);

  return summary
    .split(/\r?\n/u)
    .map((line, index) => (line ? `${index === 0 ? "- " : "  "}${line}` : ""))
    .join("\n");
}

// tilde has no packages that depend on it in this repository, so there is nothing to list.
export function getDependencyReleaseLine() {
  return "";
}

export default { getReleaseLine, getDependencyReleaseLine };
