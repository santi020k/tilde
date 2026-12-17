# tilde website

The homepage and documentation for tilde, built with Astro and
[Lumen](https://lumen.santi020k.com). Run these from this directory:

```sh
pnpm install
pnpm dev      # local development
pnpm check    # type checks
pnpm build    # writes dist/
pnpm brand    # redraws every logo file
pnpm demo     # records tilde's report for the homepage sample
```

`pnpm demo` needs `cargo build --release` first. Run it after a change to
`src/demo/cache.rs` or to the checker. The documentation is `src/content/docs.md`, so keep it in
step with the main README.

## Deploy

A push to `main` that changes `site/` builds the site and deploys it to
<https://tilde.santi020k.com> as a Cloudflare Worker with static assets. The workflow reads
`CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_API_TOKEN` from the `website-production` environment, and
stops when either is missing.

Pushes are skipped until the repository variable `DEPLOY_SITE` is `true`. Set it after adding the
secrets. A manual run of the workflow deploys without it.

## Brand

The mark is a terminal block cursor whose bottom edge ripples into a spellcheck tilde (`~`), with a
negative-space monospace `t` punched out inside it. In the wordmark, the cursor sits directly on the
`t` of `tilde`. `scripts/brand.mjs` holds the shapes and colors, and `pnpm brand` writes the icon,
symbol, logos, social image, and README artwork from them. Do not edit those files by hand.

| Color         | Value     | Use                                                  |
| ------------- | --------- | ---------------------------------------------------- |
| Cobalt        | `#2442ff` | The brand field, icon tile, cursor, and links        |
| Cobalt Bright | `#3b5bff` | The cursor on dark backgrounds                       |
| Carbon        | `#111420` | Letters, text, terminal bars, and dark backgrounds   |
| Paper         | `#f7f8fc` | Light backgrounds, and letters on carbon             |
| White         | `#ffffff` | Cursor block on cobalt, cutouts, and elevated cards  |
| Red           | `#e5352b` | On the site, reserved strictly for misspelled words  |

- Write the name in lowercase: tilde.
- Use the icon (`favicon.svg`, `icon-512.png`) for avatars and small sizes, and `symbol.svg` where
  the surface has its own background. Use the wordmark elsewhere.
- Cobalt is the brand and fix suggestion color; red is reserved for words that need attention.
- Headings are Barlow, whose Bold weight the wordmark is drawn from. Text and code are Atkinson
  Hyperlegible Next and Mono, whose letters are drawn to be told apart.
