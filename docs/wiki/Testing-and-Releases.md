For contributors. Read [CONTRIBUTING.md](https://github.com/mandjelic/gd-arabic/blob/main/CONTRIBUTING.md) first.

## Tests

Run `cargo test --locked` for the Rust suite. On Linux it also needs `python3`. Tests with real Arabic data use `~/.local/share/gd-arabic`
by default. Set `GD_ARABIC_TEST_DATA` to a separate data folder if your installed index is from an
older version. Use `GD_ARABIC_TEST_DATA= cargo test --locked` to run with the built-in fixtures alone.
The [sandbox instructions](https://github.com/mandjelic/gd-arabic/blob/main/tests/sandbox/README.md)
cover both the fresh Anki profile and an existing multilingual router. They exercise GoldenDict's real **(+)**
button without contacting your desktop collection.

## Release packages

GitHub Actions builds Linux musl binaries on both CPU architectures, tests the Nix package on x86-64
and runs the Inno Setup installer on Windows x64. Release downloads include SHA-256 checksums. To test a package locally on Linux, run

```sh
cargo build --locked --release
bash .github/package.sh target/release/gd-arabic
bash tests/install.sh
```

The install test downloads the real database into a temporary home and repeats the install offline.
To prepare a release, push a tag matching the Cargo version (for example, `v0.2.1`).
After all jobs pass, review the draft in GitHub Releases and publish it.
