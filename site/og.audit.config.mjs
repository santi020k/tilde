import { defineAuditConfig } from "@santi020k/og/audit/config";
import { standardAuditRules } from "@santi020k/og/audit/rules";

const siteUrl = "https://tilde.santi020k.com";

// `pnpm build` runs this audit on the built site, and fails before a broken page can deploy.
export default defineAuditConfig({
  directory: "dist",
  manifest: "dist/og/manifest.json",
  requireUniqueImages: true,
  root: ".",
  siteUrl,
  ...standardAuditRules({
    alternates: false,
    llms: false,
    redirects: false,
    robots: { expectedSitemaps: [new URL("/sitemap-index.xml", siteUrl).href] },
    sitemap: { reportOrphans: true, severity: "error" },
  }),
});
