# Changelog fragments

Each pull request that changes what a user sees adds its `CHANGELOG.md` entries here, as a file of its own, instead of editing `CHANGELOG.md`. Two pull requests then never edit the same line, and land in any order. At a release, `cargo xtask changelog assemble` moves every fragment into `CHANGELOG.md` and deletes it.

- **Name:** `<branch>.<kind>.md`: your branch's name with `/` as `-`, then the kind, one of `added`, `changed`, `deprecated`, `removed`, `fixed` and `security` (the sections of [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)). For example `feat-glow-alpha.added.md`. Entries of two kinds go in two fragments.
- **Text:** the entries as they will read in `CHANGELOG.md`: one or more list items, written as the entries there are, with links relative to the repository's root (`docs/design/decisions/D142-<slug>.md`), because that is where they end up.

For example, `feat-glow-alpha.added.md`:

```md
- A glow may be based on alpha: `glow` takes `based-on` (`color`, the default, or `alpha`).
```

CI fails when a pull request touches `crates/` and adds no fragment. A change that a user does not see (a refactor, tests, CI) says so with the trailer `Changelog: none` in a commit message, or the label `no-changelog` on the pull request. See [Contributing](../CONTRIBUTING.md#decisions-and-the-changelog).
