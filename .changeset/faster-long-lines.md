---
"tilde": patch
---

`tilde check` is fast again on generated files that keep whole documents on one long line, with
`cspell:` or `tilde:` comments inside them. One such 15 MB file took 19 seconds and now takes 2.
Suggestions for unknown words are worked out on every core, so a project with many of them, as
before its own words are added, is checked several times faster.
