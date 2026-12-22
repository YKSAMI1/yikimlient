# Code Signing Policy

YIKIMLient is a free, open-source Minecraft launcher licensed under GPL-3.0
(see [LICENSE](LICENSE)). Release downloads are published on the
[GitHub Releases page](https://github.com/YKSAMI1/yikimlient/releases).

## Windows — SignPath Foundation (application pending)

We are applying to the SignPath Foundation free code signing program for open
source projects.

If accepted, signed Windows installers will carry the following attribution:

> Free code signing provided by SignPath.io, certificate by SignPath Foundation

### What is signed

Only Windows NSIS installer packages (`*-setup.exe`) built from this
repository and attached to GitHub Releases.

### Build and signing process

- Artifacts are built from the public source code in this repository using
  GitHub Actions (see `.github/workflows/`).
- Only CI-built release artifacts are submitted to SignPath for signing.
- Every release requires manual approval by a project maintainer.
- The code signing private key is held by SignPath Foundation in an HSM and is
  never present in this repository, in CI secrets, or in release assets.

## Linux

Linux `.deb` and `.AppImage` packages are built in GitHub Actions from the same
repository. Their Tauri updater signatures (`*.sig`) are produced with a
separate project updater key and are not Authenticode signatures.

## Maintainers

- YKSAMI1 — https://github.com/YKSAMI1

## Contact

Open an issue at
https://github.com/YKSAMI1/yikimlient/issues for any questions about release
signing.
