# Contributing

Thanks for wanting to help. Transcribber is a small project, so please open an issue before you start on a bigger change. That way nobody builds something that cannot be merged.

Transcribber is an unofficial research project that uses private endpoints of Anthropic and OpenAI. Read the caution box at the top of the [README](README.md) first. Questions about your Claude or ChatGPT account, its limits or a suspension are between you and the provider; this project cannot help with them.

## Set up

You need Windows 11 and Rust (stable, MSVC toolchain). Node.js is only needed to build the installer. The [README](README.md#build-it-yourself) has the build commands.

Before you open a pull request, run these in `src-tauri`:

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

CI runs the same three commands on every push to `main` and on every pull request.

## Rules for changes

- A new or changed behaviour gets a test that fails for the right reason before the change and passes after it. A bug fix starts with a test that reproduces the bug.
- Tests never call the real services. They work with sample data in the tests and with recorded, anonymised server messages in `src-tauri/tests/fixtures/`.
- The live tests call both real services with your own sign-ins, so they carry the same account risk as the app (see the caution box in the README). They only run by hand, with a recording you provide (16 kHz, mono, 16-bit WAV):

  ```powershell
  $env:TRANSCRIBBER_TEST_WAV = "C:\path\to\sample.wav"
  cargo test -- --ignored live_
  ```
- Never commit tokens, sign-in files, `.env` files, recordings or transcripts of real people.
- Code, comments and identifiers are in English. The interface is in English and German: new interface text goes into both `src-tauri/i18n/en.json` and `src-tauri/i18n/de.json`.
- Add a new dependency only for a reason, and give that reason in the pull request.
- Interface changes follow [DESIGN.md](DESIGN.md) and come with a screenshot.

## Making a release

Raise `version` in `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml` and the placeholder in `.github/ISSUE_TEMPLATE/bug.yml`, run `cargo build` in `src-tauri` so that `Cargo.lock` picks up the new version, commit these four files, and push a tag with the same version:

```powershell
git tag v<version>
git push origin v<version>
```

The [release workflow](.github/workflows/release.yml) checks that the tag matches both version fields, builds the installer on GitHub, writes `SHA256SUMS.txt` (the agent prompt in the README checks it) and creates a draft release with both files. Check the draft, write what changed and publish it. Started by hand (Actions, Release, Run workflow), the workflow only builds, writes the checksum and keeps both files as a workflow artifact for seven days.

Once the repository is public, the workflow also attests where the installer was built. Anyone can check that with:

```powershell
gh attestation verify Transcribber_<version>_x64-setup.exe --repo maystudios/Transcribber
```

## License

Transcribber is licensed under the Apache License 2.0. Unless you say otherwise, any contribution you submit for inclusion in Transcribber is licensed under it too, as section 5 of the licence says, without any additional terms or conditions.
