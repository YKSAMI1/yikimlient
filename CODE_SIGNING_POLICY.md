# Code Signing Policy

YIKIMLient is a free, open-source Minecraft launcher licensed under GPL-3.0
(see [LICENSE](LICENSE)). Release downloads are published on the
[GitHub Releases page](https://github.com/YKSAMI1/yikimlient/releases) and the
project website (https://yksami1.github.io/yikimlient/).

## Code signing policy

Windows installation packages distributed through GitHub Releases are code
signed through the SignPath Foundation free code signing program for open
source projects.

> Free code signing provided by SignPath.io, certificate by SignPath Foundation

- **Code signing policy:** this document
- **Privacy policy:** [PRIVACY.md](PRIVACY.md)

### What is signed

Only Windows NSIS installer packages (`YIKIMLient_*-setup.exe`) built from
this public repository and attached to GitHub Releases.

### Build and signing process

- Artifacts are built from the public source code in this repository using
  GitHub Actions (see `.github/workflows/build.yml`).
- Only CI-built release artifacts are submitted to SignPath for signing.
- Every signing request and every release requires manual approval by a
  project maintainer before the signed artifact is published.
- The code signing private key is held by SignPath Foundation in an HSM and is
  never present in this repository, in CI secrets, or in release assets.

### Team roles

All project roles are held by the single maintainer of this repository:

- **Authors:** YKSAMI1 - https://github.com/YKSAMI1
- **Reviewers:** YKSAMI1 - https://github.com/YKSAMI1
- **Approvers:** YKSAMI1 - https://github.com/YKSAMI1

All external pull requests and third-party code changes are reviewed by the
maintainer before being merged. Build and signing approvals are performed
manually by the maintainer.

## Linux

Linux `.deb` and `.AppImage` packages are built in GitHub Actions from the same
repository. Their Tauri updater signatures (`*.sig`) are produced with a
separate project updater key and are not Authenticode signatures.

## Contact

Open an issue at
https://github.com/YKSAMI1/yikimlient/issues for any questions about release
signing.
