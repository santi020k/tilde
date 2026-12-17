// @ts-check
import { defineConfig } from "astro/config";

export default defineConfig({
  site: "https://tilde.santi020k.com",
  markdown: { shikiConfig: { themes: { light: "github-light-high-contrast", dark: "github-dark-high-contrast" }, defaultColor: false } },
});
