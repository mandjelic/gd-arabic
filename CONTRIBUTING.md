# Contributing to gd-arabic

## Branches and pull requests

Start a working branch from the branch you want to change. Open a pull request
against `main` for normal development or the relevant `release/` branch for a
release fix. Describe what changed and which tests you ran.

GitHub protects the [default branch](https://github.com/mandjelic/gd-arabic/rules/30964666)
and [branches under `release/`](https://github.com/mandjelic/gd-arabic/rules/30964667).
Changes must go through a pull request. Resolve all review conversations before
merging. No reviewer approval is required. GitHub blocks force pushes and deletion
on these branches, including for administrators.

## Testing

Run `cargo test --locked` for code changes. For a lookup fix, include a small
Arabic example with the expected reading, dictionary form or root. Preserve vowel
marks when they affect the result.

For changes to `assets/` or the GoldenDict and Anki integration, follow the
[sandbox instructions](tests/sandbox/README.md). Use the isolated test profiles
to keep test cards out of your personal collection. If you cannot run the
sandbox, say which checks remain in the pull request.

The wiki page [Testing and releases](https://github.com/mandjelic/gd-arabic/wiki/Testing-and-Releases)
covers test data and release packages.

## Documentation

The README is a short introduction. Details live in the wiki, and `docs/wiki/` holds
a copy of each guide. Change both together.

## Data and privacy

Keep the morphology database, compiled indexes, link tables and dictionaries
out of commits and release packages. See [Data and licences](README.md#data-and-licences).
Use small examples you can share. Leave out Anki collections, personal configuration
and credentials. Report vulnerabilities [privately](SECURITY.md).
