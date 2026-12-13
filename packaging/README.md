# Packaging

Manifests for package managers. Both download the installer from GitHub Releases.

- `winget/`: manifest for [winget-pkgs](https://github.com/microsoft/winget-pkgs), schema 1.28.0, checked with `winget validate --manifest packaging\winget`. Submitted as [microsoft/winget-pkgs#505568](https://github.com/microsoft/winget-pkgs/pull/505568). For a new release, `wingetcreate update MayStudios.Transcribber -u <installer URL> -v <version> --submit` does the update.
- `scoop/`: source of the manifest in the bucket [maystudios/scoop-bucket](https://github.com/maystudios/scoop-bucket). Scoop unpacks the NSIS installer with 7-Zip and links `transcribber.exe`, so the app runs from the Scoop folder without running the installer. `checkver` and `autoupdate` follow the GitHub releases; the bucket's Excavator workflow applies them every four hours.
