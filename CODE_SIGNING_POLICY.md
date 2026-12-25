# Code Signing Policy

YIKIMLient is a free, open-source Minecraft launcher licensed under GPL-3.0
(see [LICENSE](LICENSE)). Release downloads are published on the
[GitHub Releases page](https://github.com/YKSAMI1/yikimlient/releases) and the
project website (https://yksami1.github.io/yikimlient/).

## Windows code signing status

Windows NSIS installer packages (`YIKIMLient_*-setup.exe`) published on GitHub
Releases are currently **unsigned**. No code signing certificate is used and
no third-party code signing program is enrolled or attributed. Windows
SmartScreen may therefore show a warning when running the installer.

### Build process

- Windows installers are built from the public source code in this repository.
- The installer is attached directly to the matching GitHub Release.
- No signing private key is present in this repository, in CI secrets, or in
  release assets.

## Linux packages

Linux `.deb` and `.AppImage` packages are built in GitHub Actions from the same
repository. Their Tauri updater signatures (`*.sig`) are produced with a
separate project updater key and are not Authenticode signatures.

## Release verification

Each release includes `SHA256SUMS.txt`; verify downloaded files against it.

## Contact

Open an issue at https://github.com/YKSAMI1/yikimlient/issues for questions
about releases or signing.
