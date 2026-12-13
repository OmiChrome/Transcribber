# Packaging

Manifests for package managers, kept here until they are submitted. Both need the repository to be public, because they download the installer from GitHub Releases.

- `winget/`: manifest for [winget-pkgs](https://github.com/microsoft/winget-pkgs), schema 1.12.0, checked with `winget validate --manifest packaging\winget`. Submit with `wingetcreate submit packaging\winget`. For a new release, `wingetcreate update MayStudios.Transcribber -u <installer URL> -v <version> --submit` does the update.
- `scoop/`: manifest for an own Scoop bucket. Scoop unpacks the NSIS installer with 7-Zip and links `transcribber.exe`, so the app runs from the Scoop folder without running the installer. `checkver` and `autoupdate` follow the GitHub releases.
