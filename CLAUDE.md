# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

gd-arabic is a Rust command-line program that GoldenDict-ng starts for each lookup. It prints an Arabic sentence as HTML with every word linked to its dictionary form, and turns GoldenDict's Anki exports into cards for an Arabic note type.

## Commands

```sh
cargo build --locked --release
cargo test --locked                                        # whole suite
cargo test --locked --lib marks::                          # unit tests of one module
cargo test --locked --test lookup the_roots_of_real_words -- --exact --nocapture   # one integration test
GD_ARABIC_TEST_DATA= cargo test --locked                   # built-in fixtures only, as in CI
cargo run -- analyze الطلاب                                # readings of a word (needs morph.idx)
```

CI does not run clippy or rustfmt, but the code is currently clean under `cargo clippy --locked --all-targets` and `cargo fmt --check`. The lints are in `Cargo.toml` and `clippy.toml`. Print with `say`, `print` and `complain` of `cli.rs`, because `println!` and `eprintln!` panic when nobody reads the output.

Tests against the real morphology database use `~/.local/share/gd-arabic`, or the folder in `GD_ARABIC_TEST_DATA`. **Without that data they print `skipped: no morphology data` and still pass**, so a green run may not have checked `tests/readings.rs` or the other real-word tests. `docs/wiki/Manual-Setup.md` step 2 shows how to download and compile the database.

`cargo test` does not cover GoldenDict or Anki themselves. After changing `assets/` or either integration, and before a release, run `tests/sandbox/gate.sh` after a release build. It needs `bwrap`, `hyperfine`, GoldenDict-ng and a real `morph.idx`; see `tests/sandbox/README.md`, also for `--fresh-anki`. If it can't be run, say in the pull request which checks remain.

To test a Linux release package: `bash .github/package.sh target/release/gd-arabic && bash tests/install.sh`. The package takes `assets/` from `git archive HEAD`, so uncommitted asset changes are not in it. A pushed tag `v<Cargo version>` makes CI build a draft release.

## Architecture

### Generated data

Lookups are offline and read two memory-mapped files in the data folder. A third output is read by GoldenDict, not by this program:

- `morph.idx`: `build-data` compiles it from the CAMeL morphology database (`src/morph/`).
- `headwords.idx`: `index` builds it from the headword caches that GoldenDict writes for the dictionaries in the configured group (`src/headwords.rs`, `src/gd/`).
- `hunspell/ar_GDARABIC.{aff,dic}`: `links` derives this link table from both indexes (`src/links.rs`). GoldenDict loads it as a "morphology dictionary", which makes it also look up vocalised spellings, hamza variants and roots.

So a change to root or headword logic can affect both the live page and the link table, and `links` must be rerun after either index is rebuilt. `src/container.rs` is the shared file container. The layouts are documented at the top of `src/morph/format.rs` and `src/headwords.rs`; when one changes, change its magic/version too, so that old files are refused with a request to rebuild.

### Lookup pipeline

`cli::lookup` → `select::Sentence` → `render::page`, with these stages underneath:

1. `text.rs` tokenizes and normalizes. It has its own character tables instead of `char` methods, and its functions must accept any string without panicking.
2. `morph/analyze.rs` reproduces the analyses and ranking of CAMeL Tools 1.6.0. Preferences of this program do not belong there.
3. `readings.rs` groups analyses into dictionary forms, using `marks.rs` (typed vowel marks as evidence) and `order.rs` (which reading comes first).
4. `roots.rs` restores the و, ي and hamza that the database masks in roots. `morph/rootinfo.rs` gives the order to try them in, and the user's own headwords decide which root exists.
5. `resolve.rs` picks a link target that some dictionary can answer.
6. `select.rs` works out which word was clicked. GoldenDict passes only the looked-up word and the search bar text, and nothing is remembered between lookups.

Hand-made corrections of single words go in `morph/overrides.rs` (names and roots, applied by `build-data`, so `morph.idx` must be rebuilt) or `order_tables.rs` (order of readings, applied at lookup).

### Anki

`anki.rs` rewrites an AnkiConnect `addNote` request. It reuses `select::describe` and `render`, so the card and the page agree about the word. There are two ways in: the built-in receiver (`anki/receiver.rs`), which the first Arabic lookup starts in the background and which lives as long as that GoldenDict process (`receiver/linux.rs` and `receiver/windows.rs` only start it and watch GoldenDict), and the `anki-rewrite` command for an external router.

### Contracts to keep

- A lookup always exits 0. Errors and panics become a short HTML message, because GoldenDict adds its own warning otherwise. This is why the release profile must not set `panic = "abort"`.
- `anki-rewrite` exits 0 (send stdout), 3 (not an Arabic request, continue normal routing) or 1 (one-line error on stderr).
- An export answers within GoldenDict's 3 second limit and never starts `addNote` too late for that. Otherwise the user retries a card that was saved.
- `doctor` only reads files. It never starts or contacts another program. The one exception is `doctor --video`, which asks mpv for its version and encoders.
- GoldenDict's settings file holds secrets. Never quote it in messages. Only explicit setup commands edit it, without reserializing it, so unrelated settings survive.
- Setup never rewrites an existing Anki note type or replaces an existing Anki destination.
- Behaviour copied from GoldenDict is tied to GoldenDict-ng 26.11.3; comments name the source file concerned.
- The card templates, the page script and the mpvacious profile in `assets/` are embedded with `include_str!`. `tests/anki_assets.rs` checks that the note type matches the default settings.

### Tests

Integration tests run the real binary through `tests/common/mod.rs`, which gives each test its own XDG folders and a small synthetic morphology database (`mini_db`, `mini_db_with`). `src/lib.rs` includes the same module for unit tests. Several integration test files are Unix-only; Windows CI instead installs the package and runs `tests/setup.py`, `tests/receiver.py` and `tests/video-windows.ps1`. The last one changes the real user PATH and runs only on GitHub-hosted runners. `tests/receiver.rs` runs `tests/receiver.py` on Linux too, with a copy of Python named `goldendict` as the parent process.

## Contributing rules

- Changes to `main` and `release/*` go through a pull request that says what changed and which tests ran.
- A lookup fix needs a small Arabic example with the expected reading, dictionary form or root. Keep vowel marks when they affect the result.
- Never commit or package the morphology database, compiled indexes, link tables, `roots.tsv`, dictionaries, Anki collections or personal configuration. The database is GPL-2.0-only and what is compiled from it must not be redistributed with the program.
