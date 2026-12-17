// Astro Doctor (`@santi020k/astro-doctor`) reads this file in CI.
export default {
  overrides: [
    {
      files: ["src/components/Wordmark.astro"],
      rules: {
        // The wordmark's paths come from scripts/brand.mjs at build time, never from a visitor or
        // a content file, so the markup it injects is fixed.
        "astro-doctor/no-set-html": "off",
      },
    },
  ],
};
