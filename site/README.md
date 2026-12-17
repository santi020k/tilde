# tilde website

The homepage and documentation for tilde, built with Astro and
[Lumen](https://lumen.santi020k.com). Run these from this directory:

```sh
pnpm install
pnpm dev          # local development
pnpm check        # type checks
pnpm run doctor   # Astro Doctor, which fails on warnings
pnpm build        # draws the Open Graph cards, writes dist/, and audits it
pnpm generate:og  # redraws the Open Graph cards only
pnpm brand        # redraws every logo file
pnpm demo         # records tilde's report for the homepage sample
```

Each page has its own Open Graph card, drawn by [`@santi020k/og`](https://og.santi020k.com) from
`scripts/generate-og-images.mjs` into `public/og/`. Commit the cards with the change that alters them:
CI fails when they are out of date. A new page needs an entry in that script.

From the repository root, `pnpm lint` runs [pawl](https://pawl.santi020k.com), `pnpm commit` writes
a Conventional Commit with commitprompt, and `quality check` runs every check, Rust included.

`pnpm demo` needs `cargo build --release` first. Run it after a change to
`src/demo/cache.rs` or to the checker. The documentation is `src/content/docs.md`, so keep it in
step with the main README.

## Deploy

A push to `main` that changes `site/` builds the site and deploys it to
<https://tilde.santi020k.com> as a Cloudflare Worker with static assets. The workflow reads
`CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_API_TOKEN` from the `website-production` environment, and
stops when either is missing.

Doppler holds both values under `tilde/prd`. The token, `tilde-github-actions`, has Zone Read and
Workers Routes Edit on `santi020k.com`, and Workers Scripts Edit on the account that owns it. One
GitHub Actions sync sends both values to `santi020k/tilde`, environment `website-production`, as
secrets; only the deploy job receives them. Rotate credentials in Doppler, because the next sync
overwrites direct edits in GitHub. Check **Config Syncs** in `tilde/prd` for **In Sync**, then run
`gh secret list --env website-production` to confirm both names.

Pushes are skipped until the repository variable `DEPLOY_SITE` is `true`. Set it after the first
sync. A manual run of the workflow deploys without it.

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
