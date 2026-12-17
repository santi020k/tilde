import { defineCollection } from "astro:content";
import { glob } from "astro/loaders";
import { z } from "astro/zod";

// The documentation page is one Markdown file, typed and validated like any other entry.
const docs = defineCollection({
  loader: glob({ base: "./src/content", pattern: "docs.md" }),
  schema: z.object({}),
});

export const collections = { docs };
