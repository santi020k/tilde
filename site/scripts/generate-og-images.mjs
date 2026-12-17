import path from "node:path";
import { createCards, pathnameOutput } from "@santi020k/og";
import { definePageMetadata } from "@santi020k/og/metadata";
import { definePresetConfig } from "@santi020k/og/presets";

import { colors, drawSymbol } from "./brand.mjs";

const root = path.resolve(import.meta.dirname, "..");
const logo = "public/favicon.svg";
const domain = "tilde.santi020k.com";

const pages = [
  definePageMetadata({
    badge: "Spell checker for code",
    description: "One fast binary that finds misspelled words in source files and docs, even inside names.",
    image: { alt: "A spell checker that reads code. — tilde", output: "index.webp" },
    pathname: "/",
    schemaTypes: ["SoftwareApplication"],
    title: "A spell checker that reads code.",
  }),
  definePageMetadata({
    badge: "Documentation",
    description: "Install tilde, configure it with tilde.toml, choose dictionaries and languages, and run it in CI.",
    image: { alt: "Documentation — tilde", output: pathnameOutput("/docs/") },
    pathname: "/docs/",
    schemaTypes: ["TechArticle"],
    title: "Documentation",
  }),
];

// The cursor that ripples into a tilde, on a darker copy of itself, like the brand's social image.
const mark = (x, y, symbol) => `<g transform="translate(${x} ${y}) scale(8.4)">${drawSymbol(symbol)}</g>`;
const decoration = () =>
  mark(676, 78, { fill: "#1a33d6" }) + mark(698, 58, { fill: colors.white, cutout: colors.cobalt });

export default definePresetConfig({
  cache: { sources: [logo, "scripts/brand.mjs"] },
  cards: createCards(
    pages,
    (page) => ({
      badge: page.badge,
      description: page.description,
      domain,
      title: page.title,
      variant: "product",
    }),
    {
      output: (page) => page.image.output,
      route: (page) => ({
        alt: page.image.alt,
        description: page.description,
        pathname: page.pathname,
        schemaTypes: page.schemaTypes,
        title: page.title,
      }),
    },
  ),
  clean: true,
  outputDirectory: "public/og/pages",
  preset: {
    brand: { domain, logo, name: "tilde" },
    decoration,
    theme: {
      accent: colors.white,
      background: colors.cobalt,
      foreground: colors.white,
      muted: "#dfe4ff",
      panel: "#1a33d6",
    },
  },
  root,
  routeManifest: { cacheBust: true, file: "public/og/manifest.json", publicPath: "/og/pages" },
});
