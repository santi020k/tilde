// Writes every logo file from brand.mjs: `pnpm brand`.
import { readFileSync } from "node:fs";
import { mkdir, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import opentype from "opentype.js";
import sharp from "sharp";
import { colors, drawSign, drawSymbol, drawWordmark, wordmark } from "./brand.mjs";

const { pink, red, ink, paper } = colors;
const require = createRequire(import.meta.url);
const open = (path) => {
  const file = readFileSync(require.resolve(path));
  return opentype.parse(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength));
};
const black = open("@fontsource/gabarito/files/gabarito-latin-900-normal.woff");
const medium = open("@fontsource/gabarito/files/gabarito-latin-500-normal.woff");

// Outlines text, so the artwork looks the same wherever it is shown.
const text = (value, x, y, size, fill, font = medium) =>
  `<path fill="${fill}" d="${font.getPath(value, x, y, size).toPathData(1)}"/>`;

const svg = (width, height, label, body, attributes = "") =>
  `<svg xmlns="http://www.w3.org/2000/svg" ${attributes}viewBox="0 0 ${width} ${height}" role="img" aria-label="${label}">\n  ${body}\n</svg>\n`;

/** Letters that carry a tilde. Keep this order: others spell words that do not belong in a logo. */
const carriers = (x, baseline, size, fill) => {
  let shapes = "";
  let position = x;
  for (const letter of ["n", "o", "a"]) {
    const glyph = black.charToGlyph(letter);
    const box = glyph.getBoundingBox();
    const unit = size / black.unitsPerEm;
    const scale = size / 100;
    const middle = position + ((box.x1 + box.x2) / 2) * unit;
    shapes += text(letter, position, baseline, size, fill, black);
    shapes += drawSign(middle - 25 * scale, baseline - 0.52 * size - 27 * scale, scale, red);
    position += glyph.advanceWidth * unit;
  }
  return shapes;
};

const icon = (radius) =>
  svg(64, 64, "tilde", `<rect width="64" height="64" rx="${radius}" fill="${pink}"/>\n  ${drawSymbol({ ink, accent: red })}`, 'width="512" height="512" ');

const logo = (inkColor) => svg(wordmark.width, wordmark.height, "tilde", drawWordmark({ ink: inkColor, accent: red }));

const tagline = "A spell checker that reads code.";
const hero = (background, inkColor) =>
  svg(
    1200,
    360,
    `tilde: ${tagline}`,
    `<clipPath id="edges"><rect width="1200" height="360" rx="24"/></clipPath>
  <g clip-path="url(#edges)">
  <rect width="1200" height="360" fill="${background}"/>
  <g transform="translate(72 92) scale(1.45)">${drawWordmark({ ink: inkColor, accent: red })}</g>
  ${text(tagline, 74, 278, 34, inkColor)}
  ${carriers(632, 318, 330, inkColor)}
  </g>`,
    'width="1200" height="360" ',
  );

const social = svg(
  1200,
  630,
  "tilde",
  `<rect width="1200" height="630" fill="${pink}"/>
  <g transform="translate(72 64) scale(1.5)">${drawWordmark({ ink, accent: red })}</g>
  ${text(tagline, 74, 262, 46, ink)}
  ${carriers(484, 640, 420, ink)}`,
);

const site = new URL("../public/", import.meta.url);
const readme = new URL("../../docs/assets/readme/", import.meta.url);
await mkdir(readme, { recursive: true });
await Promise.all([
  writeFile(new URL("favicon.svg", site), icon(15)),
  writeFile(new URL("symbol.svg", site), svg(64, 64, "tilde", drawSymbol({ ink, accent: red }))),
  writeFile(new URL("logo-light.svg", site), logo(ink)),
  writeFile(new URL("logo-dark.svg", site), logo(paper)),
  writeFile(new URL("hero-light.svg", readme), hero(pink, ink)),
  writeFile(new URL("hero-dark.svg", readme), hero(ink, paper)),
  sharp(Buffer.from(icon(0))).resize(180).png().toFile(fileURLToPath(new URL("apple-touch-icon.png", site))),
  sharp(Buffer.from(icon(15))).resize(512).png().toFile(fileURLToPath(new URL("icon-512.png", site))),
  sharp(Buffer.from(social)).resize(1200).png({ palette: true }).toFile(fileURLToPath(new URL("og.png", site))),
]);
