# Contributing

Thanks for wanting to help. Transcribber is a small project with one maintainer, so please open an issue before you start on a bigger change. That way nobody builds something that cannot be merged.

## Set up

You need Windows 11 and Rust (stable, MSVC toolchain). Node.js is only needed to build the installer. The [README](README.md#building-it-yourself) has the build commands.

Before you open a pull request, run these in `src-tauri`:

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

CI runs the same three commands on every push to `main` and on every pull request.

## Rules for changes

- A new or changed behaviour gets a test that fails for the right reason before the change and passes after it. A bug fix starts with a test that reproduces the bug.
- Tests never call the real services. They work with sample data written into the tests. The live tests (`cargo test -- --ignored live_`) only run by hand.
- Never commit tokens, sign-in files, `.env` files, recordings or transcripts of real people.
- Code, comments and identifiers are in English. The interface is in German, so new interface text is German too.
- Add a new dependency only for a reason, and give that reason in the pull request.
- Interface changes follow [DESIGN.md](DESIGN.md) and come with a screenshot.

## License

Transcribber is licensed under MIT OR Apache-2.0. Unless you say otherwise, any contribution you submit for inclusion in Transcribber is licensed the same way, without any additional terms or conditions.
