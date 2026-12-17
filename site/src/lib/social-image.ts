import { getRouteManifestImage, type OgRouteManifest } from "@santi020k/og";

import routeManifest from "../../public/og/manifest.json";

// `pnpm generate:og` writes this manifest. Its URLs carry a version, so social clients fetch a new
// card whenever one changes.
const manifest: OgRouteManifest = {
  generatorVersion: routeManifest.generatorVersion,
  routes: Object.fromEntries(
    Object.entries(routeManifest.routes).map(([pathname, route]) => [
      pathname,
      { ...route, images: route.images.map((image) => ({ ...image, format: "webp" as const })) },
    ]),
  ),
  version: 1,
};

/** The card of a page, or the home page's card for pages without one. */
export const getSocialImage = (pathname: string): { url: string; alt: string } => {
  const route = manifest.routes[pathname] ?? manifest.routes["/"];
  const url = getRouteManifestImage(manifest, route ? route.pathname : "/", { format: "webp" })?.url;
  return { url: url ?? "/og.png", alt: route?.alt ?? "tilde: a spell checker that reads code" };
};
