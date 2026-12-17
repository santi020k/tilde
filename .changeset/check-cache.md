---
"tilde": minor
---

`tilde check --cache` checks only the files that changed since its last run and reuses the results
of the rest. On a project of 9,000 files, a run that finds nothing changed takes 0.03 seconds
instead of 0.3, and a quarter of the work when the cache comes from another checkout, as in CI. A
file is checked again when its text, `tilde.toml` or one of its word lists, or the release of tilde
changes, and the report is the same as without the cache. The cache is kept in `TILDE_CACHE_DIR`, or
where `--cache-location` says. Quality runs it as `tilde check --cache`, and the README shows how
Turborepo can skip the packages whose files did not change. Binary files are also read only as far
as it takes to tell that they are binary.
