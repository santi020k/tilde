// Writes every logo file from brand.mjs: `pnpm brand`.
import { readFileSync } from "node:fs";
import { mkdir, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import opentype from "opentype.js";
import sharp from "sharp";
import { colors, drawSymbol, drawWordmark, wordmark } from "./brand.mjs";

const { cobalt, cobaltBright, ink, paper, white } = colors;
const require = createRequire(import.meta.url);
const open = (path) => {
  const file = readFileSync(require.resolve(path));
  return opentype.parse(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength));
};
const medium = open("@fontsource/barlow/files/barlow-latin-500-normal.woff");

// Outlines text, so the artwork looks the same wherever it is shown.
const text = (value, x, y, size, fill, font = medium) =>
  `<path fill="${fill}" d="${font.getPath(value, x, y, size).toPathData(1)}"/>`;

const svg = (width, height, label, body, attributes = "") =>
  `<svg xmlns="http://www.w3.org/2000/svg" ${attributes}viewBox="0 0 ${width} ${height}" role="img" aria-label="${label}">\n  ${body}\n</svg>\n`;

const icon = (radius) =>
  svg(
    64,
    64,
    "tilde",
    `<rect width="64" height="64" rx="${radius}" fill="${cobalt}"/>\n  ${drawSymbol({ fill: white })}`,
    'width="512" height="512" ',
  );

const logo = ({ ink: inkColor, cursor }) =>
  svg(wordmark.width, wordmark.height, "tilde", drawWordmark({ ink: inkColor, cursor, cutout: white }));

const tagline = "A spell checker that reads code.";

/** Architectural cursor monument for hero and social cards. */
const monument = ({ x, y, scale, back, front, cutout }) =>
  `<g transform="translate(${x - 28} ${y + 24}) scale(${scale})">${drawSymbol({ fill: back, cutout: back })}</g>
  <g transform="translate(${x} ${y}) scale(${scale})">${drawSymbol({ fill: front, cutout })}</g>`;

const hero = ({ background, ink: inkColor, cursor, cutout, subtitle, back, front }) =>
  svg(
    1200,
    360,
    `tilde: ${tagline}`,
    `<clipPath id="edges"><rect width="1200" height="360" rx="24"/></clipPath>
  <g clip-path="url(#edges)">
  <rect width="1200" height="360" fill="${background}"/>
  ${monument({ x: 808, y: -14, scale: 6.1, back, front, cutout: background })}
  <g transform="translate(76 82) scale(1.48)">${drawWordmark({ ink: inkColor, cursor, cutout })}</g>
  ${text(tagline, 78, 274, 34, subtitle)}
  </g>`,
    'width="1200" height="360" ',
  );

const social = svg(
  1200,
  630,
  "tilde",
  `<rect width="1200" height="630" fill="${cobalt}"/>
  ${monument({ x: 668, y: 12, scale: 9.5, back: "#1a33d4", front: white, cutout: cobalt })}
  <g transform="translate(76 168) scale(1.75)">${drawWordmark({ ink: white, cursor: white })}</g>
  ${text(tagline, 78, 398, 44, "#dbe3ff")}`,
);

const site = new URL("../public/", import.meta.url);
const readme = new URL("../../docs/assets/readme/", import.meta.url);
await mkdir(readme, { recursive: true });
await Promise.all([
  writeFile(new URL("favicon.svg", site), icon(15)),
  writeFile(new URL("symbol.svg", site), svg(64, 64, "tilde", drawSymbol({ fill: cobalt }))),
  writeFile(new URL("logo-light.svg", site), logo({ ink, cursor: cobalt })),
  writeFile(new URL("logo-dark.svg", site), logo({ ink: paper, cursor: cobaltBright })),
  writeFile(
    new URL("hero-light.svg", readme),
    hero({
      background: cobalt,
      ink: white,
      cursor: white,
      subtitle: "#dbe3ff",
      back: "#1b34d6",
      front: white,
    }),
  ),
  writeFile(
    new URL("hero-dark.svg", readme),
    hero({
      background: ink,
      ink: paper,
      cursor: cobaltBright,
      cutout: white,
      subtitle: "#b8c2df",
      back: "#1b223a",
      front: cobalt,
    }),
  ),
  sharp(Buffer.from(icon(0)))
    .resize(180)
    .png()
    .toFile(fileURLToPath(new URL("apple-touch-icon.png", site))),
  sharp(Buffer.from(icon(15)))
    .resize(512)
    .png()
    .toFile(fileURLToPath(new URL("icon-512.png", site))),
  sharp(Buffer.from(social))
    .resize(1200)
    .png({ palette: true })
    .toFile(fileURLToPath(new URL("og.png", site))),
]);
