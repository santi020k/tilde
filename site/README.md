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

The sign sits where it belongs, on top of a letter. It dots the `i` of the wordmark and turns the
icon's `n` into `ñ`. `scripts/brand.mjs` holds the shapes and colors, and `pnpm brand` writes the
icon, symbol, logos, social image, and README artwork from them. Do not edit those files by hand.

| Color | Value     | Use                                               |
| ----- | --------- | ------------------------------------------------- |
| Pink  | `#ffb3cf` | The brand field and the icon tile                 |
| Red   | `#f0322b` | The sign. On the site, the mark under a word      |
| Ink   | `#14183a` | Letters, text, and dark backgrounds               |
| Paper | `#fff7fa` | Light backgrounds, and letters on ink             |

- Write the name in lowercase: tilde.
- The sign is always red, and the letters are ink or paper.
- Use the icon (`favicon.svg`, `icon-512.png`) for avatars and small sizes, and `symbol.svg` where
  the surface has its own background. Use the wordmark elsewhere.
- Red means a word needs attention. Blue is only for suggestions and links.
- Headings are Gabarito, whose Black weight the wordmark is drawn from. Text and code are Atkinson
  Hyperlegible Next and Mono, whose letters are drawn to be told apart.
